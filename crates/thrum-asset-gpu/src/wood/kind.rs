//! One sort of plant on the device: its model in its own materials, whether it came from a file or is a
//! shape, and the views that stand in for it.

use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use glam::{Mat4, Vec3};
use thrum_asset::layout::VertexAttributes;
use thrum_render::memory::MemoryTally;
use thrum_render::runtime::{DeviceSite, PipelineInput};

use super::pictures::{Pictures, SIDE, VIEWS};
use super::programs::{self, Bakers, Own};
use super::stand;
use crate::draw::model::{Finish, look_record, own_sampler};
use crate::load::{GpuMesh, ResidentModel};
use crate::{InstanceLook, records::Material};

/// How much of the light on one side of a leaf comes through to the other, and in what colour.
const LEAF: [f32; 4] = [1.05, 1.12, 0.55, 0.42];

/// A shape that a plant has, whole and in metres, with its foot at the origin.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlantShape {
    /// Its corners.
    pub positions: Vec<[f32; 3]>,
    /// Which way its surface faces at each of them.
    pub normals: Vec<[f32; 3]>,
    /// Three for each triangle, counter-clockwise from outside.
    pub indices: Vec<u32>,
}

/// What makes and binds plants, for as long as the device lasts.
pub(super) struct Kit {
    pub(super) device: DeviceSite,
    pub(super) queue: wgpu::Queue,
    material: PipelineInput<wgpu::BindGroupLayout>,
    pub(super) bakers: Bakers,
    /// A flat normal, and white.
    plain: [wgpu::TextureView; 2],
    /// The triangles of every card, and the layout of what its corners read.
    sheet: Sheet,
    relief: PipelineInput<wgpu::BindGroupLayout>,
    repeats: wgpu::Sampler,
    ends: wgpu::Sampler,
}

impl Kit {
    pub(super) fn new(device: &DeviceSite, queue: &wgpu::Queue) -> Self {
        let material = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("wood material"),
            entries: &thrum_render::binding::scene_material_entries(),
        });
        let sampler = |address, anisotropy_clamp| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("wood"),
                address_mode_u: address,
                address_mode_v: address,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp,
                ..Default::default()
            })
        };
        Self {
            sheet: Sheet::new(device, queue),
            relief: programs::relief_layout(device),
            bakers: Bakers::new(device, &material),
            plain: [[128, 128, 255, 255], [255; 4]]
                .map(|texel| crate::draw::default_texel(device, queue, texel)),
            repeats: sampler(wgpu::AddressMode::Repeat, 8),
            ends: sampler(wgpu::AddressMode::ClampToEdge, 1),
            device: device.clone(),
            queue: queue.clone(),
            material,
        }
    }

    fn buffer(&self, label: &str, bytes: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: (bytes.len() as u64).max(4),
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&buffer, 0, bytes);
        buffer
    }

    /// Bind a material and its colour, normal, surface and glow pictures.
    fn bind(
        &self,
        record: &Material,
        [colour, normal, surface, glow]: [Option<&wgpu::TextureView>; 4],
        sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        let [flat, white] = &self.plain;
        let buffer = self.buffer(
            "wood material",
            bytemuck::bytes_of(record),
            wgpu::BufferUsages::STORAGE,
        );
        let [colour, normal, surface, glow] = [
            colour.unwrap_or(white),
            normal.unwrap_or(flat),
            surface.unwrap_or(white),
            glow.unwrap_or(white),
        ]
        .map(wgpu::BindingResource::TextureView);
        let resources = [
            buffer.as_entire_binding(),
            colour,
            normal,
            surface,
            glow,
            wgpu::BindingResource::Sampler(sampler),
        ];
        let entries: Vec<_> = (0..)
            .zip(resources)
            .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
            .collect();
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("wood material"),
            layout: &self.material,
            entries: &entries,
        })
    }

    /// Bind the pictures of a card where its corners read them.
    fn relieve(&self, views: &[wgpu::TextureView; 2]) -> wgpu::BindGroup {
        let [colours, shapes] = views.each_ref().map(wgpu::BindingResource::TextureView);
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("wood relief"),
            layout: &self.relief,
            entries: &[
                entry(8, colours),
                entry(9, shapes),
                entry(10, wgpu::BindingResource::Sampler(&self.ends)),
            ],
        })
    }
}

