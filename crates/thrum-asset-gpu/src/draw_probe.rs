//! Compile-time opt-in draw qualification controls. Ordinary builds omit this module.

mod error;
pub use error::DrawProbeError;
#[cfg(test)]
mod tests;

/// A deliberate defect in the mesh-stage Sun caster.
#[derive(Clone, Copy, Debug)]
pub enum ShadowFault {
    /// Rasterize only front faces.
    CullBackFaces,
    /// Substitute the terrain's identity model for every placement model.
    IdentityPlacement,
}

/// Logical byte sizes of cooked draw resources outside the mesh product buffers.
#[derive(Clone, Copy, Debug, Default)]
pub struct DrawResidency {
    /// Per-placement transform and history buffers.
    pub instances: u64,
    /// Per-placement material buffers.
    pub materials: u64,
    /// Indexed argument buffers, including those for prepared secondary views.
    pub indirect_arguments: u64,
    /// Per-placement cull uniforms and secondary view records.
    pub cull_uniforms: u64,
    /// Visible count buffer and its readback destination.
    pub visibility: u64,
    /// Bound volume uniform, if present.
    pub volume_uniform: u64,
    /// Logical mip bytes of the distinct textures the submitted generation binds: material
    /// defaults, rigid, foliage and skinned colours and details, foliage wind masks, crown colour
    /// and data atlases, the volume and entity row colours. A texture bound in several roles,
    /// views or batches counts once. Excludes unbound leases, heap overhead, upload alignment,
    /// staging and other generations. Published with the drawn generation, including a restored
    /// one; a discarded or failed edit leaves it unchanged.
    pub sampled_textures: u64,
}

/// Unpadded bytes of every mip level of a sampled colour texture: each level's extent rounded up
/// to whole format blocks, times its array layers, or its own shrinking depth for a volume.
pub(crate) fn mip_chain_bytes(
    format: wgpu::TextureFormat,
    size: wgpu::Extent3d,
    dimension: wgpu::TextureDimension,
    mip_levels: u32,
) -> u64 {
    let (block_width, block_height) = format.block_dimensions();
    let block_bytes = u64::from(
        format
            .block_copy_size(None)
            .expect("sampled colour texture"),
    );
    (0..mip_levels)
        .map(|level| {
            let extent = size.mip_level_size(level, dimension);
            u64::from(extent.width.div_ceil(block_width))
                * u64::from(extent.height.div_ceil(block_height))
                * u64::from(extent.depth_or_array_layers)
                * block_bytes
        })
        .sum()
}

pub(crate) fn texture_bytes(texture: &wgpu::Texture) -> u64 {
    mip_chain_bytes(
        texture.format(),
        texture.size(),
        texture.dimension(),
        texture.mip_level_count(),
    )
}

/// Sum each distinct underlying texture once, however many roles, views or batches bind it.
/// Equal-sized distinct identities each cost their full size. Linear in bindings plus the
/// distinct textures' mip levels.
pub(crate) fn distinct_bytes<K: std::hash::Hash + Eq>(
    bindings: impl IntoIterator<Item = K>,
    bytes: impl Fn(&K) -> u64,
) -> u64 {
    let mut counted = std::collections::HashSet::new();
    bindings
        .into_iter()
        .filter_map(|binding| {
            if counted.contains(&binding) {
                return None;
            }
            let size = bytes(&binding);
            counted.insert(binding);
            Some(size)
        })
        .sum()
}

/// Probe-only command selection, supplied explicitly before attaching the contribution.
#[derive(Clone, Debug)]
pub enum Probe {
    /// Independently derived indexed arguments, one list per placement.
    Reference(Vec<Vec<[u32; 5]>>),
    /// Omit one placed mesh in the forward pass of the real direct encoder.
    Omit(usize),
}

