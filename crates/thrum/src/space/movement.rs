use smallvec::SmallVec;

use crate::{Collider2d, Data, Entity, Hit, Layers, Num, Vec2, num, vec2};

use super::{
    path::{Path, Waypoint},
    query::{BodyPath, Filter, Source, hit_order},
};

/// The side of a character that is against a wall.
#[derive(Data, Copy, Eq)]
///
/// ```
/// use thrum::prelude::*;
/// assert_ne!(Side::Left, Side::Right);
/// ```
pub enum Side {
    /// Wall to the left.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _side = Side::Left;
    /// ```
    Left,
    /// Wall to the right.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _side = Side::Right;
    /// ```
    Right,
}

/// A character move awaiting its layer selection.
///
/// ```
/// use thrum::prelude::*;
/// fn walk(moving: thrum::Move2d) -> thrum::Moved2d { moving.on(Layer::new("floor")) }
/// ```
pub struct Move2d<'t> {
    pub(super) source: Source<'t>,
    pub(super) from: Vec2,
    pub(super) body: Collider2d,
    pub(super) step: Vec2,
    pub(super) filter: Filter,
    pub(super) up: Vec2,
}

impl<'t> Move2d<'t> {
    pub(crate) fn fixed(
        level: crate::Level2d<'t>,
        from: Vec2,
        body: Collider2d,
        step: Vec2,
    ) -> Self {
        Self {
            source: Source::Level(level),
            from,
            body,
            step,
            filter: Filter::default(),
            up: vec2(0, 1),
        }
    }

    /// The direction used to distinguish floors from ceilings.
    #[must_use]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn vertical(moving: thrum::Move2d) -> thrum::Move2d { moving.up(vec2(0, 1)) }
    /// ```
    pub fn up(mut self, direction: Vec2) -> Self {
        let up = direction.normalized_or_zero();
        if up != Vec2::ZERO {
            self.up = up;
        }
        self
    }

    /// Skip the collider of the moving character.
    #[must_use]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn ignore_self(moving: thrum::Move2d, me: Entity) -> thrum::Move2d { moving.except(me) }
    /// ```
    pub const fn except(mut self, entity: Entity) -> Self {
        self.filter.except = Some(entity);
        self
    }

    /// Advance against these layers, sliding along contacts.
    ///
    /// A platform that has risen into the character's foot, by no more than half its height, lifts
    /// it: the move ends on top of that platform. So does a low one that slid in from the side. Nothing else pushes a character out of what it
    /// begins inside.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn walk(moving: thrum::Move2d) -> thrum::Moved2d { moving.on(Layer::new("floor")) }
    /// ```
    pub fn on(mut self, layers: impl Into<Layers>) -> Moved2d {
        self.filter.layers = Some(layers.into());
        self.resolve()
    }

