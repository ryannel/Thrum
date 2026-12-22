//! The detail tiers of one plant across every batch that draws it (WP19).
//!
//! A plant ID may be drawn by several geometry batches (co-tier wood and cutout, or Full and
//! Reduced) and by a crown impostor batch. At bind, [`TierIndex`] gives each plant ID one canonical
//! crown reference and an ordered ladder of tiers, finest first. Each frame, one projected height
//! is evaluated per plant ID and view, and every tier of that plant reads its admission, its
//! half-open coverage interval `[lo, hi)` and its terminal root-sink weight from it. Adjacent tiers
//! dissolve across one shared crossover, so their intervals partition `[0, 1)` at every size: a
//! pixel's steady noise value falls in exactly one tier.

use std::collections::HashMap;

use super::{FoliageDetailBand, FoliageInstance, RadialView};

/// Vertical pixels of the reference view against which projected plant heights are measured.
///
/// Detail bands are authored for a 1280×720 view. Measuring against this fixed height instead of
/// the render extent keeps every plant boundary still while dynamic render scale, display
/// density or a scaled mirror viewport change the pixels actually drawn.
pub const FOLIAGE_REFERENCE_HEIGHT_PX: f32 = 720.0;

/// Default width of a geometry-to-geometry crossover (such as Full to Reduced), as a fraction of
/// the projected height at which the finer tier hands over. It is centred on that height.
pub const DEFAULT_CROSSOVER_FRACTION: f32 = 0.15;

/// Default spread of a terminal tier's outer cutoff between plants, as a fraction of its
/// `min_proj_px`: each plant's cutoff moves by a fixed amount within `±` this fraction.
pub const DEFAULT_DISPERSION: f32 = 0.15;

/// Fraction of a terminal plant's dispersed cutoff over which it sinks into its root: it stands
/// whole at the cutoff and has sunk away at `(1 - TERMINAL_FADE)` of it.
pub const TERMINAL_FADE: f32 = 0.3;

/// What one batch contributes to the ladder of each plant it draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum TierSource {
    /// A banded geometry batch, with its placement's crossover and dispersion overrides.
    Geometry {
        band: FoliageDetailBand,
        crossover_px: Option<f32>,
        dispersion: Option<f32>,
    },
    /// A crown impostor batch, sized by its view table's crown.
    Impostor {
        max_proj_px: f32,
        hysteresis_px: f32,
        transition_band_px: (f32, f32),
        crown_height_m: f32,
        crown_pivot_y_m: f32,
    },
}

/// Why a set of batches cannot share tiers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum TierFault {
    /// Two geometry tiers of this plant ID name different crown heights or pivots.
    CrownReference(u64),
    /// This crossover width or impostor transition band is negative, inverted or not finite.
    Crossover(f32),
    /// This dispersion fraction lies outside `[0, 1)`.
    Dispersion(f32),
}

/// One tier of a ladder, as its batches declared it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tier {
    /// Lowest size the tier's band covers (0 for an impostor).
    min_px: f32,
    /// Highest size the tier's band covers (`INFINITY` for Full).
    max_px: f32,
    hysteresis_px: f32,
    /// The impostor's transition band, for an impostor tier.
    impostor: Option<(f32, f32)>,
    /// Crossover width override at this tier's lower edge.
    crossover_px: Option<f32>,
}

impl Tier {
    fn same_slot(&self, other: &Self) -> bool {
        self.min_px.to_bits() == other.min_px.to_bits()
            && self.max_px.to_bits() == other.max_px.to_bits()
            && self.impostor.map(|(a, b)| (a.to_bits(), b.to_bits()))
                == other.impostor.map(|(a, b)| (a.to_bits(), b.to_bits()))
    }

    /// Ordering key, finest first: geometry by descending band, then impostors.
    fn rank(&self) -> (u8, f32, f32) {
        (
            u8::from(self.impostor.is_some()),
            -self.min_px,
            -self.max_px,
        )
    }
}

