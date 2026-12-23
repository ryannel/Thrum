//! Where an entity stands in one picture: its own transform composed through what it is attached
//! to, at the picture's tick and at the tick before.
//!
//! Everything a screen draws, lights, plays, follows or reports at an entity asks [`Standing`], so
//! a thing attached to another goes where that one goes in all of them. The world's two places
//! are composed first and the picture drawn between them. Where this screen shows something else
//! than the world has, because it predicts an ancestor or a frame function dressed one, the thing
//! is placed on its parent as shown.
use thrum_core::{
    Handle,
    profile::StateEncode as _,
    sim::{GameRuntime, PublicationPage},
};

use crate::{
    Entity, Pose2d, Pose3d, Transform2d, Transform3d,
    data::Stored,
    runtime::{Authority, State},
    transform::Transform,
};

use super::look::{Dressing, Looks};

/// One entity's place in a picture.
#[derive(Clone, Copy)]
pub(crate) struct Stood<T: Placed> {
    pub(crate) pose: T::Pose,
    /// The scale on each of its own axes, which a frame function can make differ.
    pub(crate) scale: T::Axes,
    /// A frame function hid something it is attached to.
    pub(crate) hidden: bool,
}

/// A transform a picture can place, with what this screen does to it.
pub(crate) trait Placed: Transform {
    type Pose: Copy;
    type Axes: Copy;

    /// The pose this screen predicts for an entity.
    #[cfg(feature = "multiplayer")]
    fn predicted(
        prediction: &crate::game::multiplayer::prediction::Presentation,
        entity: Entity,
    ) -> Option<Self::Pose>;
    fn sample(at: Self, before: Option<Self>, alpha: f32) -> Self::Pose;
    fn stood(pose: Self::Pose) -> Stood<Self>;
    /// Whether a frame function moved, turned, scaled or hid an entity in this picture.
    fn dressed(looks: &Looks, entity: Entity) -> bool;
    /// The place with what frame functions did to the entity laid on it.
    fn dress(looks: &Looks, entity: Entity, stood: Stood<Self>) -> Stood<Self>;
    /// What stands at `self` on a parent, in the world.
    fn under(parent: Stood<Self>, own: Stood<Self>) -> Stood<Self>;
}

/// The world a picture is drawn from, for asking where things in it stand.
#[derive(Clone, Copy)]
pub(crate) struct Standing<'a> {
    state: &'a State,
    runtime: &'a GameRuntime<Authority>,
    page: &'a PublicationPage,
    #[cfg(feature = "multiplayer")]
    prediction: &'a crate::game::multiplayer::prediction::Presentation,
    /// Something is or was attached to something else.
    families: bool,
}

impl<'a> Standing<'a> {
    pub(crate) fn new(
        state: &'a State,
        runtime: &'a GameRuntime<Authority>,
        page: &'a PublicationPage,
        #[cfg(feature = "multiplayer")]
        prediction: &'a crate::game::multiplayer::prediction::Presentation,
    ) -> Self {
        Self {
            state,
            runtime,
            page,
            #[cfg(feature = "multiplayer")]
            prediction,
            families: state.tree.attached() || state.tree_before().attached(),
        }
    }

    /// Whether any entity is attached to another at this tick or was at the last.
    pub(crate) const fn families(self) -> bool {
        self.families
    }

    /// Where the world has the entity at this tick, or `None` when it has no such transform.
    pub(crate) fn now<T: Placed>(self, handle: Handle, entity: Entity) -> Option<T> {
        self.page.component::<Stored<T>>(handle)?;
        Some(self.ends(handle, entity).0)
    }

    /// Where the world had the entity one tick ago, or `None` when a picture must not draw it on
    /// its way from there: it is new, or it or something it is attached to jumped.
    pub(crate) fn before<T: Placed>(self, handle: Handle, entity: Entity) -> Option<T> {
        (!self.cut(entity))
            .then(|| self.ends(handle, entity).1)
            .flatten()
    }

    /// Where the world has the entity at this tick and had it one tick ago, each through what it
    /// was attached to then. A new entity has no last place, and a new part starts where it would
    /// have stood on what it is attached to. A socket with no transform is at its parent.
    pub(crate) fn ends<T: Placed>(self, handle: Handle, entity: Entity) -> (T, Option<T>) {
        let own = self.page.component::<Stored<T>>(handle).map(|own| own.0);
        self.ends_on(handle, entity, own, self.parent(entity))
    }

