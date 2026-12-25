use std::sync::Arc;

use thrum_audio_format::{
    MAX_MUSIC_LAYERS, MusicLayout,
    qoa::{self, Cursor},
};

use crate::{
    Ear, MusicId, Record, Source,
    apart::Listening,
    tracks::{Data, TrackBank, TrackLease},
};

#[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
pub(crate) mod checkpoint;

#[derive(Clone)]
pub(crate) struct Selection {
    pub(crate) id: MusicId,
    pub(crate) track: TrackLease,
}

#[derive(Clone)]
pub(crate) struct Request {
    pub(crate) selection: Option<Selection>,
    pub(crate) frames: u32,
    pub(crate) gains: [f32; MAX_MUSIC_LAYERS],
}

#[derive(Clone)]
pub(crate) struct MusicChange {
    pub(crate) request: Request,
    pub(crate) number: u64,
    pub(crate) replaces_say: Option<u64>,
}

#[derive(Clone, Copy)]
pub(crate) struct LayerGain {
    pub(crate) value: f64,
    pub(crate) target: f32,
    pub(crate) step: f64,
    pub(crate) left: u32,
}

impl LayerGain {
    fn settled(value: f32) -> Self {
        Self {
            value: f64::from(value),
            target: value,
            step: 0.0,
            left: 0,
        }
    }

    fn move_to(&mut self, target: f32, frames: u32) {
        if self.target.to_bits() != target.to_bits() {
            self.target = target;
            self.step = (f64::from(target) - self.value) / f64::from(frames);
            self.left = frames;
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "only the accumulator uses f64"
    )]
    fn freeze(&mut self) {
        *self = Self::settled(self.value as f32);
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "only the accumulator uses f64"
    )]
    fn take(&mut self) -> f32 {
        let value = self.value as f32;
        match self.left {
            0 => {}
            1 => *self = Self::settled(self.target),
            _ => {
                self.value = (self.value + self.step).clamp(0.0, 1.0);
                self.left -= 1;
            }
        }
        value
    }
}

struct Stream {
    selection: Selection,
    layout: MusicLayout,
    cursors: [Cursor; MAX_MUSIC_LAYERS],
    loop_cursors: Option<[Cursor; MAX_MUSIC_LAYERS]>,
    needs_seek: bool,
    gains: [LayerGain; MAX_MUSIC_LAYERS],
    outgoing_gain: f32,
}

impl Stream {
    fn new(selection: Selection, gains: [f32; MAX_MUSIC_LAYERS]) -> Self {
        let layout = selection.track.get().data.layout();
        Self {
            selection,
            layout,
            cursors: [Cursor::default(); MAX_MUSIC_LAYERS],
            loop_cursors: None,
            needs_seek: false,
            gains: gains.map(LayerGain::settled),
            outgoing_gain: 0.0,
        }
    }

    fn position(&self) -> u32 {
        self.cursors[0].position()
    }