/// The triangles of a card in a shaded view.
#[derive(Clone)]
struct Sheet {
    corners: wgpu::Buffer,
    near: Range<u32>,
    far: Range<u32>,
}

impl Sheet {
    fn new(device: &DeviceSite, queue: &wgpu::Queue) -> Self {
        let sorts = programs::relief();
        let [near, far] = sorts.each_ref().map(|corners| u32::try_from(corners.len()));
        let (near, far) = (near.unwrap_or(0), far.unwrap_or(0));
        let all = sorts.concat();
        let corners = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wood card"),
            size: size_of_val(all.as_slice()) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&corners, 0, bytemuck::cast_slice(&all));
        Self {
            corners,
            near: 0..near,
            far: near..near + far,
        }
    }
}

/// What a card is drawn for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Card {
    /// A shaded view, for a plant near the eye.
    Near,
    /// A shaded view, for one so far off that it stands still.
    Far,
    /// A map of the Sun.
    Cast,
}

/// A part of a plant's model in one material.
struct Part {
    material: wgpu::BindGroup,
    finish: Finish,
    indices: Range<u32>,
}

/// How far the views of a plant are: not begun, in the picture being recorded, and on the device.
const WANTED: u8 = 0;
const RECORDED: u8 = 1;
const DRAWN: u8 = 2;

/// One sort of plant, resident.
pub(super) struct Resident {
    pub(super) kind: stand::Kind,
    own: wgpu::Buffer,
    positions: wgpu::Buffer,
    attributes: wgpu::Buffer,
    indices: wgpu::Buffer,
    parts: Vec<Part>,
    card: wgpu::BindGroup,
    /// What the corners of a card read, and its triangles.
    relief: wgpu::BindGroup,
    sheet: Sheet,
    pictures: Pictures,
    pub(super) triangles: u32,
    /// Whether its views are drawn.
    views: AtomicU8,
    /// Holds the model of a file, whose buffers these are.
    mesh: Option<Arc<GpuMesh>>,
}

/// What a file's own points go through to stand as the plant does.
fn rows(own: &Mat4) -> [[f32; 4]; 3] {
    [0, 1, 2].map(|row| own.row(row).to_array())
}

/// How high, how low and how wide a plant is whose points these are.
fn sizes(points: impl Iterator<Item = Vec3>) -> [f32; 3] {
    let start = [f32::NEG_INFINITY, f32::INFINITY, 0.0_f32];
    points.fold(start, |[top, low, reach], at| {
        [top.max(at.y), low.min(at.y), reach.max(at.x.hypot(at.z))]
    })
}

fn octahedral(normal: [f32; 3]) -> [i16; 2] {
    let n = Vec3::from(normal);
    let n = n / (n.x.abs() + n.y.abs() + n.z.abs()).max(1e-9);
    let turned = |a: f32, b: f32| (1.0 - b.abs()) * if a >= 0.0 { 1.0 } else { -1.0 };
    let [x, y] = if n.z >= 0.0 {
        [n.x, n.y]
    } else {
        [turned(n.x, n.y), turned(n.y, n.x)]
    };
    #[expect(clippy::cast_possible_truncation, reason = "from -1 to 1")]
    [x, y].map(|at| (at.clamp(-1.0, 1.0) * 32_767.0).round() as i16)
}

