use std::cmp::Ordering;

use smallvec::SmallVec;
use thrum_core::profile::StateEncode;
use thrum_sim3d::{DOMAIN_BOUND, QueryError, RayHit, Shape, SweepGap, SweepHit, Vector3};

use crate::{
    Data, Entity, Error, Layer, Layers, Level3d, Num, Vec3,
    space::{
        Filter,
        path::{Path, Waypoint, times},
    },
};

use super::{Body, Shapes, Space3d, ball, finite, from_point, point, query_error, skin};

/// An entity found by a query in space.
#[derive(Debug, Clone, Copy, PartialEq)]
/// ```
/// use thrum::prelude::*;
/// const COINS: Layer = Layer::new("coins");
/// fn first_coin(space: Space3d, at: Vec3) -> Option<thrum::Near3d> { space.nearest(at).on(COINS).first() }
/// ```
pub struct Near3d {
    /// The found entity.
    /// ```
    /// use thrum::prelude::*;
    /// fn see(near: thrum::Near3d) -> Entity { near.entity }
    /// ```
    pub entity: Entity,
    /// Its collider's centre. For a compound it is the middle of its parts' centres.
    /// ```
    /// use thrum::prelude::*;
    /// fn see(near: thrum::Near3d) -> Vec3 { near.position }
    /// ```
    pub position: Vec3,
    /// Distance from the query's centre to the collider's centre.
    /// ```
    /// use thrum::prelude::*;
    /// fn see(near: thrum::Near3d) -> Num { near.distance }
    /// ```
    pub distance: Num,
}

#[expect(
    clippy::large_enum_variant,
    reason = "a query is one value on the stack, and boxing it would allocate"
)]
enum Area {
    /// Colliders within the gap of any of these shapes.
    Shapes(SmallVec<[Shape; 8]>, Num),
    Centres,
}

/// A query for entities, with filters that can be added before it runs.
/// ```
/// use thrum::prelude::*;
/// fn query(space: Space3d) -> thrum::Found3d { space.nearest(Vec3::ZERO) }
/// ```
pub struct Found3d<'t> {
    space: Space3d<'t>,
    call: &'static str,
    area: Option<Area>,
    subject: Option<Entity>,
    centre: Vec3,
    radius: Option<Num>,
    filter: Filter,
}