    /// What the entity is attached to at this tick.
    pub(crate) fn parent(self, entity: Entity) -> Option<Entity> {
        self.families
            .then(|| self.state.tree.parent(entity))
            .flatten()
    }

    /// [`ends`](Self::ends) of an entity whose own transform and parent the caller has read.
    #[inline]
    pub(crate) fn ends_on<T: Placed>(
        self,
        handle: Handle,
        entity: Entity,
        own: Option<T>,
        parent: Option<Entity>,
    ) -> (T, Option<T>) {
        let previous = self.own_before(handle, own);
        let own_now = own.unwrap_or(T::ORIGIN);
        if !self.families {
            return (own_now, previous);
        }
        let last_parent = match (&self.state.tree_before, previous) {
            (Some(tree), Some(_)) => tree.parent(entity),
            _ => parent,
        };
        // Two entities can change places in one tick, so once the trees part each end walks its
        // own alone. A walk that went up both at every step would go round for ever.
        let (stands, stood) = if parent == last_parent {
            let ends = parent.and_then(|parent| {
                Some(self.ends::<T>(self.runtime.handle(parent.stable())?, parent))
            });
            ends.map_or((None, None), |(now, last)| (Some(now), last))
        } else {
            (
                parent.map(|parent| self.state.tree.world(parent, |entity| self.own(entity))),
                last_parent.and_then(|parent| self.last(parent)),
            )
        };
        (
            stands.map_or(own_now, |now| now.compose(own_now)),
            match last_parent {
                None => previous,
                // The last parent can be gone. It cannot say where it was, so the picture holds
                // still.
                Some(_) => stood.map(|last| last.compose(previous.unwrap_or(own_now))),
            },
        )
    }

    /// The entity's own transform at this tick.
    fn own<T: Placed>(self, entity: Entity) -> Option<T> {
        let handle = self.runtime.handle(entity.stable())?;
        self.page.component::<Stored<T>>(handle).map(|own| own.0)
    }

    /// The entity's own transform one tick ago, when it is `own` now. A new entity has none, nor
    /// has one that was given its transform in this tick.
    fn own_before<T: Placed>(self, handle: Handle, own: Option<T>) -> Option<T> {
        self.page
            .previous_component::<Stored<T>>(handle)
            .map(|own| own.0)
            .or_else(|| (own.is_none() && self.page.pair_valid(handle.slot)).then_some(T::ORIGIN))
    }

    /// Where the world had the entity one tick ago, through the last tick's tree alone. Only an
    /// entity that was not in that tick goes by what it is attached to now, so no walk returns to
    /// where it has been.
    fn last<T: Placed>(self, entity: Entity) -> Option<T> {
        let handle = self.runtime.handle(entity.stable())?;
        let own = self.own(entity);
        let previous = self.own_before(handle, own);
        let tree = if self.page.pair_valid(handle.slot) {
            self.state.tree_before()
        } else {
            &self.state.tree
        };
        match tree.parent(entity) {
            None => previous,
            Some(parent) => {
                let own = previous.or(own).unwrap_or(T::ORIGIN);
                Some(self.last::<T>(parent)?.compose(own))
            }
        }
    }

    /// Whether the entity, or anything it is or was attached to, jumped at this tick.
    pub(crate) fn cut(self, entity: Entity) -> bool {
        let cuts = &self.state.cuts;
        !cuts.is_empty() && self.any_carrier(entity, |entity| cuts.contains(&entity))
    }

    /// Ask about the entity and everything it is attached to, now and one tick ago.
    pub(crate) fn any_carrier(self, entity: Entity, mut ask: impl FnMut(Entity) -> bool) -> bool {
        if ask(entity) {
            return true;
        }
        self.families
            && [&self.state.tree, self.state.tree_before()]
                .into_iter()
                .any(|tree| tree.ancestors(entity).any(&mut ask))
    }

    #[cfg(feature = "multiplayer")]
    fn predicted<T: Placed>(self, entity: Entity) -> Option<T::Pose> {
        T::predicted(self.prediction, entity)
    }

    #[cfg(not(feature = "multiplayer"))]
    #[expect(clippy::unused_self, reason = "only a match predicts")]
    fn predicted<T: Placed>(self, _: Entity) -> Option<T::Pose> {
        None
    }

    /// Whether this screen runs the entity ahead of the world.
    pub(crate) fn predicts<T: Placed>(self, entity: Entity) -> bool {
        self.predicted::<T>(entity).is_some()
    }

