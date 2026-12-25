use std::cmp::Ordering;

use smallvec::SmallVec;
use thrum_sim2d::{
    CONTACT_TOLERANCE, Circle, CircleContact, CircleMotion, QueryError, Shape, sweep_circle_shape,
    sweep_circles,
};

use crate::{Data, Entity, Error, Num, Vec2, vec2};

use super::path::{Path, times};
use super::{
    Body, Geometry, Layer, Move2d, Rect, Space2d, Standing, from_planar, planar, spatial_error,
};

/// A set of named collision layers.
#[derive(Clone, Debug)]
/// ```
/// use thrum::prelude::*;
/// let _solids = Layers::of((Layer::new("walls"), Layer::new("floor")));
/// ```
pub struct Layers {
    inline: [Option<Layer>; 4],
    more: Vec<Layer>,
}

impl Layers {
    /// Select a single layer or a tuple of layers.
    /// ```
    /// use thrum::prelude::*;
    /// let _walls = Layers::of(Layer::new("walls"));
    /// ```
    pub fn of(layers: impl Into<Self>) -> Self {
        layers.into()
    }

    /// Include a layer.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// let _solids = Layers::of(Layer::new("walls")).with(Layer::new("floor"));
    /// ```
    pub fn with(mut self, layer: Layer) -> Self {
        if !self.contains(layer) {
            if let Some(empty) = self.inline.iter_mut().find(|entry| entry.is_none()) {
                *empty = Some(layer);
            } else {
                self.more.push(layer);
            }
        }
        self
    }

    /// Exclude a layer.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// let _walking = Layers::of((Layer::new("walls"), Layer::new("floor"))).without(Layer::new("floor"));
    /// ```
    pub fn without(mut self, layer: Layer) -> Self {
        for entry in &mut self.inline {
            if *entry == Some(layer) {
                *entry = None;
            }
        }
        self.more.retain(|&entry| entry != layer);
        self
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = Layer> + '_ {
        self.inline.iter().flatten().chain(&self.more).copied()
    }

    pub(crate) fn contains(&self, layer: Layer) -> bool {
        self.inline.contains(&Some(layer)) || self.more.contains(&layer)
    }
}

impl From<Layer> for Layers {
    fn from(layer: Layer) -> Self {
        Self {
            inline: [Some(layer), None, None, None],
            more: Vec::new(),
        }
    }
}

macro_rules! layers {
    ($($other:ident),+) => {
        impl From<(Layer, $(layers!(@type $other)),+)> for Layers {
            fn from((first, $($other),+): (Layer, $(layers!(@type $other)),+)) -> Self {
                Self::from(first)$(.with($other))+
            }
        }
    };
    (@type $other:ident) => { Layer };
}
layers!(b);
layers!(b, c);
layers!(b, c, d);
layers!(b, c, d, e);
layers!(b, c, d, e, f);
layers!(b, c, d, e, f, g);
layers!(b, c, d, e, f, g, h);

#[derive(Default)]
pub(crate) struct Filter {
    pub(crate) layers: Option<Layers>,
    pub(crate) except: Option<Entity>,
}

impl Filter {
    fn includes(&self, body: &Body) -> bool {
        self.except != Some(body.entity) && self.includes_layer(body.collider.layer)
    }

    pub(crate) fn includes_layer(&self, layer: Layer) -> bool {
        self.layers
            .as_ref()
            .is_none_or(|layers| layers.contains(layer))
    }
}

enum Area {
    Exact(Shape),
    Centres,
}

/// An entity found by a spatial query.
#[derive(Debug, Clone, Copy, PartialEq)]
/// ```
/// use thrum::prelude::*;
/// fn first_coin(space: Space2d) -> Option<thrum::Near> { space.nearest(Vec2::ZERO).on(Layer::new("coins")).first() }
/// ```
pub struct Near {
    /// The found entity.
    /// ```
    /// use thrum::prelude::*;
    /// fn see(near: thrum::Near) -> Entity { near.entity }
    /// ```
    pub entity: Entity,
    /// Its collider centre.
    /// ```
    /// use thrum::prelude::*;
    /// fn see(near: thrum::Near) -> Vec2 { near.position }
    /// ```
    pub position: Vec2,
    /// Distance from the query centre to the collider centre.
    /// ```
    /// use thrum::prelude::*;
    /// fn see(near: thrum::Near) -> Num { near.distance }
    /// ```
    pub distance: Num,
}

/// A spatial query with filters that can be added before it runs.
/// ```
/// use thrum::prelude::*;
/// fn query(space: Space2d) -> thrum::Found { space.nearest(Vec2::ZERO) }
/// ```
pub struct Found<'t> {
    space: Space2d<'t>,
    area: Option<Area>,
    subject: Option<Entity>,
    centre: Vec2,
    radius: Option<Num>,
    filter: Filter,
}

