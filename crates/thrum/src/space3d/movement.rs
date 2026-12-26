use smallvec::SmallVec;
use thrum_core::profile::StateEncode;
use thrum_sim3d::{
    DOMAIN_BOUND, MAX_MOVE_CONTACTS, MAX_MOVE_MOTION, MoveContact, MoveIndex, MoveResult,
    MoveScene, MoveSettings, MoveSurface, MoveTarget, QueryError, Shape, Vector3, move_shape,
};

use crate::{
    Angle, Collider3d, Entity, Error, Layer, Layers, Level3d, Num, Result, Transform3d, Vec3,
    space::{
        Filter,
        path::{Path, Waypoint},
    },
};

use super::{
    Hit3d, Rows, Shapes, Source, Space3d, Surface, finite, from_point, point, query_error,
};

/// The gap a move keeps from what it stands on. The moved shape is raised by it, so that an
/// entity whose origin is at its foot stands at the height of the floor.
fn ride() -> Num {
    Num::from(3) / 256
}

/// A stair or a drop of just the height asked for is still taken, though its walker rides.
fn reach(height: Num) -> Num {
    if height > 0 {
        height + Num::from(1) / 64
    } else {
        height
    }
}

/// The least upward part of a normal that a slope no steeper than this has.
pub(crate) fn walkable(slope: Angle) -> Num {
    (slope.direction().x - Num::from(1) / 1_024).max(0)
}

/// A character move awaiting its layer selection.
///
/// It slides along what it meets, walks slopes up to 45 degrees, climbs steps of 0.3 m and
/// stays on the ground over drops of 0.3 m. Each is a call to change where a character differs.
/// The shape keeps its own turn and never takes the entity's.
///
/// ```
/// use thrum::prelude::*;
/// const GROUND: Layer = Layer::new("ground");
/// fn climb(moving: thrum::Move3d) -> thrum::Moved3d {
///     moving.max_slope(Angle::degrees(60)).step_up(0.5).on(GROUND)
/// }
/// ```
pub struct Move3d<'t> {
    source: Source<'t>,
    call: &'static str,
    from: Vec3,
    shape: Collider3d,
    step: Vec3,
    filter: Filter,
    up: Vec3,
    max_slope: Angle,
    step_up: Num,
    snap_down: Num,
}

impl<'t> Space3d<'t> {
    /// Move a character against the level and current colliders, passing through sensors.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const SOLID: Layer = Layer::new("solid");
    /// fn walk(space: Space3d, mover: Single<(Entity, &mut Transform3d, &Collider3d)>, tick: Tick) {
    ///     let (me, at, shape) = mover.into_inner();
    ///     let moved = space.move_shape(at.position, shape, vec3(0, -1, -4) * tick.dt()).except(me).on(SOLID);
    ///     at.follow(&moved);
    /// }
    /// ```
    pub fn move_shape(&self, from: Vec3, shape: &Collider3d, step: Vec3) -> Move3d<'t> {
        Move3d::new(self.source(), "Space3d::move_shape", from, shape, step)
    }
}

impl<'t> Move3d<'t> {
    pub(crate) fn fixed(level: Level3d<'t>, from: Vec3, shape: &Collider3d, step: Vec3) -> Self {
        let source = Source { space: None, level };
        Self::new(source, "Level3d::move_shape", from, shape, step)
    }

    fn new(
        source: Source<'t>,
        call: &'static str,
        from: Vec3,
        shape: &Collider3d,
        step: Vec3,
    ) -> Self {
        Self {
            source,
            call,
            from,
            shape: *shape,
            step,
            filter: Filter::default(),
            up: Vec3::UP,
            max_slope: Angle::degrees(45),
            step_up: Num::from(3) / 10,
            snap_down: Num::from(3) / 10,
        }
    }

    /// The direction used to distinguish floors from ceilings. It must have a length.
    #[must_use]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn on_the_ceiling(moving: thrum::Move3d) -> thrum::Move3d { moving.up(vec3(0, -1, 0)) }
    /// ```
    pub fn up(mut self, direction: Vec3) -> Self {
        self.up = direction.normalized_or_zero();
        self
    }

    /// Skip the collider of the moving character.
    #[must_use]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn ignore_self(moving: thrum::Move3d, me: Entity) -> thrum::Move3d { moving.except(me) }
    /// ```
    pub const fn except(mut self, entity: Entity) -> Self {
        self.filter.except = Some(entity);
        self
    }

