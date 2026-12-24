//! Cloth for the eye, in the arithmetic of the rules: a net of points that swings on somebody who
//! moves, and stays outside their limbs.
//!
//! A [`Net`] says what a cloth is made of and never changes. A [`Cloth`] is where its points are.
//! Each tick [`Cloth::step`] takes the [`Wearer`] as it stands at that tick, and the same wearers
//! end on the same bits everywhere.

mod cloth;
mod error;
mod limb;
mod net;

pub use cloth::{Cloth, Fabric, Wearer, Went};
pub use error::NetError;
pub use limb::{Limb, Touch};
pub use net::{Length, Net, NetParts, Share};

/// Sub-steps in a second of a net whose points are 6 cm apart.
pub const FULL_PACE: i32 = 480;
/// Sub-steps in a second of a net whose points are 10 cm apart.
pub const COARSE_PACE: i32 = 240;
