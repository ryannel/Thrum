//! Immutable surf data, lent to the field cache, column query and whitewater.
pub(crate) mod cache;
mod cavity;
mod drain;
mod drift;
mod sheet;
mod shoaling;
#[cfg(test)]
mod tests;

use crate::{WaterError, map_gpu::BODY_LIMIT};
use bytemuck::{Pod, Zeroable};
use thrum_render::binding;
use thrum_water_model::{Map, SurfProfile};
use wgpu::{BindGroupEntry, BindGroupLayoutEntry, ShaderStages, TextureView, util::DeviceExt};

use wgpu::TextureViewDimension::{D2, D2Array};

const CHANNELS: usize = 4;
const SECTORS: usize = 8;
const RUNGS: usize = 6;
const LAG_LAYERS: usize = SECTORS * RUNGS / CHANNELS;
const EXPOSURE_LAYERS: usize = SECTORS / CHANNELS;
const BINDINGS: u32 = 5;
pub(crate) const QUERY_ONE_SHEET: u32 = 2;
pub(crate) const QUERY_WAVE_LANES: u32 = 8;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ShoreBody {
    stages: [f32; 2],
    base: u32,
    count: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SurfRecord {
    controls: [f32; 4],
    bounds: [f32; 4],
    coarse: [f32; 4],
    transect: [f32; 4],
    carrier: [f32; 4],
    reach: [f32; 4],
    strike: [f32; 4],
    jet: [f32; 4],
    beach: [f32; 4],
    strip: [u32; 4],
    bodies: [ShoreBody; BODY_LIMIT],
    shoaling: [[f32; 4]; shoaling::ROWS],
}

#[derive(Clone, Copy, Default)]
pub(crate) struct SurfFeatures {
    pub(crate) joins: bool,
    pub(crate) runup: bool,
}

impl SurfFeatures {
    fn new(map: &Map, runup: bool) -> Self {
        let joins = (0..BODY_LIMIT).filter_map(|id| map.body(id)).any(|body| {
            matches!(&body.kind, thrum_water_model::BodyKind::Chart(chart)
                if chart.ends.iter().any(|end| !end.is_brink()))
        });
        Self { joins, runup }
    }
}

pub(crate) struct SurfGpu {
    lag: TextureView,
    exposure: TextureView,
    section: TextureView,
    pyramid: TextureView,
    settings: wgpu::Buffer,
    bytes: [u64; 4],
    features: SurfFeatures,
    splash_duration: f32,
    pub(super) section_axis: [f32; 2],
}

// Keep the first four bands in their original order. The optional
// run-up grid occupies complete rows at the end of the texture.
#[expect(
    clippy::cast_possible_truncation,
    reason = "device format and validated texture dimensions"
)]
fn append_breaker(
    table: &mut Vec<[f32; 4]>,
    run: Option<&thrum_water_model::BreakerRun>,
    width: usize,
) -> ([f32; 4], [u32; 4]) {
    let empty = ([0.; 4], [0; 4]);
    let Some(run) = run else {
        return empty;
    };
    let (_, cell) = run.grid();
    for (samples, vent) in run.rows().zip(run.venting()) {
        table.extend(samples.iter().map(|q| q.map(|x| x as f32)));
        table.push(vent.map(|x| x as f32));
        let (rim, rest) = sheet::rim(samples, cell);
        table.push(rim);
        table.push([rest, 0.0, 0.0, 0.0]);
        table.resize(table.len() + width - samples.len() - 3, [0.0; 4]);
    }
    sheet::append_run(table, run, width);
    drift::append(table, run, width);
    let Some(b) = run.runup() else {
        return empty;
    };
    let start = table.len() / width;
    let [nx, ny, n] = b.size();
    table.extend_from_slice(b.samples());
    let period = std::f64::consts::TAU / run.incident().0.frequency();
    sheet::labels::append_shore(table, b, period);
    // Both endpoints of an alongshore interval in a single fetch.
    for pair in b.arrival_delays().windows(2) {
        table.push([pair[0] as f32, pair[1] as f32, 0., 0.]);
    }
    table.resize(table.len().next_multiple_of(width), [0.; 4]);
    (
        b.grid().map(|v| v as f32),
        [nx, ny, n, start].map(|v| v as u32),
    )
}

// Reduce phases in f64 once per submitted spectrum. Pack one quantity
// per vector for the four simultaneous evaluations in inlet.wgsl.
#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded modes relative to the inlet centre"
)]
pub(super) fn inlet(map: &Map, long: &[thrum_sea_model::Component], time: f64) -> [[f32; 4]; 4] {
    let Some(run) = map.surf_profile().and_then(|p| p.section.breaker()) else {
        return [[0.; 4]; 4];
    };
    let modes = run.inlet_modes(long, time);
    std::array::from_fn(|j| modes.map(|m| m[j] as f32))
}