    fn hits(&self, position: Vec2, step: Vec2) -> impl Iterator<Item = Hit> + '_ {
        let offset = self.body.offset;
        let path = BodyPath::straight(
            position + offset,
            position + offset + step,
            self.body.geometry,
        );
        self.source
            .contacts(&path, &self.filter, None)
            .map(move |mut hit| {
                hit.mover_position -= offset;
                hit
            })
            .collect::<SmallVec<[Hit; 8]>>()
            .into_iter()
    }

    fn resolve(&self) -> Moved2d {
        let mut path = Path::straight(self.from, self.from);
        let mut step = self.step;
        let mut time = Num::ZERO;
        let mut hits = SmallVec::<[Hit; 4]>::new();
        let mut normals = SmallVec::<[Vec2; 4]>::new();

        // A bounded contact budget covers corner constraints and avoids cycling
        // if profile rounding leaves opposing normals on the same surface.
        for _ in 0..8 {
            let duration = Num::ONE - time;
            let mut impacts = SmallVec::<[Hit; 2]>::new();
            let mut first_fraction = Num::ONE;
            for hit in self.hits(path.end, step) {
                if hit.fraction == 0 && (time == 0 || hit.depth > 0) {
                    let mut initial = hit;
                    initial.fraction = time;
                    initial.approach_speed = hit.approach_speed / duration;
                    if !hits.iter().any(|known| same_contact(*known, initial)) {
                        hits.push(initial);
                    }
                }
                if approaches(step, hit.normal) {
                    if hit.fraction < first_fraction {
                        first_fraction = hit.fraction;
                        impacts.clear();
                    }
                    if hit.fraction == first_fraction {
                        impacts.push(hit);
                    }
                }
            }
            if step == Vec2::ZERO {
                break;
            }
            // Resolve simultaneous constraints using the incoming leg, even
            // when the leg ends at the end of the tick.
            impacts.sort_by(|&a, &b| hit_order(a, b));
            let Some(&first) = impacts.first() else {
                path.end += step;
                break;
            };
            let end_time = if first_fraction == 1 {
                Num::ONE
            } else {
                time + duration * first_fraction
            };
            for mut hit in impacts {
                hit.approach_speed /= duration;
                hit.fraction = end_time;
                if !hits.iter().any(|known| same_contact(*known, hit)) {
                    hits.push(hit);
                }
                if !normals.contains(&hit.normal) {
                    normals.push(hit.normal);
                }
            }
            if end_time > time {
                path.end = first.mover_position;
                if end_time < 1 {
                    path.bends.push(Waypoint {
                        time: end_time,
                        position: path.end,
                    });
                }
            }
            if end_time == 1 {
                break;
            }
            let next = clip(first.remaining_motion, &normals);
            if next == step && end_time == time {
                break;
            }
            step = next;
            time = end_time;
        }

        path.end = self.stand(path.end);
        path.compact();
        for hit in &mut hits {
            hit.remaining_motion = path.end - hit.mover_position;
        }
        let rest: SmallVec<[Hit; 4]> = self
            .hits(path.end, Vec2::ZERO)
            .map(|mut hit| {
                hit.fraction = Num::ONE;
                hit
            })
            .collect();
        for hit in &rest {
            // One carried up by its floor has met it, though it never moved against it.
            if hit.entity.is_some() && self.holds(hit.normal) && !normals.contains(&hit.normal) {
                normals.push(hit.normal);
            }
        }
        Moved2d {
            position: path.end,
            path,
            hits,
            rest,
            normals,
            up: self.up,
        }
    }
}

impl Move2d<'_> {
    fn holds(&self, normal: Vec2) -> bool {
        normal.dot(self.up) >= FLOOR
    }

    /// Raise the character until it is on the platform that has risen into its foot. Another
    /// character overhead gives way, since its own move raises it in turn, and the level does not.
    fn stand(&self, position: Vec2) -> Vec2 {
        let mut rise = Num::ZERO;
        for hit in self.hits(position, Vec2::ZERO) {
            if hit.entity.is_some() && self.holds(hit.normal) {
                rise = rise.max(hit.depth / hit.normal.dot(self.up));
            }
        }
        if rise == 0 || rise > self.body.geometry.reach_along(self.up) {
            return position;
        }
        let room = self
            .hits(position, self.up * rise)
            .filter(|hit| hit.entity.is_none() && hit.normal.dot(self.up) < 0)
            .fold(Num::ONE, |room, hit| room.min(hit.fraction));
        position + self.up * (rise * room)
    }
}

/// The least part of a floor's normal that points up.
const FLOOR: Num = num(0.5);

fn same_contact(first: Hit, second: Hit) -> bool {
    first.entity == second.entity
        && first.layer == second.layer
        && first.normal == second.normal
        && first.fraction == second.fraction
}

fn approaches(step: Vec2, normal: Vec2) -> bool {
    let x = step.x * normal.x;
    let y = step.y * normal.y;
    // A projected tangent can have a negative dot product from
    // cancellation alone. Axis-aligned contacts still use the strict sign.
    x + y < -(x.abs() + y.abs()) * num(f32::EPSILON)
}

