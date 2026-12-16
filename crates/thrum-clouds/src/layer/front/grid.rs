//! Exact tile overlap for smooth supports. Fine erosion is evaluated inside
//! the interpolated coarse support, never during the authoritative query.
use bytemuck::{Pod, Zeroable};
use thrum_cloud_model::{Condensate, FrontFrame};

pub(super) const SIZE: [u32; 3] = [224, 80, 96];
const TILE: u32 = 8;
const TILES: [u32; 3] = [SIZE[0] / TILE, SIZE[1] / TILE, SIZE[2] / TILE];
const COUNT: usize = (TILES[0] * TILES[1] * TILES[2]) as usize;
const MAX_PARCELS: usize = thrum_cloud_model::Front::MAX_PARCELS;

/// Clamp the grid to the selected source's domain at setup, never to the
/// camera. The filtering apron falls outside all parcel bounds.
#[derive(Clone, Copy, Debug)]
pub(super) struct Grid {
    pub low: [f32; 3],
    pub span: [f32; 3],
}

impl Grid {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "finite, bounded sounding and wind range"
    )]
    pub(super) fn new(source: &thrum_cloud_model::Front) -> Self {
        let [lo, hi] = source.bounds();
        let padding: [f64; 3] =
            std::array::from_fn(|i| (hi[i] - lo[i]) * 2.0 / f64::from(SIZE[i] - 4));
        Self {
            low: std::array::from_fn(|i| (lo[i] - padding[i]) as f32),
            span: std::array::from_fn(|i| (hi[i] - lo[i] + 2.0 * padding[i]) as f32),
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
}

/// Prefix offsets, a final sentinel, then parcel indices. Keep one allocation
/// for all possible overlaps, but upload only the used prefix each time.
pub(super) struct Bins {
    pub sources: Vec<SourceParcel>,
    pub indices: Vec<u32>,
    offsets: Vec<u32>,
    pub phases: [f32; 4],
}

impl Bins {
    pub(super) const SOURCE_BYTES: u64 = (MAX_PARCELS * size_of::<SourceParcel>()) as u64;
    pub(super) const INDEX_BYTES: u64 =
        ((COUNT + 1 + MAX_PARCELS * COUNT) * size_of::<u32>()) as u64;

    pub(super) fn new() -> Self {
        Self {
            sources: Vec::with_capacity(MAX_PARCELS),
            indices: Vec::with_capacity(COUNT + 1 + MAX_PARCELS * COUNT),
            offsets: vec![0; COUNT],
            phases: [0.0; 4],
        }
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "caps bound the radii, tile count and source count below u32::MAX"
    )]
    pub(super) fn fill(&mut self, grid: Grid, frame: Option<&FrontFrame>) {
        self.indices.clear();
        self.indices.resize(COUNT + 1, 0);
        self.sources.clear();
        // One sounding supplies a common condensation height and fall
        // vector. Leave the ice path disabled above the entire domain.
        self.phases = [0.0, 0.0, 0.0, grid.low[1] + grid.span[1]];
        for p in frame.map_or(&[][..], FrontFrame::parcels) {
            let mut composition = [0.0; 4];
            let slot = match p.phase {
                Condensate::Cloud => 0,
                Condensate::Ice => 1,
                Condensate::Rain => 2,
            };
            composition[slot] = p.concentration as f32;
            let radius = p.radii.map(|v| v.max(0.001) as f32);
            let parcel = SourceParcel {
                centre: [
                    p.centre[0] as f32,
                    p.centre[1] as f32,
                    p.centre[2] as f32,
                    p.floor as f32,
                ],
                inverse: [
                    1.0 / radius[0],
                    1.0 / radius[1],
                    1.0 / radius[2],
                    1.0 / (0.4 * radius[1]).min(350.0),
                ],
                composition,
                drift: [
                    p.descent[0] as f32,
                    0.0,
                    p.descent[2] as f32,
                    (1.0 / (-p.descent[1]).max(0.001)) as f32,
                ],
            };
            match p.phase {
                Condensate::Cloud => {}
                Condensate::Ice => {
                    let bottom = parcel.centre[1] - radius[1] - grid.span[1] / SIZE[1] as f32;
                    self.phases[3] = self.phases[3].min(bottom);
                }
                Condensate::Rain => {
                    self.phases[0] = parcel.drift[0];
                    self.phases[1] = parcel.drift[2];
                    self.phases[2] = parcel.drift[3];
                }
            }
            grid.tiles(&parcel, |tile| self.indices[tile + 1] += 1);
            self.sources.push(parcel);
        }
        self.indices[0] = (COUNT + 1) as u32;
        for i in 0..COUNT {
            self.indices[i + 1] += self.indices[i];
            self.offsets[i] = self.indices[i];
        }
        self.indices.resize(self.indices[COUNT] as usize, 0);
        for (i, p) in self.sources.iter().enumerate() {
            grid.tiles(p, |tile| {
                self.indices[self.offsets[tile] as usize] = i as u32;
                self.offsets[tile] += 1;
            });
        }
    }
}

