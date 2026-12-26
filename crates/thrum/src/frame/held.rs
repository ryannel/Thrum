//! Things a player holds in a first-person view: where the hand has them in front of the eye, and
//! how they are drawn so that no wall cuts into them.
//!
//! A held model has a pose in the world like any other, an arm's length ahead of the eye, and all
//! that asks where it stands gets that. Only its rows are drawn elsewhere: squeezed towards the eye
//! by [`Shrink`], where nothing solid can be, so that each point keeps its place on the screen.
use glam::{EulerRot, Mat3, Quat, Vec2, Vec3 as Point};

use crate::{Pose3d, Rot3, num, vec3};

use super::{
    camera3d::View,
    kick::{Moved, Spring},
    model::ShownModel,
};

/// No point of a held thing is drawn further from the eye than this share of its real distance.
const NEARER: f32 = 0.25;
/// The nearest a held thing can come and still show, in metres of its own.
const NEAR: f32 = 0.02;
/// What is closer to the eye than this, in metres, counts as in the hand, and a held lamp stands no
/// further off. A thing that ends 1.2 metres away is drawn within it, and a game that follows the
/// page keeps its walls outside.
pub(crate) const REACH: f32 = 0.3;
/// The most of that which a held lamp takes to the side.
const ASIDE: f32 = 0.75;

/// What a frame function said of a thing it holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Hold {
    at: [f32; 3],
    turn: [f32; 3],
    pub(super) fov: f32,
    sway: f32,
    pivot: [f32; 3],
}

impl<'a> ShownModel<'a> {
    /// Show the model in front of the eye in this picture, as something the player holds: its
    /// origin so many metres to the right, up and back, so ahead is negative. The model's own
    /// ahead, `-z`, points ahead. Say it in every picture.
    ///
    /// What is attached to the entity comes along, and so do its `Light3d` and its `Sound`. No wall
    /// cuts into it and it casts no shadow. The entity stays where the rules have it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Component)] struct Gun { owner: Player }
    /// fn hold(me: Me, guns: Query<(Entity, &Gun)>, mut shown: Shown<Model>) {
    ///     for (entity, gun) in &guns {
    ///         if gun.owner == me.player() { shown.of(entity).hold_at([0.14, -0.16, -0.45]); }
    ///     }
    /// }
    /// ```
    pub fn hold_at(&mut self, place: [f32; 3]) -> HeldModel<'a> {
        self.set(|dressing| {
            dressing.hold = Some(Hold {
                at: place.map(finite),
                turn: [0.0; 3],
                fov: 50.0,
                sway: 1.0,
                pivot: [0.0; 3],
            });
        });
        HeldModel(self.again())
    }
}

/// A model held in front of the eye for this picture, as [`ShownModel::hold_at`] gives it.
///
/// ```
/// use thrum::prelude::*;
/// fn rifle(mut shown: Shown<Model>, rifle: Entity) {
///     shown.of(rifle).hold_at([0.1, -0.12, -0.4]).turn([0.0, 2.0, 0.0]).pivot([0.0, 0.0, 0.3]);
/// }
/// ```
pub struct HeldModel<'a>(ShownModel<'a>);

#[expect(
    clippy::return_self_not_must_use,
    reason = "each call takes effect even when it ends the chain"
)]
impl HeldModel<'_> {
    fn edit(mut self, change: impl FnOnce(&mut Hold)) -> Self {
        self.0.set(|dressing| {
            if let Some(hold) = &mut dressing.hold {
                change(hold);
            }
        });
        self
    }

    /// Turn it in the hand by angles in degrees: up, to the left, and leaning to the left.
    ///
    /// ```
    /// fn canted(gun: thrum::HeldModel) { gun.turn([0.0, 0.0, 10.0]); }
    /// ```
    pub fn turn(self, degrees: [f32; 3]) -> Self {
        self.edit(|hold| hold.turn = degrees.map(finite))
    }

    /// Show it through a field of view of its own, in degrees: 50 unless set, so that a wide view of
    /// the world does not stretch it.
    ///
    /// ```
    /// fn close(gun: thrum::HeldModel) { gun.fov(40.0); }
    /// ```
    pub fn fov(self, degrees: f32) -> Self {
        let degrees = if degrees.is_finite() { degrees } else { 50.0 };
        self.edit(|hold| hold.fov = degrees.clamp(1.0, 170.0))
    }

    /// How much it lags a turn, breathes and swings with the steps: 1 unless set, and 0 for a
    /// dashboard or a helmet.
    ///
    /// ```
    /// fn steady(gun: thrum::HeldModel) { gun.sway(0.3); }
    /// ```
    pub fn sway(self, amount: f32) -> Self {
        self.edit(|hold| hold.sway = finite(amount))
    }

    /// The point of the model that turns, kicks and sway go about, as metres to its right, up and
    /// back: its origin unless set. A rifle turns about its butt.
    ///
    /// ```
    /// fn shouldered(rifle: thrum::HeldModel) { rifle.pivot([0.0, -0.04, 0.35]); }
    /// ```
    pub fn pivot(self, point: [f32; 3]) -> Self {
        self.edit(|hold| hold.pivot = point.map(finite))
    }
}

