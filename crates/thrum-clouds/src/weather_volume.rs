//! Two-key heaped profiles in an air-frame volume.
mod atlas;
mod cell_shapes;
mod far;
pub(crate) mod geometry;
mod keys;
mod part_keys;
mod schedule;
mod sparse;

use crate::{Error, RowStamp, weather::resolve_type};
use atlas::Atlas;
pub(crate) use cell_shapes::CellShapes;
use keys::KEY_COUNT;
use schedule::{Published, Recording, Schedule};
pub(crate) use sparse::LightBricks;
pub use sparse::{CoarseLevel, CoarseRecord};
use thrum_cloud_model::{Field, HeapedForm, Profile, State, Type};
use thrum_render::{contribution::EffectTime, runtime::DeviceSite};

pub(crate) const PASS: &str = "cloud weather volume";
pub(crate) const READ_SHADER: &str = concat!(
    include_str!("weather_volume/read.wgsl"),
    "\n",
    include_str!("weather_volume/plume_life.wgsl")
);
const READ_TEXTURES: &str = include_str!("weather_volume/read_textures.wgsl");
const READ_BUFFERS: &str = include_str!("weather_volume/read_buffers.wgsl");

pub(crate) fn read_impl(use_textures: bool) -> &'static str {
    if use_textures {
        READ_TEXTURES
    } else {
        READ_BUFFERS
    }
}

pub(crate) fn read_bindings(
    group: u32,
    profiles: u32,
    data: u32,
    far_profiles: u32,
    use_textures: bool,
) -> String {
    if use_textures {
        format!(
            "@group({group}) @binding({profiles}) var weather_profiles_tex: texture_3d<f32>;\n\
             @group({group}) @binding({data}) var<storage, read> weather_volume: WeatherVolumeView;\n\
             @group({group}) @binding({far_profiles}) var far_profiles_tex: texture_3d<f32>;\n"
        )
    } else {
        format!(
            "@group({group}) @binding({profiles}) var<storage, read> weather_profiles: array<u32>;\n\
             @group({group}) @binding({data}) var<storage, read> weather_volume: WeatherVolumeView;\n"
        )
    }
}
const MAX_LEVELS: usize = 8;
pub(super) const VIEW_HEADER_WORDS: usize = 1 + 3 * MAX_LEVELS;
pub(super) const VIEW_FIXED_WORDS: usize = VIEW_HEADER_WORDS + 1 + far::HEADER_WORDS;

pub(crate) fn key_shader(source: String, local_volumes: bool, has_coarse: bool) -> String {
    choice_shader(source, local_volumes, has_coarse, true)
}

/// [`key_shader`], where a program without `choices` reads the sparse levels alone: it leaves out
/// the formation walk and all else that only a diagnostic selects while it runs.
pub(crate) fn choice_shader(
    mut source: String,
    local_volumes: bool,
    has_coarse: bool,
    choices: bool,
) -> String {
    use std::fmt::Write as _;
    let side = thrum_cloud_model::HEAPED_PLUME_SIDE;
    let profile_count = thrum_cloud_model::HEAPED_PLUME_PROFILES.len() / (side * side * side);
    writeln!(
        source,
        "\nconst WEATHER_SHARED_KEYS: bool = {local_volumes};\nconst WEATHER_HAS_COARSE: bool = {has_coarse};\nconst RUNTIME_CHOICES: bool = {choices};\nconst PLUME_SIDE: u32 = {side}u;\nconst PLUME_PROFILE_COUNT: u32 = {profile_count}u;"
    )
    .expect("write to a string");
    source.push_str(&crate::noise::heaped_constants());
    source.push('\n');
    source.push_str(include_str!("weather_volume/billow.wgsl"));
    source.push_str(include_str!("weather_volume/material.wgsl"));
    source
}

/// Dimensions and fixed tick cadence of the weather volume.
#[derive(Clone, Debug)]
pub struct WeatherVolumeProfile {
    /// Column count along each axis of a level.
    pub size: u32,
    /// Voxel size in metres, from fine to coarse.
    pub voxels: Vec<f64>,
    /// Part grid. Each part refreshes on its scheduled turn.
    pub parts: [u32; 2],
    /// Committed presentation delay. For shared keys it spans two snapshots.
    pub key_interval: u32,
    /// Sparse coarse levels beyond the fine ones, fine to coarse. Bricks are
    /// resident only where a formation reaches, and each node holds every
    /// key, so a reader takes both keys in one filtered read. Local volumes
    /// only; with none, distant readers walk the formation index.
    pub coarse: Vec<CoarseLevel>,
    /// Bricks the coarse levels' pool holds.
    pub coarse_slots: u32,
}

/// A fine level as the local light cache sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FineLight {
    /// Columns along each side of the level's window.
    pub size: u32,
    /// Heights in each column.
    pub heights: u32,
    /// The window's origin in columns.
    pub origin: [i32; 2],
}