pub(super) fn shader() -> String {
    format!(
        "const FRONT_TILE:u32={TILE}u;\n{}",
        include_str!("params.wgsl")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use thrum_cloud_model::{ColdPool, Front, Parameters, Sounding, State};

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
            },
            2.0,
            0,
        )
        .unwrap()
        .with_initial_time(1000.0)
        .unwrap();
        let sample = source.frame(&state);
        let grid = Grid::new(&source);
        let mut bins = Bins::new();
        bins.fill(grid, Some(&sample));
        assert_eq!(bins.sources.len(), sample.parcels().len());
        assert!(
            bins.indices.len() > COUNT + 1
                && size_of_val(&bins.indices[..]) as u64 <= Bins::INDEX_BYTES
        );
        for tile in 0..COUNT {
            let at = [
                tile % TILES[0] as usize,
                tile / TILES[0] as usize % TILES[1] as usize,
                tile / (TILES[0] * TILES[1]) as usize,
            ];
            let list = &bins.indices[bins.indices[tile] as usize..bins.indices[tile + 1] as usize];
            assert!(list.windows(2).all(|pair| pair[0] < pair[1]));
            for (i, p) in sample.parcels().iter().enumerate() {
                let inside = (0..3).all(|axis| {
                    let spacing = f64::from(grid.span[axis]) / f64::from(TILES[axis]);
                    let lo = f64::from(grid.low[axis])
                        + f64::from(u32::try_from(at[axis]).unwrap()) * spacing;
                    let shift = if axis == 1 { 0.0 } else { p.descent[axis] };
                    lo < p.centre[axis] + p.radii[axis] + shift.max(0.0)
                        && lo + spacing > p.centre[axis] - p.radii[axis] + shift.min(0.0)
                });
                assert_eq!(
                    list.contains(&u32::try_from(i).unwrap()),
                    inside,
                    "tile {tile}, parcel {i}"
                );
            }
        }
        bins.fill(grid, None);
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
fn environment_clear_sky_radiance(dir: vec3<f32>) -> vec3<f32> { return vec3(0.0); }
fn environment_aerial(world: vec3<f32>, uv: vec2<f32>) -> AerialStub {
    return AerialStub(vec3(1.0), vec3(0.0));
}
fn sun_irradiance(world: vec3<f32>) -> vec3<f32> { return vec3(1.0); }
";
        for source in [
            shader() + include_str!("fill.wgsl"),
            shader() + include_str!("light.wgsl"),
            view_source(environment, false),
            view_source(environment, true),
        ] {
            let module = naga::front::wgsl::parse_str(&source)
                .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::all(),
            )
            .validate(&module)
            .expect("valid front WGSL");
            for (name, size) in [
                ("FrontParams", size_of::<super::Parameters>()),
                ("SourceParcel", size_of::<SourceParcel>()),
            ] {
                let record = module
                    .types
                    .iter()
                    .find(|(_, ty)| ty.name.as_deref() == Some(name))
                    .unwrap()
                    .1;
                let naga::TypeInner::Struct { span, .. } = record.inner else {
                    panic!("{name} must be a struct")
                };
                assert_eq!(size, span as usize);
            }
        }
    }
}