    /// The steepest ground that can be walked on, from 0 to 90 degrees. It is 45 degrees unless
    /// said. Steeper ground is a wall.
    #[must_use]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn goat(moving: thrum::Move3d) -> thrum::Move3d { moving.max_slope(Angle::degrees(65)) }
    /// ```
    pub const fn max_slope(mut self, slope: Angle) -> Self {
        self.max_slope = slope;
        self
    }

    /// The highest step a character on the ground climbs without a jump, from the floor it stands
    /// on. It is 0.3 m unless said, and zero climbs none. The rim of anything higher is a wall.
    #[must_use]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn wheels(moving: thrum::Move3d) -> thrum::Move3d { moving.step_up(0) }
    /// ```
    pub fn step_up(mut self, height: impl Into<Num>) -> Self {
        self.step_up = height.into();
        self
    }

    /// The deepest drop a character on the ground follows instead of leaving it. It is 0.3 m
    /// unless said, and zero follows none. A move that rises is never held down.
    #[must_use]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn ski(moving: thrum::Move3d) -> thrum::Move3d { moving.snap_down(0) }
    /// ```
    pub fn snap_down(mut self, height: impl Into<Num>) -> Self {
        self.snap_down = height.into();
        self
    }

    /// Advance against these layers, sliding along contacts.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const GROUND: Layer = Layer::new("ground");
    /// fn walk(moving: thrum::Move3d) -> thrum::Moved3d { moving.on(GROUND) }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn on(mut self, layers: impl Into<Layers>) -> Moved3d {
        self.filter.layers = Some(layers.into());
        self.resolve()
    }

    /// Advance against every layer.
    #[cfg(feature = "play")]
    #[cfg_attr(feature = "dev", track_caller)]
    pub(crate) fn on_all(self) -> Moved3d {
        self.resolve()
    }

    /// Advance against what a filter lets through.
    #[cfg_attr(feature = "dev", track_caller)]
    pub(crate) fn through(mut self, filter: Filter) -> Moved3d {
        self.filter = filter;
        self.resolve()
    }

    /// Whether the shape stands on a floor where it is, on any layer.
    #[cfg_attr(feature = "dev", track_caller)]
    pub(crate) fn stands(self) -> bool {
        self.resolve().on_floor()
    }

    #[cfg_attr(feature = "dev", track_caller)]
    fn resolve(&self) -> Moved3d {
        match self.run() {
            Ok(moved) => moved,
            Err(error) => {
                self.source.level.refuse(error);
                Moved3d {
                    position: self.from,
                    path: Path::straight(self.from, self.from),
                    hits: SmallVec::new(),
                    rest: [None; 3],
                    result: None,
                }
            }
        }
    }

    fn refused(&self, argument: &str, reason: impl Into<String>, fix: &'static str) -> Error {
        Error::refused(
            "T0310",
            format!("{}, {argument}", self.call),
            reason.into(),
            fix,
        )
    }

    /// Name the argument at fault before the engine half can only say that one is.
    fn check(&self) -> Result<Shape> {
        let bound = Num::from(DOMAIN_BOUND);
        if !finite(self.from)
            || [self.from.x, self.from.y, self.from.z]
                .iter()
                .any(|axis| axis.abs() > bound)
        {
            return Err(self.refused(
                "from",
                format!("{:?} is outside the world", self.from),
                "Keep a mover within 32,768 m of the origin on each axis.",
            ));
        }
        if !finite(self.step) || self.step.length() > MAX_MOVE_MOTION {
            let reason = if finite(self.step) {
                "is too far to move in one tick"
            } else {
                "is not finite"
            };
            return Err(self.refused(
                "step",
                format!("{:?} {reason}", self.step),
                "Give a finite step of 4,096 m or less, and use teleport for a jump between places.",
            ));
        }
        if !finite(self.up) || self.up == Vec3::ZERO {
            return Err(self.refused(
                "up",
                "the direction is not finite, or has no length",
                "Give a finite direction with a length.",
            ));
        }
        let slope = self.max_slope.direction();
        if slope.x < 0 || slope.y < 0 {
            return Err(self.refused(
                "max_slope",
                format!("{:?} is not a slope", self.max_slope),
                "Give an angle from 0 to 90 degrees.",
            ));
        }
        for (name, height) in [("step_up", self.step_up), ("snap_down", self.snap_down)] {
            if !height.0.is_finite() || height < 0 {
                return Err(self.refused(
                    name,
                    format!("{height:?} is not a height"),
                    "Give a finite height of zero or more.",
                ));
            }
        }
        let fix = "Move one sphere, capsule or cuboid, and leave a compound or a sensor to be met.";
        if let Some(fault) = self.shape.fault() {
            return Err(self.refused("shape", fault, fix));
        }
        if self.shape.is_sensor() {
            return Err(self.refused("shape", "a sensor cannot be moved", fix));
        }
        let [part] = self.shape.parts() else {
            return Err(self.refused("shape", "a compound cannot be moved", fix));
        };
        Ok(part.placed(Transform3d::from(self.from + self.up * ride())))
    }

    fn run(&self) -> Result<Moved3d> {
        let mover = self.check()?;
        let mut start = Shapes::default();
        let mut met = SmallVec::<[Met<'_>; 4]>::new();
        if let Some(space) = &self.source.space {
            let rows = space.rows();
            if space.at_start {
                self.gather(rows, &mut start)?;
                met.push(Met::new(rows, &start, None));
            } else {
                let layers = &space.view.current.layers;
                met.extend(
                    layers
                        .iter()
                        .filter(|&(&layer, _)| self.filter.includes_layer(layer))
                        .map(|(_, held)| Met::new(rows, &held.solid, self.filter.except)),
                );
            }
        }
        let indexes: SmallVec<[MoveIndex<'_>; 4]> = met.iter().map(Met::index).collect();
        let (level, layers) = self.source.level.fixed(&self.filter);
        let result = move_shape(
            mover,
            point(self.step),
            point(self.step),
            MoveScene {
                fixed: Some((level, layers)),
                indexes: &indexes,
            },
            MoveSettings {
                up: point(self.up),
                slope_limit: walkable(self.max_slope).0,
                step_height: reach(self.step_up).0,
                snap_distance: reach(self.snap_down).0,
            },
        )
        .map_err(|error| {
            let argument = match error {
                QueryError::MotionOutsideDomain | QueryError::HalfGapMotionTooLong => "step",
                _ => "shape",
            };
            query_error(self.call, argument, error)
        })?;
        Ok(self.moved(anchor(mover), result, &met))
    }

    /// Index the solid colliders that stood on the selected layers when the tick began.
    fn gather(&self, rows: &Rows, out: &mut Shapes) -> Result {
        for (index, body) in rows.bodies.iter().enumerate() {
            if !body.sensor
                && self.filter.except != Some(body.entity)
                && self.filter.includes_layer(body.layer)
            {
                for part in rows.parts(body) {
                    out.add(
                        u32::try_from(index).expect("one row per entity"),
                        part.placed(body.pose),
                    );
                }
            }
        }
        out.settle().map(drop).map_err(|error| {
            self.refused(
                "at_tick_start",
                error.to_string(),
                "Give every collider a finite size and place.",
            )
        })
    }

    /// Say the engine half's answer about the entity rather than its raised shape.
    fn moved(&self, anchor: Vector3, result: MoveResult, met: &[Met<'_>]) -> Moved3d {
        let place = |at: Vector3| self.from + from_point(at - anchor);
        let struck = |target: MoveTarget| -> (Option<Entity>, Layer) {
            match target {
                MoveTarget::Fixed(id) => (None, self.source.level.layer_of(id.piece)),
                MoveTarget::Indexed { index, slot } => {
                    let Met { rows, shapes, .. } = &met[index];
                    let body = &rows.bodies[shapes.owners[slot as usize] as usize];
                    (Some(body.entity), body.layer)
                }
            }
        };
        let position = place(result.end);
        let mut path = Path::straight(self.from, position);
        if let Some((_, bends)) = result.legs().split_last() {
            path.bends.extend(bends.iter().map(|leg| Waypoint {
                time: Num(leg.end_time),
                position: place(leg.end),
            }));
        }
        path.compact();
        let dt = self.source.level.dt();
        let hit = |surface: MoveSurface| {
            let (entity, layer) = struck(surface.target);
            Hit3d {
                entity,
                layer,
                surface: class(surface.class),
                point: from_point(surface.point),
                normal: from_point(surface.normal),
                fraction: Num::ONE,
                mover_position: position,
                remaining_motion: Vec3::ZERO,
                depth: Num::ZERO,
                approach_speed: Num::ZERO,
            }
        };
        let contact = |contact: &MoveContact| {
            let mover_position = place(contact.mover_position);
            let left = Num::ONE - Num(contact.fraction);
            // The contact was met at the speed the move still had.
            let motion = if left > 0 {
                from_point(contact.motion_left) / left
            } else {
                self.step
            };
            let surface = hit(contact.surface);
            Hit3d {
                fraction: Num(contact.fraction),
                mover_position,
                remaining_motion: position - mover_position,
                depth: Num(contact.depth),
                approach_speed: -motion.dot(surface.normal) / dt,
                ..surface
            }
        };
        let resting = result.resting;
        Moved3d {
            position,
            path,
            hits: result.contacts().map(contact).collect(),
            rest: [resting.floor, resting.wall, resting.ceiling].map(|surface| surface.map(hit)),
            result: Some(result),
        }
    }
}

fn anchor(shape: Shape) -> Vector3 {
    match shape {
        Shape::Sphere { center, .. }
        | Shape::Cuboid { center, .. }
        | Shape::Hull { center, .. } => center,
        Shape::Capsule { ends: [end, _], .. } => end,
        Shape::Triangle { .. } => unreachable!("no collider is a triangle"),
    }
}

/// One index a move meets, and the mover's own slots in it.
struct Met<'t> {
    rows: &'t Rows,
    shapes: &'t Shapes,
    omit: SmallVec<[u32; 8]>,
}

impl<'t> Met<'t> {
    fn new(rows: &'t Rows, shapes: &'t Shapes, except: Option<Entity>) -> Self {
        Self {
            rows,
            shapes,
            omit: except
                .into_iter()
                .flat_map(|entity| shapes.slots(rows, entity))
                .collect(),
        }
    }

    fn index(&self) -> MoveIndex<'_> {
        MoveIndex {
            index: &self.shapes.index,
            omit: &self.omit,
        }
    }
}

