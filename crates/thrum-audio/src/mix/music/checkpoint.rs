use super::{Fade, LayerGain, Music, Request, Selection, Stream};
use crate::tracks::Data;
use thrum_audio_format::{
    MAX_MUSIC_LAYERS,
    qoa::{self, Cursor},
};

pub(crate) struct MusicCheckpoint {
    pub(crate) streams: [Option<StreamCheckpoint>; 3],
    pub(crate) current: Option<usize>,
    pub(crate) fade: Option<(u32, u32)>,
    pub(crate) pending: Option<Request>,
    pub(crate) last_command: u64,
}

pub(crate) struct StreamCheckpoint {
    pub(crate) selection: Selection,
    pub(crate) position: u32,
    pub(crate) outgoing_gain: f32,
    pub(crate) gains: [LayerGain; MAX_MUSIC_LAYERS],
}

impl Music {
    pub(in crate::mix) fn checkpoint(&self) -> MusicCheckpoint {
        MusicCheckpoint {
            streams: self.streams.each_ref().map(|slot| {
                slot.as_ref().map(|stream| StreamCheckpoint {
                    selection: stream.selection.clone(),
                    position: stream.position(),
                    outgoing_gain: stream.outgoing_gain,
                    gains: stream.gains,
                })
            }),
            current: self.current,
            fade: self.fade.as_ref().map(|fade| (fade.elapsed, fade.length)),
            pending: self.pending.clone(),
            last_command: self.last_command,
        }
    }

    pub(in crate::mix) fn restore(&mut self, checkpoint: MusicCheckpoint, underruns: u64) {
        self.streams = checkpoint.streams.map(|slot| {
            slot.map(|saved| {
                let mut stream = Stream::new(saved.selection, [1.0; MAX_MUSIC_LAYERS]);
                match &stream.selection.track.get().data {
                    Data::Progressive(queue) => {
                        let stretch_start = saved.position - saved.position % qoa::FRAME_SAMPLES;
                        if let Some(block) = queue.front_for(stretch_start)
                            && let Some(cursors) = seek_stretch_cursors(
                                stream.layout,
                                stretch_start,
                                block,
                                saved.position,
                            )
                        {
                            stream.cursors = cursors;
                            stream.needs_seek = false;
                            if stream.layout.loop_point() == Some(saved.position) {
                                stream.loop_cursors = Some(cursors);
                            }
                        } else {
                            // Block is not yet queued; degrade cleanly to underrun and seek
                            // lazily once the block arrives.
                            stream.cursors =
                                [Cursor::at_position(saved.position); MAX_MUSIC_LAYERS];
                            stream.needs_seek = true;
                        }
                    }
                    Data::Complete { .. } | Data::Arriving(_) => {
                        let bytes = stream.selection.track.get().data.bytes();
                        stream.cursors = seek_cursors(stream.layout, bytes, saved.position);
                        stream.loop_cursors = stream
                            .layout
                            .loop_point()
                            .filter(|&point| point <= saved.position)
                            .and_then(|point| try_seek_cursors(stream.layout, bytes, point));
                    }
                }
                stream.gains = saved.gains;
                stream.outgoing_gain = saved.outgoing_gain;
                stream
            })
        });
        self.current = checkpoint.current;
        self.fade = checkpoint
            .fade
            .map(|(elapsed, length)| Fade { elapsed, length });
        self.pending = checkpoint.pending;
        self.last_command = checkpoint.last_command;
        self.underrun_frames = underruns;
    }
}

fn try_seek_cursors(
    layout: thrum_audio_format::MusicLayout,
    bytes: &[u8],
    position: u32,
) -> Option<[Cursor; MAX_MUSIC_LAYERS]> {
    let mut cursors = [Cursor::default(); MAX_MUSIC_LAYERS];
    for (layer, cursor) in cursors[..layout.layers()].iter_mut().enumerate() {
        *cursor = Cursor::seek_layer(layout, bytes, layer, position)?;
    }
    Some(cursors)
}

fn seek_cursors(
    layout: thrum_audio_format::MusicLayout,
    bytes: &[u8],
    position: u32,
) -> [Cursor; MAX_MUSIC_LAYERS] {
    try_seek_cursors(layout, bytes, position)
        .unwrap_or([Cursor::at_position(position); MAX_MUSIC_LAYERS])
}

fn seek_stretch_cursors(
    layout: thrum_audio_format::MusicLayout,
    stretch_start: u32,
    block: &[u8],
    position: u32,
) -> Option<[Cursor; MAX_MUSIC_LAYERS]> {
    let mut cursors = [Cursor::default(); MAX_MUSIC_LAYERS];
    for (layer, cursor) in cursors[..layout.layers()].iter_mut().enumerate() {
        *cursor = Cursor::seek_layer_in_stretch(layout, stretch_start, block, layer, position)?;
    }
    Some(cursors)
}