/// The tiers of one plant, finest first, and the crossovers between them.
#[derive(Clone, Debug, PartialEq)]
struct Ladder {
    tiers: Vec<Tier>,
    /// `ramps[k]` is the crossover `(a, b)` in px between tiers `k` and `k + 1`.
    ramps: Vec<(f32, f32)>,
    /// The coarsest tier is geometry with a positive minimum: it sinks into the root.
    terminal: bool,
}

impl Ladder {
    fn new(mut tiers: Vec<Tier>) -> Self {
        tiers.sort_by(|a, b| {
            a.rank()
                .partial_cmp(&b.rank())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let ramps = tiers
            .windows(2)
            .map(|pair| {
                let (finer, coarser) = (pair[0], pair[1]);
                coarser.impostor.unwrap_or_else(|| {
                    let at = finer.min_px;
                    let width = finer
                        .crossover_px
                        .unwrap_or(DEFAULT_CROSSOVER_FRACTION * at);
                    ((at - 0.5 * width).max(0.0), at + 0.5 * width)
                })
            })
            .collect();
        let terminal = tiers
            .last()
            .is_some_and(|tier| tier.impostor.is_none() && tier.min_px > 0.0);
        Self {
            tiers,
            ramps,
            terminal,
        }
    }

    fn position(&self, tier: &Tier) -> u8 {
        let index = self
            .tiers
            .iter()
            .position(|t| t.same_slot(tier))
            .expect("every batch tier is in its plant's ladder");
        u8::try_from(index).expect("a plant has fewer than 256 tiers")
    }
}

/// The canonical inputs of one plant ID's projected height.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Canon {
    pivot: [f32; 3],
    /// Crown height in metres at scale 1.
    crown_height_m: f32,
    scale: f32,
    ladder: u32,
    /// Signed fraction moving this plant's terminal cutoff.
    dispersion: f32,
}

/// A batch plant's place in the index: its plant ID's slot and its tier in that plant's ladder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlantTier {
    pub(crate) slot: u32,
    pub(crate) tier: u8,
}

/// What one tier of one plant does in one view this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Cover {
    /// The tier is active, applying its retained hysteresis.
    pub(crate) admitted: bool,
    /// Half-open coverage interval `[lo, hi)` of the screen noise this tier keeps.
    pub(crate) lo: f32,
    pub(crate) hi: f32,
    /// Terminal root-sink weight: 1 stands whole, 0 has sunk into the root.
    pub(crate) sink: f32,
}

impl Cover {
    /// Whole coverage, standing: what an untiered plant draws.
    pub(crate) const WHOLE: Self = Self {
        admitted: true,
        lo: 0.0,
        hi: 1.0,
        sink: 1.0,
    };

    /// The plant is fading out of its terminal tier.
    pub(crate) fn terminal_fading(self) -> bool {
        self.sink < 1.0
    }
}

/// Every tiered plant ID of a bound publication.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TierIndex {
    slots: Vec<Canon>,
    ladders: Vec<Ladder>,
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    if b <= a {
        return if x >= a { 1.0 } else { 0.0 };
    }
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A uniform value in `[-1, 1]` fixed by the plant ID.
#[expect(
    clippy::cast_precision_loss,
    reason = "24 hashed bits fit an f32 mantissa exactly"
)]
fn signed_hash(id: u64) -> f32 {
    let mixed = (id ^ (id >> 33)).wrapping_mul(0xff51_afd7_ed55_8ccd);
    let mixed = (mixed ^ (mixed >> 33)).wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    let mixed = mixed ^ (mixed >> 33);
    ((mixed >> 40) as f32 / 16_777_215.0).mul_add(2.0, -1.0)
}

fn check_crossover(width: Option<f32>) -> Result<(), TierFault> {
    match width {
        Some(w) if !(w.is_finite() && w >= 0.0) => Err(TierFault::Crossover(w)),
        _ => Ok(()),
    }
}

