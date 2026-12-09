//! Deterministic seeded placement derivation for trees and living ground cover.

use std::collections::BTreeMap;

use crate::FoliageInstance;

/// Maximum admitted horizontal wind speed in metres per second.
pub const MAX_WIND_SPEED_MPS: f32 = 12.0;

/// Conservative horizontal displacement bound per m/s of wind speed (matches `wind.wgsl`).
/// Stem sway is bounded by `0.050 * |wind|` and fine tip flutter by `0.014 * sqrt(2) * |wind|`.
pub const MAX_DISPLACEMENT_PER_MPS: f32 = 0.07;

/// Stable wind phase in `[0, TAU)` derived purely from the plant's identity.
#[expect(
    clippy::cast_precision_loss,
    reason = "rounding a hashed unit phase is intentional"
)]
#[must_use]
pub fn plant_phase(id: u64) -> f32 {
    let mixed = (id ^ (id >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (mixed >> 40) as f32 * (std::f32::consts::TAU / 16_777_216.0)
}

/// Conservative world-space horizontal displacement padding in metres for a given wind vector.
#[must_use]
pub fn wind_displacement_bound(wind: [f32; 2]) -> f32 {
    let speed = wind[0].hypot(wind[1]);
    if !speed.is_finite() {
        return 0.0;
    }
    MAX_DISPLACEMENT_PER_MPS * speed.min(MAX_WIND_SPEED_MPS) + 0.005
}

/// Category of planted vegetation derived from a world-space seed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlantKind {
    /// Canopy tree (mature or young conifer).
    Tree,
    /// Living ground cover (fern or grass tuft).
    GroundCover,
}

/// Sample of the authoritative terrain surface and planting mask at `(x, z)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlantingSample {
    /// Authoritative ground height in metres at `(x, z)`.
    pub height_m: f32,
    /// Terrain planting mask weight in `[0.0, 1.0]`. Zero forbids planting.
    pub planting_weight: f32,
}

/// Scene-authored exclusion strip in world XZ (e.g. a cleared sightline or trail).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExclusionBand {
    /// Inclusive world-X interval `[min_x, max_x]` in metres.
    pub min_x: f32,
    /// Inclusive world-X upper bound in metres.
    pub max_x: f32,
    /// Inclusive world-Z lower bound in metres.
    pub min_z: f32,
    /// Inclusive world-Z upper bound in metres.
    pub max_z: f32,
}

impl ExclusionBand {
    /// Construct an axis-aligned exclusion band from world-XZ bounds.
    #[must_use]
    pub fn rect(min_x: f32, max_x: f32, min_z: f32, max_z: f32) -> Self {
        Self {
            min_x: min_x.min(max_x),
            max_x: min_x.max(max_x),
            min_z: min_z.min(max_z),
            max_z: min_z.max(max_z),
        }
    }

    /// True if `(x, z)` lies inside this exclusion band.
    #[must_use]
    pub fn contains(self, x: f32, z: f32) -> bool {
        x >= self.min_x && x <= self.max_x && z >= self.min_z && z <= self.max_z
    }
}

/// Parameters controlling deterministic candidate generation on a terrain domain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeededStandConfig {
    /// World-space seed; identical seeds produce identical candidate coordinates and identities.
    pub seed: u64,
    /// World XZ origin of the planting domain in metres.
    pub origin: [f32; 2],
    /// World XZ size of the planting domain in metres.
    pub extent: [f32; 2],
    /// Spatial cell size in metres for batching visible cells.
    pub cell_size: f32,
    /// Nominal spacing between tree candidates in metres.
    pub tree_spacing: f32,
    /// Nominal spacing between ground-cover candidates in metres.
    pub ground_cover_spacing: f32,
    /// Minimum terrain planting weight required to admit a candidate.
    pub min_planting_weight: f32,
    /// Uniform scale range `[min, max]` for trees.
    pub tree_scale: [f32; 2],
    /// Uniform scale range `[min, max]` for ground cover.
    pub ground_cover_scale: [f32; 2],
}

