//! A thunderhead: one tall cloud that somebody called up, among the ones that the weather brings.
//!
//! It is made of the same heaps as the rest of the sky, stacked and spread, so it has the same skin
//! and the same light. Its base comes first, then its column climbs out of the base tier by tier,
//! heaps rise on its flanks, and at the top it spreads into an anvil.
use super::{Field, HeapedPlume};
use crate::{Type, smooth};

/// A thunderhead in the air frame, at one moment of its life.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tower {
    /// The middle of its base in the air frame, in metres.
    pub centre: [f64; 2],
    /// How far it has grown, 0..=1.
    pub grown: f64,
    /// How far it has thinned away, 0..=1.
    pub faded: f64,
    /// The way its anvil spreads, as a cosine and a sine.
    pub heading: [f64; 2],
}

impl Tower {
    pub(crate) fn valid(self) -> bool {
        self.centre.iter().all(|x| x.is_finite())
            && crate::unit(self.grown)
            && crate::unit(self.faded)
            && (self.heading[0].hypot(self.heading[1]) - 1.0).abs() < 1e-6
    }
}

/// Half the width of a tower's base in metres.
pub const TOWER_RADIUS: f64 = 2600.0;

/// One heap of a tower. Lengths across are shares of the radius and heights are shares of the
/// deepest cloud that the field holds.
struct Tier {
    at: [f64; 2],
    foot: f64,
    half_width: [f64; 2],
    height: f64,
    turn: f64,
    profile: usize,
    /// The share of the growth at which it begins.
    begins: f64,
}

const fn tier(
    at: [f64; 2],
    foot: f64,
    half_width: [f64; 2],
    height: f64,
    turn: f64,
    profile: usize,
    begins: f64,
) -> Tier {
    Tier {
        at,
        foot,
        half_width,
        height,
        turn,
        profile,
        begins,
    }
}

const TIERS: [Tier; 12] = [
    // The base, and the column on it.
    tier([0.0, 0.0], 0.0, [1.20, 1.05], 0.30, 0.3, 0, 0.0),
    tier([0.05, 0.02], 0.0, [0.86, 0.80], 0.58, 1.9, 1, 0.04),
    tier([0.02, -0.06], 0.26, [0.74, 0.70], 0.46, 4.0, 3, 0.20),
    tier([0.10, 0.05], 0.50, [0.66, 0.62], 0.50, 0.8, 5, 0.40),
    // Heaps on its flanks, which feed it.
    tier([-0.80, 0.42], 0.0, [0.62, 0.55], 0.40, 2.6, 2, 0.10),
    tier([-1.05, -0.38], 0.0, [0.50, 0.44], 0.27, 5.1, 4, 0.06),
    tier([0.62, 0.72], 0.0, [0.52, 0.48], 0.33, 3.3, 6, 0.16),
    tier([0.70, -0.70], 0.0, [0.48, 0.44], 0.24, 1.2, 7, 0.22),
    tier([-0.38, -0.10], 0.22, [0.50, 0.46], 0.34, 5.8, 6, 0.30),
    // The anvil, which the wind above draws out ahead.
    tier([0.25, 0.0], 0.80, [1.10, 0.95], 0.17, 0.0, 0, 0.66),
    tier([0.95, 0.12], 0.83, [1.20, 0.80], 0.13, 0.1, 4, 0.76),
    tier([-0.35, -0.20], 0.82, [0.85, 0.75], 0.14, 3.0, 2, 0.72),
];

impl Field {
    /// Visit the heaps of a tower that stand on one air-frame lattice site.
    pub(super) fn visit_tower(
        &self,
        tower: Tower,
        site: [i64; 2],
        kind: Type,
        share: f64,
        mut visit: impl FnMut(HeapedPlume),
    ) {
        let deepest = self.types[self.types.len() - 1].depth[1];
        let [cos, sin] = tower.heading;
        for tier in &TIERS {
            let [x, z] = tier.at.map(|across| across * TOWER_RADIUS);
            let origin = [
                tower.centre[0] + cos * x - sin * z,
                tower.centre[1] + sin * x + cos * z,
            ];
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a site is a whole number of pitches"
            )]
            let stands_on = origin.map(|across| (across / self.profile.pitch).floor() as i64);
            if stands_on != site {
                continue;
            }
            let grown = (tower.grown - tier.begins) / (1.0 - tier.begins).min(0.45);
            if grown <= 0.0 {
                continue;
            }
            let (turn_sin, turn_cos) = tier.turn.sin_cos();
            // A heap is at its full height at this age, and thins away after it.
            let age = 0.10 + 0.52 * grown.min(1.0) + 0.19 * tower.faded;
            visit(HeapedPlume {
                origin: [origin[0], kind.base + tier.foot * deepest, origin[1]],
                half_width: tier.half_width.map(|across| {
                    (across * TOWER_RADIUS).min(self.profile.pitch * super::plume::HALF_WIDTH)
                }),
                height: tier.height * deepest,
                heading: [
                    cos * turn_cos - sin * turn_sin,
                    sin * turn_cos + cos * turn_sin,
                ],
                profile: tier.profile,
                strength: smooth(grown / 0.25) * (1.0 - smooth((tower.faded - 0.2) / 0.8)) * share,
                age,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Density, Parameters, field::plume::tests::weather};

    fn called(grown: f64, faded: f64) -> Parameters {
        Parameters {
            coverage: 0.0,
            kind: 1.0,
            wind: [0.0; 2],
            time_scale: 1.0,
            tower: Some(Tower {
                centre: [7_000.0, -4_000.0],
                grown,
                faded,
                heading: [1.0, 0.0],
            }),
        }
    }

    /// How much cloud is over a place of a clear sky that holds only the tower.
    fn cloud_above(parameters: Parameters, [x, z]: [f64; 2]) -> f64 {
        let field = weather();
        let state = crate::State::at(0, parameters, [0.0; 2], [0.0; 2], 0.0).unwrap();
        (0..160)
            .map(|step| [x, 1000.0 + 40.0 * f64::from(step), z])
            .map(|point| 40.0 * field.density(point, &state, Density::Full, |_| None, 1.0))
            .sum()
    }

    #[test]
    fn a_tower_climbs_spreads_and_thins_in_a_clear_sky() {
        let middle = [7_300.0, -4_100.0];
        let [seed, half, full] =
            [0.1, 0.5, 1.0].map(|grown| cloud_above(called(grown, 0.0), middle));
        assert!(
            seed < half && half < full && full > 20.0,
            "{seed} {half} {full}"
        );
        let left = [0.0, 0.25, 0.5, 0.75, 0.9].map(|faded| cloud_above(called(1.0, faded), middle));
        assert!(left.windows(2).all(|pair| pair[1] < pair[0]), "{left:?}");
        assert!(left[4] < 0.1 * full, "{left:?}");
        assert_eq!(cloud_above(called(1.0, 1.0), middle), 0.0);
        assert_eq!(cloud_above(called(1.0, 0.0), [20_000.0, -4_000.0]), 0.0);
    }
}
