//! The ground of a 3D world as numbers.
//!
//! A [`Land`] is a grid of heights with the [`Soil`]s that lie on it. It has no GPU and knows no
//! picture. Its heights come from a grid, or from a function that is asked only where somebody
//! needs an answer, a [`Tile`] of 64 by 64 cells at a time. Collision and the picture read the same
//! tiles, so what is drawn near a player is what they stand on.
//!
//! Everything a rule can ask is worked out in [`Number`]s, so every machine finds the same ground.
//! A [`Page`] is what the picture is painted from: the same heights and soils, at any stride.
#![forbid(unsafe_code)]

mod land;
mod map;
mod noise;
mod page;
mod soil;
mod spread;
mod whole;

pub use land::{Fault, HeightRule, Heights, Land, Tile};
pub use map::{Map, MapError};
pub use noise::Noise;
pub use page::{Page, PageKey, PageWork, Paint, Texel};
pub use soil::{Mix, Patches, Soil};
pub use spread::spread;
pub use thrum_core::profile::Number;
pub use whole::{from_bytes, name, to_bytes};

/// Fingerprint of this crate's sources, for a match to compare machines by.
pub const SIMULATION_BUILD: &str = env!("THRUM_SIMULATION_BUILD");

/// Cells along a side of a [`Tile`] and of a [`Page`].
pub const TILE_CELLS: i32 = 64;
/// Heights along a side of a [`Tile`], both edges included.
pub const TILE_SIDE: i32 = TILE_CELLS + 1;

const fn n(value: i32) -> Number {
    // Every whole number here is far inside what a binary32 holds exactly.
    #[expect(
        clippy::cast_precision_loss,
        reason = "grid indices are far below 2^24"
    )]
    let value = value as f32;
    Number::literal(value)
}

/// A grid index that is known not to be negative.
fn index(value: i32) -> usize {
    usize::try_from(value).unwrap_or(0)
}

/// Nothing up to `low`, all from `high`, and an even rise with soft ends between.
fn ramp(value: Number, low: Number, high: Number) -> Number {
    if value <= low {
        return Number::ZERO;
    }
    if value >= high {
        return Number::ONE;
    }
    let t = (value - low) / (high - low);
    t * t * (n(3) - t * n(2))
}
