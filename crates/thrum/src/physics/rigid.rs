//! What `Body2d` and `Body3d` share: a body takes its shape, its mass and where it stands from
//! the collider and transform beside it, whenever a rule spawns, edits or replaces one of them.
//!
//! The world's edits reach a kind of body through its [`Hooks`], and a game has the hooks of the
//! bodies it names. So a game with no 3D body links none of the 3D solver.
use std::{
    any::{Any, TypeId},
    sync::Mutex,
};

use thrum_core::{
    Handle,
    profile::StateEncode,
    sim::{EntityWriter, LiveSlot, RegisteredWorldError, WorldRead},
};

use super::Body2d;
use crate::{
    Collider2d, Collider3d, Component, Data, Entity, Error, Result,
    data::Stored,
    entity::{Birth, Changes, family::Climb},
    prefab::{Prepared, staging::Staging},
    rule::{
        access::{Bindings, Column},
        params::Context,
    },
    save::kept::component,
    transform::Transform,
};

/// A rigid body component beside its collider and transform.
pub(crate) trait Rigid: Component {
    type Collider: Component;
    type Transform: Transform;
    /// What to do about a body that cannot be made.
    const REMEDY: &'static str;

    /// What is wrong with an entity's body and collider where they are, if anything.
    fn fault(
        body: Option<Self>,
        collider: Option<Self::Collider>,
        at: Self::Transform,
    ) -> Option<String>;
    /// The body with its shape, mass, place and turn from what it is spawned or replaced on.
    fn shaped_by(self, collider: Self::Collider, at: Self::Transform) -> Self;
    /// The body with the shape and mass of its entity's new collider, where it stood.
    fn reshaped_by(
        self,
        old: Option<Self::Collider>,
        collider: Self::Collider,
        at: Self::Transform,
    ) -> Self;
    /// Whether the body has the shape of this collider.
    fn matches_collider(&self, collider: Self::Collider, at: Self::Transform) -> bool;
    /// Whether a rule put another body in the place of `old`, which has to be shaped.
    fn needs_shaping(&self, old: &Self, collider: Self::Collider, at: Self::Transform) -> bool;
    /// Say that a fixed body changed, so that what rests on it wakes.
    fn mark_support_changed(&mut self);
}

/// How a body whose entity is attached to another stands on it: the two transforms that its place
/// in the world was last worked out from. It tells the step a rule's write to the entity from the
/// parent's own motion, whatever the world's place rounds to.
#[derive(Data, Copy)]
pub(crate) struct Seat<T: Transform> {
    /// What the entity is attached to.
    pub(crate) parent: Entity,
    /// Where that stands in the world.
    pub(crate) onto: T,
    /// The entity's own transform, relative to it.
    pub(crate) own: T,
}

/// What moved a body since its last step.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Moved {
    /// A rule wrote the entity's own transform.
    Itself,
    /// What the entity is attached to moved, turned or grew, and the entity went with it.
    WithParent,
    /// The entity was attached or let go, and is in its new place without going there.
    Rehung,
}

impl<T: Transform> Seat<T> {
    /// The entity's place in the world.
    pub(crate) fn place(self) -> T {
        self.onto.compose(self.own)
    }

    /// What moved a body since it stood as `was`. The caller knows whether one that is attached to
    /// nothing has left its place.
    pub(crate) fn moved(was: Option<Self>, now: Option<Self>, left: bool) -> Option<Moved> {
        match (was, now) {
            (None, None) => left.then_some(Moved::Itself),
            (Some(was), Some(now)) if was.parent == now.parent => {
                if was.own.same_place(now.own) {
                    (was.onto != now.onto).then_some(Moved::WithParent)
                } else {
                    Some(Moved::Itself)
                }
            }
            _ => Some(Moved::Rehung),
        }
    }
}

/// Bodies whose colliders a rule changed, to be written once the colliders are.
pub(crate) type Reshaped = Box<dyn FnOnce(&mut Context<'_, '_>) -> Result>;
/// Rows a rule wrote, each the entity's handle and the component's new value.
pub(crate) type Written<'a> = dyn Iterator<Item = (Handle, &'a mut dyn Any)> + 'a;