impl Found<'_> {
    /// Search only the selected layers.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// fn any_coin(space: Space2d) -> bool { space.nearest(Vec2::ZERO).on(Layer::new("coins")).any() }
    /// ```
    pub fn on(mut self, layers: impl Into<Layers>) -> Self {
        self.filter.layers = Some(layers.into());
        self
    }

    /// Exclude an entity from the results.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// fn another(space: Space2d, me: Entity) -> bool { space.nearest(Vec2::ZERO).except(me).any() }
    /// ```
    pub const fn except(mut self, entity: Entity) -> Self {
        self.filter.except = Some(entity);
        self
    }

    /// Limit the distance to result centres.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// fn near_enough(space: Space2d) -> bool { space.nearest(Vec2::ZERO).within(5).any() }
    /// ```
    pub fn within(mut self, radius: impl Into<Num>) -> Self {
        self.radius = Some(radius.into());
        self
    }

    /// The closest result, with ties by spawn order.
    /// ```
    /// use thrum::prelude::*;
    /// fn closest(space: Space2d) -> Option<thrum::Near> { space.nearest(Vec2::ZERO).first() }
    /// ```
    pub fn first(&self) -> Option<Near> {
        let mut result = None;
        let mut nearer = |candidate: &Body| {
            if result.is_none_or(|old| self.order(candidate, &old).is_lt()) {
                result = Some(*candidate);
            }
        };
        if matches!(self.area, Some(Area::Centres)) && self.radius.is_none() {
            self.visit_nearest(&mut nearer);
        } else {
            self.visit(nearer);
        }
        result.map(|body| self.near(&body))
    }

    /// Visit enough of every centre that the nearest is among them, in circles that grow.
    fn visit_nearest(&self, visitor: &mut impl FnMut(&Body)) {
        // The nearest so far, squared.
        let mut nearest: Option<Num> = None;
        let standing = self.space.standing();
        let looked = &self.space.view.looked;
        for (&layer, rows) in &standing.layers {
            if !self.filter.includes_layer(layer) {
                continue;
            }
            let mut reach = Num::ONE;
            loop {
                let mut seen = 0;
                let visited = rows.near(
                    looked,
                    Shape::Circle {
                        centre: planar(self.centre),
                        radius: reach.0,
                    },
                    |circle| {
                        seen += 1;
                        let body = standing.at(circle.slot).expect("a grid's body");
                        if self.wants(body) {
                            let squared = (body.centre - self.centre).length_squared();
                            nearest = Some(nearest.map_or(squared, |old| old.min(squared)));
                            visitor(body);
                        }
                    },
                );
                if visited.is_err() {
                    // The circle has outgrown what a grid answers.
                    rows.each(looked, |circle| {
                        let body = standing.at(circle.slot).expect("a grid's body");
                        if self.wants(body) {
                            visitor(body);
                        }
                    });
                    break;
                }
                // Every centre that was not visited is further away than the circle reaches.
                if seen == rows.len() || nearest.is_some_and(|found| found < reach * reach) {
                    break;
                }
                reach *= 4;
            }
        }
    }

    fn wants(&self, body: &Body) -> bool {
        self.subject != Some(body.entity) && self.filter.includes(body)
    }

    /// Whether there is any result.
    /// ```
    /// use thrum::prelude::*;
    /// fn occupied(space: Space2d) -> bool { space.within(Vec2::ZERO, 1).any() }
    /// ```
    pub fn any(&self) -> bool {
        self.first().is_some()
    }

    /// How many entities match the query.
    /// ```
    /// use thrum::prelude::*;
    /// fn nearby(space: Space2d) -> usize { space.within(Vec2::ZERO, 3).count() }
    /// ```
    pub fn count(&self) -> usize {
        let mut count = 0;
        self.visit(|_| count += 1);
        count
    }

    /// Visit the results in order of distance, with ties by spawn order.
    /// ```
    /// use thrum::prelude::*;
    /// fn collect(space: Space2d) -> Vec<Entity> { space.within(Vec2::ZERO, 2).iter().map(|near| near.entity).collect() }
    /// ```
    pub fn iter(&self) -> impl Iterator<Item = Near> + use<> {
        self.sorted()
            .into_iter()
            .map(|(distance, entity, position)| Near {
                entity,
                position,
                distance: distance.sqrt(),
            })
    }

    fn order(&self, a: &Body, b: &Body) -> Ordering {
        let squared = |body: &Body| (body.centre - self.centre).length_squared();
        squared(a)
            .partial_cmp(&squared(b))
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.entity.cmp(&b.entity))
    }

    fn near(&self, body: &Body) -> Near {
        Near {
            entity: body.entity,
            position: body.centre,
            distance: self.centre.distance(body.centre),
        }
    }

    fn sorted(&self) -> SmallVec<[(Num, Entity, Vec2); 8]> {
        let mut rows = SmallVec::<[(Num, Entity, Vec2); 8]>::new();
        self.visit(|row| {
            rows.push((
                (row.centre - self.centre).length_squared(),
                row.entity,
                row.centre,
            ));
        });
        rows.sort_unstable_by(|(a_distance, a, _), (b_distance, b, _)| {
            a_distance
                .partial_cmp(b_distance)
                .unwrap_or(Ordering::Equal)
                .then_with(|| a.cmp(b))
        });
        rows
    }

    fn visit(&self, mut visitor: impl FnMut(&Body)) {
        let Some(area) = &self.area else { return };
        let mut consider = |body: &Body| {
            if !self.wants(body) {
                return;
            }
            if let Area::Exact(shape) = area
                && !shape.intersects_shape(body.shape())
            {
                return;
            }
            if let Some(radius) = self.radius
                && !(Shape::Circle {
                    centre: planar(self.centre),
                    radius: radius.0,
                })
                .intersects(&Circle {
                    slot: 0,
                    centre: planar(body.centre),
                    radius: thrum_core::profile::Number::ZERO,
                })
            {
                return;
            }
            visitor(body);
        };
        let broad = match area {
            Area::Exact(shape) => Some(*shape),
            Area::Centres => self.radius.map(|radius| Shape::Circle {
                centre: planar(self.centre),
                radius: radius.0,
            }),
        };
        let standing = self.space.standing();
        let looked = &self.space.view.looked;
        for (&layer, rows) in &standing.layers {
            if !self.filter.includes_layer(layer) {
                continue;
            }
            let mut visit = |candidate: &Circle| {
                consider(standing.at(candidate.slot).expect("a grid's body"));
            };
            if let Some(shape) = broad {
                let result = if self.space.at_start || rows.has_non_circles() {
                    rows.near(looked, shape, &mut visit)
                } else {
                    rows.touching(looked, shape, &mut visit)
                };
                if let Err(error) = result {
                    self.space.refuse(spatial_error(error));
                }
            } else {
                rows.each(looked, visit);
            }
        }
    }
}