impl Probe {
    pub(crate) fn validate(&self, placements: usize) -> Result<(), DrawProbeError> {
        match self {
            Self::Reference(commands) => {
                if commands.len() != placements {
                    return Err(DrawProbeError::PlacementCoverage);
                }
                for placement in commands {
                    let mut next = 0;
                    for &[count, instances, first, base, instance] in placement {
                        if count == 0
                            || instances != 1
                            || first != next
                            || base != 0
                            || instance != 0
                        {
                            return Err(DrawProbeError::InvalidCommands);
                        }
                        next = next
                            .checked_add(count)
                            .ok_or(DrawProbeError::RangeOverflow)?;
                    }
                    if next == 0 {
                        return Err(DrawProbeError::InvalidCommands);
                    }
                }
                Ok(())
            }
            Self::Omit(index) if *index < placements => Ok(()),
            Self::Omit(_) => Err(DrawProbeError::PlacementOutOfRange),
        }
    }

    pub(crate) fn bind(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        placement: usize,
        resident_count: u32,
    ) -> Option<Bound> {
        match self {
            Self::Omit(index) => (*index == placement).then_some(Bound::Omit),
            Self::Reference(all) => {
                let commands = &all[placement];
                let count: u32 = commands.iter().map(|args| args[0]).sum();
                assert_eq!(
                    count, resident_count,
                    "independently derived reference coverage differs from resident index range"
                );
                let bytes = bytemuck::cast_slice(commands);
                let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("opt-in cooked full-range reference"),
                    size: bytes.len() as u64,
                    usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                queue.write_buffer(&buffer, 0, bytes);
                Some(Bound::Reference(
                    buffer,
                    u32::try_from(commands.len()).expect("validated cooked meshlet count fits u32"),
                    commands.clone(),
                ))
            }
        }
    }
}

pub(crate) enum Bound {
    Reference(wgpu::Buffer, u32, Vec<[u32; 5]>),
    Omit,
}

impl Bound {
    pub(crate) fn indirect_buffer(&self) -> Option<&wgpu::Buffer> {
        match self {
            Self::Reference(buffer, _, _) => Some(buffer),
            Self::Omit => None,
        }
    }

    pub(crate) fn description(&self) -> String {
        match self {
            Self::Omit => "omitted forward placement".into(),
            Self::Reference(_, _, commands) => {
                format!("draw_indexed_indirect arguments {commands:?}")
            }
        }
    }

    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let Self::Reference(buffer, count, _) = self {
            for index in 0..*count {
                pass.draw_indexed_indirect(buffer, u64::from(index) * 20);
            }
        }
    }
}

/// Derive complete reference coverage directly from validated cooked products.
/// Placement order is supplied independently by the probe's scene record.
/// # Errors
/// Refuses missing products, invalid mesh references or incomplete triangle coverage.
#[cfg(not(target_arch = "wasm32"))]
pub fn reference_commands(
    store: &std::path::Path,
    meshes: &[String],
    partitioned: bool,
) -> Result<Vec<Vec<[u32; 5]>>, DrawProbeError> {
    use thrum_asset::{AssetStore, MeshProduct, Profile};
    let store = AssetStore::new(store);
    let head = store.read_head()?.ok_or(DrawProbeError::MissingHead)?;
    let manifest = store.load_manifest(&head)?;
    meshes
        .iter()
        .map(|name| {
            let entry = manifest
                .resolve(name, &[Profile::Portable])
                .ok_or_else(|| DrawProbeError::MissingMesh(name.clone()))?;
            let mesh = MeshProduct::open(store.map(&entry.product)?)?;
            mesh.validate_references()?;
            let mut first: u32 = 0;
            let mut commands = Vec::new();
            for meshlet in mesh.meshlets() {
                let count = meshlet
                    .triangle_count
                    .checked_mul(3)
                    .ok_or(DrawProbeError::RangeOverflow)?;
                commands.push([count, 1, first, 0, 0]);
                first = first
                    .checked_add(count)
                    .ok_or(DrawProbeError::RangeOverflow)?;
            }
            if first != mesh.meta().index_count
                || usize::try_from(first).map_err(|_| DrawProbeError::RangeOverflow)?
                    != mesh.indices().len()
            {
                return Err(DrawProbeError::IncompleteCoverage(name.clone()));
            }
            if partitioned {
                Ok(commands)
            } else {
                Ok(vec![[first, 1, 0, 0, 0]])
            }
        })
        .collect()
}
