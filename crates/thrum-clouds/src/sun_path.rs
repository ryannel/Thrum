#[cfg(target_arch = "wasm32")]
pub(crate) mod ground_reference;
mod schedule;

use crate::noise::{Noise, SHAPE_PERIOD, SHAPE_SIZE};
use crate::{Error, RowStamp, WeatherMap};
use schedule::{PlacedInput, ScheduleInput, SunSchedule};
use thrum_cloud_model::State;
use thrum_render::{
    atmosphere::{GpuSunMapping, SunOpticalDepth},
    contribution::EffectTime,
    runtime::DeviceSite,
};

pub(crate) const PATH_PASSES: [&str; 3] = [
    "cloud Sun path near",
    "cloud Sun path middle",
    "cloud Sun path far",
];
pub(crate) const GROUND_PASS: &str = "cloud ground field";
pub(crate) const FAR_PASS: &str = "cloud far transmittance";
const SHADER: &str = concat!(
    include_str!("sun_path/params.wgsl"),
    include_str!("sun_path.wgsl"),
    "\n",
    include_str!("weather_volume/read.wgsl"),
    "\n",
    include_str!("weather_volume/plume_life.wgsl"),
    "\n",
    include_str!("weather_volume/density.wgsl"),
    "\n",
    include_str!("weather_volume/threshold.wgsl"),
    "\n",
    include_str!("erosion.wgsl")
);

const COMPOSE_SHADER: &str = concat!(
    include_str!("sun_path/params.wgsl"),
    include_str!("sun_path/compose.wgsl"),
);

#[cfg(any(test, target_arch = "wasm32"))]
const GROUND_REFERENCE_SHADER: &str = concat!(
    include_str!("sun_path/params.wgsl"),
    include_str!("sun_path/ground_reference.wgsl"),
    "\n",
    include_str!("weather_volume/read.wgsl"),
    "\n",
    include_str!("weather_volume/plume_life.wgsl"),
    "\n",
    include_str!("weather_volume/density.wgsl"),
    "\n",
    include_str!("weather_volume/threshold.wgsl"),
    "\n",
    include_str!("erosion.wgsl")
);

/// One camera-following window of Sun-ray columns.
#[derive(Clone, Copy, Debug)]
pub struct SunLevel {
    /// Width of a column at the layer's base, in metres.
    pub texel: f64,
    /// Height samples, including the top and bottom, a multiple of four.
    pub slices: u32,
    /// Maximum age of this level's rows, in weather seconds.
    pub maximum_age: f64,
}

/// Resolution, reach and age bounds of the optical-depth product.
#[derive(Clone, Debug)]
pub struct SunProfile {
    /// Square extent of each Sun-ray window.
    pub size: u32,
    /// Fine, middle and horizon windows.
    pub levels: [SunLevel; 3],
    /// Composed ground-field extent.
    pub ground_size: u32,
    /// Floor of the path direction's elevation in radians.
    pub lowest_elevation: f64,
    /// Ground-field border width as a fraction of the field's width.
    pub border_fraction: f64,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniform {
    weather: [[f32; 4]; 4],
    origin: [f32; 4],
    direction: [f32; 4],
    physical: [f32; 4],
    erosion: [f32; 4],
    bank_noise: [f32; 4],
    rows: [u32; 4],
    volume: [f32; 4],
    puff_noise: [f32; 4],
}

/// Retained optical depths toward the Sun, and the atmosphere's ground field.
pub struct SunPath {
    products: [wgpu::Texture; 3],
    clear_columns: [wgpu::Buffer; 3],
    ground: wgpu::Texture,
    held_light: wgpu::Buffer,
    mapping: wgpu::Buffer,
    params: Vec<wgpu::Buffer>,
    pipelines: [thrum_render::runtime::ComputePipeline; 3],
    groups: Vec<wgpu::BindGroup>,
    pub(crate) shape_noise: Noise,
    noise_preparation: Option<wgpu::CommandBuffer>,
    pub(crate) frame_heights: [f64; 2],
    schedule: SunSchedule,
}

impl SunPath {
    pub(crate) fn tally(&self, tally: &mut thrum_render::memory::MemoryTally) {
        for texture in &self.products {
            tally.texture("light through the clouds", texture);
        }
        for buffer in &self.clear_columns {
            tally.buffer("light through the clouds", buffer);
        }
        tally.texture("cloud shadow on the ground", &self.ground);
        tally.buffer("cloud shadow on the ground", &self.held_light);
    }

