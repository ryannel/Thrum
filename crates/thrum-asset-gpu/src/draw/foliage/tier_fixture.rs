//! Device-free fixture: the production tier index over a stand's batches, and one view's
//! projected heights, as `Tiers` stages them.

use super::select::TierFrame;
use crate::foliage::{
    DetailThresholds, FoliageDetailBand, FoliageInstance, PlantTier, RadialView, TierIndex,
    TierSource,
};

/// The tiers of a stand drawn by the given batches, in order.
pub(super) struct Ladder {
    pub(super) index: TierIndex,
    pub(super) tiers: Vec<Vec<PlantTier>>,
}

impl Ladder {
    pub(super) fn new(batches: &[(&[FoliageInstance], TierSource)]) -> Self {
        let (index, tiers) = TierIndex::build(batches.iter().copied()).expect("valid tiers");
        Self { index, tiers }
    }

    /// One view's frame. The projected heights live as long as the test.
    pub(super) fn frame(&self, radial: Option<RadialView>) -> TierFrame<'_> {
        let mut proj = Vec::new();
        self.index.project(radial, &mut proj);
        TierFrame {
            index: &self.index,
            proj: Vec::leak(proj),
        }
    }
}

pub(super) fn geometry(band: FoliageDetailBand) -> TierSource {
    TierSource::Geometry {
        band,
        crossover_px: None,
        dispersion: None,
    }
}

/// A crown impostor topped at `t.transition_high_px`, crossing over across the transition band.
pub(super) fn impostor(t: DetailThresholds, crown_m: f32, pivot_y_m: f32) -> TierSource {
    TierSource::Impostor {
        max_proj_px: t.transition_high_px,
        hysteresis_px: t.hysteresis_px,
        transition_band_px: (t.transition_low_px, t.transition_high_px),
        crown_height_m: crown_m,
        crown_pivot_y_m: pivot_y_m,
    }
}