    fn mix_frame<E: Ear>(
        &mut self,
        sum: &mut [f32; 2],
        stream_gain: f32,
        ear: &mut Listening<'_, E>,
    ) -> bool {
        if !self.needs_seek
            && Some(self.position()) == self.layout.loop_point()
            && self.loop_cursors.is_none()
        {
            self.loop_cursors = Some(self.cursors);
        }
        let data = &self.selection.track.get().data;
        let layers = self.layout.layers();
        let mut decoded = [[0_i16; 2]; MAX_MUSIC_LAYERS];
        let mut arrived = true;
        match data {
            Data::Progressive(queue) => {
                let pos = self.position();
                let stretch_start = pos - pos % qoa::FRAME_SAMPLES;
                if let Some(block) = queue.front_for(stretch_start) {
                    if self.needs_seek {
                        let mut sought = [Cursor::default(); MAX_MUSIC_LAYERS];
                        for (layer, cursor) in sought[..layers].iter_mut().enumerate() {
                            let Some(restored) = Cursor::seek_layer_in_stretch(
                                self.layout,
                                stretch_start,
                                block,
                                layer,
                                pos,
                            ) else {
                                arrived = false;
                                break;
                            };
                            *cursor = restored;
                        }
                        if arrived {
                            self.cursors = sought;
                            self.needs_seek = false;
                            if Some(pos) == self.layout.loop_point() && self.loop_cursors.is_none()
                            {
                                self.loop_cursors = Some(self.cursors);
                            }
                        }
                    }
                    if arrived {
                        for (layer, pcm) in decoded[..layers].iter_mut().enumerate().rev() {
                            let Some(frame) = self.cursors[layer].next_layer_in_stretch(
                                self.layout,
                                stretch_start,
                                block,
                                layer,
                            ) else {
                                arrived = false;
                                break;
                            };
                            *pcm = frame;
                        }
                    }
                    if arrived {
                        let stretch_end =
                            (stretch_start + qoa::FRAME_SAMPLES).min(self.layout.frames());
                        if self.position() == stretch_end {
                            queue.pop();
                        }
                        if self.position() == self.layout.frames() {
                            if let Some(point) = self.loop_cursors {
                                self.cursors = point;
                            } else if let Some(loop_point) = self.layout.loop_point() {
                                self.cursors = [Cursor::at_position(loop_point); MAX_MUSIC_LAYERS];
                                self.needs_seek = true;
                            }
                        }
                    }
                } else {
                    arrived = false;
                }
            }
            Data::Complete { .. } | Data::Arriving(_) => {
                let bytes = data.bytes();
                // The last layer's slice arrives after every other layer's slice for this position.
                // Try it first, so an underrun can never advance only a subset of the cursors.
                for (layer, pcm) in decoded[..layers].iter_mut().enumerate().rev() {
                    let Some(frame) = self.cursors[layer].next_layer(self.layout, bytes, layer)
                    else {
                        arrived = false;
                        break;
                    };
                    *pcm = frame;
                }
                if arrived
                    && self.position() == self.layout.frames()
                    && let Some(point) = self.loop_cursors
                {
                    self.cursors = point;
                }
            }
        }
        let mut layered = [0.0; 2];
        let scale = stream_gain * (1.0 / 32_768.0);
        for (index, (layer, samples)) in self.gains.iter_mut().zip(&decoded[..layers]).enumerate() {
            let gain = layer.take();
            if E::APART && arrived {
                let alone = samples.map(|sample| f32::from(sample) * gain * scale);
                ear.source(Source::Music(self.selection.id, index), alone);
            }
            if arrived {
                for (mixed, sample) in layered.iter_mut().zip(samples) {
                    *mixed += f32::from(*sample) * gain;
                }
            }
        }
        if arrived {
            for (mixed, sample) in sum.iter_mut().zip(layered) {
                *mixed += sample * scale;
            }
        }
        arrived
    }
}

struct Fade {
    elapsed: u32,
    length: u32,
}

impl Fade {
    #[expect(clippy::cast_precision_loss, reason = "gain interpolation is f32")]
    fn gains(&self) -> (f32, f32) {
        let progress = self.elapsed as f32 / self.length as f32;
        ((1.0 - progress).sqrt(), progress.sqrt())
    }
}

pub(super) struct Music {
    streams: [Option<Stream>; 3],
    current: Option<usize>,
    fade: Option<Fade>,
    pending: Option<Request>,
    last_command: u64,
    underrun_frames: u64,
    // Keep the native bank alive even when its game handle is dropped during playback.
    _tracks: Arc<TrackBank>,
}

impl Music {
    pub(super) fn new(tracks: Arc<TrackBank>) -> Self {
        Self {
            streams: [None, None, None],
            current: None,
            fade: None,
            pending: None,
            last_command: 0,
            underrun_frames: 0,
            _tracks: tracks,
        }
    }