fn check_dispersion(fraction: Option<f32>) -> Result<(), TierFault> {
    match fraction {
        Some(d) if !(d.is_finite() && (0.0..1.0).contains(&d)) => Err(TierFault::Dispersion(d)),
        _ => Ok(()),
    }
}

/// Refuse a transition band that is negative, inverted or not finite.
pub(crate) fn check_transition_band((low, high): (f32, f32)) -> Result<(), TierFault> {
    if !(low.is_finite() && high.is_finite() && low >= 0.0) {
        return Err(TierFault::Crossover(if low.is_finite() {
            high
        } else {
            low
        }));
    }
    if low > high {
        return Err(TierFault::Crossover(high - low));
    }
    Ok(())
}

/// A built index and, for each batch, each plant's tier.
pub(crate) type BuiltTiers = (TierIndex, Vec<Vec<PlantTier>>);

impl TierIndex {
    /// Index the plants of `batches`. Returns the index and, for each batch, each plant's tier;
    /// or the position of the first batch refused and why.
    pub(crate) fn build<'a>(
        batches: impl IntoIterator<Item = (&'a [FoliageInstance], TierSource)>,
    ) -> Result<BuiltTiers, (usize, TierFault)> {
        struct Plant {
            reference: Option<(f32, f32)>,
            impostor_reference: (f32, f32),
            root: FoliageInstance,
            tiers: Vec<Tier>,
            dispersion: Option<f32>,
        }
        let batches: Vec<_> = batches.into_iter().collect();
        let mut slot_of = HashMap::new();
        let mut plants: Vec<Plant> = Vec::new();
        let mut batch_tiers = Vec::with_capacity(batches.len());
        for (batch, (instances, source)) in batches.iter().enumerate() {
            let fault = |fault| (batch, fault);
            let (tier, reference, dispersion) = match *source {
                TierSource::Geometry {
                    band,
                    crossover_px,
                    dispersion,
                } => {
                    check_crossover(crossover_px).map_err(fault)?;
                    check_dispersion(dispersion).map_err(fault)?;
                    (
                        Tier {
                            min_px: band.min_proj_px,
                            max_px: band.max_proj_px,
                            hysteresis_px: band.hysteresis_px,
                            impostor: None,
                            crossover_px,
                        },
                        Some((band.crown_height_m, band.crown_pivot_y_m)),
                        dispersion,
                    )
                }
                TierSource::Impostor {
                    max_proj_px,
                    hysteresis_px,
                    transition_band_px,
                    ..
                } => {
                    check_transition_band(transition_band_px).map_err(fault)?;
                    (
                        Tier {
                            min_px: 0.0,
                            max_px: max_proj_px,
                            hysteresis_px,
                            impostor: Some(transition_band_px),
                            crossover_px: None,
                        },
                        None,
                        None,
                    )
                }
            };
            let impostor_reference = match *source {
                TierSource::Impostor {
                    crown_height_m,
                    crown_pivot_y_m,
                    ..
                } => (crown_height_m, crown_pivot_y_m),
                TierSource::Geometry { band, .. } => (band.crown_height_m, band.crown_pivot_y_m),
            };
            let mut tiers_here = Vec::with_capacity(instances.len());
            for plant in *instances {
                let slot = *slot_of.entry(plant.id).or_insert_with(|| {
                    plants.push(Plant {
                        reference: None,
                        impostor_reference,
                        root: *plant,
                        tiers: Vec::new(),
                        dispersion: None,
                    });
                    plants.len() - 1
                });
                let entry = &mut plants[slot];
                if let Some(reference) = reference {
                    match entry.reference {
                        None => {
                            entry.reference = Some(reference);
                            entry.root = *plant;
                        }
                        Some(known)
                            if known.0.to_bits() != reference.0.to_bits()
                                || known.1.to_bits() != reference.1.to_bits() =>
                        {
                            return Err(fault(TierFault::CrownReference(plant.id)));
                        }
                        Some(_) => {}
                    }
                }
                match entry.tiers.iter_mut().find(|t| t.same_slot(&tier)) {
                    Some(known) => {
                        known.hysteresis_px = known.hysteresis_px.max(tier.hysteresis_px);
                        known.crossover_px = match (known.crossover_px, tier.crossover_px) {
                            (Some(a), Some(b)) => Some(a.max(b)),
                            (a, b) => a.or(b),
                        };
                    }
                    None => entry.tiers.push(tier),
                }
                if let Some(d) = dispersion {
                    entry.dispersion = Some(entry.dispersion.map_or(d, |known| known.max(d)));
                }
                tiers_here.push((slot, tier));
            }
            batch_tiers.push(tiers_here);
        }

        let mut index = Self::default();
        for plant in &plants {
            let ladder = Ladder::new(plant.tiers.clone());
            let known = index.ladders.iter().position(|known| *known == ladder);
            let id = known.unwrap_or_else(|| {
                index.ladders.push(ladder);
                index.ladders.len() - 1
            });
            let (height, pivot_y) = plant.reference.unwrap_or(plant.impostor_reference);
            let root = plant.root;
            index.slots.push(Canon {
                pivot: [
                    root.root[0],
                    root.root[1] + pivot_y * root.scale,
                    root.root[2],
                ],
                crown_height_m: height,
                scale: root.scale,
                ladder: u32::try_from(id).expect("ladder count"),
                dispersion: plant.dispersion.unwrap_or(DEFAULT_DISPERSION) * signed_hash(root.id),
            });
        }
        let per_batch = batch_tiers
            .into_iter()
            .map(|plants_here| {
                plants_here
                    .into_iter()
                    .map(|(slot, tier)| {
                        let ladder = &index.ladders[index.slots[slot].ladder as usize];
                        PlantTier {
                            slot: u32::try_from(slot).expect("plant slot"),
                            tier: ladder.position(&tier),
                        }
                    })
                    .collect()
            })
            .collect();
        Ok((index, per_batch))
    }

