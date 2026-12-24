use std::cell::{Cell, RefCell};

use thrum_core::profile::Number;

use super::{
    MoveContact, MoveResting, MoveScene, MoveSettings, MoveSurface, MoveTarget, Path, Surface,
    ride, skin,
};
use crate::{
    Shape, SweepGap, SweepHit, Vector3, n,
    pair::{Pair, near_pair, pair},
    query::order,
    sweep::sweep_validated,
    tree::Bounds,
};

pub(super) struct Scene<'a> {
    sources: MoveScene<'a>,
    pub(super) settings: MoveSettings,
    mover: Shape,
    pair_tests: Cell<usize>,
    around: RefCell<Around>,
}

/// How many neighbours of one pose are kept. More than that are asked again.
const AROUND: usize = 12;

/// What stood around the last pose asked about. A move asks several questions of the pose it
/// begins, turns and ends at, and the pairs are the costly part of each.
#[derive(Default)]
struct Around {
    position: Option<Vector3>,
    found: [Option<(MoveTarget, Shape, Pair)>; AROUND],
}

#[derive(Clone, Copy)]
pub(super) struct Hit {
    pub(super) target: MoveTarget,
    pub(super) struck: Shape,
    pub(super) sweep: SweepHit,
}

impl Scene<'_> {
    pub(super) fn new(sources: MoveScene<'_>, settings: MoveSettings, mover: Shape) -> Scene<'_> {
        Scene {
            sources,
            settings,
            mover,
            pair_tests: Cell::new(0),
            around: RefCell::default(),
        }
    }

    pub(super) fn pair_tests(&self) -> usize {
        self.pair_tests.get()
    }

    fn test(&self, mover: Shape, shape: Shape) -> Pair {
        self.pair_tests.set(self.pair_tests.get() + 1);
        pair(mover, shape)
    }

    /// The pair if its gap is no more than `gap`.
    fn test_near(&self, mover: Shape, shape: Shape, gap: Number) -> Option<Pair> {
        let pair = near_pair(mover, shape, gap);
        self.pair_tests
            .set(self.pair_tests.get() + usize::from(pair.is_some()));
        pair
    }

    fn shape(&self, position: Vector3) -> Shape {
        self.mover.translated(position - self.mover.reference())
    }

    fn visit(&self, bounds: Bounds, mut visit: impl FnMut(MoveTarget, Shape)) {
        if let Some((level, layers)) = self.sources.fixed {
            level.visit(bounds, layers, |id, shape| {
                visit(MoveTarget::Fixed(id), shape);
            });
        }
        for (index, source) in self.sources.indexes.iter().enumerate() {
            source.index.visit(bounds, source.omit, |entry| {
                visit(
                    MoveTarget::Indexed {
                        index,
                        slot: entry.slot,
                    },
                    entry.shape,
                );
            });
        }
    }

    /// Give everything within a gap no wider than the skin, in source order.
    fn near(&self, position: Vector3, gap: Number, mut visit: impl FnMut(MoveTarget, Shape, Pair)) {
        let mut around = self.around.borrow_mut();
        if around.position != Some(position) {
            *around = Around::default();
            let mover = self.shape(position);
            let mut count = 0;
            self.visit(Bounds::shape(mover).widen(skin()), |target, shape| {
                if let Some(pair) = self.test_near(mover, shape, skin()) {
                    if let Some(kept) = around.found.get_mut(count) {
                        *kept = Some((target, shape, pair));
                    }
                    count += 1;
                    if pair.gap <= gap {
                        visit(target, shape, pair);
                    }
                }
            });
            around.position = (count <= AROUND).then_some(position);
            return;
        }
        for &(target, shape, pair) in around.found.iter().flatten() {
            if pair.gap <= gap {
                visit(target, shape, pair);
            }
        }
    }

    pub(super) fn surface(
        &self,
        target: MoveTarget,
        normal: Vector3,
        point: Vector3,
    ) -> MoveSurface {
        MoveSurface {
            target,
            class: self.settings.classify(normal),
            normal,
            point,
        }
    }

    /// Height of a point above the floor of a mover that rides on it at a pose.
    fn rise(&self, position: Vector3, point: Vector3) -> Number {
        let up = self.settings.up;
        (point - position).dot(up) + self.mover.foot(up) + ride()
    }

    /// Visit the flat faces that meet at a point, among them those of a mesh's other triangles.
    fn faces_at(&self, point: Vector3, mut visit: impl FnMut(Vector3)) {
        let near = Number::ONE / n(256);
        let witness = Shape::Sphere {
            center: point,
            radius: Number::ZERO,
        };
        self.visit(Bounds::shape(witness).widen(near), |_, shape| {
            if self.test_near(witness, shape, near).is_some() {
                shape
                    .rim_faces(point)
                    .into_iter()
                    .flatten()
                    .for_each(&mut visit);
            }
        });
    }

    /// Whether a contact shallow enough to walk on is the rim of a step too high for a mover whose
    /// foot was at `from`. A large ball or a raised one meets such a rim from above, and would roll
    /// over it as over a slope. A slope itself and the ridge between two slopes are no rim.
    pub(super) fn ledge(
        &self,
        from: Vector3,
        normal: Vector3,
        point: impl FnOnce() -> Vector3,
    ) -> bool {
        let is_floor = |normal| self.settings.classify(normal) == Surface::Floor;
        if !is_floor(normal) {
            return false;
        }
        let point = point();
        if self.rise(from, point) <= self.step_limit() {
            return false;
        }
        let edge = Number::ONE / n(1 << 10);
        let (mut stands, mut steep) = (false, false);
        self.faces_at(point, |face| {
            let along = face.dot(normal);
            stands |= is_floor(face) && along >= Number::ONE - edge;
            steep |= !is_floor(face) && along > edge;
        });
        steep && !stands
    }

    /// Whether a contact that leans up is with something too high to step on.
    fn too_high(&self, from: Vector3, normal: Vector3, point: impl Fn() -> Vector3) -> bool {
        self.ledge(from, normal, &point)
            || (self.settings.classify(normal) == Surface::Wall
                && normal.dot(self.settings.up) > Number::ZERO
                && self.rise(from, point()) > self.step_limit())
    }

    /// The highest step the mover may take. Without steps it still crosses a lip within a contact.
    fn step_limit(&self) -> Number {
        self.settings.step_height.max(SweepGap::Tolerance.units())
    }

    /// The class of a surface as support for a mover whose step began with its foot at `from`. A
    /// contact too steep to walk on is still a floor on the rim of a walkable face no higher above
    /// that foot than a stair.
    pub(super) fn support(
        &self,
        from: Vector3,
        struck: Shape,
        normal: Vector3,
        point: impl FnOnce() -> Vector3,
    ) -> Surface {
        let class = self.settings.classify(normal);
        let settings = self.settings;
        if class != Surface::Wall
            || settings.step_height == Number::ZERO
            || normal.dot(settings.up) <= Number::ONE / n(1 << 10)
        {
            return class;
        }
        let point = point();
        if self.rise(from, point) > settings.step_height {
            return Surface::Wall;
        }
        let is_floor = |face: Vector3| settings.classify(face) == Surface::Floor;
        let mut on_rim = struck.rim_faces(point).into_iter().flatten().any(is_floor);
        if !on_rim && matches!(struck, Shape::Triangle { .. }) {
            self.faces_at(point, |face| on_rim |= is_floor(face));
        }
        if on_rim {
            Surface::Floor
        } else {
            Surface::Wall
        }
    }

    pub(super) fn resting(&self, position: Vector3) -> MoveResting {
        let mut best = [None; 3];
        self.near(position, skin(), |target, shape, pair| {
            let point = || pair.surface(self.shape(position), shape);
            let class = self.support(position, shape, pair.normal, point);
            let slot = &mut best[class as usize];
            if slot.is_none_or(|(gap, surface): (Number, MoveSurface)| {
                order((pair.gap, target), (gap, surface.target)).is_lt()
            }) {
                let surface = MoveSurface {
                    class,
                    ..self.surface(target, pair.normal, point())
                };
                *slot = Some((pair.gap, surface));
            }
        });
        MoveResting {
            floor: best[Surface::Floor as usize].map(|(_, surface)| surface),
            wall: best[Surface::Wall as usize].map(|(_, surface)| surface),
            ceiling: best[Surface::Ceiling as usize].map(|(_, surface)| surface),
        }
    }

    pub(super) fn initial_contacts(&self, path: &mut Path, motion: Vector3) {
        let position = path.position();
        let tolerance = SweepGap::Tolerance.units();
        self.near(position, Number::ZERO, |target, shape, pair| {
            if pair.depth > tolerance {
                let point = pair.surface(self.shape(position), shape);
                path.contact(MoveContact {
                    surface: self.surface(target, pair.normal, point),
                    depth: pair.depth,
                    mover_position: position,
                    fraction: Number::ZERO,
                    motion_left: motion,
                });
            }
        });
    }

    fn cast_pair(&self, mover: Shape, motion: Vector3, shape: Shape) -> Option<SweepHit> {
        self.pair_tests.set(self.pair_tests.get() + 1);
        sweep_validated(mover, motion, shape, Vector3::ZERO, SweepGap::HalfTolerance)
    }

    /// The contact to take at the pose where a round begins: the floor that lifts the motion the
    /// most, and so clears every other floor at that pose, or else the first in source order.
    pub(super) fn touching(&self, position: Vector3, motion: Vector3) -> Option<Hit> {
        let mover = self.shape(position);
        let tolerance = SweepGap::Tolerance.units();
        let lift = |normal: Vector3| {
            if self.settings.classify(normal) == Surface::Floor {
                -motion.dot(normal) / self.settings.up.dot(normal).max(tolerance)
            } else {
                Number::ZERO
            }
        };
        let mut first: Option<(Number, Hit)> = None;
        self.near(position, tolerance, |target, shape, pair| {
            let lift = lift(pair.normal).max(Number::ZERO);
            if first.is_some_and(|(most, hit)| order((-most, hit.target), (-lift, target)).is_lt())
            {
                return;
            }
            if pair.depth > Number::ZERO {
                // A probe along the surface can come out deeper by rounding alone.
                if !inward(motion, pair.normal) {
                    return;
                }
                let probe = motion * (tolerance / motion.length()).min(Number::ONE);
                if self.test(mover.translated(probe), shape).depth <= pair.depth {
                    return;
                }
            } else if !inward(motion, pair.normal)
                || (pair.gap > SweepGap::HalfTolerance.units()
                    && self.cast_pair(mover, motion, shape).is_none())
            {
                return;
            }
            let sweep = SweepHit {
                fraction: Number::ZERO,
                normal: pair.normal,
                point: pair.surface(mover, shape),
                depth: if pair.depth > tolerance {
                    pair.depth
                } else {
                    Number::ZERO
                },
            };
            let hit = Hit {
                target,
                struck: shape,
                sweep,
            };
            first = Some((lift, hit));
        });
        first.map(|(_, hit)| hit)
    }

    /// Earliest approaching hit of a full leg, in source order on a tie.
    pub(super) fn cast(
        &self,
        position: Vector3,
        motion: Vector3,
        omit: Option<MoveTarget>,
    ) -> Option<Hit> {
        let mover = self.shape(position);
        let bounds = Bounds::shape(mover).union(Bounds::shape(mover.translated(motion)));
        let mut first: Option<Hit> = None;
        self.visit(bounds, |target, shape| {
            if Some(target) == omit {
                return;
            }
            if let Some(hit) = self.cast_pair(mover, motion, shape)
                && (hit.fraction > Number::ZERO
                    || (hit.depth == Number::ZERO && inward(motion, hit.normal)))
                && first.is_none_or(|best| {
                    order((hit.fraction, target), (best.sweep.fraction, best.target)).is_lt()
                })
            {
                first = Some(Hit {
                    target,
                    struck: shape,
                    sweep: hit,
                });
            }
        });
        first
    }

    /// Clamp a trial segment to the domain before passing it to the pair cast.
    pub(super) fn domain_motion(&self, position: Vector3, mut motion: Vector3) -> Vector3 {
        let mover = self.shape(position);
        if mover.validate_motion_end(motion).is_ok() {
            return motion;
        }
        let mut low = Number::ZERO;
        let mut high = Number::ONE;
        for _ in 0..24 {
            let middle = (low + high) / n(2);
            if mover.validate_motion_end(motion * middle).is_ok() {
                low = middle;
            } else {
                high = middle;
            }
        }
        motion = motion * low;
        motion
    }

    /// Keep each end clear of new shapes and no deeper in an initial overlap.
    pub(super) fn safe_end(&self, start: Vector3, motion: Vector3) -> Vector3 {
        let before = self.shape(start);
        let rounding = SweepGap::Tolerance.units() / n(1 << 10);
        let mut motion = motion;
        for _ in 0..12 {
            let end = start + motion;
            let after = self.shape(end);
            let mut clear = before.validate_motion_end(motion).is_ok() && after.validate().is_ok();
            self.visit(Bounds::shape(after), |_, shape| {
                if clear && let Some(after) = self.test_near(after, shape, Number::ZERO) {
                    let before = self.test(before, shape);
                    clear = before.gap == Number::ZERO && after.depth <= before.depth + rounding;
                }
            });
            if clear {
                return end;
            }
            motion = motion / n(2);
        }
        start
    }

    /// Widen the gap to what a mover brushes along before it travels. The rim of a step too high
    /// for the foot at `from` moves it back and never up, or each tick against it would climb.
    pub(super) fn set_out(
        &self,
        position: Vector3,
        motion: Vector3,
        from: Option<Vector3>,
    ) -> Vector3 {
        let mut position = position;
        // Requery after each change of pose, and skip the planes already tried.
        let mut tried = [None; 3];
        for slot in 0..tried.len() {
            let mut next = None;
            self.near(position, ride(), |target, shape, pair| {
                if pair.depth <= SweepGap::Tolerance.units()
                    && pair.gap < ride()
                    && !inward(-motion, pair.normal)
                    && !tried.contains(&Some(target))
                    && next.is_none_or(|(gap, id, _)| {
                        order((pair.gap - pair.depth, target), (gap, id)).is_lt()
                    })
                {
                    let point = || pair.surface(self.shape(position), shape);
                    let back = from
                        .filter(|&from| self.too_high(from, pair.normal, point))
                        .and_then(|_| self.settings.horizontal(pair.normal).unit());
                    let normal = back.unwrap_or(pair.normal);
                    next = Some((pair.gap - pair.depth, target, normal));
                }
            });
            let Some((gap, target, normal)) = next else {
                break;
            };
            tried[slot] = Some(target);
            let offset = self.domain_motion(position, normal * (ride() - gap));
            let fraction = self
                .cast(position, offset, Some(target))
                .map_or(Number::ONE, |hit| hit.sweep.fraction);
            position = self.safe_end(position, offset * fraction);
        }
        position
    }

    /// Raise a mover until it rides on the floor under it. A deck that has risen into a foot
    /// carries it so, as does ground the mover was put down in. A foot deeper than a stair stays.
    pub(super) fn stand(&self, position: Vector3) -> Vector3 {
        let mover = self.shape(position);
        let up = self.settings.up;
        let (mut floor, mut rim) = (Number::ZERO, Number::ZERO);
        let mut on_floor = false;
        self.near(position, ride(), |_, shape, pair| {
            let point = || pair.surface(mover, shape);
            let short = (ride() + pair.depth - pair.gap) / up.dot(pair.normal).abs().max(ride());
            if self.settings.classify(pair.normal) == Surface::Floor {
                if !self.ledge(position, pair.normal, point) {
                    on_floor = true;
                    floor = floor.max(short);
                }
            } else if pair.depth > Number::ZERO
                && self.support(position, shape, pair.normal, point) == Surface::Floor
            {
                rim = rim.max(short);
            }
        });
        let rise = if on_floor { floor } else { rim };
        // Rounding alone leaves a rider a hair under the ride, which is no reason to move it.
        if rise <= ride() / n(16) || rise > self.step_limit() + ride() {
            return position;
        }
        let motion = self.domain_motion(position, up * rise);
        let fraction = self
            .cast(position, motion, None)
            .map_or(Number::ONE, |hit| hit.sweep.fraction);
        let end = self.safe_end(position, motion * fraction);
        if end == position + motion {
            return end;
        }
        self.among_colliders(position, motion).unwrap_or(end)
    }

    /// Where a floor lifts a mover to when nothing but colliders of the indexes is in the way. One
    /// that stands on the mover's head is lifted in turn by its own move, as this one is, so it
    /// holds nobody down until the two are a stair deep in each other.
    fn among_colliders(&self, position: Vector3, motion: Vector3) -> Option<Vector3> {
        let start = self.shape(position);
        let end = position + motion;
        let there = self.shape(end);
        if there.validate().is_err() {
            return None;
        }
        let rounding = SweepGap::Tolerance.units() / n(1 << 10);
        let mut free = true;
        let bounds = Bounds::shape(start).union(Bounds::shape(there));
        self.visit(bounds, |target, shape| {
            if !free {
                return;
            }
            let deep = self
                .test_near(there, shape, Number::ZERO)
                .map_or(Number::ZERO, |pair| pair.depth);
            free = match target {
                MoveTarget::Indexed { .. } => deep <= self.step_limit(),
                MoveTarget::Fixed(_) => {
                    self.cast_pair(start, motion, shape).is_none()
                        && (deep == Number::ZERO
                            || deep <= self.test(start, shape).depth + rounding)
                }
            };
        });
        free.then_some(end)
    }
}

pub(super) fn inward(motion: Vector3, normal: Vector3) -> bool {
    motion.dot(normal) < -motion.max_component() / n(1 << 18)
}
