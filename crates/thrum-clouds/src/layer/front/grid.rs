//! Exact tile overlap for smooth supports. Fine erosion is evaluated inside
//! the interpolated coarse support, never during the authoritative query.
use bytemuck::{Pod, Zeroable};
use thrum_cloud_model::{Condensate, FrontFrame, MixedLayer};

pub(super) const SIZE: [u32; 3] = [224, 80, 96];
const TILE: u32 = 8;
const TILES: [u32; 3] = [SIZE[0] / TILE, SIZE[1] / TILE, SIZE[2] / TILE];
const BANK_COUNT: usize = (TILES[0] * TILES[1] * TILES[2]) as usize;
// Keep the same overlap bins at both sample spacings.
const SHALLOW_TILES: [u32; 3] = [16, 2, 16];
pub(super) const MIXED_ROWS: u32 = SHALLOW_TILES[1] * TILE;
const COUNT: usize = BANK_COUNT + (SHALLOW_TILES[0] * SHALLOW_TILES[1] * SHALLOW_TILES[2]) as usize;
// A shallow support fits inside a diameter of two site spacings, less
// than three horizontal tiles. The two vertical tiles cover every height.
const PER_HEAD: usize = 4 * 4 * SHALLOW_TILES[1] as usize;
// Six high bits identify the group. The remaining bits select its
// parcels in original order. At most 52 groups can occupy a tile.
const GROUP: u32 = 26;
const GROUPS: usize = thrum_cloud_model::Front::MAX_PARCELS.div_ceil(GROUP as usize);
const _: () = assert!(GROUPS <= 1 << (u32::BITS - GROUP));

// Reserve only the kinds of supports this source can produce.
// A storage binding needs at least one complete parcel even in clear air.
#[derive(Clone, Copy)]
pub(super) struct Capacity {
    sources: usize,
    indices: usize,
}

impl Capacity {
    pub(super) fn for_source(source: &thrum_cloud_model::Front) -> Self {
        let line = usize::from(source.has_cold_pool());
        let mixed = source.mixed_parcel_capacity();
        Self {
            sources: (line * thrum_cloud_model::Front::MAX_PARCELS + mixed).max(1),
            indices: COUNT + 1 + line * GROUPS * BANK_COUNT + mixed * PER_HEAD,
        }
    }

    pub(super) fn bytes(self) -> [u64; 2] {
        [
            (self.sources * size_of::<SourceParcel>()) as u64,
            (self.indices * size_of::<u32>()) as u64,
        ]
    }
}

// The density texture and column lattice have the same horizontal
// centres. A column with neither deck nor line needs only a clear
// tile in the deep binding.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a fixed 96 by 96 column lattice"
)]
pub(super) fn volume(source: &thrum_cloud_model::Front) -> [u32; 3] {
    if source.has_cold_pool() {
        SIZE
    } else if source.has_deck() {
        let n = thrum_cloud_model::Deck::SIDE as u32;
        [n, if source.deck_layers() > 1 { 64 } else { 40 }, n]
    } else {
        [64, 8, 8]
    }
}

/// Use the finer pitch when the ordinary lattice would have less
/// than a 4 by 4 footprint per potential head. The count belongs to
/// the forcing, so cloud growth never resizes the volume.
pub(super) fn mixed_volume(source: &thrum_cloud_model::Front) -> [u32; 3] {
    let count = source.mixed_parcel_capacity();
    if count == 0 {
        return [1; 3];
    }
    let side = if count * 16 > 128 * 128 { 192 } else { 128 };
    [side, MIXED_ROWS, side]
}

/// Clamp the grid to the selected source's domain at setup, never to the
/// camera. The filtering apron falls outside all parcel bounds.
#[derive(Clone, Copy, Debug)]
pub(super) struct Grid {
    pub low: [f32; 3],
    pub span: [f32; 3],
    period: f32,
}

impl Grid {
    pub(super) fn shadow_profile(
        &self,
        source: &thrum_cloud_model::Front,
        depth: f32,
        air: [f32; 4],
        upper: [f32; 4],
    ) -> ShadowProfile {
        let mixed = source.mixed_parcel_capacity() > 0;
        if depth > 0. && !mixed && upper[3] == 0. {
            return ShadowProfile::Deck(self.low[1] + self.span[1]);
        }
        let levels = self.shadow_levels(
            source.has_cold_pool(),
            depth,
            source.deck_layers(),
            air,
            upper,
        );
        // Pick the mode by source. An empty instant between two
        // pulses must not change the projection of the whole sky.
        if mixed && !source.has_deck() {
            ShadowProfile::Mixed {
                top: levels[3],
                ice: [upper[2] - upper[3], upper[2]],
            }
        } else {
            ShadowProfile::Heights(levels)
        }
    }

