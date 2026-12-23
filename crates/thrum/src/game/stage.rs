//! Where an entity stands in one picture, on whatever it is attached to.
//!
//! The renderer's rows, what a picture shows of one entity, the cameras, the lights and a test's
//! readings all take an entity's place from here, so that they agree between ticks as well as at
//! them. A transform is relative to the entity's parent, and each end of a tick is composed
//! through the parents the entity had there.
use thrum_core::{
    Handle,
    sim::{GameRuntime, PublicationPage},
};

use crate::{
    Entity, Pose2d, Pose3d, Rot3, Transform2d, Transform3d,
    data::Stored,
    frame::{look::Dressings, model::ModelDressings},
    runtime::{Authority, State},
    transform::Transform,
    vec3,
};

/// The world one picture shows, `alpha` of the way from the tick before to the last one.
#[derive(Clone, Copy)]
pub(crate) struct Stage<'a> {
    pub(crate) state: &'a State,
    pub(crate) runtime: &'a GameRuntime<Authority>,
    pub(crate) page: &'a PublicationPage,
    pub(crate) alpha: f32,
    /// The player's own character, which a match draws ahead of the world.
    #[cfg(feature = "multiplayer")]
    pub(crate) prediction: &'a super::multiplayer::prediction::Presentation,
}

/// One entity in one picture, its parents' dressings and its own included.
pub(crate) struct Stood2d {
    pub(crate) pose: Pose2d,
    scale: [f32; 2],
    pub(crate) hidden: bool,
}

/// One entity in one picture, its parents' dressings and its own included.
pub(crate) struct Stood3d {
    pub(crate) pose: Pose3d,
    /// The scale on each of the entity's own axes.
    pub(crate) scale: [f32; 3],
    pub(crate) hidden: bool,
}

impl Stood3d {
    /// How much larger a part that is turned so within this entity is, on each of its own axes. A
    /// part under an uneven scale stretches as far as its parent does that way, and is never skewed.
    fn stretch(&self, turn: Rot3) -> [f32; 3] {
        let [x, y, z] = self.scale;
        if (x, x) == (y, z) {
            return self.scale;
        }
        [vec3(1, 0, 0), vec3(0, 1, 0), vec3(0, 0, 1)].map(|axis| {
            let along = turn.rotate(axis).f32();
            let scaled = std::array::from_fn(|axis| along[axis] * self.scale[axis]);
            glam::Vec3::from_array(scaled).length()
        })
    }
}

impl super::TestGame {
    pub(crate) fn stage<'a>(&'a self, page: &'a PublicationPage, alpha: f32) -> Stage<'a> {
        Stage {
            state: &self.authority.state,
            runtime: &self.runtime,
            page,
            alpha,
            #[cfg(feature = "multiplayer")]
            prediction: &self.screen.prediction,
        }
    }
}

