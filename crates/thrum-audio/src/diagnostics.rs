//! Silent, frame-addressed proofs for the mix and its future output adapters.

mod layered;
mod reference;
mod turning;

pub use layered::{LAYER_NAMES, layer_fixture_sample, layered_fixture, single_layer_fixture};

pub use reference::{Digest, ReferenceRun};
pub use turning::TurningRun;

pub(crate) const REFERENCE_PRODUCTS: [&[u8]; 4] = [
    include_bytes!("../tests/fixtures/audio/effect.sound"),
    include_bytes!("../tests/fixtures/audio/track-a.music"),
    include_bytes!("../tests/fixtures/audio/track-b.music"),
    include_bytes!("../tests/fixtures/audio/track-c.music"),
];