impl Found3d<'_> {
    /// Search only the selected layers.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// const COINS: Layer = Layer::new("coins");
    /// fn any_coin(space: Space3d) -> bool { space.nearest(Vec3::ZERO).on(COINS).any() }
    /// ```
    pub fn on(mut self, layers: impl Into<Layers>) -> Self {
        self.filter.layers = Some(layers.into());
        self
    }

    /// Exclude an entity from the results.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// fn another(space: Space3d, me: Entity) -> bool { space.nearest(Vec3::ZERO).except(me).any() }
    /// ```
    pub const fn except(mut self, entity: Entity) -> Self {
        self.filter.except = Some(entity);
        self
    }

    /// Limit the distance to result centres.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// fn near_enough(space: Space3d) -> bool { space.nearest(Vec3::ZERO).within(5).any() }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn within(mut self, radius: impl Into<Num>) -> Self {
        let radius = radius.into();
        // Nothing is nearer than nothing, so a negative limit only finds nothing.
        let fault = radius_fault(radius).filter(|&error| error != QueryError::NegativeRadius);
        let fault = fault.map(|error| ("within", error));
        if self.space.refuses(self.call, fault) {
            self.area = None;
        }
        self.radius = Some(radius);
        self
    }

    /// The closest result, with ties by spawn order.
    /// ```
    /// use thrum::prelude::*;
    /// fn closest(space: Space3d) -> Option<thrum::Near3d> { space.nearest(Vec3::ZERO).first() }
    /// ```
    pub fn first(&self) -> Option<Near3d> {
        let mut first: Option<(Num, &Body)> = None;
        self.visit(|body| {
            let row = (self.squared(body), body);
            if first.is_none_or(|old| order(&(row.0, row.1.entity), &(old.0, old.1.entity)).is_lt())
            {
                first = Some(row);
            }
        });
        first.map(|(squared, body)| Near3d {
            entity: body.entity,
            position: body.centre,
            distance: squared.sqrt(),
        })
    }

    /// Whether there is any result.
    /// ```
    /// use thrum::prelude::*;
    /// fn occupied(space: Space3d) -> bool { space.within(Vec3::ZERO, 1).any() }
    /// ```
    pub fn any(&self) -> bool {
        self.count() > 0
    }

    /// How many entities match the query.
    /// ```
    /// use thrum::prelude::*;
    /// fn nearby(space: Space3d) -> usize { space.within(Vec3::ZERO, 3).count() }
    /// ```
    pub fn count(&self) -> usize {
        let mut count = 0;
        self.visit(|_| count += 1);
        count
    }

    /// Visit the results in order of distance, with ties by spawn order.
    /// ```
    /// use thrum::prelude::*;
    /// fn collect(space: Space3d) -> Vec<Entity> { space.within(Vec3::ZERO, 2).iter().map(|near| near.entity).collect() }
    /// ```
    pub fn iter(&self) -> impl Iterator<Item = Near3d> + use<> {
        let mut rows = SmallVec::<[(Num, Entity, Vec3); 8]>::new();
        self.visit(|body| rows.push((self.squared(body), body.entity, body.centre)));
        rows.sort_unstable_by(|a, b| order(&(a.0, a.1), &(b.0, b.1)));
        rows.into_iter().map(|(squared, entity, position)| Near3d {
            entity,
            position,
            distance: squared.sqrt(),
        })
    }

    fn squared(&self, body: &Body) -> Num {
        (body.centre - self.centre).length_squared()
    }

    /// Give each matching body once, in an order that is the same everywhere.
    fn visit<'q>(&'q self, mut visitor: impl FnMut(&'q Body)) {
        let Some(area) = &self.area else { return };
        let radius = self.radius.map(|radius| radius.max(0));
        let squared = radius.map(|radius| radius * radius);
        let mut consider = |body: &'q Body| {
            if self.subject != Some(body.entity)
                && self.filter.except != Some(body.entity)
                && squared.is_none_or(|limit| self.squared(body) <= limit)
            {
                visitor(body);
            }
        };
        if self.space.at_start {
            let rows = self.space.rows();
            for body in &rows.bodies {
                if self.filter.includes_layer(body.layer) && self.covers(area, body) {
                    consider(body);
                }
            }
            return;
        }
        let current = &self.space.view.current;
        for (&layer, rows) in &current.layers {
            if !self.filter.includes_layer(layer) {
                continue;
            }
            for half in rows.halves() {
                let bodies = &current.rows.bodies;
                match (area, radius) {
                    (Area::Shapes(shapes, gap), _) => {
                        let once = !rows.compound && shapes.len() == 1;
                        self.near(half, shapes, *gap, once, |owner| {
                            consider(&bodies[owner as usize]);
                        });
                    }
                    (Area::Centres, Some(radius)) if !rows.compound => {
                        let ball = ball(self.centre, radius);
                        // A collider holds its centre, so the ball meets every centre within it.
                        self.near(half, &[ball], skin(), true, |owner| {
                            consider(&bodies[owner as usize]);
                        });
                    }
                    (Area::Centres, _) => {
                        let mut last = None;
                        for &owner in &half.owners {
                            if last.replace(owner) != Some(owner) {
                                consider(&bodies[owner as usize]);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Give the owner of each collider near the shapes. `once` says none can be met twice.
    fn near(
        &self,
        half: &Shapes,
        shapes: &[Shape],
        gap: Num,
        once: bool,
        mut found: impl FnMut(u32),
    ) {
        let mut owners = SmallVec::<[u32; 32]>::new();
        for &shape in shapes {
            let result = half.index.each_near(shape, gap.0, |slot| {
                let owner = half.owners[slot as usize];
                if once {
                    found(owner);
                } else {
                    owners.push(owner);
                }
            });
            if let Err(error) = result {
                self.space.refuse(self.fault(error));
                return;
            }
        }
        owners.sort_unstable();
        owners.dedup();
        owners.into_iter().for_each(found);
    }

    fn fault(&self, error: QueryError) -> Error {
        query_error(self.call, argument(error, "point"), error)
    }

    /// Whether an area meets a body as it stood when the tick began.
    fn covers(&self, area: &Area, body: &Body) -> bool {
        let Area::Shapes(shapes, gap) = area else {
            return true;
        };
        shapes.iter().any(|&shape| {
            self.space.rows().parts(body).iter().any(|part| {
                match thrum_sim3d::distance(shape, part.placed(body.pose)) {
                    Ok(distance) => distance <= gap.0,
                    Err(error) => {
                        self.space.refuse(self.fault(error));
                        false
                    }
                }
            })
        })
    }
}

/// Why no question can be asked about a point.
fn point_fault(at: Vec3) -> Option<QueryError> {
    let bound = Num::from(DOMAIN_BOUND);
    if !finite(at) {
        Some(QueryError::NonFinite)
    } else if [at.x, at.y, at.z].iter().any(|axis| axis.abs() > bound) {
        Some(QueryError::OutsideDomain)
    } else {
        None
    }
}

/// Why no ball has this radius.
fn radius_fault(radius: Num) -> Option<QueryError> {
    if !radius.0.is_finite() {
        Some(QueryError::NonFinite)
    } else if radius < 0 {
        Some(QueryError::NegativeRadius)
    } else if radius > DOMAIN_BOUND {
        Some(QueryError::OutsideDomain)
    } else {
        None
    }
}

fn argument(error: QueryError, place: &'static str) -> &'static str {
    if error == QueryError::NegativeRadius {
        "radius"
    } else {
        place
    }
}

impl IntoIterator for Found3d<'_> {
    type Item = Near3d;
    type IntoIter = std::vec::IntoIter<Near3d>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter().collect::<Vec<_>>().into_iter()
    }
}

fn order<K: Ord>(a: &(Num, K), b: &(Num, K)) -> Ordering {
    a.0.partial_cmp(&b.0)
        .unwrap_or(Ordering::Equal)
        .then_with(|| a.1.cmp(&b.1))
}

impl<'t> Space3d<'t> {
    #[cfg_attr(feature = "dev", track_caller)]
    pub(super) fn refuse(&self, error: Error) {
        self.level().refuse(error);
    }

    /// Refuse a call for the argument at fault, if there is one.
    #[cfg_attr(feature = "dev", track_caller)]
    fn refuses(&self, call: &str, fault: Option<(&'static str, QueryError)>) -> bool {
        if let Some((argument, error)) = fault {
            self.refuse(query_error(call, argument, error));
        }
        fault.is_some()
    }

    /// The level this view of space meets.
    pub(super) fn level(&self) -> Level3d<'t> {
        let held = if self.at_start {
            &self.view.motion.level
        } else {
            &self.view.level
        };
        held.view(self.view.requests.as_deref(), self.view.tick_dt)
    }

    fn found(&self, call: &'static str, centre: Vec3, area: Option<Area>) -> Found3d<'t> {
        Found3d {
            space: *self,
            call,
            area,
            subject: None,
            centre,
            radius: None,
            filter: Filter::default(),
        }
    }

    /// Find colliders touching the given entity's collider.
    /// ```
    /// use thrum::prelude::*;
    /// fn taken(space: Space3d, coin: Entity) -> bool { space.touching(coin).any() }
    /// ```
    pub fn touching(&self, entity: Entity) -> Found3d<'t> {
        let rows = self.rows();
        let area = rows.find(entity).map(|body| {
            let shapes = rows.parts(body).iter().map(|part| part.placed(body.pose));
            (body.centre, Area::Shapes(shapes.collect(), skin()))
        });
        let (centre, area) = area.unzip();
        let mut found = self.found("Space3d::touching", centre.unwrap_or(Vec3::ZERO), area);
        found.subject = Some(entity);
        found
    }

    /// Find colliders touching or lying within the ball.
    /// ```
    /// use thrum::prelude::*;
    /// fn near_spawn(space: Space3d) -> bool { space.within(Vec3::ZERO, 2).any() }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn within(&self, point: Vec3, radius: impl Into<Num>) -> Found3d<'t> {
        const CALL: &str = "Space3d::within";
        let radius = radius.into();
        let fault = point_fault(point)
            .map(|error| ("point", error))
            .or_else(|| radius_fault(radius).map(|error| ("radius", error)));
        let area = Area::Shapes(SmallVec::from_iter([ball(point, radius)]), Num::ZERO);
        let area = (!self.refuses(CALL, fault)).then_some(area);
        self.found(CALL, point, area)
    }

    /// Find collider centres by distance from this point.
    /// ```
    /// use thrum::prelude::*;
    /// fn closest(space: Space3d) -> Option<thrum::Near3d> { space.nearest(Vec3::ZERO).first() }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn nearest(&self, point: Vec3) -> Found3d<'t> {
        const CALL: &str = "Space3d::nearest";
        let fault = point_fault(point).map(|error| ("point", error));
        let area = (!self.refuses(CALL, fault)).then_some(Area::Centres);
        self.found(CALL, point, area)
    }

    /// Cast a ray from start to end against the level and current colliders.
    /// ```
    /// use thrum::prelude::*;
    /// const SOLID: Layer = Layer::new("solid");
    /// fn visible(space: Space3d, eye: Vec3, target: Vec3) -> bool {
    ///     space.ray(eye, target).on(SOLID).first_hit().is_none()
    /// }
    /// ```
    pub fn ray(&self, from: Vec3, to: Vec3) -> Swept3d<'t> {
        Swept3d::new(self.source(), "Space3d::ray", Cast::Ball(from, to, None))
    }

    /// Sweep a ball from start to end against the level and current colliders.
    /// ```
    /// use thrum::prelude::*;
    /// fn clear(space: Space3d, to: Vec3) -> bool { space.sweep_sphere(Vec3::ZERO, to, 0.25).first_hit().is_none() }
    /// ```
    pub fn sweep_sphere(&self, from: Vec3, to: Vec3, radius: impl Into<Num>) -> Swept3d<'t> {
        let cast = Cast::Ball(from, to, Some(radius.into()));
        Swept3d::new(self.source(), "Space3d::sweep_sphere", cast)
    }

    /// Read an entity's path over the current tick.
    /// ```
    /// use thrum::prelude::*;
    /// fn displacement(space: Space3d, hero: Entity) -> Vec3 { space.motion_of(hero).delta() }
    /// ```
    pub const fn motion_of(&self, entity: Entity) -> Motion3d<'t> {
        Motion3d {
            space: *self,
            entity,
        }
    }

    pub(super) fn source(&self) -> Source<'t> {
        Source {
            space: Some(*self),
            level: self.level(),
        }
    }

    fn path_start(&self, from: &Body, to: &Body) -> Vec3 {
        if !self.at_start
            && let Some(trace) = self.view.paths.get(&to.entity)
            && trace.cut
        {
            return to.world_path_point(trace.path.start);
        }
        from.centre
    }

    /// The path of a body's centre this tick.
    fn path_of(&self, to: &Body) -> Path<Vec3> {
        if self.at_start {
            return Path::straight(to.centre, to.centre);
        }
        let from = self.view.motion.start_of(to.entity).unwrap_or(to);
        let mut path = Path::straight(self.path_start(from, to), to.centre);
        if let Some(trace) = self.view.paths.get(&to.entity)
            && trace.pose == to.position
        {
            // A continued path already includes the world pose at the start
            // of the tick. Carry that endpoint into the local timed legs.
            let start_delta = path.start - to.world_path_point(trace.path.start);
            path.bends = trace
                .path
                .bends
                .iter()
                .map(|bend| Waypoint {
                    time: bend.time,
                    position: to.world_path_point(bend.position)
                        + start_delta * (Num::ONE - bend.time),
                })
                .collect();
        }
        path
    }

    /// A body's solids where it now stands, about its centre.
    fn placed(&self, body: &Body) -> SmallVec<[Shape; 8]> {
        let back = point(Vec3::ZERO - body.centre);
        self.rows()
            .parts(body)
            .iter()
            .map(|part| part.placed(body.pose).translated(back))
            .collect()
    }
}