/// How readers take heaped density outside the fine levels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HeapedReader {
    /// One filtered read of the sparse coarse levels at constant cost.
    #[default]
    CoarseLevels,
    /// The diagnostic selection: fine levels, then a walk of the formations
    /// listed for each sample's bin, as before the coarse levels.
    FormationWalk,
    /// Alternate the two every given number of ticks, starting with the
    /// coarse levels, to compare them inside one run.
    Alternate(u64),
}

impl Default for WeatherVolumeProfile {
    fn default() -> Self {
        Self {
            size: 512,
            voxels: vec![50.0, 100.0],
            parts: [5, 6],
            key_interval: 30,
            coarse: Vec::new(),
            coarse_slots: 0,
        }
    }
}

/// The two states used by the part's reader, ordered from older to newer.
#[derive(Clone, Copy, Debug)]
pub struct WeatherVolumeKeys {
    /// The states that wrote the keys in the texture.
    pub stamps: [RowStamp; 2],
    /// Fraction toward the newer state.
    pub weight: f32,
    /// Physical key holding the older state.
    pub older_key: usize,
    /// Physical key holding the newer state.
    pub newer_key: usize,
}

/// Readback address and model position of a packed voxel.
#[derive(Clone, Copy, Debug)]
pub struct WeatherVolumeVoxel {
    /// Texel coordinates and array layer in the packed volume.
    pub texel: [u32; 3],
    /// Byte within the R32Uint texel.
    pub lane: u32,
    /// The voxel's centre in air-frame metres.
    pub centre: [f64; 3],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Fill {
    atlas: [u32; 4],
    part: [u32; 4],
    window: [i32; 4],
    grid: [u32; 4],
    metres: [f32; 4],
    puff: [f32; 4],
    atlas_extent: [u32; 4],
}

struct Level {
    spacing: f64,
    vertical: f64,
    first_layer: u32,
    blocks: u32,
    origin: [i32; 2],
    pending_origin: [i32; 2],
    fills: Vec<Fill>,
    geometry: Vec<geometry::Word>,
    capacity: usize,
    job_buffer: wgpu::Buffer,
    geometry_buffer: wgpu::Buffer,
    bind: wgpu::BindGroup,
    // Leading geometry words (the shared profile bytes) already resident, so
    // later recordings upload only their bins and formations.
    resident_header: usize,
}

/// The packed, apron-aware volume of uneroded heaped profiles.
pub struct WeatherVolume {
    profile: WeatherVolumeProfile,
    atlas: Atlas,
    model: Profile,
    field: Field,
    types: Vec<Type>,
    bottom: f64,
    schedule: Schedule,
    pipeline: thrum_render::runtime::ComputePipeline,
    sparse: Option<sparse::Sparse>,
    reader: HeapedReader,
    binding_limit: u64,
    tick: u64,
    profiles: wgpu::Buffer,
    profiles_tex: wgpu::Texture,
    profiles_view: wgpu::TextureView,
    far_profiles_tex: wgpu::Texture,
    far_profiles_view: wgpu::TextureView,
    far_profiles_uploaded: bool,
    use_textures: bool,
    packed_extent: [u32; 3],
    view_data: wgpu::Buffer,
    pub(crate) anchor: [f64; 2],
    view_words: Vec<[u32; 4]>,
    key_count: u32,
    far: Option<far::Far>,
    last_far_upload_bytes: u64,
    levels: Vec<Level>,
    shapes: CellShapes,
    prepared: bool,
}

impl WeatherVolume {
    /// Create both keys for every level and apron.
    ///
    /// # Errors
    /// Rejects invalid weather, volume dimensions and insufficient device limits.
    pub fn new(
        device: &DeviceSite,
        seed: u32,
        model: Profile,
        types: Vec<Type>,
        profile: WeatherVolumeProfile,
    ) -> Result<Self, Error> {
        Self::new_with_heaped_form(device, seed, model, types, profile, HeapedForm::default())
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::too_many_lines,
        reason = "checked voxel blocks and volume texture initialization"
    )]
    pub(crate) fn new_with_heaped_form(
        device: &DeviceSite,
        seed: u32,
        model: Profile,
        types: Vec<Type>,
        profile: WeatherVolumeProfile,
        form: HeapedForm,
    ) -> Result<Self, Error> {
        let field = Field::new(seed, model, types.clone())
            .map_err(Error::Model)?
            .with_heaped_form(form);
        let local_volumes = form == HeapedForm::Plumes;
        let key_count = if local_volumes { KEY_COUNT as u32 } else { 2 };
        let limits = device.limits();
        if profile.size > limits.max_texture_dimension_2d
            || profile.voxels.is_empty()
            || profile.voxels.len() + profile.coarse.len() > MAX_LEVELS
            || profile
                .voxels
                .iter()
                .chain(profile.coarse.iter().flat_map(|level| level.voxel.iter()))
                .any(|spacing| !spacing.is_finite() || *spacing <= 0.0)
        {
            return Err(Error::DeviceLimit("weather volume level dimensions"));
        }
        if !profile.coarse.is_empty() && !local_volumes {
            return Err(Error::Unsupported(
                "coarse weather volume levels need local volumes",
            ));
        }
        let part_count = profile.parts[0]
            .checked_mul(profile.parts[1])
            .ok_or(Error::DeviceLimit("weather volume part count"))?;
        if part_count > limits.max_compute_workgroups_per_dimension / key_count {
            return Err(Error::DeviceLimit("weather volume part dispatch"));
        }
        if local_volumes && (profile.key_interval < 2 || !profile.key_interval.is_multiple_of(2)) {
            return Err(Error::Unsupported(
                "weather volume needs an even presentation delay",
            ));
        }
        if !local_volumes && profile.key_interval < part_count {
            return Err(Error::Unsupported("weather volume needs a tick per part"));
        }
        let atlas = Atlas::new(profile.size, profile.parts)?;
        let key_interval = profile.key_interval;
        let bottom = types
            .iter()
            .map(|kind| kind.base)
            .fold(f64::INFINITY, f64::min);
        let depth = types
            .iter()
            .map(|kind| kind.base)
            .fold(f64::NEG_INFINITY, f64::max)
            + types[types.len() - 1].depth[1]
            - bottom;
        // Fine levels hold blocks of four heights for each key. The sparse
        // coarse levels' brick pool follows them in the same atlas.
        let mut blocks = Vec::with_capacity(profile.voxels.len());
        let mut layers = 0;
        for vertical in &profile.voxels {
            let count = (depth / (vertical * 4.0)).ceil().max(1.0);
            if count * f64::from(key_count) * f64::from(part_count)
                > f64::from(limits.max_compute_workgroups_per_dimension)
            {
                return Err(Error::DeviceLimit("weather volume dispatch"));
            }
            let count = count as u32;
            blocks.push((layers, count));
            layers += count * key_count;
        }
        let pool = (!profile.coarse.is_empty())
            .then(|| sparse::Pool::new(layers, atlas.extent, profile.coarse_slots));
        layers += pool.map_or(0, |pool| pool.layers());
        if layers > limits.max_texture_dimension_3d
            || atlas
                .extent
                .iter()
                .any(|&side| side > limits.max_texture_dimension_3d)
        {
            return Err(Error::DeviceLimit("weather volume packed layers"));
        }
        let packed_extent = [atlas.extent[0], atlas.extent[1], layers];
        let bytes = u64::from(atlas.extent[0]) * u64::from(atlas.extent[1]) * u64::from(layers) * 4;
        if bytes > limits.max_storage_buffer_binding_size || bytes > limits.max_buffer_size {
            return Err(Error::DeviceLimit("weather volume profile bytes"));
        }
        let profiles = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(PASS),
            size: bytes,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let profiles_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cloud weather volume texture"),
            size: wgpu::Extent3d {
                width: packed_extent[0],
                height: packed_extent[1],
                depth_or_array_layers: packed_extent[2],
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let profiles_view = profiles_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D3),
            ..Default::default()
        });
        let far_extent = far::profile_mip_atlas().1;
        let far_profiles_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cloud far plume profiles"),
            size: wgpu::Extent3d {
                width: far_extent[0],
                height: far_extent[1],
                depth_or_array_layers: far_extent[2],
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let far_profiles_view = far_profiles_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D3),
            ..Default::default()
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(PASS),
            source: wgpu::ShaderSource::Wgsl(
                geometry::shader(include_str!("weather_volume/fill.wgsl"), form).into(),
            ),
        });
        let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some(PASS),
            layout: None,
            module: &shader,
            entry_point: Some("fill_volume"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let layout = pipeline.get_bind_group_layout(0);
        let buffer = |label, size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let mut levels = Vec::new();
        for (&spacing, (first_layer, blocks)) in profile.voxels.iter().zip(blocks) {
            let bytes = limits.max_storage_buffer_binding_size.min(32 * 1024 * 1024);
            let geometry_buffer = buffer("weather volume puff geometry", bytes);
            let job_buffer = buffer(
                "weather volume fill regions",
                size_of::<Fill>() as u64 * u64::from(part_count) * u64::from(key_count),
            );
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASS),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: job_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: geometry_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: profiles.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&profiles_view),
                    },
                ],
            });
            levels.push(Level {
                spacing,
                vertical: spacing,
                first_layer,
                blocks,
                origin: [0; 2],
                pending_origin: [0; 2],
                fills: Vec::with_capacity(part_count as usize * key_count as usize),
                geometry: Vec::new(),
                capacity: bytes as usize / size_of::<geometry::Word>(),
                job_buffer,
                geometry_buffer,
                bind,
                resident_header: 0,
            });
        }
        let part_words = if local_volumes {
            0
        } else {
            part_count as usize
        };
        let view_words = vec![[0; 4]; VIEW_FIXED_WORDS + part_words];
        let far_bytes = if local_volumes { 4 * 1024 * 1024 } else { 0 };
        // Page tables follow the far index, one u32 entry for each brick.
        let page_offset = size_of_val(view_words.as_slice()) as u64 + far_bytes;
        let page_bytes = 4 * sparse::Sparse::page_entries(&profile.coarse, depth);
        // Each pool slot's occupancy mask, two words, follows the page tables.
        let mask_offset = page_offset + page_bytes;
        let mask_bytes = pool.map_or(0, |pool| 8 * u64::from(pool.slots));
        let view_bytes = mask_offset + mask_bytes;
        if view_bytes > limits.max_storage_buffer_binding_size
            || view_bytes > limits.max_buffer_size
        {
            return Err(Error::DeviceLimit("far cloud density index"));
        }
        let far = (far_bytes != 0).then(|| {
            far::Far::new(
                usize::try_from(far_bytes / 16).expect("bounded far index"),
                2.0 * profile.voxels.iter().copied().fold(0.0, f64::max),
            )
        });
        let view_data = buffer("weather volume view", view_bytes);
        let sparse = match pool {
            Some(pool) => Some(sparse::Sparse::new(
                &sparse::Resources {
                    device,
                    module: &shader,
                    profiles: &profiles,
                    profiles_view: &profiles_view,
                    view: &view_data,
                    mask_offset,
                },
                profile.coarse.clone(),
                pool,
                bottom,
                depth,
                model,
                profile.parts,
                page_offset,
                [
                    profile.voxels.iter().copied().fold(0.0, f64::max),
                    f64::from(profile.size),
                ],
            )?),
            None => None,
        };
        Ok(Self {
            profile,
            atlas,
            model,
            field,
            types,
            bottom,
            schedule: Schedule::new(key_interval, part_count, local_volumes),
            pipeline,
            sparse,
            reader: HeapedReader::default(),
            binding_limit: limits.max_storage_buffer_binding_size,
            tick: 0,
            profiles,
            profiles_tex,
            profiles_view,
            far_profiles_tex,
            far_profiles_view,
            far_profiles_uploaded: false,
            use_textures: limits.max_sampled_textures_per_shader_stage >= 18,
            packed_extent,
            view_data,
            anchor: [0.0; 2],
            view_words,
            key_count,
            far,
            last_far_upload_bytes: 0,
            levels,
            shapes: CellShapes::default(),
            prepared: false,
        })
    }

    /// Retain history on resize and reset it after device or resource replacement.
    pub fn rebuild(&mut self, generation: u64, epoch: u64) {
        self.schedule.rebuild(generation, epoch);
    }

    /// Discard the keys at a cut or weather seek.
    pub fn invalidate(&mut self) {
        self.schedule.invalidate();
    }

    /// Upload a tentative set of fills for the committed endpoint.
    ///
    /// # Errors
    /// Returns a limit error when the air-frame address or puff lattice exceeds
    /// the admitted buffer or coordinate range.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "admitted coordinates and bounded shader data"
    )]
    pub fn upload(
        &mut self,
        queue: &wgpu::Queue,
        time: EffectTime,
        state: &State,
        camera: [f64; 2],
    ) -> Result<(), Error> {
        self.prepared = false;
        self.last_far_upload_bytes = 0;
        if !self.far_profiles_uploaded {
            let (atlas, extent) = far::profile_mip_atlas();
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.far_profiles_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &atlas,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(extent[0]),
                    rows_per_image: Some(extent[1]),
                },
                wgpu::Extent3d {
                    width: extent[0],
                    height: extent[1],
                    depth_or_array_layers: extent[2],
                },
            );
            self.far_profiles_uploaded = true;
        }
        let stamp = RowStamp {
            tick: time.tick,
            time: state.time(),
            parameters: state.parameters(),
            procedural_share: state.procedural_share(),
        };
        self.tick = time.tick;
        self.schedule.begin(time, stamp);
        let recording = self.schedule.recording();
        if let Some(far) = &mut self.far
            && let Some(Published::Shared(keys)) = recording
                .map(Recording::keys)
                .or_else(|| self.schedule.committed())
        {
            self.last_far_upload_bytes = far.upload(
                queue,
                &self.view_data,
                &self.field,
                self.model,
                *keys,
                state.to_air(camera),
            )?;
        }
        let Some(recording) = recording else {
            return Ok(());
        };
        let plumes = self.local_volumes();
        for level in &mut self.levels {
            let window = std::array::from_fn(|axis| {
                ((camera[axis] - state.travel()[axis]) / level.spacing).floor()
                    - f64::from(self.profile.size / 2)
            });
            if window
                .iter()
                .any(|axis| !axis.is_finite() || axis.abs() >= f64::from(i32::MAX / 2))
            {
                return Err(Error::Unsupported("weather volume voxel addressing"));
            }
            level.pending_origin = window.map(|axis| axis as i32);
            let moved = level.pending_origin != level.origin;
            level.fills.clear();
            level.geometry.truncate(level.resident_header);
            let mut sources = Vec::new();
            let shown = level.pending_origin;
            for (index, part) in self.atlas.parts.iter().enumerate() {
                let reset = recording.part_reset(index);
                let entering = moved
                    .then(|| {
                        entering_bounds(part, self.profile.size, level.origin, level.pending_origin)
                    })
                    .flatten();
                for slot in 0..self.key_count as usize {
                    // Reset seeds the same profile into both published slots.
                    if reset && slot == 1 {
                        continue;
                    }
                    let Some((stamp, full)) = recording.fill(index, slot) else {
                        continue;
                    };
                    let region = if full {
                        filled_whole(
                            &self.atlas.parts,
                            recording,
                            self.key_count,
                            stamp.tick,
                            self.profile.size,
                            shown,
                        )
                    } else {
                        entering
                    };
                    let Some((origin, size)) = region else {
                        continue;
                    };
                    let cached = sources.iter().find(|(tick, _)| *tick == stamp.tick);
                    let source = if let (true, Some((_, source))) = (full, cached) {
                        *source
                    } else {
                        let source = geometry::append(
                            &mut level.geometry,
                            level.capacity,
                            &self.field,
                            &mut self.shapes,
                            &geometry::Region {
                                pitch: self.model.pitch,
                                spacing: level.spacing,
                                size,
                                origin: origin.map(|axis| f64::from(axis) * level.spacing),
                                // Coarse voxels share bins no wider than the
                                // far index's, so a column walks few formations.
                                bin_width: (8.0 * level.spacing).min(4096.0).max(level.spacing),
                                sampled_centres: false,
                                height_origin: 0.0,
                                apron: 0.0,
                            },
                            stamp,
                        )?;
                        if full {
                            sources.push((stamp.tick, source));
                        }
                        source
                    };
                    let kind = resolve_type(&self.types, stamp.parameters.kind);
                    level.fills.push(Fill {
                        atlas: [part.atlas[0], part.atlas[1], part.extent[0], part.extent[1]],
                        part: [
                            part.origin[0],
                            part.origin[1],
                            level.first_layer + slot as u32 * level.blocks,
                            level.blocks,
                        ],
                        window: [
                            level.pending_origin[0],
                            level.pending_origin[1],
                            level.origin[0],
                            level.origin[1],
                        ],
                        grid: [
                            self.profile.size,
                            u32::from(full),
                            source.offset,
                            source.stride,
                        ],
                        metres: [
                            (level.pending_origin[0] - origin[0]) as f32,
                            (level.pending_origin[1] - origin[1]) as f32,
                            self.bottom as f32,
                            level.spacing as f32,
                        ],
                        puff: [
                            kind.base as f32,
                            self.model.puff_fade as f32,
                            source.bin_width,
                            level.vertical as f32,
                        ],
                        atlas_extent: [
                            self.atlas.extent[0],
                            self.atlas.extent[1],
                            u32::from(reset),
                            0,
                        ],
                    });
                }
            }
            if !level.fills.is_empty() {
                queue.write_buffer(&level.job_buffer, 0, bytemuck::cast_slice(&level.fills));
                let header = if plumes && level.resident_header == 0 {
                    // The profile bytes lead the first recording's words.
                    let words = far::profile_mip_words().len();
                    queue.write_buffer(
                        &level.geometry_buffer,
                        0,
                        bytemuck::cast_slice(&level.geometry[..words]),
                    );
                    level.resident_header = words;
                    words
                } else {
                    level.resident_header
                };
                queue.write_buffer(
                    &level.geometry_buffer,
                    (header * size_of::<geometry::Word>()) as u64,
                    bytemuck::cast_slice(&level.geometry[header..]),
                );
            }
        }
        if let Some(sparse) = &mut self.sparse {
            let air = std::array::from_fn(|axis| camera[axis] - state.travel()[axis]);
            sparse.upload(
                queue,
                &self.view_data,
                &self.field,
                &self.types,
                recording,
                air,
            )?;
        }
        self.prepared = true;
        Ok(())
    }

    /// Whether the recording has any voxel fills.
    pub fn runs(&self) -> bool {
        self.prepared
            && (self.levels.iter().any(|level| !level.fills.is_empty())
                || self.sparse.as_ref().is_some_and(sparse::Sparse::runs))
    }

    /// Packed column words dispatched and source bytes uploaded for the recording.
    pub fn fill_work(&self) -> (u64, u64) {
        if !self.runs() {
            return (0, 0);
        }
        let area: u64 = (0..2)
            .map(|axis| {
                u64::from(
                    (self.profile.size.div_ceil(self.profile.parts[axis]) + 2).div_ceil(8) * 8,
                )
            })
            .product();
        let sparse = self
            .sparse
            .as_ref()
            .map_or((0, 0), sparse::Sparse::fill_work);
        self.levels.iter().fold(sparse, |(words, bytes), level| {
            (
                words + area * u64::from(level.blocks) * level.fills.len() as u64,
                bytes
                    + ((level.geometry.len() - level.resident_header) * size_of::<geometry::Word>()
                        + level.fills.len() * size_of::<Fill>()) as u64,
            )
        })
    }

    /// Record the selected fills in the volume compute pass.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "both keys of the admitted part grid"
    )]
    pub fn encode(&self, pass: &mut wgpu::ComputePass<'_>) {
        if self.runs() {
            pass.set_pipeline(&self.pipeline);
            for level in &self.levels {
                if !level.fills.is_empty() {
                    pass.set_bind_group(0, &level.bind, &[]);
                    let [x, y] = std::array::from_fn(|i| {
                        (self.profile.size.div_ceil(self.profile.parts[i]) + 2).div_ceil(8)
                    });
                    let jobs = level.fills.len() as u32;
                    pass.dispatch_workgroups(x, y, jobs * level.blocks);
                }
            }
            if let Some(sparse) = &self.sparse {
                sparse.encode(pass);
            }
        }
    }

    /// Select how readers take heaped density outside the fine levels.
    pub fn set_reader(&mut self, reader: HeapedReader) {
        self.reader = reader;
    }

    pub(crate) fn has_coarse(&self) -> bool {
        self.sparse.is_some()
    }

    /// Whether readers walk the formation index outside the fine levels in
    /// the current recording.
    pub fn walks_formations(&self) -> bool {
        self.sparse.is_none()
            || match self.reader {
                HeapedReader::CoarseLevels => false,
                HeapedReader::FormationWalk => true,
                HeapedReader::Alternate(ticks) => (self.tick / ticks.max(1)) % 2 == 1,
            }
    }

    /// The reader selection the last uploaded view hands the shaders: 1 walks
    /// the formation index, 0 reads the coarse levels.
    pub(crate) fn reader_word(&self) -> u32 {
        self.view_words[VIEW_HEADER_WORDS + 1][3]
    }

    /// Populate the geometric and temporal parameters for a reader whose
    /// sample positions are relative to this air-frame origin.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "origin-relative shader parameters"
    )]
    pub fn upload_view(&mut self, queue: &wgpu::Queue, anchor: [f64; 2]) {
        self.anchor = anchor;
        self.view_words[0] = [
            self.profile.size,
            self.profile.parts[0],
            self.profile.parts[1],
            0,
        ];
        let keys = if self.prepared {
            self.schedule.recording().map(Recording::keys)
        } else {
            self.schedule.committed()
        };
        if let Some(keys) = keys {
            let coarse = self
                .sparse
                .as_ref()
                .map_or(0, |_| self.profile.coarse.len());
            self.view_words[0][3] = (self.levels.len() + coarse) as u32;
            if let Some(sparse) = &self.sparse {
                for index in 0..coarse {
                    let at = 1 + 3 * (self.levels.len() + index);
                    self.view_words[at..at + 3].copy_from_slice(&sparse.view(index, anchor));
                }
            }
            for (index, level) in self.levels.iter().enumerate() {
                let origin = if self.prepared {
                    level.pending_origin
                } else {
                    level.origin
                };
                self.view_words[1 + 3 * index] = [
                    (f64::from(origin[0]) * level.spacing - anchor[0]) as f32,
                    (f64::from(origin[1]) * level.spacing - anchor[1]) as f32,
                    level.spacing as f32,
                    self.bottom as f32,
                ]
                .map(f32::to_bits);
                self.view_words[3 + 3 * index] =
                    [level.vertical as f32, 0.0, (level.blocks * 4) as f32, 0.0].map(f32::to_bits);
                let wrap =
                    |value: i32| i64::from(value).rem_euclid(i64::from(self.profile.size)) as u32;
                self.view_words[2 + 3 * index] = [
                    wrap(origin[0]),
                    wrap(origin[1]),
                    level.first_layer,
                    level.blocks,
                ];
            }
            let pack = |keys: WeatherVolumeKeys| {
                let [older, newer] = keys.stamps.map(|stamp| {
                    resolve_type(&self.types, stamp.parameters.kind).extinction() as f32
                });
                let slots = keys.older_key + KEY_COUNT * keys.newer_key;
                [keys.weight, older, newer, slots as f32].map(f32::to_bits)
            };
            if self.local_volumes() {
                self.view_words[VIEW_HEADER_WORDS] = pack(keys.part(0));
            } else {
                for (index, words) in self.view_words[VIEW_FIXED_WORDS..].iter_mut().enumerate() {
                    *words = pack(keys.part(index));
                }
            }
        }
        if let Some(far) = &self.far {
            let newer = f64::from(f32::from_bits(self.view_words[VIEW_HEADER_WORDS][0]));
            self.view_words[VIEW_HEADER_WORDS + 1..VIEW_FIXED_WORDS].copy_from_slice(&far.header(
                anchor,
                &self.types,
                newer,
            ));
            self.view_words[VIEW_HEADER_WORDS + 1][3] = u32::from(self.walks_formations());
        }
        queue.write_buffer(&self.view_data, 0, bytemuck::cast_slice(&self.view_words));
    }

    pub(crate) fn local_volumes(&self) -> bool {
        self.far.is_some()
    }

    pub(crate) fn view_upload_bytes(&self) -> u64 {
        self.last_far_upload_bytes + size_of_val(self.view_words.as_slice()) as u64
    }

    /// Buffer containing keys, voxel geometry and weights for density readers.
    pub fn view_data(&self) -> &wgpu::Buffer {
        &self.view_data
    }

    /// WGSL density reader for a volume using the column recipe, reading
    /// `weather_profiles` as a storage buffer.
    pub fn read_shader() -> &'static str {
        static SOURCE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        // The column recipe binds its packed profiles as a storage buffer.
        SOURCE.get_or_init(|| key_shader(format!("{READ_SHADER}\n{READ_BUFFERS}"), false, false))
    }

    /// Publish the selected keys only after their encoder is submitted.
    pub fn submitted(&mut self) {
        if self.prepared {
            for level in &mut self.levels {
                level.origin = level.pending_origin;
            }
            self.prepared = false;
            if let Some(sparse) = &mut self.sparse {
                sparse.submitted();
            }
        }
        self.schedule.submitted();
    }

    pub(crate) fn use_textures(&self) -> bool {
        self.use_textures
    }

    pub(crate) fn read_layout(
        profiles: u32,
        data: u32,
        far_profiles: u32,
        use_textures: bool,
    ) -> Vec<wgpu::BindGroupLayoutEntry> {
        let compute = wgpu::ShaderStages::COMPUTE;
        if use_textures {
            vec![
                thrum_render::binding::texture(
                    profiles,
                    compute,
                    wgpu::TextureSampleType::Float { filterable: true },
                    wgpu::TextureViewDimension::D3,
                ),
                thrum_render::binding::storage(data, compute, true, 0),
                thrum_render::binding::texture(
                    far_profiles,
                    compute,
                    wgpu::TextureSampleType::Float { filterable: true },
                    wgpu::TextureViewDimension::D3,
                ),
            ]
        } else {
            vec![
                thrum_render::binding::storage(profiles, compute, true, 0),
                thrum_render::binding::storage(data, compute, true, 0),
            ]
        }
    }

    pub(crate) fn read_entries(
        &self,
        profiles: u32,
        data: u32,
        far_profiles: u32,
    ) -> Vec<wgpu::BindGroupEntry<'_>> {
        if self.use_textures {
            vec![
                wgpu::BindGroupEntry {
                    binding: profiles,
                    resource: wgpu::BindingResource::TextureView(&self.profiles_view),
                },
                wgpu::BindGroupEntry {
                    binding: data,
                    resource: self.view_data.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: far_profiles,
                    resource: wgpu::BindingResource::TextureView(&self.far_profiles_view),
                },
            ]
        } else {
            vec![
                wgpu::BindGroupEntry {
                    binding: profiles,
                    resource: self.profiles.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: data,
                    resource: self.view_data.as_entire_binding(),
                },
            ]
        }
    }

    pub(crate) fn profiles_tex(&self) -> &wgpu::Texture {
        &self.profiles_tex
    }

    pub(crate) fn far_profiles_tex(&self) -> &wgpu::Texture {
        &self.far_profiles_tex
    }

    pub(crate) fn fill_buffers(&self) -> impl Iterator<Item = &wgpu::Buffer> {
        self.levels
            .iter()
            .flat_map(|level| [&level.job_buffer, &level.geometry_buffer])
            .chain(self.sparse.iter().flat_map(sparse::Sparse::buffers))
    }

    /// The levels the local light cache follows in this recording: each fine
    /// level's column count, height count and window origin in columns, then
    /// the coarse levels' resident bricks.
    pub(crate) fn light_levels(&self) -> (Vec<FineLight>, Option<LightBricks<'_>>) {
        let fine = self
            .levels
            .iter()
            .map(|level| FineLight {
                size: self.profile.size,
                heights: level.blocks * 4,
                origin: if self.prepared {
                    level.pending_origin
                } else {
                    level.origin
                },
            })
            .collect();
        (fine, self.sparse.as_ref().map(sparse::Sparse::light_bricks))
    }

    /// Residency, slots, fills and pool bytes of the sparse coarse levels.
    pub fn coarse_record(&self) -> Option<CoarseRecord> {
        let largest_binding = [&self.profiles, &self.view_data]
            .into_iter()
            .chain(self.fill_buffers())
            .map(wgpu::Buffer::size)
            .max()
            .unwrap_or(0);
        self.sparse.as_ref().map(|sparse| CoarseRecord {
            largest_binding,
            binding_limit: self.binding_limit,
            ..sparse.record(self.use_textures)
        })
    }

    pub(crate) fn resource_bytes(&self) -> [(String, u64); 3] {
        [
            (PASS.into(), self.profiles.size()),
            (
                "cloud weather volume fill inputs".into(),
                self.fill_buffers().map(wgpu::Buffer::size).sum(),
            ),
            ("cloud weather volume view".into(), self.view_data.size()),
        ]
    }

    /// Packed weather-volume words, with four vertically adjacent profiles per word.
    pub fn profiles(&self) -> &wgpu::Buffer {
        &self.profiles
    }

    /// Width, depth and total packed layers of the weather-volume atlas.
    pub fn packed_extent(&self) -> [u32; 3] {
        self.packed_extent
    }

    /// Readback dimensions of a keeper's atlas region, including its apron.
    pub fn part_extent(&self, level: usize, keeper: usize) -> Option<[u32; 3]> {
        let part = self.atlas.parts.get(keeper)?;
        let level = self.levels.get(level)?;
        Some([part.extent[0], level.blocks * 4, part.extent[1]])
    }

    /// Locate an interior or apron voxel in the submitted volume.
    pub fn voxel(
        &self,
        level: usize,
        keeper: usize,
        key: u32,
        [x, y, z]: [u32; 3],
    ) -> Option<WeatherVolumeVoxel> {
        let [width, height, depth] = self.part_extent(level, keeper)?;
        if key >= self.key_count || x >= width || y >= height || z >= depth {
            return None;
        }
        let part = &self.atlas.parts[keeper];
        let level = &self.levels[level];
        let centre = |axis: usize, slot: u32, extent: u32| {
            let local = i64::from(slot) - 1;
            let interior = local.clamp(0, i64::from(extent) - 3);
            let origin = i64::from(level.origin[axis]);
            let offset = i64::from(part.origin[axis]) + interior - origin;
            let world = origin + offset.rem_euclid(i64::from(self.profile.size)) + local - interior;
            (world as f64 + 0.5) * level.spacing
        };
        Some(WeatherVolumeVoxel {
            texel: [
                part.atlas[0] + x,
                part.atlas[1] + z,
                level.first_layer + key * level.blocks + y / 4,
            ],
            lane: y % 4,
            centre: [
                centre(0, x, width),
                self.bottom + (f64::from(y) + 0.5) * level.vertical,
                centre(1, z, depth),
            ],
        })
    }

    /// Number of ticks omitted by bounded advances of submitted frames.
    pub fn dropped_ticks(&self) -> u64 {
        self.schedule.dropped_ticks()
    }

    /// Most recently submitted shown tick and keys shared by all parts, when present.
    pub fn published_keys(&self) -> Option<(u64, WeatherVolumeKeys)> {
        let published @ Published::Shared(_) = self.schedule.committed()? else {
            return None;
        };
        Some((published.shown(), published.part(0)))
    }

    /// Most recently submitted shown tick and keys for each part.
    pub fn keys(&self) -> Option<(u64, Vec<WeatherVolumeKeys>)> {
        let published = self.schedule.committed()?;
        let parts = (0..self.atlas.parts.len())
            .map(|index| published.part(index))
            .collect();
        Some((published.shown(), parts))
    }
}