impl IntoIterator for Found<'_> {
    type Item = Near;
    type IntoIter = std::vec::IntoIter<Near>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter().collect::<Vec<_>>().into_iter()
    }
}

impl Body {
    fn shape(self) -> Shape {
        self.collider.shape(self.centre)
    }
}

impl super::Collider2d {
    pub(crate) fn shape(self, centre: Vec2) -> Shape {
        match self.geometry.queried() {
            Geometry::Circle(radius) => Shape::Circle {
                centre: planar(centre),
                radius: radius.0,
            },
            Geometry::Rect(half) => Shape::Box {
                minimum: planar(centre - half),
                maximum: planar(centre + half),
            },
            Geometry::Capsule(radius, half) => {
                let height = vec2(0, half);
                Shape::Capsule {
                    start: planar(centre - height),
                    end: planar(centre + height),
                    radius: radius.0,
                }
            }
            Geometry::Polygon(..) => unreachable!("a queried polygon is its bounding circle"),
        }
    }
}

impl<'t> Space2d<'t> {
    pub(super) fn standing(&self) -> &'t Standing {
        if self.at_start {
            &self.view.motion.start
        } else {
            &self.view.current
        }
    }

    #[cfg_attr(feature = "dev", track_caller)]
    fn refuse(&self, error: Error) {
        if let Some(requests) = &self.view.requests {
            requests
                .lock()
                .expect("space error")
                .error
                .get_or_insert(error.here());
        }
    }

    fn found(&self, centre: Vec2, area: Option<Area>) -> Found<'t> {
        Found {
            centre,
            space: *self,
            area,
            subject: None,
            filter: Filter::default(),
            radius: None,
        }
    }

    /// Find colliders touching the given entity's collider.
    /// ```
    /// use thrum::prelude::*;
    /// fn touching(space: Space2d, coin: Entity) -> bool { space.touching(coin).any() }
    /// ```
    pub fn touching(&self, entity: Entity) -> Found<'t> {
        if let Some(body) = self.standing().body(entity) {
            let mut found = self.found(body.centre, Some(Area::Exact(body.shape())));
            found.subject = Some(entity);
            found
        } else {
            self.found(Vec2::ZERO, None)
        }
    }

    /// Find colliders touching or lying within the circle.
    /// ```
    /// use thrum::prelude::*;
    /// fn near_spawn(space: Space2d) -> bool { space.within(Vec2::ZERO, 2).any() }
    /// ```
    pub fn within(&self, point: Vec2, radius: impl Into<Num>) -> Found<'t> {
        self.found(
            point,
            Some(Area::Exact(Shape::Circle {
                centre: planar(point),
                radius: radius.into().0,
            })),
        )
    }

    /// Find colliders touching or lying within the rectangle.
    /// ```
    /// use thrum::prelude::*;
    /// fn in_arena(space: Space2d, arena: Rect) -> usize { space.in_rect(arena).count() }
    /// ```
    pub fn in_rect(&self, rect: Rect) -> Found<'t> {
        self.found(
            rect.center(),
            Some(Area::Exact(Shape::Box {
                minimum: planar(rect.min),
                maximum: planar(rect.max),
            })),
        )
    }

    /// Find collider centres by distance from this point.
    /// ```
    /// use thrum::prelude::*;
    /// fn closest(space: Space2d) -> Option<thrum::Near> { space.nearest(Vec2::ZERO).first() }
    /// ```
    pub fn nearest(&self, point: Vec2) -> Found<'t> {
        self.found(point, Some(Area::Centres))
    }

    /// Sweep a point from start to end against current colliders.
    /// ```
    /// use thrum::prelude::*;
    /// fn visible(space: Space2d, target: Vec2) -> bool { space.ray(Vec2::ZERO, target).first_hit().is_none() }
    /// ```
    pub fn ray(&self, from: Vec2, to: Vec2) -> Swept<'t> {
        self.sweep_circle(from, to, 0)
    }

    /// Sweep a circle from start to end against current colliders.
    /// ```
    /// use thrum::prelude::*;
    /// fn clear(space: Space2d, to: Vec2) -> bool { space.sweep_circle(Vec2::ZERO, to, 0.25).first_hit().is_none() }
    /// ```
    pub fn sweep_circle(&self, from: Vec2, to: Vec2, radius: impl Into<Num>) -> Swept<'t> {
        Swept {
            source: Source::Space(*self),
            path: Some(BodyPath::straight(
                from,
                to,
                Geometry::Circle(radius.into()),
            )),
            mover: None,
            filter: Filter::default(),
        }
    }

    /// Read an entity's path over the current tick.
    /// ```
    /// use thrum::prelude::*;
    /// fn displacement(space: Space2d, hero: Entity) -> Vec2 { space.motion_of(hero).delta() }
    /// ```
    pub fn motion_of(&self, entity: Entity) -> Motion<'t> {
        Motion {
            space: *self,
            entity,
        }
    }

    /// Move a character against fixed collision and current colliders.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn move_on_platforms(space: Space2d, shape: &Collider2d, me: Entity) -> Vec2 {
    ///     space.move_shape(Vec2::ZERO, shape, vec2(1, 0)).except(me).on(Layer::new("platforms")).position
    /// }
    /// ```
    pub fn move_shape(&self, from: Vec2, shape: &super::Collider2d, step: Vec2) -> Move2d<'t> {
        Move2d {
            source: Source::Space(*self),
            from,
            body: *shape,
            step,
            filter: Filter::default(),
            up: vec2(0, 1),
        }
    }

    fn path_start(&self, from: Body, to: Body) -> Vec2 {
        if !self.at_start
            && let Some(trace) = self.view.paths.get(&to.entity)
            && trace.cut
        {
            return to.world_path_point(trace.path.start);
        }
        from.centre
    }

    fn path_for(&self, from: Body, to: Body) -> BodyPath {
        let mut path = Path::straight(self.path_start(from, to), to.centre);
        if !self.at_start
            && let Some(trace) = self.view.paths.get(&to.entity)
            && trace.pose == to.position
        {
            // A continued path already includes the world pose at the start
            // of the tick. Carry that endpoint into the local timed legs.
            let start_delta = path.start - to.world_path_point(trace.path.start);
            path.bends = trace
                .path
                .bends
                .iter()
                .map(|point| super::path::Waypoint {
                    time: point.time,
                    position: to.world_path_point(point.position)
                        + start_delta * (Num::ONE - point.time),
                })
                .collect();
        }
        BodyPath {
            path,
            geometry: to.collider.geometry,
        }
    }

    fn start_of(&self, entity: Entity) -> Option<Body> {
        self.view.motion.start_of(entity)
    }

    /// How far any path that this tick recorded goes from where its collider now stands.
    fn excursion(&self) -> Num {
        *self.view.excursion.get_or_init(|| {
            let paths = self.view.paths.keys();
            paths
                .filter_map(|&entity| {
                    let body = self.view.current.body(entity)?;
                    let from = self.start_of(entity).unwrap_or(body);
                    let (low, high) = self.path_for(from, body).bounds();
                    let corner = |at: Vec2| (at.x.abs().max(at.y.abs())) * 2;
                    Some(corner(body.centre - low).max(corner(high - body.centre)))
                })
                .fold(Num::ZERO, Num::max)
        })
    }
}

