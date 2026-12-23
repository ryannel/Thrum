//! Registration, support, clock and work are independent observations.
//! A flow evaluation for another reach does not register this chart.
use crate::WaterReport;
use thrum_water_model::{BodyKind, Map, MapSample};

/// Local explanation for a surveyed chart's current-driven chop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BandSupport {
    /// No water of this chart above the bed at this position.
    Dry,
    /// An intentional plain chart carries current alone. Use [Map::add_river]
    /// with the matching first sample to drive the two flow bands here.
    CurrentOnly,
    /// The map has disabled registered rivers.
    RiversOff,
    /// Install flow bands before preparing the contribution.
    NoBands,
    /// The installed bands are switched off.
    BandsOff,
    /// Both local gains are zero before depth limiting.
    ZeroGains,
    /// The local water column cannot support the requested chop.
    DepthLimited,
    /// This point can carry chop. Visibility and cadence decide when
    /// the device evaluates the shared field.
    Available,
}

impl BandSupport {
    /// What the game changes to get chop here. None when the point needs no change:
    /// it is dry, too shallow for the chop, or already carries it.
    #[must_use]
    pub const fn correction(self) -> Option<&'static str> {
        match self {
            Self::CurrentOnly => Some(
                "chart has no river: call Map::add_river with the chart's own first sample before Water::mapped",
            ),
            Self::RiversOff => Some("rivers are switched off: call Map::set_rivers_enabled(true)"),
            Self::NoBands => Some(
                "map has no flow bands: call Map::set_flow_bands(Some(..)) before Water::mapped",
            ),
            Self::BandsOff => {
                Some("flow bands are switched off: call Map::set_flow_bands_enabled(true)")
            }
            Self::ZeroGains => {
                Some("both surveyed gains are zero here: supply FlowSample::gains for this cell")
            }
            Self::Dry | Self::DepthLimited | Self::Available => None,
        }
    }
}

/// A point read on the supplied map paired with the latest accepted view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurveyedFlow {
    /// Body index in the supplied map.
    pub body: usize,
    /// Registered river and chart indices, independent of wetness.
    pub registration: Option<(usize, usize)>,
    /// Configured and enabled at the map, independent of registration.
    pub bands_enabled: bool,
    /// This chart's local wet point, including level, depth and velocity.
    pub wet: Option<MapSample>,
    /// Local input gains including joins, before the depth limit.
    pub input_gains: [f64; 2],
    /// Local gains after switches and the shared depth limit.
    pub gains: [f64; 2],
    /// Local support, independent of scheduling.
    pub support: BandSupport,
    /// Last submitted display time in water seconds.
    pub seconds: Option<f64>,
    /// Signed time since the preceding submission. Zero means held.
    pub elapsed: Option<f64>,
    /// Shared device evaluation on that view. No value before submission
    /// or without a prepared field. A cadence skip can reuse valid chop.
    pub evaluated: Option<bool>,
}

impl WaterReport {
    /// Inspect a surveyed chart without preparing a device probe. Supply
    /// the displayed map and its four wind height variances in square metres.
    /// Returns no value for an invalid point, variance or chart identifier.
    #[must_use]
    pub fn surveyed_flow(
        &self,
        map: &Map,
        body: usize,
        point: [f64; 2],
        wind: [f64; 4],
    ) -> Option<SurveyedFlow> {
        if !matches!(map.body(body)?.kind, BodyKind::Chart(_))
            || point.iter().any(|v| !v.is_finite())
            || wind.iter().any(|v| !v.is_finite() || *v < 0.)
        {
            return None;
        }
        let registration = map.river_of(body);
        let wet = map.sample(point).filter(|s| s.body == body && s.depth > 0.);
        let input_gains = wet.map_or([0.; 2], |_| map.flow(body, point).0);
        let gains = wet.map_or([0.; 2], |m| map.layer_gains(wind, point, m).1);
        let bands_enabled = map.flow_bands_enabled();
        let support = if registration.is_some() && !map.rivers_enabled() {
            BandSupport::RiversOff
        } else if wet.is_none() {
            BandSupport::Dry
        } else if registration.is_none() {
            BandSupport::CurrentOnly
        } else if map.flow_bands().is_none() {
            BandSupport::NoBands
        } else if !bands_enabled {
            BandSupport::BandsOff
        } else if input_gains.iter().all(|v| *v == 0.) {
            BandSupport::ZeroGains
        } else if gains.iter().all(|v| *v == 0.) {
            BandSupport::DepthLimited
        } else {
            BandSupport::Available
        };
        Some(SurveyedFlow {
            body,
            registration,
            bands_enabled,
            wet,
            input_gains,
            gains,
            support,
            seconds: self.water_seconds,
            elapsed: self
                .water_seconds
                .zip(self.prior_water_seconds)
                .map(|(now, before)| now - before),
            evaluated: self.flow_bands_ran,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests;