// Reproduce the fill shader's wrapped interior and apron addressing on one axis: the column of
// the level that each local column of the part holds.
fn columns_of(
    part: &atlas::Part,
    size: u32,
    axis: usize,
) -> impl Iterator<Item = impl Fn(i32) -> i32> {
    let size = i32::try_from(size).expect("admitted volume size");
    let first = i32::try_from(part.origin[axis]).expect("part origin");
    let last = i32::try_from(part.extent[axis]).expect("part extent") - 3;
    (-1..=last + 1).map(move |local| {
        let interior = local.clamp(0, last);
        move |base: i32| base + (first + interior - base).rem_euclid(size) + local - interior
    })
}

/// The region of a moment that is filled whole, in window columns. The parts that take the moment
/// share their cells from it, and no part reads the rest of the window.
fn filled_whole(
    parts: &[atlas::Part],
    recording: Recording<'_>,
    keys: u32,
    tick: u64,
    size: u32,
    shown: [i32; 2],
) -> Option<([i32; 2], [u32; 2])> {
    let whole = |index| {
        let mut fills = (0..keys as usize).filter_map(|slot| recording.fill(index, slot));
        fills.any(|(stamp, full)| full && stamp.tick == tick)
    };
    let parts = parts.iter().enumerate();
    parts
        .filter(|&(index, _)| whole(index))
        .map(|(_, part)| part_columns(part, size, shown))
        .reduce(|a, b| {
            std::array::from_fn(|axis| [a[axis][0].min(b[axis][0]), a[axis][1].max(b[axis][1])])
        })
        .map(region_of)
}