/// An entity's path between its tick start and its location at rule entry.
/// ```
/// use thrum::prelude::*;
/// fn travel(space: Space2d, shot: Entity) -> thrum::Motion { space.motion_of(shot) }
/// ```
pub struct Motion<'t> {
    space: Space2d<'t>,
    entity: Entity,
}

impl<'t> Motion<'t> {
    fn endpoints(&self) -> Option<(Body, Body)> {
        let end = self.space.standing().body(self.entity)?;
        Some((self.space.start_of(self.entity).unwrap_or(end), end))
    }

    /// The entity's displacement over its path this tick.
    /// ```
    /// use thrum::prelude::*;
    /// fn displacement(space: Space2d, hero: Entity) -> Vec2 { space.motion_of(hero).delta() }
    /// ```
    pub fn delta(&self) -> Vec2 {
        self.endpoints().map_or(Vec2::ZERO, |(from, to)| {
            to.centre - self.space.path_start(from, to)
        })
    }

    /// Sweep the entity's collider against the motion of other colliders.
    /// ```
    /// use thrum::{Hit, prelude::*};
    /// fn impact(space: Space2d, shot: Entity) -> Option<Hit> { space.motion_of(shot).sweep().first_hit() }
    /// ```
    pub fn sweep(&self) -> Swept<'t> {
        let path = self
            .endpoints()
            .map(|(from, to)| self.space.path_for(from, to));
        Swept {
            source: Source::Space(self.space),
            path,
            mover: Some(self.entity),
            filter: Filter::default(),
        }
    }
}

