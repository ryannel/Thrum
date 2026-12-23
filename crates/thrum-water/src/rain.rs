//! The water surface's gain and filtering inputs for the optional rain bands.
mod spatial;
use spatial::Local;
pub use spatial::{RainImpactReport, SpatialRain};
use thrum_render::{
    binding,
    contribution::{ContributionFrame, QualityInvalidation, QualityKnob, QualitySettings},
    runtime::DeviceSite,
};
use thrum_sea::rain::Bands;
use thrum_water_model::{Map, RainBands};

pub(super) const KNOB: &str = "water.rain_cadence";
pub(super) fn quality(spatial: bool) -> QualitySettings {
    let mut knobs = vec![QualityKnob {
        name: KNOB.into(),
        effect: "Display frames between rain band evaluations",
        value: 1,
        range: 1..=4,
        invalidation: QualityInvalidation::EffectHistory,
        governor_steps: Some([1, 2, 4]),
    }];
    if spatial {
        knobs.push(QualityKnob {
            name: "water.rain_impacts".into(),
            effect: "Local streaks and impacts, from surface only (0) to Ultra (4)",
            value: 3,
            range: 0..=4,
            invalidation: QualityInvalidation::EffectHistory,
            governor_steps: Some([3, 2, 1]),
        });
    }
    QualitySettings::new(knobs).expect("rain controls")
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct RainSurface {
    lengths: [f32; 4],
    canopy: [f32; 4],
    grid: [f32; 4],
    footprint_scale: [f32; 4],
    streak: [f32; 4],
    local_field: [f32; 4],
    handover: [f32; 4],
    region: [f32; 4],
    tiles: [f32; 4],
    wind: [f32; 4],
    events: [f32; 4],
    weather: [f32; 4],
    weather_size: [f32; 4],
    moving: [f32; 4],
}
pub(super) struct Rain {
    pub(super) bands: Bands,
    canopy: wgpu::TextureView,
    canopy_bytes: u64,
    sampler: wgpu::Sampler,
    settings: RainSurface,
    local: Option<Box<Local>>,
    events: wgpu::Buffer,
    since_run: u32,
    last_time: Option<f64>,
    recorded_time: f64,
    pub(super) pending: bool,
    active: bool,
    ceiling: RingCeiling,
    streak_intensity: f32,
    pub(super) recorded_drops: [usize; 2],
}

impl Rain {
    pub(super) const STREAK_COUNT: u32 = 3200;

    pub(super) fn instances(&self) -> u32 {
        self.local
            .as_deref()
            .map_or(Self::STREAK_COUNT, Local::instances)
    }

    pub(super) fn impacts(&self) -> Option<RainImpactReport> {
        self.local.as_deref().map(Local::report)
    }

    pub(super) fn height_bound(&self) -> f64 {
        // The schedule (including a held field) already knows whether the
        // previous rain can still be present. The instantaneous flux does not.
        let [a, b] = self.bands.peak_tile_drops();
        self.ceiling
            .height(self.active, [a.saturating_add(self.bands.near_peak()), b])
    }

    pub(super) fn streak_intensity(&self) -> f32 {
        self.streak_intensity
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "validated canopy and depth response in GPU units"
    )]
    pub(super) fn new(
        device: &DeviceSite,
        queue: &wgpu::Queue,
        model: &RainBands,
        spatial: Option<&SpatialRain>,
        cascades: &wgpu::Texture,
        sampler: wgpu::Sampler,
    ) -> Result<Self, String> {
        let grid = model
            .canopy_grid()
            .ok_or("rain bands need prepared canopy columns")?;
        let response = &model.table().depth_response;
        let [columns, height] = grid.size;
        let (origin, offset) = super::canopy::origin_parts(&grid);
        let (mut records, width, code) = if grid.sparse_cells.is_empty() {
            if columns.checked_mul(height) != Some(grid.columns.len()) {
                return Err("rain canopy columns do not match its dimensions".into());
            }
            (
                grid.columns
                    .iter()
                    .copied()
                    .map(super::canopy::layers)
                    .collect(),
                columns.max(1),
                0,
            )
        } else {
            let sparse =
                super::canopy::SparseColumns::pack(&grid).ok_or("invalid sparse canopy")?;
            let mut texels = Vec::with_capacity(sparse.texels.len() + 1);
            texels.push([offset[0], offset[1], 0.0, 0.0]);
            texels.extend(sparse.texels);
            (texels, 1024, sparse.code)
        };
        let depth_start = records.len();
        records.extend(
            response
                .iter()
                .map(|&[depth, gain]| [depth as f32, gain as f32, 0.0, 0.0]),
        );
        let width = width.max(16);
        let local = spatial
            .map(|spatial| Local::new(spatial, &mut records, width))
            .transpose()?;
        // The last row is a small per-frame header. Static records keep
        // their original linear offsets, including sparse canopy chains.
        let rows = records.len().div_ceil(width) + 1;
        let limit = device.limits().max_texture_dimension_2d as usize;
        if width > limit || rows > limit {
            return Err("rain canopy exceeds the device texture dimension limit".into());
        }
        records.resize(width * rows, [0.0; 4]);
        let extent = wgpu::Extent3d {
            width: width as u32,
            height: rows as u32,
            depth_or_array_layers: 1,
        };
        let canopy = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rain canopy and depth response"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            canopy.as_image_copy(),
            bytemuck::cast_slice(&records),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(extent.width * 16),
                rows_per_image: None,
            },
            extent,
        );
        let [a, b] = model.profile().patches;
        let settings = RainSurface {
            lengths: [a as f32, b as f32, 0.0, 0.0],
            canopy: [
                origin[0],
                origin[1],
                grid.cell as f32,
                grid.edge_width as f32,
            ],
            grid: [columns as f32, height as f32, response.len() as f32, 0.0],
            // Preserve the physical filtering range used by the two bands.
            footprint_scale: [
                (a / 1.28) as f32,
                (b / 2.1) as f32,
                code as f32,
                depth_start as f32,
            ],
            streak: [0.0; 4],
            local_field: [0.0; 4],
            handover: [0.0; 4],
            region: [0.0; 4],
            tiles: [0.0; 4],
            wind: [0.0; 4],
            events: [0.0; 4],
            weather: [0.0; 4],
            weather_size: [0.0; 4],
            moving: [0.0; 4],
        };
        let events = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rain streak and impact events"),
            size: Local::capacity(local.is_some()),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Ok(Self {
            local,
            events,
            bands: Bands::in_cascades(device, model, cascades)
                .map_err(|error| error.to_string())?,
            canopy: canopy.create_view(&wgpu::TextureViewDescriptor::default()),
            canopy_bytes: size_of_val(records.as_slice()) as u64,
            sampler,
            settings,
            since_run: 0,
            last_time: None,
            pending: false,
            active: false,
            ceiling: RingCeiling::new(model),
            streak_intensity: 0.0,
            recorded_time: 0.0,
            recorded_drops: [0; 2],
        })
    }

    pub(super) fn bindings() -> [wgpu::BindGroupLayoutEntry; 2] {
        let stages = wgpu::ShaderStages::VERTEX_FRAGMENT;
        [
            binding::texture(
                20,
                stages,
                wgpu::TextureSampleType::Float { filterable: false },
                wgpu::TextureViewDimension::D2,
            ),
            binding::sampler(21, stages, wgpu::SamplerBindingType::Filtering),
        ]
    }

    pub(super) fn streak_bindings() -> [wgpu::BindGroupLayoutEntry; 2] {
        [
            Self::bindings()[0],
            binding::storage(19, wgpu::ShaderStages::VERTEX, true, 0),
        ]
    }

    pub(super) fn streak_resources(
        &self,
        device: &DeviceSite,
    ) -> (wgpu::BindGroupLayout, wgpu::BindGroup) {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rain streaks field"),
            entries: &Self::streak_bindings(),
        });
        let [canopy, _] = self.entries();
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rain streaks field"),
            layout: &layout,
            entries: &[
                canopy,
                wgpu::BindGroupEntry {
                    binding: 19,
                    resource: self.events.as_entire_binding(),
                },
            ],
        });
        (layout.into_raw(), group)
    }

    pub(super) fn entries(&self) -> [wgpu::BindGroupEntry<'_>; 2] {
        [
            wgpu::BindGroupEntry {
                binding: 20,
                resource: wgpu::BindingResource::TextureView(&self.canopy),
            },
            wgpu::BindGroupEntry {
                binding: 21,
                resource: wgpu::BindingResource::Sampler(&self.sampler),
            },
        ]
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "surface moments and wave height in GPU units"
    )]
    pub(super) fn record(
        &mut self,
        queue: &wgpu::Queue,
        map: &Map,
        frame: &ContributionFrame,
        (time, previous): (f64, f64),
        quality: &QualitySettings,
        full: bool,
    ) {
        let rain = map.rain();
        let cadence = quality.knobs()[0].value;
        let live = rain.filter(|model| model.active(time));
        let mut active = live.is_some();
        let texture = self.canopy.texture();
        let current_flux = rain.map_or(0.0, |model| {
            let history = model.history();
            history.rate(history.last)
        });
        let reference_flux = 60.0 / 3600.0;
        let streak_intensity = ((current_flux / reference_flux) as f32).clamp(0.0, 2.0);
        self.streak_intensity = streak_intensity;
        self.settings.streak = [streak_intensity, time as f32, 1.4, 0.3];
        let mut near = &[][..];
        if let Some(local) = self.local.as_mut() {
            let view = spatial::View {
                frame,
                time,
                previous,
                map,
                quality: quality.knobs()[1].value,
            };
            self.streak_intensity =
                local.record(&view, &mut self.settings, queue, texture, &self.events);
            near = local.rings.as_slice();
            active |= !near.is_empty();
        }
        self.pending = active
            && (full
                || self.settings.handover[2] > 0.0
                || self.last_time.is_none_or(|old| time <= old)
                || self.since_run + 1 >= cadence);
        if let Some(model) = rain.filter(|_| self.pending) {
            self.bands.record_with_near(queue, model, time, near);
            self.recorded_drops = self.bands.drop_counts();
        }
        if !active {
            self.recorded_drops = [0; 2];
            self.last_time = None;
        }
        self.active = active;
        self.recorded_time = time;
        self.settings.grid[3] = f32::from(active);
        // The streak vertex stage has no fragment-view uniform. Pack
        // the display extent beside the incident-field extent.
        self.settings.weather_size[2..].copy_from_slice(
            &frame
                .render_extent
                .map(|n| f32::from(u16::try_from(n).expect("GPU extent"))),
        );
        self.settings.lengths[2] = live.map_or(0.0, |model| model.moments(time) as f32);
        self.settings.lengths[3] =
            live.map_or(0.0, |model| (4.0 * model.variance(time).sqrt()) as f32);
        let mut header = texture.as_image_copy();
        header.origin.y = texture.height() - 1;
        queue.write_texture(
            header,
            bytemuck::bytes_of(&self.settings),
            wgpu::TexelCopyBufferLayout::default(),
            wgpu::Extent3d {
                width: (size_of::<RainSurface>() / 16) as u32,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
    }

    pub(super) fn invalidate(&mut self) {
        self.last_time = None;
    }

    pub(super) fn submitted(&mut self) {
        if self.pending {
            self.last_time = Some(self.recorded_time);
            self.since_run = 0;
        } else if self.active {
            self.since_run += 1;
        } else {
            self.invalidate();
        }
    }

    pub(super) fn bytes(&self) -> u64 {
        self.bands.bytes() + self.canopy_bytes + self.events.size()
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::RainSurface;
    use thrum_test_support::{record, records};

    #[test]
    fn surface_settings_match_the_shader_layout() {
        records::named(
            "rain surface",
            &records::declarations(crate::RAIN_GAIN_WGSL),
            &[record!(
                RainSurface,
                lengths,
                canopy,
                grid,
                footprint_scale,
                streak,
                local_field,
                handover,
                region,
                tiles,
                wind,
                events,
                weather,
                weather_size,
                moving
            )],
        );
    }
}

/// Maximum contribution of one drop to a sampled height. The immutable
/// table is normalized by its largest response across all classes before
/// the half-float conversion. Bilinear filtering and mip averages are convex.
pub(super) struct RingCeiling(f64);
impl RingCeiling {
    pub(super) fn new(model: &RainBands) -> Self {
        let table = model.table();
        let mut largest = 0.0_f64;
        for value in table.classes.iter().flat_map(|class| &class.height) {
            if !value.is_finite() {
                return Self(f64::INFINITY);
            }
            largest = largest.max(value.abs());
        }
        let response = table
            .depth_response
            .iter()
            .map(|row| row[1].abs())
            .fold(1.0_f64, f64::max);
        // Exposure and the soft birth threshold can only reduce the weight.
        // Include unit response beyond the bed and rounding through the mips.
        Self(1.025 * largest * response + 1.0e-6)
    }

    pub(super) fn height(&self, active: bool, counts: [usize; 2]) -> f64 {
        if !active {
            return 0.;
        }
        let Some(n) = counts[0]
            .checked_add(counts[1])
            .and_then(|n| u32::try_from(n).ok())
        else {
            return f64::INFINITY;
        };
        if !self.0.is_finite() {
            return f64::INFINITY;
        }
        f64::from(n) * self.0 + 2.0e-6
    }
}
