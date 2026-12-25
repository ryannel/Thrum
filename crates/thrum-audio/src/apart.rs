//! Hearing each source of a mix apart from the others, for whoever measures it.

use crate::{EmitterId, MusicId, PlayNumber};

/// What a part of the mix came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// A sound that was played once.
    Play(PlayNumber),
    /// An emitter's loop, by [`EmitterId::number`].
    Emitter(u64),
    /// One layer of a track.
    Music(MusicId, usize),
    /// What the place gave back of every placed sound.
    Echo,
}

impl Source {
    /// A number of its own for each source of a mix.
    #[must_use]
    pub const fn key(self) -> u64 {
        match self {
            Self::Echo => 3,
            Self::Play(number) => number.0 << 2,
            Self::Emitter(number) => number << 2 | 1,
            Self::Music(track, layer) => (track.0 as u64) << 6 | (layer as u64) << 2 | 2,
        }
    }
}

/// Hears the mix with its sources apart, in [`Mix::pull_apart`](crate::Mix::pull_apart).
pub trait Ear {
    /// Whether the sources are told at all. The pull of a device leaves them out.
    const APART: bool = true;

    /// What one source adds to this frame, with the player's volumes and before the soft clip. The
    /// gain and low-pass that [`Buses`](crate::Buses) give a whole bus are not in it.
    fn source(&mut self, source: Source, frame: [f32; 2]);

    /// The whole of this frame before the soft clip, after its sources.
    fn whole(&mut self, frame: [f32; 2]);
}

impl Ear for () {
    const APART: bool = false;

    fn source(&mut self, _: Source, _: [f32; 2]) {}

    fn whole(&mut self, _: [f32; 2]) {}
}

/// An ear for one frame, which knows the volumes its sources reach the mix with.
pub(crate) struct Listening<'a, E> {
    pub(crate) ear: &'a mut E,
    pub(crate) scale: f32,
}

impl<E: Ear> Listening<'_, E> {
    pub(crate) fn source(&mut self, source: Source, frame: [f32; 2]) {
        self.ear
            .source(source, frame.map(|sample| sample * self.scale));
    }
}

impl EmitterId {
    /// The number that [`Source::Emitter`] names it by.
    #[must_use]
    pub const fn number(self) -> u64 {
        self.1
    }
}
