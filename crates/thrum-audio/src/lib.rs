//! Deterministic 48 kHz stereo audio mixing with no device required.
mod handle;
mod mix;
pub mod output;
mod record;
mod samples;
mod spatial;
mod tracks;
mod types;

pub mod diagnostics;

#[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
mod module;

pub use handle::Handle;
pub use mix::Mix;
pub use types::{
    Config, EmitterId, Error, Fate, Listener, MusicId, Outcome, Place, Play, PlayNumber, Record,
    SoundId, VoiceSettings, Volumes,
};

pub use thrum_audio_format::SAMPLE_RATE;
