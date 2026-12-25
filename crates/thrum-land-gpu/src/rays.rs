//! The ground's shape for rays of light.
//!
//! One mesh over the whole land, coarser than what is drawn near by: rays carry soft light and
//! reflections, and start clear of the surface. The device's hardware builds a structure of it, and
//! where a shader traces the rays the processor makes the shader's tree.
use std::{
    sync::{Arc, mpsc},
    time::Duration,
};

use thrum_land::Land;
use thrum_render::contribution::{
    RAY_MASK_OPAQUE, RayInstances, RayNormals, RayShape, SceneSurface,
};

use crate::{feed::SoilLook, gpu::Kit, pages::float};

/// How long a still waits for the hardware to build the ground, at most.
const STILL_WAIT: Duration = Duration::from_secs(10);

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
    Mesh(Mesh, RayNormals),
    Shape(RayShape),
}

/// What is offered to the scene's rays.
enum Shape {
    Structure(wgpu::Blas, RayNormals),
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
    /// The hardware is at it. The scene's structure takes it when it is whole: on Metal nothing
    /// holds back one build for another, and rays would go through the ground for a picture.
    building: Option<wgpu::SubmissionIndex>,
    bytes: u64,
}

fn make(land: &Land, tracer: Tracer) -> Made {
    let mesh = mesh(land, tracer.squares());
    match tracer {
        Tracer::Hardware => {
            let normals = RayNormals::from_triangles(&mesh.places, &mesh.corners);
            Made::Mesh(mesh, normals)
        }
        Tracer::Shader => Made::Shape(RayShape::from_triangles(&mesh.places, &mesh.corners)),
    }
}

/// The land as the top of a closed block, so that a place under it is inside of something and takes
/// no light.
fn mesh(land: &Land, squares: i32) -> Mesh {
    let [wide, deep] = land.cells();
    let stride = (wide.max(deep) + squares - 1) / squares;
    let along =
        |cells: i32| (0..=(cells + stride - 1) / stride).map(move |at| (at * stride).min(cells));
    let mut places: Vec<_> = along(deep)
        .flat_map(|z| along(wide).map(move |x| [x, z]))
        .map(|[x, z]| {
            let [across, down] = land.place([x, z]).map(float);
            [across, float(land.height(x, z)), down]
        })
        .collect();
    let row = u32::try_from(along(wide).count()).unwrap_or(1);
    let rows = u32::try_from(along(deep).count()).unwrap_or(1);
    let mut corners: Vec<_> = (0..rows - 1)
        .flat_map(|z| (0..row - 1).map(move |x| z * row + x))
        .flat_map(|north| {
            let south = north + row;
            [north, south, south + 1, north, south + 1, north + 1]
        })
        .collect();
    // Down from its edge, and across to one point under its middle.
    let edge: Vec<u32> = (0..row - 1)
        .chain((0..rows - 1).map(|z| z * row + row - 1))
        .chain((1..row).rev().map(|x| (rows - 1) * row + x))
        .chain((1..rows).rev().map(|z| z * row))
        .collect();
    let floor = places.iter().map(|at| at[1]).fold(f32::INFINITY, f32::min) - 1.0;
    let below: Vec<_> = edge.iter().map(|&at| places[at as usize]).collect();
    let under = row * rows;
    let round = u32::try_from(edge.len()).unwrap_or(1);
    let [near, far] = [places[0], places[places.len() - 1]];
    places.extend(below.into_iter().map(|[x, _, z]| [x, floor, z]));
    let middle = |axis: usize| f32::midpoint(near[axis], far[axis]);
    places.push([middle(0), floor, middle(2)]);
    for (at, &a) in (0..).zip(&edge) {
        let next = (at + 1) % round;
        let b = edge[next as usize];
        let (a_below, b_below) = (under + at, under + next);
        corners.extend([a, b, a_below, b, b_below, a_below]);
        corners.extend([a_below, b_below, under + round]);
    }
    Mesh { places, corners }
}

impl Rays {
    pub(crate) const fn new(tracer: Tracer) -> Self {
        Self {
            tracer,
            stage: Stage::New,
            building: None,
            bytes: 0,
        }
    }

    /// What the hardware's structure was built from.
    pub(crate) const fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Bring the shape on by a step, waiting for it where a still needs it.
    pub(crate) fn build(&mut self, kit: &Kit, land: &Arc<Land>, patient: bool) {
        let made = match &self.stage {
            Stage::Ready(_) => None,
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
        if let Some(made) = made {
            self.stage = Stage::Ready(match made {
                Made::Mesh(mesh, normals) => Shape::Structure(self.structure(kit, &mesh), normals),
                Made::Shape(shape) => Shape::Tree(shape),
            });
        }
        if let Some(building) = &self.building {
            let wait = wgpu::PollType::Wait {
                submission_index: Some(building.clone()),
                timeout: Some(if patient { STILL_WAIT } else { Duration::ZERO }),
            };
            if kit.device.poll(wait).is_ok() {
                self.building = None;
            }
        }
    }

    fn structure(&mut self, kit: &Kit, mesh: &Mesh) -> wgpu::Blas {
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
        let label = Some("build the ground for rays");
        let mut encoder =
            (kit.device).create_command_encoder(&wgpu::CommandEncoderDescriptor { label });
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
        self.building = Some(kit.queue.submit([encoder.finish()]));
        blas
    }

    pub(crate) fn offer(&self, instances: &mut RayInstances<'_>, soils: &[SoilLook]) {
        let still = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let colour = soils.first().map(|soil| soil.far_colour);
        match &self.stage {
            Stage::Ready(Shape::Structure(mesh, normals)) if self.building.is_none() => {
                instances.offer_reflected(mesh, [still; 2], RAY_MASK_OPAQUE, colour, Some(normals));
            }
            Stage::Ready(Shape::Tree(shape)) => {
                instances.offer_shape(shape, [still; 2], RAY_MASK_OPAQUE, colour);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;
    use thrum_land::{Heights, Number, Soil};

    use super::*;

    /// Whoever is under the ground is inside of something only if nothing of its block is missing
    /// and every face looks out.
    #[test]
    fn the_ground_is_the_top_of_a_closed_block() {
        let quarter = Number::literal(0.25);
        let rule = Box::new(move |x: Number, z: Number| x * quarter + z);
        let soils = vec![Soil::default()];
        let land = Land::new(
            [64, 32],
            Number::ONE,
            [Number::ZERO; 2],
            Heights::Rule(rule),
            soils,
        );
        let mesh = mesh(&land.expect("land"), 16);
        assert_eq!(mesh.corners.len(), (16 * 8 * 2 + 2 * (16 + 8) * 3) * 3);
        let corners = mesh.corners.iter().map(|&at| mesh.places[at as usize]);
        let corners: Vec<_> = corners.map(Vec3::from_array).collect();
        let (mut faces, mut volume) = (Vec3::ZERO, 0.0);
        for &[a, b, c] in corners.as_chunks::<3>().0 {
            faces += (b - a).cross(c - a) * 0.5;
            volume += a.dot(b.cross(c)) / 6.0;
        }
        // The ground is 24 m high in the mean, and the block goes a metre below its lowest place.
        assert!(faces.length() < 0.01, "{faces}");
        assert!(
            (volume - 64.0 * 32.0 * 25.0).abs() < 1.0,
            "{volume} cubic metres"
        );
    }
}