    pub(crate) fn set_maximum_ages(&mut self, ages: [f64; 3]) {
        self.schedule.set_maximum_ages(ages);
    }

    pub(crate) fn invalidate(&mut self) {
        self.schedule.invalidate();
    }

    pub(crate) fn uniforms(&self) -> &[wgpu::Buffer] {
        &self.params
    }
    pub(crate) fn disable(&self, queue: &wgpu::Queue) {
        queue.write_buffer(&self.mapping, 28, &0.0_f32.to_le_bytes());
    }
    /// Prepare three packed fp16 height windows and their composed ground field.
    /// # Errors
    /// Rejects unsupported dimensions, invalid cadences or a nonpositive Sun floor.
    pub fn new(
        device: &DeviceSite,
        weather: &WeatherMap,
        profile: SunProfile,
        target: Option<(wgpu::Texture, wgpu::Buffer)>,
    ) -> Result<Self, Error> {
        Self::new_with_shapes(device, weather, profile, target, None)
    }

    pub(crate) fn new_with_shapes(
        device: &DeviceSite,
        weather: &WeatherMap,
        profile: SunProfile,
        target: Option<(wgpu::Texture, wgpu::Buffer)>,
        shapes: Option<&crate::shapes::Shapes>,
    ) -> Result<Self, Error> {
        validate_profile(device, weather, &profile)?;
        let texture = |name, width, layers| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(name),
                size: wgpu::Extent3d {
                    width,
                    height: width,
                    depth_or_array_layers: layers,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::STORAGE_BINDING
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        };
        let products = std::array::from_fn(|i| {
            texture("cloud Sun path", profile.size, profile.levels[i].slices / 4)
        });
        let clear_columns = std::array::from_fn(|_| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cloud Sun clear columns"),
                size: u64::from(profile.size).pow(2) * size_of::<u32>() as u64,
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: false,
            })
        });
        let held_light = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cloud ground light held"),
            size: u64::from(profile.ground_size).pow(2) * size_of::<f32>() as u64,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let (ground, mapping) = if let Some((ground, mapping)) = target {
            validate_target(&profile, &ground, &mapping)?;
            (ground, mapping)
        } else {
            (
                texture("cloud ground field", profile.ground_size, 1),
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("cloud ground mapping and far value"),
                    size: size_of::<GpuSunMapping>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM
                        | wgpu::BufferUsages::STORAGE
                        | wgpu::BufferUsages::COPY_DST
                        | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                }),
            )
        };
        let use_textures = weather.volume.use_textures();
        let shader = format!(
            "{}\n{}\n{}",
            crate::weather_volume::read_bindings(0, 11, 12, 14, use_textures),
            crate::weather_volume::read_impl(use_textures),
            shapes.map_or_else(
                || format!("{SHADER}\n{}", include_str!("sun_path/without_placed.wgsl")),
                |_| shaped_shader(),
            ),
        );
        let layout = shapes.map(|shapes| shaped_path_layout(device, &shapes.layout, use_textures));
        let path_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cloud Sun path"),
            source: wgpu::ShaderSource::Wgsl(
                crate::weather_volume::key_shader(
                    shader,
                    weather.volume.local_volumes(),
                    weather.volume.has_coarse(),
                )
                .into(),
            ),
        });
        let compose_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cloud Sun ground and far"),
            source: wgpu::ShaderSource::Wgsl(COMPOSE_SHADER.into()),
        });
        let shape_noise = Noise::new(device, SHAPE_SIZE, "cloud shape noise");
        let noise_preparation = Some(shape_noise.prepare(device, weather.seed(), "shape"));
        let pipelines = std::array::from_fn(|i| {
            device.compute(&wgpu::ComputePipelineDescriptor {
                label: Some(["cloud Sun path", GROUND_PASS, FAR_PASS][i]),
                layout: if i == 0 { layout.as_deref() } else { None },
                module: if i == 0 {
                    &path_module
                } else {
                    &compose_module
                },
                entry_point: Some(["path", "ground", "far"][i]),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        });
        let params: Vec<_> = (0..4)
            .map(|_| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("cloud Sun path parameters"),
                    size: size_of::<Uniform>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            })
            .collect();
        let weather_views: Vec<_> = weather.textures()[..2]
            .iter()
            .map(|t| {
                t.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2Array),
                    ..Default::default()
                })
            })
            .collect();
        let product_views = products.each_ref().map(product_view);
        let mut groups = Vec::new();
        for i in 0..3 {
            groups.push(
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("cloud Sun path level"),
                    layout: &pipelines[0].get_bind_group_layout(0),
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: params[i].as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&weather_views[0]),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::TextureView(&weather_views[1]),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: wgpu::BindingResource::TextureView(&product_views[i]),
                        },
                        shape_noise.bind(9),
                        wgpu::BindGroupEntry {
                            binding: 10,
                            resource: wgpu::BindingResource::Sampler(&shape_noise.sampler),
                        },
                    ]
                    .into_iter()
                    .chain(weather.volume.read_entries(11, 12, 14))
                    .chain([wgpu::BindGroupEntry {
                        binding: 13,
                        resource: clear_columns[i].as_entire_binding(),
                    }])
                    .collect::<Vec<_>>(),
                }),
            );
        }
        groups.extend(ground_groups(
            device,
            &pipelines,
            &params[3],
            &product_views,
            (&ground, &held_light),
            &mapping,
        ));
        Ok(Self {
            products,
            clear_columns,
            ground,
            held_light,
            mapping,
            params,
            pipelines,
            groups,
            shape_noise,
            noise_preparation,
            frame_heights: [0.0; 2],
            schedule: SunSchedule::new(profile),
        })
    }

    pub(crate) fn prepare_target(
        &self,
        device: &DeviceSite,
        (ground, mapping): (wgpu::Texture, wgpu::Buffer),
    ) -> Result<SunTarget, Error> {
        validate_target(&self.schedule.profile, &ground, &mapping)?;
        let views = self.products.each_ref().map(product_view);
        let groups = ground_groups(
            device,
            &self.pipelines,
            &self.params[3],
            &views,
            (&ground, &self.held_light),
            &mapping,
        );
        Ok(SunTarget {
            ground,
            mapping,
            groups,
        })
    }

    pub(crate) fn install_target(&mut self, target: SunTarget) {
        if self.ground != target.ground || self.mapping != target.mapping {
            self.schedule.mark_ground_dirty();
        }
        self.ground = target.ground;
        self.mapping = target.mapping;
        let [ground, far] = target.groups;
        self.groups[3] = ground;
        self.groups[4] = far;
    }

    pub(crate) fn take_initialization(&mut self) -> Option<wgpu::CommandBuffer> {
        self.noise_preparation.take()
    }

    pub(crate) fn prepare_noise(&mut self, queue: &wgpu::Queue) {
        if let Some(command) = self.take_initialization() {
            queue.submit([command]);
        }
    }

    /// Register the ground field with the atmosphere; no CPU-fed copy is made.
    /// # Errors
    /// Returns the atmosphere's validation error for an incompatible resource.
    pub fn provider(
        &self,
        epoch: u64,
    ) -> Result<SunOpticalDepth, thrum_render::error::RenderError> {
        SunOpticalDepth::from_gpu(self.ground.clone(), self.mapping.clone(), epoch)
    }
    /// Reconstruct the simulation clock with the product's device generation.
    pub fn rebuild(&mut self, generation: u64, epoch: u64) {
        self.schedule.rebuild(generation, epoch);
    }

    /// Upload a frame's mapping and select a tick's product update.
    /// # Errors
    /// Rejects a nonfinite camera, Sun, or unsupported density range.
    pub fn upload(
        &mut self,
        queue: &wgpu::Queue,
        weather: &WeatherMap,
        time: EffectTime,
        state: &State,
        camera: [f64; 2],
        sun: [f32; 3],
        cut: bool,
    ) -> Result<(), Error> {
        self.upload_with_shapes(queue, weather, time, state, camera, sun, cut, None, false)
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "finite near-anchor metre and direction uniforms"
    )]
    pub(crate) fn upload_with_shapes(
        &mut self,
        queue: &wgpu::Queue,
        weather: &WeatherMap,
        time: EffectTime,
        state: &State,
        camera: [f64; 2],
        sun: [f32; 3],
        cut: bool,
        shapes: Option<&crate::shapes::Shapes>,
        placed_map_dirty: bool,
    ) -> Result<(), Error> {
        let (model, kind) = weather.density_data(state);
        let mut heights = weather.height_range();
        if let Some(shapes) = shapes {
            heights = shapes.heights(state, kind, model.pitch, heights);
        }
        let runs = self.schedule.plan(ScheduleInput {
            time,
            state,
            camera,
            sun,
            cut,
            deck: kind.deck,
            local_volumes: weather.volume.local_volumes(),
            placed: shapes.map(|shapes| PlacedInput {
                lease_changed: shapes.history_invalid(),
                map_dirty: placed_map_dirty,
            }),
        })?;
        if runs {
            let pending_origins = self.schedule.pending_origins();
            let pending_direction = self.schedule.pending_direction();
            let ranges = self.schedule.ranges();
            let profile = &self.schedule.profile;
            for i in 0..3 {
                let origin = pending_origins[i];
                let (start, count) = ranges[i];
                let mut w = [[0.0; 4]; 4];
                for (j, entry) in w.iter_mut().enumerate() {
                    *entry = [
                        (weather.origins()[j][0] - origin[0]) as f32,
                        (weather.origins()[j][1] - origin[1]) as f32,
                        weather.profile().texels[j] as f32,
                        weather.profile().size as f32,
                    ];
                }
                let uniform = Uniform {
                    weather: w,
                    origin: [
                        0.0,
                        0.0,
                        profile.levels[i].texel as f32,
                        profile.size as f32,
                    ],
                    direction: [
                        pending_direction[0],
                        pending_direction[1],
                        pending_direction[2],
                        0.0,
                    ],
                    physical: [
                        heights[0] as f32,
                        heights[1] as f32,
                        kind.extinction() as f32,
                        model.erosion as f32,
                    ],
                    erosion: [
                        model.detail_mean as f32,
                        (origin[0].rem_euclid(SHAPE_PERIOD) / SHAPE_PERIOD) as f32,
                        (origin[1].rem_euclid(SHAPE_PERIOD) / SHAPE_PERIOD) as f32,
                        profile.levels[i].texel as f32,
                    ],
                    bank_noise: crate::noise::bank_noise(origin, kind.deck),
                    rows: [start, count, profile.levels[i].slices, 0],
                    volume: [
                        (origin[0] - weather.volume.anchor[0]) as f32,
                        (origin[1] - weather.volume.anchor[1]) as f32,
                        model.puff_erosion as f32,
                        0.0,
                    ],
                    puff_noise: crate::noise::heaped_noise(origin, weather.volume.local_volumes()),
                };
                queue.write_buffer(&self.params[i], 0, bytemuck::bytes_of(&uniform));
            }
            let outer = pending_origins[2];
            let mut w = [[0.0; 4]; 4];
            for (i, entry) in w.iter_mut().enumerate().take(3) {
                *entry = [
                    (pending_origins[i][0] - outer[0]) as f32,
                    (pending_origins[i][1] - outer[1]) as f32,
                    profile.levels[i].texel as f32,
                    profile.levels[i].slices as f32,
                ];
            }
            let uniform = Uniform {
                weather: w,
                origin: [
                    0.0,
                    0.0,
                    (profile.levels[2].texel * f64::from(profile.size)
                        / f64::from(profile.ground_size)) as f32,
                    profile.ground_size as f32,
                ],
                direction: [0.0; 4],
                physical: [profile.size as f32, self.schedule.ground_share(), 0.0, 0.0],
                erosion: [0.0; 4],
                bank_noise: [0.0; 4],
                rows: [0; 4],
                volume: [0.0; 4],
                puff_noise: [0.0; 4],
            };
            queue.write_buffer(&self.params[3], 0, bytemuck::bytes_of(&uniform));
        }
        self.frame_heights = heights;
        self.write_mapping(queue, state, time, heights, cut);
        self.prepare_noise(queue);
        Ok(())
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "display travel is combined in f64 before narrowing world-relative GPU window coordinates"
    )]
    fn write_mapping(
        &self,
        queue: &wgpu::Queue,
        state: &State,
        time: EffectTime,
        heights: [f64; 2],
        cut: bool,
    ) {
        let origins = self.schedule.active_origins();
        let direction = self.schedule.active_direction();
        let profile = &self.schedule.profile;
        let travel = state.display_travel(
            f64::from(time.display_phase),
            time.tick_duration.as_secs_f64(),
            cut,
        );
        let width = profile.levels[2].texel * f64::from(profile.size);
        let metadata = GpuSunMapping {
            region: [
                (origins[2][0] + travel[0]) as f32,
                (origins[2][1] + travel[1]) as f32,
                (origins[2][0] + width + travel[0]) as f32,
                (origins[2][1] + width + travel[1]) as f32,
            ],
            plane_drift: [
                heights[0] as f32,
                0.0,
                0.0,
                f32::from(u8::from(self.schedule.is_active())),
            ],
            path_border: [
                direction[0],
                direction[1],
                direction[2],
                (width * profile.border_fraction) as f32,
            ],
            far: [0.0, 1.0, 0.0, 0.0],
            near: [
                (origins[0][0] + travel[0]) as f32,
                (origins[0][1] + travel[1]) as f32,
                (profile.levels[0].texel * f64::from(profile.size)) as f32,
                0.0,
            ],
            middle: [
                (origins[1][0] + travel[0]) as f32,
                (origins[1][1] + travel[1]) as f32,
                (profile.levels[1].texel * f64::from(profile.size)) as f32,
                0.0,
            ],
        };
        let bytes = bytemuck::bytes_of(&metadata);
        queue.write_buffer(&self.mapping, 0, &bytes[..48]);
        queue.write_buffer(&self.mapping, 52, &bytes[52..]);
    }
    /// Record one level, the ground composition or the far-value reduction.
    pub fn encode(&self, index: usize, pass: &mut wgpu::ComputePass<'_>) {
        self.encode_with_shapes(index, pass, None);
    }

    pub(crate) fn encode_with_shapes(
        &self,
        index: usize,
        pass: &mut wgpu::ComputePass<'_>,
        shapes: Option<&crate::shapes::Shapes>,
    ) {
        if !self.runs(index) {
            return;
        }
        let pipeline = if index < 3 { 0 } else { index - 2 };
        pass.set_pipeline(&self.pipelines[pipeline]);
        pass.set_bind_group(0, &self.groups[index], &[]);
        if index < 3
            && let Some(shapes) = shapes
        {
            pass.set_bind_group(1, &shapes.group, &[]);
        }
        let profile = &self.schedule.profile;
        let ranges = self.schedule.ranges();
        match index {
            0..=2 => {
                pass.dispatch_workgroups(profile.size.div_ceil(32), ranges[index].1, 1);
            }
            3 => pass.dispatch_workgroups(
                profile.ground_size.div_ceil(8),
                profile.ground_size.div_ceil(8),
                1,
            ),
            _ => pass.dispatch_workgroups(1, 1, 1),
        }
    }
    /// Commit only for a submitted encoder.
    pub fn submitted(&mut self) {
        self.schedule.submitted();
    }
    pub(crate) fn work(&self, index: usize) -> u64 {
        if !self.runs(index) {
            return 0;
        }
        let profile = &self.schedule.profile;
        let ranges = self.schedule.ranges();
        match index {
            0..=2 => {
                u64::from(profile.size)
                    * u64::from(ranges[index].1)
                    * u64::from(profile.levels[index].slices)
            }
            3 => u64::from(profile.ground_size).pow(2),
            _ => 1,
        }
    }

    /// Whether this pass has work in the current recording.
    pub fn runs(&self, index: usize) -> bool {
        self.schedule.runs(index)
    }
    /// Last submitted tick and weather time of each level's rows.
    pub fn row_stamps(&self) -> &[Vec<RowStamp>; 3] {
        self.schedule.row_stamps()
    }
    /// Declared dimensions and weather-time cadences.
    pub fn profile(&self) -> &SunProfile {
        &self.schedule.profile
    }
    /// Physical height windows.
    pub fn products(&self) -> &[wgpu::Texture; 3] {
        &self.products
    }
    /// Ground field read by the atmosphere.
    pub fn ground(&self) -> &wgpu::Texture {
        &self.ground
    }
    /// GPU mapping, including the mean-transmittance far value.
    pub fn mapping(&self) -> &wgpu::Buffer {
        &self.mapping
    }

    pub(crate) fn held_light(&self) -> &wgpu::Buffer {
        &self.held_light
    }

    pub(crate) fn clear_columns(&self) -> &[wgpu::Buffer; 3] {
        &self.clear_columns
    }
}