fn finite(value: f32) -> f32 {
    if value.is_finite() { value } else { 0.0 }
}

/// The eye and the hand of one picture, once its view is final.
#[derive(Clone, Copy)]
pub(crate) struct Hand {
    pub(crate) view: View,
    pub(crate) sway: Swayed,
}

impl Hand {
    /// Where a thing is held in the world. `scale` is the size of its entity.
    pub(super) fn pose(&self, hold: &Hold, kicked: Moved, scale: f32) -> Pose3d {
        let [up, left, lean] = hold.turn.map(f32::to_radians);
        let turn = Quat::from_euler(EulerRot::YXZ, left, up, lean);
        let lag = self.sway.lag * hold.sway;
        let swing = Quat::from_euler(EulerRot::YXZ, lag.x, lag.y, 0.0) * kicked.turn();
        let turn = (swing * turn).normalize();
        let pivot = Point::from_array(hold.pivot) * scale;
        let at = Point::from_array(hold.at)
            + kicked.shift()
            + self.sway.offset * hold.sway
            + (pivot - turn * pivot);
        let rotation = (self.view.rotation * turn).normalize();
        let [x, y, z, w] = rotation.to_array();
        Pose3d {
            position: (Point::from_array(self.view.eye) + self.view.rotation * at).to_array(),
            rotation: Rot3::from_quaternion(vec3(x, y, z), num(w)),
            scale,
            cut: false,
        }
    }

    pub(crate) fn shrink(&self, fov: f32) -> Shrink {
        Shrink::new(self.view, fov)
    }
}

/// The way from where a held thing is to where it is drawn: closer to the eye, and wider by as much
/// as its own field of view is narrower than the world's. Each point stays where a camera with the
/// thing's field of view would show it, and all of it comes within a quarter of its real distance.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shrink {
    eye: Point,
    drawn: Mat3,
    seen: Mat3,
    ahead: Point,
    small: f32,
}

impl Shrink {
    pub(super) fn new(view: View, fov: f32) -> Self {
        let half = |fov: f32| (fov.to_radians() * 0.5).tan();
        let wider = half(view.fov) / half(fov);
        let small = NEARER / wider.max(1.0);
        let axes = Mat3::from_quat(view.rotation);
        let along = |[across, ahead]: [f32; 2]| {
            axes * Mat3::from_diagonal(Point::new(across, across, ahead)) * axes.transpose()
        };
        Self {
            eye: Point::from_array(view.eye),
            drawn: along([small * wider, small]),
            seen: along([wider, 1.0]),
            ahead: Point::from_array(view.forward()),
            small,
        }
    }

    /// Where a point of the held thing is drawn.
    pub(crate) fn point(&self, point: [f32; 3]) -> [f32; 3] {
        (self.eye + self.drawn * (Point::from_array(point) - self.eye)).to_array()
    }

    pub(crate) fn basis(&self, basis: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
        basis.map(|axis| (self.drawn * Point::from_array(axis)).to_array())
    }

    /// The point of the world at the held thing's distance that shows at the same place of the
    /// screen, for what leaves the thing: smoke, a tracer.
    pub(crate) fn seen(&self, point: [f32; 3]) -> [f32; 3] {
        (self.eye + self.seen * (Point::from_array(point) - self.eye)).to_array()
    }

    /// Where a lamp there gives its light from. No wall is closer to the eye, so the wall in front
    /// of it is lit and not passed. It keeps as far to the side as it can: a light that stands
    /// before the eye hides every shadow behind what throws it, and a room lit so looks flat.
    pub(crate) fn lamp(&self, point: [f32; 3]) -> [f32; 3] {
        let away = Point::from_array(self.seen(point)) - self.eye;
        let ahead = away.dot(self.ahead);
        let aside = (away - self.ahead * ahead).clamp_length_max(REACH * ASIDE);
        let room = (REACH * REACH - aside.length_squared()).sqrt();
        (self.eye + aside + self.ahead * ahead.clamp(-room, room)).to_array()
    }

