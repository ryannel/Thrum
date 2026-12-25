//! What a place gives back of the sounds in it, as the game says it.

/// The echo of a place, for every placed sound in it. A sound with no place stays dry.
///
/// The place is never traced. Its nearest wall answers first, after the time a sound takes to go
/// there and back, five more answers follow from their own sides, and a tail dies away behind them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Echo {
    /// Metres to the nearest wall or slope, from 1 to 170. The first answer comes `2 * size / 343`
    /// seconds after the sound.
    pub size: f32,
    /// The gain of the first answer, from 0 to 1, against the same sound beside the listener.
    pub answers: f32,
    /// How loud the whole tail is against the sound that it is the tail of, from 0 to 1.
    pub wash: f32,
    /// Seconds in which the tail falls by 60 decibels, from 0.1 to 10.
    pub tail: f32,
    /// Hertz above which the first answer loses its treble. Later ones lose more.
    pub treble: f32,
    /// How far an answer is spread out in time, from 0 for a bare wall to 1 for a wooded slope.
    pub ragged: f32,
}

impl Echo {
    pub(crate) fn valid(self) -> bool {
        (1.0..=LARGEST).contains(&self.size)
            && [self.answers, self.wash, self.ragged]
                .into_iter()
                .all(|share| (0.0..=1.0).contains(&share))
            && (0.1..=10.0).contains(&self.tail)
            && (100.0..=20_000.0).contains(&self.treble)
    }
}

/// The largest place, in metres. Its first answer comes after a second.
pub(crate) const LARGEST: f32 = 170.0;