impl SurfGpu {
    pub(crate) fn transform_source(group: u32, first: u32) -> String {
        format!(
            "const SURF_GROUP = {group}u; const SURF_FIRST = {first}u;\n\
             const SURF_SECTORS = {SECTORS}u; const SURF_RUNGS = {RUNGS}u;\n\
             const SURF_LAG_LAYERS = {LAG_LAYERS}u; const SURF_EXPOSURE_LAYERS = {EXPOSURE_LAYERS}u;\n"
        ) + &shoaling::source()
            + include_str!("surf/transform.wgsl")
    }

    pub(crate) fn source(group: u32, first: u32, features: SurfFeatures) -> String {
        Self::transform_source(group, first)
            + &format!(
                "const SURF_JOIN_ENABLED = {};\nconst SURF_RUNUP_ENABLED = {};\n",
                features.joins, features.runup
            )
            + include_str!("surf/join.wgsl")
            + include_str!("surf/inlet.wgsl")
            + include_str!("surf/runup.wgsl")
            + include_str!("surf.wgsl")
            + include_str!("surf/shoaling.wgsl")
    }

    pub(crate) fn query_source(group: u32, first: u32, features: SurfFeatures) -> String {
        Self::source(group, first, features)
            + &format!(
                "const ONE_SHEET = {QUERY_ONE_SHEET}u; const WAVE_LANES = {QUERY_WAVE_LANES}u;\n"
            )
            + include_str!("surf/cut.wgsl")
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "device-bounded extents and f32 physical records"
    )]
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        map: &Map,
        profile: &SurfProfile,
    ) -> Result<Self, WaterError> {
        let (bodies, stages) = stage_records(map)?;
        let [width, height] = map.bed().lattice().2;
        let texture = |label, size, format| product(device, label, size, format);
        let lag = texture(
            "surf lags",
            [width, height, (stages * LAG_LAYERS).max(1)],
            wgpu::TextureFormat::Rgba32Float,
        )?;
        let exposure = texture(
            "surf exposures",
            [width, height, (stages * (EXPOSURE_LAYERS + 1)).max(1)],
            wgpu::TextureFormat::Rgba32Float,
        )?;
        let section_rows = profile.section.rows();
        let phase_count = profile
            .section
            .rows()
            .next()
            .expect("validated section")
            .1
            .len();
        let run = profile.section.breaker();
        let base_rows = section_rows.len();
        let (solved, extra_rows) = drift::layout(run);
        let mut width_used = phase_count.max(solved[0] + 4);
        let beach = run.and_then(thrum_water_model::BreakerRun::runup);
        let begin = base_rows + extra_rows;
        let height_used = begin
            + beach.map_or(0, |b| {
                let n = b.samples().len();
                // Two labels per texel. Keep a maximal strip within
                // the portable 2D extent even with the extra offsets.
                let cells = n + n.div_ceil(2) + b.arrival_delays().len() - 1;
                width_used =
                    width_used.max(cells.div_ceil(8192_usize.saturating_sub(begin).max(1)));
                cells.div_ceil(width_used)
            });
        let section = texture(
            "breaker section",
            [width_used, height_used, 1],
            wgpu::TextureFormat::Rgba32Float,
        )?;
        let levels = map.surf_bed_pyramid().expect("prepared surf").levels();
        let pyramid_height = levels.map(|(size, _)| size[1]).sum();
        let pyramid = texture(
            "surf bed pyramid",
            [width, pyramid_height, 1],
            wgpu::TextureFormat::Rg32Float,
        )?;

        let mut scratch = vec![[0.0; CHANNELS]; width * height];
        for (id, body) in bodies.iter().enumerate() {
            if let Some(shore) = map.shore_transform(id) {
                let base = body.base;
                write_planes(
                    queue,
                    &lag,
                    base * LAG_LAYERS as u32,
                    shore.lag_planes(),
                    &mut scratch,
                );
                write_planes(
                    queue,
                    &exposure,
                    base * EXPOSURE_LAYERS as u32,
                    shore.exposure_planes(),
                    &mut scratch,
                );
                // Keep references in the same texture binding as exposure.
                // Their planes follow all the packed sector exposure planes.
                let first = (stages * EXPOSURE_LAYERS) as u32 + base;
                for (offset, plane) in shore.contour_planes().enumerate() {
                    for (texel, &[x, z, weight]) in scratch.iter_mut().zip(plane) {
                        *texel = [x as f32, z as f32, weight as f32, 0.0];
                    }
                    write(
                        queue,
                        &exposure,
                        [0, 0, first + offset as u32],
                        [width, height],
                        &scratch,
                    );
                }
            }
        }
        let mut onset = f64::INFINITY;
        let mut previous = 0.0;
        let mut table = Vec::with_capacity(width_used * height_used);
        for (index, row) in section_rows {
            if row.iter().any(|point| point.throw > 0.0) {
                onset = onset.min(previous);
            }
            table.extend(
                row.iter()
                    .map(|point| [point.height as f32, point.throw as f32, index as f32, 0.0]),
            );
            table.resize(table.len() + width_used - phase_count, [0.0; 4]);
            previous = index;
        }
        let mut transect = [0.0; 4];
        let mut carrier = [0.0; 4];
        let mut reach = [0.0; 4];
        let mut strike = [0.0; 4];
        let mut jet = [0.0, 0.0, phase_count as f32, base_rows as f32];
        if let Some(run) = run {
            let (origin, axis) = run.transect();
            let (wave, level) = run.incident();
            let (entry, cell) = run.grid();
            let [t, x, y, u, fall, span] = run.strike().unwrap_or([0.0; 6]);
            transect = [origin[0], origin[1], axis[0], axis[1]].map(|v| v as f32);
            carrier = [
                wave.wave_vector[0],
                wave.wave_vector[1],
                wave.amplitude,
                wave.frequency(),
            ]
            .map(|v| v as f32);
            reach = [
                level as f32,
                entry as f32,
                cell as f32,
                (solved[0] - 1) as f32,
            ];
            strike = [t, x, y, u].map(|v| v as f32);
            jet[0] = fall as f32;
            jet[1] = span as f32;
        }
        let (beach, strip) = append_breaker(&mut table, run, width_used);
        debug_assert_eq!(table.len(), width_used * height_used);
        write(
            queue,
            &section,
            [0; 3],
            [width_used, section.height() as usize],
            &table,
        );
        let mut y = 0;
        for (size, bounds) in map.surf_bed_pyramid().expect("prepared surf").levels() {
            let extrema: Vec<_> = bounds
                .iter()
                .map(|[lo, hi]| [(*lo as f32).next_down(), (*hi as f32).next_up()])
                .collect();
            write(queue, &pyramid, [0, y, 0], size, &extrema);
            y += size[1] as u32;
        }

        let minimum_level = (0..BODY_LIMIT)
            .filter_map(|id| map.body(id))
            .map(|body| {
                let level = match &body.kind {
                    thrum_water_model::BodyKind::Chart(chart) => {
                        chart.levels.iter().copied().fold(body.level, f64::min)
                    }
                    _ => body.level,
                };
                level + body.stage.min
            })
            .fold(f64::INFINITY, f64::min);
        let record = SurfRecord {
            controls: [
                profile.lag_floor as f32,
                profile.breaker_ratio as f32,
                profile.cut.cell as f32,
                profile.cut.tolerance as f32,
            ],
            bounds: [
                (profile.section.maximum_throw() as f32).next_up(),
                (onset as f32).next_down(),
                (minimum_level as f32).next_down(),
                (stages * EXPOSURE_LAYERS) as f32,
            ],
            coarse: [
                profile.cut.coarse_cells as f32,
                profile.cut.margin_floor as f32,
                profile.cut.bend_factor as f32,
                solved[1].saturating_sub(1) as f32,
            ],
            transect,
            carrier,
            reach,
            strike,
            jet,
            beach,
            strip,
            bodies,
            shoaling: shoaling::table(),
        };
        let settings = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("surf settings"),
            contents: bytemuck::bytes_of(&record),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bytes = [&lag, &exposure, &section, &pyramid].map(texture_bytes);
        Ok(Self {
            lag: view(&lag, D2Array),
            exposure: view(&exposure, D2Array),
            section: view(&section, D2),
            pyramid: view(&pyramid, D2),
            settings,
            bytes,
            section_axis: [transect[2], transect[3]],
            // Passage time across the closing cavity at the jet speed.
            splash_duration: jet[1] / jet[0].hypot(strike[3]).max(1.0e-6),
            features: SurfFeatures::new(map, strip[2] > 0),
        })
    }

    pub(crate) fn splash_duration(&self) -> f32 {
        self.splash_duration
    }

    pub(crate) fn features(&self) -> SurfFeatures {
        self.features
    }

    pub(crate) fn layout(
        first: u32,
        visibility: ShaderStages,
    ) -> [BindGroupLayoutEntry; BINDINGS as usize] {
        let texture = |offset, dimension| {
            binding::texture(
                first + offset,
                visibility,
                wgpu::TextureSampleType::Float { filterable: false },
                dimension,
            )
        };
        [
            binding::uniform(first, visibility, size_of::<SurfRecord>() as u64),
            texture(1, D2Array),
            texture(2, D2Array),
            texture(3, D2),
            texture(4, D2),
        ]
    }

    pub(crate) fn entries(&self, first: u32) -> [BindGroupEntry<'_>; BINDINGS as usize] {
        let texture = |offset, view| BindGroupEntry {
            binding: first + offset,
            resource: wgpu::BindingResource::TextureView(view),
        };
        [
            BindGroupEntry {
                binding: first,
                resource: self.settings.as_entire_binding(),
            },
            texture(1, &self.lag),
            texture(2, &self.exposure),
            texture(3, &self.section),
            texture(4, &self.pyramid),
        ]
    }

    pub(crate) fn bytes(&self) -> impl Iterator<Item = (String, u64)> {
        [
            "surf lags",
            "surf exposures",
            "breaker section",
            "surf bed pyramid",
        ]
        .into_iter()
        .map(String::from)
        .zip(self.bytes)
    }
}

