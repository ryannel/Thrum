use thrum_core::profile::Number;

use crate::{
    Shape, SweepGap, Vector3,
    hull::box_axes,
    pair::pair,
    predicates::{conditioned, cross, determinant_sum, dot_sum, dot_sum_parts, product_difference},
};

use super::RayHit;

#[derive(Clone, Copy)]
struct Time {
    distance: [Number; 2],
    rate: [Number; 2],
}

impl Time {
    fn after(self, other: Self) -> bool {
        product_difference(self.distance, other.rate, other.distance, self.rate) > Number::ZERO
    }
}

struct Entry {
    time: Time,
    along: Vector3,
    edge: Vector3,
    normal: Vector3,
}

struct Slab {
    along: Vector3,
    edge: Vector3,
    normal: Vector3,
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
    clip(
        start,
        motion,
        center,
        half_edges,
        box_axes(half_edges).map(|axis| Slab {
            along: axis.scaled_direction(),
            edge: axis.edge,
            normal: axis.direction,
        }),
    )
}

fn cast_flat(
    start: Vector3,
    motion: Vector3,
    center: Vector3,
    [a, b]: [Vector3; 2],
    half_edges: [Vector3; 3],
) -> Option<RayHit> {
    let [u, v, line] = [a, b, motion].map(conditioned);
    let parts = |vector| [vector, Vector3::ZERO];
    let plane = |m| determinant_sum(parts(u), parts(v), m);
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
        return clip(
            start,
            motion,
            center,
            half_edges,
            [
                Slab {
                    along: v.cross(axis),
                    edge: a,
                    normal: v.cross(normal).unit()?,
                },
                Slab {
                    along: axis.cross(u),
                    edge: b,
                    normal: normal.cross(u).unit()?,
                },
            ],
        );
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
        let side = |edge| determinant_sum(parts(first), parts(second), [center, -start, edge]);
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
    slabs: impl IntoIterator<Item = Slab>,
) -> Option<RayHit> {
    let offsets = [center, -start];
    let mut lower: Option<Entry> = None;
    let mut upper: Option<Time> = None;
    for Slab {
        along,
        edge,
        normal,
    } in slabs
    {
        let near = dot_sum_parts(along, [offsets[0], offsets[1], -edge]);
        let far = dot_sum_parts(along, [offsets[0], offsets[1], edge]);
        let speed = dot_sum_parts(along, [motion]);
        if speed[0] == Number::ZERO {
            if near[0] > Number::ZERO || far[0] < Number::ZERO {
                return None;
            }
            continue;
        }

        let (entry, exit, rate, along, edge, normal) = if speed[0] > Number::ZERO {
            (near, far, speed, along, -edge, -normal)
        } else {
            (
                far.map(|part| -part),
                near.map(|part| -part),
                speed.map(|part| -part),
                -along,
                edge,
                normal,
            )
        };
        if exit[0] < Number::ZERO {
            return None;
        }
        let exit = Time {
            distance: exit,
            rate,
        };
        if upper.is_none_or(|prior| prior.after(exit)) {
            upper = Some(exit);
        }
        let time = Time {
            distance: entry,
            rate,
        };
        if entry[0] > Number::ZERO && lower.as_ref().is_none_or(|prior| time.after(prior.time)) {
            lower = Some(Entry {
                time,
                along,
                edge,
                normal,
            });
        }
        // Distinct crossings can round to the same fraction. Compare the
        // projected distances and rates before dividing to detect that gap.
        if let (Some(near), Some(far)) = (&lower, upper)
            && near.time.after(far)
        {
            return None;
        }
    }

    let Some(entry) = lower else {
        return Some(initial_hit(start, center, half_edges));
    };
    let remaining = dot_sum(entry.along, [center, -start, -motion, entry.edge]);
    let fraction = if remaining >= Number::ZERO {
        let allowance = SweepGap::Tolerance.units() * (entry.time.rate[0] / motion.length());
        if remaining > allowance {
            return None;
        }
        Number::ONE
    } else {
        (entry.time.distance[0] / entry.time.rate[0]).min(Number::ONE)
    };
    Some(RayHit {
        fraction,
        point: start + motion * fraction,
        normal: entry.normal,
        depth: Number::ZERO,
    })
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
