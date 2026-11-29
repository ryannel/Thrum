use std::sync::Arc;

use thrum_audio_format::{MusicLayout, qoa::Cursor};

use crate::{MusicId, Record, tracks::Tracks};

#[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
pub(crate) mod checkpoint;

#[derive(Clone, Copy)]
pub(crate) struct Request {
    pub(crate) track: Option<MusicId>,
    pub(crate) frames: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct MusicChange {
    pub(crate) request: Request,
    pub(crate) number: u64,
}

struct Stream {
    id: MusicId,
    layout: MusicLayout,
    cursor: Cursor,
    loop_cursor: Option<Cursor>,
    outgoing_gain: f32,
}

impl Stream {
    fn new(id: MusicId, layout: MusicLayout) -> Self {
        Self {
            id,
            layout,
            cursor: Cursor::default(),
            loop_cursor: None,
            outgoing_gain: 0.0,
        }
    }

    fn next(&mut self, bytes: &[u8]) -> Option<[i16; 2]> {
        if Some(self.cursor.position()) == self.layout.loop_point() && self.loop_cursor.is_none() {
            self.loop_cursor = Some(self.cursor);
        }
        let frame = self.cursor.next(self.layout, bytes)?;
        if self.cursor.position() == self.layout.frames()
            && let Some(point) = self.loop_cursor
        {
            self.cursor = point;
        }
        Some(frame)
    }
}

struct Fade {
    elapsed: u32,
    length: u32,
}

impl Fade {
    #[expect(
        clippy::cast_precision_loss,
        reason = "gain interpolation is f32, not the frame counter"
    )]
    fn gains(&self) -> (f32, f32) {
        let progress = self.elapsed as f32 / self.length as f32;
        ((1.0 - progress).sqrt(), progress.sqrt())
    }
}

pub(super) struct Music {
    tracks: Arc<Tracks>,
    streams: [Option<Stream>; 3],
    current: Option<usize>,
    fade: Option<Fade>,
    pending: Option<Request>,
    last_command: u64,
    underrun_frames: u64,
}

impl Music {
    pub(super) fn new(tracks: Arc<Tracks>) -> Self {
        Self {
            tracks,
            streams: [None, None, None],
            current: None,
            fade: None,
            pending: None,
            last_command: 0,
            underrun_frames: 0,
        }
    }

    pub(super) fn change(&mut self, change: MusicChange) {
        if change.number > self.last_command {
            self.last_command = change.number;
            self.request(change.request);
        }
    }

    fn request(&mut self, request: Request) {
        self.pending = None;
        if let Some(id) = request.track {
            if self
                .current
                .and_then(|slot| self.streams[slot].as_ref())
                .is_some_and(|s| s.id == id)
            {
                return;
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
            }
        }
        self.current = request.track.map(|id| {
            let slot = self
                .streams
                .iter()
                .position(Option::is_none)
                .expect("a stream slot is free");
            let track = self
                .tracks
                .get(id)
                .expect("only registered music is requested");
            self.streams[slot] = Some(Stream::new(id, track.layout()));
            slot
        });
        self.fade = self.streams.iter().any(Option::is_some).then_some(Fade {
            elapsed: 0,
            length: request.frames,
        });
    }

    pub(super) fn render(&mut self) -> Option<[f32; 2]> {
        // A frame with no streams uses the same arithmetic as the effects-only mix.
        if self.current.is_none() && self.fade.is_none() {
            return None;
        }
        let (out, incoming) = self.fade.as_ref().map_or((0.0, 1.0), Fade::gains);
        let mut sum = [0.0; 2];
        let mut missing = false;
        for (slot, stream) in self.streams.iter_mut().enumerate() {
            let Some(active) = stream else { continue };
            let track = self
                .tracks
                .get(active.id)
                .expect("registered tracks are retained");
            if let Some(samples) = active.next(track.bytes()) {
                let gain = if self.current == Some(slot) {
                    incoming
                } else {
                    active.outgoing_gain * out
                };
                for (mixed, sample) in sum.iter_mut().zip(samples) {
                    *mixed += f32::from(sample) * (gain * (1.0 / 32_768.0));
                }
                if active.cursor.position() == active.layout.frames() {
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
        record.current_track = current.map(|stream| stream.id);
        record.music_position = current.map(|stream| stream.cursor.position());
        record.music_underrun_frames = self.underrun_frames;
    }
}