// The final stage interval can be shorter than half a metre. Keep both endpoint
// values so the reader blends the final interval using its actual width.
#[expect(
    clippy::cast_possible_truncation,
    reason = "checked layer indices and GPU stage precision"
)]
fn stage_records(map: &Map) -> Result<([ShoreBody; BODY_LIMIT], usize), WaterError> {
    let mut bodies = [ShoreBody::zeroed(); BODY_LIMIT];
    let mut stages = 0;
    for (id, record) in bodies.iter_mut().enumerate() {
        if let Some(shore) = map.shore_transform(id) {
            let samples = shore.stages();
            *record = ShoreBody {
                stages: [samples[0] as f32, samples[samples.len() - 1] as f32],
                base: u32::try_from(stages)
                    .map_err(|_| WaterError::UnsupportedMap("surf stage layers"))?,
                count: u32::try_from(samples.len())
                    .map_err(|_| WaterError::UnsupportedMap("surf stage layers"))?,
            };
            stages += samples.len();
        }
    }
    Ok((bodies, stages))
}

fn product(
    device: &wgpu::Device,
    label: &str,
    size: [usize; 3],
    format: wgpu::TextureFormat,
) -> Result<wgpu::Texture, WaterError> {
    let limits = device.limits();
    let [width, height, depth_or_array_layers] = size.map(|n| u32::try_from(n).unwrap_or(u32::MAX));
    if width.max(height) > limits.max_texture_dimension_2d
        || depth_or_array_layers > limits.max_texture_array_layers
    {
        return Err(WaterError::UnsupportedMap(
            "surf textures exceed the device texture limits",
        ));
    }
    Ok(device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    }))
}