#[cfg(test)]
mod tests;

fn shaped_shader() -> String {
    format!(
        "{}\n{SHADER}\n{}",
        crate::shapes::shader(1),
        include_str!("sun_path/placed.wgsl")
    )
}

fn shaped_path_layout(
    device: &DeviceSite,
    shapes: &wgpu::BindGroupLayout,
    use_textures: bool,
) -> thrum_render::runtime::PipelineInput<wgpu::PipelineLayout> {
    use thrum_render::binding;
    use wgpu::{
        SamplerBindingType, ShaderStages, StorageTextureAccess, TextureSampleType,
        TextureViewDimension,
    };
    let stage = ShaderStages::COMPUTE;
    let field = |index| {
        binding::texture(
            index,
            stage,
            TextureSampleType::Float { filterable: false },
            TextureViewDimension::D2Array,
        )
    };
    let mut entries = vec![
        binding::uniform(0, stage, size_of::<Uniform>() as u64),
        field(1),
        field(2),
        binding::storage_texture(
            3,
            stage,
            StorageTextureAccess::WriteOnly,
            wgpu::TextureFormat::Rgba16Float,
            TextureViewDimension::D2Array,
        ),
        binding::texture(
            9,
            stage,
            TextureSampleType::Float { filterable: true },
            TextureViewDimension::D3,
        ),
        binding::sampler(10, stage, SamplerBindingType::Filtering),
        binding::storage(13, stage, false, 0),
    ];
    entries.extend(crate::WeatherVolume::read_layout(11, 12, 14, use_textures));
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("cloud Sun path level"),
        entries: &entries,
    });
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("cloud Sun path with shapes"),
        bind_group_layouts: &[Some(&layout), Some(shapes)],
        immediate_size: 0,
    })
}

