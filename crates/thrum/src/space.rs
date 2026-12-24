use std::{
    cell::RefCell,
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use thrum_core::{
    Handle,
    profile::Vector,
    sim::{ColumnRead, WorldRead},
};
use thrum_sim2d::{Circle, CircleIndex};

use crate::{
    Angle, Component, Data, Entity, Error, Num, Result, Transform2d, Transform3d, Vec2,
    data::Stored,
    entity::family::{Climb, Tree},
    rule::{
        access::{Bindings, Parameter},
        params::{Context, Param, ParameterList, ReadContext, ReadOnly},
    },
    runtime::{LiveDirectory, Requests},
    transform::Transform,
    vec2,
};

/// A stable name for a collision layer.
#[derive(Data, Copy, Eq, Ord, PartialOrd)]
/// ```
/// use thrum::prelude::*;
/// const WALLS: Layer = Layer::new("walls");
/// assert_eq!(WALLS, Layer::new("walls"));
/// ```
pub struct Layer(u128);

impl Layer {
    /// Name a collision layer.
    /// ```
    /// use thrum::prelude::*;
    /// assert_ne!(Layer::new("walls"), Layer::new("coins"));
    /// ```
    pub const fn new(name: &str) -> Self {
        Self(crate::data::schema_id(name, &[]))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Geometry {
    Circle(Num),
    Rect(Vec2),
    Capsule(Num, Num),
    /// A convex polygon's points about the entity, as given: `count` may exceed the eight
    /// held, and the points may not be convex, so a body's startup check can name the fault.
    Polygon([Vec2; MAX_POLYGON_POINTS], u8),
}

/// The most points a polygon collider holds.
pub(crate) const MAX_POLYGON_POINTS: usize = 8;

impl Geometry {
    /// The radius of the circle about the centre that holds a polygon.
    fn polygon_bound(points: &[Vec2]) -> Num {
        points
            .iter()
            .fold(Num::ZERO, |far, point| far.max(point.length()))
    }

    /// The geometry of an entity with this scale. A mirrored entity keeps its collider's sides.
    pub(crate) fn scaled(self, scale: Num) -> Self {
        let by = scale.abs();
        match self {
            Self::Circle(radius) => Self::Circle(radius * by),
            Self::Rect(half) => Self::Rect(half * by),
            Self::Capsule(radius, half) => Self::Capsule(radius * by, half * by),
            Self::Polygon(points, count) => Self::Polygon(points.map(|point| point * by), count),
        }
    }

    /// How far it reaches from its centre along the longer of its sides.
    pub(crate) fn reach(self) -> Num {
        match self {
            Self::Circle(radius) => radius,
            Self::Rect(half) => half.x.max(half.y),
            Self::Capsule(radius, half) => radius + half,
            Self::Polygon(points, count) => {
                Self::polygon_bound(&points[..usize::from(count).min(MAX_POLYGON_POINTS)])
            }
        }
    }

    /// How far it reaches from its centre that way, a unit direction.
    pub(crate) fn reach_along(self, way: Vec2) -> Num {
        match self {
            Self::Rect(half) => half.x * way.x.abs() + half.y * way.y.abs(),
            Self::Capsule(radius, half) => radius + half * way.y.abs(),
            Self::Circle(_) | Self::Polygon(..) => self.reach(),
        }
    }

    /// The shape `Space2d` asks about: a polygon is the circle that bounds it.
    pub(crate) fn queried(self) -> Self {
        match self {
            Self::Polygon(points, count) => Self::Circle(Self::polygon_bound(
                &points[..usize::from(count).min(MAX_POLYGON_POINTS)],
            )),
            other => other,
        }
    }
}

// The collider's declaration is pinned: a polygon is a fourth kind, and the three kinds
// before it keep the schema and the encoding they had, so no game's world digest moves.
impl Data for Geometry {
    const SCHEMA: &'static str = "thrum::space::GeometryCircle(Num) Rect(Vec2) Capsule(Num, Num)";
    const SCHEMA_ID: u128 = crate::data::schema_id(
        Self::SCHEMA,
        &[
            Num::SCHEMA_ID,
            Vec2::SCHEMA_ID,
            Num::SCHEMA_ID,
            Num::SCHEMA_ID,
        ],
    );
    const MAX_ENCODED_BYTES: usize = 4 + 1 + MAX_POLYGON_POINTS * 8;

    fn same_encoding(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Circle(a), Self::Circle(b)) => a.same_encoding(b),
            (Self::Rect(a), Self::Rect(b)) => a.same_encoding(b),
            (Self::Capsule(a, b), Self::Capsule(c, d)) => a.same_encoding(c) && b.same_encoding(d),
            (Self::Polygon(a, m), Self::Polygon(b, n)) => {
                m == n && a.iter().zip(b).all(|(a, b)| a.same_encoding(b))
            }
            _ => false,
        }
    }

    fn write(&self, writer: &mut crate::__derive::DataWriter<'_, '_>) {
        match self {
            Self::Circle(radius) => {
                0_u32.write(writer);
                radius.write(writer);
            }
            Self::Rect(half) => {
                1_u32.write(writer);
                half.write(writer);
            }
            Self::Capsule(radius, half) => {
                2_u32.write(writer);
                radius.write(writer);
                half.write(writer);
            }
            Self::Polygon(points, count) => {
                3_u32.write(writer);
                count.write(writer);
                for point in points {
                    point.write(writer);
                }
            }
        }
    }

    fn read(
        reader: &mut crate::__derive::DataReader<'_, '_>,
    ) -> std::result::Result<Self, crate::__derive::InvalidData> {
        Ok(match u32::read(reader)? {
            0 => Self::Circle(reader.field("0")?),
            1 => Self::Rect(reader.field("0")?),
            2 => Self::Capsule(reader.field("0")?, reader.field("1")?),
            3 => {
                let count: u8 = reader.field("count")?;
                let mut points = [Vec2::ZERO; MAX_POLYGON_POINTS];
                for point in &mut points {
                    *point = reader.field("points")?;
                }
                Self::Polygon(points, count)
            }
            _ => return Err(crate::__derive::InvalidData),
        })
    }
}

/// A shape that detects contact in the plane.
#[derive(Component)]
/// ```
/// use thrum::prelude::*;
/// let body = Collider2d::circle(0.5);
/// assert_eq!(body, Collider2d::circle(0.5));
/// ```
pub struct Collider2d {
    geometry: Geometry,
    offset: Vec2,
    layer: Layer,
}

impl Collider2d {
    // Keep the serialized collider declaration stable across SDK packages.
    pub(crate) const fn geometry(self) -> Geometry {
        self.geometry
    }

    pub(crate) fn centre_at(self, position: Vec2) -> Vec2 {
        position + self.offset
    }

    /// A circle with the given radius.
    /// ```
    /// use thrum::prelude::*;
    /// let _ball = Collider2d::circle(0.5);
    /// ```
    pub fn circle(radius: impl Into<Num>) -> Self {
        Self::new(Geometry::Circle(radius.into()))
    }

    /// A rectangle with the given full width and height.
    /// ```
    /// use thrum::prelude::*;
    /// let _crate = Collider2d::rect(2.0, 1.5);
    /// ```
    pub fn rect(width: impl Into<Num>, height: impl Into<Num>) -> Self {
        Self::new(Geometry::Rect(vec2(width, height) / 2))
    }

    /// A vertical capsule with the given radius and full length, including caps.
    /// ```
    /// use thrum::prelude::*;
    /// let _walker = Collider2d::capsule(0.5, 2.0);
    /// ```
    pub fn capsule(radius: impl Into<Num>, length: impl Into<Num>) -> Self {
        let radius = radius.into();
        Self::new(Geometry::Capsule(
            radius,
            (length.into() / 2 - radius).max(0),
        ))
    }

    fn new(geometry: Geometry) -> Self {
        Self {
            geometry,
            offset: Vec2::ZERO,
            layer: Layer::new("default"),
        }
    }

    /// A convex polygon of three to eight points about the entity, in either winding. It
    /// is a rigid body's shape only: a game that gives it no `Body2d`, more than eight
    /// points or points that are not convex is refused at startup. `Space2d` finds it by
    /// the circle that bounds it.
    /// ```
    /// use thrum::prelude::*;
    /// let _wedge = Collider2d::polygon(&[vec2(-1, 0), vec2(1, 0), vec2(0, 1)]);
    /// ```
    pub fn polygon(points: &[Vec2]) -> Self {
        let mut held = [Vec2::ZERO; MAX_POLYGON_POINTS];
        for (slot, point) in held.iter_mut().zip(points) {
            *slot = *point;
        }
        let count = u8::try_from(points.len()).unwrap_or(u8::MAX);
        Self::new(Geometry::Polygon(held, count))
    }

    pub(crate) const fn offset_now(self) -> Vec2 {
        self.offset
    }
    /// Place the shape relative to its entity's origin.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// let _lower = Collider2d::circle(0.25).offset(0, -1);
    /// ```
    pub fn offset(mut self, x: impl Into<Num>, y: impl Into<Num>) -> Self {
        self.offset = vec2(x, y);
        self
    }

    /// Put the shape on a named collision layer.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// let _coin = Collider2d::circle(0.25).on(Layer::new("coins"));
    /// ```
    pub const fn on(mut self, layer: Layer) -> Self {
        self.layer = layer;
        self
    }
}

/// The closed, axis-aligned bounds of a rectangle.
#[derive(Data, Copy, Default)]
/// ```
/// use thrum::prelude::*;
/// let arena = Rect::new(vec2(-2, -1), vec2(2, 1));
/// assert!(arena.contains(Vec2::ZERO));
/// ```
pub struct Rect {
    /// Lower corner.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Rect::centered(Vec2::ZERO, 4, 2).min, vec2(-2, -1));
    /// ```
    pub min: Vec2,
    /// Upper corner.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Rect::centered(Vec2::ZERO, 4, 2).max, vec2(2, 1));
    /// ```
    pub max: Vec2,
}

impl Rect {
    /// Make a rectangle from its lower and upper corners.
    /// ```
    /// use thrum::prelude::*;
    /// assert!(Rect::new(vec2(0, 0), vec2(2, 2)).contains(vec2(0, 2)));
    /// ```
    pub const fn new(min: Vec2, max: Vec2) -> Self {
        Self { min, max }
    }

    /// Make a rectangle centred at the given point.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Rect::centered(vec2(1, 2), 4, 4).center(), vec2(1, 2));
    /// ```
    pub fn centered(centre: Vec2, width: impl Into<Num>, height: impl Into<Num>) -> Self {
        let half = vec2(width, height) / 2;
        Self::new(centre - half, centre + half)
    }

    /// The centre of the rectangle.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Rect::new(vec2(0, 2), vec2(4, 4)).center(), vec2(2, 3));
    /// ```
    pub fn center(self) -> Vec2 {
        (self.min + self.max) / 2
    }

    /// Whether this point lies within the closed bounds.
    /// ```
    /// use thrum::prelude::*;
    /// assert!(Rect::new(vec2(0, 0), vec2(2, 2)).contains(vec2(1, 1)));
    /// ```
    pub fn contains(self, point: Vec2) -> bool {
        point.x >= self.min.x
            && point.x <= self.max.x
            && point.y >= self.min.y
            && point.y <= self.max.y
    }
}

/// The collision grid's cell size, fixed for a scene.
#[derive(Data, Copy)]
/// ```
/// use thrum::prelude::*;
/// let size: thrum::CellSize = Space2d::cells(4);
/// Scene::<()>::default().space2d(size);
/// ```
pub struct CellSize(pub(crate) Num);

impl Default for CellSize {
    fn default() -> Self {
        Self(crate::num(4.0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Body {
    entity: Entity,
    centre: Vec2,
    position: Vec2,
    parent_turn: Angle,
    parent_scale: Num,
    collider: Collider2d,
}

impl Body {
    fn world_path_point(self, local: Vec2) -> Vec2 {
        self.centre
            + self
                .parent_turn
                .rotate((local - self.position) * self.parent_scale)
    }

    fn circle(self, slot: u32) -> Circle {
        let radius = match self.collider.geometry.queried() {
            Geometry::Circle(radius) => radius,
            Geometry::Rect(half) => half.length().max(half.x.abs()).max(half.y.abs()),
            Geometry::Capsule(radius, half) => radius + half,
            Geometry::Polygon(..) => unreachable!("a queried polygon is its bounding circle"),
        };
        Circle {
            slot,
            centre: planar(self.centre),
            radius: radius.0,
        }
    }
}

pub(crate) fn planar(point: Vec2) -> Vector {
    Vector {
        x: point.x.0,
        y: point.y.0,
    }
}

pub(crate) fn from_planar(point: Vector) -> Vec2 {
    vec2(Num(point.x), Num(point.y))
}

#[derive(Default)]
struct Snapshot {
    // A failed rebuild can leave earlier layers updated. Retry against each
    // layer before reusing the aggregate list.
    needs_sync: bool,
    bodies: Vec<Body>,
    layers: BTreeMap<Layer, LayerRows>,
    builds: u64,
}

struct LayerRows {
    bodies: Vec<Body>,
    next: Vec<Body>,
    circles: Vec<Circle>,
    grid: CircleIndex,
    has_non_circles: bool,
    builds: u64,
}

impl Snapshot {
    fn update(&mut self, bodies: &[Body], cell: CellSize) -> Result {
        self.needs_sync = true;
        for rows in self.layers.values_mut() {
            rows.next.clear();
        }
        for &body in bodies {
            let rows = match self.layers.entry(body.collider.layer) {
                std::collections::btree_map::Entry::Occupied(rows) => rows.into_mut(),
                std::collections::btree_map::Entry::Vacant(rows) => rows.insert(LayerRows {
                    bodies: Vec::new(),
                    next: Vec::new(),
                    circles: Vec::new(),
                    grid: CircleIndex::new(cell.0.0).map_err(spatial_error)?,
                    has_non_circles: false,
                    builds: 0,
                }),
            };
            rows.next.push(body);
        }
        for rows in self.layers.values_mut() {
            if rows.bodies == rows.next {
                continue;
            }
            let same_collision = rows.bodies.len() == rows.next.len()
                && rows.bodies.iter().zip(&rows.next).all(|(a, b)| {
                    a.entity == b.entity && a.centre == b.centre && a.collider == b.collider
                });
            if same_collision {
                std::mem::swap(&mut rows.bodies, &mut rows.next);
                continue;
            }
            rows.circles.clear();
            rows.circles.extend(
                rows.next.iter().enumerate().map(|(slot, body)| {
                    body.circle(u32::try_from(slot).expect("one row per entity"))
                }),
            );
            rows.grid.build(&rows.circles).map_err(spatial_error)?;
            rows.has_non_circles = rows
                .next
                .iter()
                .any(|body| !matches!(body.collider.geometry, Geometry::Circle(_)));
            std::mem::swap(&mut rows.bodies, &mut rows.next);
            self.builds += 1;
            rows.builds += 1;
        }
        self.bodies.clear();
        self.bodies.extend_from_slice(bodies);
        self.needs_sync = false;
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct SpaceRows {
    cell: Option<CellSize>,
    motion: Arc<MotionRows>,
    current: Arc<Snapshot>,
    paths: Arc<path::Paths>,
    rows: Vec<Body>,
}

#[derive(Clone, Default)]
struct MotionRows {
    start: Vec<Body>,
    start_layers: BTreeMap<Layer, Vec<usize>>,
    births: Vec<Body>,
    level: Arc<crate::level::Built>,
}

impl MotionRows {
    fn index_start(&mut self) {
        for rows in self.start_layers.values_mut() {
            rows.clear();
        }
        for (index, body) in self.start.iter().enumerate() {
            self.start_layers
                .entry(body.collider.layer)
                .or_default()
                .push(index);
        }
    }
}

fn reuse<T: Default>(storage: &mut Arc<T>) -> &mut T {
    if Arc::get_mut(storage).is_none() {
        *storage = Arc::default();
    }
    Arc::get_mut(storage).expect("space owns its snapshot")
}

impl path::Tracked<Vec2> for SpaceRows {
    fn start_position(&self, entity: Entity) -> Option<Vec2> {
        [&self.motion.start, &self.motion.births]
            .into_iter()
            .find_map(|bodies| {
                bodies
                    .binary_search_by_key(&entity, |body| body.entity)
                    .ok()
                    .map(|index| bodies[index].position)
            })
    }

    fn paths(&mut self) -> &mut Arc<path::Paths> {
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
        level: &Arc<crate::level::Built>,
    ) {
        let motion = reuse(&mut self.motion);
        collect(world, bindings, entities, tree, &mut motion.start);
        motion.index_start();
        motion.births.clear();
        motion.level.clone_from(level);
    }

    pub(crate) fn newborn(
        &mut self,
        world: &WorldRead<'_>,
        bindings: &Bindings,
        entity: Entity,
        handle: Handle,
        tree: &Tree,
    ) {
        if let Some(body) = SpaceColumns::new(world, bindings, tree).body(entity, handle) {
            let start = &mut Arc::make_mut(&mut self.motion).births;
            let index = start.partition_point(|row| row.entity < entity);
            if start.get(index).is_none_or(|row| row.entity != entity) {
                start.insert(index, body);
            }
        }
    }

    fn update(&mut self, context: &ReadContext<'_>) -> Result {
        let cell = context.candidate.state.space_cell.unwrap_or_default();
        if self.cell != Some(cell) {
            self.current = Arc::default();
            self.cell = Some(cell);
        }
        let world = context.world.expect("space snapshot before rule loans");
        collect(
            world,
            context.bindings,
            context.entities,
            &context.candidate.state.tree,
            &mut self.rows,
        );
        if self.current.needs_sync || self.current.bodies != self.rows {
            reuse(&mut self.current).update(&self.rows, cell)?;
        }
        Ok(())
    }
}

fn collect(
    world: &WorldRead<'_>,
    bindings: &Bindings,
    entities: &[(Entity, Handle)],
    tree: &Tree,
    out: &mut Vec<Body>,
) {
    let columns = SpaceColumns::new(world, bindings, tree);
    out.clear();
    out.extend(
        entities
            .iter()
            .filter_map(|&(entity, handle)| columns.body(entity, handle)),
    );
}

struct SpaceColumns<'t> {
    world: &'t WorldRead<'t>,
    tree: &'t Tree,
    colliders: ColumnRead<'t, Stored<Collider2d>>,
    two: ColumnRead<'t, Stored<Transform2d>>,
    three: ColumnRead<'t, Stored<Transform3d>>,
    /// Where what colliders are attached to stands, each worked out once.
    worlds: RefCell<(Climb<Transform2d>, Climb<Transform3d>)>,
}

impl<'t> SpaceColumns<'t> {
    fn new(world: &'t WorldRead<'_>, bindings: &Bindings, tree: &'t Tree) -> Self {
        Self {
            world,
            tree,
            colliders: world
                .column(bindings.read())
                .expect("declared collider read"),
            two: world
                .column(bindings.read())
                .expect("declared 2D transform read"),
            three: world
                .column(bindings.read())
                .expect("declared 3D transform read"),
            worlds: RefCell::default(),
        }
    }

    fn body(&self, entity: Entity, handle: Handle) -> Option<Body> {
        let mut collider = self.colliders.at_slot(handle.slot)?.0;
        if self.tree.is_disabled(entity) {
            return None;
        }
        let offset = collider.offset;
        let parent = self.tree.parent(entity);
        let mut parent_turn = Angle::ZERO;
        let mut parent_scale = Num::ONE;
        let (position, centre, scale) = if let Some(local) = self.two.at_slot(handle.slot) {
            let at = if let Some(parent) = parent {
                let worlds = &mut self.worlds.borrow_mut().0;
                let parent = worlds.world(self.tree, parent, |entity| {
                    self.two
                        .at_slot(self.world.handle(entity.stable())?.slot)
                        .map(|stored| stored.0)
                });
                parent_turn = parent.turn;
                parent_scale = parent.scale;
                parent.compose(local.0)
            } else {
                local.0
            };
            (
                local.0.position,
                at.position + at.turn.rotate(offset * at.scale),
                at.scale,
            )
        } else if let Some(local) = self.three.at_slot(handle.slot) {
            let at = if parent.is_some() {
                let worlds = &mut self.worlds.borrow_mut().1;
                worlds.world(self.tree, entity, |entity| {
                    self.three
                        .at_slot(self.world.handle(entity.stable())?.slot)
                        .map(|stored| stored.0)
                })
            } else {
                local.0
            };
            let shift =
                at.rotation
                    .rotate(crate::vec3(offset.x * at.scale, 0, offset.y * at.scale));
            (
                vec2(local.0.position.x, local.0.position.z),
                vec2(at.position.x + shift.x, at.position.z + shift.z),
                at.scale,
            )
        } else {
            (Vec2::ZERO, offset, Num::ONE)
        };
        collider.geometry = collider.geometry.scaled(scale);
        Some(Body {
            entity,
            centre,
            position,
            parent_turn,
            parent_scale,
            collider,
        })
    }
}

pub(crate) fn spatial_error(error: thrum_sim2d::QueryError) -> Error {
    Error::refused(
        "T0310",
        "Space2d",
        format!("invalid collision geometry: {error}"),
        "Use finite positions and nonnegative sizes within the collision domain.",
    )
}

#[doc(hidden)]
/// ```
/// use thrum::prelude::*;
/// use thrum::__derive::Param;
/// let _scratch = <Space2d as Param>::State::default();
/// ```
pub struct SpaceLoan {
    current: Arc<Snapshot>,
    motion: Arc<MotionRows>,
    paths: Arc<path::Paths>,
    tick_dt: Num,
    level: Arc<crate::level::Built>,
    level_count: usize,
    requests: Option<Arc<Mutex<Requests>>>,
}

/// Read-only spatial queries at a rule's entry.
#[derive(Clone, Copy)]
/// ```
/// use thrum::prelude::*;
/// fn nearby(space: Space2d) -> usize { space.within(Vec2::ZERO, 8).count() }
/// ```
pub struct Space2d<'t> {
    view: &'t SpaceLoan,
    at_start: bool,
}

impl Space2d<'_> {
    /// Use this grid cell size for a scene.
    /// ```
    /// use thrum::prelude::*;
    /// Scene::<()>::default().space2d(Space2d::cells(4));
    /// ```
    pub fn cells(size: impl Into<Num>) -> CellSize {
        CellSize(size.into())
    }

    /// Query colliders as they stood when the tick began.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// fn near_before_move(space: Space2d) -> bool { space.at_tick_start().within(Vec2::ZERO, 2).any() }
    /// ```
    pub const fn at_tick_start(self) -> Self {
        Self {
            view: self.view,
            at_start: true,
        }
    }
}

#[expect(
    unsafe_code,
    reason = "space copies rule-entry rows before any parameter is lent"
)]
// SAFETY: Space holds only its own immutable copies, declared as rule-entry reads.
unsafe impl Param for Space2d<'_> {
    type State = SpaceLoan;
    type Item<'t> = Space2d<'t>;

    fn describe(_: &str, list: &mut ParameterList) {
        list.0.0.push(Parameter::Space);
    }

    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        *state = SpaceLoan::default();
        let mut rows = context.candidate.space.lock().expect("rule-entry space");
        rows.update(context)?;
        state.current.clone_from(&rows.current);
        state.motion.clone_from(&rows.motion);
        state.paths.clone_from(&rows.paths);
        state.tick_dt = context.tick.dt();
        state
            .level
            .clone_from(&context.candidate.state.level_built.0);
        state.level_count = context.candidate.state.level.count();
        state.requests = Some(Arc::clone(&context.candidate.requests));
        Ok(())
    }

    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> Self::Item<'t> {
        Space2d {
            view: state,
            at_start: false,
        }
    }

    fn journal(state: &mut Self::State, _: &mut Context<'_, '_>) -> Result {
        // Leave the reusable snapshots in the shared store when the rule ends.
        state.current = Arc::clone(&EMPTY_SNAPSHOT);
        state.motion = Arc::clone(&EMPTY_MOTION);
        state.paths = Arc::clone(&EMPTY_PATHS);
        state.level = Arc::clone(&crate::level::EMPTY_LEVEL);
        state.requests = None;
        Ok(())
    }
}

