//! What a listener would say of a stereo mix at 48 kHz.
//!
//! A [`Recorder`] is given each frame of a mix with its sources apart. Its [`Report`] says how loud
//! the mix was as the broadcast standard measures it, where it was limited or silent, and of each
//! sound how loud it was, on which side, and how much of it came through what else was sounding.
//! [`wav`] keeps the sound and the report in one file. Nothing here opens a device, knows a game or
//! draws a picture.

pub mod meter;
mod recorder;
pub mod recording;
mod report;
mod spectrum;
pub mod wav;
mod words;

pub use recorder::{Fact, Kind, Recorder, Soundless, Told};
pub use report::{Limited, Loudest, Missed, Played, Report, Sound, Span, Where};
pub use spectrum::{Columns, columns};

/// Frames a second, as every mix of Thrum has them.
pub const RATE: u32 = 48_000;

/// The level of silence in this crate's reports, in LUFS or decibels. The standard has none lower.
pub const SILENCE: f32 = -70.0;

/// Mean square to decibels, and no lower than [`SILENCE`] less 30.
#[must_use]
pub fn decibels(power: f64) -> f32 {
    #[expect(clippy::cast_possible_truncation, reason = "a level in decibels")]
    let level = (10.0 * power.max(1e-10).log10()) as f32;
    level
}
