//! Deterministic 48 kHz stereo audio mixing with no device required.
mod apart;
mod buses;
mod echo;
pub use echo::Echo;
mod handle;
mod lease;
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

#[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
mod web;

pub use apart::{Ear, Source};
pub use buses::{Bus, Buses, Ducking};
pub use handle::{Handle, music_join, music_layer_names, sound_frames};
pub use mix::Mix;
pub use spatial::{
    DEFAULT_FORWARD, HEADPHONE_HISTORY_FRAMES, HEADPHONE_TAPS_PER_EAR, HeadphoneFallback,
    HeadphoneSupport, HeadphoneUnavailable, MAX_ITD_FRAMES, PINNA_ALPHA, PINNA_CENTER_LAG,
    PINNA_FRONT_LAG, PINNA_REAR_LAG, SpatialConfig, SpatialMode,
};
pub use types::{
    BlockFeed, Config, CrowdConfig, EmitterId, Error, Fate, Listener, MusicId, Outcome, Place,
    Play, PlayNumber, ProgressiveStatus, Record, SoundId, VoiceSettings, Volumes,
};

pub use thrum_audio_format::SAMPLE_RATE;