/// A contact produced by a sweep.
#[derive(Data, Copy)]
/// ```
/// use thrum::{Hit, prelude::*};
/// fn impact(space: Space2d, shot: Entity) -> Option<Hit> { space.motion_of(shot).sweep().first_hit() }
/// ```
pub struct Hit {
    /// The collider hit.
    /// ```
    /// use thrum::{Hit, prelude::*};
    /// fn struck(hit: Hit) -> Option<Entity> { hit.entity }
    /// ```
    pub entity: Option<Entity>,
    /// The struck collider's layer.
    /// ```
    /// use thrum::{Hit, prelude::*};
    /// fn struck_layer(hit: Hit) -> Layer { hit.layer }
    /// ```
    pub layer: Layer,
    /// The point touched on the struck collider.
    /// ```
    /// use thrum::{Hit, prelude::*};
    /// fn decal_at(hit: Hit) -> Vec2 { hit.point }
    /// ```
    pub point: Vec2,
    /// The direction out of the struck collider.
    /// ```
    /// use thrum::{Hit, prelude::*};
    /// fn on_floor(hit: Hit) -> bool { hit.normal.y > 0.0 }
    /// ```
    pub normal: Vec2,
    /// Elapsed fraction of the full path at first contact.
    /// ```
    /// use thrum::{Hit, prelude::*};
    /// fn before_halfway(hit: Hit) -> bool { hit.fraction < 0.5 }
    /// ```
    pub fraction: Num,
    /// The mover's centre at first contact.
    /// ```
    /// use thrum::{Hit, prelude::*};
    /// fn centre_at_impact(hit: Hit) -> Vec2 { hit.mover_position }
    /// ```
    pub mover_position: Vec2,
    /// Displacement from first contact to the end of the mover's path.
    /// ```
    /// use thrum::{Hit, prelude::*};
    /// fn intended_end(hit: Hit) -> Vec2 { hit.mover_position + hit.remaining_motion }
    /// ```
    pub remaining_motion: Vec2,
    /// Starting penetration, or zero when the two shapes touch.
    /// ```
    /// use thrum::{Hit, prelude::*};
    /// fn pushed_out(hit: Hit) -> Vec2 { hit.mover_position + hit.normal * hit.depth }
    /// ```
    pub depth: Num,
    /// Relative speed along the normal, positive if closing.
    /// ```
    /// use thrum::{Hit, prelude::*};
    /// fn moving_in(hit: Hit) -> bool { hit.approach_speed > 0.0 }
    /// ```
    pub approach_speed: Num,
}

impl Hit {
    pub(crate) fn at(
        contact: CircleContact,
        entity: Option<Entity>,
        layer: Layer,
        dt: Num,
    ) -> Self {
        Self {
            entity,
            layer,
            point: from_planar(contact.point),
            normal: from_planar(contact.normal),
            fraction: Num(contact.fraction),
            mover_position: from_planar(contact.mover_position),
            remaining_motion: from_planar(contact.remaining_motion),
            depth: Num(contact.depth),
            approach_speed: Num(contact.approach) / dt,
        }
    }
}

/// Sweep results with optional layer and entity filters.
/// ```
/// use thrum::prelude::*;
/// fn trajectory(space: Space2d, to: Vec2) -> thrum::Swept { space.sweep_circle(Vec2::ZERO, to, 0.5) }
/// ```
pub struct Swept<'t> {
    source: Source<'t>,
    path: Option<BodyPath>,
    mover: Option<Entity>,
    filter: Filter,
}

impl<'t> Swept<'t> {
    pub(crate) fn fixed(level: crate::Level2d<'t>, path: BodyPath) -> Self {
        Self {
            source: Source::Level(level),
            path: Some(path),
            mover: None,
            filter: Filter::default(),
        }
    }

    /// Search only the selected layers.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// fn blocked(space: Space2d, to: Vec2) -> bool { space.ray(Vec2::ZERO, to).on(Layer::new("walls")).first_hit().is_some() }
    /// ```
    pub fn on(mut self, layers: impl Into<Layers>) -> Self {
        self.filter.layers = Some(layers.into());
        self
    }

    /// Exclude an entity from the results.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// fn blocked(space: Space2d, to: Vec2, me: Entity) -> bool { space.ray(Vec2::ZERO, to).except(me).first_hit().is_some() }
    /// ```
    pub const fn except(mut self, entity: Entity) -> Self {
        self.filter.except = Some(entity);
        self
    }

