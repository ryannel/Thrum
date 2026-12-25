//! How a 3D picture is metered and governed on a device. The sky host and the Game SDK take both
//! from here, so that a game looks the same through either. What the picture is made of is its
//! [`Look`].

use std::time::Duration;

use thrum_render::{
    error::RenderError,
    governor::{DisplayRecord, ThermalState},
    look::{Look, Sampling},
    runtime::{FrameHost, FrameWorld, SceneSource},
    synthetic::{Reconstruction, SyntheticView},
};

use crate::GameError;

/// The exposure of a picture whose lighting has no meter.
pub const FALLBACK_EXPOSURE: f32 = 1.0 / 16_000.0;
/// Sunlight above the air, in lux.
pub const SOLAR_LUX: f32 = 127_000.0;
/// The most light the meter adapts to, in EV at ISO 100. Full sunlight is about 15.
const BRIGHTEST_EV: f32 = 18.0;
/// The far plane of an outdoor view, in metres.
pub const FAR_M: f32 = 30_000.0;

/// Start the governor on a prepared host, when the look asks for it. The host's window, canvas or
/// phone then tells it the display's rate and its heat. `reconstruction` is what the look's sampling
/// chose for the device.
/// # Errors
/// Refuses a scene the governor cannot scale.
pub fn govern<W: FrameWorld, V: SceneSource<W::Page>>(
    look: &Look,
    reconstruction: Reconstruction,
    host: &mut FrameHost<W, V>,
) -> Result<(), GameError> {
    let display = DisplayRecord {
        interval: Duration::from_secs_f64(1.0 / 60.0),
        thermal: ThermalState::Nominal,
    };
    let started = look.sampling != Sampling::Governed
        || reconstruction == Reconstruction::Off
        || host.govern(display, look.gives_way);
    started.then_some(()).ok_or_else(|| {
        GameError::InvalidScene("a governed picture needs temporal render-scale support".into())
    })
}

/// Meter a view by the daylight that falls on level ground, and darken it below daylight so that
/// twilight reads dim. `darkest` is the least light the meter adapts to, in EV at ISO 100. The
/// compensation comes after the meter's limits, so each stop of it is a stop of the picture.
/// # Errors
/// Refuses a compensation or a `darkest` outside −24 to 24 EV.
pub fn meter_daylight(
    view: &SyntheticView,
    compensation_ev: f32,
    darkest: f32,
) -> Result<SyntheticView, RenderError> {
    let [least, most] = [darkest, BRIGHTEST_EV].map(|bound| bound - compensation_ev);
    view.with_incident_exposure(compensation_ev, least, most)?
        .with_low_light_adaptation()
}
