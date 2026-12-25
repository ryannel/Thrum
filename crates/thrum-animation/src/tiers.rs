//! View-local size decisions and reduced-rate sampling in clip time.
use crate::{ClipPhase, Locomotion, Pose, sample::sample};
use thrum_asset::animation::LoopRole;

/// The richest request wins across all views.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Tier {
    /// Vertex-stage texture lookup.
    #[default]
    Far,
    /// Interpolated loop without ground or planted feet.
    Mid,
    /// Full body pose.
    Near,
}

impl Tier {
    /// Update one view from projected diameter in pixels. Keep the old
    /// request within a ten percent band around 96 and 160 pixels.
    #[must_use]
    pub fn select(self, pixels: f32) -> Self {
        let boundary = |tier, edge: f32| edge * if self >= tier { 0.9 } else { 1.1 };
        if pixels >= boundary(Self::Near, 160.0) {
            Self::Near
        } else if pixels >= boundary(Self::Mid, 96.0) {
            Self::Mid
        } else {
            Self::Far
        }
    }
}

/// Tick-stepped tier hysteresis for one instance across its active views.
///
/// Advance once per published tick with [`Self::advance`] and query at a
/// presentation fraction with [`Self::sample`], which does not mutate the
/// retained hysteresis state. A view absent from a tick drops back to
/// [`Tier::Far`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TierState {
    views: Vec<(u64, Tier)>,
    next: Vec<(u64, Tier)>,
}

impl TierState {
    /// Hysteresis tier currently retained for `view`, or [`Tier::Far`] when
    /// that view did not see the instance on the last advanced tick.
    #[must_use]
    pub fn tier_for(&self, view: u64) -> Tier {
        self.views
            .iter()
            .find(|&&(id, _)| id == view)
            .map_or(Tier::Far, |&(_, tier)| tier)
    }

    /// Richest tier currently retained across all active views.
    #[must_use]
    pub fn richest(&self) -> Tier {
        self.views
            .iter()
            .fold(Tier::Far, |best, &(_, tier)| best.max(tier))
    }

    /// Advance every view's hysteresis state for one published tick and return
    /// the richest tier requested.
    pub fn advance(&mut self, views: impl IntoIterator<Item = (u64, f32)>) -> Tier {
        self.next.clear();
        let mut richest = Tier::Far;
        for (view, pixels) in views {
            let tier = self.tier_for(view).select(pixels);
            if let Some((_, existing)) = self.next.iter_mut().find(|(id, _)| *id == view) {
                *existing = (*existing).max(tier);
            } else {
                self.next.push((view, tier));
            }
            richest = richest.max(tier);
        }
        std::mem::swap(&mut self.views, &mut self.next);
        richest
    }

    /// Evaluate the richest tier at a presentation fraction without mutating
    /// the tick-stepped hysteresis state.
    #[must_use]
    pub fn sample(&self, views: impl IntoIterator<Item = (u64, f32)>) -> Tier {
        let mut richest = Tier::Far;
        for (view, pixels) in views {
            richest = richest.max(self.tier_for(view).select(pixels));
        }
        richest
    }

    /// Reset all retained view tiers back to [`Tier::Far`].
    pub fn clear(&mut self) {
        self.views.clear();
        self.next.clear();
    }
}

/// A pair of adjacent local poses, retained per instance of a single rig.
#[derive(Clone, Default)]
pub struct MidPose {
    keys: [Option<ClipPhase>; 2],
    poses: [Pose; 2],
}

impl MidPose {
    /// Interpolate between samples at 24 per clip second. Anchoring the
    /// samples in the clip makes skipped frames independent of draw cadence.
    pub fn interpolate(&mut self, rig: &Locomotion, at: ClipPhase, out: &mut Pose) {
        let clip = &rig.set().loops()[at.clip];
        let count = (clip.duration * 24.0).ceil().max(1.0);
        let cursor = at.phase * count;
        let row = cursor.floor();
        let key = |i: f32| ClipPhase {
            clip: at.clip,
            phase: if i >= count && clip.role() != LoopRole::Once {
                0.0
            } else {
                (i / count).min(1.0)
            },
        };
        let keys = [key(row), key(row + 1.0)];
        if self.keys[1] == Some(keys[0]) {
            self.keys.swap(0, 1);
            self.poses.swap(0, 1);
        }
        for (i, key) in keys.into_iter().enumerate() {
            if self.keys[i] != Some(key) {
                sample(rig, key.clip, key.phase, &mut self.poses[i]);
                self.keys[i] = Some(key);
            }
        }
        let [a, b] = &self.poses;
        let t = cursor - row;
        out.resize(rig.joint_count());
        for i in 0..rig.joint_count() {
            out.rotations[i] = a.rotations[i].lerp(b.rotations[i], t).normalize();
            out.translations[i] = a.translations[i].lerp(b.translations[i], t);
            out.scales[i] = a.scales[i].lerp(b.scales[i], t);
        }
        out.globals(rig.parents());
    }
}
