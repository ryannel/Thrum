use thrum_core::profile::Number;

use crate::{
    Shape, SweepGap, Vector3,
    hull::box_axes,
    pair::pair,
    predicates::{dot_sum, dot_sum_parts, product_difference},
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

pub(super) fn cast(
    start: Vector3,
    motion: Vector3,
    center: Vector3,
    half_edges: [Vector3; 3],
) -> Option<RayHit> {
    let offsets = [center, -start];
    let mut lower: Option<Entry> = None;
    let mut upper: Option<Time> = None;
    for axis in box_axes(half_edges) {
        let along = axis.scaled_direction();
        let near = dot_sum_parts(along, [offsets[0], offsets[1], -axis.edge]);
        let far = dot_sum_parts(along, [offsets[0], offsets[1], axis.edge]);
        let speed = dot_sum_parts(along, [motion]);
        if speed[0] == Number::ZERO {
            if near[0] > Number::ZERO || far[0] < Number::ZERO {
                return None;
            }
            continue;
        }

        let (entry, exit, rate, along, edge, normal) = if speed[0] > Number::ZERO {
            (near, far, speed, along, -axis.edge, -axis.direction)
        } else {
            (
                far.map(|part| -part),
                near.map(|part| -part),
                speed.map(|part| -part),
                -along,
                axis.edge,
                axis.direction,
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
        let point = Shape::Sphere {
            center: start,
            radius: Number::ZERO,
        };
        let shape = Shape::Cuboid { center, half_edges };
        let contact = pair(point, shape);
        return Some(RayHit {
            fraction: Number::ZERO,
            point: start,
            normal: contact.normal,
            depth: contact.depth,
        });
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
