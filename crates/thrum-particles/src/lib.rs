//! Airborne particles from committed ticks. Each draw samples its own display
//! time. Only the births are submitted state.
mod birth;
mod gpu;
mod history;
mod motion;
mod ring;

pub use birth::{Appearance, Birth, Kind, Particle, Spread};
pub use gpu::{BUDGET, Particles, Report};
pub use history::{Emitter, Error, History, Source, Status};
pub use motion::{Motion, age_seconds};
pub use ring::Record;