/// An entity's path between its tick start and its place at rule entry.
/// ```
/// use thrum::prelude::*;
/// fn travel(space: Space3d, shot: Entity) -> thrum::Motion3d { space.motion_of(shot) }
/// ```
pub struct Motion3d<'t> {
    space: Space3d<'t>,
    entity: Entity,
}

impl<'t> Motion3d<'t> {
    /// The entity's displacement over its path this tick.
    /// ```
    /// use thrum::prelude::*;
    /// fn displacement(space: Space3d, hero: Entity) -> Vec3 { space.motion_of(hero).delta() }
    /// ```
    pub fn delta(&self) -> Vec3 {
        self.space
            .rows()
            .find(self.entity)
            .map_or(Vec3::ZERO, |to| {
                let from = if self.space.at_start {
                    to
                } else {
                    self.space.view.motion.start_of(self.entity).unwrap_or(to)
                };
                to.centre - self.space.path_start(from, to)
            })
    }

    /// Sweep the entity's collider, turned as it now is, against the level and the motion of
    /// other colliders.
    /// ```
    /// use thrum::prelude::*;
    /// fn impact(space: Space3d, shot: Entity) -> Option<Hit3d> { space.motion_of(shot).sweep().first_hit() }
    /// ```
    pub fn sweep(&self) -> Swept3d<'t> {
        let cast = self
            .space
            .rows()
            .find(self.entity)
            .map_or(Cast::Nothing, |body| Cast::Body {
                entity: self.entity,
                path: self.space.path_of(body),
                shapes: self.space.placed(body),
                reach: body.reach,
            });
        Swept3d::new(self.space.source(), "Motion3d::sweep", cast)
    }
}

