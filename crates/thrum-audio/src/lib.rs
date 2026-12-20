//! Deterministic 48 kHz stereo audio mixing with no device required.
mod buses;
mod handle;
mod lease;
mod mix;
pub mod output;
mod record;
mod rooms;
pub use rooms::{RoomConfig, RoomPath, RoomScene};
mod samples;
mod spatial;
mod tracks;
mod types;

pub mod diagnostics;

#[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
mod module;

#[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
mod web;

pub use buses::{Bus, Buses, Ducking};
pub use handle::Handle;
pub use mix::Mix;
pub use types::{
    Config, EmitterId, Error, Fate, Listener, MusicId, Outcome, Place, Play, PlayNumber, Record,
    SoundId, VoiceSettings, Volumes,
};

pub use thrum_audio_format::SAMPLE_RATE;