fn class(struck: thrum_sim3d::Surface) -> Surface {
    match struck {
        thrum_sim3d::Surface::Floor => Surface::Floor,
        thrum_sim3d::Surface::Wall => Surface::Wall,
        thrum_sim3d::Surface::Ceiling => Surface::Ceiling,
    }
}

/// The endpoint and contacts of a character move.
///
/// ```
/// use thrum::prelude::*;
/// fn end(moved: &thrum::Moved3d) -> Vec3 { moved.position }
/// ```
pub struct Moved3d {
    /// The character's position after moving.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn end(moved: &thrum::Moved3d) -> Vec3 { moved.position }
    /// ```
    pub position: Vec3,
    path: Path<Vec3>,
    hits: SmallVec<[Hit3d; MAX_MOVE_CONTACTS]>,
    /// The nearest floor, wall and ceiling at the endpoint.
    rest: [Option<Hit3d>; 3],
    result: Option<MoveResult>,
}

impl Moved3d {
    pub(crate) const fn path(&self) -> &Path<Vec3> {
        &self.path
    }

    /// Contacts in time order.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn impact(moved: &thrum::Moved3d) -> Option<Hit3d> { moved.contacts().first().copied() }
    /// ```
    pub fn contacts(&self) -> &[Hit3d] {
        &self.hits
    }