impl Resident {
    /// A plant of shapes, each in its own plain material.
    pub(super) fn shapes(kit: &Kit, shapes: &[(PlantShape, InstanceLook)]) -> Self {
        let mut positions: Vec<[f32; 3]> = Vec::new();
        let mut attributes = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        let mut parts = Vec::new();
        // A card is one material all over, that of the largest shape.
        let mut largest = (
            0.0,
            thrum_asset::ModelMaterial::default(),
            InstanceLook::Own([1.0; 3]),
        );
        let count = |len: usize| u32::try_from(len).unwrap_or(0);
        for (shape, look) in shapes {
            let (point, first) = (count(positions.len()), count(indices.len()));
            positions.extend_from_slice(&shape.positions);
            attributes.extend(shape.normals.iter().map(|normal| VertexAttributes {
                normal_oct: octahedral(*normal),
                uv: [0.0; 2],
            }));
            indices.extend(shape.indices.iter().map(|index| index + point));
            let [top, low, reach] = sizes(shape.positions.iter().map(|at| Vec3::from(*at)));
            if (top - low) * reach > largest.0 {
                largest = ((top - low) * reach, largest.1, *look);
            }
            let record = look_record(&largest.1, *look);
            parts.push(Part {
                material: kit.bind(&record, [None; 4], &kit.repeats),
                finish: Finish::WHOLE,
                indices: first..count(indices.len()),
            });
        }
        let vertex = wgpu::BufferUsages::VERTEX;
        Self::new(
            kit,
            &Mat4::IDENTITY,
            sizes(positions.iter().map(|at| Vec3::from(*at))),
            [
                kit.buffer("wood points", bytemuck::cast_slice(&positions), vertex),
                kit.buffer("wood surfaces", bytemuck::cast_slice(&attributes), vertex),
                kit.buffer(
                    "wood triangles",
                    bytemuck::cast_slice(&indices),
                    wgpu::BufferUsages::INDEX,
                ),
            ],
            parts,
            &look_record(&largest.1, largest.2),
            None,
        )
    }

    /// A plant of a file's model, which `own` stands on its foot.
    pub(super) fn file(
        kit: &Kit,
        mesh: &Arc<GpuMesh>,
        model: &ResidentModel,
        own: &Mat4,
        look: InstanceLook,
    ) -> Self {
        let painted = matches!(look, InstanceLook::Painted { .. });
        let records: Vec<_> = model
            .materials
            .iter()
            .map(|resident| {
                let finish = Finish::of(&resident.material);
                let mut record = look_record(&resident.material, look);
                if finish.is_leaf() {
                    record.transmission = LEAF;
                }
                let [colour, normal, surface, glow] = resident.maps();
                let maps = if painted {
                    [colour.filter(|_| finish.cutout()), normal, None, None]
                } else {
                    [colour, normal, surface, glow]
                };
                let views = maps.map(|map| map.map(|map| &map.array_view));
                let sampler = own_sampler(&kit.device, resident.material.sampling);
                let group = kit.bind(&record, views, sampler.as_ref().unwrap_or(&kit.repeats));
                (group, finish, record)
            })
            .collect();
        let parts: Vec<_> = model
            .parts
            .iter()
            .map(|&(submesh, material)| Part {
                material: records[material].0.clone(),
                finish: records[material].1,
                indices: submesh.index_offset..submesh.index_offset + submesh.index_count,
            })
            .collect();
        // A card is one material all over: what there is most of, and leaves before bark.
        let most = model.parts.iter().max_by_key(|(submesh, material)| {
            (records[*material].1.is_leaf(), submesh.index_count)
        });
        let record = most.map_or_else(
            || look_record(&thrum_asset::ModelMaterial::default(), look),
            |(_, material)| records[*material].2,
        );
        let points = mesh.rest_points.iter().map(|at| own.transform_point3(*at));
        Self::new(
            kit,
            own,
            sizes(points),
            [
                mesh.positions.clone(),
                mesh.attributes_for(true).clone(),
                mesh.indices.clone(),
            ],
            parts,
            &record,
            Some(Arc::clone(mesh)),
        )
    }