    /// The earliest contact, with ties by spawn order.
    /// ```
    /// use thrum::{Hit, prelude::*};
    /// fn impact(space: Space2d, shot: Entity) -> Option<Hit> { space.motion_of(shot).sweep().first_hit() }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn first_hit(&self) -> Option<Hit> {
        self.contacts().min_by(|a, b| hit_order(*a, *b))
    }

    /// Contacts ordered by time, with ties by spawn order.
    /// ```
    /// use thrum::prelude::*;
    /// fn impacts(space: Space2d, shot: Entity) -> usize { space.motion_of(shot).sweep().hits().count() }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn hits(&self) -> impl Iterator<Item = Hit> + use<> {
        let mut results: Vec<_> = self.contacts().collect();
        results.sort_unstable_by(|a, b| hit_order(*a, *b));
        results.into_iter()
    }

    #[cfg_attr(feature = "dev", track_caller)]
    fn contacts(&self) -> impl Iterator<Item = Hit> {
        self.path
            .iter()
            .flat_map(|path| self.source.contacts(path, &self.filter, self.mover))
    }
}

#[derive(Clone, Copy)]
pub(super) enum Source<'t> {
    Space(Space2d<'t>),
    Level(crate::Level2d<'t>),
}

impl Source<'_> {
    #[cfg_attr(feature = "dev", track_caller)]
    pub(super) fn contacts<'q>(
        &'q self,
        path: &'q BodyPath,
        filter: &'q Filter,
        mover: Option<Entity>,
    ) -> impl Iterator<Item = Hit> + 'q {
        let (level, space) = match self {
            Self::Space(space) => {
                let built = if space.at_start {
                    &space.view.motion.level
                } else {
                    &space.view.level
                };
                (
                    crate::Level2d::view(
                        built,
                        &[],
                        space.view.level_count,
                        space.view.requests.as_deref(),
                        space.view.tick_dt,
                    ),
                    Some(space),
                )
            }
            Self::Level(level) => (*level, None),
        };
        level.hits(path, filter).into_iter().chain(
            space
                .into_iter()
                .flat_map(move |space| space.contacts(path, filter, mover)),
        )
    }
}

impl Space2d<'_> {
    #[cfg_attr(feature = "dev", track_caller)]
    fn contacts<'q>(
        &'q self,
        path: &'q BodyPath,
        filter: &'q Filter,
        mover: Option<Entity>,
    ) -> impl Iterator<Item = Hit> + 'q {
        let moving = mover.is_some() && !self.at_start;
        self.meet(self.near_path(path, filter, moving), path, filter, mover)
    }

    #[cfg_attr(feature = "dev", track_caller)]
    fn meet<'q>(
        &'q self,
        bodies: SmallVec<[Body; 8]>,
        path: &'q BodyPath,
        filter: &'q Filter,
        mover: Option<Entity>,
    ) -> impl Iterator<Item = Hit> + 'q {
        bodies.into_iter().filter_map(move |body| {
            if !filter.includes(&body) || mover == Some(body.entity) {
                return None;
            }
            let other = if mover.is_some() && !self.at_start {
                self.path_for(self.start_of(body.entity).unwrap_or(body), body)
            } else {
                BodyPath::straight(body.centre, body.centre, body.collider.geometry)
            };
            self.make_hit(path.contact(&other), Some(body.entity), body.collider.layer)
        })
    }

    /// Every collider that a path may meet, by layer and then in spawn order.
    fn near_path(&self, path: &BodyPath, filter: &Filter, moving: bool) -> SmallVec<[Body; 8]> {
        let (low, high) = path.bounds();
        let far = low.x.abs().max(low.y.abs());
        let far = far.max(high.x.abs()).max(high.y.abs());
        let standing = self.standing();
        let mut found = SmallVec::<[Body; 8]>::new();
        for (&layer, rows) in &standing.layers {
            if !filter.includes_layer(layer) {
                continue;
            }
            let travel = if moving {
                rows.travel.max(self.excursion())
            } else {
                Num::ZERO
            };
            // With room for the rounding of a sweep and for what it counts as touching.
            let reach = travel + (far + travel + rows.largest() + 1) * Num(CONTACT_TOLERANCE) * 16;
            let first = found.len();
            let mut visit = |circle: &Circle| {
                found.push(*standing.at(circle.slot).expect("a grid's body"));
            };
            let area = Shape::Box {
                minimum: planar(low - vec2(reach, reach)),
                maximum: planar(high + vec2(reach, reach)),
            };
            if rows.near(&self.view.looked, area, &mut visit).is_err() {
                // The path leaves what a grid answers for, and the sweep says so.
                rows.each(&self.view.looked, visit);
            }
            found[first..].sort_unstable_by_key(|body| body.entity);
        }
        found
    }

    #[cfg_attr(feature = "dev", track_caller)]
    pub(super) fn make_hit(
        &self,
        result: Result<Option<CircleContact>, QueryError>,
        entity: Option<Entity>,
        layer: Layer,
    ) -> Option<Hit> {
        match result {
            Ok(Some(contact)) => Some(Hit::at(contact, entity, layer, self.view.tick_dt)),
            Ok(None) => None,
            Err(error) => {
                self.refuse(spatial_error(error));
                None
            }
        }
    }
}

pub(crate) struct BodyPath {
    pub(super) path: Path,
    pub(super) geometry: Geometry,
}

impl BodyPath {
    pub(crate) fn core(&self) -> (Vec2, Num) {
        self.geometry.core()
    }

    pub(crate) fn start(&self) -> Vec2 {
        self.path.start
    }

