//! Silent, frame-addressed proofs for the mix and its future output adapters.

mod cost;
mod reference;

pub use cost::{FullPool, MovingEmitters};
pub use reference::{Digest, ReferenceRun};

pub(crate) const REFERENCE_PRODUCTS: [&[u8]; 4] = [
    include_bytes!("../tests/fixtures/audio/effect.sound"),
    include_bytes!("../tests/fixtures/audio/track-a.music"),
    include_bytes!("../tests/fixtures/audio/track-b.music"),
    include_bytes!("../tests/fixtures/audio/track-c.music"),
];
