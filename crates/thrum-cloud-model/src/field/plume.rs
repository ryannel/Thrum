//! Baked connected cloud profiles in the same air-frame lattice as the puff source.
use super::{
    Cell, Column, Field, ProceduralColumn,
    puff::{column::Deck, firm},
};
use crate::{Parameters, smooth};
use std::f64::consts::{PI, TAU};

/// Voxel count along each axis of an authored plume.
pub const HEAPED_PLUME_SIDE: usize = 33;
const PLUME_INTERVALS: usize = HEAPED_PLUME_SIDE - 1;
const INTERVALS: f64 = PLUME_INTERVALS as f64;
const TONGUE_PROFILE: usize = 4;
const SHEARED_PROFILE: usize = TONGUE_PROFILE + 1;
const RISING_PROFILE: usize = SHEARED_PROFILE + 1;
const PROFILE_COUNT: usize = RISING_PROFILE + 1;
const COLUMN_SUBINTERVALS: u32 = 16;
// Each half-width is bounded by this fraction of the air-frame pitch.
const BANK_HALF_WIDTH: f64 = 1.12;

// A rotated support is no wider than the local rectangle's diagonal.
const BANK_REACH: f64 = std::f64::consts::SQRT_2 * BANK_HALF_WIDTH;
const PROFILE_VOXELS: usize = HEAPED_PLUME_SIDE.pow(3);
/// Unsigned normalized voxel values, ordered by profile, height, Z and X.
pub const HEAPED_PLUME_PROFILES: &[u8; PROFILE_COUNT * PROFILE_VOXELS] =
    include_bytes!("plume-profiles.bin");

/// Transform and committed envelope of one connected heaped cell.
#[derive(Clone, Copy, Debug)]
pub struct HeapedPlume {
    /// Bottom centre in the air frame, anchored at the condensation height.
    pub origin: [f64; 3],
    /// Horizontal half widths in the plume frame.
    pub half_width: [f64; 2],
    /// Fixed vertical extent of the support.
    pub height: f64,
    /// Cosine and sine of the rotation from plume to world frame.
    pub heading: [f64; 2],
    /// Index within the shared baked profiles.
    pub profile: usize,
    /// Weight of this generation in the committed weather state.
    pub strength: f64,
    /// Normalized age of this generation.
    pub age: f64,
}

impl HeapedPlume {
    fn column(self, air: [f64; 2]) -> Option<PlumeColumn> {
        let dx = air[0] - self.origin[0];
        let dz = air[1] - self.origin[2];
        let [cos, sin] = self.heading;
        let local = [
            (cos * dx + sin * dz) / self.half_width[0],
            (cos * dz - sin * dx) / self.half_width[1],
        ];
        local.iter().all(|x| x.abs() < 1.0).then(|| PlumeColumn {
            plume: self,
            grid: local.map(|x| (x + 1.0) * (0.5 * INTERVALS)),
            delay: crown_delay(local),
        })
    }
}

struct PlumeColumn {
    plume: HeapedPlume,
    grid: [f64; 2],
    delay: f64,
}

// Match weather_volume/plume_life.wgsl. The column's signed delay makes
// adjacent crowns fill at different rates without moving their coordinates.
fn crown_delay([x, z]: [f64; 2]) -> f64 {
    0.13 * x - 0.08 * z - 0.14 * x * z
}

fn plume_life(profile: f64, height: f64, age: f64, delay: f64) -> f64 {
    let updraft = height * (0.33 + delay);
    let growth = smooth((age - updraft) / 0.16);
    let exposed = 1.0 - profile;
    let retreat = smooth((age - 0.63) / 0.37);
    profile * growth * (1.0 - retreat * exposed * exposed)
}

