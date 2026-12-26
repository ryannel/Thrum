//! Heaps of cloud in the air-frame lattice: where they stand, how large they are and how they live.
use super::{
    Cell, Column, Field, ProceduralColumn, billow::plume_edge_density, puff::column::Deck,
};
use crate::{Parameters, smooth};
use std::f64::consts::TAU;

/// Voxel count along each axis of a baked plume.
pub const HEAPED_PLUME_SIDE: usize = 33;
const PLUME_INTERVALS: usize = HEAPED_PLUME_SIDE - 1;
const INTERVALS: f64 = PLUME_INTERVALS as f64;
const PROFILE_COUNT: usize = 8;
const COLUMN_SUBINTERVALS: u32 = 16;
// Each half-width is bounded by this fraction of the air-frame pitch.
pub(super) const HALF_WIDTH: f64 = 1.12;
// A rotated support is no wider than the local rectangle's diagonal.
const REACH: f64 = std::f64::consts::SQRT_2 * HALF_WIDTH;
const PROFILE_VOXELS: usize = HEAPED_PLUME_SIDE.pow(3);
/// Unsigned normalized voxel values, ordered by profile, height, Z and X. Zero height is the base,
/// which is as wide as the heap stands on.
pub const HEAPED_PLUME_PROFILES: &[u8; PROFILE_COUNT * PROFILE_VOXELS] =
    include_bytes!("plume-profiles.bin");

/// Where one heap stands, and its age.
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
    /// How much of its profile the heap has: less when it is young or the air is dry.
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
            height: self.height * plume_rise(self.age, crown_delay(local)),
        })
    }

    /// The least and the most that any column of this heap stands of its full height.
    pub fn risen(self) -> [f64; 2] {
        [LATEST, -LATEST].map(|delay| plume_rise(self.age, delay))
    }
}

struct PlumeColumn {
    plume: HeapedPlume,
    grid: [f64; 2],
    height: f64,
}

// Match weather_volume/plume_life.wgsl. A column's own delay lets the towers of a heap rise one
// after another out of the base they share.
fn crown_delay([x, z]: [f64; 2]) -> f64 {
    0.13 * x - 0.08 * z - 0.14 * x * z
}
const LATEST: f64 = 0.35;

/// How much of its full height a column has reached.
fn plume_rise(age: f64, delay: f64) -> f64 {
    0.30 + 0.70 * smooth((age - 0.02 - delay) / 0.45)
}

