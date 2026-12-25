//! What a scene's rays meet of one resident cooked mesh.

use thrum_asset::AssetError;
use thrum_render::contribution::{RayInstances, RayNormals, RayShape, SceneSurface};

/// What the prepared scene's rays need of a mesh.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum RayDemand {
    #[default]
    Nothing,
    /// A structure for the device's hardware, and with `hits` what light at a hit needs.
    Structure { hits: bool },
    /// A shape for a shader, which always asks for light at a hit.
    Shape,
}

impl RayDemand {
    pub(crate) fn of(surface: &SceneSurface<'_>) -> Self {
        if surface.ray_demand {
            Self::Structure {
                hits: surface.ray_hit_radiance_demand,
            }
        } else if surface.ray_shape_demand {
            Self::Shape
        } else {
            Self::Nothing
        }
    }

    /// Whether a ray that meets a mesh asks for its colour.
    pub(crate) fn colours(self) -> bool {
        matches!(self, Self::Structure { hits: true } | Self::Shape)
    }

    /// Whether meshes prepared for this demand also serve `other`.
    pub(crate) fn serves(self, other: Self) -> bool {
        match other {
            Self::Nothing => true,
            Self::Structure { hits: false } => matches!(self, Self::Structure { .. }),
            _ => self == other,
        }
    }
}

#[derive(Clone)]
pub(crate) enum RayMesh {
    Structure(RayStructure),
    Shape(RayShape),
}

/// The hardware's structure of a mesh, built from its draw streams.
#[derive(Clone)]
pub(crate) struct RayStructure {
    blas: wgpu::Blas,
    normals: Option<RayNormals>,
    size: wgpu::BlasTriangleGeometrySizeDescriptor,
}

impl RayMesh {
    pub(crate) fn new(
        device: &wgpu::Device,
        positions: &[[f32; 3]],
        indices: &[u32],
        demand: RayDemand,
    ) -> Result<Option<Self>, AssetError> {
        if indices.is_empty() {
            return Ok(None);
        }
        Ok(match demand {
            RayDemand::Nothing => None,
            RayDemand::Structure { hits } => {
                let structure = RayStructure::new(device, positions, indices, hits)?;
                Some(Self::Structure(structure))
            }
            RayDemand::Shape => Some(Self::Shape(RayShape::from_triangles(positions, indices))),
        })
    }

    /// The structure whose build has to be recorded once the mesh is uploaded.
    pub(crate) fn structure(&self) -> Option<&RayStructure> {
        match self {
            Self::Structure(structure) => Some(structure),
            Self::Shape(_) => None,
        }
    }

    /// Offer one placement of the mesh, with the mean colour of what it wears. Its transforms are where it
    /// stands and where it stood in the last picture.
    pub(crate) fn offer(
        &self,
        instances: &mut RayInstances<'_>,
        transforms: [[f32; 12]; 2],
        mask: u8,
        colour: [f32; 3],
    ) {
        match self {
            Self::Structure(RayStructure { blas, normals, .. }) => {
                instances.offer_reflected(blas, transforms, mask, Some(colour), normals.as_ref());
            }
            Self::Shape(shape) => instances.offer_shape(shape, transforms, mask, Some(colour)),
        }
    }
}

impl RayStructure {
    fn new(
        device: &wgpu::Device,
        positions: &[[f32; 3]],
        indices: &[u32],
        want_normals: bool,
    ) -> Result<Self, AssetError> {
        let index_count = u32::try_from(indices.len())
            .map_err(|_| AssetError::Malformed("too many ray mesh indices"))?;
        let vertex_count = u32::try_from(positions.len())
            .map_err(|_| AssetError::Malformed("too many ray mesh vertices"))?;
        if index_count / 3 > device.limits().max_blas_primitive_count {
            return Err(AssetError::Malformed(
                "ray mesh exceeds the device triangle limit",
            ));
        }
        let size = wgpu::BlasTriangleGeometrySizeDescriptor {
            vertex_format: wgpu::VertexFormat::Float32x3,
            vertex_count,
            index_format: Some(wgpu::IndexFormat::Uint32),
            index_count: Some(index_count),
            flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
        };
        let blas = device.create_blas(
            &wgpu::CreateBlasDescriptor {
                label: Some("cooked mesh ray structure"),
                flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
                update_mode: wgpu::AccelerationStructureUpdateMode::Build,
            },
            wgpu::BlasGeometrySizeDescriptors::Triangles {
                descriptors: vec![size.clone()],
            },
        );
        let normals = want_normals.then(|| RayNormals::from_triangles(positions, indices));
        Ok(Self {
            blas,
            normals,
            size,
        })
    }

    pub(crate) fn build<'a>(&'a self, mesh: &'a crate::load::GpuMesh) -> wgpu::BlasBuildEntry<'a> {
        wgpu::BlasBuildEntry {
            blas: &self.blas,
            geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
                size: &self.size,
                vertex_buffer: &mesh.positions,
                first_vertex: 0,
                vertex_stride: 12,
                index_buffer: Some(&mesh.indices),
                first_index: Some(0),
                transform_buffer: None,
                transform_buffer_offset: None,
            }]),
        }
    }
}