fn validate_profile(
    device: &DeviceSite,
    weather: &WeatherMap,
    profile: &SunProfile,
) -> Result<(), Error> {
    if profile.size == 0
        || profile.ground_size < 4
        || !profile.ground_size.is_multiple_of(2)
        || profile.levels.iter().any(|l| {
            !l.texel.is_finite()
                || l.texel <= 0.0
                || l.slices < 8
                || l.slices % 4 != 0
                || !l.maximum_age.is_finite()
                || l.maximum_age <= 0.0
        })
        || profile.levels.windows(2).any(|x| x[0].texel >= x[1].texel)
        || !profile.lowest_elevation.is_finite()
        || !(0.0..std::f64::consts::FRAC_PI_2).contains(&profile.lowest_elevation)
        || profile.lowest_elevation == 0.0
        || !profile.border_fraction.is_finite()
        || !(0.0..0.5).contains(&profile.border_fraction)
        || profile.border_fraction == 0.0
        || weather.profile().texels.len() != 4
    {
        return Err(Error::Unsupported(
            "Sun path dimensions, cadence, border or weather levels",
        ));
    }
    let limits = device.limits();
    if profile.size.max(profile.ground_size) > limits.max_texture_dimension_2d
        || profile
            .levels
            .iter()
            .any(|level| level.slices / 4 > limits.max_texture_array_layers)
    {
        return Err(Error::DeviceLimit("Sun path texture limits"));
    }
    let cache_bytes = u64::from(profile.size).pow(2) * size_of::<u32>() as u64;
    let cache_bytes =
        cache_bytes.max(u64::from(profile.ground_size).pow(2) * size_of::<f32>() as u64);
    if cache_bytes > limits.max_storage_buffer_binding_size || cache_bytes > limits.max_buffer_size
    {
        return Err(Error::DeviceLimit("Sun path column and ground buffers"));
    }
    Ok(())
}

