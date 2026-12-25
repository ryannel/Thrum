//! A place in a 3D picture that is worked out only when the picture is: a point of a model goes
//! where the camera, a kick and the hand that holds it put the model last.
use glam::Quat;

use crate::{Entity, Pose3d, Transform3d, Vec3, vec3};

use super::{
    EventRing,
    held::Shrink,
    standing::{Placed, Showing},
};

/// A place in a 3D scene: a [`Vec3`], a `[f32; 3]`, or a point of an entity's model
/// ([`on`](Self::on)).
///
/// It is not a number to read back. The place of a model is known only once every frame function
/// has run, so what takes a `Spot3d` finds it then.
///
/// ```
/// use thrum::prelude::*;
/// const MUZZLE: [f32; 3] = [0.0, 0.02, -0.32];
/// fn both(gun: Entity, hit: Vec3) -> [Spot3d; 2] { [Spot3d::on(gun, MUZZLE), hit.into()] }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot3d(pub(crate) Spot);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Spot {
    At([f32; 3]),
    On(Entity, [f32; 3]),
}

impl Spot3d {
    /// The point this many metres to the right, up and back of the origin of an entity's model,
    /// where the picture shows the model. It grows with the model's scale.
    ///
    /// Of an entity that is gone it is the point where the entity last stood, for as long as a
    /// frame function can still read the events of that tick: an event can name a rocket that burst.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn exhaust(rocket: Entity) -> Spot3d { Spot3d::on(rocket, [0.0, 0.0, 0.4]) }
    /// ```
    pub const fn on(entity: Entity, point: [f32; 3]) -> Self {
        Self(Spot::On(entity, point))
    }
}

impl Spot3d {
    /// What the screen calls the entity that it is on.
    pub(super) fn of(self, showing: Showing<'_>) -> Option<u128> {
        match self.0 {
            Spot::At(_) => None,
            Spot::On(entity, _) => Some(showing.standing.called(entity)),
        }
    }
}

impl From<Vec3> for Spot3d {
    fn from(place: Vec3) -> Self {
        place.f32().into()
    }
}

impl From<[f32; 3]> for Spot3d {
    fn from(place: [f32; 3]) -> Self {
        Self(Spot::At(place))
    }
}

/// Where one picture has a spot.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spotted {
    pub(crate) at: [f32; 3],
    /// How the entity is turned there, whose ahead is `-z`. `None` for a plain place.
    pub(crate) turn: Option<Quat>,
    /// For a spot on a held thing, what stays on it. `at` is for what leaves it.
    pub(crate) held: Option<InHand>,
}

/// A spot on a thing the player holds, for what is drawn as the thing is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct InHand {
    /// Where the hand has the spot. [`Spotted::at`] is the point of the world that shows at the same
    /// place of the screen.
    pub(crate) at: [f32; 3],
    pub(crate) shrink: Shrink,
}

impl From<[f32; 3]> for Spotted {
    fn from(at: [f32; 3]) -> Self {
        Self {
            at,
            turn: None,
            held: None,
        }
    }
}

impl Showing<'_> {
    /// Where this picture has a spot, or `None` for one on an entity that never stood in 3D or
    /// has been gone for longer than an event is kept. Ask after the picture's view is final.
    pub(crate) fn spot(self, spot: Spot3d, events: Option<&EventRing>) -> Option<Spotted> {
        let (entity, [x, y, z]) = match spot.0 {
            Spot::At(at) => return Some(at.into()),
            Spot::On(entity, point) => (entity, point),
        };
        let stood = if let Some(handle) = self.standing.handle(entity) {
            self.shown::<Transform3d>(handle, entity)?
        } else {
            let at = events?.departed(entity)?;
            Transform3d::stand(None, Pose3d::sample(at, None, 1.0, false, false))
        };
        let [across, up, back] = stood.scale;
        let away = stood
            .pose
            .rotation
            .rotate(vec3(x * across, y * up, z * back))
            .f32();
        let at = std::array::from_fn(|axis| stood.pose.position[axis] + away[axis]);
        let held = self.shrink(stood.held);
        let (turn, real) = stood.pose.rotation.to_quaternion();
        let [i, j, k] = turn.f32();
        Some(Spotted {
            at: held.map_or(at, |held| held.seen(at)),
            turn: Some(Quat::from_xyzw(i, j, k, real.float())),
            held: held.map(|shrink| InHand { at, shrink }),
        })
    }
}
