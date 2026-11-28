//! CPU proofs for the 48 kHz audio buffer and game-side handle.

mod allocations;
mod codec;
mod emitters;
mod gains;
mod interruption;
mod limits;
mod mix;
mod music;
#[cfg(target_os = "macos")]
mod output_open;
mod place;
mod record;
mod support;
