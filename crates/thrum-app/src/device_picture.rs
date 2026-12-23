//! How a 3D picture is reconstructed, metered and governed on a device. The sky host and the
//! Game SDK take both from here, so that a game looks the same through either.

use std::time::Duration;

use thrum_render::{
    capabilities::{DeviceCapabilities, Recipe},
    error::RenderError,
    governor::{DisplayRecord, ThermalState},
    runtime::{FrameHost, FrameWorld, SceneSource},
    synthetic::{Reconstruction, SyntheticView},
};

use crate::GameError;

/// The exposure of a picture whose lighting has no meter.
pub const FALLBACK_EXPOSURE: f32 = 1.0 / 16_000.0;
/// Sunlight above the air, in lux.
pub const SOLAR_LUX: f32 = 127_000.0;
/// The far plane of an outdoor view, in metres.
pub const FAR_M: f32 = 30_000.0;

/// What a device draws a 3D picture with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DevicePicture {
    /// How samples of several pictures become one.
    pub reconstruction: Reconstruction,
    /// Whether the quality governor holds the picture rate.
    pub governed: bool,
}

impl DevicePicture {
    /// The best picture for the device: Apple's own reconstruction under the governor on an
    /// Apple GPU, and temporal upsampling everywhere else.
    #[must_use]
    pub fn best(capabilities: &DeviceCapabilities) -> Self {
        let apple = capabilities.recipe() == Ok(Recipe::AppleTile);
        Self {
            reconstruction: if apple {
                Reconstruction::MetalFx
            } else {
                Reconstruction::Taau
            },
            governed: apple,
        }
    }

    /// Ask a view for this reconstruction and the camera jitter it needs.
    #[must_use]
    pub fn reconstruct(self, view: &SyntheticView, extent: [u32; 2]) -> SyntheticView {
        match self.reconstruction {
            Reconstruction::MetalFx => view.with_metalfx().with_jitter_sequence(0, extent),
            Reconstruction::Taau => view
                .with_reconstruction(true)
                .with_jitter_sequence(0, extent),
            Reconstruction::Off | Reconstruction::Reference => *view,
        }
    }

    /// Start the governor on a prepared host, for the device it governs.
    /// # Errors
    /// Refuses a scene the governor cannot scale.
    pub fn govern<W: FrameWorld, V: SceneSource<W::Page>>(
        self,
        host: &mut FrameHost<W, V>,
    ) -> Result<(), GameError> {
        let started = !self.governed
            || host.enable_governor(DisplayRecord {
                interval: Duration::from_secs_f64(1.0 / 60.0),
                thermal: ThermalState::Nominal,
            });
        started.then_some(()).ok_or_else(|| {
            GameError::InvalidScene(
                "the Apple quality governor needs temporal render-scale support".into(),
            )
        })
    }
}

/// Meter a view by the daylight that falls on level ground, and darken it below daylight so that
/// twilight reads dim. `darkest` is the least light the meter adapts to, in EV at ISO 100.
/// # Errors
/// Refuses a compensation or a bound outside −24 to 24 EV.
pub fn meter_daylight(
    view: &SyntheticView,
    compensation_ev: f32,
    darkest: f32,
) -> Result<SyntheticView, RenderError> {
    view.with_incident_exposure(compensation_ev, darkest, 18.0)?
        .with_low_light_adaptation()
}
