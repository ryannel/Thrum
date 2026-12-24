//! The ground's shape for rays of light.
//!
//! One mesh over the whole land, coarser than what is drawn near by: rays carry soft light and
//! reflections, and start clear of the surface.
use std::sync::{Arc, mpsc};

use thrum_land::Land;
use thrum_render::contribution::{RAY_MASK_OPAQUE, RayInstances};

use crate::{feed::SoilLook, gpu::Kit, pages::float};

/// Squares along a side of the mesh, at most.
const SQUARES: i32 = 512;

struct Mesh {
    places: Vec<[f32; 3]>,
    corners: Vec<u32>,
}

enum Stage {
    /// Nothing yet.
    New,
    /// A thread makes the mesh.
    Making(mpsc::Receiver<Mesh>),
    /// Built, or being built in the frame that is recorded.
    Built(wgpu::Blas),
}

pub(crate) struct Rays {
    stage: Stage,
    bytes: u64,
}

fn mesh(land: &Land) -> Mesh {
    let [wide, deep] = land.cells();
    let stride = (wide.max(deep) + SQUARES - 1) / SQUARES;
    let along =
        |cells: i32| (0..=(cells + stride - 1) / stride).map(move |at| (at * stride).min(cells));
    let places: Vec<_> = along(deep)
        .flat_map(|z| along(wide).map(move |x| [x, z]))
        .map(|[x, z]| {
            let [across, down] = land.place([x, z]).map(float);
            [across, float(land.height(x, z)), down]
        })
        .collect();
    let row = u32::try_from(along(wide).count()).unwrap_or(1);
    let rows = u32::try_from(along(deep).count()).unwrap_or(1);
    let corners = (0..rows - 1)
        .flat_map(|z| (0..row - 1).map(move |x| z * row + x))
        .flat_map(|north| {
            let south = north + row;
            [north, south, south + 1, north, south + 1, north + 1]
        })
        .collect();
    Mesh { places, corners }
}

impl Rays {
    pub(crate) const fn new() -> Self {
        Self {
            stage: Stage::New,
            bytes: 0,
        }
    }

    pub(crate) const fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Bring the mesh on by a step, waiting for it where a still needs it.
    pub(crate) fn build(
        &mut self,
        kit: &Kit,
        land: &Arc<Land>,
        encoder: &mut wgpu::CommandEncoder,
        patient: bool,
    ) {
        if matches!(self.stage, Stage::New) {
            let (send, made) = mpsc::channel();
            let land = Arc::clone(land);
            let spawned = std::thread::Builder::new()
                .name("thrum ground rays".into())
                .spawn(move || {
                    // Nobody waits for it when the scene has gone.
                    let _sent = send.send(mesh(&land));
                });
            if spawned.is_ok() {
                self.stage = Stage::Making(made);
            }
        }
        let Stage::Making(made) = &self.stage else {
            return;
        };
        let mesh = if patient {
            made.recv().ok()
        } else {
            made.try_recv().ok()
        };
        if let Some(mesh) = mesh {
            self.stage = Stage::Built(self.structure(kit, encoder, &mesh));
        }
    }

    fn structure(
        &mut self,
        kit: &Kit,
        encoder: &mut wgpu::CommandEncoder,
        mesh: &Mesh,
    ) -> wgpu::Blas {
        let count = |len: usize| u32::try_from(len).unwrap_or(0);
        let size = wgpu::BlasTriangleGeometrySizeDescriptor {
            vertex_format: wgpu::VertexFormat::Float32x3,
            vertex_count: count(mesh.places.len()),
            index_format: Some(wgpu::IndexFormat::Uint32),
            index_count: Some(count(mesh.corners.len())),
            flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
        };
        let buffer = |label, bytes: &[u8]| {
            let buffer = kit.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes.len() as u64,
                usage: wgpu::BufferUsages::BLAS_INPUT | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            kit.queue.write_buffer(&buffer, 0, bytes);
            buffer
        };
        let places = buffer("ground ray places", bytemuck::cast_slice(&mesh.places));
        let corners = buffer("ground ray corners", bytemuck::cast_slice(&mesh.corners));
        // Metal keeps the structure and not what it was built from.
        self.bytes = places.size() + corners.size();
        let blas = kit.device.create_blas(
            &wgpu::CreateBlasDescriptor {
                label: Some("ground for rays"),
                flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
                update_mode: wgpu::AccelerationStructureUpdateMode::Build,
            },
            wgpu::BlasGeometrySizeDescriptors::Triangles {
                descriptors: vec![size.clone()],
            },
        );
        encoder.build_acceleration_structures(
            [&wgpu::BlasBuildEntry {
                blas: &blas,
                geometry: wgpu::BlasGeometries::TriangleGeometries(vec![
                    wgpu::BlasTriangleGeometry {
                        size: &size,
                        vertex_buffer: &places,
                        first_vertex: 0,
                        vertex_stride: 12,
                        index_buffer: Some(&corners),
                        first_index: Some(0),
                        transform_buffer: None,
                        transform_buffer_offset: None,
                    },
                ]),
            }],
            [],
        );
        blas
    }

    pub(crate) fn offer(&self, instances: &mut RayInstances<'_>, soils: &[SoilLook]) {
        let Stage::Built(mesh) = &self.stage else {
            return;
        };
        let still = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let colour = soils.first().map(|soil| soil.far_colour);
        instances.offer_reflected(mesh, still, RAY_MASK_OPAQUE, colour, None);
    }
}