    /// Whether `plant` has another tier to dissolve with.
    pub(crate) fn shared(&self, plant: PlantTier) -> bool {
        let canon = &self.slots[plant.slot as usize];
        self.ladders[canon.ladder as usize].tiers.len() > 1
    }

    /// Crown height in metres of a plant at its scale, as every tier of it measures.
    pub(crate) fn crown_m(&self, plant: PlantTier) -> f32 {
        let canon = &self.slots[plant.slot as usize];
        canon.crown_height_m * canon.scale
    }

    /// Canonical world pivot of `plant`.
    pub(crate) fn canonical_pivot(&self, plant: PlantTier) -> [f32; 3] {
        self.slots[plant.slot as usize].pivot
    }

    /// Widest possible `[min_admit_px, max_admit_px]` for `plant`'s tier, including hysteresis,
    /// dispersion and terminal fade. Any projected height strictly outside this interval is
    /// guaranteed to return `admitted == false` regardless of `was_active`.
    pub(crate) fn admit_px_bounds(&self, plant: PlantTier) -> (f32, f32) {
        let canon = &self.slots[plant.slot as usize];
        let ladder = &self.ladders[canon.ladder as usize];
        let k = usize::from(plant.tier);
        let tier = ladder.tiers[k];
        let h = tier.hysteresis_px;
        let last = k + 1 == ladder.tiers.len();
        let max_admit = if k > 0 {
            ladder.ramps[k - 1].1 + h
        } else if tier.max_px.is_infinite() {
            f32::INFINITY
        } else {
            tier.max_px + h
        };
        let cutoff = tier.min_px * (1.0 + canon.dispersion);
        let min_admit = if !last {
            (ladder.ramps[k].0 - h).max(0.0)
        } else if ladder.terminal {
            let start = cutoff * (1.0 - TERMINAL_FADE);
            (start - h).max(0.0)
        } else if tier.impostor.is_some() {
            0.0
        } else {
            (tier.min_px - h).max(0.0)
        };
        (min_admit, max_admit)
    }