/// What a surface is to something standing upright on it.
#[derive(Data, Copy, Eq)]
/// ```
/// use thrum::prelude::*;
/// use thrum::Surface;
/// fn landed_on(hit: Hit3d) -> bool { hit.surface == Surface::Floor }
/// ```
pub enum Surface {
    /// It faces up, and is no steeper than can be walked on.
    /// ```
    /// use thrum::{Hit3d, Surface};
    /// fn floor(hit: Hit3d) -> bool { hit.surface == Surface::Floor }
    /// ```
    Floor,
    /// It is steeper than a floor or a ceiling.
    /// ```
    /// use thrum::{Hit3d, Surface};
    /// fn wall(hit: Hit3d) -> bool { hit.surface == Surface::Wall }
    /// ```
    Wall,
    /// It faces down.
    /// ```
    /// use thrum::{Hit3d, Surface};
    /// fn ceiling(hit: Hit3d) -> bool { hit.surface == Surface::Ceiling }
    /// ```
    Ceiling,
}

/// A contact in space, from a sweep, a ray or a move.
#[derive(Data, Copy)]
/// ```
/// use thrum::prelude::*;
/// fn impact(space: Space3d, shot: Entity) -> Option<Hit3d> { space.motion_of(shot).sweep().first_hit() }
/// ```
pub struct Hit3d {
    /// The entity hit, or nothing where the level was hit.
    /// ```
    /// use thrum::prelude::*;
    /// fn struck(hit: Hit3d) -> Option<Entity> { hit.entity }
    /// ```
    pub entity: Option<Entity>,
    /// The struck collider's layer.
    /// ```
    /// use thrum::prelude::*;
    /// fn struck_layer(hit: Hit3d) -> Layer { hit.layer }
    /// ```
    pub layer: Layer,
    /// Whether the surface is a floor, a wall or a ceiling. A move decides by its own up
    /// direction and slope limit, and every other query by a slope of 45 degrees.
    /// ```
    /// use thrum::prelude::*;
    /// use thrum::Surface;
    /// fn stands(hit: Hit3d) -> bool { hit.surface == Surface::Floor }
    /// ```
    pub surface: Surface,
    /// The point touched on the struck collider.
    /// ```
    /// use thrum::prelude::*;
    /// fn decal_at(hit: Hit3d) -> Vec3 { hit.point }
    /// ```
    pub point: Vec3,
    /// The direction out of the struck collider.
    /// ```
    /// use thrum::prelude::*;
    /// fn bounced(hit: Hit3d, v: Vec3) -> Vec3 { v - hit.normal * v.dot(hit.normal) * 2 }
    /// ```
    pub normal: Vec3,
    /// Elapsed fraction of the full path at first contact.
    /// ```
    /// use thrum::prelude::*;
    /// fn before_halfway(hit: Hit3d) -> bool { hit.fraction < 0.5 }
    /// ```
    pub fraction: Num,
    /// Where the mover was at first contact.
    /// ```
    /// use thrum::prelude::*;
    /// fn centre_at_impact(hit: Hit3d) -> Vec3 { hit.mover_position }
    /// ```
    pub mover_position: Vec3,
    /// Displacement from first contact to the end of the mover's path.
    /// ```
    /// use thrum::prelude::*;
    /// fn intended_end(hit: Hit3d) -> Vec3 { hit.mover_position + hit.remaining_motion }
    /// ```
    pub remaining_motion: Vec3,
    /// Starting penetration, or zero when the two shapes touch.
    /// ```
    /// use thrum::prelude::*;
    /// fn pushed_out(hit: Hit3d) -> Vec3 { hit.mover_position + hit.normal * hit.depth }
    /// ```
    pub depth: Num,
    /// Relative speed along the normal, positive if closing.
    /// ```
    /// use thrum::prelude::*;
    /// fn hard_landing(hit: Hit3d) -> bool { hit.approach_speed > 12.0 }
    /// ```
    pub approach_speed: Num,
}

