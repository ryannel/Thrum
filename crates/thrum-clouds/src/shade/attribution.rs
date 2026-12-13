//! Diagnostic in-run cost attribution. With the `cloud cost attribution` knob
//! set, the cloud sources outside the sky march switch off one at a time for
//! [`TICKS`] ticks each, in [`ARMS`] order, so machine load cancels between
//! arms of one run. Never a governor step; production leaves it at zero.
//!
//! With the knob at 3 the sky march's own sources switch off instead, one
//! more each [`MARCH_TICKS`] ticks, in [`MARCH_ARMS`] order (WP47.1).

use super::{Shade, quality::ATTRIBUTION};
use thrum_render::contribution::ContributionFrame;

/// Ticks each arm holds.
pub(crate) const TICKS: u64 = 60;

/// One source switched off, or none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CostArm {
    /// Every source runs.
    Production,
    /// Land and mixed blocks are not traced or kept.
    NoLandRays,
    /// The resolve does not run; compose reads the retained history.
    NoResolve,
    /// The compose pass draws nothing (its attachments still load and store).
    NoCompose,
    /// The weather map is not updated.
    HeldWeatherMap,
    /// No Sun-path level is updated.
    HeldSunPath,
    /// The weather volume's fine and coarse levels are not filled.
    NoVolumeFill,
    /// No cloud pass runs or draws, leaving the rise in shared passes.
    NoCloudPasses,
    /// Land and mixed blocks are traced in every frame, as before WP44.
    LandEveryFrame,
}

/// The cycle the knob runs, by `(tick / TICKS) % ARMS.len()`.
pub(crate) const ARMS: [CostArm; 9] = [
    CostArm::Production,
    CostArm::NoLandRays,
    CostArm::NoResolve,
    CostArm::NoCompose,
    CostArm::HeldWeatherMap,
    CostArm::HeldSunPath,
    CostArm::NoVolumeFill,
    CostArm::NoCloudPasses,
    CostArm::LandEveryFrame,
];

/// Ticks each march arm holds.
pub(crate) const MARCH_TICKS: u64 = 120;

/// The view march's sources, each arm after the formation arm removing one
/// more than the last. The trace reads the arm's word from the fourth volume
/// word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarchArm {
    /// The production march.
    Production,
    /// The production march with the formation bounds, not the page tables,
    /// as its empty-space traversal.
    FormationBounds,
    /// Each lit sample takes a constant source: no light reads or arithmetic.
    ConstantLighting,
    /// Also no erosion reads: thresholds at their means, no detail noise.
    NoErosionReads,
    /// Also no level or page reads: the march traverses and steps only.
    NoDensityReads,
    /// The march is skipped; only each ray's fixed work remains.
    MarchSkipped,
}

/// The cycle the knob's value 3 runs, by `(tick / MARCH_TICKS) % len`.
pub(crate) const MARCH_ARMS: [MarchArm; 6] = [
    MarchArm::Production,
    MarchArm::FormationBounds,
    MarchArm::ConstantLighting,
    MarchArm::NoErosionReads,
    MarchArm::NoDensityReads,
    MarchArm::MarchSkipped,
];

impl MarchArm {
    /// The arm the cycle selects at a world tick.
    #[must_use]
    pub(crate) fn at(tick: u64) -> Self {
        MARCH_ARMS[usize::try_from(tick / MARCH_TICKS).unwrap_or(0) % MARCH_ARMS.len()]
    }

    /// The word the trace reads.
    #[must_use]
    pub(crate) fn word(self) -> f32 {
        match self {
            Self::Production => 0.0,
            Self::ConstantLighting => 1.0,
            Self::NoErosionReads => 2.0,
            Self::NoDensityReads => 3.0,
            Self::MarchSkipped => 4.0,
            Self::FormationBounds => 5.0,
        }
    }
}

impl CostArm {
    /// The arm the cycle selects at a world tick.
    #[must_use]
    pub(crate) fn at(tick: u64) -> Self {
        ARMS[usize::try_from(tick / TICKS).unwrap_or(0) % ARMS.len()]
    }

    pub(crate) fn traces_land(self) -> bool {
        !matches!(self, Self::NoLandRays | Self::NoCloudPasses)
    }

    pub(crate) fn keeps_land_history(self) -> bool {
        self != Self::LandEveryFrame
    }
}

impl Shade {
    /// The arm this frame runs; production unless the knob cycles them.
    pub(super) fn cost_arm(&self, frame: &ContributionFrame) -> CostArm {
        if !matches!(self.attribution(frame), 1 | 2) {
            CostArm::Production
        } else {
            CostArm::at(frame.time.tick)
        }
    }

    /// The march arm this frame runs; production unless the knob is 3.
    pub(super) fn march_arm(&self, frame: &ContributionFrame) -> MarchArm {
        if self.attribution(frame) == 3 {
            MarchArm::at(frame.time.tick)
        } else {
            MarchArm::Production
        }
    }

    /// Whether every arm traces land in every frame, as before WP44, so one
    /// binary records the attribution before and after.
    pub(super) fn land_before(&self, frame: &ContributionFrame) -> bool {
        self.attribution(frame) == 2
    }

    fn attribution(&self, frame: &ContributionFrame) -> i64 {
        if frame.time.capture {
            return 0;
        }
        self.quality
            .knobs()
            .iter()
            .find(|knob| knob.name == ATTRIBUTION)
            .map_or(0, |knob| i64::from(knob.value))
    }
}
