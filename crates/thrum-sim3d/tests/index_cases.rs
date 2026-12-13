use thrum_core::profile::{Number, folded_random_u64};
use thrum_sim3d::{Collider, DOMAIN_BOUND, Shape, Vector3};

use crate::cases::{ratio, sphere, v};

const SEED: u64 = 0x6c6f_6c6c_6964_6572;
pub(crate) const CORNER: i32 = DOMAIN_BOUND - 56;
pub(crate) const HALF: Number = Number::literal(0.5);

#[derive(Clone, Copy)]
pub(crate) enum Crowd {
    Spread,
    Packed,
    Coincident,
    Mixed,
    ThreeDeep,
}

impl Crowd {
    pub(crate) fn colliders(self, count: u32, offset: Vector3) -> Vec<Collider> {
        (0..count)
            .map(|slot| Collider {
                slot,
                shape: self.shape(slot).translated(offset),
            })
            .collect()
    }

    fn shape(self, slot: u32) -> Shape {
        let mut draws = Draws { slot, stream: 0 };
        let cell = v(axis(slot % 10), axis(slot / 10 % 10), axis(slot / 100)) - v(5, 5, 2);
        let center = match self {
            Self::Spread => cell * n(5) + draws.offset(1),
            Self::Packed => cell + draws.offset(1) * HALF,
            Self::Coincident => Vector3::ZERO,
            Self::Mixed => draws.offset(10),
            Self::ThreeDeep => {
                v(
                    axis(slot / 3 % 100) - 50,
                    axis(slot / 300) - 16,
                    axis(slot % 3) - 1,
                ) * n(2)
                    + draws.offset(1) * ratio(1, 8)
            }
        };
        let extent = match self {
            Self::Mixed if slot == 0 => return sphere(draws.offset(1), n(40)),
            Self::Mixed if slot == 1 => Number::ZERO,
            Self::Mixed => ratio(draws.below(17), 4),
            Self::Packed | Self::ThreeDeep => ratio(draws.below(3) + 4, 4),
            _ => ratio(draws.below(4) + 2, 4),
        };
        let kind = draws.below(3);
        if matches!(self, Self::Mixed | Self::ThreeDeep) && kind == 2 {
            let scale = extent / n(4);
            Shape::Cuboid {
                center,
                half_edges: [v(3, 4, 0), v(-4, 3, 0), v(0, 0, 5)].map(|edge| edge * scale),
            }
        } else {
            shaped(kind, center, extent)
        }
    }
}

struct Draws {
    slot: u32,
    stream: u32,
}

impl Draws {
    fn below(&mut self, limit: u32) -> i32 {
        // Keep tick fixed. The profile XORs its low word with the entity's.
        let draw = folded_random_u64(SEED, 0, u128::from(self.slot), self.stream);
        self.stream += 1;
        i32::try_from(draw % u64::from(limit)).expect("small fixture range")
    }

    fn offset(&mut self, extent: u32) -> Vector3 {
        let mut coordinate = || self.below(2 * extent + 1) - axis(extent);
        v(coordinate(), coordinate(), coordinate())
    }
}

fn axis(value: u32) -> i32 {
    i32::try_from(value).expect("small fixture coordinate")
}

pub(crate) fn n(value: i32) -> Number {
    Number::from_i32(value)
}

pub(crate) fn box_shape(center: Vector3, extents: Vector3) -> Shape {
    Shape::Cuboid {
        center,
        half_edges: [
            Vector3::AXES[0] * extents.x,
            Vector3::AXES[1] * extents.y,
            Vector3::AXES[2] * extents.z,
        ],
    }
}

pub(crate) fn shaped(kind: i32, center: Vector3, extent: Number) -> Shape {
    match kind {
        0 => sphere(center, extent),
        1 => Shape::Capsule {
            ends: [
                center - Vector3::AXES[1] * extent,
                center + Vector3::AXES[1] * extent,
            ],
            radius: extent,
        },
        _ => box_shape(center, Vector3::new(extent, extent, extent)),
    }
}

pub(crate) fn exact_contacts(offset: Vector3) -> Vec<Collider> {
    // The near face of each lies at x = 1. Keyed draws choose half-integer
    // widths and shape kinds while preserving that contact with every probe.
    (0..12)
        .map(|slot| {
            let mut draws = Draws { slot, stream: 4 };
            let extent = ratio(draws.below(5) + 1, 2);
            Collider {
                slot,
                shape: shaped(
                    draws.below(3),
                    offset + Vector3::AXES[0] * (n(1) + extent),
                    extent,
                ),
            }
        })
        .collect()
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Probe {
    pub(crate) point: Vector3,
    pub(crate) motion: Vector3,
    pub(crate) extent: Number,
    pub(crate) radius: Number,
    pub(crate) omit: Option<u32>,
}

impl Probe {
    pub(crate) fn crowd(point: Vector3) -> Self {
        Self {
            point,
            motion: v(9, 2, 0),
            extent: n(2),
            radius: n(6),
            omit: None,
        }
    }

    pub(crate) fn shape(self, kind: i32) -> Shape {
        shaped(kind, self.point, self.extent)
    }
}
