use super::{Fade, LayerGain, Music, Request, Selection, Stream};
use thrum_audio_format::{MAX_MUSIC_LAYERS, qoa::Cursor};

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
                let bytes = stream.selection.track.get().data.bytes();
                stream.cursors = seek_cursors(stream.layout, bytes, saved.position);
                stream.loop_cursors = stream
                    .layout
                    .loop_point()
                    .filter(|&point| point <= saved.position)
                    .map(|point| seek_cursors(stream.layout, bytes, point));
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

fn seek_cursors(
    layout: thrum_audio_format::MusicLayout,
    bytes: &[u8],
    position: u32,
) -> [Cursor; MAX_MUSIC_LAYERS] {
    std::array::from_fn(|layer| {
        if layer < layout.layers() {
            Cursor::seek_layer(layout, bytes, layer, position)
                .expect("saved position is in the uploaded track")
        } else {
            Cursor::default()
        }
    })
}