    pub(crate) fn end(&self) -> Vec2 {
        self.path.end
    }

    pub(crate) fn opening_step(&self) -> (Vec2, Num) {
        let (position, time) = self
            .path
            .bends
            .first()
            .map_or((self.path.end, Num::ONE), |point| {
                (point.position, point.time)
            });
        (position - self.path.start, time)
    }

    pub(crate) fn straight(from: Vec2, to: Vec2, geometry: Geometry) -> Self {
        Self {
            path: Path::straight(from, to),
            geometry,
        }
    }

    pub(crate) fn bounds(&self) -> (Vec2, Vec2) {
        let (half, radius) = self.geometry.core();
        let extent = half + vec2(radius, radius);
        let (low, high) =
            self.path
                .waypoints()
                .fold((self.path.start, self.path.start), |(a, b), point| {
                    (
                        vec2(a.x.min(point.position.x), a.y.min(point.position.y)),
                        vec2(b.x.max(point.position.x), b.y.max(point.position.y)),
                    )
                });
        (low - extent, high + extent)
    }

    pub(crate) fn fixed_contact(&self, shape: Shape) -> Result<Option<CircleContact>, QueryError> {
        self.fixed_contact_with(|from, to| {
            Segment {
                from,
                to,
                geometry: self.geometry,
            }
            .fixed_contact(shape)
        })
    }

    pub(crate) fn initial_fixed_contact(
        &self,
        shape: Shape,
    ) -> Result<Option<CircleContact>, QueryError> {
        let at = self.path.start;
        Segment {
            from: at,
            to: at,
            geometry: self.geometry,
        }
        .fixed_contact(shape)
    }

    pub(crate) fn fixed_contact_with(
        &self,
        mut solve: impl FnMut(Vec2, Vec2) -> Result<Option<CircleContact>, QueryError>,
    ) -> Result<Option<CircleContact>, QueryError> {
        let mut start = Num::ZERO;
        for end in self
            .path
            .bends
            .iter()
            .map(|point| point.time)
            .chain(std::iter::once(Num::ONE))
        {
            if let Some(mut hit) = solve(self.path.at(start), self.path.at(end))? {
                if start != 0 || end != 1 {
                    let duration = end - start;
                    let time = if hit.fraction == Num::ONE.0 {
                        end
                    } else {
                        start + duration * Num(hit.fraction)
                    };
                    let position = self.path.at(time);
                    hit.fraction = time.0;
                    hit.mover_position = planar(position);
                    hit.remaining_motion = planar(self.path.end - position);
                    hit.approach = (Num(hit.approach) / duration).0;
                }
                return Ok(Some(hit));
            }
            start = end;
        }
        Ok(None)
    }

    fn contact(&self, other: &Self) -> Result<Option<CircleContact>, QueryError> {
        if self.path.bends.is_empty() && other.path.bends.is_empty() {
            return Segment::new(self, Num::ZERO, Num::ONE).contact(Segment::new(
                other,
                Num::ZERO,
                Num::ONE,
            ));
        }
        let mut start = Num::ZERO;
        for end in times(&self.path, &other.path).chain(std::iter::once(Num::ONE)) {
            let moving = Segment::new(self, start, end);
            let struck = Segment::new(other, start, end);
            if let Some(mut hit) = moving.contact(struck)? {
                let duration = end - start;
                let fraction = if hit.fraction == Num::ONE.0 {
                    end
                } else {
                    start + duration * Num(hit.fraction)
                };
                let position = self.path.at(fraction);
                hit.fraction = fraction.0;
                hit.mover_position = planar(position);
                hit.remaining_motion = planar(self.path.end - position);
                hit.approach = (Num(hit.approach) / duration).0;
                return Ok(Some(hit));
            }
            start = end;
        }
        Ok(None)
    }
}

#[derive(Clone, Copy)]
struct Segment {
    from: Vec2,
    to: Vec2,
    geometry: Geometry,
}

impl Segment {
    fn new(path: &BodyPath, start: Num, end: Num) -> Self {
        Self {
            from: path.path.at(start),
            to: path.path.at(end),
            geometry: path.geometry,
        }
    }

    fn fixed_contact(self, shape: Shape) -> Result<Option<CircleContact>, QueryError> {
        match shape {
            Shape::Box { minimum, maximum } => {
                let min = from_planar(minimum);
                let max = from_planar(maximum);
                let (core, radius) = self.geometry.core();
                // Use the recipe's exact faces rather than reconstructing
                // them from a rounded centre and half-extent.
                let expanded = Shape::Box {
                    minimum: planar(min - core),
                    maximum: planar(max + core),
                };
                let result = sweep_circle_shape(self.circle(radius), expanded, planar(Vec2::ZERO))?;
                Ok(result.map(|mut hit| {
                    let normal = from_planar(hit.normal);
                    let at = from_planar(hit.mover_position);
                    let nearest = at.clamp_to(Rect::new(min, max));
                    hit.point = planar(vec2(
                        if normal.x > 0 {
                            max.x
                        } else if normal.x < 0 {
                            min.x
                        } else {
                            nearest.x
                        },
                        if normal.y > 0 {
                            max.y
                        } else if normal.y < 0 {
                            min.y
                        } else {
                            nearest.y
                        },
                    ));
                    hit
                }))
            }
            Shape::Capsule { start, end, .. } => {
                let (core, radius) = self.geometry.core();
                thrum_sim2d::sweep_box_segment(self.circle(radius), planar(core), start, end)
            }
            Shape::Circle { .. } => unreachable!("fixed collision contains boxes and segments"),
        }
    }