    /// How much smaller it is drawn along the way it is looked at.
    pub(crate) const fn small(&self) -> f32 {
        self.small
    }

    /// The near plane that still shows it.
    pub(super) const fn near(&self) -> f32 {
        NEAR * self.small
    }
}

/// How the sway has every held thing in one picture, before its own amount.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Swayed {
    /// Radians to the left and up.
    lag: Vec2,
    /// Metres to the right, up and back.
    offset: Point,
}

/// The weight of what a screen holds: it trails the turn of the view, swings with the steps and
/// breathes.
#[derive(Clone, Copy, Default)]
pub(crate) struct Sway {
    /// The turn it has come to, to the left and up, in unwrapped radians.
    trail: [Spring; 2],
    last: Option<Seen>,
    /// The part of a stride it is in, and how far the steps are felt, from 0 to 1.
    stride: f32,
    gait: f32,
}

#[derive(Clone, Copy)]
struct Seen {
    eye: Point,
    turn: Vec2,
}

/// The time the hand takes to come after the view.
const TRAIL: f32 = 0.08;
/// The furthest it falls behind, in radians.
const FURTHEST: f32 = 4.0 * std::f32::consts::PI / 180.0;
/// Metres walked in one swing there and back, and how far it goes to the side and up.
const STRIDE: f32 = 1.5;
const SWING: [f32; 2] = [0.008, 0.005];
/// The time it takes to fall in with a walk, or out of it.
const FALL_IN: f32 = 0.12;
const BREATH: f32 = 0.002;
const BREATHS: f64 = 0.25;

fn smooth(from: f32, to: f32, at: f32) -> f32 {
    let t = ((at - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Sway {
    /// Go on by one picture seen from `view`, which has no kick in it. A cut starts afresh.
    pub(crate) fn go_on(&mut self, view: View, clock: f64, dt: f32, cut: bool) -> Swayed {
        let ahead = Point::from_array(view.forward());
        let mut seen = Seen {
            eye: Point::from_array(view.eye),
            turn: Vec2::new((-ahead.x).atan2(-ahead.z), ahead.y.clamp(-1.0, 1.0).asin()),
        };
        let Some(last) = self.last.filter(|_| !cut) else {
            *self = Self {
                trail: seen.turn.to_array().map(Spring::at),
                last: Some(seen),
                ..Self::default()
            };
            return self.swayed(seen.turn, clock);
        };
        let round = std::f32::consts::TAU;
        seen.turn.x -= ((seen.turn.x - last.turn.x) / round).round() * round;
        self.last = Some(seen);
        if dt > 0.0 {
            let turns = last.turn.to_array().into_iter().zip(seen.turn.to_array());
            for (trail, (from, to)) in self.trail.iter_mut().zip(turns) {
                trail.follow(from, to, TRAIL, FURTHEST, dt);
            }
            let way = seen.eye - last.eye;
            let (walked, climbed) = (Vec2::new(way.x, way.z).length(), way.y.abs() / dt);
            let speed = walked / dt;
            let felt = smooth(0.0, 2.0, speed)
                * (1.0 - smooth(8.0, 12.0, speed))
                * (1.0 - smooth(1.0, 2.0, climbed));
            self.gait += (felt - self.gait) * (1.0 - (-dt / FALL_IN).exp());
            self.stride = (self.stride + walked / STRIDE).fract();
        }
        self.swayed(seen.turn, clock)
    }

    fn swayed(&self, turn: Vec2, clock: f64) -> Swayed {
        let lag = Vec2::from_array(self.trail.map(Spring::value)) - turn;
        let step = self.stride * std::f32::consts::TAU;
        #[expect(clippy::cast_possible_truncation, reason = "a share of one breath")]
        let breath = (clock * BREATHS).fract() as f32 * std::f32::consts::TAU;
        let [side, up] = SWING.map(|reach| reach * self.gait);
        Swayed {
            lag,
            // Low as each foot lands, twice in a stride.
            offset: Point::new(
                side * step.sin(),
                up * 0.5 * ((2.0 * step).cos() - 1.0) + BREATH * breath.sin(),
                0.0,
            ),
        }
    }
}

#[cfg(test)]
mod tests;
