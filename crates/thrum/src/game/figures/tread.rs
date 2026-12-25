//! The feet of one figure as they come down, and what they come down on.
use glam::{Quat, Vec3};
use thrum_animation::{Body, Locomotion, Support, Tier};

use super::{host::Place, stage::Stage};
use crate::{Entity, Footstep, Layers, num, vec3};

/// A foot that was off the ground for less than this did not leave it, in seconds.
const OFF: f32 = 0.06;
/// A foot that comes down so soon after a figure lands came down with it, in seconds.
const LANDS: f32 = 0.15;

#[derive(Clone)]
pub(super) struct Tread {
    pub(super) who: Entity,
    /// How long each foot has been off the ground, in seconds.
    off: Vec<f32>,
    /// How fast it last came down through the air, in metres a second, and how long ago it landed.
    fell: [f32; 2],
    steps: Vec<Footstep>,
}

impl Tread {
    /// For so many feet that are down.
    pub(super) fn new(who: Entity, feet: usize) -> Self {
        Self {
            who,
            off: vec![0.0; feet],
            fell: [0.0, LANDS],
            steps: Vec::new(),
        }
    }

    /// Go on by one tick. A body that a clip has `whole` takes no steps.
    pub(super) fn step(
        &mut self,
        (body, rig, tier): (&Body, &Locomotion, Tier),
        stage: &Stage,
        (place, layers): (&Place, Option<&Layers>),
        [falls, speed]: [f32; 2],
        (heading, whole, dt): (f32, bool, f32),
    ) {
        self.fell = match place.support {
            Support::Air => [falls.max(0.0), 0.0],
            _ => [self.fell[0], self.fell[1] + dt],
        };
        for foot in 0..self.off.len() {
            let held = (tier == Tier::Near)
                .then(|| body.stands_on(foot).map(|held| held.place))
                .flatten();
            let down = match tier {
                Tier::Near => held.is_some(),
                _ => {
                    place.support == Support::Ground
                        && rig.set().contact(body.playing(), foot).down(body.phase())
                }
            };
            if !down && !whole {
                self.off[foot] += dt;
                continue;
            }
            let off = std::mem::take(&mut self.off[foot]);
            if off < OFF || whole || place.support == Support::Held {
                continue;
            }
            let at = held.unwrap_or(place.at);
            let (normal, under) = stage.under(layers, at);
            let fell = if self.fell[1] < LANDS {
                self.fell[0]
            } else {
                0.0
            };
            let vector = |of: Vec3| {
                let [x, y, z] = of.to_array().map(num);
                vec3(x, y, z)
            };
            self.steps.push(Footstep {
                who: self.who,
                foot,
                place: vector(at),
                normal: vector(normal),
                facing: vector(Quat::from_rotation_y(heading) * Vec3::NEG_Z),
                speed: num(speed),
                fell: num(fell),
                under,
            });
        }
    }

    /// Give the feet that came down since the last asking.
    pub(super) fn take(&mut self, into: &mut Vec<Footstep>) {
        into.append(&mut self.steps);
    }
}