impl PlumeColumn {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "checked normalized coordinates address only the baked profile"
    )]
    fn layer(&self, layer: usize) -> f64 {
        let [x, z] = self
            .grid
            .map(|x| (x.floor() as usize).min(HEAPED_PLUME_SIDE - 2));
        let [fx, fz] = [self.grid[0] - x as f64, self.grid[1] - z as f64];
        let offset = self.plume.profile * PROFILE_VOXELS
            + (layer * HEAPED_PLUME_SIDE + z) * HEAPED_PLUME_SIDE
            + x;
        let sample = |delta| f64::from(HEAPED_PLUME_PROFILES[offset + delta]) / 255.0;
        let first = sample(0) + fx * (sample(1) - sample(0));
        let second = sample(HEAPED_PLUME_SIDE)
            + fx * (sample(HEAPED_PLUME_SIDE + 1) - sample(HEAPED_PLUME_SIDE));
        let profile = first + fz * (second - first);
        plume_life(
            profile,
            layer as f64 / INTERVALS,
            self.plume.age,
            self.delay,
        )
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "checked normalized coordinates address only the baked profile"
    )]
    fn at(&self, y: f64) -> f64 {
        let grid = (y - self.plume.origin[1]) / self.plume.height * INTERVALS;
        if !(0.0..INTERVALS).contains(&grid) {
            return 0.0;
        }
        let low = grid.floor() as usize;
        let lower = self.layer(low);
        lower + (grid - low as f64) * (self.layer(low + 1) - lower)
    }
}

impl Field {
    #[expect(clippy::cast_possible_truncation, reason = "generation is a floor")]
    pub(super) fn visit_heaped_generations(
        &self,
        [i, j]: [i64; 2],
        time: f64,
        coverage: f64,
        share: f64,
        mut visit: impl FnMut(Cell, f64, f64),
    ) {
        let generation = (time / self.profile.period - self.random(i, j, 0, 1)).floor() as i64;
        let selection = 0.95 * smooth(coverage / 0.6);
        for g in [generation.wrapping_sub(1), generation] {
            let cell = self.cell(i, j, g);
            let age = (time - cell.birth) / cell.life;
            let selected = smooth((selection - cell.threshold) / 0.15);
            let strength = (PI * age).sin().powi(2) * selected * share;
            if strength > 0.0 && (0.0..1.0).contains(&age) {
                visit(cell, age, strength);
            }
        }
    }

    /// Conservative horizontal support radius of a rotated bank, in metres.
    pub fn heaped_bank_reach(&self) -> f64 {
        self.profile.pitch * BANK_REACH
    }

    fn regional_weather(&self, centre: [f64; 2], coverage: f64) -> [f64; 7] {
        let [x, z] = centre.map(|axis| axis / self.profile.pitch);
        let broad = self.noise([x / 4.7 + 2.535, z / 3.4 + 0.77, 0.0], 311);
        let margin = self.noise([x / 2.4 - 0.27, z / 2.0 + 0.39, 0.0], 312);
        // Keep the humid bank regime connected. A high margin field instead
        // selects broken, less crowded banks. It changes the coverage
        // threshold and the shapes of the cells that survive, in world space.
        let broken = smooth((margin - 0.46) / 0.25);
        let wetness = (0.78 * broad + 0.22 * margin) - broken * (0.10 + 0.23 * (1.0 - broad));
        let threshold = 1.16 - 1.32 * coverage;
        // A broad dry corridor is not uniformly empty. Intermediate-moisture
        // tongues of the finer regional field support isolated lower ranks.
        // The driest interiors and the main (higher) updraft regime keep
        // their original envelope, including the staggered bank at the front.
        let tongue = smooth((margin - 0.40) / 0.08)
            * (1.0 - smooth((margin - 0.53) / 0.11))
            * smooth((broad - 0.07) / 0.10)
            * (1.0 - smooth((broad - 0.24) / 0.23));
        let local_wetness = wetness + tongue * (0.565 - wetness).max(0.0);
        let growth = smooth((local_wetness - threshold + 0.16) / 0.38);
        // Open saddles between the compact updrafts of the drier bank
        // margins without thinning their individual condensed interiors.
        let spread_base = 0.82 + 0.18 * smooth((broad - 0.48) / 0.32);
        let spread = (1.0 - 0.43 * broken) * spread_base;
        // Localized updrafts can be narrow without having to be short.
        // Leave the cloud bases level but avoid scaling both axes together.
        let rise = 1.0 - 0.36 * broken * (1.0 - smooth((broad - 0.55) / 0.33));
        // A staggered front belongs to the air frame, not the current
        // coverage control. Keep it on the humid side of broken weather
        // and out of the densest part of a regional bank.
        let front = smooth((wetness - 0.43) / 0.078)
            * (1.0 - smooth((wetness - 0.561) / 0.025))
            * (1.0 - broken);
        // The coverage envelope alone makes sites disappear but leaves the
        // survivors looking like one row of similar puffs. Broad moist lobes
        // favour wide overlapping crowns. Across their tongues and saddles,
        // select shallow stretched banks between the upright ones.
        let overlap = smooth((broad - 0.44) / 0.34);
        let shelf = smooth((margin - 0.33) / 0.37).max(tongue);
        [growth, spread, rise, front, overlap, shelf, tongue]
    }