impl Stage<'_> {
    /// The entity, what it is attached to, and so on up.
    pub(crate) fn family(&self, entity: Entity) -> impl Iterator<Item = Entity> + '_ {
        std::iter::successors(Some(entity), |&entity| self.state.tree.parent(entity))
    }

    /// Everything attached to these entities, and to that, each once and without the entities.
    pub(crate) fn carried_by(&self, entities: impl IntoIterator<Item = Entity>) -> Vec<Entity> {
        let tree = &self.state.tree;
        let mut found: Vec<Entity> = entities
            .into_iter()
            .flat_map(|entity| tree.children(entity).iter().copied())
            .collect();
        let mut next = 0;
        while let Some(&entity) = found.get(next) {
            found.extend(tree.children(entity));
            next += 1;
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    /// An entity's transform now and at the tick before, both on the parent it has now. They are
    /// the same for one that is new or was teleported.
    fn local<T: Transform>(&self, entity: Entity) -> (T, T) {
        let now = |entity: Entity| {
            let handle = self.runtime.handle(entity.stable())?;
            Some(self.page.component::<Stored<T>>(handle)?.0)
        };
        let before = |entity: Entity| {
            let handle = self.runtime.handle(entity.stable())?;
            Some(self.page.previous_component::<Stored<T>>(handle)?.0)
        };
        let at = now(entity).unwrap_or(T::ORIGIN);
        let Some(from) = before(entity).filter(|_| !self.state.cuts.contains(&entity)) else {
            return (at, at);
        };
        let parent = self.state.tree.parent(entity);
        let tree = self.state.tree_before();
        if tree.parent(entity) == parent {
            return (at, from);
        }
        // Just attached or let go: it comes from where it stood on what held it then.
        let from = tree.world(entity, |entity| before(entity).or_else(|| now(entity)));
        let Some(parent) = parent else {
            return (at, from);
        };
        let (_, parent) = self.world::<T>(parent);
        if parent.scale() == crate::Num::ZERO {
            return (at, at);
        }
        (at, parent.local(from))
    }

    /// [`world`](Self::world) for an entity whose handle the caller has, which most have no need to
    /// look up again.
    pub(crate) fn world_at<T: Transform>(&self, handle: Handle, entity: Entity) -> (T, T) {
        if self.state.tree.parent(entity).is_some()
            || self.state.tree_before().parent(entity).is_some()
        {
            return self.world(entity);
        }
        let at = self.page.component::<Stored<T>>(handle);
        let at = at.map_or(T::ORIGIN, |at| at.0);
        let from = self
            .page
            .previous_component::<Stored<T>>(handle)
            .filter(|_| !self.state.cuts.contains(&entity));
        (at, from.map_or(at, |from| from.0))
    }

    /// Where the world has an entity now and had it at the tick before.
    pub(crate) fn world<T: Transform>(&self, entity: Entity) -> (T, T) {
        let (at, from) = self.local::<T>(entity);
        self.state.tree.parent(entity).map_or((at, from), |parent| {
            let (parent, parent_from) = self.world::<T>(parent);
            (parent.compose(at), parent_from.compose(from))
        })
    }

    /// Whether an attached entity swings on a parent that turned or grew this tick, so that its
    /// way between the two ticks is no straight line.
    pub(crate) fn swings<T: Transform>(&self, entity: Entity) -> bool {
        self.family(entity).skip(1).any(|parent| {
            let (at, from) = self.local::<T>(parent);
            !at.keeps_frame(from)
        })
    }

    /// An entity's place before a frame function dresses it, and whether a parent hides it.
    pub(crate) fn undressed2d(
        &self,
        entity: Entity,
        dressings: Option<&Dressings>,
    ) -> (Pose2d, bool) {
        let mut pose = self.predicted2d(entity).unwrap_or_else(|| {
            let (at, from) = self.local::<Transform2d>(entity);
            Pose2d::sample(at, Some(from), self.alpha, false, false)
        });
        let Some(parent) = self.state.tree.parent(entity) else {
            return (pose, false);
        };
        let parent = self.stood2d(parent, dressings);
        let [x, y] = std::array::from_fn(|axis| pose.position[axis] * parent.scale[axis]);
        let (sin, cos) = parent.pose.turn.sin_cos();
        let [from_x, from_y] = parent.pose.position;
        pose.position = [from_x + x * cos - y * sin, from_y + x * sin + y * cos];
        pose.turn += parent.pose.turn;
        pose.scale *= parent.pose.scale;
        (pose, parent.hidden)
    }

    /// Whether a sprite's dressing changes how this entity is shown. A shape takes none.
    fn dresses(&self, entity: Entity) -> bool {
        self.runtime.handle(entity.stable()).is_some_and(|handle| {
            self.page
                .component::<Stored<crate::Shape2d>>(handle)
                .is_none()
                || self
                    .page
                    .component::<Stored<crate::Sprite>>(handle)
                    .is_some()
        })
    }

    /// An entity goes where its parent is shown, and is hidden with it.
    pub(crate) fn stood2d(&self, entity: Entity, dressings: Option<&Dressings>) -> Stood2d {
        let (mut pose, mut hidden) = self.undressed2d(entity, dressings);
        let mut scale = [pose.scale; 2];
        let dressing = dressings.and_then(|dressings| dressings.get(&entity));
        if let Some(dressing) = dressing.filter(|_| self.dresses(entity)) {
            let offset = dressing.offset.unwrap_or_default();
            pose.position = std::array::from_fn(|axis| pose.position[axis] + offset[axis]);
            pose.turn += dressing.turn.unwrap_or_default();
            scale = dressing
                .scale
                .unwrap_or([1.0; 2])
                .map(|axis| axis * pose.scale);
            hidden |= dressing.hidden;
        }
        Stood2d {
            pose,
            scale,
            hidden,
        }
    }

    /// An entity where its parent is shown, its turn and its scale still its own, and the parent.
    fn on_parent3d(
        &self,
        entity: Entity,
        dressings: Option<&ModelDressings>,
    ) -> (Pose3d, Option<Stood3d>) {
        let mut pose = self.predicted3d(entity).unwrap_or_else(|| {
            let (at, from) = self.local::<Transform3d>(entity);
            Pose3d::sample(at, Some(from), self.alpha, false, false)
        });
        let Some(parent) = self.state.tree.parent(entity) else {
            return (pose, None);
        };
        let parent = self.stood3d(parent, dressings);
        let [x, y, z] = std::array::from_fn(|axis| pose.position[axis] * parent.scale[axis]);
        let away = parent.pose.rotation.rotate(vec3(x, y, z)).f32();
        pose.position = std::array::from_fn(|axis| parent.pose.position[axis] + away[axis]);
        (pose, Some(parent))
    }

    /// An entity's place before a frame function dresses it, and whether a parent hides it.
    pub(crate) fn undressed3d(
        &self,
        entity: Entity,
        dressings: Option<&ModelDressings>,
    ) -> (Pose3d, bool) {
        let (mut pose, parent) = self.on_parent3d(entity, dressings);
        let Some(parent) = parent else {
            return (pose, false);
        };
        pose.rotation = parent.pose.rotation * pose.rotation;
        pose.scale *= parent.pose.scale;
        (pose, parent.hidden)
    }

    /// An entity goes where its parent is shown, grows with it and is hidden with it.
    pub(crate) fn stood3d(&self, entity: Entity, dressings: Option<&ModelDressings>) -> Stood3d {
        let (pose, parent) = self.on_parent3d(entity, dressings);
        let dressing = dressings
            .and_then(|dressings| dressings.get(entity))
            .copied()
            .unwrap_or_default();
        let (mut pose, mut scale) = dressing.place(pose);
        let mut hidden = dressing.hides();
        if let Some(parent) = parent {
            let stretch = parent.stretch(pose.rotation);
            scale = std::array::from_fn(|axis| scale[axis] * stretch[axis]);
            pose.rotation = parent.pose.rotation * pose.rotation;
            pose.scale *= parent.pose.scale;
            hidden |= parent.hidden;
        }
        Stood3d {
            pose,
            scale,
            hidden,
        }
    }

    /// The player's own character in a match, which is drawn ahead of the world.
    #[cfg_attr(
        not(feature = "multiplayer"),
        expect(clippy::unused_self, reason = "only a match predicts")
    )]
    pub(crate) fn predicted(&self) -> Option<Entity> {
        #[cfg(feature = "multiplayer")]
        return self.prediction.entity();
        #[cfg(not(feature = "multiplayer"))]
        None
    }

    #[cfg_attr(
        not(feature = "multiplayer"),
        expect(
            unused_variables,
            clippy::unused_self,
            reason = "only a match predicts"
        )
    )]
    fn predicted2d(&self, entity: Entity) -> Option<Pose2d> {
        #[cfg(feature = "multiplayer")]
        return self.prediction.pose2d(entity);
        #[cfg(not(feature = "multiplayer"))]
        None
    }

    #[cfg_attr(
        not(feature = "multiplayer"),
        expect(
            unused_variables,
            clippy::unused_self,
            reason = "only a match predicts"
        )
    )]
    fn predicted3d(&self, entity: Entity) -> Option<Pose3d> {
        #[cfg(feature = "multiplayer")]
        return self.prediction.pose3d(entity);
        #[cfg(not(feature = "multiplayer"))]
        None
    }
}