    fn new(
        kit: &Kit,
        own: &Mat4,
        [top, low, reach]: [f32; 3],
        [positions, attributes, indices]: [wgpu::Buffer; 3],
        parts: Vec<Part>,
        record: &Material,
        mesh: Option<Arc<GpuMesh>>,
    ) -> Self {
        let sound = top.is_finite() && low.is_finite() && top > low;
        let (top, low) = if sound {
            (top.max(0.01), low)
        } else {
            (0.01, 0.0)
        };
        let reach = reach.max(0.01);
        let triangles = |leaves: bool| {
            let of = |part: &&Part| !leaves || part.finish.is_leaf();
            let parts = parts.iter().filter(of);
            parts.map(|part| part.indices.len() / 3).sum::<usize>()
        };
        let (all, leaves) = (triangles(false), triangles(true));
        let crown = if 4 * leaves > all { 1.0 } else { 0.0 };
        let shared = Own {
            rows: rows(own),
            size: [top, reach, low, crown],
        };
        let pictures = Pictures::new(&kit.device);
        let card = Material {
            // Its pictures hold its colours and its holes.
            base_rgba: [1.0; 4],
            emissive_cutoff: [
                record.emissive_cutoff[0],
                record.emissive_cutoff[1],
                record.emissive_cutoff[2],
                0.0,
            ],
            surface: [1.0, record.surface[1], record.surface[2], 0.0],
            ..*record
        };
        let [colour, shape] = &pictures.views;
        let triangles = u32::try_from(all).unwrap_or(u32::MAX);
        Self {
            kind: stand::Kind {
                top,
                low,
                reach,
                model_from: stand::Kind::takes_over(triangles),
            },
            own: kit.buffer(
                "wood sort",
                bytemuck::bytes_of(&shared),
                wgpu::BufferUsages::VERTEX,
            ),
            positions,
            attributes,
            indices,
            parts,
            card: kit.bind(&card, [Some(colour), Some(shape), None, None], &kit.ends),
            relief: kit.relieve(&pictures.views),
            sheet: kit.sheet.clone(),
            pictures,
            triangles,
            views: AtomicU8::new(WANTED),
            mesh,
        }
    }

    pub(super) fn finishes(&self) -> Vec<Finish> {
        self.parts.iter().map(|part| part.finish).collect()
    }

    /// Whether its branches are something that a wind shakes.
    pub(super) fn is_shaken(&self) -> bool {
        self.mesh.is_some()
    }

    /// Whether it is of this model as it was last read from its file, or of shapes.
    pub(super) fn is_of(&self, mesh: Option<&Arc<GpuMesh>>) -> bool {
        match (&self.mesh, mesh) {
            (Some(own), Some(mesh)) => Arc::ptr_eq(own, mesh),
            (None, None) => true,
            _ => false,
        }
    }

    /// The picture that its views were recorded for was drawn.
    pub(super) fn submitted(&self) {
        let _known =
            self.views
                .compare_exchange(RECORDED, DRAWN, Ordering::Relaxed, Ordering::Relaxed);
    }

    /// Record its views, unless an earlier picture did.
    pub(super) fn draw_views(&self, kit: &Kit, encoder: &mut wgpu::CommandEncoder) {
        if self.views.load(Ordering::Relaxed) == DRAWN {
            return;
        }
        self.views.store(RECORDED, Ordering::Relaxed);
        self.pictures
            .draw(&kit.device, &kit.bakers, encoder, |pass, view| {
                pass.set_vertex_buffer(0, self.own.slice(..));
                pass.set_vertex_buffer(1, self.positions.slice(..));
                pass.set_vertex_buffer(2, self.attributes.slice(..));
                pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
                for part in &self.parts {
                    pass.set_pipeline(kit.bakers.model(part.finish));
                    pass.set_bind_group(0, &part.material, &[]);
                    pass.draw_indexed(part.indices.clone(), 0, view..view + 1);
                }
            });
    }

