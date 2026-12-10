//! Bind-group layout entries for the standard binding kinds, so a layout is written as a list of calls rather than
//! of `wgpu::BindGroupLayoutEntry` literals.
//!
//! Each constructor gives an entry with no count. A buffer entry here has no dynamic offset, and a sampled texture
//! is not multisampled; an entry that needs a count, a dynamic offset or multisampling is written as a literal.
//! A minimum binding size of 0 means none, as `wgpu::BufferSize::new` reads it.

/// A uniform buffer at `binding`, at least `min_size` bytes (0 for no minimum).
pub const fn uniform(
    binding: u32,
    visibility: wgpu::ShaderStages,
    min_size: u64,
) -> wgpu::BindGroupLayoutEntry {
    buffer(
        binding,
        visibility,
        wgpu::BufferBindingType::Uniform,
        min_size,
    )
}

/// A storage buffer at `binding`, read-only or read-write, at least `min_size` bytes (0 for no minimum).
pub const fn storage(
    binding: u32,
    visibility: wgpu::ShaderStages,
    read_only: bool,
    min_size: u64,
) -> wgpu::BindGroupLayoutEntry {
    buffer(
        binding,
        visibility,
        wgpu::BufferBindingType::Storage { read_only },
        min_size,
    )
}

/// A buffer of either kind at `binding`, for a layout that picks the kind at run time; at least `min_size` bytes
/// (0 for no minimum).
pub const fn buffer(
    binding: u32,
    visibility: wgpu::ShaderStages,
    ty: wgpu::BufferBindingType,
    min_size: u64,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: wgpu::BufferSize::new(min_size),
        },
        count: None,
    }
}

/// A single-sampled texture at `binding`, read through `sample_type` with views of `view_dimension`.
pub const fn texture(
    binding: u32,
    visibility: wgpu::ShaderStages,
    sample_type: wgpu::TextureSampleType,
    view_dimension: wgpu::TextureViewDimension,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension,
            multisampled: false,
        },
        count: None,
    }
}

/// A sampler of kind `ty` at `binding`.
pub const fn sampler(
    binding: u32,
    visibility: wgpu::ShaderStages,
    ty: wgpu::SamplerBindingType,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Sampler(ty),
        count: None,
    }
}

/// A storage texture at `binding` of `format`, with views of `view_dimension`, accessed as `access`.
pub const fn storage_texture(
    binding: u32,
    visibility: wgpu::ShaderStages,
    access: wgpu::StorageTextureAccess,
    format: wgpu::TextureFormat,
    view_dimension: wgpu::TextureViewDimension,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::StorageTexture {
            access,
            format,
            view_dimension,
        },
        count: None,
    }
}

/// A ray-tracing acceleration structure at `binding`, without vertex return.
pub const fn acceleration_structure(
    binding: u32,
    visibility: wgpu::ShaderStages,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::AccelerationStructure {
            vertex_return: false,
        },
        count: None,
    }
}

/// The bindings one shader stage sees across a pipeline's bind groups, counted as WebGPU's
/// per-stage limits count them: an entry counts in every stage its visibility names, and an
/// array entry counts once per element.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StageBindings {
    /// Sampled textures, depth textures included.
    pub sampled_textures: u32,
    /// Samplers of every kind.
    pub samplers: u32,
    /// Storage buffers, read-only or read-write.
    pub storage_buffers: u32,
    /// Storage textures.
    pub storage_textures: u32,
    /// Uniform buffers, with or without a dynamic offset.
    pub uniform_buffers: u32,
}

impl StageBindings {
    /// Count what `stage` sees in `groups`, the layout entries of each bind group.
    pub fn count<'a>(
        groups: impl IntoIterator<Item = &'a [wgpu::BindGroupLayoutEntry]>,
        stage: wgpu::ShaderStages,
    ) -> Self {
        let mut counts = Self::default();
        for entry in groups.into_iter().flatten() {
            if !entry.visibility.intersects(stage) {
                continue;
            }
            let elements = entry.count.map_or(1, std::num::NonZeroU32::get);
            let slot = match entry.ty {
                wgpu::BindingType::Texture { .. } => &mut counts.sampled_textures,
                wgpu::BindingType::Sampler(_) => &mut counts.samplers,
                wgpu::BindingType::StorageTexture { .. } => &mut counts.storage_textures,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    ..
                } => &mut counts.uniform_buffers,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { .. },
                    ..
                } => &mut counts.storage_buffers,
                _ => continue,
            };
            *slot += elements;
        }
        counts
    }

    /// Whether these counts are within `limits`' per-stage maximums.
    #[must_use]
    pub fn fits(&self, limits: &wgpu::Limits) -> bool {
        self.sampled_textures <= limits.max_sampled_textures_per_shader_stage
            && self.samplers <= limits.max_samplers_per_shader_stage
            && self.storage_buffers <= limits.max_storage_buffers_per_shader_stage
            && self.storage_textures <= limits.max_storage_textures_per_shader_stage
            && self.uniform_buffers <= limits.max_uniform_buffers_per_shader_stage
    }

    /// Whether a pipeline layout of `groups` fits `limits` in its vertex, fragment and compute stages.
    #[must_use]
    pub fn fit_every_stage(
        groups: &[&[wgpu::BindGroupLayoutEntry]],
        limits: &wgpu::Limits,
    ) -> bool {
        [
            wgpu::ShaderStages::VERTEX,
            wgpu::ShaderStages::FRAGMENT,
            wgpu::ShaderStages::COMPUTE,
        ]
        .into_iter()
        .all(|stage| Self::count(groups.iter().copied(), stage).fits(limits))
    }
}

#[cfg(test)]
mod tests;

/// Entries of forward scene group 2. A contribution can extend this material group without
/// replacing the shared view, light or instance groups.
#[must_use]
pub fn scene_material_entries() -> [wgpu::BindGroupLayoutEntry; 6] {
    let member = |slot| {
        texture(
            slot,
            wgpu::ShaderStages::FRAGMENT,
            wgpu::TextureSampleType::Float { filterable: true },
            wgpu::TextureViewDimension::D2Array,
        )
    };
    [
        storage(
            0,
            wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::COMPUTE,
            true,
            crate::abi::MATERIAL_BYTES as u64,
        ),
        member(1),
        member(2),
        member(3),
        member(4),
        sampler(
            5,
            wgpu::ShaderStages::FRAGMENT,
            wgpu::SamplerBindingType::Filtering,
        ),
    ]
}