    /// Evaluate projected height and cover for one plant on demand, bit-for-bit identical to
    /// [`Self::project`] followed by [`Self::cover`], without scanning any other plant.
    pub(crate) fn cover_for_view(
        &self,
        view: Option<RadialView>,
        plant: PlantTier,
        was_active: bool,
    ) -> (f32, Cover) {
        let canon = &self.slots[plant.slot as usize];
        let px = view
            .and_then(|v| v.projected_px(canon.pivot, canon.crown_height_m, canon.scale))
            .unwrap_or(f32::NAN);
        let ladder = &self.ladders[canon.ladder as usize];
        let cover = cover_at(
            ladder,
            usize::from(plant.tier),
            px,
            canon.dispersion,
            was_active,
        );
        (px, cover)
    }
}

#[cfg(test)]
mod test_support {
    use super::*;

    impl TierIndex {
        /// One projected height per plant ID for `view` (`NaN` where invalid, which no tier admits).
        pub(crate) fn project(&self, view: Option<RadialView>, out: &mut Vec<f32>) {
            out.clear();
            out.extend(self.slots.iter().map(|canon| {
                view.and_then(|view| {
                    view.projected_px(canon.pivot, canon.crown_height_m, canon.scale)
                })
                .unwrap_or(f32::NAN)
            }));
        }

        /// What `plant`'s tier does at this frame's projected heights `proj` (from [`Self::project`]).
        pub(crate) fn cover(&self, proj: &[f32], plant: PlantTier, was_active: bool) -> Cover {
            let canon = &self.slots[plant.slot as usize];
            let ladder = &self.ladders[canon.ladder as usize];
            let px = proj.get(plant.slot as usize).copied().unwrap_or(f32::NAN);
            cover_at(
                ladder,
                usize::from(plant.tier),
                px,
                canon.dispersion,
                was_active,
            )
        }
    }
}

fn cover_at(ladder: &Ladder, k: usize, px: f32, dispersion: f32, was_active: bool) -> Cover {
    let none = Cover {
        admitted: false,
        lo: 0.0,
        hi: 0.0,
        sink: 0.0,
    };
    if px.is_nan() {
        return none;
    }
    let tier = ladder.tiers[k];
    let h = if was_active { tier.hysteresis_px } else { 0.0 };
    let last = k + 1 == ladder.tiers.len();

    // Upper edge: the crossover above, or the band's own ceiling for the finest tier.
    let upper_ok = if k > 0 {
        px <= ladder.ramps[k - 1].1 + h
    } else if tier.max_px.is_infinite() {
        true
    } else if tier.impostor.is_some() {
        px <= tier.max_px + h
    } else {
        px < tier.max_px + h
    };
    // Lower edge: the crossover below, the terminal fade, or the band's own floor.
    let cutoff = tier.min_px * (1.0 + dispersion);
    let (lower_ok, sink) = if !last {
        (px >= ladder.ramps[k].0 - h, 1.0)
    } else if ladder.terminal {
        let start = cutoff * (1.0 - TERMINAL_FADE);
        (
            px >= (start - h).max(0.0) && px > 0.0,
            smoothstep(start, cutoff, px),
        )
    } else if tier.impostor.is_some() {
        (true, 1.0)
    } else {
        (px >= (tier.min_px - h).max(0.0), 1.0)
    };

    // Cumulative coverage: tier j keeps [c_{j-1}, c_j), c_j = 1 - prod_{i<=j}(1 - w_i).
    let mut rest = 1.0_f32;
    let mut lo = 0.0;
    for (j, &(a, b)) in ladder.ramps.iter().enumerate().take(k + 1) {
        let w = smoothstep(a, b, px);
        if j == k {
            return Cover {
                admitted: upper_ok && lower_ok,
                lo,
                hi: 1.0 - rest * (1.0 - w),
                sink,
            };
        }
        rest *= 1.0 - w;
        lo = 1.0 - rest;
    }
    Cover {
        admitted: upper_ok && lower_ok,
        lo,
        hi: 1.0,
        sink,
    }
}

#[cfg(test)]
mod tests;
