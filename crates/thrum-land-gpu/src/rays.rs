//! The ground's shape for rays of light.
//!
//! One mesh over the whole land, coarser than what is drawn near by: rays carry soft light and
//! reflections, and start clear of the surface. The device's hardware builds a structure of it, and
//! where a shader traces the rays the processor makes the shader's tree.
use std::sync::{Arc, mpsc};

use thrum_land::Land;
use thrum_render::contribution::{RAY_MASK_OPAQUE, RayInstances, RayShape, SceneSurface};

use crate::{feed::SoilLook, gpu::Kit, pages::float};

/// What traces the scene's rays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tracer {
    Hardware,
    Shader,
}

impl Tracer {
    pub(crate) fn of(surface: &SceneSurface<'_>) -> Option<Self> {
        if surface.ray_demand {
            Some(Self::Hardware)
        } else {
            surface.ray_shape_demand.then_some(Self::Shader)
        }
    }

    /// Squares along a side of the mesh, at most. A page of the web has one thread, which makes the
    /// shader's tree between two pictures.
    const fn squares(self) -> i32 {
        match self {
            Self::Hardware => 512,
            Self::Shader => 256,
        }
    }
}

struct Mesh {
    places: Vec<[f32; 3]>,
    corners: Vec<u32>,
}

/// What can be made of the ground beside the picture.
enum Made {
    /// The hardware's structure is still to be built of it.
    Mesh(Mesh),
    Shape(RayShape),
}

/// What is offered to the scene's rays.
enum Shape {
    /// Built, or being built in the frame that is recorded.
    Structure(wgpu::Blas),
    Tree(RayShape),
}

enum Stage {
    /// Nothing yet.
    New,
    /// A thread makes it.
    Making(mpsc::Receiver<Made>),
    Ready(Shape),
}

pub(crate) struct Rays {
    pub(crate) tracer: Tracer,
    stage: Stage,
    bytes: u64,
}

fn make(land: &Land, tracer: Tracer) -> Made {
    let mesh = mesh(land, tracer.squares());
    match tracer {
        Tracer::Hardware => Made::Mesh(mesh),
        Tracer::Shader => Made::Shape(RayShape::from_triangles(&mesh.places, &mesh.corners)),
    }
}

fn mesh(land: &Land, squares: i32) -> Mesh {
    let [wide, deep] = land.cells();
    let stride = (wide.max(deep) + squares - 1) / squares;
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
    pub(crate) const fn new(tracer: Tracer) -> Self {
        Self {
            tracer,
            stage: Stage::New,
            bytes: 0,
        }
    }

    /// What the hardware's structure was built from. The scene counts the shader's tree as its own.
    pub(crate) const fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Bring the shape on by a step, waiting for it where a still needs it.
    pub(crate) fn build(
        &mut self,
        kit: &Kit,
        land: &Arc<Land>,
        encoder: &mut wgpu::CommandEncoder,
        patient: bool,
    ) {
        let made = match &self.stage {
            Stage::Ready(_) => return,
            Stage::Making(made) if patient => made.recv().ok(),
            Stage::Making(made) => made.try_recv().ok(),
            Stage::New => {
                let (send, made) = mpsc::channel();
                let (tracer, its_land) = (self.tracer, Arc::clone(land));
                let thread = std::thread::Builder::new()
                    .name("thrum ground rays".into())
                    .spawn(move || {
                        // Nobody waits for it when the scene has gone.
                        let _sent = send.send(make(&its_land, tracer));
                    });
                match thread {
                    Ok(_) if patient => made.recv().ok(),
                    Ok(_) => {
                        self.stage = Stage::Making(made);
                        None
                    }
                    // A page of the web has no threads.
                    Err(_) => Some(make(land, tracer)),
                }
            }
        };
        let shape = match made {
            None => return,
            Some(Made::Mesh(mesh)) => Shape::Structure(self.structure(kit, encoder, &mesh)),
            Some(Made::Shape(shape)) => Shape::Tree(shape),
        };
        self.stage = Stage::Ready(shape);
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
        let still = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let colour = soils.first().map(|soil| soil.far_colour);
        match &self.stage {
            Stage::Ready(Shape::Structure(mesh)) => {
                instances.offer_reflected(mesh, still, RAY_MASK_OPAQUE, colour, None);
            }
            Stage::Ready(Shape::Tree(shape)) => {
                instances.offer_shape(shape, still, RAY_MASK_OPAQUE, colour);
            }
            Stage::New | Stage::Making(_) => {}
        }
    }
}
