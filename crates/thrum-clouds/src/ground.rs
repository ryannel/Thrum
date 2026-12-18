pub(crate) mod band;
pub(crate) mod lighting;
pub(crate) mod medium;
mod rolling;
use rolling::AirGrid;

use crate::Error;
use bytemuck::{Pod, Zeroable};
use std::sync::Arc;
use thrum_cloud_model::{Affinity, Fog, Ground, MistPatch, State, Surface};
use thrum_render::binding;

/// World-anchored surface field and fog table supplied by the game.
#[derive(Clone)]
pub struct GroundConfig {
    /// The same surface field read by the headless query.
    pub surface: Arc<Surface>,
    /// The same fog table read by the headless query.
    pub fog: Arc<Ground>,
}

impl GroundConfig {
    fn heights(&self) -> [f32; 3] {
        surface_heights(&self.surface, &self.fog)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "bound the uploaded f32 heights"
)]
fn surface_heights(surface: &Surface, fog: &Ground) -> [f32; 3] {
    let mut terrain_min = f32::INFINITY;
    let mut terrain_max = f32::NEG_INFINITY;
    let mut datum_max = f32::NEG_INFINITY;
    for [height, datum, _] in surface.nodes() {
        terrain_min = terrain_min.min(height as f32);
        terrain_max = terrain_max.max(height as f32);
        datum_max = datum_max.max(datum as f32);
    }
    let fog_top = fog.rows().iter().fold(terrain_max, |top, row| {
        let pooling = row.pooling as f32;
        let even = terrain_max + row.depth as f32;
        let pooled = datum_max + row.depth as f32 - row.depression as f32;
        top.max((1.0 - pooling) * even + pooling * pooled)
    });
    [terrain_min, fog_top, terrain_max]
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GroundFrame {
    origin: [f32; 2],
    spacing: f32,
    shore_margin: f32,
    travel: [f32; 2],
    time: f32,
    seed: u32,
    upper_heights: [f32; 2],
    has_active_rows: u32,
    top_variation: f32,
    ground_heights: [f32; 3],
    sun_angular_radius: f32,
    air: AirGrid,
}

// GroundFrame shares one uniform binding with all the active wake
// kernels. Keep the complete record within the portable WebGPU limit.
const _: () = assert!(size_of::<GroundFrame>() <= 16_384);

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GroundRow {
    shape: [f32; 4],
    bank: [f32; 4],
    optics: [f32; 4],
    affinity: [u32; 2],
    noise_stretch: [f32; 2],
    rolling: [f32; 4],
    mixing: [f32; 4],
    cells: [i32; 4],
    cycles: [i32; 2],
    offset: [f32; 2],
    scale: [f32; 4],
}

const CELLS: usize = MistPatch::SIDE * MistPatch::SIDE;

// Keep the patch in the existing storage binding. Only pass the
// small header by value in the shader. Skip the tail on regional rows.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GroundRecord {
    row: GroundRow,
    region: [f32; 4],
    strength: [f32; 4],
    samples: [[f32; 4]; CELLS],
}

impl GroundRecord {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "matches f32 ground coordinates and optical depth"
    )]
    fn send(
        &mut self,
        queue: &wgpu::Queue,
        store: &wgpu::Buffer,
        index: usize,
        patch: Option<&MistPatch>,
        extinction: f64,
    ) -> u64 {
        let n = if let Some(field) = patch.filter(|_| self.row.optics[1] > 0.) {
            let ([x, z], [dx, dz]) = field.grid();
            self.region = [x, z, dx.recip(), dz.recip()].map(|n| n as f32);
            self.strength[0] = extinction as f32;
            for (dst, src) in self.samples.iter_mut().zip(field.nodes()) {
                *dst = src.map(|v| v as f32);
            }
            size_of::<Self>()
        } else {
            self.region = [0.; 4];
            std::mem::offset_of!(Self, strength)
        };
        queue.write_buffer(
            store,
            (index * size_of::<Self>()) as u64,
            &bytemuck::bytes_of(self)[..n],
        );
        n as u64
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "weather GPU arithmetic uses f32"
)]
impl GroundRow {
    fn new(row: Fog, stretch: [f64; 2]) -> Self {
        Self {
            shape: [row.depth, row.depression, row.softness, row.pooling].map(|value| value as f32),
            bank: [row.centre[0], row.centre[1], row.radius[0], row.radius[1]]
                .map(|value| value as f32),
            optics: [0.0, 0.0, row.noise as f32, row.noise_scale.recip() as f32],
            affinity: [
                match row.affinity {
                    Affinity::Any => 0,
                    Affinity::Water => 1,
                    Affinity::Land => 2,
                },
                u32::from(row.drifting),
            ],
            noise_stretch: stretch.map(|value| value as f32),
            rolling: [0.; 4],
            mixing: [0.; 4],
            cells: [0; 4],
            cycles: [0; 2],
            offset: [0.; 2],
            scale: [0.; 4],
        }
    }

