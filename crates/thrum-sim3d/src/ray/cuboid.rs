use thrum_core::profile::Number;

use crate::{
    Shape, SweepGap, Vector3,
    pair::pair,
    predicates::{conditioned, cross, determinant_sum},
};

use super::RayHit;

#[derive(Clone, Copy)]
struct Crossing {
    face: usize,
    offset: Vector3,
    distance: Number,
    rate: Number,
    facing: Number,
}

struct Slabs {
    basis: [Vector3; 3],
    line: Vector3,
    origin: [Vector3; 2],
    orientation: Number,
}

impl Slabs {
    fn project<const N: usize>(&self, face: usize, terms: [Vector3; N]) -> Number {
        det(
            self.basis[(face + 1) % 3],
            self.basis[(face + 2) % 3],
            terms,
        )
    }

    fn after(&self, first: Crossing, second: Crossing) -> bool {
        // Cross-multiplying the two times reduces to an orientation test
        // around the common edge. Evaluate it at a point on both planes,
        // keeping each offset separate so a coincident crossing stays zero.
        let next = (first.face + 1) % 3;
        let (edge, order) = if next == second.face {
            (self.basis[(next + 1) % 3], Number::ONE)
        } else {
            (self.basis[next], -Number::ONE)
        };
        det(
            self.line,
            edge,
            [self.origin[0], self.origin[1], first.offset, second.offset],
        ) * self.orientation
            * first.facing
            * second.facing
            * order
            > Number::ZERO
    }
}

fn det<const N: usize>(a: Vector3, b: Vector3, terms: [Vector3; N]) -> Number {
    determinant_sum([a, Vector3::ZERO], [b, Vector3::ZERO], terms)
}

pub(super) fn cast(
    start: Vector3,
    motion: Vector3,
    center: Vector3,
    half_edges: [Vector3; 3],
) -> Option<RayHit> {
    if half_edges.contains(&Vector3::ZERO) {
        let mut edges = half_edges.into_iter().filter(|edge| *edge != Vector3::ZERO);
        let a = edges.next().expect("flat cuboid has two half-edges");
        let b = edges.next().expect("flat cuboid has two half-edges");
        return cast_flat(start, motion, center, [a, b], half_edges);
    }
    clip(start, motion, center, half_edges, half_edges, 3)
}

fn cast_flat(
    start: Vector3,
    motion: Vector3,
    center: Vector3,
    [a, b]: [Vector3; 2],
    half_edges: [Vector3; 3],
) -> Option<RayHit> {
    let [u, v, line] = [a, b, motion].map(conditioned);
    let plane = |m| det(u, v, m);
    let toward_plane = plane([center, -start, Vector3::ZERO]);
    let speed = plane([line, Vector3::ZERO, Vector3::ZERO]);
    let normal = cross(u, v);
    if speed == Number::ZERO {
        if toward_plane != Number::ZERO {
            return None;
        }
        // Within the plane, the dominant projection preserves the two
        // edge coordinates. Crossing with a world axis only permutes and
        // negates components, so the slab bounds retain their exact edges.
        let axis = super::dominant_axis(normal);
        return clip(start, motion, center, half_edges, [a, b, axis], 2);
    }

    // Each side determinant tests the plane intersection against an
    // original edge without constructing rounded corners or a hit point.
    let sign = if speed > Number::ZERO {
        Number::ONE
    } else {
        -Number::ONE
    };
    if toward_plane * sign < Number::ZERO {
        return None;
    }
    for (first, second, extent) in [(v, line, a), (line, u, b)] {
        let side = |edge| det(first, second, [center, -start, edge]);
        if side(-extent) * sign > Number::ZERO || side(extent) * sign < Number::ZERO {
            return None;
        }
    }
    if toward_plane == Number::ZERO {
        return Some(initial_hit(start, center, half_edges));
    }
    let remaining = plane([center, -start, -motion]) * sign;
    let fraction = if remaining >= Number::ZERO {
        if remaining > SweepGap::Tolerance.units() * (speed.abs() / line.length()) {
            return None;
        }
        Number::ONE
    } else {
        let motion_scale = motion.max_component() / line.max_component();
        (toward_plane / (speed * motion_scale)).min(Number::ONE)
    };
    Some(RayHit {
        fraction,
        point: start + motion * fraction,
        normal: normal.unit()? * -sign,
        depth: Number::ZERO,
    })
}