/// What a contact struck. The level comes before any entity, then the earlier spawned.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Struck {
    Level(usize),
    Entity(Entity),
}

/// One contact as the engine half gives it.
#[derive(Clone, Copy)]
pub(crate) struct Contact {
    pub(crate) fraction: Num,
    point: Vec3,
    pub(crate) normal: Vec3,
    depth: Num,
}

impl From<RayHit> for Contact {
    fn from(hit: RayHit) -> Self {
        Self {
            fraction: Num(hit.fraction),
            point: from_point(hit.point),
            normal: from_point(hit.normal),
            depth: Num(hit.depth),
        }
    }
}

impl From<SweepHit> for Contact {
    fn from(hit: SweepHit) -> Self {
        Self {
            fraction: Num(hit.fraction),
            point: from_point(hit.point),
            normal: from_point(hit.normal),
            depth: Num(hit.depth),
        }
    }
}

#[expect(
    clippy::large_enum_variant,
    reason = "a query is one value on the stack, and boxing it would allocate"
)]
enum Cast {
    /// A point, or a ball of this radius, over one straight path.
    Ball(Vec3, Vec3, Option<Num>),
    /// An entity's own collider over the path its centre took this tick.
    Body {
        entity: Entity,
        path: Path<Vec3>,
        shapes: SmallVec<[Shape; 8]>,
        reach: Num,
    },
    Nothing,
}

