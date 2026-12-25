//! Shore geometry. Uploaded at rebuild, shared by colour, sun and mirror.
mod foliage;
mod groups;
mod mesh;
mod sedge;
const SHORE_SHADER: &str = concat!(
    include_str!("shore_transform.wgsl"),
    include_str!("landscape.wgsl")
);
use super::Matrix;
use super::{Geometry, opaque_pipeline, prepare_shadow};
use crate::shore::{BankFilm, Site};
use glam::Vec3;
use std::sync::{Arc, Mutex};
use thrum_render::contribution::{SecondaryShadowCascade, SecondaryViewFrame};

#[derive(Clone)]
struct Obstacle {
    min: Vec3,
    max: Vec3,
}

/// Static camera clearance derived from the same stone vertices as the draw.
pub(crate) struct Clearance(Vec<Obstacle>);
impl Clearance {
    pub(crate) fn eye(&self, x: f32, z: f32, desired: f32) -> f32 {
        self.0.iter().fold(desired, |height, b| {
            let dx = (b.min.x - x).max(x - b.max.x).max(0.0);
            let dz = (b.min.z - z).max(z - b.max.z).max(0.0);
            height.max(b.max.y + 0.20 - 0.64 * (dx * dx + dz * dz))
        })
    }
}
use thrum_render::contribution::{
    CasterChanges, CasterTargets, SceneContribution, SceneSurface, ShadowBounds,
};
use thrum_render::{
    memory::{MemoryHeld, MemoryTally},
    pick::{PickPass, Thing},
    timing::{ContributedPass, PassOwners},
};
use thrum_water_model::Bed;
use wgpu::util::DeviceExt;

#[derive(Clone, Copy, PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(super) struct ShorePose {
    // The first instance holds bank elevations. Plant instances use
    // three lanes for placement, tint and current/previous curvature.
    words: [u32; 32],
    valid: u32, // bit 0 history, 1 long valley, 2 plant, 3 moving, 4 pine
}

/// The bit of [`ShorePose::valid`] that every plant has.
const PLANT: u32 = 4;

struct Prepared {
    pipeline: thrum_render::runtime::RenderPipeline,
    shadow: CasterTargets<thrum_render::runtime::RenderPipeline>,
    secondary: Vec<super::secondary::View>,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    poses: wgpu::Buffer,
    queue: wgpu::Queue,
    records: Vec<ShorePose>,
    motion: foliage::Motion,
    groups: Vec<groups::Group>,
    /// Round everything that casts.
    casts: Option<ShadowBounds>,
    main: Option<Matrix>,
    mirrors: Vec<Option<Matrix>>,
}

struct Shore {
    site: Site,
    bed: Bed,
    film: Arc<Mutex<BankFilm>>,
    stones: mesh::Mesh,
}

impl Shore {
    fn pose(this: Option<&Self>, valid: bool) -> ShorePose {
        ShorePose {
            words: this.map_or([0; 32], |s| s.film.lock().expect("bank film").words()),
            valid: u32::from(valid)
                | (u32::from(this.is_some_and(|s| matches!(s.site, Site::Valley(_)))) << 1),
        }
    }
}

pub(crate) struct Landscape {
    shore: Option<Shore>,
    prepared: Option<Prepared>,
    flow: Option<foliage::Flow>,
}

impl Landscape {
    pub(crate) fn new(site: Site, bed: Bed, film: Arc<Mutex<BankFilm>>) -> (Self, Clearance) {
        let (stones, clearance) = mesh::Mesh::prepare_stones(site, &bed);
        (
            Self {
                shore: Some(Shore {
                    site,
                    bed,
                    film,
                    stones,
                }),
                prepared: None,
                flow: None,
            },
            clearance,
        )
    }

    pub(crate) fn plant_motion(
        &mut self,
        map: Option<Arc<Mutex<thrum_water_model::Map>>>,
        wind: glam::Vec2,
        live: Option<Arc<Mutex<Option<thrum_water::LiveForcing>>>>,
    ) {
        self.flow = Some(foliage::Flow { map, wind, live });
    }

