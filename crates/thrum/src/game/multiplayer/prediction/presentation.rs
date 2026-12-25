use thrum_network::session::ControllerView;

use crate::{Entity, Pose2d, Pose3d, Transform2d, Transform3d};

use super::{Snapshot, whole::Whole};

#[derive(Clone, Copy, Default)]
struct Poses {
    two: Option<Pose2d>,
    three: Option<Pose3d>,
}

impl Poses {
    fn read(view: &ControllerView<Snapshot>) -> Self {
        let entity = view.current.entity;
        let cut = view.previous.entity != entity
            || view.previous.state.scene_entry != view.current.state.scene_entry
            || view.current.state.cuts.contains(&entity);
        let alpha = fraction(view);
        let two =
            view.current.columns.get::<Transform2d>().map(|at| {
                Pose2d::sample(*at, view.previous.columns.get().copied(), alpha, cut, cut)
            });
        let three =
            view.current.columns.get::<Transform3d>().map(|at| {
                Pose3d::sample(*at, view.previous.columns.get().copied(), alpha, cut, cut)
            });
        Self { two, three }
    }

    fn ease(self, from: Self, alpha: f32) -> Self {
        let two = self.two.map(|to| {
            let Some(from) = from.two.filter(|_| !to.cut) else {
                return to;
            };
            let delta = (to.turn - from.turn + std::f32::consts::PI)
                .rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            Pose2d {
                position: std::array::from_fn(|i| lerp(from.position[i], to.position[i], alpha)),
                turn: from.turn + delta * alpha,
                scale: lerp(from.scale, to.scale, alpha),
                cut: false,
            }
        });
        let three = self.three.map(|to| {
            let Some(from) = from.three.filter(|_| !to.cut) else {
                return to;
            };
            Pose3d {
                position: std::array::from_fn(|i| lerp(from.position[i], to.position[i], alpha)),
                rotation: from.rotation.interpolate(to.rotation, alpha),
                scale: lerp(from.scale, to.scale, alpha),
                cut: false,
            }
        });
        Self { two, three }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "playout fraction is within 0..=1"
)]
fn fraction(view: &ControllerView<Snapshot>) -> f32 {
    view.interpolation as f32
}

fn lerp(from: f32, to: f32, alpha: f32) -> f32 {
    from + (to - from) * alpha
}

#[derive(Default)]
pub(crate) struct Presentation {
    endpoint: Option<(Entity, u64)>,
    raw: Poses,
    shown: Poses,
    easing: Option<(Poses, f32)>,
    was_predicted: bool,
    #[cfg(feature = "play")]
    run: Option<Run>,
    /// The time that went by before the next picture and is counted already.
    passed: f32,
    /// How the screen shows a world that is all played ahead.
    pub(crate) whole: Whole,
}

/// The last tick of a character as its screen runs it, ahead of the match.
#[cfg(feature = "play")]
#[derive(Clone, Copy)]
pub(crate) struct Run {
    pub(crate) tick: u64,
    pub(crate) from: Transform3d,
    pub(crate) to: Transform3d,
    /// The picture's place between the two.
    pub(crate) alpha: f32,
    pub(crate) cut: bool,
    /// Counts the times the match put the character somewhere else than its screen had it.
    pub(crate) corrections: u64,
}

impl Presentation {
    pub(in crate::game::multiplayer) fn update(
        &mut self,
        view: Option<&ControllerView<Snapshot>>,
        corrected: bool,
    ) {
        let Some(view) = view.filter(|view| !view.current.failed) else {
            *self = Self {
                whole: std::mem::take(&mut self.whole),
                ..Self::default()
            };
            return;
        };
        let endpoint = (view.current.entity, view.current.state.scene_entry);
        if self.endpoint != Some(endpoint) {
            self.easing = None;
        } else if corrected || (!view.predicted && self.was_predicted) {
            self.easing = Some((self.shown, 0.0));
        }
        self.endpoint = Some(endpoint);
        self.raw = Poses::read(view);
        self.was_predicted = view.predicted;
        #[cfg(feature = "play")]
        {
            let corrections = self.run.map_or(0, |run| run.corrections);
            self.run = view.current.columns.get::<Transform3d>().map(|to| Run {
                tick: view.tick,
                from: view.previous.columns.get().copied().unwrap_or(*to),
                to: *to,
                alpha: fraction(view),
                cut: self.raw.three.is_some_and(|pose| pose.cut),
                corrections: corrections + u64::from(corrected),
            });
        }
        self.ease(0.0);
    }

    /// All of the world is played ahead from this tick on.
    pub(in crate::game::multiplayer) fn play_whole(&mut self, tick: u64) {
        self.update(None, false);
        self.whole.start(tick);
    }

    /// A picture is drawn, `dt` seconds after the last.
    pub(crate) fn draw(&mut self, dt: f32) {
        let passed = std::mem::take(&mut self.passed);
        self.whole.draw((dt - passed).max(0.0));
        self.ease(dt);
    }

    /// Time goes by in a test's match, where nobody need draw a picture and one takes no time.
    pub(in crate::game::multiplayer) fn pass(&mut self, dt: f32) {
        self.passed += dt;
        self.whole.draw(dt);
    }

    fn ease(&mut self, dt: f32) {
        self.shown = if let Some((from, elapsed)) = &mut self.easing {
            const SECONDS: f32 = 0.075;
            *elapsed += dt;
            let alpha = (*elapsed / SECONDS).clamp(0.0, 1.0);
            let result = self.raw.ease(*from, alpha);
            if alpha >= 1.0 {
                self.easing = None;
            }
            result
        } else {
            self.raw
        };
    }

    /// How the screen runs the character it draws ahead of the match.
    #[cfg(feature = "play")]
    pub(crate) fn run(&self) -> Option<(Entity, Run)> {
        Some((self.endpoint?.0, self.run?))
    }

    /// The entity drawn ahead of the match by itself.
    pub(crate) fn entity(&self) -> Option<Entity> {
        self.endpoint.map(|(entity, _)| entity)
    }

    /// What the screen shows elsewhere than between the world's two ticks.
    pub(crate) fn places(&self) -> impl Iterator<Item = Entity> + '_ {
        self.entity().into_iter().chain(self.whole.places())
    }

    pub(crate) fn pose2d(&self, entity: Entity) -> Option<Pose2d> {
        (self.endpoint?.0 == entity)
            .then_some(self.shown.two)
            .flatten()
    }

    pub(crate) fn pose3d(&self, entity: Entity) -> Option<Pose3d> {
        (self.endpoint?.0 == entity)
            .then_some(self.shown.three)
            .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Angle, Rot3, num};

    #[test]
    fn easing_crosses_the_short_arc_at_the_turn_wrap() {
        let before = Rot3::about_y(Angle::degrees(179));
        let after = Rot3::about_y(Angle::degrees(-179));
        let pose = |rotation| Poses {
            three: Some(Pose3d {
                rotation,
                ..Pose3d::default()
            }),
            ..Poses::default()
        };
        let midpoint = pose(after).ease(pose(before), 0.5).three.unwrap();
        assert!(midpoint.rotation.forward().z > num(0.999));
        assert!(midpoint.rotation.forward().x.abs() < num(0.001));
    }
}