/// Contacts along a path, with optional layer and entity filters.
///
/// A sweep gives one contact for each entity and each piece of the level it meets: the first.
/// ```
/// use thrum::prelude::*;
/// fn trajectory(space: Space3d, to: Vec3) -> thrum::Swept3d { space.sweep_sphere(Vec3::ZERO, to, 0.5) }
/// ```
pub struct Swept3d<'t> {
    source: Source<'t>,
    call: &'static str,
    cast: Cast,
    filter: Filter,
}

impl<'t> Swept3d<'t> {
    fn new(source: Source<'t>, call: &'static str, cast: Cast) -> Self {
        Self {
            source,
            call,
            cast,
            filter: Filter::default(),
        }
    }

    pub(crate) fn fixed(
        level: Level3d<'t>,
        call: &'static str,
        from: Vec3,
        to: Vec3,
        radius: Option<Num>,
    ) -> Self {
        Self::new(
            Source { space: None, level },
            call,
            Cast::Ball(from, to, radius),
        )
    }

    /// Search only the selected layers.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// const WALLS: Layer = Layer::new("walls");
    /// fn blocked(space: Space3d, to: Vec3) -> bool { space.ray(Vec3::ZERO, to).on(WALLS).first_hit().is_some() }
    /// ```
    pub fn on(mut self, layers: impl Into<Layers>) -> Self {
        self.filter.layers = Some(layers.into());
        self
    }

    /// Exclude an entity from the results.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// fn blocked(space: Space3d, to: Vec3, me: Entity) -> bool { space.ray(Vec3::ZERO, to).except(me).first_hit().is_some() }
    /// ```
    pub const fn except(mut self, entity: Entity) -> Self {
        self.filter.except = Some(entity);
        self
    }

    /// The earliest contact, with ties to the level and then by spawn order.
    /// ```
    /// use thrum::prelude::*;
    /// fn impact(space: Space3d, shot: Entity) -> Option<Hit3d> { space.motion_of(shot).sweep().first_hit() }
    /// ```
    pub fn first_hit(&self) -> Option<Hit3d> {
        let mut first: Option<(Struck, Hit3d)> = None;
        self.contacts(|struck, hit| {
            if first.is_none_or(|old| hit_order((struck, hit), old).is_lt()) {
                first = Some((struck, hit));
            }
        });
        first.map(|(_, hit)| hit)
    }

    /// Contacts ordered by time, with ties to the level and then by spawn order.
    /// ```
    /// use thrum::prelude::*;
    /// fn impacts(space: Space3d, shot: Entity) -> usize { space.motion_of(shot).sweep().hits().count() }
    /// ```
    pub fn hits(&self) -> impl Iterator<Item = Hit3d> + use<> {
        let mut hits = SmallVec::<[(Struck, Hit3d); 4]>::new();
        self.contacts(|struck, hit| {
            if let Some(known) = hits.iter_mut().find(|known| known.0 == struck) {
                if hit_order((struck, hit), *known).is_lt() {
                    *known = (struck, hit);
                }
            } else {
                hits.push((struck, hit));
            }
        });
        hits.sort_unstable_by(|a, b| hit_order(*a, *b));
        hits.into_iter().map(|(_, hit)| hit)
    }

