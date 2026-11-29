use super::{Fade, Music, Request, Stream};
use crate::MusicId;
use thrum_audio_format::qoa::Cursor;

pub(crate) struct MusicCheckpoint {
    pub(crate) streams: [Option<StreamCheckpoint>; 3],
    pub(crate) current: Option<usize>,
    pub(crate) fade: Option<(u32, u32)>,
    pub(crate) pending: Option<Request>,
    pub(crate) last_command: u64,
}

pub(crate) struct StreamCheckpoint {
    pub(crate) id: MusicId,
    pub(crate) position: u32,
    pub(crate) outgoing_gain: f32,
}

impl Music {
    pub(in crate::mix) fn checkpoint(&self) -> MusicCheckpoint {
        MusicCheckpoint {
            streams: self.streams.each_ref().map(|slot| {
                slot.as_ref().map(|stream| StreamCheckpoint {
                    id: stream.id,
                    position: stream.cursor.position(),
                    outgoing_gain: stream.outgoing_gain,
                })
            }),
            current: self.current,
            fade: self.fade.as_ref().map(|fade| (fade.elapsed, fade.length)),
            pending: self.pending,
            last_command: self.last_command,
        }
    }

    pub(in crate::mix) fn restore(&mut self, checkpoint: MusicCheckpoint, underruns: u64) {
        self.streams = checkpoint.streams.map(|slot| {
            slot.map(|saved| {
                let track = self.tracks.get(saved.id).expect("saved track was uploaded");
                let layout = track.layout();
                let bytes = track.bytes();
                let cursor = Cursor::seek(layout, bytes, saved.position)
                    .expect("saved position is in the complete track");
                let loop_cursor = layout
                    .loop_point()
                    .filter(|&point| point <= saved.position)
                    .and_then(|point| Cursor::seek(layout, bytes, point));
                Stream {
                    id: saved.id,
                    layout,
                    cursor,
                    loop_cursor,
                    outgoing_gain: saved.outgoing_gain,
                }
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
