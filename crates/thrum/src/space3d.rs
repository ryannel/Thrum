use std::{
    cell::RefCell,
    collections::BTreeMap,
    ops::Range,
    sync::{Arc, LazyLock, Mutex},
};

use thrum_core::{
    Handle,
    profile::StateEncode,
    sim::{ColumnRead, WorldRead},
};
use thrum_sim3d::{BuildError, Collider, ColliderIndex, QueryError};

use crate::{
    Entity, Error, Layer, Num, Result, Rot3, Transform3d, Vec3,
    data::Stored,
    entity::family::{Climb, Tree},
    level3d,
    rule::{
        access::{Bindings, Parameter},
        params::{Context, Param, ParameterList, ReadContext, ReadOnly},
    },
    runtime::{LiveDirectory, Requests},
    space::path,
    transform::Transform,
};

mod collider;
mod hull;
mod movement;
mod query;

pub use collider::Collider3d;
pub(crate) use collider::{MAX_PARTS, Part, Solid, from_point, point};
pub(crate) use hull::HullPart;
pub(crate) use movement::walkable;
pub use movement::{Move3d, Moved3d};
pub(crate) use query::Contact;
use query::Source;
pub use query::{Found3d, Hit3d, Motion3d, Near3d, Surface, Swept3d};

/// Shapes within this gap of each other are touching. It is the skin in which a move rests, so
/// whatever a character stands on or leans against touches it.
pub(crate) fn skin() -> Num {
    Num::ONE / thrum_sim3d::MOVE_SKIN_DENOMINATOR
}

pub(crate) fn ball(centre: Vec3, radius: Num) -> thrum_sim3d::Shape {
    thrum_sim3d::Shape::Sphere {
        center: point(centre),
        radius: radius.0,
    }
}

/// Whether every coordinate is a number the world can hold.
pub(crate) fn finite(at: Vec3) -> bool {
    [at.x, at.y, at.z].iter().all(|axis| axis.0.is_finite())
}

/// One entity's collider in world space. Its parts are a run of the rows it is held in.
#[derive(Clone, Debug, PartialEq)]
struct Body {
    entity: Entity,
    layer: Layer,
    sensor: bool,
    /// Where the entity's own transform puts it, under its parent.
    position: Vec3,
    pose: Transform3d,
    parent: (Rot3, Num),
    centre: Vec3,
    /// Distance from the centre to the farthest point.
    reach: Num,
    parts: Range<u32>,
}

impl Body {
    /// Carry a point of the entity's own path to the path of the shape's centre.
    fn world_path_point(&self, local: Vec3) -> Vec3 {
        let (turn, scale) = self.parent;
        self.centre + turn.rotate((local - self.position) * scale)
    }
}

/// Colliders in spawn order.
#[derive(Clone, Debug, Default, PartialEq)]
struct Rows {
    bodies: Vec<Body>,
    parts: Vec<Part>,
    /// The first collider no query can use, and why.
    fault: Option<(Entity, String)>,
}

impl Rows {
    fn clear(&mut self) {
        self.bodies.clear();
        self.parts.clear();
        self.fault = None;
    }

    fn find(&self, entity: Entity) -> Option<&Body> {
        self.bodies
            .binary_search_by_key(&entity, |body| body.entity)
            .ok()
            .map(|index| &self.bodies[index])
    }

    fn parts(&self, body: &Body) -> &[Part] {
        &self.parts[body.parts.start as usize..body.parts.end as usize]
    }
}

/// One half of a layer: what blocks a move, or what a move passes through.
#[derive(Default)]
struct Shapes {
    index: ColliderIndex,
    next: Vec<Collider>,
    /// The body each slot belongs to, by its place in the rows.
    owners: Vec<u32>,
}

impl Shapes {
    fn clear(&mut self) {
        self.next.clear();
        self.owners.clear();
    }

    fn add(&mut self, body: u32, shape: thrum_sim3d::Shape) {
        self.next.push(Collider {
            slot: u32::try_from(self.owners.len()).expect("eight parts an entity"),
            shape,
        });
        self.owners.push(body);
    }

    /// Index the shapes added since the last clear, if they differ from those indexed.
    fn settle(&mut self) -> std::result::Result<bool, BuildError> {
        if self.index.colliders() == self.next {
            return Ok(false);
        }
        self.index.build(&self.next)?;
        Ok(true)
    }

