use thrum_core::profile::{Number as N, Vector};

use crate::{
    Shape,
    sweep::{add_scaled, length, sub, unit},
};

use super::{Bounds, FixedCollision};

impl FixedCollision {
    /// Find the nearest exterior point of boxes expanded by a common core
    /// half-extent and radius. The supplied shapes select boxes by index, and
    /// `interior` classifies points against their union with the query's tolerance.
    /// `reach` must bound the distance to an exterior point.
    pub fn nearest_rounded_box_exit(
        &self,
        start: Vector,
        reach: N,
        half: Vector,
        radius: N,
        shape: impl Fn(usize) -> Option<Shape>,
        interior: impl Fn(Vector) -> bool,
    ) -> Option<(Vector, usize)> {
        let extent = Vector {
            x: reach + half.x + radius,
            y: reach + half.y + radius,
        };
        let mut boxes = Vec::new();
        self.visit(
            sub(start, extent),
            add_scaled(start, extent, N::ONE),
            |index| {
                if let Some(Shape::Box { minimum, maximum }) = shape(index) {
                    boxes.push((
                        index,
                        Bounds {
                            min: sub(minimum, half),
                            max: add_scaled(maximum, half, N::ONE),
                        },
                    ));
                }
            },
        );
        boxes.sort_unstable_by_key(|&(index, _)| index);

        let mut best: Option<(N, Vector, usize)> = None;
        let mut consider = |point, index| {
            let distance = length(sub(point, start));
            if best.is_none_or(|(old, _, _)| distance < old) && !interior(point) {
                best = Some((distance, point, index));
            }
        };
        for &(index, bounds) in &boxes {
            for feature in features(bounds, radius) {
                feature.closest(start, |point| consider(point, index));
            }
        }
        // A partly occluded feature can be closest at the intersection
        // where it becomes exposed.
        let double_radius = radius * N::from_i32(2);
        for &(index, bounds) in &boxes {
            let grown = bounds.expanded(double_radius);
            let min = sub(grown.min, half);
            let max = add_scaled(grown.max, half, N::ONE);
            self.visit(min, max, |other_index| {
                if other_index >= index {
                    return;
                }
                let Ok(position) =
                    boxes.binary_search_by_key(&other_index, |&(position, _)| position)
                else {
                    return;
                };
                let other = boxes[position].1;
                if !grown.overlaps(other) {
                    return;
                }
                for a in features(bounds, radius) {
                    for b in features(other, radius) {
                        a.intersections(b, |point| consider(point, other_index));
                    }
                }
            });
        }
        best.map(|(_, point, index)| (point, index))
    }
}

#[derive(Clone, Copy)]
enum Feature {
    Face {
        vertical: bool,
        axis: N,
        from: N,
        to: N,
    },
    Arc {
        centre: Vector,
        quadrant: Vector,
        radius: N,
    },
}

fn features(bounds: Bounds, radius: N) -> impl Iterator<Item = Feature> {
    let Bounds { min, max } = bounds;
    [
        Feature::Face {
            vertical: false,
            axis: max.y + radius,
            from: min.x,
            to: max.x,
        },
        Feature::Face {
            vertical: true,
            axis: max.x + radius,
            from: min.y,
            to: max.y,
        },
        Feature::Face {
            vertical: false,
            axis: min.y - radius,
            from: min.x,
            to: max.x,
        },
        Feature::Face {
            vertical: true,
            axis: min.x - radius,
            from: min.y,
            to: max.y,
        },
    ]
    .into_iter()
    .chain(
        [(true, true), (true, false), (false, true), (false, false)]
            .into_iter()
            .filter(move |_| radius > N::ZERO)
            .map(move |(right, up)| Feature::Arc {
                centre: Vector {
                    x: if right { max.x } else { min.x },
                    y: if up { max.y } else { min.y },
                },
                quadrant: Vector {
                    x: if right { N::ONE } else { -N::ONE },
                    y: if up { N::ONE } else { -N::ONE },
                },
                radius,
            }),
    )
}

impl Feature {
    fn closest(self, point: Vector, mut visit: impl FnMut(Vector)) {
        match self {
            Self::Face {
                vertical,
                axis,
                from,
                to,
            } => {
                let coordinate = coordinate(point, !vertical).clamp(from, to);
                for along in [coordinate, from, to] {
                    visit(face_point(vertical, axis, along));
                }
            }
            Self::Arc { centre, radius, .. } => {
                if point != centre {
                    let closest = add_scaled(centre, unit(sub(point, centre)), radius);
                    if self.includes(closest) {
                        visit(closest);
                    }
                }
            }
        }
    }

    fn includes(self, point: Vector) -> bool {
        match self {
            Self::Face {
                vertical, from, to, ..
            } => {
                let along = coordinate(point, !vertical);
                along >= from && along <= to
            }
            Self::Arc {
                centre, quadrant, ..
            } => {
                let offset = sub(point, centre);
                offset.x * quadrant.x >= N::ZERO && offset.y * quadrant.y >= N::ZERO
            }
        }
    }

    fn intersections(self, other: Self, mut visit: impl FnMut(Vector)) {
        let mut admit = |point| {
            if self.includes(point) && other.includes(point) {
                visit(point);
            }
        };
        match (self, other) {
            (
                Self::Face { vertical, axis, .. },
                Self::Face {
                    vertical: other_vertical,
                    axis: other_axis,
                    ..
                },
            ) => {
                if vertical != other_vertical {
                    admit(face_point(vertical, axis, other_axis));
                }
            }
            (Self::Arc { centre, radius, .. }, Self::Face { vertical, axis, .. })
            | (Self::Face { vertical, axis, .. }, Self::Arc { centre, radius, .. }) => {
                let gap = (axis - coordinate(centre, vertical)).abs();
                if gap <= radius {
                    let offset = ((radius - gap) * (radius + gap)).sqrt();
                    let along = coordinate(centre, !vertical);
                    admit(face_point(vertical, axis, along - offset));
                    admit(face_point(vertical, axis, along + offset));
                }
            }
            (Self::Arc { centre, radius, .. }, Self::Arc { centre: other, .. }) => {
                let delta = sub(other, centre);
                let half = length(delta) / N::from_i32(2);
                if half > N::ZERO && half <= radius {
                    let middle = add_scaled(centre, delta, N::literal(0.5));
                    let distance = ((radius - half) * (radius + half)).sqrt();
                    let sideways = unit(Vector {
                        x: -delta.y,
                        y: delta.x,
                    });
                    admit(add_scaled(middle, sideways, -distance));
                    admit(add_scaled(middle, sideways, distance));
                }
            }
        }
    }
}

fn coordinate(point: Vector, x: bool) -> N {
    if x { point.x } else { point.y }
}

fn face_point(vertical: bool, axis: N, along: N) -> Vector {
    if vertical {
        Vector { x: axis, y: along }
    } else {
        Vector { x: along, y: axis }
    }
}