    // Work in the same frame as the f64 sampler even late in a
    // long-running world. Keep an even number of whole cells for
    // the two-cell period of each roll. Lattice addressing wraps
    // at 32 bits. See mist_noise in the shader.
    fn anchor(&mut self, travel: [f64; 2], size: [f64; 2], turns: f64) -> f32 {
        let split = |v: f64| {
            let pair = (0.5 * v).round() * 2.;
            let cell = pair as i64;
            (
                [cell.div_euclid(100) as i32, cell.rem_euclid(100) as i32],
                (v - pair) as f32,
            )
        };
        for axis in 0..2 {
            let inverse = size[axis].recip();
            let leading = inverse as f32;
            self.scale[axis] = leading;
            self.scale[2 + axis] = (inverse - f64::from(leading)) as f32;
            let (base, local) = split(-travel[axis] * inverse);
            self.cells[axis * 2..axis * 2 + 2].copy_from_slice(&base);
            self.offset[axis] = local;
        }
        let (base, local) = split(turns);
        self.cycles = base;
        local
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "validate f32 surface data before upload"
)]
fn surface_texels(surface: &Surface) -> Result<Vec<[f32; 4]>, Error> {
    let data: Vec<_> = surface
        .nodes()
        .map(|[height, datum, shore]| {
            let shore = shore.clamp(-f64::from(f32::MAX) * 0.25, f64::from(f32::MAX) * 0.25);
            [height as f32, datum as f32, shore as f32, 0.0]
        })
        .collect();
    if data.iter().flatten().any(|value| !value.is_finite()) {
        return Err(Error::Unsupported("cloud surface field height"));
    }
    Ok(data)
}

fn upload_surface(queue: &wgpu::Queue, surface: &wgpu::Texture, data: &[[f32; 4]]) {
    let extent = surface.size();
    queue.write_texture(
        surface.as_image_copy(),
        bytemuck::cast_slice(data),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(16 * extent.width),
            rows_per_image: Some(extent.height),
        },
        extent,
    );
}

/// GPU surface field, fog table and display coordinates.
pub struct GroundField {
    pub(crate) surface: wgpu::Texture,
    pub(crate) frame: wgpu::Buffer,
    pub(crate) rows: wgpu::Buffer,
    view: wgpu::TextureView,
    parameters: Box<GroundFrame>,
    table: Vec<GroundRecord>,
    fog: Arc<Ground>,
    source: Arc<Surface>,
}