fn view(texture: &wgpu::Texture, dimension: wgpu::TextureViewDimension) -> TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(dimension),
        ..Default::default()
    })
}

fn texture_bytes(texture: &wgpu::Texture) -> u64 {
    u64::from(texture.width())
        * u64::from(texture.height())
        * u64::from(texture.depth_or_array_layers())
        * u64::from(texture.format().block_copy_size(None).expect("surf format"))
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "lag and exposure textures store f32 samples"
)]
fn write_planes<'a>(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    base: u32,
    mut planes: impl ExactSizeIterator<Item = &'a [f64]>,
    scratch: &mut [[f32; CHANNELS]],
) {
    let size = [texture.width() as usize, texture.height() as usize];
    for offset in 0..planes.len().div_ceil(CHANNELS) {
        for channel in 0..CHANNELS {
            let plane = planes.next().expect("complete packed plane");
            for (texel, &value) in scratch.iter_mut().zip(plane) {
                texel[channel] = if value.is_finite() {
                    value as f32
                } else {
                    f32::MAX
                };
            }
        }
        write(queue, texture, [0, 0, base + offset as u32], size, scratch);
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "texture extents fit the device limits"
)]
fn write<T: Pod>(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    start: [u32; 3],
    size: [usize; 2],
    data: &[T],
) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: start[0],
                y: start[1],
                z: start[2],
            },
            aspect: wgpu::TextureAspect::All,
        },
        bytemuck::cast_slice(data),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some((size[0] * size_of::<T>()) as u32),
            rows_per_image: None,
        },
        wgpu::Extent3d {
            width: size[0] as u32,
            height: size[1] as u32,
            depth_or_array_layers: 1,
        },
    );
}