    /// Draw plants as the model, each part with the pipeline of its finish if there is one. `group` is where that
    /// pipeline takes the material.
    pub(super) fn draw<'p>(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        (plants, runs): (&wgpu::Buffer, &[Range<u32>]),
        group: u32,
        pipeline: impl Fn(Finish) -> Option<&'p thrum_render::runtime::RenderPipeline>,
    ) {
        if runs.is_empty()
            || !self
                .parts
                .iter()
                .any(|part| pipeline(part.finish).is_some())
        {
            return;
        }
        pass.set_vertex_buffer(0, self.own.slice(..));
        pass.set_vertex_buffer(1, plants.slice(..));
        pass.set_vertex_buffer(2, self.positions.slice(..));
        pass.set_vertex_buffer(3, self.attributes.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        for part in &self.parts {
            let Some(pipeline) = pipeline(part.finish) else {
                continue;
            };
            pass.set_pipeline(pipeline);
            // What casts without holes takes no material.
            if group == SHADED || part.finish.cutout() {
                pass.set_bind_group(group, &part.material, &[]);
            }
            for run in runs {
                pass.draw_indexed(part.indices.clone(), 0, run.clone());
            }
        }
    }

    /// Draw plants as cards.
    pub(super) fn draw_cards(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        (plants, runs): (&wgpu::Buffer, &[Range<u32>]),
        card: Card,
        pipeline: Option<&thrum_render::runtime::RenderPipeline>,
    ) {
        let Some(pipeline) = pipeline.filter(|_| !runs.is_empty()) else {
            return;
        };
        pass.set_pipeline(pipeline);
        pass.set_vertex_buffer(0, self.own.slice(..));
        pass.set_vertex_buffer(1, plants.slice(..));
        let corners = match card {
            Card::Near => &self.sheet.near,
            Card::Far => &self.sheet.far,
            Card::Cast => {
                pass.set_bind_group(CAST, &self.card, &[]);
                for run in runs {
                    pass.draw(0..programs::CARD_CORNERS, run.clone());
                }
                return;
            }
        };
        pass.set_bind_group(SHADED, &self.card, &[]);
        pass.set_bind_group(programs::RELIEVED, &self.relief, &[]);
        pass.set_index_buffer(self.sheet.corners.slice(..), wgpu::IndexFormat::Uint16);
        for run in runs {
            pass.draw_indexed(corners.clone(), 0, run.clone());
        }
    }

    pub(super) fn memory(&self, held: &mut MemoryTally) {
        self.pictures.memory(held);
        held.buffer("plants", &self.own);
        // A file's own buffers are counted with the files.
        if self.mesh.is_none() {
            for buffer in [&self.positions, &self.attributes, &self.indices] {
                held.buffer("plants", buffer);
            }
        }
    }
}

/// Where a shaded view takes the material, after its camera and its light.
pub(super) const SHADED: u32 = 2;
/// Where a map of the Sun does, after its camera.
pub(super) const CAST: u32 = 1;

const _: () = assert!(VIEWS * VIEWS <= 256 && SIDE.is_power_of_two());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plant_is_as_large_as_its_points_and_a_normal_survives() {
        let points = [[1.0, 0.0, 0.0], [0.0, 4.0, 0.0], [-3.0, -0.5, 4.0]];
        assert_eq!(sizes(points.into_iter().map(Vec3::from)), [4.0, -0.5, 5.0]);
        for normal in [[0.0, 1.0, 0.0], [0.6, 0.0, -0.8], [-0.36, 0.48, -0.8]] {
            let [x, y] = octahedral(normal).map(|at| f32::from(at) / 32_767.0);
            let mut n = Vec3::new(x, y, 1.0 - x.abs() - y.abs());
            let back = (-n.z).max(0.0);
            n.x += if n.x >= 0.0 { -back } else { back };
            n.y += if n.y >= 0.0 { -back } else { back };
            assert!(n.normalize().distance(normal.into()) < 1e-3, "{normal:?}");
        }
    }
}
