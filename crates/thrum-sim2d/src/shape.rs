use crate::{Circle, valid};
use thrum_core::profile::{Number as N, Vector};

/// Read-only query geometry. Touching counts as intersection.
#[derive(Clone, Copy, Debug)]
pub enum Shape {
    /// A circle, including a point when radius is zero.
    Circle {
        /// Centre.
        centre: Vector,
        /// Nonnegative radius.
        radius: N,
    },
    /// Axis-aligned closed bounds, including a line or point.
    Box {
        /// Lower corner.
        minimum: Vector,
        /// Upper corner.
        maximum: Vector,
    },
    /// A circle swept along a closed segment.
    Capsule {
        /// Segment start.
        start: Vector,
        /// Segment end.
        end: Vector,
        /// Nonnegative swept radius.
        radius: N,
    },
}

fn point_valid(point: Vector) -> bool {
    valid(point.x) && valid(point.y)
}
fn squared(a: Vector, b: Vector) -> N {
    let x = a.x - b.x;
    let y = a.y - b.y;
    x * x + y * y
}

fn tiny_scale() -> N {
    N::ONE / N::from_i32(1 << 30) / N::from_i32(1 << 30)
}

fn within(a: Vector, b: Vector, radius: N) -> bool {
    if radius >= tiny_scale() {
        return squared(a, b) <= radius * radius;
    }
    // Preserve the normal-scale profile arithmetic used by retained games.
    // Below 2^-60, normalize before squaring so distinct points and tiny
    // diagonals cannot become intersections through squared-distance underflow.
    let x = a.x - b.x;
    let y = a.y - b.y;
    let scale = x.abs().max(y.abs()).max(radius);
    if scale == N::ZERO {
        return true;
    }
    let x = x / scale;
    let y = y / scale;
    let radius = radius / scale;
    x * x + y * y <= radius * radius
}

#[inline]
pub(super) fn circle_intersects(centre: Vector, radius: N, circle: &Circle) -> bool {
    within(centre, circle.centre, radius + circle.radius)
}

impl Shape {
    pub(super) fn valid(self) -> bool {
        match self {
            Self::Circle { centre, radius } => {
                point_valid(centre) && valid(radius) && radius >= N::ZERO
            }
            Self::Box { minimum, maximum } => {
                point_valid(minimum)
                    && point_valid(maximum)
                    && minimum.x <= maximum.x
                    && minimum.y <= maximum.y
            }
            Self::Capsule { start, end, radius } => {
                point_valid(start) && point_valid(end) && valid(radius) && radius >= N::ZERO
            }
        }
    }

    pub(super) fn bounds(self) -> (Vector, Vector) {
        match self {
            Self::Circle { centre, radius } => (
                Vector {
                    x: centre.x - radius,
                    y: centre.y - radius,
                },
                Vector {
                    x: centre.x + radius,
                    y: centre.y + radius,
                },
            ),
            Self::Box { minimum, maximum } => (minimum, maximum),
            Self::Capsule { start, end, radius } => (
                Vector {
                    x: start.x.min(end.x) - radius,
                    y: start.y.min(end.y) - radius,
                },
                Vector {
                    x: start.x.max(end.x) + radius,
                    y: start.y.max(end.y) + radius,
                },
            ),
        }
    }

    /// Exact profile predicate, shared with brute-force search. Callers must
    /// supply validated domain values (the index validates before calling).
    pub fn intersects(self, circle: &Circle) -> bool {
        match self {
            Self::Circle { centre, radius } => circle_intersects(centre, radius, circle),
            Self::Box { minimum, maximum } => {
                let closest = Vector {
                    x: circle.centre.x.clamp(minimum.x, maximum.x),
                    y: circle.centre.y.clamp(minimum.y, maximum.y),
                };
                within(closest, circle.centre, circle.radius)
            }
            Self::Capsule { start, end, radius } => {
                let dx = end.x - start.x;
                let dy = end.y - start.y;
                let length = dx * dx + dy * dy;
                let scale = dx.abs().max(dy.abs());
                let t = if scale == N::ZERO {
                    N::ZERO
                } else if scale < tiny_scale() {
                    let x = dx / scale;
                    let y = dy / scale;
                    (((circle.centre.x - start.x) * x + (circle.centre.y - start.y) * y)
                        / scale
                        / (x * x + y * y))
                        .clamp(N::ZERO, N::ONE)
                } else {
                    (((circle.centre.x - start.x) * dx + (circle.centre.y - start.y) * dy) / length)
                        .clamp(N::ZERO, N::ONE)
                };
                let closest = Vector {
                    x: start.x + dx * t,
                    y: start.y + dy * t,
                };
                let sum = radius + circle.radius;
                within(closest, circle.centre, sum)
            }
        }
    }
}

impl Shape {
    /// Test exact overlap between two validated closed shapes.
    pub fn intersects_shape(self, other: Self) -> bool {
        match (self, other) {
            (Self::Circle { centre, radius }, shape) | (shape, Self::Circle { centre, radius }) => {
                shape.intersects(&Circle {
                    slot: 0,
                    centre,
                    radius,
                })
            }
            (
                Self::Box {
                    minimum: a,
                    maximum: b,
                },
                Self::Box {
                    minimum: c,
                    maximum: d,
                },
            ) => a.x <= d.x && c.x <= b.x && a.y <= d.y && c.y <= b.y,
            (Self::Capsule { start, end, radius }, Self::Box { minimum, maximum })
            | (Self::Box { minimum, maximum }, Self::Capsule { start, end, radius }) => {
                let vertices = corners(minimum, maximum);
                let inside = |point: Vector| {
                    point.x >= minimum.x
                        && point.x <= maximum.x
                        && point.y >= minimum.y
                        && point.y <= maximum.y
                };
                inside(start)
                    || inside(end)
                    || edges(vertices).any(|(a, b)| segments_overlap(start, end, a, b, radius))
            }
            (
                Self::Capsule {
                    start: a,
                    end: b,
                    radius: r,
                },
                Self::Capsule {
                    start: c,
                    end: d,
                    radius: s,
                },
            ) => segments_overlap(a, b, c, d, r + s),
        }
    }
}

pub(super) fn corners(minimum: Vector, maximum: Vector) -> [Vector; 4] {
    [
        minimum,
        Vector {
            x: maximum.x,
            y: minimum.y,
        },
        maximum,
        Vector {
            x: minimum.x,
            y: maximum.y,
        },
    ]
}

pub(super) fn edges(vertices: [Vector; 4]) -> impl Iterator<Item = (Vector, Vector)> {
    (0..4).map(move |index| (vertices[index], vertices[(index + 1) % 4]))
}

fn segments_overlap(a: Vector, b: Vector, c: Vector, d: Vector, radius: N) -> bool {
    let straddles = |a: Vector, b: Vector, c: Vector, d: Vector| {
        let side = |point: Vector| (b.x - a.x) * (point.y - a.y) - (b.y - a.y) * (point.x - a.x);
        let c = side(c);
        let d = side(d);
        (c < N::ZERO && d > N::ZERO) || (d < N::ZERO && c > N::ZERO)
    };
    if straddles(a, b, c, d) && straddles(c, d, a, b) {
        return true;
    }
    let capsule = |start, end| Shape::Capsule { start, end, radius };
    for (shape, point) in [
        (capsule(a, b), c),
        (capsule(a, b), d),
        (capsule(c, d), a),
        (capsule(c, d), b),
    ] {
        if shape.intersects(&Circle {
            slot: 0,
            centre: point,
            radius: N::ZERO,
        }) {
            return true;
        }
    }
    false
}