    /// The surface supporting the mover at its endpoint, if present.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn ridden(moved: &thrum::Moved3d) -> Option<Entity> { moved.floor()?.entity }
    /// ```
    pub const fn floor(&self) -> Option<Hit3d> {
        self.rest[0]
    }

    /// Whether the mover ends on a floor.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn grounded(moved: &thrum::Moved3d) -> bool { moved.on_floor() }
    /// ```
    pub const fn on_floor(&self) -> bool {
        self.floor().is_some()
    }

    /// Whether the mover ends against a ceiling.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn hit_head(moved: &thrum::Moved3d) -> bool { moved.on_ceiling() }
    /// ```
    pub const fn on_ceiling(&self) -> bool {
        self.rest[2].is_some()
    }

    /// The wall the mover ends against, if present. Its normal points at the mover.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn wall_jump(moved: &thrum::Moved3d) -> Option<Vec3> {
    ///     Some((moved.wall()?.normal + Vec3::UP) * 5)
    /// }
    /// ```
    pub const fn wall(&self) -> Option<Hit3d> {
        self.rest[1]
    }

    /// Whether the mover ends in contact with a surface.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn resting_against_something(moved: &thrum::Moved3d) -> bool { moved.blocked() }
    /// ```
    pub fn blocked(&self) -> bool {
        self.rest.iter().any(Option::is_some)
    }

    /// Remove the components of velocity stopped during the move. A floor ends a fall and never
    /// gives a rise, so a walker does not leave the ground at the top of a slope.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn deflect(moved: &thrum::Moved3d, velocity: Vec3) -> Vec3 { moved.slide(velocity) }
    /// ```
    pub fn slide(&self, velocity: Vec3) -> Vec3 {
        self.result
            .as_ref()
            .map_or(velocity, |result| from_point(result.slide(point(velocity))))
    }
}