/// First and last column that a part and its apron hold, along each axis.
fn part_columns(part: &atlas::Part, size: u32, window: [i32; 2]) -> [[i32; 2]; 2] {
    std::array::from_fn(|axis| {
        columns_of(part, size, axis).fold([i32::MAX, i32::MIN], |[lo, hi], column| {
            let column = column(window[axis]);
            [lo.min(column), hi.max(column)]
        })
    })
}

fn region_of(bounds: [[i32; 2]; 2]) -> ([i32; 2], [u32; 2]) {
    (
        bounds.map(|[lo, _]| lo),
        bounds.map(|[lo, hi]| u32::try_from(hi - lo + 1).expect("nonempty volume region")),
    )
}

// A column enters if either axis changes. Keep the bounding rectangle
// of that union for this keeper, avoiding staging the entire level per key.
fn entering_bounds(
    part: &atlas::Part,
    size: u32,
    previous: [i32; 2],
    window: [i32; 2],
) -> Option<([i32; 2], [u32; 2])> {
    let occupied = part_columns(part, size, window);
    let changed: [[i32; 2]; 2] = std::array::from_fn(|axis| {
        columns_of(part, size, axis).fold([i32::MAX, i32::MIN], |[lo, hi], column| {
            let shown = column(window[axis]);
            if shown == column(previous[axis]) {
                [lo, hi]
            } else {
                [lo.min(shown), hi.max(shown)]
            }
        })
    });
    let used = changed.map(|[lo, hi]| lo <= hi);
    if !used[0] && !used[1] {
        return None;
    }
    Some(region_of(std::array::from_fn(|axis| {
        if used[1 - axis] {
            occupied[axis]
        } else {
            changed[axis]
        }
    })))
}