/// One kind of rigid body, for code that does not know its type.
///
/// ```
/// use thrum::Data;
/// assert!(thrum::Num::rigid().is_none() && thrum::Body2d::rigid().is_some());
/// ```
#[doc(hidden)]
pub struct Hooks {
    pub(crate) collider_id: TypeId,
    pub(crate) body: fn() -> Column,
    pub(crate) collider: fn() -> Column,
    pub(crate) transform: fn() -> Column,
    remedy: &'static str,
    fault: fn(&Prepared) -> Option<String>,
    spawn_fault: fn(&Birth, &Mutex<Staging>) -> Option<String>,
    /// Write a new entity's body, shaped by the collider born with it, if it has both.
    pub(crate) spawn: fn(
        &Birth,
        &Mutex<Staging>,
        &mut EntityWriter<'_>,
    ) -> std::result::Result<bool, RegisteredWorldError>,
    pub(crate) check_edits: fn(&mut Changes, &WorldRead<'_>, &Bindings, &str) -> Result,
    pub(crate) colliders_written:
        fn(&Context<'_, '_>, &mut Written<'_>) -> Result<Option<Reshaped>>,
    pub(crate) bodies_written: fn(&Context<'_, '_>, &mut Written<'_>) -> Result,
}

impl Hooks {
    pub(crate) const fn of<B: Rigid>() -> Self {
        Self {
            collider_id: TypeId::of::<B::Collider>(),
            body: Column::of::<B>,
            collider: Column::of::<B::Collider>,
            transform: Column::of::<B::Transform>,
            remedy: B::REMEDY,
            fault: |prefab| {
                let at = prefab.get().unwrap_or(B::Transform::ORIGIN);
                B::fault(prefab.get(), prefab.get(), at)
            },
            spawn_fault: Birth::body_fault::<B>,
            spawn: Birth::fill_body::<B>,
            check_edits: Changes::check_body_edits::<B>,
            colliders_written: colliders_written::<B>,
            bodies_written: bodies_written::<B>,
        }
    }

    fn refuse(&self, object: impl Into<String>, fault: String) -> Error {
        Error::refused("T0251", object, fault, self.remedy)
    }

    /// Whether a prefab has this body, in space, and leaves its shape to whoever spawns it.
    pub(crate) fn wants_shape(&self, prefab: &Prepared) -> bool {
        self.collider_id == TypeId::of::<Collider3d>()
            && prefab.field((self.body)()).is_some()
            && prefab.field((self.collider)()).is_none()
    }

    /// What keeps the body of a prefab from being made, if anything.
    pub(crate) fn fault(&self, prefab: &Prepared) -> Option<String> {
        (self.fault)(prefab)
    }

    /// Refuse a prefab whose body cannot be made.
    pub(crate) fn check_prefab(&self, prefab: &Prepared) -> Result {
        (self.fault)(prefab).map_or(Ok(()), |fault| {
            Err(self.refuse(format!("prefab {}", prefab.name()), fault))
        })
    }

    /// Refuse a rule's spawn whose body cannot be made.
    pub(crate) fn check_spawn(
        &self,
        birth: &Birth,
        staging: &Mutex<Staging>,
        rule: &str,
    ) -> Result {
        (self.spawn_fault)(birth, staging).map_or(Ok(()), |fault| {
            Err(self.refuse(rule, format!("spawned {fault}")))
        })
    }
}

/// What to do about a body that a step cannot move.
pub(crate) const MOVED: &str =
    "Correct the rule that moved the body last, and despawn a body that leaves the level.";
/// What to do about a scene's settings that a step cannot take.
pub(crate) const SETTINGS: &str = "Give the scene's physics, or the rule that changes it, a finite gravity and a report threshold of zero or more.";

/// Refuse a tick that no step can take.
pub(crate) fn refused(
    step: &str,
    entity: Option<Entity>,
    why: &str,
    remedy: &'static str,
) -> Error {
    let step = step.trim_start_matches("thrum::");
    let object = entity.map_or_else(
        || step.to_owned(),
        |entity| format!("{step}, entity {entity}"),
    );
    Error::refused("T0252", object, why, remedy)
}

static TWO: Hooks = Hooks::of::<Body2d>();

/// The bodies of a game with these components. Those in 2D are always among them, since a
/// polygon collider is refused where it has no body.
pub(crate) fn bodies(columns: &[Column]) -> impl Iterator<Item = &'static Hooks> + '_ {
    let named = columns.iter().filter_map(|column| column.rigid);
    std::iter::once(&TWO).chain(named.filter(|hooks| hooks.collider_id != TWO.collider_id))
}

/// The bodies that take their shape from a component, in a game with these components.
fn shaped_by<T: 'static>(columns: &[Column]) -> Option<&'static Hooks> {
    let collider = TypeId::of::<T>();
    (collider == TypeId::of::<Collider2d>() || collider == TypeId::of::<Collider3d>())
        .then(|| bodies(columns).find(|hooks| hooks.collider_id == collider))?
}

/// Refuse an edited body or collider that cannot be, by the rule that edited it.
pub(crate) fn check_edited<B: Rigid>(
    rule: &str,
    body: Option<B>,
    collider: Option<B::Collider>,
    at: B::Transform,
) -> Result {
    B::fault(body, collider, at).map_or(Ok(()), |fault| {
        let fault = format!("edited {fault}");
        Err(Error::refused("T0251", rule, fault, B::REMEDY))
    })
}

/// Settle what a rule wrote to a body or a collider. A replaced body is shaped in its place in
/// `rows`, and the bodies of changed colliders come back to be written after them.
pub(crate) fn settle_written<'a, T: Data>(
    context: &Context<'_, '_>,
    rows: impl Iterator<Item = (Handle, &'a mut T)>,
) -> Result<Option<Reshaped>> {
    let mut rows = rows.map(|(handle, value)| -> (Handle, &mut dyn Any) { (handle, value) });
    if let Some(hooks) = T::rigid() {
        if !super::is_step(context.name) {
            (hooks.bodies_written)(context, &mut rows)?;
        }
    } else if let Some(hooks) = shaped_by::<T>(context.columns) {
        return (hooks.colliders_written)(context, &mut rows);
    }
    Ok(None)
}

fn colliders_written<B: Rigid>(
    context: &Context<'_, '_>,
    rows: &mut Written<'_>,
) -> Result<Option<Reshaped>> {
    let world = context.world.as_ref().expect("rule world").read();
    let mut bodies: Vec<(Handle, Stored<B>)> = Vec::new();
    let mut places = Climb::default();
    for (handle, collider) in rows {
        let collider = *collider
            .downcast_ref::<B::Collider>()
            .expect("a collider row");
        let body = component::<B>(&world, context.bindings, handle);
        let at = component(&world, context.bindings, handle).unwrap_or(B::Transform::ORIGIN);
        check_edited(context.name, body, Some(collider), at)?;
        let Some(body) = body.filter(|body| !body.matches_collider(collider, at)) else {
            continue;
        };
        let at = stands(&mut places, context, &world, handle, at);
        if !body.matches_collider(collider, at) {
            let old = component::<B::Collider>(&world, context.bindings, handle);
            bodies.push((handle, Stored(body.reshaped_by(old, collider, at))));
        }
    }
    Ok((!bodies.is_empty())
        .then(|| -> Reshaped { Box::new(|context| write_bodies(context, bodies)) }))
}

#[expect(unsafe_code, reason = "write the bodies of rows a rule was lent")]
fn write_bodies<B: Rigid>(
    context: &mut Context<'_, '_>,
    bodies: Vec<(Handle, Stored<B>)>,
) -> Result {
    let permit = context.bindings.write::<B>();
    // SAFETY: All loans have ended. Each handle holds a live body whose collider just changed.
    unsafe {
        context
            .world
            .as_mut()
            .expect("rule world")
            .apply_rule_column(permit, bodies, StateEncode::is_finite)
    }
    .map_err(|error| {
        Error::refused(
            "T0308",
            crate::names::type_name::<B>(),
            error.to_string(),
            "Correct the rule's component value.",
        )
    })
}

/// Where an entity whose own transform is `at` stands in the world. The step places and sizes a
/// body there, so one that differs only by its parents is as the step left it. `places` holds what
/// is worked out for the other rows of the same rule.
fn stands<T: Transform>(
    places: &mut Climb<T>,
    context: &Context<'_, '_>,
    world: &WorldRead<'_>,
    handle: Handle,
    at: T,
) -> T {
    let tree = &context.candidate.state.tree;
    let entity = world.live_at_slot(handle.slot).map(LiveSlot::stable_id);
    let parent = entity.and_then(|entity| tree.parent(Entity(entity.0)));
    parent.map_or(at, |parent| {
        let own = |entity: Entity| {
            let handle = world.handle(entity.stable())?;
            component::<T>(world, context.bindings, handle)
        };
        places.world(tree, parent, own).compose(at)
    })
}

fn bodies_written<B: Rigid>(context: &Context<'_, '_>, rows: &mut Written<'_>) -> Result {
    let world = context.world.as_ref().expect("rule world").read();
    let mut places = Climb::default();
    for (handle, body) in rows {
        let body = body.downcast_mut::<B>().expect("a body row");
        let collider = component::<B::Collider>(&world, context.bindings, handle);
        let at = component(&world, context.bindings, handle).unwrap_or(B::Transform::ORIGIN);
        check_edited(context.name, Some(*body), collider, at)?;
        let Some(collider) = collider else {
            continue;
        };
        let old = component::<B>(&world, context.bindings, handle);
        let replaced = old.is_none_or(|old| body.needs_shaping(&old, collider, at));
        if !replaced && body.matches_collider(collider, at) {
            continue;
        }
        let at = stands(&mut places, context, &world, handle, at);
        if replaced || !body.matches_collider(collider, at) {
            let mut shaped = body.shaped_by(collider, at);
            if old.is_some() {
                shaped.mark_support_changed();
            }
            *body = shaped;
        }
    }
    Ok(())
}