    fn contacts(&self, mut hit: impl FnMut(Struck, Hit3d)) {
        let result = match &self.cast {
            Cast::Nothing => Ok(()),
            &Cast::Ball(from, to, radius) => {
                let leg = Leg::whole(from, to);
                self.source
                    .cast_ball(leg, radius, &self.filter, |struck, layer, contact| {
                        hit(
                            struck,
                            self.hit(struck, layer, contact, leg, to, leg.motion()),
                        );
                    })
            }
            Cast::Body {
                entity,
                path,
                shapes,
                reach,
            } => self.cast_body(*entity, path, shapes, *reach, &mut hit),
        };
        if let Err(error) = result {
            let place = if matches!(self.cast, Cast::Body { .. }) {
                "its path"
            } else {
                "from or to"
            };
            let error = query_error(self.call, argument(error, place), error);
            self.source.level.refuse(error);
        }
    }

    /// Sweep a body's solids along each leg of its path, against the level and every body on
    /// the way, each on its own path.
    fn cast_body(
        &self,
        entity: Entity,
        path: &Path<Vec3>,
        shapes: &[Shape],
        reach: Num,
        hit: &mut impl FnMut(Struck, Hit3d),
    ) -> Result<(), QueryError> {
        let level = self.source.level;
        for leg in legs(path) {
            for shape in shapes {
                let shape = shape.translated(point(leg.from));
                let motion = point(leg.motion());
                level.each_sweep(shape, motion, &self.filter, |piece, layer, contact| {
                    let struck = Struck::Level(piece);
                    let closing = leg.motion();
                    hit(
                        struck,
                        self.hit(struck, layer, contact, leg, path.end, closing),
                    );
                })?;
            }
        }
        let Some(space) = self.source.space else {
            return Ok(());
        };
        let travel = length(path);
        for body in &space.rows().bodies {
            if body.entity == entity
                || self.filter.except == Some(body.entity)
                || !self.filter.includes_layer(body.layer)
            {
                continue;
            }
            let other = space.path_of(body);
            let room = travel + length(&other) + reach + body.reach + 1;
            if (path.start - other.start).length_squared() > room * room {
                continue;
            }
            let struck = Struck::Entity(body.entity);
            for solid in &space.placed(body) {
                let mut start = Num::ZERO;
                for end in times(path, &other).chain(std::iter::once(Num::ONE)) {
                    let (leg, facing) = (Leg::of(path, start, end), Leg::of(&other, start, end));
                    let solid = solid.translated(point(facing.from));
                    for shape in shapes {
                        let contact = thrum_sim3d::sweep_two(
                            shape.translated(point(leg.from)),
                            point(leg.motion()),
                            solid,
                            point(facing.motion()),
                            SweepGap::Tolerance,
                        )?;
                        if let Some(contact) = contact {
                            let closing = leg.motion() - facing.motion();
                            let contact = contact.into();
                            let layer = body.layer;
                            hit(
                                struck,
                                self.hit(struck, layer, contact, leg, path.end, closing),
                            );
                        }
                    }
                    start = end;
                }
            }
        }
        Ok(())
    }

    /// Say a contact found on one leg of a path in terms of the whole of it.
    fn hit(
        &self,
        struck: Struck,
        layer: Layer,
        contact: Contact,
        leg: Leg,
        end: Vec3,
        closing: Vec3,
    ) -> Hit3d {
        let duration = leg.until - leg.since;
        let mover_position = leg.from.lerp(leg.to, contact.fraction);
        Hit3d {
            entity: match struck {
                Struck::Level(_) => None,
                Struck::Entity(entity) => Some(entity),
            },
            layer,
            surface: Surface::of(contact.normal),
            point: contact.point,
            normal: contact.normal,
            fraction: if contact.fraction == 1 {
                leg.until
            } else {
                leg.since + duration * contact.fraction
            },
            mover_position,
            remaining_motion: end - mover_position,
            depth: contact.depth,
            approach_speed: -closing.dot(contact.normal) / duration / self.source.level.dt(),
        }
    }
}