impl GroundField {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "validate f32 surface data before upload"
    )]
    /// Allocate a surface field and its fog rows on a prepared device.
    /// # Errors
    /// Rejects fields outside the device limits or GPU coordinate precision.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        config: &GroundConfig,
        seed: u32,
    ) -> Result<Self, Error> {
        let (origin, size, spacing) = config.surface.grid();
        let limits = device.limits();
        if size
            .iter()
            .any(|&side| side > limits.max_texture_dimension_2d as usize)
        {
            return Err(Error::DeviceLimit("cloud surface field extent"));
        }
        let row_bytes = config
            .fog
            .rows()
            .len()
            .saturating_mul(size_of::<GroundRecord>());
        if row_bytes == 0 {
            return Err(Error::Unsupported("Ground requires at least one fog row"));
        }
        if size_of::<GroundFrame>() as u64 > limits.max_uniform_buffer_binding_size {
            return Err(Error::DeviceLimit("cloud ground frame"));
        }
        if row_bytes as u64 > limits.max_storage_buffer_binding_size {
            return Err(Error::DeviceLimit("cloud fog table storage"));
        }
        let parameters = GroundFrame {
            origin: origin.map(|value| value as f32),
            spacing: spacing as f32,
            shore_margin: config.fog.shore_margin() as f32,
            travel: [0.0; 2],
            time: 0.0,
            seed,
            top_variation: config.fog.top_variation() as f32,
            ground_heights: config.heights(),
            ..GroundFrame::zeroed()
        };
        if parameters.origin.iter().any(|value| !value.is_finite())
            || !parameters.spacing.is_normal()
            || !parameters.shore_margin.is_normal()
        {
            return Err(Error::Unsupported("cloud surface field coordinates"));
        }
        let extent = wgpu::Extent3d {
            width: size[0] as u32,
            height: size[1] as u32,
            depth_or_array_layers: 1,
        };
        let data = surface_texels(&config.surface)?;
        let surface = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cloud surface field"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        upload_surface(queue, &surface, &data);
        let view = surface.create_view(&wgpu::TextureViewDescriptor::default());
        let frame = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cloud ground frame"),
            size: size_of::<GroundFrame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let rows = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cloud fog table"),
            size: row_bytes as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let table = config
            .fog
            .rows()
            .iter()
            .copied()
            .map(|row| GroundRecord {
                row: GroundRow::new(row, config.fog.noise_stretch()),
                ..GroundRecord::zeroed()
            })
            .collect();
        Ok(Self {
            surface,
            frame,
            rows,
            view,
            parameters: Box::new(parameters),
            table,
            fog: Arc::clone(&config.fog),
            source: Arc::clone(&config.surface),
        })
    }

    pub(crate) fn update_surface(
        &mut self,
        queue: &wgpu::Queue,
        surface: Arc<Surface>,
    ) -> Result<bool, Error> {
        if Arc::ptr_eq(&self.source, &surface) {
            return Ok(false);
        }
        if self.source.grid() != surface.grid() {
            return Err(Error::Unsupported("cloud surface field lattice changed"));
        }
        let data = surface_texels(&surface)?;
        upload_surface(queue, &self.surface, &data);
        self.parameters.ground_heights = surface_heights(&surface, &self.fog);
        self.source = surface;
        Ok(true)
    }

    /// Update the frame inputs from a committed weather state and display travel.
    pub fn upload(&mut self, queue: &wgpu::Queue, state: &State, travel: [f64; 2]) {
        self.upload_frame(queue, state, travel);
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "validated GPU metres and weather seconds"
    )]
    pub(crate) fn upload_frame(
        &mut self,
        queue: &wgpu::Queue,
        state: &State,
        travel: [f64; 2],
    ) -> u64 {
        self.parameters.travel = travel.map(|value| value as f32);
        self.parameters.time = self.fog.noise_time(state.time()) as f32;
        let mut disturbed = false;
        let mut table_bytes = 0;
        for (index, (record, row)) in self.table.iter_mut().zip(self.fog.rows()).enumerate() {
            let gpu = &mut record.row;
            let [depth, peak] = state.ground().envelope(index, row.radiative);
            gpu.optics[0] = row.extinction() as f32 * peak as f32;
            gpu.optics[1] = depth as f32;
            if let Some(turns) = self.fog.turnover(index, state) {
                let size = self.fog.noise_stretch().map(|v| v * row.noise_scale);
                let phase = gpu.anchor(travel, size, turns);
                let active = gpu.optics[1] > 0. && row.noise > 0. && state.air_wakes().len() > 0;
                disturbed |= active;
                if let Some(sample) = state.ground().surface_air(index) {
                    let [a, b] = sample.dilution_curve;
                    let clear = if active {
                        sample.clearing_fraction as f32
                    } else {
                        0.
                    };
                    gpu.rolling = [phase, 2., clear, a as f32];
                    gpu.mixing = [
                        sample.shear[0] as f32,
                        sample.shear[1] as f32,
                        sample.convective as f32,
                        b as f32,
                    ];
                } else {
                    gpu.rolling = [phase, 1., f32::from(u8::from(active)), 0.];
                    gpu.mixing = [0.; 4];
                }
            }
            table_bytes += record.send(
                queue,
                &self.rows,
                index,
                state.ground().mist_patch(index),
                row.extinction(),
            );
        }
        self.parameters.has_active_rows =
            u32::from(self.table.iter().any(|entry| entry.row.optics[1] > 0.0));
        // When the air is undisturbed the table disables all wake reads.
        // Leave the inactive tail of the uniform in place.
        let size = if disturbed {
            self.parameters.air.fill(state, travel);
            size_of::<GroundFrame>()
        } else {
            std::mem::offset_of!(GroundFrame, air)
        };
        queue.write_buffer(
            &self.frame,
            0,
            &bytemuck::bytes_of(&*self.parameters)[..size],
        );
        size as u64 + table_bytes
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "use the same limits as the upper Sun-path textures"
    )]
    pub(crate) fn set_upper_heights(&mut self, heights: [f64; 2]) {
        self.parameters.upper_heights = heights.map(|value| value as f32);
    }

    pub(super) fn set_sun_angular_radius(&mut self, radians: f32) {
        self.parameters.sun_angular_radius = radians;
    }

    pub(crate) fn has_active_rows(&self) -> bool {
        self.parameters.has_active_rows != 0
    }

    /// Sum of envelope peaks in 1/m and count of active wake samples.
    /// Read the actual table compiled for the current upload.
    pub(crate) fn work(&self, state: &State) -> (f32, usize) {
        let peak = self.table.iter().map(|entry| entry.row.optics[0]).sum();
        let stirring = self.table.iter().any(|entry| entry.row.rolling[2] > 0.);
        (peak, if stirring { state.air_wakes().len() } else { 0 })
    }

    /// Depth above local terrain with a metre to meet the upper Sun path.
    /// Include the deepest hollow when a row pools below the regional datum.
    #[expect(clippy::cast_possible_truncation, reason = "validated metres")]
    pub(crate) fn local_top(&self) -> f32 {
        let gulf = self
            .source
            .nodes()
            .map(|[ground, datum, _]| datum - ground)
            .fold(0., f64::max);
        let depth = self
            .fog
            .rows()
            .iter()
            .map(|r| r.depth + r.pooling * (gulf - r.depression))
            .fold(0., f64::max);
        (depth + 1.).max(2.) as f32
    }

    pub(super) fn heights(&self) -> [f32; 3] {
        self.parameters.ground_heights
    }

    /// Density shader, including the three bindings beginning at `first`.
    pub fn source(group: u32, first: u32) -> String {
        format!(
            "@group({group}) @binding({first}) var ground_surface_texture: texture_2d<f32>;\n\
             @group({group}) @binding({frame}) var<uniform> ground_frame: GroundFrame;\n\
             @group({group}) @binding({rows}) var<storage, read> ground_rows: array<GroundRecord>;\nconst MIST_PATCH_SIDE:u32={side}u;\n{}",
            AirGrid::shader() + include_str!("ground.wgsl"),
            side = MistPatch::SIDE,
            frame = first + 1,
            rows = first + 2,
        )
    }

    /// Surface, frame and row entries beginning at `first`.
    pub fn layout(first: u32) -> [wgpu::BindGroupLayoutEntry; 3] {
        let stages = wgpu::ShaderStages::COMPUTE;
        [
            binding::texture(
                first,
                stages,
                wgpu::TextureSampleType::Float { filterable: false },
                wgpu::TextureViewDimension::D2,
            ),
            binding::uniform(first + 1, stages, size_of::<GroundFrame>() as u64),
            binding::storage(first + 2, stages, true, size_of::<GroundRecord>() as u64),
        ]
    }

    /// Bind the surface, frame and row data beginning at `first`.
    pub fn entries(&self, first: u32) -> [wgpu::BindGroupEntry<'_>; 3] {
        [
            wgpu::BindGroupEntry {
                binding: first,
                resource: wgpu::BindingResource::TextureView(&self.view),
            },
            wgpu::BindGroupEntry {
                binding: first + 1,
                resource: self.frame.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: first + 2,
                resource: self.rows.as_entire_binding(),
            },
        ]
    }
}