    pub(crate) fn weather_clearance(site: Site, bed: &Bed) -> Clearance {
        mesh::Mesh::prepare_stones(site, bed).1
    }
    pub(crate) fn weather_landmarks(site: Site) -> [[f32; 3]; 3] {
        mesh::Mesh::landmarks(site)
    }

    pub(crate) fn weather_trail(&mut self) {
        if let Some(shore) = &mut self.shore {
            shore.stones.weather_trail = true;
        }
    }

    pub(crate) fn pass() -> Self {
        Self {
            shore: None,
            prepared: None,
            flow: None,
        }
    }

    fn cast(&self, layer: Option<&SecondaryShadowCascade>, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(p) = &self.prepared
            && let Some(shadow) = p.shadow.get(layer)
        {
            pass.set_pipeline(shadow);
            Self::solid(p, pass, |g| {
                layer.is_none_or(|layer| layer.overlaps(g.bounds))
            });
        }
    }

    fn solid(
        p: &Prepared,
        pass: &mut wgpu::RenderPass<'_>,
        visible: impl Fn(&groups::Group) -> bool,
    ) {
        pass.set_vertex_buffer(0, p.vertices.slice(..));
        pass.set_vertex_buffer(1, p.poses.slice(..));
        pass.set_index_buffer(p.indices.slice(..), wgpu::IndexFormat::Uint32);
        groups::draw(&p.groups, pass, visible);
    }
}

/// What a group of the shore is, to whoever points at it.
fn kind(records: &[ShorePose], group: &groups::Group) -> &'static str {
    let first = records.get(group.instances.start as usize);
    match first.map_or(0, |record| record.valid) {
        valid if valid & PLANT == 0 => "shore and stones",
        // The far pines stand still, and of what moves only the near ones are marked.
        valid if valid & foliage::PINE == 0 && valid & foliage::MOVING != 0 => "sedge",
        _ => "pines",
    }
}

impl SceneContribution for Landscape {
    fn pass_owners(&self, _: ContributedPass) -> PassOwners {
        PassOwners::system("landscape")
    }

    fn memory(&self) -> Vec<MemoryHeld> {
        let mut held = MemoryTally::default();
        if let Some(p) = &self.prepared {
            held.buffer("vertices", &p.vertices);
            held.buffer("triangles", &p.indices);
            held.buffer("places of the plants", &p.poses);
        }
        vec![held.finish("landscape", None)]
    }

    fn draw_picked(&self, picked: &mut PickPass<'_, '_>) {
        let Some(p) = &self.prepared else { return };
        for group in &p.groups {
            if picked.view().reaches(group.bounds) {
                let thing = Thing::System(kind(&p.records, group).into());
                picked.thing(thing, |pass| {
                    pass.set_pipeline(&p.pipeline);
                    Self::solid(p, pass, |other| std::ptr::eq(other, group));
                });
            }
        }
    }