    pub(super) fn change(&mut self, change: MusicChange) {
        if change.number <= self.last_command {
            return;
        }
        let previous = self.last_command;
        self.last_command = change.number;
        if let Some(say) = change.replaces_say
            && say <= previous
            && let Some(replacement) = &change.request.selection
            && !self
                .current
                .and_then(|slot| self.streams[slot].as_ref())
                .is_some_and(|stream| stream.selection.id == replacement.id)
        {
            // A completed, non-looping track is not restarted by a save. If its
            // earlier say is still pending, swap the data before that say can start.
            if let Some(pending) = &mut self.pending
                && pending
                    .selection
                    .as_ref()
                    .is_some_and(|current| current.id == replacement.id)
            {
                pending.selection = Some(replacement.clone());
            }
            return;
        }
        self.request(change.request);
    }

    fn request(&mut self, mut request: Request) {
        self.pending = None;
        if let Some(selection) = &request.selection {
            if let Some(stream) = self.current.and_then(|slot| self.streams[slot].as_mut())
                && stream.selection.id == selection.id
            {
                if stream.selection.track.get().key == selection.track.get().key {
                    for (layer, gain) in stream.gains.iter_mut().zip(request.gains) {
                        layer.move_to(gain, request.frames);
                    }
                    return;
                }
                // A later game-frame say can supersede an unsent replace command.
                // Applying its new version still has the replacement's fixed fade.
                request.frames = crate::SAMPLE_RATE;
            }
            if self.streams.iter().all(Option::is_some) {
                self.pending = Some(request);
                return;
            }
        }
        let (out, incoming) = self.fade.as_ref().map_or((1.0, 1.0), Fade::gains);
        for (slot, stream) in self.streams.iter_mut().enumerate() {
            if let Some(stream) = stream {
                stream.outgoing_gain = if Some(slot) == self.current {
                    incoming
                } else {
                    stream.outgoing_gain * out
                };
                for layer in &mut stream.gains {
                    layer.freeze();
                }
            }
        }
        self.current = request.selection.map(|selection| {
            let slot = self
                .streams
                .iter()
                .position(Option::is_none)
                .expect("a stream slot is free");
            self.streams[slot] = Some(Stream::new(selection, request.gains));
            slot
        });
        self.fade = self.streams.iter().any(Option::is_some).then_some(Fade {
            elapsed: 0,
            length: request.frames,
        });
    }

    pub(super) fn render<E: Ear>(&mut self, ear: &mut Listening<'_, E>) -> Option<[f32; 2]> {
        // A frame with no streams uses the same arithmetic as the effects-only mix.
        if self.current.is_none() && self.fade.is_none() {
            return None;
        }
        let (out, incoming) = self.fade.as_ref().map_or((0.0, 1.0), Fade::gains);
        let mut sum = [0.0; 2];
        let mut missing = false;
        for (slot, stream) in self.streams.iter_mut().enumerate() {
            let Some(active) = stream else { continue };
            let gain = if self.current == Some(slot) {
                incoming
            } else {
                active.outgoing_gain * out
            };
            if active.mix_frame(&mut sum, gain, ear) {
                if active.position() == active.layout.frames() {
                    *stream = None;
                    if self.current == Some(slot) {
                        self.current = None;
                    }
                }
            } else {
                missing = true;
            }
        }
        self.underrun_frames += u64::from(missing);
        if self.streams.iter().all(Option::is_none) {
            self.fade = None;
        }
        if let Some(fade) = &mut self.fade {
            fade.elapsed += 1;
            if fade.elapsed == fade.length {
                self.fade = None;
                for (slot, stream) in self.streams.iter_mut().enumerate() {
                    if Some(slot) != self.current {
                        *stream = None;
                    }
                }
            }
        }
        if self.streams.iter().any(Option::is_none)
            && let Some(request) = self.pending.take()
        {
            self.request(request);
        }
        Some(sum)
    }

    pub(super) fn publish(&self, record: &mut Record) {
        record.music_streams = self.streams.iter().flatten().count();
        let current = self.current.and_then(|slot| self.streams[slot].as_ref());
        record.current_track = current.map(|stream| stream.selection.id);
        record.music_position = current.map(Stream::position);
        record.music_underrun_frames = self.underrun_frames;
    }
}