    fn contact(self, other: Self) -> Result<Option<CircleContact>, QueryError> {
        if let (Geometry::Circle(a), Geometry::Circle(b)) =
            (self.geometry.queried(), other.geometry.queried())
        {
            return sweep_circles(self.circle(a), other.circle(b));
        }

        // All colliders are axis-aligned rectangles with a rounding radius.
        // Their relative configuration space is the sum of the two cores and
        // rounding radii, including zero-width cores for circles and capsules.
        let (a_half, a_round) = self.geometry.core();
        let (b_half, b_round) = other.geometry.core();
        let half = a_half + b_half;
        let core = Shape::Box {
            minimum: planar(other.from - half),
            maximum: planar(other.from + half),
        };
        let result = sweep_circle_shape(
            self.circle(a_round + b_round),
            core,
            planar(other.to - other.from),
        )?;
        Ok(result.map(|mut hit| {
            let at = other.from.lerp(other.to, Num(hit.fraction));
            let struck_core = Rect::new(at - b_half, at + b_half);
            let normal = from_planar(hit.normal);
            let position = from_planar(hit.mover_position);
            let nearest = position.clamp_to(struck_core);
            let point = vec2(
                if normal.x == 0 {
                    nearest.x
                } else {
                    at.x + normal.x.sign() * b_half.x
                },
                if normal.y == 0 {
                    nearest.y
                } else {
                    at.y + normal.y.sign() * b_half.y
                },
            );
            hit.point = planar(point + normal * b_round);
            hit
        }))
    }

    fn circle(self, radius: Num) -> CircleMotion {
        CircleMotion {
            from: planar(self.from),
            to: planar(self.to),
            radius: radius.0,
        }
    }
}

impl Geometry {
    pub(super) fn core(self) -> (Vec2, Num) {
        match self.queried() {
            Self::Circle(radius) => (Vec2::ZERO, radius),
            Self::Rect(half) => (half, Num::ZERO),
            Self::Capsule(radius, half) => (vec2(0, half), radius),
            Self::Polygon(..) => unreachable!("a queried polygon is its bounding circle"),
        }
    }
}

pub(super) fn hit_order(a: Hit, b: Hit) -> Ordering {
    a.fraction
        .partial_cmp(&b.fraction)
        .unwrap_or(Ordering::Equal)
        .then_with(|| a.entity.cmp(&b.entity))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::space::{Collider2d, MotionRows, SpaceLoan};

    use super::*;

    impl Swept<'_> {
        /// Hold the hits against a sweep that looks at every collider.
        pub(in crate::space) fn assert_meets_all(&self) {
            let (Some(path), Source::Space(space)) = (&self.path, &self.source) else {
                return;
            };
            let moving = self.mover.is_some() && !space.at_start;
            let standing = space.standing();
            let mut all = SmallVec::<[Body; 8]>::new();
            for rows in standing.layers.values() {
                let first = all.len();
                rows.each(&space.view.looked, |circle| {
                    all.push(*standing.at(circle.slot).expect("a grid's body"));
                });
                all[first..].sort_unstable_by_key(|body| body.entity);
            }
            let near = space.near_path(path, &self.filter, moving);
            let hits = |bodies| {
                let hits = space.meet(bodies, path, &self.filter, self.mover);
                hits.collect::<Vec<_>>()
            };
            assert_eq!(hits(near), hits(all));
        }
    }

    #[test]
    fn tick_start_nearest_and_sweep_share_layer_selected_candidates() {
        let heroes = Layer::new("heroes");
        let enemies = Layer::new("enemies");
        let bodies = (0_i32..16).map(|index| Body {
            entity: Entity(u128::try_from(index).unwrap()),
            centre: vec2(index, 0),
            position: vec2(index, 0),
            parent_turn: crate::Angle::ZERO,
            parent_scale: Num::ONE,
            collider: Collider2d::circle(1).on(if index < 4 { heroes } else { enemies }),
        });
        let motion = MotionRows {
            start: Arc::new(Standing::of(bodies)),
            ..MotionRows::default()
        };
        let view = SpaceLoan {
            motion: Arc::new(motion),
            tick_dt: Num::ONE,
            ..SpaceLoan::default()
        };
        let space = Space2d {
            view: &view,
            at_start: true,
        };
        let nearest = space.nearest(Vec2::ZERO).on(heroes);
        let swept = space.ray(vec2(-2, 0), vec2(3, 0)).on(heroes);
        let path = swept.path.as_ref().expect("a ray's path");
        assert_eq!(space.near_path(path, &swept.filter, false).len(), 4);
        assert_eq!(nearest.count(), 4);
        assert_eq!(swept.hits().count(), 4);
    }
}