    /// Whether this screen shows the entity somewhere other than between the world's two places,
    /// before anything a frame function did to the entity itself.
    pub(crate) fn displaced<T: Placed>(self, entity: Entity, looks: Option<&Looks>) -> bool {
        self.predicted::<T>(entity).is_some()
            || self.families
                && self.state.tree.ancestors(entity).any(|ancestor| {
                    self.predicted::<T>(ancestor).is_some()
                        || looks.is_some_and(|looks| T::dressed(looks, ancestor))
                })
    }

    /// Where the entity stands in a picture `alpha` of the way to this tick, as this screen shows
    /// what it is attached to, or `None` when it has no such transform. What frame functions did
    /// to the entity itself is not in it: that is how it is drawn, not where it is.
    pub(crate) fn place<T: Placed>(
        self,
        handle: Handle,
        entity: Entity,
        alpha: f32,
        looks: Option<&Looks>,
    ) -> Option<Stood<T>> {
        self.page.component::<Stored<T>>(handle)?;
        Some(self.stood(handle, entity, alpha, looks))
    }

    fn stood<T: Placed>(
        self,
        handle: Handle,
        entity: Entity,
        alpha: f32,
        looks: Option<&Looks>,
    ) -> Stood<T> {
        if !self.displaced::<T>(entity, looks) {
            let (at, last) = self.ends::<T>(handle, entity);
            let last = last.filter(|_| !self.cut(entity));
            return T::stood(T::sample(at, last, alpha));
        }
        let parent = self
            .state
            .tree
            .parent(entity)
            .and_then(|parent| Some((self.runtime.handle(parent.stable())?, parent)));
        let own = T::stood(self.predicted::<T>(entity).unwrap_or_else(|| {
            let own = self.page.component::<Stored<T>>(handle);
            T::sample(
                own.map_or(T::ORIGIN, |own| own.0),
                self.on_parent(handle, entity, parent),
                alpha,
            )
        }));
        let Some((handle, parent)) = parent else {
            return own;
        };
        let mut stood = self.stood(handle, parent, alpha, looks);
        if let Some(looks) = looks {
            stood = T::dress(looks, parent, stood);
        }
        T::under(stood, own)
    }

    /// The entity's last place relative to the parent it has now.
    fn on_parent<T: Placed>(
        self,
        handle: Handle,
        entity: Entity,
        parent: Option<(Handle, Entity)>,
    ) -> Option<T> {
        if self.state.cuts.contains(&entity) {
            return None;
        }
        if self.state.tree_before().parent(entity) == parent.map(|(_, parent)| parent) {
            return Some(self.page.previous_component::<Stored<T>>(handle)?.0);
        }
        let (parent_handle, parent) = parent?;
        let last = self.before::<T>(handle, entity)?;
        let onto = self.before::<T>(parent_handle, parent)?;
        let local = onto.local(last);
        Stored(local).is_finite().then_some(local)
    }
}

/// A turn in radians, between minus and plus half a circle.
fn wrapped(turn: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (turn + PI).rem_euclid(TAU) - PI
}

impl Placed for Transform2d {
    type Pose = Pose2d;
    type Axes = [f32; 2];

    #[cfg(feature = "multiplayer")]
    fn predicted(
        prediction: &crate::game::multiplayer::prediction::Presentation,
        entity: Entity,
    ) -> Option<Pose2d> {
        prediction.pose2d(entity)
    }

    fn sample(at: Self, before: Option<Self>, alpha: f32) -> Pose2d {
        Pose2d::sample(at, before, alpha, false, false)
    }

    fn stood(pose: Pose2d) -> Stood<Self> {
        Stood {
            pose,
            scale: [pose.scale; 2],
            hidden: false,
        }
    }

    fn dressed(looks: &Looks, entity: Entity) -> bool {
        looks.dressing.get(&entity).is_some_and(Dressing::carries)
    }

    fn dress(looks: &Looks, entity: Entity, mut stood: Stood<Self>) -> Stood<Self> {
        let Some(dressing) = looks.dressing.get(&entity) else {
            return stood;
        };
        if let Some([x, y]) = dressing.offset {
            stood.pose.position[0] += x;
            stood.pose.position[1] += y;
        }
        stood.pose.turn += dressing.turn.unwrap_or(0.0);
        if let Some([x, y]) = dressing.scale {
            stood.scale[0] *= x;
            stood.scale[1] *= y;
        }
        stood.hidden |= dressing.hidden;
        stood
    }