/// One admitted plant with its species slot and spatial cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DerivedPlant {
    /// Tree or ground cover.
    pub kind: PlantKind,
    /// Deterministic species selector (`0` or `1`, e.g. mature spruce vs young fir).
    pub species: u8,
    /// Spatial cell coordinates `(cx, cz)`.
    pub cell: (i32, i32),
    /// Rooted instance with stable identity and terrain height.
    pub instance: FoliageInstance,
}

/// Admitted placements grouped by `(kind, species, cell)`.
#[derive(Clone, Debug, Default)]
pub struct DerivedStand {
    /// All admitted plants in deterministic candidate order.
    pub plants: Vec<DerivedPlant>,
    /// Admitted instances grouped by `(PlantKind, species, cell)`.
    pub cells: BTreeMap<(PlantKind, u8, (i32, i32)), Vec<FoliageInstance>>,
}

fn hash_u64(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "24-bit uniform hash mantissa fits cleanly in f32"
)]
fn unit_f32(hash: u64) -> f32 {
    ((hash >> 40) as f32) / 16_777_216.0
}

/// Derive rooted tree and ground-cover placements from a stable world-space seed.
///
/// Candidate identity, horizontal position, scale, yaw and species depend only on the seed and
/// candidate slot, never on which neighbours were admitted or rejected. Clearing a strip in the
/// terrain planting mask or adding an [`ExclusionBand`] therefore removes only the covered
/// candidates while preserving every surviving plant's `id`, `plant_phase(id)`, `scale`, `yaw`
/// and seated `root[1]` height.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "bounded grid dimensions for world-space candidate slots"
)]
pub fn derive_placements<F>(
    config: &SeededStandConfig,
    mut surface: F,
    exclusions: &[ExclusionBand],
) -> DerivedStand
where
    F: FnMut(f32, f32) -> Option<PlantingSample>,
{
    let mut stand = DerivedStand::default();
    if !config.cell_size.is_finite() || config.cell_size <= 0.0 {
        return stand;
    }

    for (kind, spacing, scale_range, salt) in [
        (
            PlantKind::Tree,
            config.tree_spacing,
            config.tree_scale,
            0x5452_4545_u64,
        ),
        (
            PlantKind::GroundCover,
            config.ground_cover_spacing,
            config.ground_cover_scale,
            0x4752_4E44_u64,
        ),
    ] {
        if !spacing.is_finite() || spacing <= 0.0 {
            continue;
        }
        let cols = (config.extent[0] / spacing).floor().max(0.0) as u32;
        let rows = (config.extent[1] / spacing).floor().max(0.0) as u32;
        for gz in 0..rows {
            for gx in 0..cols {
                let slot_key = config
                    .seed
                    .wrapping_mul(0x9e37_79b9_7f4a_7c15)
                    ^ salt.wrapping_mul(0xd1b5_4a32_d192_ed03)
                    ^ (u64::from(gx) << 32)
                    ^ u64::from(gz);
                let id = hash_u64(slot_key);
                let jx = 0.15 + 0.70 * unit_f32(hash_u64(id ^ 0x1111_2222_3333_4444));
                let jz = 0.15 + 0.70 * unit_f32(hash_u64(id ^ 0x5555_6666_7777_8888));
                let x = config.origin[0] + (gx as f32 + jx) * spacing;
                let z = config.origin[1] + (gz as f32 + jz) * spacing;

                if exclusions.iter().any(|band| band.contains(x, z)) {
                    continue;
                }
                let Some(sample) = surface(x, z) else {
                    continue;
                };
                if !sample.height_m.is_finite()
                    || !sample.planting_weight.is_finite()
                    || sample.planting_weight < config.min_planting_weight
                    || sample.planting_weight <= 0.0
                {
                    continue;
                }

                let scale_u = unit_f32(hash_u64(id ^ 0x9999_aaaa_bbbb_cccc));
                let yaw_u = unit_f32(hash_u64(id ^ 0xdddd_eeee_ffff_0123));
                let species = u8::from((hash_u64(id ^ 0x4242_4242_4242_4242) & 1) != 0);
                let scale = scale_range[0] + (scale_range[1] - scale_range[0]) * scale_u;
                let yaw_degrees = yaw_u * 360.0;
                let cell = (
                    (x / config.cell_size).floor() as i32,
                    (z / config.cell_size).floor() as i32,
                );
                let instance = FoliageInstance {
                    id,
                    root: [x, sample.height_m, z],
                    scale,
                    yaw_degrees,
                };
                stand.plants.push(DerivedPlant {
                    kind,
                    species,
                    cell,
                    instance,
                });
                stand
                    .cells
                    .entry((kind, species, cell))
                    .or_default()
                    .push(instance);
            }
        }
    }

    stand
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clearing_mask_and_exclusion_band_preserves_surviving_identities_and_heights() {
        let config = SeededStandConfig {
            seed: 0x2026_0002,
            origin: [-32.0, -32.0],
            extent: [64.0, 64.0],
            cell_size: 16.0,
            tree_spacing: 6.0,
            ground_cover_spacing: 2.5,
            min_planting_weight: 0.25,
            tree_scale: [0.85, 1.15],
            ground_cover_scale: [0.8, 1.2],
        };
        let slope_height = |x: f32, z: f32| 1.5 + 0.12 * x + 0.08 * z;

        let before = derive_placements(
            &config,
            |x, z| {
                Some(PlantingSample {
                    height_m: slope_height(x, z),
                    planting_weight: 0.85,
                })
            },
            &[],
        );

        // Strip 1: cleared in terrain planting mask (x in [-4, 4]).
        // Strip 2: adjoining scene exclusion band (x in [4, 12]).
        let exclusion = ExclusionBand::rect(4.0, 12.0, -32.0, 32.0);
        let mask_strip = |x: f32| (-4.0..=4.0).contains(&x);

        let had_in_mask = before
            .plants
            .iter()
            .any(|p| mask_strip(p.instance.root[0]));
        let had_in_exclusion = before
            .plants
            .iter()
            .any(|p| exclusion.contains(p.instance.root[0], p.instance.root[2]));
        assert!(had_in_mask && had_in_exclusion);

        let after = derive_placements(
            &config,
            |x, z| {
                Some(PlantingSample {
                    height_m: slope_height(x, z),
                    planting_weight: if mask_strip(x) { 0.0 } else { 0.85 },
                })
            },
            &[exclusion],
        );

        // Both previously occupied strips are completely clear.
        assert!(
            after
                .plants
                .iter()
                .all(|p| !mask_strip(p.instance.root[0])
                    && !exclusion.contains(p.instance.root[0], p.instance.root[2]))
        );

        // Every surviving tree and ground-cover plant retains exact id, phase, scale, yaw and root height.
        let before_by_id: BTreeMap<u64, DerivedPlant> =
            before.plants.iter().map(|p| (p.instance.id, *p)).collect();
        let mut surviving_trees = 0usize;
        let mut surviving_cover = 0usize;
        for plant in &after.plants {
            let orig = before_by_id
                .get(&plant.instance.id)
                .expect("surviving plant must exist in initial derivation");
            assert_eq!(plant.kind, orig.kind);
            assert_eq!(plant.species, orig.species);
            assert_eq!(plant.cell, orig.cell);
            assert_eq!(
                plant_phase(plant.instance.id).to_bits(),
                plant_phase(orig.instance.id).to_bits()
            );
            assert_eq!(plant.instance.root, orig.instance.root);
            assert!((plant.instance.root[1] - slope_height(plant.instance.root[0], plant.instance.root[2])).abs() < 1e-6);
            assert_eq!(plant.instance.scale.to_bits(), orig.instance.scale.to_bits());
            assert_eq!(
                plant.instance.yaw_degrees.to_bits(),
                orig.instance.yaw_degrees.to_bits()
            );
            match plant.kind {
                PlantKind::Tree => surviving_trees += 1,
                PlantKind::GroundCover => surviving_cover += 1,
            }
        }
        assert!(surviving_trees > 0 && surviving_cover > 0);
    }
}
