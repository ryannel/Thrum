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

    /// The class of a surface as support. A contact too steep to walk on is still a floor on the
    /// rim of a walkable face no higher above the mover's foot than a stair.
    pub(super) fn support(
        &self,
        position: Vector3,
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
        let mover = self.shape(position);
        let rise = (point - mover.reference()).dot(settings.up) + mover.foot(settings.up);
        let on_rim = |face: Vector3| self.settings.classify(face) == Surface::Floor;
        if rise <= settings.step_height && struck.rim_faces(point).into_iter().flatten().any(on_rim)
        {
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

    /// Contacts taken at the pose where a round begins.
    pub(super) fn touching(&self, position: Vector3, motion: Vector3) -> Option<Hit> {
        let mover = self.shape(position);
        let tolerance = SweepGap::Tolerance.units();
        let mut first: Option<Hit> = None;
        self.near(position, tolerance, |target, shape, pair| {
            if first.is_some_and(|hit| hit.target < target) {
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
            first = Some(Hit {
                target,
                struck: shape,
                sweep: SweepHit {
                    fraction: Number::ZERO,
                    normal: pair.normal,
                    point: pair.surface(mover, shape),
                    depth: if pair.depth > tolerance {
                        pair.depth
                    } else {
                        Number::ZERO
                    },
                },
            });
        });
        first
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

    pub(super) fn set_out(&self, position: Vector3, motion: Vector3) -> Vector3 {
        let mut position = position;
        // Requery after each change of pose, and skip the planes already tried.
        let mut tried = [None; 3];
        for slot in 0..tried.len() {
            let mut next = None;
            self.near(position, ride(), |target, _, pair| {
                if pair.depth <= SweepGap::Tolerance.units()
                    && pair.gap < ride()
                    && !inward(-motion, pair.normal)
                    && !tried.contains(&Some(target))
                    && next.is_none_or(|(gap, id, _)| {
                        order((pair.gap - pair.depth, target), (gap, id)).is_lt()
                    })
                {
                    next = Some((pair.gap - pair.depth, target, pair.normal));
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
}

pub(super) fn inward(motion: Vector3, normal: Vector3) -> bool {
    motion.dot(normal) < -motion.max_component() / n(1 << 18)
}