    /// Depth at zero is always retained for surface receivers. Use the
    /// source bounds so passing a cloud or moving the eye never shifts
    /// the intervals. Spend the shortest intervals where receivers cross
    /// the bank and include the tops of independent higher layers.
    fn shadow_levels(
        &self,
        storm: bool,
        depth: f32,
        layers: u8,
        air: [f32; 4],
        upper: [f32; 4],
    ) -> [f32; 4] {
        let floor = self.low[1];
        let ceiling = floor + self.span[1];
        let middle = if air[3] > 0. {
            air[2] + 1. / air[3]
        } else {
            0.
        };
        let base = upper[2] - upper[3];
        let top = ceiling.max(middle).max(upper[2]).max(1.);
        let mut heights = if storm {
            // Reserve resolution for low shower shafts and the inflow base.
            [0.05 * top, 0.15 * top, 0.4 * top, top]
        } else if layers >= 2 && depth > 0. {
            // Cap, intervening air and lee wave.
            [
                floor + depth,
                floor + 2. * depth,
                ceiling - 1.5 * depth,
                top,
            ]
        } else if depth > 0. {
            [0.35 * depth, 0.85 * depth, ceiling.min(1.3 * depth), top]
        } else if middle > 0. {
            [air[2], middle, base, top]
        } else {
            [base, base + upper[3] / 3., base + 2. * upper[3] / 3., top]
        };
        // Preserve the clear layer below the ice when there is no
        // independent deep volume. Fall back to ordered subdivisions
        // when two supports overlap or a layer is absent.
        if depth > 0. && upper[2] > ceiling {
            heights[2] = ceiling;
        }
        if heights[0] <= 0. || heights.windows(2).any(|ab| ab[0] >= ab[1]) {
            heights = [0.25 * top, 0.5 * top, 0.75 * top, top];
        }
        heights
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "finite, bounded sounding and wind range"
    )]
    pub(super) fn new(source: &thrum_cloud_model::Front) -> Self {
        let [lo, hi] = source.bounds();
        if source.has_deck() {
            return Self {
                low: lo.map(|v| v as f32),
                period: MixedLayer::PERIOD as f32,
                span: std::array::from_fn(|i| (hi[i] - lo[i]) as f32),
            };
        }
        let padding: [f64; 3] =
            std::array::from_fn(|i| (hi[i] - lo[i]) * 2.0 / f64::from(SIZE[i] - 4));
        Self {
            low: std::array::from_fn(|i| (lo[i] - padding[i]) as f32),
            period: MixedLayer::PERIOD as f32,
            span: std::array::from_fn(|i| (hi[i] - lo[i] + 2.0 * padding[i]) as f32),
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "a bounded shallow support crosses at most one periodic seam per axis"
    )]
    fn shallow_tiles(&self, p: &SourceParcel, mut visit: impl FnMut(usize)) {
        let range = |axis: usize| {
            let width = SHALLOW_TILES[axis].cast_signed();
            let unit = width as f32 / self.period;
            let radius = 1.0 / p.inverse[axis];
            let begin = ((p.centre[axis] - radius) * unit).floor() as i32;
            let end = ((p.centre[axis] + radius) * unit).floor() as i32;
            debug_assert!(end - begin < 4);
            (begin..=end).map(move |i| i.rem_euclid(width).cast_unsigned())
        };
        for z in range(2) {
            for y in 0..SHALLOW_TILES[1] {
                for x in range(0) {
                    visit(
                        BANK_COUNT + (x + SHALLOW_TILES[0] * (y + SHALLOW_TILES[1] * z)) as usize,
                    );
                }
            }
        }
    }

    fn visit(&self, p: &SourceParcel, shallow: bool, visit: impl FnMut(usize)) {
        if shallow {
            self.shallow_tiles(p, visit);
        } else {
            self.tiles(p, visit);
        }
    }

    #[expect(
        clippy::cast_sign_loss,
        clippy::cast_possible_truncation,
        reason = "clamped to the finite grid"
    )]
    fn tiles(&self, p: &SourceParcel, mut visit: impl FnMut(usize)) {
        let range = |i: usize| {
            let tile = |v: f32| {
                ((v - self.low[i]) * TILES[i] as f32 / self.span[i])
                    .clamp(0.0, (TILES[i] - 1) as f32) as usize
            };
            let r = 1.0 / p.inverse[i];
            tile(p.centre[i] - r + p.drift[i].min(0.0))
                ..=tile(p.centre[i] + r + p.drift[i].max(0.0))
        };
        for z in range(2) {
            for y in range(1) {
                for x in range(0) {
                    visit(x + (y + z * TILES[1] as usize) * TILES[0] as usize);
                }
            }
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct SourceParcel {
    centre: [f32; 4],
    inverse: [f32; 4],
    composition: [f32; 4],
    drift: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct Parameters {
    pub origin: [f32; 4],
    pub direction: [f32; 4],
    pub minimum: [f32; 4],
    pub span: [f32; 4],
    pub sun: [f32; 4],
    pub receiver: [f32; 4],
    pub detail: [f32; 4],
    pub outflow: [f32; 4],
    pub phases: [f32; 4],
    pub air: [f32; 4],
    pub upper: [f32; 4],
    pub lag: [f32; 4],
    pub plume: [f32; 4],
    pub deck: [f32; 4],
    pub overturn: [f32; 4],
    pub lift: [f32; 4],
    pub occupied: [[f32; 4]; 2],
    pub levels: [f32; 4],
    pub freezing: [f32; 4],
}

/// Prefix offsets, a final sentinel, then masks for the storm and ordinary
/// indices for bounded shallow cells. Only upload the used prefix.
pub(super) struct Bins {
    pub sources: Vec<SourceParcel>,
    pub indices: Vec<u32>,
    pub line_count: usize,
    offsets: Vec<u32>,
    pub phases: [f32; 4],
    pub rain_top: f32,
    pub occupied: [[f32; 4]; 2],
}

impl Bins {
    // The column includes falling water all the way down to the
    // lower boundary. A dry column only occupies its liquid layer.
    // The shader adds one vertical cell for linear filtering.
    fn cover_deck(&mut self, grid: Grid, columns: &[[f32; 4]]) {
        let ceiling = grid.low[1] + grid.span[1];
        let [mut bottom, mut top] = [ceiling, grid.low[1]];
        let mut wet = false;
        for &[base, limit, liquid, rain] in columns {
            if liquid > 0.0 || rain > 0.0 {
                bottom = bottom.min(base);
                top = top.max(limit);
                wet |= rain > 0.0;
            }
        }
        self.rain_top = if wet { ceiling } else { grid.low[1] };
        self.occupied[0][..3].copy_from_slice(&grid.low);
        for i in [0, 2] {
            self.occupied[1][i] = grid.low[i] + grid.span[i];
        }
        self.occupied[0][1] = if wet { grid.low[1] } else { bottom };
        self.occupied[1][1] = top;
    }

    pub(super) fn new(capacity: Capacity) -> Self {
        Self {
            sources: Vec::with_capacity(capacity.sources),
            indices: Vec::with_capacity(capacity.indices),
            line_count: 0,
            offsets: vec![0; COUNT],
            phases: [0.0; 4],
            rain_top: 0.0,
            occupied: [[0.0; 4]; 2],
        }
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "caps bound the radii, tile count and source count below u32::MAX"
    )]
    pub(super) fn fill(&mut self, mut grid: Grid, frame: Option<&FrontFrame>) {
        if let Some(layer) = frame.and_then(FrontFrame::mixed_layer) {
            grid.period = layer.period() as f32;
        }
        self.sources.clear();
        // One sounding supplies a common condensation height and fall
        // vector. Leave the ice path disabled above the entire domain.
        self.phases = [0.0, 0.0, 0.0, grid.low[1] + grid.span[1]];
        self.rain_top = grid.low[1];
        let line = frame.map_or(&[][..], FrontFrame::parcels);
        self.line_count = line.len();
        self.occupied = [[0.0; 4]; 2];
        let apron: [f32; 3] = std::array::from_fn(|i| grid.span[i] * 1.25 / SIZE[i] as f32);
        if let Some(deck) = frame.and_then(FrontFrame::deck) {
            self.cover_deck(grid, deck.columns());
        } else if !line.is_empty() {
            for i in 0..3 {
                self.occupied[0][i] = grid.low[i] + grid.span[i];
                self.occupied[1][i] = grid.low[i];
            }
        }
        let other = frame
            .and_then(FrontFrame::mixed_layer)
            .map_or(&[][..], MixedLayer::parcels);
        for p in line.iter().chain(other) {
            let mut composition = [0.0; 4];
            let slot = match p.phase {
                Condensate::Cloud => 0,
                Condensate::Ice => 1,
                Condensate::Rain => 2,
            };
            composition[slot] = p.concentration as f32;
            let radius = p.radii.map(|v| v.max(0.001) as f32);
            // Store the lower X/Z anchor of an inclined stem. One
            // linear weight and a full displacement also describe a
            // sloping shower. The payload remains four vec4s.
            let [dx, dz] = p
                .spread
                .map_or(p.incline, |s| s.travel.map(|v| 0.5 * v))
                .map(|v| v as f32);
            let mut travel = [
                p.descent[0] as f32,
                0.0,
                p.descent[2] as f32,
                (1.0 / (-p.descent[1]).max(0.001)) as f32,
            ];
            composition[3] = 1.0;
            if let Some(ice) = p.spread {
                // Use the young anchor and widest radii for binning.
                travel = [2.0 * dx, 0.0, 2.0 * dz, ice.dilution as f32];
                composition[3] = ice.area_ratio as f32;
            } else if p.incline.iter().any(|v| v.abs() > 0.0) {
                travel = [2.0 * dx, 0.0, 2.0 * dz, -0.5 / radius[1]];
                composition[3] = 0.5 + p.centre[1] as f32 * travel[3];
            }
            let parcel = SourceParcel {
                centre: [
                    p.centre[0] as f32 - dx,
                    p.centre[1] as f32,
                    p.centre[2] as f32 - dz,
                    p.floor as f32,
                ],
                inverse: [
                    1.0 / radius[0],
                    1.0 / radius[1],
                    1.0 / radius[2],
                    1.0 / (0.4 * radius[1]).min(350.0),
                ],
                composition,
                drift: travel,
            };
            match p.phase {
                Condensate::Cloud => {}
                Condensate::Ice => {
                    let bottom = parcel.centre[1] - radius[1] - grid.span[1] / SIZE[1] as f32;
                    self.phases[3] = self.phases[3].min(bottom);
                }
                Condensate::Rain => {
                    // Include the trilinear footprint just beyond the deposit.
                    let top = parcel.centre[1] + radius[1] + grid.span[1] / SIZE[1] as f32;
                    self.rain_top = self.rain_top.max(top);
                    // Only the subcloud shaft supplies the shared path
                    // from cloud base to the ground.
                    // At saturation the base itself is the datum.
                    if p.descent[1] < 0. || p.floor < 0. {
                        self.phases[0] = parcel.drift[0];
                        self.phases[1] = parcel.drift[2];
                        self.phases[2] = parcel.drift[3];
                    }
                }
            }
            if self.sources.len() < self.line_count {
                // Both extrema of the sloping rain path, the condensation
                // floor and a full trilinear footprint with room for rounding.
                for i in 0..3 {
                    let travel = parcel.drift[i];
                    let mut lo = parcel.centre[i] - radius[i] + travel.min(0.0);
                    if i == 1 {
                        lo = lo.max(parcel.centre[3]);
                    }
                    let hi = parcel.centre[i] + radius[i] + travel.max(0.0);
                    self.occupied[0][i] = self.occupied[0][i].min(lo - apron[i]);
                    self.occupied[1][i] = self.occupied[1][i].max(hi + apron[i]);
                }
            }
            self.sources.push(parcel);
        }
        self.index(grid);
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "counts fit in the index buffer"
    )]
    fn index(&mut self, grid: Grid) {
        // Visit in parcel order so all members of one group touch a tile
        // before any member of the next. Count each group only once.
        self.indices.clear();
        self.indices.resize(COUNT + 1, 0);
        self.offsets[..BANK_COUNT].fill(u32::MAX);
        for (i, p) in self.sources.iter().enumerate() {
            let group = i as u32 / GROUP;
            grid.visit(p, i >= self.line_count, |tile| {
                if tile >= BANK_COUNT || self.offsets[tile] != group {
                    self.indices[tile + 1] += 1;
                    self.offsets[tile] = group;
                }
            });
        }
        self.indices[0] = (COUNT + 1) as u32;
        for i in 0..COUNT {
            self.indices[i + 1] += self.indices[i];
            self.offsets[i] = self.indices[i];
        }
        debug_assert!(self.indices[COUNT] as usize <= self.indices.capacity());
        self.indices.resize(self.indices[COUNT] as usize, 0);
        for (i, p) in self.sources.iter().enumerate() {
            let group = i as u32 / GROUP;
            let bit = 1u32 << (i as u32 % GROUP);
            grid.visit(p, i >= self.line_count, |tile| {
                let cursor = self.offsets[tile];
                let end = cursor as usize;
                if tile >= BANK_COUNT {
                    self.indices[end] = i as u32;
                } else if cursor > self.indices[tile] && self.indices[end - 1] >> GROUP == group {
                    self.indices[end - 1] |= bit;
                    return;
                } else {
                    self.indices[end] = (group << GROUP) | bit;
                }
                self.offsets[tile] += 1;
            });
        }
    }
}

pub(super) fn shader() -> String {
    let [x, y, z] = SHALLOW_TILES;
    format!(
        "const FRONT_TILE:u32={TILE}u;\nconst FRONT_GROUP:u32={GROUP}u;\nconst BANK_TILES:u32={BANK_COUNT}u;\nconst MIXED_GRID:vec3<u32> = vec3({x}u,{y}u,{z}u);\nconst DECK_SIDE:f32={}.0;\n{}{}",
        thrum_cloud_model::Deck::SIDE,
        super::optics::shader(),
        concat!(
            include_str!("clip.wgsl"),
            "\n",
            include_str!("params.wgsl"),
            "\n",
            include_str!("scatter.wgsl")
        )
    )
}

pub(super) fn fill_shader() -> String {
    shader() + include_str!("mixing.wgsl") + include_str!("fill.wgsl")
}

pub(super) fn lighting_shader() -> String {
    shader()
        + thrum_render::atmosphere::GPU_CLOUD_SECTION_SHADER_SOURCE
        + include_str!("moments.wgsl")
        + include_str!("diffusion.wgsl")
        + include_str!("light.wgsl")
        + include_str!("deck_shadow.wgsl")
}

/// At low Sun the datum intercept of a high point can be much farther
/// away than the point itself. Cover the approach from both ends of
/// the profile across the entire aerial volume. Use the same height
/// h = d sin(e) + b d² as the light trace when projecting back.
fn receivers(
    camera: [f32; 3],
    datum: f32,
    sun: [f32; 3],
    size: u32,
    broad_top: Option<f32>,
) -> ([f32; 4], f32) {
    let [sx, sy, sz] = sun;
    let (width, distance, bend) = if let Some(h) = broad_top {
        let b = (sx * sx + sz * sz) / (2. * thrum_render::atmosphere::PLANET_RADIUS_METRES);
        let reach = 2. * h / (sy.abs() + (sy * sy + 4. * b * h).sqrt());
        (72_000. + reach, -0.5 * reach, b)
    } else {
        (32_000., (datum - camera[1]) / sy.max(1e-4), 0.)
    };
    #[expect(clippy::cast_precision_loss, reason = "bounded shadow texture extent")]
    let texel = width / size as f32;
    let snap = |v: f32| (v / texel).floor() * texel - width * 0.5;
    (
        [
            snap(camera[0] + distance * sx),
            snap(camera[2] + distance * sz),
            width,
            datum,
        ],
        bend,
    )
}

/// The first lane of FrontParams is a positive sample height,
/// zero for a centred section or negative for a section weighted
/// towards the lower tenth of the column. The latter reserves the
/// fourth channel of the texture for independent upper ice.
#[derive(Clone, Copy)]
pub(super) enum ShadowProfile {
    Heights([f32; 4]),
    Deck(f32),
    Mixed { top: f32, ice: [f32; 2] },
}

impl ShadowProfile {
    pub(super) fn levels(self) -> [f32; 4] {
        match self {
            Self::Heights(levels) => levels,
            Self::Deck(top) => [0., 0., 0., top],
            Self::Mixed { top, ice } => [-0.1 * top, ice[0], ice[1], top],
        }
    }
}

pub(super) fn sunlight(
    camera: [f32; 3],
    y: f32,
    sun: [f32; 3],
    size: u32,
    broad_top: Option<f32>,
    profile: ShadowProfile,
    active: bool,
) -> ([f32; 4], f32, thrum_render::atmosphere::GpuSunMapping) {
    use thrum_render::atmosphere::GpuSunMapping;
    let [sx, sy, sz] = sun;
    let section = !matches!(profile, ShadowProfile::Heights(_));
    let (receiver, bend) = if section {
        // Keep the entire footprint around the observer. The section
        // incorporates the slant, including rays missing the datum.
        let (width, b) = if broad_top.is_some() {
            (
                72_000.,
                0.5 / thrum_render::atmosphere::PLANET_RADIUS_METRES,
            )
        } else {
            (32_000., 0.)
        };
        (
            [camera[0] - 0.5 * width, camera[2] - 0.5 * width, width, y],
            b,
        )
    } else {
        receivers(camera, y, sun, size, broad_top)
    };
    let width = receiver[2];
    // A section has a well-defined horizontal ray. Keep its shade
    // through sunset. Planet occlusion belongs to the atmosphere.
    let limit = match profile {
        ShadowProfile::Mixed { top, .. } => Some(top),
        _ => broad_top,
    };
    let validity = if let Some(top) = limit {
        let r = thrum_render::atmosphere::PLANET_RADIUS_METRES;
        let horizon = (top * 2. / r).sqrt() + 32_000. / r;
        ((sy + horizon) * 25. + 1.).clamp(0., 1.)
    } else {
        (sy * 25.0).clamp(0.0, 1.0)
    };
    // At the sunward crossing the local Sun sine is positive even
    // when it is below the observer's tangent. The volume uses this
    // slope to set its sampling rate. Zero means no eligible path.
    let slope = if limit.is_some() {
        sy.abs().max(f32::EPSILON)
    } else {
        sy
    };
    let mapping = GpuSunMapping {
        region: [
            receiver[0],
            receiver[1],
            receiver[0] + width,
            receiver[1] + width,
        ],
        plane_drift: [
            receiver[3],
            0.0,
            0.0,
            f32::from(u8::from(active && validity > 0.)),
        ],
        path_border: [sx, slope, sz, 2400.0],
        far: [0.0, 0.0, if section { 2.0 } else { 1.0 }, bend],
        near: profile.levels().map(|height| y + height),
        middle: [if section { sy } else { 0. }, 0., 0., 0.],
    };

    (receiver, validity, mapping)
}

#[cfg(test)]
mod tests {
    use super::*;
    use thrum_cloud_model::{ColdPool, Front, Parameters, Sounding, State};

    fn expand(entries: &[u32]) -> Vec<u32> {
        let mut ids = Vec::new();
        for word in entries {
            let base = (word >> GROUP) * GROUP;
            let mut bits = word & ((1 << GROUP) - 1);
            assert_ne!(bits, 0);
            while bits != 0 {
                ids.push(base + bits.trailing_zeros());
                bits &= bits - 1;
            }
        }
        ids
    }

    fn check_stem_packing(bins: &Bins, frame: &FrontFrame) {
        let mut found = false;
        for (src, packed) in frame.parcels().iter().zip(&bins.sources) {
            if packed.drift[3] >= 0.0 {
                continue;
            }
            found = true;
            for step in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                let y = f64::from(packed.centre[1]) + step * src.radii[1];
                let t = (f64::from(packed.composition[3]) - y * f64::from(packed.drift[3]))
                    .clamp(0.0, 1.0);
                for (i, axis) in [0, 2].into_iter().enumerate() {
                    let centre = f64::from(packed.centre[axis]) + t * f64::from(packed.drift[axis]);
                    let expected = src.centre[axis] + step * src.incline[i];
                    assert!((centre - expected).abs() < 0.01);
                }
            }
        }
        assert!(found, "this sounding must exercise inclined updrafts");
    }

    #[test]
    fn coastal_summit_and_air_stay_inside_the_sun_map_at_dusk() {
        for sine in [0.129_f32, 0.01586, 0.006, 0.0001, 0., -0.01] {
            let cos = (1. - sine * sine).sqrt();
            let sun = [0.6 * cos, sine, 0.8 * cos];
            let camera = [516., 3.8, -153.];
            let ([x, z, width, _], valid, map) = sunlight(
                camera,
                0.,
                sun,
                256,
                Some(2500.),
                ShadowProfile::Heights([530., 1292., 1976., 2500.]),
                true,
            );
            let b = map.far[3];
            assert!((valid - 1.).abs() <= f32::EPSILON);
            assert!(
                map.path_border[1] > 0. && (map.path_border[1] - sine.abs()).abs() <= f32::EPSILON
            );
            for h in [0., 535.7, 782.7, 1520., 2500.] {
                // Independent positive root by bisection. The complete
                // 32 km volume must fit inside the 2.4 km border.
                let (mut lo, mut hi) = (0., 300_000.);
                for _ in 0..28 {
                    let d = f32::midpoint(lo, hi);
                    if d * sine.abs() + b * d * d < h {
                        lo = d;
                    } else {
                        hi = d;
                    }
                }
                for (i, min) in [(0, x), (2, z)] {
                    let p = camera[i] - lo * sun[i] - min;
                    assert!(p > 34400. && p < width - 34400., "{p} / {width} {sine} {h}");
                }
            }
        }
    }

    #[test]
    fn deck_bounds_include_all_layers_falling_water_and_the_last_clear_frame() {
        let grid = Grid {
            low: [-100., -40., -500.],
            span: [200., 3040., 1000.],
            period: 0.,
        };
        let mut bins = Bins::new(Capacity {
            sources: 1,
            indices: 1,
        });
        let empty = [0.; 4];
        let stratus = [412., 620., 0.38, 0.];
        let lens = [2000., 2480., 0.31, 0.];
        bins.cover_deck(grid, &[empty, stratus, empty, lens]);
        assert_eq!(bins.occupied[0][..3], [-100., 412., -500.]);
        assert_eq!(bins.occupied[1][..3], [100., 2480., 500.]);
        assert_eq!(bins.rain_top, grid.low[1]);
        bins.cover_deck(grid, &[stratus, [800., 1200., 0., 0.2]]);
        assert_eq!(bins.occupied[0][1], grid.low[1]);
        assert_eq!(bins.occupied[1][1], 1200.);
        assert!(bins.rain_top >= 1200.);
        bins.cover_deck(grid, &[empty; 2]);
        assert!(bins.occupied[0][1] > bins.occupied[1][1]);
        assert_eq!(bins.rain_top, grid.low[1]);
    }

    #[test]
    fn deck_section_keeps_the_signed_sun_across_the_horizon() {
        let camera = [516., 3.8, -153.];
        let datum = 12.;
        let top = 2500.;
        let limit = thrum_render::atmosphere::PLANET_RADIUS_METRES;
        for sine in [1_f32, 0.129, 0.01586, 0.0001, 0., -0.01] {
            let cos = (1. - sine * sine).sqrt();
            let sun = [0.6 * cos, sine, 0.8 * cos];
            let ([x, z, width, y], valid, map) = sunlight(
                camera,
                datum,
                sun,
                256,
                Some(top),
                ShadowProfile::Deck(top),
                true,
            );
            assert!((valid - 1.).abs() <= f32::EPSILON);
            assert!((map.far[2] - 2.).abs() <= f32::EPSILON);
            assert!((map.middle[0] - sine).abs() <= f32::EPSILON);
            assert!(map.path_border[1] > 0.);
            assert!((y - datum).abs() < 1e-4);
            assert!((map.near[3] - datum - top).abs() < 1e-4);
            assert!((x + 0.5 * width - camera[0]).abs() < 0.01);
            assert!((z + 0.5 * width - camera[2]).abs() < 0.01);
            assert!((2. * map.far[3] * limit - 1.).abs() <= f32::EPSILON);
            // At either end of the 32 km aerial volume and at the
            // 783 m promontory, advancing along the curved path must
            // preserve the transverse coordinate. Use the planet
            // radius directly for the independent endpoint.
            for r in [-32_000., 0., 3300., 32_000.] {
                let v = |r: f32, h: f32| cos * (h - map.far[3] * r * r) - map.middle[0] * r;
                let travel = 750.;
                let end = r + travel * cos;
                let rise = travel * sine + (end * end - r * r) / (2. * limit);
                assert!((v(r, 783.) - v(end, 783. + rise)).abs() < 0.005);
            }
        }
    }

    #[test]
    fn shadow_profiles_cover_the_column_and_resolve_low_cloud() {
        let grid = |bottom: f32, top: f32| Grid {
            low: [0., bottom, 0.],
            span: [0., top - bottom, 0.],
            period: 0.,
        };
        let empty = [0.; 4];
        let ice = [0., 0., 10200., 1600.];
        let bank = grid(-20., 92.).shadow_levels(false, 44., 1, empty, empty);
        let storm = grid(-500., 14100.).shadow_levels(true, 0., 0, empty, ice);
        let lens = grid(930., 6320.).shadow_levels(false, 1060., 2, empty, empty);
        let veil = grid(-1., 1.).shadow_levels(false, 0., 0, empty, ice);
        let crossings = grid(-1., 1.).shadow_levels(false, 0., 0, [0., 0., 4200., 1. / 690.], ice);
        let rain = grid(-420., 4130.).shadow_levels(false, 3680., 1, empty, ice);
        for heights in [bank, storm, lens, veil, crossings, rain] {
            assert!(heights[0] > 0.);
            assert!(heights.windows(2).all(|ab| ab[1] > ab[0]));
        }
        assert!(bank[1] < 44. && bank[2] > 44. && bank[3] >= 92.);
        assert!(storm[0] < 800. && storm[1] > 1200. && storm[3] >= 14100.);
        assert!(lens[0] < 2300. && lens[1] > 2300. && lens[3] >= 6320.);
        assert!(veil[0] >= 8599. && veil[3] >= 10200.);
        assert!(crossings[0] <= 4200. && crossings[1] >= 4890. && crossings[2] >= 8599.);
        assert!(rain[2] >= 4130. && rain[3] >= 10200.);
    }

    #[test]
    fn thin_layers_size_the_support_buffers_for_their_own_sites() {
        let clear = Front::stratified(
            53,
            Sounding {
                temperature: 25.0,
                dew_point: 19.0,
                lapse_rate: 7.6,
                cap: 10200.0,
                shear: [0.; 2],
            },
        )
        .unwrap();
        assert_eq!(mixed_volume(&clear), [1; 3]);
        let empty = Capacity::for_source(&clear);
        assert_eq!(empty.sources, 1);
        assert_eq!(empty.indices, COUNT + 1);
        for depth in [200., 300., 600., 1500., 3600.] {
            let layer = clear
                .clone()
                .with_elevated_layer(thrum_cloud_model::ElevatedLayer {
                    altitude: 3200.,
                    depth,
                    deficit: 0.2,
                    buoyancy: 0.004,
                    wind: [-4., 12.],
                })
                .unwrap();
            // The chosen section survives an instant with no
            // active thermals. Keep the upper ice boundaries at
            // their absolute heights even when the datum is high.
            let grid = Grid::new(&layer);
            let upper = [0., 0., 10200., 1600.];
            for air in [[0.; 4], [0., 0., 3200., 1. / 800.]] {
                let profile = grid.shadow_profile(&layer, 0., air, upper);
                for sine in [-0.01_f32, 0., 0.005, 0.5] {
                    let ray = [0., sine, (1. - sine * sine).sqrt()];
                    let (_, valid, map) =
                        sunlight([0., 2100., 0.], 1700., ray, 256, None, profile, true);
                    assert!((valid - 1.).abs() <= f32::EPSILON);
                    assert!(map.path_border[1] > 0.);
                    assert!((map.middle[0] - sine).abs() <= f32::EPSILON);
                    assert!((map.far[2] - 2.).abs() <= f32::EPSILON);
                    assert!(map.near[0] < 1700.);
                    assert!((map.near[1] - 10300.).abs() < 0.01);
                    assert!((map.near[2] - 11900.).abs() < 0.01);
                }
            }
            let [nx, ny, nz] = mixed_volume(&layer);
            if depth <= 200. {
                assert_eq!(nx, 192);
            }
            if depth >= 600. {
                assert_eq!(nx, 128);
            }
            assert_eq!(ny, 16);
            assert_eq!(nx, nz);
            for (size, tiles) in [nx, ny, nz].into_iter().zip(SHALLOW_TILES) {
                assert_eq!(size % tiles, 0);
            }
            let space = Capacity::for_source(&layer);
            assert!(space.sources <= MixedLayer::MAX_PARCELS);
            if depth <= 300. {
                assert!(space.sources > 3 * 11 * 11);
            }
            let mut bins = Bins::new(space);
            let mut weather = State::new(
                Parameters {
                    coverage: 1.,
                    kind: 1.,
                    wind: [0.; 2],
                    time_scale: 1.,
                    tower: None,
                },
                2.,
                0,
            )
            .unwrap();
            for tick in 1..=12 {
                weather.step(tick, 51.).unwrap();
                let sample = layer.frame(&weather);
                bins.fill(Grid::new(&layer), Some(&sample));
                assert!(!bins.sources.is_empty() && bins.sources.len() <= space.sources);
                assert!(bins.indices.len() > COUNT + 1 && bins.indices.len() <= space.indices);
                assert!(
                    bins.indices[COUNT + 1..]
                        .iter()
                        .all(|i| (*i as usize) < bins.sources.len())
                );
            }
        }
    }

    #[test]
    fn tile_index_lists_every_intersecting_support_and_clears_on_reset() {
        let source = Front::new(
            39,
            Sounding {
                temperature: 25.0,
                dew_point: 19.0,
                lapse_rate: 7.6,
                cap: 10200.0,
                shear: [13.0, -4.0],
            },
            ColdPool {
                origin: [0.0; 3],
                direction: [0.0, 1.0],
                depth: 1200.0,
                deficit: 7.0,
            },
        )
        .unwrap();
        let state = State::new(
            Parameters {
                coverage: 0.9,
                kind: 1.0,
                wind: [0.0; 2],
                time_scale: 1.0,
                tower: None,
            },
            2.0,
            0,
        )
        .unwrap()
        .with_initial_time(1000.0)
        .unwrap();
        let sample = source.frame(&state);
        let grid = Grid::new(&source);
        let space = Capacity::for_source(&source);
        let mut bins = Bins::new(space);
        bins.fill(grid, Some(&sample));
        assert_eq!(bins.sources.len(), sample.parcels().len());
        check_stem_packing(&bins, &sample);
        let mut rainy = false;
        for p in &bins.sources {
            for (axis, size) in SIZE.into_iter().enumerate() {
                let r = 1.0 / p.inverse[axis];
                let apron = grid.span[axis] / size as f32;
                let drift = p.drift[axis];
                let low = p.centre[axis] - r + drift.min(0.0);
                let high = p.centre[axis] + r + drift.max(0.0);
                let floor = if axis == 1 { low.max(p.centre[3]) } else { low };
                assert!(bins.occupied[0][axis] <= floor - apron);
                assert!(bins.occupied[1][axis] >= high + apron);
            }
            if p.composition[2] > 0.0 {
                rainy = true;
                let top = p.centre[1] + 1.0 / p.inverse[1];
                assert!(bins.rain_top >= top + 0.99 * grid.span[1] / SIZE[1] as f32);
            }
        }
        assert!(rainy, "this sounding must exercise the rain path");
        let rain = bins.sources.iter().filter(|p| p.composition[2] > 0.);
        assert!(
            rain.clone().any(|p| p.drift[3] < 0.),
            "expected inclined drops aloft"
        );
        let shaft = rain.clone().find(|p| p.drift[3] > 0.).unwrap();
        assert_eq!(
            bins.phases[..3],
            [shaft.drift[0], shaft.drift[2], shaft.drift[3]]
        );
        assert!(
            bins.indices.len() > COUNT + 1
                && size_of_val(&bins.indices[..]) as u64 <= space.bytes()[1]
        );
        for tile in 0..BANK_COUNT {
            let at = [
                tile % TILES[0] as usize,
                tile / TILES[0] as usize % TILES[1] as usize,
                tile / (TILES[0] * TILES[1]) as usize,
            ];
            let list =
                expand(&bins.indices[bins.indices[tile] as usize..bins.indices[tile + 1] as usize]);
            assert!(list.windows(2).all(|pair| pair[0] < pair[1]));
            for (i, p) in sample.parcels().iter().enumerate() {
                let inside = (0..3).all(|axis| {
                    let spacing = f64::from(grid.span[axis]) / f64::from(TILES[axis]);
                    let lo = f64::from(grid.low[axis])
                        + f64::from(u32::try_from(at[axis]).unwrap()) * spacing;
                    let shift = if axis == 1 { 0.0 } else { p.descent[axis] };
                    let sweep = p.spread.map_or([0.0; 2], |s| s.travel);
                    let slope = [p.incline[0], 0.0, p.incline[1]][axis].abs()
                        + 0.5 * [sweep[0], 0.0, sweep[1]][axis].abs();
                    lo < p.centre[axis] + p.radii[axis] + slope + shift.max(0.0)
                        && lo + spacing > p.centre[axis] - p.radii[axis] - slope + shift.min(0.0)
                });
                assert_eq!(
                    list.contains(&u32::try_from(i).unwrap()),
                    inside,
                    "tile {tile}, parcel {i}"
                );
            }
        }
        let bounds = bins.occupied;
        let with_air = source.with_mixed_layer(2200.0, 0.004).unwrap();
        let regional = with_air.frame(&state);
        bins = Bins::new(Capacity::for_source(&with_air));
        bins.fill(grid, Some(&regional));
        assert_eq!(
            bins.occupied.map(|row| row.map(f32::to_bits)),
            bounds.map(|row| row.map(f32::to_bits))
        );
        let n = regional.parcels().len();
        let air = regional.mixed_layer().unwrap();
        assert_eq!(n + air.parcels().len(), bins.sources.len());
        let mut seam = 0;
        for id in 0..COUNT - BANK_COUNT {
            let at = [
                id % SHALLOW_TILES[0] as usize,
                0,
                id / (SHALLOW_TILES[0] * SHALLOW_TILES[1]) as usize,
            ];
            let tile = BANK_COUNT + id;
            let list = &bins.indices[bins.indices[tile] as usize..bins.indices[tile + 1] as usize];
            assert!(list.windows(2).all(|pair| pair[0] < pair[1]));
            for (i, p) in air.parcels().iter().enumerate() {
                let hit = [0, 2].into_iter().all(|axis| {
                    let step = MixedLayer::PERIOD / f64::from(SHALLOW_TILES[axis]);
                    let lo = f64::from(u32::try_from(at[axis]).unwrap()) * step;
                    [-MixedLayer::PERIOD, 0.0, MixedLayer::PERIOD]
                        .into_iter()
                        .any(|shift| {
                            let c = p.centre[axis] + shift;
                            let inside = c + p.radii[axis] >= lo && c - p.radii[axis] < lo + step;
                            if inside && shift != 0.0 {
                                seam += 1;
                            }
                            inside
                        })
                });
                assert_eq!(list.contains(&u32::try_from(i + n).unwrap()), hit);
            }
        }
        assert!(seam > 0);

        // Saturate all groups in every bank tile, including the final
        // partial word. Exercise a reset on both sides of that case.
        bins.fill(grid, None);
        assert!(
            bins.occupied
                .iter()
                .flatten()
                .all(|v| v.abs() < f32::EPSILON)
        );
        let mut full = SourceParcel::zeroed();
        full.inverse = [1.0e-9; 4];
        bins.line_count = Front::MAX_PARCELS;
        bins.sources.resize(bins.line_count, full);
        bins.index(grid);
        let expected = (0..u32::try_from(Front::MAX_PARCELS).unwrap()).collect::<Vec<_>>();
        assert_eq!(bins.indices.len(), COUNT + 1 + BANK_COUNT * GROUPS);
        for indices in bins.indices[..=BANK_COUNT].windows(2) {
            assert_eq!(
                expand(&bins.indices[indices[0] as usize..indices[1] as usize]),
                expected
            );
        }
        bins.fill(grid, None);
        assert_eq!(bins.rain_top, grid.low[1]);
        assert!(bins.sources.is_empty());
        assert_eq!(bins.indices.len(), COUNT + 1);
        assert!(bins.indices.iter().all(|i| *i as usize == COUNT + 1));
    }

    #[test]
    fn view_lighting_and_deposition_shaders_agree_on_the_gpu_records() {
        use super::super::prepare::view_source;
        use wgpu::naga;
        let environment = r"
struct AtmosphereStub {
    camera_altitude: vec4<f32>,
    sun_lux: vec4<f32>,
}
struct AerialStub {
    transmission: vec3<f32>,
    scatter: vec3<f32>,
}
@group(0) @binding(0) var<uniform> atmosphere: AtmosphereStub;
fn environment_storage_scale() -> f32 { return 1.0; }
fn environment_diffuse(n: vec3<f32>) -> vec3<f32> { return vec3(1.0); }
fn environment_clear_sky_radiance(dir: vec3<f32>) -> vec3<f32> { return vec3(0.0); }
fn environment_aerial_to_cloud(world: vec3<f32>, uv: vec2<f32>, under:f32) -> AerialStub {
    return AerialStub(vec3(1.0), vec3(0.0));
}
fn sun_irradiance(world: vec3<f32>) -> vec3<f32> { return vec3(1.0); }
fn environment_cloud_sun(world: vec3<f32>) -> vec3<f32> { return vec3(1.0); }
";
        macro_rules! layout {
            ($t:ty, $($field:ident),+) => {
                [$( (stringify!($field), std::mem::offset_of!($t, $field)) ),+]
            };
        }
        let params = layout!(
            super::Parameters,
            origin,
            direction,
            minimum,
            span,
            sun,
            receiver,
            detail,
            outflow,
            phases,
            air,
            upper,
            lag,
            plume,
            deck,
            overturn,
            lift,
            occupied,
            levels,
            freezing
        );
        let parcel = layout!(SourceParcel, centre, inverse, composition, drift);
        for (source, uses_field) in [
            (fill_shader(), true),
            (lighting_shader(), true),
            (view_source(environment, false), true),
            (view_source(environment, true), true),
            (super::super::prepare::compose_source(), false),
            (super::super::prepare::shower_source(), false),
        ] {
            let module = naga::front::wgsl::parse_str(&source)
                .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::all(),
            )
            .validate(&module)
            .expect("valid front WGSL");
            if !uses_field {
                continue;
            }
            for (name, size, fields) in [
                ("FrontParams", size_of::<super::Parameters>(), &params[..]),
                ("SourceParcel", size_of::<SourceParcel>(), &parcel[..]),
            ] {
                let record = module
                    .types
                    .iter()
                    .find(|(_, ty)| ty.name.as_deref() == Some(name))
                    .unwrap()
                    .1;
                let naga::TypeInner::Struct { span, ref members } = record.inner else {
                    panic!("{name} must be a struct")
                };
                assert_eq!(size, span as usize);
                assert_eq!(members.len(), fields.len());
                for (member, &(field, offset)) in members.iter().zip(fields) {
                    assert_eq!(member.name.as_deref(), Some(field));
                    assert_eq!(member.offset as usize, offset, "{name}.{field}");
                }
            }
        }
    }
}
