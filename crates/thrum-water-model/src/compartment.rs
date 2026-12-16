//! Upright vented compartments. The fixed tick owns stored water. Presentation consumes
//! the signed transfers, including on the last tick of a stream.
pub(super) mod slosh;

use crate::{GRAVITY, WATER_DENSITY, WaterError};

/// A wall opening with the outside surface sampled relative to the compartment floor.
/// Use zero effective area for an intact patch. A dry exterior has level at or below the sill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opening {
    /// Lowest draining height above the floor, m.
    pub sill_m: f64,
    /// Open area times the discharge coefficient, m².
    pub effective_area_m2: f64,
    /// Outside free surface relative to the floor, m.
    pub outside_m: f64,
}

impl Opening {
    fn speed(self, depth: f64) -> f64 {
        let head = self.outside_m.max(self.sill_m) - depth.max(self.sill_m);
        (2.0 * GRAVITY * head.abs()).sqrt().copysign(head)
    }
}

/// Signed liquid exchange in opening order. Positive means into the compartment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exchange<const N: usize> {
    /// Net volume through each opening, m³.
    pub transferred_m3: [f64; N],
    /// Jet velocities at the start of the step, m/s. Zero for closed or blocked openings.
    pub speeds_mps: [f64; N],
    /// Accepted volume from the fill supply, m³. The rest stays at the source.
    pub supplied_m3: f64,
}

/// A constant-section vessel. Coordinates and openings move with its upright frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Compartment {
    area: f64,
    capacity: f64,
    volume: f64,
}

impl Compartment {
    /// Prepare a vessel from its plan area, height and initial liquid volume in SI units.
    /// # Errors
    /// Rejects non-finite, empty geometry and out-of-range inventories.
    pub fn new(area_m2: f64, height_m: f64, volume_m3: f64) -> Result<Self, WaterError> {
        let capacity = area_m2 * height_m;
        if !area_m2.is_finite()
            || area_m2 <= 0.0
            || !capacity.is_normal()
            || !(0.0..=capacity).contains(&volume_m3)
        {
            return Err(WaterError::new("compartment", "invalid geometry or volume"));
        }
        Ok(Self {
            area: area_m2,
            capacity,
            volume: volume_m3,
        })
    }

    /// Linearise a vertical rectangular opening at the current depth, integrating the
    /// free and submerged portions separately. Width includes the discharge coefficient.
    /// Re-evaluate each tick before calling [Self::advance].
    /// # Errors
    /// Reject negative or nonfinite dimensions and nonfinite levels.
    pub fn slot(
        &self,
        sill_m: f64,
        height_m: f64,
        width_m: f64,
        outside_m: f64,
    ) -> Result<Opening, WaterError> {
        if !outside_m.is_finite()
            || !(0.0..=self.capacity / self.area).contains(&sill_m)
            || ![height_m, width_m]
                .into_iter()
                .all(|v| v.is_finite() && v >= 0.0)
            || !(width_m * height_m).is_finite()
        {
            return Err(WaterError::new("slot", "invalid geometry or head"));
        }
        let h = self.depth_m();
        let high = (h.max(outside_m) - sill_m).max(0.0);
        let low = (h.min(outside_m) - sill_m).max(0.0);
        let wet = high.min(height_m);
        let drowned = low.min(height_m);
        // Equivalent height for the reference velocity at the sill.
        // On the free portion, integrate sqrt(1 - y / head). Factor
        // the difference of cubes to retain accuracy for small slots.
        let free = wet - drowned;
        let fraction = if free > 0.0 {
            let b = (1.0 - free / (high - low)).clamp(0.0, 1.0).sqrt();
            (2.0 / 3.0) * (1.0 + b * b / (1.0 + b))
        } else {
            0.0
        };
        Ok(Opening {
            sill_m,
            outside_m,
            effective_area_m2: width_m * (drowned + fraction * free),
        })
    }

    /// Liquid depth in metres.
    pub fn depth_m(self) -> f64 {
        self.volume / self.area
    }