    /// Visit every evolved bank of one air-frame lattice site.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "generation is a floor and a unit hash selects a bounded profile"
    )]
    pub fn visit_heaped_plumes(
        &self,
        [i, j]: [i64; 2],
        time: f64,
        parameters: Parameters,
        share: f64,
        mut visit: impl FnMut(HeapedPlume),
    ) {
        let kind = self.kind(parameters.kind);
        // Keep the banks in intermediate weather optically thick where a
        // mature updraft has formed. Uniformly diluting them by the deck
        // share leaves the core in the erosion band, so the whole bank
        // reads as stipple. Retire the heaped form into the closed ceiling.
        let share = share * (1.0 - smooth((kind.deck - 0.38) / 0.62));
        if parameters.coverage <= 0.0 || share <= 0.0 {
            return;
        }
        // Intermediate weather puts more condensate into each surviving
        // updraft instead of stamping a faint one at nearly every site.
        // Keep clearings regional, including in the horizon ranks.
        let broken = 4.0 * kind.deck * (1.0 - kind.deck);
        let coverage = parameters.coverage * (1.0 - 0.26 * broken);
        let depth = self.types[self.types.len() - 1].depth;
        let generation = (time / self.profile.period - self.random(i, j, 0, 1)).floor() as i64;
        for g in [generation.wrapping_sub(1), generation] {
            let cell = self.cell(i, j, g);
            let age = (time - cell.birth) / cell.life;
            if !(0.0..1.0).contains(&age) {
                continue;
            }
            let [growth, spread, rise, front, overlap, shelf, tongue] =
                self.regional_weather(cell.centre, coverage);
            if growth == 0.0 {
                continue;
            }
            let random = |stream| self.random(i, j, g, stream);
            // Region selects the profile independently of age and the coverage
            // control, so two published keys never switch this generation's form.
            let ordinary = (random(304) * TONGUE_PROFILE as f64) as usize;
            let profile = if tongue > 0.62 && front < 0.18 {
                TONGUE_PROFILE
            } else if front < 0.18 && overlap > 0.85 && ordinary == 1 {
                // In the wettest interior, a thin lower shoulder feeds
                // concentrated crowns instead of a broad, deep common foot.
                RISING_PROFILE
            } else if front < 0.18 && overlap > 0.24 && (ordinary == 2 || random(310) > 0.62) {
                // In the humid interior, relief comes from an inclined trail
                // of uneven updrafts, not from making every base wider. The
                // staggered front and the low tongues keep their own forms.
                SHEARED_PROFILE
            } else {
                ordinary
            };
            let mature_depth = 0.18 + 0.82 * cell.depth;
            // Stagger the mature banks along a regional front. The small
            // sites in the transition between dry and humid air occupy
            // different stations, rather than forming one row of crowns.
            let pitch = self.profile.pitch;
            let across = cell.centre[0] / pitch - i as f64;
            let along = cell.centre[1] / pitch - j as f64;
            let rear = smooth((across - 0.27) / 0.32);
            let sheltered = front * rear;
            let leading = front * (1.0 - rear);
            // Smaller sheltered crowns retain condensate at their centre
            // later into the retreat. Their per-voxel erosion still opens
            // the exposed fringe, and their lifetime and support do not move.
            let life = smooth(age / 0.23) * smooth((1.0 - age) / (0.33 - 0.095 * sheltered));
            let strength = life * growth * share;
            // Both mappings stay inside the generating site. The same
            // existing horizontal reach is conservative for point and bin queries.
            let origin_x = cell.centre[0]
                + pitch * (0.77 * sheltered - 0.28 * leading) * across * (1.0 - across);
            let free = 1.0 - smooth(front / 0.45);
            let stagger = 0.58 * free * (2.0 * shelf - 1.0);
            let origin_z = (j as f64
                + along
                + 0.90 * front * (0.05 + 0.52 * rear - along)
                + stagger * along * (1.0 - along))
                * pitch;
            let height = (depth[0] + (depth[1] - depth[0]) * mature_depth)
                * (0.64 + 0.36 * growth)
                * (0.86 + 0.14 * random(306))
                * rise
                * (1.0 + 0.12 * sheltered - 0.03 * leading)
                * (1.0 - 0.55 * free * shelf * (1.0 - 0.48 * cell.depth));
            let width = self.profile.pitch
                * (0.31 + (BANK_HALF_WIDTH - 0.31) * growth)
                * (0.69 + 0.31 * random(307))
                * (0.72 + 0.28 * mature_depth)
                * spread
                * (1.0 - 0.12 * leading - 0.14 * sheltered);
            let stretch = 1.0 + free * (0.50 * overlap + 0.40 * shelf - 0.22);
            let transverse = 0.61 + 0.32 * random(303) - 0.06 * free * shelf;
            let half_width = [
                (width * stretch).min(pitch * BANK_HALF_WIDTH),
                (width * (transverse + 0.16 * free * overlap * (1.0 - shelf)))
                    .min(pitch * BANK_HALF_WIDTH),
            ];
            let (sin, cos) = (TAU * random(301) - 0.38 * leading).sin_cos();
            visit(HeapedPlume {
                origin: [origin_x, kind.base, origin_z],
                half_width,
                height,
                heading: [cos, sin],
                profile,
                strength,
                age,
            });
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "site coordinates are floors"
    )]
    fn visit_plume_columns(
        &self,
        air: [f64; 2],
        time: f64,
        parameters: Parameters,
        share: f64,
        mut visit: impl FnMut(PlumeColumn),
    ) {
        if parameters.coverage <= 0.0 || share <= 0.0 {
            return;
        }
        let reach = self.heaped_bank_reach();
        let first = air.map(|axis| ((axis - reach) / self.profile.pitch).floor() as i64);
        let last = air.map(|axis| ((axis + reach) / self.profile.pitch).floor() as i64);
        for x in first[0]..=last[0] {
            for z in first[1]..=last[1] {
                self.visit_heaped_plumes([x, z], time, parameters, share, |plume| {
                    if let Some(column) = plume.column(air) {
                        visit(column);
                    }
                });
            }
        }
    }

    pub(super) fn plume_profile(
        &self,
        point: [f64; 3],
        time: f64,
        parameters: Parameters,
        share: f64,
    ) -> f64 {
        let base = self.kind(parameters.kind).base;
        let base_profile = ((point[1] - base) / self.profile.puff_fade).clamp(0.0, 1.0);
        let mut profile = 0.0_f64;
        if base_profile > 0.0 {
            self.visit_plume_columns([point[0], point[2]], time, parameters, share, |source| {
                profile =
                    profile.max(source.plume.strength * source.at(point[1]).min(base_profile));
            });
        }
        profile
    }

    pub(super) fn plume_column(
        &self,
        air: [f64; 2],
        time: f64,
        parameters: Parameters,
        share: f64,
        mut column: Column,
    ) -> ProceduralColumn {
        let kind = self.kind(parameters.kind);
        let (deck_coverage, deck_depth) = if kind.deck > 0.0 {
            self.deck(air, time, parameters, kind)
        } else {
            (0.0, 0.0)
        };
        let deck = Deck::new(deck_coverage, deck_depth, kind.profile);
        let mut sources = Vec::new();
        self.visit_plume_columns(air, time, parameters, share, |source| sources.push(source));

        let mut events = Vec::new();
        let mut coverage = 0.0_f64;
        let mut top = 0.0_f64;
        for source in &sources {
            let origin = source.plume.origin[1] - kind.base;
            let stride = source.plume.height / INTERVALS;
            let mut lower = source.layer(0);
            for layer in 0..PLUME_INTERVALS {
                let upper = source.layer(layer + 1);
                let start = origin + layer as f64 * stride;
                let end = origin + (layer + 1) as f64 * stride;
                if end > 0.0 && lower.max(upper) > 0.0 {
                    let lo = start.max(0.0);
                    let clipped = lower + (upper - lower) * ((lo - start) / stride);
                    // Subdivide the upper sum so shallow grazing columns
                    // still bound the point integral tightly.
                    for j in 0..COLUMN_SUBINTERVALS {
                        let a = f64::from(j) / f64::from(COLUMN_SUBINTERVALS);
                        let b = f64::from(j + 1) / f64::from(COLUMN_SUBINTERVALS);
                        let bottom = lo + a * (end - lo);
                        let high = lo + b * (end - lo);
                        let max =
                            (clipped + a * (upper - clipped)).max(clipped + b * (upper - clipped));
                        let bound = source.plume.strength * max.min(high / self.profile.puff_fade);
                        if bound > 0.0 {
                            events.push((bottom, high, bound));
                        }
                    }
                    let cap = self.profile.puff_fade;
                    let slope = (upper - clipped) / (end - lo);
                    let crossing = if slope < 0.0 {
                        ((clipped - lo / cap) / (1.0 / cap - slope) + lo).clamp(lo, end)
                    } else {
                        end
                    };
                    let peak = source.plume.strength
                        * (clipped + slope * (crossing - lo)).min(crossing / cap);
                    if peak > coverage {
                        coverage = peak;
                        column.age = source.plume.age;
                    }
                    top = top.max(end);
                }
                lower = upper;
            }
        }
        events.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut active = Vec::<(f64, f64, f64)>::new();
        let mut next = events.into_iter().peekable();
        let mut y = 0.0;
        let mut excess = 0.0;
        while next.peek().is_some() || !active.is_empty() {
            while next.peek().is_some_and(|event| event.0 <= y) {
                active.push(next.next().expect("pending profile interval"));
            }
            active.retain(|event| event.1 > y);
            let mut end = next.peek().map_or(f64::INFINITY, |event| event.0);
            let mut max = 0.0_f64;
            for &(_, high, bound) in &active {
                end = end.min(high);
                max = max.max(bound);
            }
            if max > 0.0 {
                excess += deck.excess(y, end, firm(max));
            }
            y = end;
        }
        let heaped_optical_depth = kind.extinction() * excess;
        column.coverage = coverage.max(deck_coverage);
        column.top += top.max(deck_depth);
        column.optical_depth = kind.extinction() * deck.integral() + heaped_optical_depth;
        ProceduralColumn {
            column,
            deck_thickness: deck_depth,
            deck_coverage,
            heaped_top: kind.base + top,
            heaped_optical_depth,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HeapedForm, Profile, Type};

    fn weather() -> Field {
        let kind = Type {
            base: 1600.0,
            depth: [1450.0, 3800.0],
            liquid_water: 0.000_32,
            droplet_radius: 12e-6,
            deck: 0.0,
            profile: [0.25, 0.47],
        };
        Field::new(
            39,
            Profile {
                pitch: 4600.0,
                period: 1800.0,
                detail_mean: 0.5,
                erosion: 0.61,
                puff_fade: 300.0,
                puff_erosion: 0.85,
            },
            vec![Type { deck: 0.15, ..kind }, kind],
        )
        .expect("plume field")
        .with_heaped_form(HeapedForm::Plumes)
    }

    #[test]
    fn each_profile_has_one_connected_body() {
        const SIDE: usize = HEAPED_PLUME_SIDE;
        for volume in HEAPED_PLUME_PROFILES.as_chunks::<PROFILE_VOXELS>().0 {
            let start = volume
                .iter()
                .position(|&value| value > 0)
                .expect("nonempty");
            let mut visited = vec![false; PROFILE_VOXELS];
            let mut pending = vec![start];
            while let Some(index) = pending.pop() {
                if visited[index] || volume[index] == 0 {
                    continue;
                }
                visited[index] = true;
                let [x, z, y] = [index % SIDE, index / SIDE % SIDE, index / SIDE / SIDE];
                if x > 0 {
                    pending.push(index - 1);
                }
                if x + 1 < SIDE {
                    pending.push(index + 1);
                }
                if z > 0 {
                    pending.push(index - SIDE);
                }
                if z + 1 < SIDE {
                    pending.push(index + SIDE);
                }
                if y > 0 {
                    pending.push(index - SIDE * SIDE);
                }
                if y + 1 < SIDE {
                    pending.push(index + SIDE * SIDE);
                }
            }
            assert!(
                volume
                    .iter()
                    .zip(visited)
                    .all(|(&value, reached)| value == 0 || reached)
            );
        }
    }

    #[test]
    fn fair_bank_grows_and_erodes_at_fixed_world_altitudes() {
        let field = weather();
        let parameters = Parameters {
            coverage: 0.50,
            kind: 1.0,
            wind: [0.0; 2],
            time_scale: 1.0,
        };
        let site = [0, 2];
        let cell = field.cell(site[0], site[1], -1);
        let at_age = |age: f64| {
            let time = cell.birth + cell.life * age;
            let mut selected = None;
            field.visit_heaped_plumes(site, time, parameters, 1.0, |plume| {
                if (plume.age - age).abs() < 1e-10 {
                    assert!(selected.replace(plume).is_none());
                }
            });
            selected.expect("same seed-39 generation")
        };
        let [young, mature, old] = [0.15, 0.53, 0.86].map(at_age);
        for phase in [young, old] {
            assert_eq!(
                phase.origin.map(f64::to_bits),
                mature.origin.map(f64::to_bits)
            );
            assert_eq!(phase.origin[1].to_bits(), field.kind(1.0).base.to_bits());
            assert_eq!(
                phase.heading.map(f64::to_bits),
                mature.heading.map(f64::to_bits)
            );
            assert_eq!(
                phase.half_width.map(f64::to_bits),
                mature.half_width.map(f64::to_bits)
            );
            assert_eq!(phase.height.to_bits(), mature.height.to_bits());
            assert_eq!(phase.profile, mature.profile);
        }
        let [x, base, z] = mature.origin;
        let phases = [young, mature, old].map(|p| p.column([x, z]).expect("bank centre"));
        let [juvenile_base, mature_base, old_base] =
            phases.each_ref().map(|p| p.at(base + 0.19 * mature.height));
        let [juvenile_crown, mature_crown, old_crown] =
            phases.each_ref().map(|p| p.at(base + 0.52 * mature.height));
        // Compare within identical world coordinates before the uniform weight.
        // Simply applying a life multiplier to a fixed profile also fails here.
        assert!(juvenile_base > 0.05 && mature_base > 0.1);
        assert!(mature_crown > 0.1 && juvenile_crown < 0.45 * mature_crown);
        assert!(juvenile_base / mature_base > juvenile_crown / mature_crown + 0.15);
        assert!(old_base > 0.0 && old_crown > 0.0);
        assert!(old.strength * old_crown < mature.strength * mature_crown);
        assert!(young.strength < mature.strength && old.strength < mature.strength);
        assert!(at_age(0.001).strength < 0.001 && at_age(0.999).strength < 0.001);
    }

    #[test]
    fn regional_growth_leaves_dry_interiors_and_contiguous_wet_sites() {
        let field = weather();
        let pitch = field.profile.pitch;
        let mut wet_pair = false;
        let mut dry_pair = false;
        for z in -16..=16 {
            for x in -16..16 {
                let centre = [f64::from(x) * pitch, f64::from(z) * pitch];
                let growth = field.regional_weather(centre, 0.50)[0];
                let neighbour = field.regional_weather([centre[0] + pitch, centre[1]], 0.50)[0];
                wet_pair |= growth > 0.85 && neighbour > 0.85;
                dry_pair |= growth == 0.0 && neighbour == 0.0;
                assert!(field.regional_weather(centre, 0.60)[0] >= growth);
            }
        }
        assert!(wet_pair && dry_pair);
    }

    #[test]
    fn intermediate_deck_has_regional_clearings_not_an_overcast_ceiling() {
        let plumes = weather();
        let puffs = weather().with_heaped_form(HeapedForm::Puffs);
        let base = plumes.kind(1.0);
        let deck = Type { deck: 0.58, ..base };
        let parameters = Parameters {
            coverage: 0.726,
            kind: 0.42,
            wind: [0.0; 2],
            time_scale: 1.0,
        };
        let mut opened_pair = false;
        let mut substantial_pair = false;
        for z in -16..=16 {
            for x in -16..16 {
                let pitch = plumes.profile.pitch;
                let points = [x, x + 1].map(|i| [f64::from(i) * pitch, f64::from(z) * pitch]);
                let old = points.map(|p| puffs.deck(p, 0.0, parameters, deck).0);
                let broken = points.map(|p| plumes.deck(p, 0.0, parameters, deck).0);
                opened_pair |=
                    old.iter().all(|&d| d > 0.25) && broken.iter().all(|&d| d.abs() < f64::EPSILON);
                substantial_pair |= broken.iter().all(|&d| d > 0.05);
                let overcast = Type { deck: 1.0, ..base };
                let full = Parameters {
                    coverage: 1.0,
                    ..parameters
                };
                assert_eq!(
                    plumes.deck(points[0], 0.0, full, overcast).0.to_bits(),
                    puffs.deck(points[0], 0.0, full, overcast).0.to_bits()
                );
            }
        }
        assert!(opened_pair && substantial_pair);
    }

    #[test]
    fn regional_front_keeps_staggered_origins_inside_their_sites() {
        let field = weather();
        let pitch = field.profile.pitch;
        let at_coverage = |site, coverage| {
            let mut formations = Vec::new();
            field.visit_heaped_plumes(
                site,
                0.0,
                Parameters {
                    coverage,
                    kind: 1.0,
                    wind: [0.0; 2],
                    time_scale: 1.0,
                },
                1.0,
                |plume| formations.push(plume),
            );
            assert_eq!(formations.len(), 1);
            formations[0]
        };
        let [near, far] = [[0_i64, 2_i64], [-1, 2]].map(|site @ [i, j]| {
            let bank = at_coverage(site, 0.50);
            let wetter = at_coverage(site, 0.56);
            assert_eq!(
                bank.origin.map(f64::to_bits),
                wetter.origin.map(f64::to_bits)
            );
            assert_eq!(
                bank.heading.map(f64::to_bits),
                wetter.heading.map(f64::to_bits),
            );
            let [x, _, z] = bank.origin;
            assert!((i as f64 * pitch..(i + 1) as f64 * pitch).contains(&x));
            assert!((j as f64 * pitch..(j + 1) as f64 * pitch).contains(&z));
            bank
        });
        assert!(far.origin[2] - near.origin[2] > 0.30 * pitch);
        assert_eq!(near.origin[1].to_bits(), far.origin[1].to_bits());
    }

    #[test]
    fn committed_columns_bound_independent_point_samples() {
        let field = weather();
        let parameters = Parameters {
            coverage: 0.72,
            kind: 0.85,
            wind: [0.0; 2],
            time_scale: 1.0,
        };
        let time = 591.25;
        let kind = field.kind(parameters.kind);
        let cell = field.cell(0, 0, 0);
        let mut clear_neighbour = false;
        let mut occupied = 0;
        for ix in -12..=12 {
            let air = [
                cell.centre[0] + f64::from(ix) * 1050.0,
                cell.centre[1] + 650.0,
            ];
            let full = field.procedural_parts(air, time, parameters, 1.0);
            let deck = Deck::new(full.deck_coverage, full.deck_thickness, kind.profile);
            let extent = full.column.top - full.column.base;
            let dz = extent / 2048.0;
            let exact: f64 = (0..2048)
                .map(|i| {
                    let h = (f64::from(i) + 0.5) * dz;
                    let heaped = firm(field.plume_profile(
                        [air[0], kind.base + h, air[1]],
                        time,
                        parameters,
                        1.0,
                    ));
                    deck.at(h).max(heaped) * dz * kind.extinction()
                })
                .sum();
            if full.heaped_optical_depth > 0.0 {
                occupied += 1;
            } else {
                clear_neighbour = true;
            }
            assert!(full.column.optical_depth + 1e-8 >= exact, "{air:?}");
            assert!(
                full.column.optical_depth <= exact * 1.09 + 0.0005,
                "{air:?}: {} vs {exact}",
                full.column.optical_depth
            );
        }
        assert!(
            clear_neighbour && occupied >= 2,
            "clear={clear_neighbour}, occupied={occupied}"
        );
    }
}