    fn under(parent: Stood<Self>, own: Stood<Self>) -> Stood<Self> {
        let [across, up] = parent.scale;
        let (sin, cos) = parent.pose.turn.sin_cos();
        let [x, y] = [own.pose.position[0] * across, own.pose.position[1] * up];
        // A parent squashed on one axis would shear a part that is turned on it. The part keeps
        // each of its axes' length and its own right angle.
        let (part_sin, part_cos) = own.pose.turn.sin_cos();
        let along = [part_cos * across, part_sin * up];
        let mut scale = [
            own.scale[0] * along[0].hypot(along[1]),
            own.scale[1] * (part_sin * across).hypot(part_cos * up),
        ];
        let mut turn = own.pose.turn;
        if (across - up).abs() > 0.0 {
            turn = if across < 0.0 {
                scale[0] = -scale[0];
                (-along[1]).atan2(-along[0])
            } else {
                along[1].atan2(along[0])
            };
            if up < 0.0 {
                scale[1] = -scale[1];
            }
        } else if across < 0.0 {
            scale = scale.map(|axis| -axis);
        }
        Stood {
            pose: Pose2d {
                position: [
                    parent.pose.position[0] + x * cos - y * sin,
                    parent.pose.position[1] + x * sin + y * cos,
                ],
                turn: wrapped(parent.pose.turn + turn),
                scale: scale[0],
                cut: parent.pose.cut || own.pose.cut,
            },
            scale,
            hidden: parent.hidden || own.hidden,
        }
    }
}

impl Placed for Transform3d {
    type Pose = Pose3d;
    type Axes = [f32; 3];

    #[cfg(feature = "multiplayer")]
    fn predicted(
        prediction: &crate::game::multiplayer::prediction::Presentation,
        entity: Entity,
    ) -> Option<Pose3d> {
        prediction.pose3d(entity)
    }

    fn sample(at: Self, before: Option<Self>, alpha: f32) -> Pose3d {
        Pose3d::sample(at, before, alpha, false, false)
    }

    fn stood(pose: Pose3d) -> Stood<Self> {
        Stood {
            pose,
            scale: [pose.scale; 3],
            hidden: false,
        }
    }

    fn dressed(looks: &Looks, entity: Entity) -> bool {
        looks
            .models
            .get(entity)
            .is_some_and(|dressing| dressing.moves() || dressing.hides())
    }

    fn dress(looks: &Looks, entity: Entity, stood: Stood<Self>) -> Stood<Self> {
        let Some(dressing) = looks.models.get(entity) else {
            return stood;
        };
        let (pose, scale) = dressing.place(stood.pose);
        Stood {
            pose,
            // `place` gives the shown scale on each axis with the uniform one in it.
            scale: std::array::from_fn(|axis| {
                if pose.scale == 0.0 {
                    0.0
                } else {
                    stood.scale[axis] * scale[axis] / pose.scale
                }
            }),
            hidden: stood.hidden || dressing.hides(),
        }
    }

    fn under(parent: Stood<Self>, own: Stood<Self>) -> Stood<Self> {
        let turned = |rotation: crate::Rot3, [x, y, z]: [f32; 3]| {
            rotation.rotate(crate::vec3(x, y, z)).f32()
        };
        let away = turned(
            parent.pose.rotation,
            std::array::from_fn(|axis| own.pose.position[axis] * parent.scale[axis]),
        );
        // As in the plane, a part turned on a squashed parent keeps its axes' lengths.
        let [across, up, deep] = parent.scale;
        let scale = if (across - up).abs() + (up - deep).abs() <= 0.0 {
            own.scale.map(|axis| axis * across)
        } else {
            std::array::from_fn(|axis| {
                let mut unit = [0.0; 3];
                unit[axis] = 1.0;
                let along = turned(own.pose.rotation, unit);
                let squared: f32 = (0..3)
                    .map(|at| (along[at] * parent.scale[at]).powi(2))
                    .sum();
                own.scale[axis] * squared.sqrt()
            })
        };
        Stood {
            pose: Pose3d {
                position: std::array::from_fn(|axis| parent.pose.position[axis] + away[axis]),
                rotation: parent.pose.rotation * own.pose.rotation,
                scale: scale[0],
                cut: parent.pose.cut || own.pose.cut,
            },
            scale,
            hidden: parent.hidden || own.hidden,
        }
    }
}