    /// The slots an entity's parts hold.
    fn slots(&self, rows: &Rows, entity: Entity) -> Range<u32> {
        let at = |bound: usize| u32::try_from(bound).expect("indexed slots");
        let key = |&owner: &u32| rows.bodies[owner as usize].entity;
        at(self.owners.partition_point(|owner| key(owner) < entity))
            ..at(self.owners.partition_point(|owner| key(owner) <= entity))
    }
}

#[derive(Default)]
struct LayerRows {
    solid: Shapes,
    sensors: Shapes,
    /// The layer holds a shape of several parts, whose centre can stand outside all of them.
    compound: bool,
    builds: u64,
}

impl LayerRows {
    fn halves(&self) -> [&Shapes; 2] {
        [&self.solid, &self.sensors]
    }
}

#[derive(Default)]
struct Snapshot {
    // A failed rebuild can leave earlier layers updated. Retry against each
    // layer before reusing the rows.
    needs_sync: bool,
    rows: Rows,
    layers: BTreeMap<Layer, LayerRows>,
    builds: u64,
}

impl Snapshot {
    /// Take new rows, leaving the old ones in their place, and index the layers they change.
    fn update(&mut self, next: &mut Rows) -> Result {
        self.needs_sync = true;
        std::mem::swap(&mut self.rows, next);
        for layer in self.layers.values_mut() {
            layer.solid.clear();
            layer.sensors.clear();
            layer.compound = false;
        }
        for (index, body) in self.rows.bodies.iter().enumerate() {
            let layer = self.layers.entry(body.layer).or_default();
            layer.compound |= body.parts.len() > 1;
            let half = if body.sensor {
                &mut layer.sensors
            } else {
                &mut layer.solid
            };
            for part in self.rows.parts(body) {
                half.add(
                    u32::try_from(index).expect("one row per entity"),
                    part.placed(body.pose),
                );
            }
        }
        for layer in self.layers.values_mut() {
            let mut built = false;
            for half in [&mut layer.solid, &mut layer.sensors] {
                built |= half.settle().map_err(|error| {
                    let (BuildError::SlotOrder(slot)
                    | BuildError::Triangle(slot)
                    | BuildError::InvalidShape(slot, _)) = error;
                    let owner = half.owners[slot as usize] as usize;
                    collider_error(self.rows.bodies[owner].entity, error.to_string())
                })?;
            }
            layer.builds += u64::from(built);
            self.builds += u64::from(built);
        }
        self.needs_sync = false;
        Ok(())
    }
}

/// The colliders of a scene in space, and how each has moved this tick.
#[derive(Default)]
pub(crate) struct SpaceRows {
    motion: Arc<MotionRows>,
    current: Arc<Snapshot>,
    paths: Arc<path::Paths<Vec3>>,
    rows: Rows,
}

#[derive(Clone, Default)]
struct MotionRows {
    start: Rows,
    births: Rows,
    level: level3d::Held,
}

impl MotionRows {
    fn start_of(&self, entity: Entity) -> Option<&Body> {
        self.start.find(entity).or_else(|| self.births.find(entity))
    }
}

fn reuse<T: Default>(storage: &mut Arc<T>) -> &mut T {
    if Arc::get_mut(storage).is_none() {
        *storage = Arc::default();
    }
    Arc::get_mut(storage).expect("space owns its snapshot")
}

impl path::Tracked<Vec3> for SpaceRows {
    fn start_position(&self, entity: Entity) -> Option<Vec3> {
        self.motion.start_of(entity).map(|body| body.position)
    }

    fn paths(&mut self) -> &mut Arc<path::Paths<Vec3>> {
        &mut self.paths
    }
}

impl SpaceRows {
    pub(crate) fn cuts(&self, output: &mut Vec<Entity>) {
        output.extend(
            self.paths
                .iter()
                .filter_map(|(entity, trace)| trace.cut.then_some(*entity)),
        );
    }

    pub(crate) fn end_motion(&mut self) {
        if !self.paths.is_empty() {
            Arc::make_mut(&mut self.paths).clear();
        }
    }

    pub(crate) fn builds(&self) -> u64 {
        self.current.builds
    }

    pub(crate) fn layer_builds(&self, layer: Layer) -> u64 {
        self.current
            .layers
            .get(&layer)
            .map_or(0, |rows| rows.builds)
    }