static EMPTY_PATHS: std::sync::LazyLock<Arc<path::Paths>> = std::sync::LazyLock::new(Arc::default);
static EMPTY_MOTION: std::sync::LazyLock<Arc<MotionRows>> = std::sync::LazyLock::new(Arc::default);
static EMPTY_SNAPSHOT: std::sync::LazyLock<Arc<Snapshot>> = std::sync::LazyLock::new(Arc::default);

impl Default for SpaceLoan {
    fn default() -> Self {
        Self {
            current: Arc::clone(&EMPTY_SNAPSHOT),
            motion: Arc::clone(&EMPTY_MOTION),
            paths: Arc::clone(&EMPTY_PATHS),
            tick_dt: Num::ZERO,
            level: Arc::clone(&crate::level::EMPTY_LEVEL),
            level_count: 0,
            requests: None,
        }
    }
}

impl ReadOnly for Space2d<'_> {}

mod movement;
pub(crate) mod path;
pub use movement::{Move2d, Moved2d, Side};
mod query;
pub(crate) use query::{BodyPath, Filter};
pub use query::{Found, Hit, Layers, Motion, Near, Swept};

#[cfg(test)]
mod tests {
    impl super::SpaceRows {
        pub(crate) fn path_count(&self) -> usize {
            self.paths.len()
        }
    }
}