    fn passes(&self) -> thrum_render::contribution::ContributionPasses {
        thrum_render::contribution::ContributionPasses {
            upload: true,
            compute: false,
        }
    }
    fn encode_upload(
        &mut self,
        _: &mut wgpu::CommandEncoder,
        frame: &thrum_render::contribution::ContributionFrame,
    ) {
        if let Some(p) = &mut self.prepared {
            p.main = Some(frame.view_proj);
            let pose = Shore::pose(self.shore.as_ref(), !frame.history_reset);
            let valid = pose.valid & 1;
            if let Some(flow) = &self.flow {
                p.motion.record(flow, frame, &mut p.records);
            }
            if p.records[0].valid & 1 != valid {
                // Invalidate all motion vectors on the same frame.
                for record in &mut p.records[1..] {
                    record.valid = (record.valid & !1) | valid;
                }
                p.records[0] = pose;
                p.queue
                    .write_buffer(&p.poses, 0, bytemuck::cast_slice(&p.records));
            } else if p.records[0] != pose || !p.motion.is_empty() {
                p.records[0] = pose;
                p.queue.write_buffer(
                    &p.poses,
                    0,
                    bytemuck::cast_slice(&p.records[..=p.motion.len()]),
                );
            }
        }
    }
    fn submitted(&mut self, history_advanced: bool) {
        if history_advanced && let Some(p) = &mut self.prepared {
            p.motion.commit(&p.records);
        }
    }
    fn encode_secondary_upload(
        &mut self,
        _: &mut wgpu::CommandEncoder,
        _: &thrum_render::contribution::ContributionFrame,
        views: &[SecondaryViewFrame],
    ) {
        if let Some(p) = &mut self.prepared {
            p.mirrors.fill(None);
            for view in views {
                if let Some(slot) = p.mirrors.get_mut(view.index) {
                    *slot = Some(view.record.view_proj);
                }
            }
        }
    }
    fn secondary_views_enabled(&self) -> bool {
        true
    }
    fn draw_secondary(&self, index: usize, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(p) = &self.prepared
            && let Some(pipeline) = p.secondary.get(index)
        {
            pass.set_pipeline(&pipeline.colour);
            Self::solid(p, pass, |g| {
                p.mirrors[index].is_none_or(|m| g.bounds.overlaps_clip(m))
            });
        }
    }
    fn draw_secondary_shadow(
        &self,
        index: usize,
        layer: &SecondaryShadowCascade,
        pass: &mut wgpu::RenderPass<'_>,
    ) {
        if let Some(p) = &self.prepared
            && let Some(sun) = p.secondary.get(index).and_then(|v| v.sun.as_ref())
        {
            pass.set_pipeline(sun);
            Self::solid(p, pass, |g| layer.overlaps(g.bounds));
        }
    }

    fn rebuild(
        &mut self,
        surface: &SceneSurface<'_>,
    ) -> Result<(), thrum_render::runtime::FrameError> {
        let device = surface.device;
        let pose = Shore::pose(self.shore.as_ref(), true);
        let mesh::Baked {
            vertices,
            indices,
            groups,
            records,
        } = if let Some(shore) = &self.shore {
            shore.stones.clone().build(shore.site, &shore.bed, pose)
        } else {
            mesh::Mesh::high_pass(pose)
        };
        let upload = |label, contents, usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        self.prepared = Some(Prepared {
            pipeline: opaque_pipeline(surface, SHORE_SHADER, Geometry::Landscape),
            secondary: surface
                .secondary_surfaces
                .iter()
                .map(|view| {
                    super::secondary::prepare(surface, view, Geometry::Landscape, SHORE_SHADER)
                })
                .collect(),
            shadow: CasterTargets::new(surface, |shadow| {
                prepare_shadow(device, shadow, Geometry::Landscape)
            }),
            vertices: upload(
                "Shore vertices",
                bytemuck::cast_slice(&vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: upload(
                "Shore triangles",
                bytemuck::cast_slice(&indices),
                wgpu::BufferUsages::INDEX,
            ),
            poses: upload(
                "Shore transform",
                bytemuck::cast_slice(&records),
                wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            ),
            casts: groups
                .iter()
                .map(|group| group.bounds)
                .reduce(ShadowBounds::union),
            motion: foliage::Motion::new(&records),
            records,
            queue: surface.queue.clone(),
            groups,
            main: None,
            mirrors: vec![None; surface.secondary_surfaces.len()],
        });
        Ok(())
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(p) = &self.prepared {
            pass.set_pipeline(&p.pipeline);
            Self::solid(p, pass, |g| {
                p.main.is_none_or(|m| g.bounds.overlaps_clip(m))
            });
        }
    }

    fn shadow_bounds(&self) -> Option<ShadowBounds> {
        self.prepared.as_ref()?.casts
    }

    fn caster_changes(&self, changes: &mut CasterChanges) {
        let Some(p) = &self.prepared else {
            return;
        };
        for group in p.groups.iter().filter(|group| group.sway > 0.0) {
            let turned = p.motion.turned(&p.records, group.instances.clone());
            changes.moved(group.bounds, group.sway * turned);
        }
    }

    fn draw_main_shadow(&self, layer: &SecondaryShadowCascade, pass: &mut wgpu::RenderPass<'_>) {
        self.cast(Some(layer), pass);
    }

    fn draw_shadow(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.cast(None, pass);
    }
}