pub(crate) struct SunTarget {
    pub(crate) ground: wgpu::Texture,
    pub(crate) mapping: wgpu::Buffer,
    groups: [wgpu::BindGroup; 2],
}

fn validate_target(
    profile: &SunProfile,
    ground: &wgpu::Texture,
    mapping: &wgpu::Buffer,
) -> Result<(), Error> {
    if ground.width() != profile.ground_size
        || ground.height() != profile.ground_size
        || ground.format() != wgpu::TextureFormat::Rgba16Float
    {
        return Err(Error::Unsupported(
            "registered ground-field dimensions or format",
        ));
    }
    SunOpticalDepth::from_gpu(ground.clone(), mapping.clone(), 0)
        .map_err(|_| Error::Unsupported("registered ground-field usage"))?;
    Ok(())
}

fn product_view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

fn ground_groups(
    device: &DeviceSite,
    pipelines: &[thrum_render::runtime::ComputePipeline; 3],
    params: &wgpu::Buffer,
    product_views: &[wgpu::TextureView; 3],
    (ground, held_light): (&wgpu::Texture, &wgpu::Buffer),
    mapping: &wgpu::Buffer,
) -> [wgpu::BindGroup; 2] {
    let ground_view = ground.create_view(&wgpu::TextureViewDescriptor::default());
    let entries = [
        wgpu::BindGroupEntry {
            binding: 0,
            resource: params.as_entire_binding(),
        },
        wgpu::BindGroupEntry {
            binding: 4,
            resource: wgpu::BindingResource::TextureView(&product_views[0]),
        },
        wgpu::BindGroupEntry {
            binding: 5,
            resource: wgpu::BindingResource::TextureView(&product_views[1]),
        },
        wgpu::BindGroupEntry {
            binding: 6,
            resource: wgpu::BindingResource::TextureView(&product_views[2]),
        },
        wgpu::BindGroupEntry {
            binding: 7,
            resource: wgpu::BindingResource::TextureView(&ground_view),
        },
        wgpu::BindGroupEntry {
            binding: 9,
            resource: held_light.as_entire_binding(),
        },
    ];
    let ground_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("cloud ground composition"),
        layout: &pipelines[1].get_bind_group_layout(0),
        entries: &entries,
    });
    let far_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("cloud far transmittance"),
        layout: &pipelines[2].get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::TextureView(&product_views[2]),
            },
            wgpu::BindGroupEntry {
                binding: 8,
                resource: mapping.as_entire_binding(),
            },
        ],
    });
    [ground_group, far_group]
}
