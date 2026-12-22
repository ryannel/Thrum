use crate::{Precipitation, PrecipitationSample};
use thrum_cloud_model::{FrontFrame, State};

/// Incident liquid precipitation over one world tick. Both sources use
/// identical physical units. Sampling never advances the provider.
#[derive(Clone, Copy, Debug)]
pub enum RainSource<'a> {
    /// Constant over the supplied region.
    Authored(Precipitation),
    /// Committed front for the interval. A missed publication stays missing.
    Front(Option<(&'a FrontFrame, &'a State)>),
}

impl RainSource<'_> {
    /// Sample at a world point in metres before any shelter or projection.
    pub fn sample(self, point: [f64; 3], tick: u64) -> PrecipitationSample {
        if !point.iter().all(|v| v.is_finite()) {
            return PrecipitationSample::Outside;
        }
        match self {
            Self::Front(None) => PrecipitationSample::Unavailable,
            Self::Front(Some((frame, state))) => frame.precipitation(point, state, tick),
            Self::Authored(value)
                if value.flux.is_finite()
                    && value.flux >= 0.0
                    && value.velocity.iter().all(|v| v.is_finite())
                    && value.velocity[1] < 0.0 =>
            {
                PrecipitationSample::Valid(value)
            }
            Self::Authored(_) => PrecipitationSample::Unsupported,
        }
    }
}