fn clip(velocity: Vec2, normals: &[Vec2]) -> Vec2 {
    if normals.iter().all(|&normal| !approaches(velocity, normal)) {
        return velocity;
    }
    let mut best = Vec2::ZERO;
    let mut speed = Num::ZERO;
    for &normal in normals {
        let tangent = vec2(-normal.y, normal.x);
        let component = velocity.dot(tangent);
        let length_squared = tangent.length_squared();
        let projected = tangent * (component / length_squared);
        if normals
            .iter()
            .all(|&other| other == normal || !approaches(projected, other))
        {
            // The closest feasible projection retains the most speed. Compare
            // it directly so a small tangent cannot round to the cost of stopping.
            let retained = component.abs() / length_squared.sqrt();
            if retained > speed {
                best = projected;
                speed = retained;
            }
        }
    }
    best
}

/// The endpoint and contacts of a character move.
///
/// ```
/// use thrum::prelude::*;
/// fn end(moved: &thrum::Moved2d) -> Vec2 { moved.position }
/// ```
pub struct Moved2d {
    /// The character's position after moving.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn end(moved: &thrum::Moved2d) -> Vec2 { moved.position }
    /// ```
    pub position: Vec2,
    pub(crate) path: Path,
    hits: SmallVec<[Hit; 4]>,
    rest: SmallVec<[Hit; 4]>,
    normals: SmallVec<[Vec2; 4]>,
    up: Vec2,
}

impl Moved2d {
    /// Contacts in time order.
    ///
    /// ```
    /// use thrum::{Hit, prelude::*};
    /// fn impact(moved: &thrum::Moved2d) -> Option<Hit> { moved.contacts().first().copied() }
    /// ```
    pub fn contacts(&self) -> &[Hit] {
        &self.hits
    }

    /// The surface supporting the mover at its endpoint, if present.
    ///
    /// ```
    /// use thrum::{Hit, prelude::*};
    /// fn support(moved: &thrum::Moved2d) -> Option<Hit> { moved.floor() }
    /// ```
    pub fn floor(&self) -> Option<Hit> {
        self.rest
            .iter()
            .copied()
            .find(|hit| hit.normal.dot(self.up) >= FLOOR)
    }

    /// Whether the mover ends on a floor.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn grounded(moved: &thrum::Moved2d) -> bool { moved.on_floor() }
    /// ```
    pub fn on_floor(&self) -> bool {
        self.floor().is_some()
    }

    /// Whether the mover ends against a ceiling.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn hit_head(moved: &thrum::Moved2d) -> bool { moved.on_ceiling() }
    /// ```
    pub fn on_ceiling(&self) -> bool {
        self.rest.iter().any(|hit| hit.normal.dot(self.up) <= -0.5)
    }

    /// The side that ends against a wall.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn is_left(moved: &thrum::Moved2d) -> bool { moved.wall() == Some(Side::Left) }
    /// ```
    pub fn wall(&self) -> Option<Side> {
        let right = vec2(self.up.y, -self.up.x);
        let hit = self
            .rest
            .iter()
            .find(|hit| hit.normal.dot(self.up).abs() < 0.5)?;
        Some(if hit.normal.dot(right) > 0 {
            Side::Left
        } else {
            Side::Right
        })
    }

    /// Whether the mover ends in contact with a surface.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn resting_against_something(moved: &thrum::Moved2d) -> bool { moved.blocked() }
    /// ```
    pub fn blocked(&self) -> bool {
        !self.rest.is_empty()
    }

    /// Remove the components of velocity stopped during the move.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn deflect(moved: &thrum::Moved2d, velocity: Vec2) -> Vec2 { moved.slide(velocity) }
    /// ```
    pub fn slide(&self, velocity: Vec2) -> Vec2 {
        clip(velocity, &self.normals)
    }
}