/// Readback handles for the prepared ground condensate provider's products.
#[derive(Clone)]
pub struct GroundProducts {
    /// Whole Sun-path depth, surface height and independent visibility.
    pub band: wgpu::Texture,
    /// Scene target and the camera records that located its samples.
    pub medium: thrum_render::atmosphere::ViewVolumeMediumTarget,
}

pub(crate) struct GroundGpu {
    pub(crate) field: GroundField,
    pub(crate) phases: lighting::LightTable,
    pub(crate) targets: GroundTargets,
    pub(crate) band_cadence: Cadence<[i64; 2]>,
    pub(crate) medium_cadence: Cadence<MediumView>,
}

/// Tracks the age of a whole ground product across submitted frames.
pub(crate) struct Cadence<T> {
    period: u32,
    age: u32,
    accepted: Option<T>,
    recorded: Option<T>,
}

impl<T: Copy + PartialEq> Cadence<T> {
    const fn new() -> Self {
        Self {
            period: 1,
            age: 0,
            accepted: None,
            recorded: None,
        }
    }

    pub(crate) fn set_period(&mut self, period: u32) {
        if self.period != period {
            self.period = period;
            self.invalidate();
        }
    }

    pub(crate) fn invalidate(&mut self) {
        self.accepted = None;
    }