impl Surface {
    /// Classify a normal by a slope of 45 degrees.
    fn of(normal: Vec3) -> Self {
        let limit = super::movement::walkable(crate::Angle::degrees(45));
        if normal.y >= limit {
            Self::Floor
        } else if normal.y <= -limit {
            Self::Ceiling
        } else {
            Self::Wall
        }
    }
}

/// A straight run of a path, over a share of the tick.
#[derive(Clone, Copy)]
struct Leg {
    from: Vec3,
    to: Vec3,
    since: Num,
    until: Num,
}

impl Leg {
    const fn whole(from: Vec3, to: Vec3) -> Self {
        Self {
            from,
            to,
            since: Num::ZERO,
            until: Num::ONE,
        }
    }

    fn of(path: &Path<Vec3>, since: Num, until: Num) -> Self {
        Self {
            from: path.at(since),
            to: path.at(until),
            since,
            until,
        }
    }

    fn motion(self) -> Vec3 {
        self.to - self.from
    }
}

fn legs(path: &Path<Vec3>) -> impl Iterator<Item = Leg> + '_ {
    path.waypoints()
        .zip(path.waypoints().skip(1))
        .map(|(a, b)| Leg {
            from: a.position,
            to: b.position,
            since: a.time,
            until: b.time,
        })
}

fn length(path: &Path<Vec3>) -> Num {
    legs(path).fold(Num::ZERO, |sum, leg| sum + leg.motion().length())
}

fn hit_order(a: (Struck, Hit3d), b: (Struck, Hit3d)) -> Ordering {
    order(&(a.1.fraction, a.0), &(b.1.fraction, b.0))
}

/// What a cast or a move meets: the level, and the colliders in space where it asked space.
#[derive(Clone, Copy)]
pub(crate) struct Source<'t> {
    pub(crate) space: Option<Space3d<'t>>,
    pub(crate) level: Level3d<'t>,
}

impl Source<'_> {
    fn cast_ball(
        &self,
        leg: Leg,
        radius: Option<Num>,
        filter: &Filter,
        mut hit: impl FnMut(Struck, Layer, Contact),
    ) -> Result<(), QueryError> {
        let (from, motion) = (point(leg.from), point(leg.motion()));
        // A ball of no size is a point, which the ray meets exactly.
        let ball = radius
            .filter(|&radius| radius != 0)
            .map(|radius| ball(leg.from, radius));
        let mut fixed = |piece: usize, layer, contact| hit(Struck::Level(piece), layer, contact);
        match ball {
            Some(ball) => self.level.each_sweep(ball, motion, filter, &mut fixed)?,
            None => self.level.each_ray(from, motion, filter, &mut fixed)?,
        }
        let Some(space) = self.space else {
            return Ok(());
        };
        if space.at_start {
            return space.cast_start(from, motion, ball, filter, hit);
        }
        let current = &space.view.current;
        for (&layer, rows) in &current.layers {
            if !filter.includes_layer(layer) {
                continue;
            }
            for half in rows.halves() {
                let mut met = |slot: u32, contact: Contact| {
                    let entity = current.rows.bodies[half.owners[slot as usize] as usize].entity;
                    if filter.except != Some(entity) {
                        hit(Struck::Entity(entity), layer, contact);
                    }
                };
                if let Some(ball) = ball {
                    half.index
                        .each_sweep(ball, motion, |slot, hit| met(slot, hit.into()))?;
                } else {
                    half.index
                        .each_ray(from, motion, |slot, hit| met(slot, hit.into()))?;
                }
            }
        }
        Ok(())
    }
}

impl Space3d<'_> {
    /// Cast against the colliders as they stood when the tick began, which have no index.
    fn cast_start(
        &self,
        from: Vector3,
        motion: Vector3,
        ball: Option<Shape>,
        filter: &Filter,
        mut hit: impl FnMut(Struck, Layer, Contact),
    ) -> Result<(), QueryError> {
        let rows = self.rows();
        for body in &rows.bodies {
            if filter.except == Some(body.entity) || !filter.includes_layer(body.layer) {
                continue;
            }
            for part in rows.parts(body) {
                let solid = part.placed(body.pose);
                let contact = match ball {
                    Some(ball) => thrum_sim3d::sweep(ball, motion, solid, SweepGap::Tolerance)?
                        .map(Contact::from),
                    None => thrum_sim3d::ray(from, motion, solid)?.map(Contact::from),
                };
                if let Some(contact) = contact {
                    hit(Struck::Entity(body.entity), body.layer, contact);
                }
            }
        }
        Ok(())
    }
}