    pub(crate) fn begin(
        &mut self,
        world: &WorldRead<'_>,
        bindings: &Bindings,
        entities: &LiveDirectory,
        tree: &Tree,
        level: level3d::Held,
    ) {
        let motion = reuse(&mut self.motion);
        collect(world, bindings, entities, tree, &mut motion.start);
        motion.births.clear();
        motion.level = level;
    }

    pub(crate) fn newborn(
        &mut self,
        world: &WorldRead<'_>,
        bindings: &Bindings,
        entity: Entity,
        handle: Handle,
        tree: &Tree,
    ) {
        let births = &mut Arc::make_mut(&mut self.motion).births;
        if births.find(entity).is_none()
            && let Some(body) =
                SpaceColumns::new(world, bindings, tree).body(entity, handle, births)
        {
            let index = births.bodies.partition_point(|row| row.entity < entity);
            births.bodies.insert(index, body);
        }
    }

    fn update(&mut self, context: &ReadContext<'_>) -> Result {
        let world = context.world.expect("space snapshot before rule loans");
        collect(
            world,
            context.bindings,
            context.entities,
            &context.candidate.state.tree,
            &mut self.rows,
        );
        if self.current.needs_sync || self.current.rows != self.rows {
            if let Some((entity, reason)) = self.rows.fault.take() {
                return Err(collider_error(entity, reason));
            }
            reuse(&mut self.current).update(&mut self.rows)?;
        }
        Ok(())
    }
}

fn collect(
    world: &WorldRead<'_>,
    bindings: &Bindings,
    entities: &[(Entity, Handle)],
    tree: &Tree,
    out: &mut Rows,
) {
    let columns = SpaceColumns::new(world, bindings, tree);
    out.clear();
    for &(entity, handle) in entities {
        if let Some(body) = columns.body(entity, handle, out) {
            out.bodies.push(body);
        }
    }
}

struct SpaceColumns<'t> {
    world: &'t WorldRead<'t>,
    tree: &'t Tree,
    colliders: ColumnRead<'t, Stored<Collider3d>>,
    transforms: ColumnRead<'t, Stored<Transform3d>>,
    /// Where what colliders are attached to stands, each worked out once.
    worlds: RefCell<Climb<Transform3d>>,
}

impl<'t> SpaceColumns<'t> {
    fn new(world: &'t WorldRead<'_>, bindings: &Bindings, tree: &'t Tree) -> Self {
        Self {
            world,
            tree,
            colliders: world
                .column(bindings.read())
                .expect("declared collider read"),
            transforms: world
                .column(bindings.read())
                .expect("declared 3D transform read"),
            worlds: RefCell::default(),
        }
    }

    /// Place an entity's collider in the world, adding its parts to the rows.
    fn body(&self, entity: Entity, handle: Handle, out: &mut Rows) -> Option<Body> {
        let collider = &self.colliders.at_slot(handle.slot)?.0;
        if self.tree.is_disabled(entity) {
            return None;
        }
        let local = self
            .transforms
            .at_slot(handle.slot)
            .map_or(Transform3d::ORIGIN, |stored| stored.0);
        let (pose, parent) = if let Some(parent) = self.tree.parent(entity) {
            let worlds = &mut self.worlds.borrow_mut();
            let parent = worlds.world(self.tree, parent, |entity| {
                self.transforms
                    .at_slot(self.world.handle(entity.stable())?.slot)
                    .map(|stored| stored.0)
            });
            (parent.compose(local), (parent.rotation, parent.scale))
        } else {
            (local, (Rot3::IDENTITY, Num::ONE))
        };
        if out.fault.is_none()
            && let Some(reason) = collider.fault()
        {
            out.fault = Some((entity, reason));
        }
        let first = u32::try_from(out.parts.len()).expect("eight parts an entity");
        out.parts.extend_from_slice(collider.parts());
        let last = u32::try_from(out.parts.len()).expect("eight parts an entity");
        let (centre, reach) = extent(collider.parts(), pose);
        Some(Body {
            entity,
            layer: collider.layer(),
            sensor: collider.is_sensor(),
            position: local.position,
            pose,
            parent,
            centre,
            reach,
            parts: first..last,
        })
    }
}