fn clip(
    start: Vector3,
    motion: Vector3,
    center: Vector3,
    half_edges: [Vector3; 3],
    edges: [Vector3; 3],
    count: usize,
) -> Option<RayHit> {
    let basis = edges.map(conditioned);
    let line = conditioned(motion);
    let orientation = sign(det(basis[0], basis[1], [basis[2]]));
    let slabs = Slabs {
        basis,
        line,
        origin: [center, -start],
        orientation,
    };

    let mut lower: Option<Crossing> = None;
    let mut upper: Option<Crossing> = None;
    for (face, edge) in edges.into_iter().take(count).enumerate() {
        // The other two edges span this face. Using their cross product
        // as its normal preserves the corners of an admitted, scaled box.
        let speed = slabs.project(face, [line]);
        let facing = sign(speed);
        let entry_offset = edge * (-orientation * facing);
        let entry = slabs.project(face, [center, -start, entry_offset]) * facing;
        let exit = slabs.project(face, [center, -start, -entry_offset]) * facing;
        if speed == Number::ZERO {
            if entry > Number::ZERO || exit < Number::ZERO {
                return None;
            }
            continue;
        }
        if exit < Number::ZERO {
            return None;
        }

        let time = Crossing {
            face,
            offset: entry_offset,
            distance: entry,
            rate: speed.abs(),
            facing,
        };
        let exit = Crossing {
            offset: -entry_offset,
            distance: exit,
            ..time
        };
        if upper.is_none_or(|prior| slabs.after(prior, exit)) {
            upper = Some(exit);
        }
        if entry > Number::ZERO && lower.is_none_or(|prior| slabs.after(time, prior)) {
            lower = Some(time);
        }
        if let (Some(near), Some(far)) = (lower, upper)
            && near.face != far.face
            && slabs.after(near, far)
        {
            return None;
        }
    }

    let Some(entry) = lower else {
        return Some(initial_hit(start, center, half_edges));
    };
    let remaining =
        slabs.project(entry.face, [center, -start, -motion, entry.offset]) * entry.facing;
    let fraction = if remaining >= Number::ZERO {
        let allowance = SweepGap::Tolerance.units() * (entry.rate / line.length());
        if remaining > allowance {
            return None;
        }
        Number::ONE
    } else {
        let motion_scale = motion.max_component() / line.max_component();
        (entry.distance / (entry.rate * motion_scale)).min(Number::ONE)
    };
    let normal = if count == 2 {
        // The auxiliary axis is only for clipping in the plane. The
        // returned normal must be perpendicular to the actual side.
        let plane = cross(basis[0], basis[1]);
        if entry.face == 0 {
            basis[1].cross(plane)
        } else {
            plane.cross(basis[0])
        }
    } else {
        let normal = cross(basis[(entry.face + 1) % 3], basis[(entry.face + 2) % 3]) * orientation;
        let edge = edges[entry.face];
        // Preserve the stored sign of a zero component of an aligned edge.
        let component = |normal, edge| {
            if normal == Number::ZERO && edge == Number::ZERO {
                edge
            } else {
                normal
            }
        };
        Vector3::new(
            component(normal.x, edge.x),
            component(normal.y, edge.y),
            component(normal.z, edge.z),
        )
    }
    .unit()?;
    let normal = if entry.facing == orientation {
        -normal
    } else {
        normal
    };
    Some(RayHit {
        fraction,
        point: start + motion * fraction,
        normal,
        depth: Number::ZERO,
    })
}

fn sign(value: Number) -> Number {
    if value < Number::ZERO {
        -Number::ONE
    } else {
        Number::ONE
    }
}

fn initial_hit(start: Vector3, center: Vector3, half_edges: [Vector3; 3]) -> RayHit {
    let point = Shape::Sphere {
        center: start,
        radius: Number::ZERO,
    };
    let shape = Shape::Cuboid { center, half_edges };
    let contact = pair(point, shape);
    RayHit {
        fraction: Number::ZERO,
        point: start,
        normal: contact.normal,
        depth: contact.depth,
    }
}
