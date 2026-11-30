//! Extract the exterior from the recipe's indexed solid runs. The run
//! index stays authoritative for cell overlaps and initial penetration.
use std::cmp::Ordering;

use thrum_sim2d::{FixedCollision, QueryError, Shape};

use crate::{Num, Vec2, space::planar, vec2};

use super::{Built, rect_of};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Direction {
    Up,
    Right,
    Down,
    Left,
}

impl Direction {
    const ALL: [Self; 4] = [Self::Up, Self::Right, Self::Down, Self::Left];

    pub(super) fn normal(self) -> Vec2 {
        match self {
            Self::Up => vec2(0, 1),
            Self::Right => vec2(1, 0),
            Self::Down => vec2(0, -1),
            Self::Left => vec2(-1, 0),
        }
    }

    fn axes(self, point: Vec2) -> (Num, Num) {
        match self {
            Self::Up | Self::Down => (point.y, point.x),
            Self::Right | Self::Left => (point.x, point.y),
        }
    }

    fn coordinates(self, plane: Num, along: Num) -> Vec2 {
        match self {
            Self::Up | Self::Down => vec2(along, plane),
            Self::Right | Self::Left => vec2(plane, along),
        }
    }

    fn positive(self) -> bool {
        matches!(self, Self::Up | Self::Right)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Face {
    pub(super) direction: Direction,
    plane: Num,
    low: Num,
    high: Num,
}

impl Face {
    pub(super) fn top(low: Num, high: Num, plane: Num) -> Self {
        Self {
            direction: Direction::Up,
            plane,
            low,
            high,
        }
    }

    pub(super) fn ends(self) -> (Vec2, Vec2) {
        (
            self.direction.coordinates(self.plane, self.low),
            self.direction.coordinates(self.plane, self.high),
        )
    }

    pub(super) fn glances_at_end(self, half: Vec2, at: Vec2, step: Vec2) -> bool {
        let (_, extend) = self.direction.axes(half);
        let (_, along) = self.direction.axes(at);
        let (_, travel) = self.direction.axes(step);
        (along <= self.low - extend && travel <= 0) || (along >= self.high + extend && travel >= 0)
    }
}

#[derive(Clone, Copy)]
pub(super) enum Feature {
    Fixed,
    Face(Face),
    Corner { point: Vec2, outward: Vec2 },
}

impl Feature {
    fn bounds(self, fixed: Shape) -> Shape {
        match self {
            Self::Fixed => fixed,
            Self::Face(face) => {
                let (start, end) = face.ends();
                Shape::Capsule {
                    start: planar(start),
                    end: planar(end),
                    radius: Num::ZERO.0,
                }
            }
            Self::Corner { point, .. } => Shape::Circle {
                centre: planar(point),
                radius: Num::ZERO.0,
            },
        }
    }
}

#[derive(Default)]
pub(in crate::level) struct Boundary {
    pub(super) index: FixedCollision,
    pub(super) features: Vec<(usize, Feature)>,
}

fn number_order(a: Num, b: Num) -> Ordering {
    a.partial_cmp(&b).expect("validated collision bounds")
}

impl Boundary {
    pub(in crate::level) fn compile(built: &Built) -> Result<Self, QueryError> {
        let mut faces = Vec::<(usize, Face)>::new();
        let mut covered = Vec::new();

        for (source, fixed) in built.solids.iter().enumerate() {
            if !fixed.is_solid_tile() {
                continue;
            }
            let rect = rect_of(fixed.shape);
            if rect.min.x == rect.max.x || rect.min.y == rect.max.y {
                continue;
            }
            for direction in Direction::ALL {
                let (axis_min, low) = direction.axes(rect.min);
                let (axis_max, high) = direction.axes(rect.max);
                let plane = if direction.positive() {
                    axis_max
                } else {
                    axis_min
                };
                let face = Face {
                    direction,
                    plane,
                    low,
                    high,
                };
                let (start, end) = face.ends();
                covered.clear();
                built.index.visit(planar(start), planar(end), |index| {
                    let other = built.solids[index];
                    if other.layer != fixed.layer || !other.is_solid_tile() {
                        return;
                    }
                    let rect = rect_of(other.shape);
                    let (min, from) = direction.axes(rect.min);
                    let (max, to) = direction.axes(rect.max);
                    let masks = if direction.positive() {
                        min <= plane && plane < max
                    } else {
                        min < plane && plane <= max
                    };
                    let from = from.max(low);
                    let to = to.min(high);
                    if masks && from < to {
                        covered.push((from, to));
                    }
                });
                covered.sort_unstable_by(|&(a, _), &(b, _)| number_order(a, b));
                let mut low = face.low;
                for &(from, to) in &covered {
                    if from > low {
                        faces.push((
                            source,
                            Face {
                                low,
                                high: from,
                                ..face
                            },
                        ));
                    }
                    low = low.max(to);
                }
                if low < face.high {
                    faces.push((source, Face { low, ..face }));
                }
            }
        }

        let layer = |source: usize| built.solids[source].layer;
        faces.sort_unstable_by(|&(a, f), &(b, g)| {
            layer(a)
                .cmp(&layer(b))
                .then(f.direction.cmp(&g.direction))
                .then(number_order(f.plane, g.plane))
                .then(number_order(f.low, g.low))
                .then(a.cmp(&b))
        });
        let mut joined = Vec::<(usize, Face)>::new();
        for (source, face) in faces {
            if let Some((index, prior)) = joined.last_mut()
                && layer(*index) == layer(source)
                && prior.direction == face.direction
                && prior.plane == face.plane
                && face.low <= prior.high
            {
                prior.high = prior.high.max(face.high);
                *index = (*index).min(source);
            } else {
                joined.push((source, face));
            }
        }

        // A convex vertex has two spans extending into the solid quadrant.
        // Concave junctions are resolved by the adjacent faces and the run union.
        let mut ends = Vec::with_capacity(joined.len() * 2);
        for &(source, face) in &joined {
            let (low, high) = face.ends();
            let normal = face.direction.normal();
            let along = face.direction.coordinates(Num::ZERO, Num::ONE);
            ends.extend([(source, low, normal, along), (source, high, normal, -along)]);
        }
        ends.sort_unstable_by(|&(a, p, _, _), &(b, q, _, _)| {
            layer(a)
                .cmp(&layer(b))
                .then(number_order(p.x, q.x))
                .then(number_order(p.y, q.y))
        });
        let mut features: Vec<_> = joined
            .into_iter()
            .map(|(source, face)| (source, Feature::Face(face)))
            .collect();
        for at in ends.chunk_by(|a, b| layer(a.0) == layer(b.0) && a.1 == b.1) {
            for (i, &(source, point, normal, along)) in at.iter().enumerate() {
                for &(other, _, side, sideways) in &at[i + 1..] {
                    if along == -side && sideways == -normal {
                        features.push((
                            source.min(other),
                            Feature::Corner {
                                point,
                                outward: normal + side,
                            },
                        ));
                    }
                }
            }
        }
        features.extend(
            built
                .solids
                .iter()
                .enumerate()
                .filter_map(|(source, fixed)| {
                    (!fixed.is_solid_tile()).then_some((source, Feature::Fixed))
                }),
        );
        let index = FixedCollision::new(
            features
                .iter()
                .map(|&(source, feature)| feature.bounds(built.solids[source].shape)),
        )?;
        Ok(Self { index, features })
    }
}