    pub(crate) fn plan(&mut self, view: T, reset: bool) -> bool {
        self.recorded =
            (reset || self.accepted != Some(view) || self.age + 1 >= self.period).then_some(view);
        self.runs()
    }

    pub(crate) fn runs(&self) -> bool {
        self.recorded.is_some()
    }

    pub(crate) fn submitted(&mut self) {
        if let Some(view) = self.recorded.take() {
            self.accepted = Some(view);
            self.age = 0;
        } else {
            self.age += 1;
        }
    }
}

/// The frustum signature used to keep coefficients with their observer.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct MediumView {
    camera: [u32; 3],
    forward: [u32; 3],
    extent: [u32; 2],
}

impl MediumView {
    pub(crate) fn new(frame: &thrum_render::contribution::ContributionFrame) -> Self {
        // The perspective matrix's homogeneous row gives the view's forward
        // basis with no per-frame projection jitter.
        Self {
            camera: frame.camera.map(f32::to_bits),
            forward: std::array::from_fn(|axis| frame.view_proj[axis][3].to_bits()),
            extent: frame.render_extent,
        }
    }
}

pub(crate) struct GroundTargets {
    pub(crate) band: band::Band,
    pub(crate) medium: medium::Medium,
}

impl GroundTargets {
    pub(crate) fn new(
        surface: &thrum_render::contribution::SceneSurface<'_>,
        weather: &crate::WeatherMap,
        sun: &crate::SunPath,
        sun_mapping: &wgpu::Buffer,
        field: &GroundField,
        phases: &lighting::LightTable,
        sky: bool,
        shapes: Option<&crate::shapes::Shapes>,
    ) -> Result<Self, Error> {
        let band = band::Band::new(surface, field, sun, sun_mapping)?;
        let medium = medium::Medium::new(
            surface,
            weather,
            sun,
            sun_mapping,
            field,
            phases,
            &band,
            sky,
            shapes,
        )?;
        Ok(Self { band, medium })
    }
}

impl GroundGpu {
    pub(crate) fn new(
        surface: &thrum_render::contribution::SceneSurface<'_>,
        config: &GroundConfig,
        weather: &crate::WeatherMap,
        sun: &crate::SunPath,
        sky: bool,
        shapes: Option<&crate::shapes::Shapes>,
    ) -> Result<Self, Error> {
        let field = GroundField::new(surface.device, surface.queue, config, weather.seed())?;
        let phases = lighting::LightTable::new(surface.device, &config.fog)?;
        let targets = GroundTargets::new(
            surface,
            weather,
            sun,
            sun.mapping(),
            &field,
            &phases,
            sky,
            shapes,
        )?;
        Ok(Self {
            field,
            phases,
            targets,
            band_cadence: Cadence::new(),
            medium_cadence: Cadence::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{
        GroundField, GroundFrame, GroundRecord, GroundRow,
        rolling::{AirGrid, Wake},
    };

    use thrum_test_support::records;

    impl records::Kind for GroundRow {
        const KIND: Option<records::RecordScalar> = None;
    }

    impl records::Kind for AirGrid {
        const KIND: Option<records::RecordScalar> = None;
    }

    impl records::Kind for Wake {
        const KIND: Option<records::RecordScalar> = None;
    }

    #[test]
    fn ground_density_records_match_the_shader() {
        records::named(
            "ground density",
            &GroundField::source(0, 0),
            &[
                thrum_test_support::record!(
                    GroundFrame as "GroundFrame",
                    origin, spacing, shore_margin, travel, time, seed, upper_heights,
                    has_active_rows, top_variation, ground_heights, sun_angular_radius, air
                ),
                thrum_test_support::record!(Wake as "MistWake",centre_radius,drag_inverse,circulation),
                thrum_test_support::record!(AirGrid as "MistGrid",origin_scale,masks,wakes),
                thrum_test_support::record!(GroundRecord as "GroundRecord", row, region,strength,samples),
                thrum_test_support::record!(GroundRow as "GroundRow", shape, bank, optics, affinity, noise_stretch,rolling,mixing,cells,cycles,offset,scale),
            ],
        );
    }
}