    /// Liquid inventory in cubic metres.
    pub fn volume_m3(self) -> f64 {
        self.volume
    }

    /// Added mass carried by the vessel, kg.
    pub fn mass_kg(self) -> f64 {
        WATER_DENSITY * self.volume
    }

    /// Advance the openings together, then admit the available fill supply into free space.
    /// External levels are prescribed for this tick. Debit each outside reservoir by its
    /// signed transfer. The fixed-size receipt and solve allocate nothing.
    /// # Errors
    /// Invalid time, supply, opening or non-representable flux leaves the vessel unchanged.
    pub fn advance<const N: usize>(
        &mut self,
        seconds: f64,
        supply_m3: f64,
        openings: [Opening; N],
    ) -> Result<Exchange<N>, WaterError> {
        let height = self.capacity / self.area;
        if !seconds.is_finite()
            || seconds <= 0.0
            || !supply_m3.is_finite()
            || supply_m3 < 0.0
            || openings.iter().any(|o| {
                !o.outside_m.is_finite()
                    || !o.effective_area_m2.is_finite()
                    || o.effective_area_m2 < 0.0
                    || !(0.0..=height).contains(&o.sill_m)
            })
        {
            return Err(WaterError::new(
                "compartment",
                "invalid time, supply or opening",
            ));
        }
        let depth = self.depth_m();
        let speeds = openings.map(|o| o.speed(depth));
        let mut volumes =
            std::array::from_fn(|i| speeds[i] * openings[i].effective_area_m2 * seconds);
        let incoming: f64 = volumes.iter().copied().filter(|v| *v > 0.0).sum();
        let outgoing: f64 = volumes
            .iter()
            .copied()
            .filter(|v| *v < 0.0)
            .map(f64::abs)
            .sum();
        if !incoming.is_finite() || !outgoing.is_finite() || volumes.iter().any(|v| !v.is_finite())
        {
            return Err(WaterError::new("compartment", "unrepresentable flux"));
        }

        // All ports read one head. Limit only the dominant direction when a long tick
        // would cross equilibrium. A dry wall stops draining at the lowest active sill.
        let delta = incoming - outgoing;
        let target = (self.volume + delta).clamp(0.0, self.capacity);
        let next = self.limited_volume(target, &openings);
        let accepted = next - self.volume;
        if accepted.to_bits() != delta.to_bits() {
            let inward = delta > 0.0;
            let scale = if inward {
                (accepted + outgoing) / incoming
            } else if outgoing > 0.0 {
                (incoming - accepted) / outgoing
            } else {
                1.0
            };
            for v in &mut volumes {
                if (*v > 0.0) == inward {
                    *v *= scale.clamp(0.0, 1.0);
                }
            }
        }
        let supplied_m3 = supply_m3.min(self.capacity - next);
        self.volume = next + supplied_m3;
        Ok(Exchange {
            transferred_m3: volumes,
            speeds_mps: std::array::from_fn(|i| if volumes[i] == 0.0 { 0.0 } else { speeds[i] }),
            supplied_m3,
        })
    }

    fn limited_volume(self, target: f64, openings: &[Opening]) -> f64 {
        if target.to_bits() == self.volume.to_bits() {
            return target;
        }
        let inward = target > self.volume;
        let continues = |volume: f64| {
            let rate: f64 = openings
                .iter()
                .map(|o| o.speed(volume / self.area) * o.effective_area_m2)
                .sum();
            if inward { rate > 0.0 } else { rate < 0.0 }
        };
        if continues(target) {
            return target;
        }
        // Net flow is non-increasing in depth. Find the first zero along the step,
        // including the start of a zero-flow plateau below all the openings.
        let (mut moving, mut stopped) = (self.volume, target);
        for _ in 0..56 {
            let mid = moving.midpoint(stopped);
            if mid.to_bits() == moving.to_bits() || mid.to_bits() == stopped.to_bits() {
                break;
            }
            if continues(mid) {
                moving = mid;
            } else {
                stopped = mid;
            }
        }
        stopped
    }
}