/// The middle of a shape's parts, and the distance from it to their farthest point.
fn extent(parts: &[Part], pose: Transform3d) -> (Vec3, Num) {
    let size = pose.scale.abs();
    if let [one] = parts {
        return (one.centre(pose), one.reach() * size);
    }
    let sum = parts
        .iter()
        .fold(Vec3::ZERO, |sum, part| sum + part.centre(pose));
    let centre = sum / Num::from(parts.len().max(1));
    let reach = parts.iter().fold(Num::ZERO, |far, part| {
        far.max(part.centre(pose).distance(centre) + part.reach() * size)
    });
    (centre, reach)
}

/// A query the engine half refused, by the call and the argument at fault.
pub(crate) fn query_error(call: &str, argument: &str, error: QueryError) -> Error {
    Error::refused(
        "T0310",
        format!("{call}, {argument}"),
        error.to_string(),
        "Use finite values, within 32,768 m of the origin and with no negative size.",
    )
}

fn collider_error(entity: Entity, reason: String) -> Error {
    Error::refused(
        "T0310",
        format!("Collider3d of entity {entity}"),
        reason,
        "Use one to eight parts of finite size, within 32,768 m of the origin.",
    )
}

#[doc(hidden)]
/// ```
/// use thrum::prelude::*;
/// use thrum::__derive::Param;
/// let _scratch = <Space3d as Param>::State::default();
/// ```
pub struct Space3dLoan {
    current: Arc<Snapshot>,
    motion: Arc<MotionRows>,
    paths: Arc<path::Paths<Vec3>>,
    tick_dt: Num,
    level: level3d::Held,
    requests: Option<Arc<Mutex<Requests>>>,
}

/// Read-only queries of the colliders in space and the 3D level, at a rule's entry.
#[derive(Clone, Copy)]
/// ```
/// use thrum::prelude::*;
/// const ENEMIES: Layer = Layer::new("enemies");
/// fn surrounded(space: Space3d, at: Vec3) -> bool { space.within(at, 4).on(ENEMIES).count() > 3 }
/// ```
pub struct Space3d<'t> {
    view: &'t Space3dLoan,
    at_start: bool,
}

impl Space3d<'_> {
    /// Query colliders as they stood when the tick began.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// fn near_before_move(space: Space3d) -> bool { space.at_tick_start().within(Vec3::ZERO, 2).any() }
    /// ```
    pub const fn at_tick_start(self) -> Self {
        Self {
            view: self.view,
            at_start: true,
        }
    }

    fn rows(&self) -> &Rows {
        if self.at_start {
            &self.view.motion.start
        } else {
            &self.view.current.rows
        }
    }
}

#[expect(
    unsafe_code,
    reason = "space copies rule-entry rows before any parameter is lent"
)]
// SAFETY: Space holds only its own immutable copies, declared as rule-entry reads.
unsafe impl Param for Space3d<'_> {
    type State = Space3dLoan;
    type Item<'t> = Space3d<'t>;

    fn describe(_: &str, list: &mut ParameterList) {
        list.0.0.push(Parameter::Space3d);
    }

    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        *state = Space3dLoan::default();
        let mut rows = context.candidate.space3d.lock().expect("rule-entry space");
        rows.update(context)?;
        state.current.clone_from(&rows.current);
        state.motion.clone_from(&rows.motion);
        state.paths.clone_from(&rows.paths);
        state.tick_dt = context.tick.dt();
        state.level = context.candidate.state.level3d.clone();
        state.requests = Some(Arc::clone(&context.candidate.requests));
        Ok(())
    }

    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> Self::Item<'t> {
        Space3d {
            view: state,
            at_start: false,
        }
    }

    fn journal(state: &mut Self::State, _: &mut Context<'_, '_>) -> Result {
        // Leave the reusable snapshots in the shared store when the rule ends.
        *state = Space3dLoan::default();
        Ok(())
    }
}

static EMPTY_PATHS: LazyLock<Arc<path::Paths<Vec3>>> = LazyLock::new(Arc::default);
static EMPTY_MOTION: LazyLock<Arc<MotionRows>> = LazyLock::new(Arc::default);
static EMPTY_SNAPSHOT: LazyLock<Arc<Snapshot>> = LazyLock::new(Arc::default);

impl Default for Space3dLoan {
    fn default() -> Self {
        Self {
            current: Arc::clone(&EMPTY_SNAPSHOT),
            motion: Arc::clone(&EMPTY_MOTION),
            paths: Arc::clone(&EMPTY_PATHS),
            tick_dt: Num::ZERO,
            level: level3d::Held::default(),
            requests: None,
        }
    }
}

impl ReadOnly for Space3d<'_> {}
