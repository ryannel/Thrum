//! A figure that is down, or gets up again: the pose its walk is changed for while it does.
use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use thrum_animation::{
    Locomotion, Pose,
    fallen::{Fallen, Limb},
    rise,
};

use crate::physics3d::{Lies, Shown};

/// What lies under all that a body does: its walk, its limbs where they fell, and its way up from
/// its front and from its back.
pub(super) const WALKS: u128 = 0;
const LIES: u128 = 1;
const RISES: [u128; 2] = [2, 3];

/// What one body lies or gets up with, at the start and at the end of the last tick.
#[derive(Clone, Default)]
pub(super) struct Falling {
    /// None until it first falls.
    limbs: Option<Arc<Fallen>>,
    lies: [Vec<Lies>; 2],
    /// How far into getting up it is, in seconds.
    rises: [f32; 2],
    /// Whether the last tick is the one in which it began to.
    began: bool,
    /// How it lay when it began to get up, about where it stands up.
    lay: Option<Arc<Pose>>,
    shown: Shown,
}

impl Falling {
    /// Take what the rules have at a tick, `dt` seconds after the last.
    pub(super) fn take(&mut self, shown: &Shown, rig: &Locomotion, front: f32, dt: f32) {
        let rises = matches!(shown, Shown::Rises { .. });
        self.began = rises && !matches!(self.shown, Shown::Rises { .. });
        if matches!((&self.shown, shown), (Shown::Up, Shown::Up)) {
            return;
        }
        if let Shown::Down(lies) = shown {
            if self.limbs.is_none() {
                self.limbs = Fallen::new(rig, front).map(Arc::new);
            }
            let fell = !matches!(self.shown, Shown::Down(_));
            self.lies.swap(0, 1);
            self.lies[1].clear();
            self.lies[1].extend_from_slice(lies);
            if fell {
                // It was not down a tick ago, and would have come to here from there.
                self.lies[0] = lies.iter().map(|lies| back(lies, dt)).collect();
            }
        } else {
            // It lies as it did until it begins to get up.
            let [before, last] = &mut self.lies;
            before.clone_from(last);
        }
        self.rises[0] = self.rises[1];
        self.rises[1] = match shown {
            Shown::Rises { seconds, .. } => *seconds,
            _ => self.rises[0] + dt,
        };
        if self.began {
            self.rises[0] = self.rises[1] - dt;
        }
        self.shown.clone_from(shown);
    }

    /// Whether it began to get up in the last tick, for which its rules put it where it is to stand.
    pub(super) fn began_to_rise(&self) -> bool {
        self.began
    }

    /// Keep how it lay, for the way up from there. `drawn` takes it from where it is to stand.
    pub(super) fn keep(&mut self, rig: (&Locomotion, f32), drawn: &Mat4) {
        let mut pose = Pose::default();
        let lay = self.pose(LIES, rig, 1.0, drawn, &mut pose);
        self.lay = lay.then(|| Arc::new(pose));
    }

    /// Whether it is on its feet.
    pub(super) fn is_up(&self) -> bool {
        matches!(self.shown, Shown::Up)
    }

    /// What lies under all that it does, by the name that its acts know it by.
    pub(super) fn under(&self) -> u128 {
        match self.shown {
            // A model without limbs stands where it would lie.
            Shown::Up => WALKS,
            Shown::Down(_) => self.limbs.as_ref().map_or(WALKS, |_| LIES),
            Shown::Rises { back, .. } => RISES[usize::from(back)],
        }
    }

    /// Pose it as it lies or gets up, `alpha` of the way through the last tick, when that is what
    /// `under` names. `drawn` is from the model's own space to the world's then.
    pub(super) fn pose(
        &self,
        under: u128,
        (rig, scale): (&Locomotion, f32),
        alpha: f32,
        drawn: &Mat4,
        pose: &mut Pose,
    ) -> bool {
        if under == LIES
            && let Some(limbs) = &self.limbs
            && self.lies.iter().all(|lies| lies.len() == limbs.limbs())
        {
            let [from, to] = &self.lies;
            let limb = |at: usize| {
                let turn = |lies: &Lies| Quat::from_array(lies.turn);
                let place = |lies: &Lies| Vec3::from_array(lies.at);
                Limb {
                    at: place(&from[at]).lerp(place(&to[at]), alpha),
                    turn: turn(&from[at]).slerp(turn(&to[at]), alpha),
                }
            };
            limbs.pose(rig, limb, (drawn, scale), pose);
            return true;
        }
        let Some(way) = RISES.iter().position(|&own| own == under) else {
            return false;
        };
        let [from, to] = self.rises;
        let seconds = from + (to - from) * alpha;
        rise::pose(rig, way == 1, seconds, self.lay.as_deref(), pose);
        true
    }
}

/// Where a limb was a tick before it was `lies`.
fn back(lies: &Lies, dt: f32) -> Lies {
    let [linear, angular] = lies.goes.map(Vec3::from_array);
    let turn = Quat::from_scaled_axis(-angular * dt) * Quat::from_array(lies.turn);
    Lies {
        at: (Vec3::from_array(lies.at) - linear * dt).to_array(),
        turn: turn.normalize().to_array(),
        ..*lies
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_figure_gets_up_for_as_long_as_the_rules_say() {
        assert!((crate::Ragdoll::RISE.num().float() - super::rise::SECONDS).abs() < 1e-6);
    }
}