/// What is left of a profile at a height, 0..=1, of a heap. An old heap thins from its edge inwards,
/// and its top goes first.
fn plume_life(profile: f64, height: f64, age: f64, strength: f64) -> f64 {
    let old = smooth((age - 0.62) / 0.38);
    (profile * strength - old * 0.85 * (1.0 - 0.25 * (1.0 - height))).max(0.0)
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
            self.plume.strength,
        )
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "checked normalized coordinates address only the baked profile"
    )]
    fn at(&self, y: f64) -> f64 {
        let grid = (y - self.plume.origin[1]) / self.height * INTERVALS;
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
            let strength = (std::f64::consts::PI * age).sin().powi(2) * selected * share;
            if strength > 0.0 && (0.0..1.0).contains(&age) {
                visit(cell, age, strength);
            }
        }
    }

    /// Conservative horizontal support radius of a rotated heap, in metres.
    pub fn heaped_bank_reach(&self) -> f64 {
        self.profile.pitch * REACH
    }

    /// How moist the air is, 0..=1. Broad regions differ, so that heaps stand in groups with open
    /// sky between.
    fn moisture(&self, centre: [f64; 2]) -> f64 {
        let [x, z] = centre.map(|axis| axis / self.profile.pitch);
        0.62 * self.noise([x / 4.3 + 2.535, z / 3.6 + 0.77, 0.0], 311)
            + 0.38 * self.noise([x / 1.9 - 0.27, z / 1.7 + 0.39, 0.0], 312)
    }

    /// Visit every heap of one air-frame lattice site.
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
        if let Some(tower) = parameters.tower {
            self.visit_tower(tower, [i, j], parameters.coverage, kind, share, &mut visit);
        }
        // Heaps go into the closed ceiling as the kind of cloud becomes a deck.
        let share = share * (1.0 - smooth((kind.deck - 0.6) / 0.4));
        if parameters.coverage <= 0.0 || share <= 0.0 {
            return;
        }
        // The type before the last is one of banks: wider heaps, lower for their width, that meet.
        let bank = ((self.types.len() - 1) as f64 * (1.0 - parameters.kind)).min(1.0);
        let depth = self.types[self.types.len() - 1].depth;
        let pitch = self.profile.pitch;
        let generation = (time / self.profile.period - self.random(i, j, 0, 1)).floor() as i64;
        for g in [generation.wrapping_sub(1), generation] {
            let cell = self.cell(i, j, g);
            let age = (time - cell.birth) / cell.life;
            if !(0.0..1.0).contains(&age) {
                continue;
            }
            let random = |stream| self.random(i, j, g, stream);
            let wanted = 1.06 - 1.22 * parameters.coverage;
            let moist = 0.62 * self.moisture(cell.centre) + 0.38 * cell.threshold;
            let vigour = smooth((moist - wanted + 0.14) / 0.44);
            if vigour == 0.0 {
                continue;
            }
            let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
            // Many small heaps, and few large ones that tower over them. Banks are all large.
            let size = mix(random(307).powi(2), 0.5 + 0.5 * random(307), bank);
            let width =
                pitch * mix(0.21, 0.74, size) * mix(0.62, 1.2, vigour) * mix(1.0, 1.35, bank);
            let rise = mix(0.92, 1.45, cell.depth) * mix(0.75, 1.15, vigour) * mix(1.0, 0.55, bank);
            let half_width = [1.0 + 0.5 * random(303), 0.85 + 0.2 * random(306)]
                .map(|across| (width * across).min(pitch * HALF_WIDTH));
            let (sin, cos) = (TAU * random(301)).sin_cos();
            visit(HeapedPlume {
                origin: [cell.centre[0], kind.base, cell.centre[1]],
                half_width,
                height: (width * rise).min(0.7 * depth[1]),
                heading: [cos, sin],
                profile: (random(304) * PROFILE_COUNT as f64) as usize,
                // The last of an old heap goes with its strength. It once went all at once.
                strength: smooth(age / 0.10)
                    * smooth((1.0 - age) / 0.12)
                    * mix(0.7, 1.0, vigour)
                    * share,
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
        if share <= 0.0 || (parameters.coverage <= 0.0 && parameters.tower.is_none()) {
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
        let mut profile = 0.0_f64;
        self.visit_plume_columns([point[0], point[2]], time, parameters, share, |source| {
            profile = profile.max(source.at(point[1]));
        });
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
            let stride = source.height / INTERVALS;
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
                        let bound =
                            (clipped + a * (upper - clipped)).max(clipped + b * (upper - clipped));
                        if bound > 0.0 {
                            events.push((bottom, high, bound));
                        }
                    }
                    if clipped.max(upper) > coverage {
                        coverage = clipped.max(upper);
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
                excess += deck.excess(y, end, plume_edge_density(max, 0.0, end));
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
pub(super) mod tests {
    use super::*;
    use crate::{HeapedForm, Profile, Type};

    pub(in crate::field) fn weather() -> Field {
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
                puff_erosion: 0.78,
            },
            vec![Type { deck: 0.15, ..kind }, kind],
        )
        .expect("plume field")
        .with_heaped_form(HeapedForm::Plumes)
    }

    fn at(coverage: f64) -> Parameters {
        Parameters {
            coverage,
            kind: 1.0,
            wind: [0.0; 2],
            time_scale: 1.0,
            tower: None,
        }
    }

    #[test]
    fn a_heap_is_widest_near_its_level_base_and_clear_at_the_edge_of_its_box() {
        const SIDE: usize = HEAPED_PLUME_SIDE;
        for volume in HEAPED_PLUME_PROFILES.as_chunks::<PROFILE_VOXELS>().0 {
            let inside = |y: usize| {
                let layer = &volume[y * SIDE * SIDE..(y + 1) * SIDE * SIDE];
                layer.iter().filter(|&&value| value > 0).count()
            };
            let widest = (0..SIDE).map(inside).max().unwrap();
            assert!(inside(0) * 3 > widest * 2 && inside(20) * 2 < widest);
            assert_eq!(inside(SIDE - 1), 0);
            for (index, &value) in volume.iter().enumerate() {
                let edge = [index % SIDE, index / SIDE % SIDE]
                    .iter()
                    .any(|&at| at == 0 || at + 1 == SIDE);
                assert!(!edge || value == 0);
            }
        }
    }

    #[test]
    fn a_heap_has_gone_before_its_time_is_up() {
        let left = |age: f64| {
            let strength = smooth((1.0 - age) / 0.12);
            plume_life(1.0, 0.0, age, strength)
        };
        assert!(left(0.8) > 0.4);
        assert!(left(0.97) < 0.02, "{}", left(0.97));
        let field = weather();
        for i in -6..=6 {
            for step in 0..60 {
                let time = f64::from(step) * 60.0;
                field.visit_heaped_plumes([i, 0], time, at(0.6), 1.0, |heap| {
                    assert!(heap.age < 0.99 || heap.strength < 0.03, "{heap:?}");
                });
            }
        }
    }

    #[test]
    fn a_heap_rises_out_of_its_base_and_thins_away_in_one_place() {
        let field = weather();
        let site = (0..64)
            .map(|index| [index % 8, index / 8])
            .find(|&[i, j]| {
                let mut found = false;
                field.visit_heaped_plumes([i, j], 0.0, at(0.9), 1.0, |_| found = true);
                found
            })
            .expect("a heap in moist air");
        let cell = field.cell(site[0], site[1], -1);
        let aged = |age: f64| {
            let mut selected = None;
            let time = cell.birth + cell.life * age;
            field.visit_heaped_plumes(site, time, at(0.9), 1.0, |plume| {
                if (plume.age - age).abs() < 1e-9 {
                    selected = Some(plume);
                }
            });
            selected.expect("the same generation")
        };
        let [young, mature, old] = [0.12, 0.6, 0.93].map(aged);
        for phase in [young, old] {
            assert_eq!(phase.origin, mature.origin);
            assert_eq!(phase.half_width, mature.half_width);
            assert_eq!(phase.heading, mature.heading);
            assert_eq!(phase.profile, mature.profile);
        }
        let [x, base, z] = mature.origin;
        let columns = [young, mature, old].map(|plume| plume.column([x, z]).expect("its middle"));
        assert!(columns[0].height < 0.6 * columns[1].height);
        let foot = columns
            .each_ref()
            .map(|column| column.at(base + 0.1 * column.height));
        assert!(
            foot[0] > 0.5 && foot[1] > 0.9 && foot[2] < 0.5 * foot[1],
            "{foot:?}"
        );
        assert!(aged(0.001).strength < 0.01 && old.strength > 0.5);
        for plume in [young, mature, old] {
            let [least, most] = plume.risen();
            let column = plume.column([x + 0.3 * plume.half_width[0], z]).unwrap();
            assert!((least..=most).contains(&(column.height / plume.height)));
        }
    }

    #[test]
    fn more_cover_adds_heaps_and_moves_none() {
        let field = weather();
        let count = |coverage| {
            let mut plumes = Vec::new();
            for site in 0..1024 {
                let site = [site % 32, site / 32];
                field.visit_heaped_plumes(site, 700.0, at(coverage), 1.0, |plume| {
                    plumes.push(plume.origin.map(f64::to_bits));
                });
            }
            plumes
        };
        let [few, half, full] = [0.3, 0.5, 1.0].map(count);
        assert!(!few.is_empty() && 2 * few.len() < half.len() && half.len() < full.len());
        assert!(few.iter().all(|heap| half.contains(heap)));
        assert!(half.iter().all(|heap| full.contains(heap)));
    }

    #[test]
    fn committed_columns_bound_independent_point_samples() {
        let field = weather();
        let parameters = Parameters {
            coverage: 0.72,
            kind: 0.85,
            wind: [0.0; 2],
            time_scale: 1.0,
            tower: None,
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
                    let point = [air[0], kind.base + h, air[1]];
                    let profile = field.plume_profile(point, time, parameters, 1.0);
                    let heaped = plume_edge_density(profile, 0.0, h);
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
