//! Hydrostatic law shared by the launch's stations.
use super::{Hull, shell};
use std::sync::LazyLock;
use thrum_water_model::DisplacementCurve;

pub(in crate::floating) struct Loading {
    curve: DisplacementCurve,
    volume: f64,
    pub(in crate::floating) level: f64,
    pub(in crate::floating) head: f64,
    pub(in crate::floating) buoyancy_height: f64,
}

pub(in crate::floating) static CRAFT: LazyLock<Loading> = LazyLock::new(|| {
    let curve = DisplacementCurve::new(&shell::geometry(super::KEEL)).expect("closed launch shell");
    let volume = Hull::Craft.mass() / f64::from(thrum_water::interaction::DENSITY);
    let (level, area) = curve.waterline(volume).expect("floating load");
    // Integrating volume over height gives the first moment of depth.
    let buoyancy_height = level - curve.at(level).integral / volume;
    Loading {
        curve,
        volume,
        level,
        head: volume / area,
        buoyancy_height,
    }
});

impl Loading {
    pub(in crate::floating) fn lift(&self, immersion: f64) -> f64 {
        self.curve.at(immersion).volume / self.volume
    }

    pub(in crate::floating) fn work(&self, immersion: f64) -> f64 {
        self.curve.at(immersion).integral / self.volume
    }
}
