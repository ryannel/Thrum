mod dock;
mod landscape;
pub(crate) use landscape::{Clearance, Landscape};
mod dock_mesh;
mod launch;
mod pane;
mod streams;
pub(super) use dock::DockDraw;
use launch::craft;
pub(super) use launch::{rain_hatches, rain_shell};
pub(in crate::floating) use streams::liquid_mesh;
mod secondary;

use super::{Body, Hull, scene::Fleet};
use bytemuck::{Pod, Zeroable};
use glam::{DMat4, Mat4, Vec3, vec3};
use std::{
    ops::Range,
    sync::{Arc, Mutex},
};
use thrum_render::contribution::{
    CasterChanges, CasterTargets, ContributionFrame, ContributionPasses, SceneContribution,
    SceneSurface, SecondaryShadowCascade, ShadowBounds,
};
use thrum_water::{BodyBounds, OpticsBodies};
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    colour: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    model: [[f32; 4]; 4],
    previous: [[f32; 4]; 4],
    valid: u32,
    hold_level: f32,
}

type Matrix = [[f32; 4]; 4];

#[cfg(not(target_arch = "wasm32"))]
struct RayMeshes {
    craft: wgpu::Blas,
    float: wgpu::Blas,
    stone: Option<wgpu::Blas>,
}

struct Prepared {
    panes: Option<thrum_render::runtime::RenderPipeline>,
    glass: Range<u32>,
    pipeline: thrum_render::runtime::RenderPipeline,
    shadow: CasterTargets<thrum_render::runtime::RenderPipeline>,
    secondary: Vec<secondary::View>,
    vertices: wgpu::Buffer,
    instances: wgpu::Buffer,
    queue: wgpu::Queue,
    craft: Range<u32>,
    float: Range<u32>,
    stone: Range<u32>,
    bounds: [[Vec3; 2]; 2],
    #[cfg(not(target_arch = "wasm32"))]
    rays: Option<RayMeshes>,
}

pub(super) struct Draw {
    pub(super) fleet: Arc<Mutex<Fleet>>,
    prepared: Option<Prepared>,
    previous: Vec<Matrix>,
    recorded: Vec<Matrix>,
    pane_order: Vec<u32>,
    opaque: OpticsBodies,
    visible_count: usize,
    float_scale: f32,
    craft_draft: f32,
    reflected: bool,
    /// The box of each body that casts, now and in the last submitted picture.
    casts: Vec<ShadowBounds>,
    cast: Vec<ShadowBounds>,
}

impl Draw {
    pub(super) fn new(
        fleet: Arc<Mutex<Fleet>>,
        opaque: OpticsBodies,
        visible_count: usize,
    ) -> Self {
        Self {
            fleet,
            prepared: None,
            previous: Vec::new(),
            recorded: Vec::new(),
            pane_order: Vec::new(),
            opaque,
            visible_count,
            float_scale: 1.0,
            craft_draft: super::section::KEEL,
            reflected: false,
            casts: Vec::new(),
            cast: Vec::new(),
        }
    }

    fn record_draw(&self, prepared: &Prepared, pass: &mut wgpu::RenderPass<'_>) {
        let fleet = self.fleet.lock().expect("floating fleet");
        pass.set_vertex_buffer(0, prepared.vertices.slice(..));
        pass.set_vertex_buffer(1, prepared.instances.slice(..));
        for (index, body) in (0_u32..).zip(&fleet.current).take(self.visible_count) {
            let vertices = match body.hull {
                Hull::Craft if !fleet.craft_present => continue,
                Hull::Craft => &prepared.craft,
                Hull::Float => &prepared.float,
            };
            pass.draw(vertices.clone(), index..index + 1);
        }
        if !prepared.stone.is_empty() {
            let index = u32::try_from(fleet.current.len()).expect("bounded float count");
            pass.draw(prepared.stone.clone(), index..index + 1);
        }
    }

    fn cast(&self, layer: Option<&SecondaryShadowCascade>, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(prepared) = &self.prepared
            && let Some(pipeline) = prepared.shadow.get(layer)
        {
            pass.set_pipeline(pipeline);
            self.record_draw(prepared, pass);
        }
    }

    fn draw_panes(
        &self,
        prepared: &Prepared,
        panes: Option<&thrum_render::runtime::RenderPipeline>,
        pass: &mut wgpu::RenderPass<'_>,
    ) {
        if let Some(pipeline) = panes {
            pass.set_pipeline(pipeline);
            for &i in &self.pane_order {
                pass.draw(prepared.glass.clone(), i..i + 1);
            }
        }
    }

    pub(super) fn reflected(mut self) -> Self {
        self.reflected = true;
        self
    }

    pub(super) fn with_craft_draft(mut self, draft: f32) -> Self {
        self.craft_draft = draft;
        self
    }

    pub(super) fn with_float_scale(mut self, scale: f32) -> Self {
        self.float_scale = scale;
        self
    }

    fn stage(
        &self,
        surface: &SceneSurface<'_>,
    ) -> Result<(Prepared, Vec<wgpu::CommandBuffer>), thrum_render::runtime::FrameError> {
        let device = surface.device;
        let mut vertices = Vec::new();
        craft(&mut vertices, self.craft_draft);
        let split = u32::try_from(vertices.len()).map_err(|_| {
            thrum_render::runtime::FrameError::InvalidState(
                "floating mesh exceeds the vertex index range",
            )
        })?;
        float(&mut vertices);
        if self.float_scale.to_bits() != 1.0_f32.to_bits() {
            for vertex in &mut vertices[split as usize..] {
                vertex.position = vertex.position.map(|value| value * self.float_scale);
            }
        }
        let end = u32::try_from(vertices.len()).map_err(|_| {
            thrum_render::runtime::FrameError::InvalidState(
                "floating mesh exceeds the vertex index range",
            )
        })?;
        let geometry = if self
            .fleet
            .lock()
            .expect("fleet")
            .current
            .iter()
            .take(self.visible_count)
            .any(|b| matches!(b.hull, Hull::Craft))
        {
            Geometry::Launch
        } else {
            Geometry::Floating
        };
        let (pipeline, panes) = colour_pipelines(surface, include_str!("draw/hull.wgsl"), geometry);
        let shadow = CasterTargets::new(surface, |shadow| {
            prepare_shadow(device, shadow, Geometry::Floating)
        });
        let (craft_vertices, float_vertices) = vertices.split_at(split as usize);
        let bounds = [local_bounds(craft_vertices), local_bounds(float_vertices)];
        let (count, drop_enabled) = {
            let fleet = self.fleet.lock().expect("fleet");
            (fleet.current.len(), fleet.stone.is_some())
        };
        if drop_enabled {
            stone_mesh(&mut vertices);
        }
        let total = u32::try_from(vertices.len()).expect("bounded solid mesh");
        if panes.is_some() {
            launch::panes(&mut vertices);
        }
        let glass = total..u32::try_from(vertices.len()).expect("bounded cabin");
        #[cfg(not(target_arch = "wasm32"))]
        let vertex_usage = if surface.ray_demand {
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::BLAS_INPUT
        } else {
            wgpu::BufferUsages::VERTEX
        };
        #[cfg(target_arch = "wasm32")]
        let vertex_usage = wgpu::BufferUsages::VERTEX;
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("floating hull geometry"),
            contents: bytemuck::cast_slice(&vertices),
            usage: vertex_usage,
        });
        #[cfg(not(target_arch = "wasm32"))]
        let (rays, initialization) = if surface.ray_demand {
            let (meshes, build) =
                prepare_ray_meshes(device, &vertices, 0..split, split..end, end..total);
            (Some(meshes), vec![build])
        } else {
            (None, Vec::new())
        };
        #[cfg(target_arch = "wasm32")]
        let initialization = Vec::new();
        let count = count + usize::from(drop_enabled);
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("floating hull poses"),
            size: (size_of::<Instance>() * count) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let prepared = Prepared {
            pipeline,
            panes,
            glass,
            shadow,
            secondary: surface
                .secondary_surfaces
                .iter()
                .map(|view| {
                    secondary::prepare(surface, view, geometry, include_str!("draw/hull.wgsl"))
                })
                .collect(),
            vertices,
            instances,
            queue: surface.queue.clone(),
            craft: 0..split,
            float: split..end,
            stone: end..total,
            bounds,
            #[cfg(not(target_arch = "wasm32"))]
            rays,
        };
        Ok((prepared, initialization))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn prepare_ray_meshes(
    device: &thrum_render::runtime::DeviceSite,
    vertices: &wgpu::Buffer,
    craft: Range<u32>,
    float: Range<u32>,
    stone: Range<u32>,
) -> (RayMeshes, wgpu::CommandBuffer) {
    let make = |label, count| {
        let size = wgpu::BlasTriangleGeometrySizeDescriptor {
            vertex_format: wgpu::VertexFormat::Float32x3,
            vertex_count: count,
            index_format: None,
            index_count: None,
            flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
        };
        let blas = device.create_blas(
            &wgpu::CreateBlasDescriptor {
                label: Some(label),
                flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
                update_mode: wgpu::AccelerationStructureUpdateMode::Build,
            },
            wgpu::BlasGeometrySizeDescriptors::Triangles {
                descriptors: vec![size.clone()],
            },
        );
        (blas, size)
    };
    let (craft_blas, craft_size) = make("floating craft mesh structure", craft.end - craft.start);
    let (float_blas, float_size) = make("floating buoy mesh structure", float.end - float.start);
    let stone_pair =
        (!stone.is_empty()).then(|| make("floating stone mesh structure", stone.end - stone.start));
    let stride = size_of::<Vertex>() as u64;
    let entry = |blas, size, first_vertex| wgpu::BlasBuildEntry {
        blas,
        geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
            size,
            vertex_buffer: vertices,
            first_vertex,
            vertex_stride: stride,
            index_buffer: None,
            first_index: None,
            transform_buffer: None,
            transform_buffer_offset: None,
        }]),
    };
    let mut builds = vec![
        entry(&craft_blas, &craft_size, craft.start),
        entry(&float_blas, &float_size, float.start),
    ];
    if let Some((blas, size)) = &stone_pair {
        builds.push(entry(blas, size, stone.start));
    }
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("floating hull mesh structures"),
    });
    encoder.build_acceleration_structures(builds.iter(), []);
    (
        RayMeshes {
            craft: craft_blas,
            float: float_blas,
            stone: stone_pair.map(|(blas, _)| blas),
        },
        encoder.finish(),
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn affine_transform(m: Matrix) -> [f32; 12] {
    [
        m[0][0], m[1][0], m[2][0], m[3][0], m[0][1], m[1][1], m[2][1], m[3][1], m[0][2], m[1][2],
        m[2][2], m[3][2],
    ]
}

impl SceneContribution for Draw {
    #[cfg(not(target_arch = "wasm32"))]
    fn supports_candidate_preparation(&self) -> bool {
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn prepare_candidate(
        &self,
        surface: &SceneSurface<'_>,
    ) -> Result<thrum_render::contribution::ContributionCandidate, thrum_render::runtime::FrameError>
    {
        let (prepared, initialization) = self.stage(surface)?;
        Ok(thrum_render::contribution::ContributionCandidate::new(
            self.passes(),
            self.effect_graph(),
            move |draw: &mut Self| {
                draw.previous.clear();
                draw.prepared = Some(prepared);
            },
        )
        .with_initialization(initialization))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn ray_instances(&self, instances: &mut thrum_render::contribution::RayInstances<'_>) {
        let Some(prepared) = &self.prepared else {
            return;
        };
        let Some(rays) = &prepared.rays else {
            return;
        };
        let fleet = self.fleet.lock().expect("floating fleet");
        for (index, body) in fleet.current.iter().take(self.visible_count).enumerate() {
            let mesh = match body.hull {
                Hull::Craft if !fleet.craft_present => continue,
                Hull::Craft => &rays.craft,
                Hull::Float => &rays.float,
            };
            if let Some(&model) = self.recorded.get(index) {
                instances.offer(mesh, affine_transform(model), 0b11);
            }
        }
        if let Some(stone) = &rays.stone
            && let Some(&model) = self.recorded.get(fleet.current.len())
        {
            instances.offer(stone, affine_transform(model), 0b11);
        }
    }

    fn secondary_views_enabled(&self) -> bool {
        self.reflected
    }

    fn draw_secondary(&self, index: usize, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(prepared) = &self.prepared
            && let Some(pipeline) = prepared.secondary.get(index)
        {
            pass.set_pipeline(&pipeline.colour);
            self.record_draw(prepared, pass);
            self.draw_panes(prepared, pipeline.panes.as_ref(), pass);
        }
    }
    fn draw_secondary_shadow(
        &self,
        index: usize,
        _layer: &SecondaryShadowCascade,
        pass: &mut wgpu::RenderPass<'_>,
    ) {
        if let Some(p) = &self.prepared
            && let Some(sun) = p.secondary.get(index).and_then(|v| v.sun.as_ref())
        {
            pass.set_pipeline(sun);
            self.record_draw(p, pass);
        }
    }

    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: true,
            compute: false,
        }
    }

    fn rebuild(
        &mut self,
        surface: &SceneSurface<'_>,
    ) -> Result<(), thrum_render::runtime::FrameError> {
        let (prepared, initialization) = self.stage(surface)?;
        if !initialization.is_empty() {
            surface.queue.submit(initialization);
        }
        self.previous.clear();
        self.prepared = Some(prepared);
        Ok(())
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "metre-scale waterline in a presentation instance"
    )]
    fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, frame: &ContributionFrame) {
        let Some(prepared) = &self.prepared else {
            return;
        };
        let fleet = self.fleet.lock().expect("floating fleet");
        let alpha = f64::from(frame.time.alpha);
        self.recorded.clear();
        self.recorded.extend(
            fleet
                .previous
                .iter()
                .zip(&fleet.current)
                .map(|(old, new)| pose(old, new, alpha)),
        );
        let mut placements = self
            .recorded
            .iter()
            .zip(&fleet.current)
            .enumerate()
            .take(self.visible_count)
            .filter(|(_, (_, body))| !matches!(body.hull, Hull::Craft) || fleet.craft_present)
            .map(|(index, (pose, body))| {
                let bounds = prepared.bounds[usize::from(matches!(body.hull, Hull::Float))];
                let model = Mat4::from_cols_array_2d(pose);
                let motion = self
                    .previous
                    .get(index)
                    .filter(|_| !frame.history_reset)
                    .map(|before| Mat4::from_cols_array_2d(before) * model.inverse());
                (placed_bounds(model, bounds), motion)
            })
            .collect::<Vec<_>>();
        if let Some(stone) = &fleet.stone {
            let centre = stone.centre(alpha).as_vec3();
            let radius = Vec3::splat(stone_radius());
            let model = Mat4::from_translation(centre);
            let motion = self
                .previous
                .get(self.recorded.len())
                .filter(|_| !frame.history_reset)
                .map(|before| Mat4::from_cols_array_2d(before) * model.inverse());
            placements.push((
                ((centre - radius).to_array(), (centre + radius).to_array()),
                motion,
            ));
            self.recorded.push(model.to_cols_array_2d());
        }
        let boxes = placements
            .iter()
            .filter_map(|&((lo, hi), motion)| {
                BodyBounds::new(lo, hi).map(|bounds| (bounds, motion))
            })
            .collect::<Vec<_>>();
        self.opaque.publish_rigid(&boxes);
        self.casts.clear();
        if prepared.shadow.any() {
            self.casts.extend(
                placements
                    .iter()
                    .filter_map(|&((lo, hi), _)| ShadowBounds::new(lo, hi)),
            );
        }
        self.pane_order.clear();
        if fleet.craft_present && prepared.panes.is_some() {
            for (i, body) in (0u32..).zip(&fleet.current).take(self.visible_count) {
                if matches!(body.hull, Hull::Craft) {
                    self.pane_order.push(i);
                }
            }
            let camera = Vec3::from_array(frame.camera);
            let distance = |i: u32| {
                Mat4::from_cols_array_2d(&self.recorded[i as usize])
                    .w_axis
                    .truncate()
                    .distance_squared(camera)
            };
            self.pane_order
                .sort_unstable_by(|a, b| distance(*b).total_cmp(&distance(*a)));
        }
        let inputs: Vec<_> = self
            .recorded
            .iter()
            .enumerate()
            .map(|(index, &model)| {
                let old = self.previous.get(index).filter(|_| !frame.history_reset);
                Instance {
                    model,
                    previous: old.copied().unwrap_or(model),
                    valid: u32::from(old.is_some()),
                    hold_level: fleet.current.get(index).map_or(0., |body| {
                        let scale = match body.hull {
                            Hull::Float => self.float_scale,
                            Hull::Craft => 1.,
                        };
                        body.draft() as f32 * scale
                    }),
                }
            })
            .collect();
        drop(fleet);
        prepared
            .queue
            .write_buffer(&prepared.instances, 0, bytemuck::cast_slice(&inputs));
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        let Some(prepared) = &self.prepared else {
            return;
        };
        pass.set_pipeline(&prepared.pipeline);
        self.record_draw(prepared, pass);
        self.draw_panes(prepared, prepared.panes.as_ref(), pass);
    }

    fn shadow_bounds(&self) -> Option<ShadowBounds> {
        self.casts.iter().copied().reduce(ShadowBounds::union)
    }

    fn caster_changes(&self, changes: &mut CasterChanges) {
        let Some(prepared) = &self.prepared else {
            return;
        };
        // Without a pose from the last picture for each, say only where they are and were.
        let known = self.casts.len() == self.recorded.len()
            && self.cast.len() == self.recorded.len()
            && self.previous.len() == self.recorded.len();
        if !known {
            for &bounds in self.cast.iter().chain(&self.casts) {
                changes.replaced(bounds);
            }
            return;
        }
        let reach = prepared
            .bounds
            .iter()
            .flatten()
            .map(|corner| corner.length())
            .fold(stone_radius(), f32::max);
        for (((was, now), before), after) in self
            .cast
            .iter()
            .zip(&self.casts)
            .zip(&self.previous)
            .zip(&self.recorded)
        {
            changes.moved(was.union(*now), moved(before, after, reach));
        }
    }

    fn draw_shadow(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.cast(None, pass);
    }

    fn draw_main_shadow(&self, layer: &SecondaryShadowCascade, pass: &mut wgpu::RenderPass<'_>) {
        self.cast(Some(layer), pass);
    }

    fn submitted(&mut self, history_advanced: bool) {
        if history_advanced {
            std::mem::swap(&mut self.recorded, &mut self.previous);
            std::mem::swap(&mut self.casts, &mut self.cast);
        }
    }
}

fn sun_source(path: bool, shadow: bool) -> &'static str {
    match (path,shadow) {
        (false,true) => "fn receiver_at(point: vec3<f32>, n: vec3<f32>, clip: vec4<f32>, hold_depth: f32) -> ReceiverSun {
            var input: VertexOutput;
            input.position=clip;
            return ReceiverSun(sun_visibility(input,ShadowReceiver(point,dpdx(point),dpdy(point),n))*floating_cloud_factor(point),max(0.,hold_depth));
        }",
        (false,false) => {
            "fn receiver_at(_point: vec3<f32>, _normal: vec3<f32>, _clip: vec4<f32>, hold_depth: f32) -> ReceiverSun { return ReceiverSun(1.0,max(0.,hold_depth)); }"
        }
        (true, false) => include_str!("sun_unshadowed.wgsl"),
        (true, true) => include_str!("sun_shadowed.wgsl"),
    }
}

fn cloud_source(cloud: bool) -> &'static str {
    if cloud {
        "fn floating_cloud_factor(point: vec3<f32>) -> f32 { return cloud_factor(point); }"
    } else {
        "fn floating_cloud_factor(_point: vec3<f32>) -> f32 { return 1.0; }"
    }
}

#[derive(Clone, Copy)]
enum Geometry {
    Launch,
    Floating,
    Landscape,
}

impl Geometry {
    fn entry(self) -> &'static str {
        match self {
            Self::Launch | Self::Floating => "floating_vertex",
            Self::Landscape => "shore_vertex",
        }
    }

    fn vertex_layouts(self) -> [Option<wgpu::VertexBufferLayout<'static>>; 2] {
        const VERTEX: [wgpu::VertexAttribute; 3] =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3];
        const INSTANCE: [wgpu::VertexAttribute; 10] = wgpu::vertex_attr_array![
            3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4,
            7 => Float32x4, 8 => Float32x4, 9 => Float32x4, 10 => Float32x4, 11 => Uint32, 12 => Float32
        ];
        const SHORE: [wgpu::VertexAttribute; 9] = wgpu::vertex_attr_array![
            3 => Uint32x4, 4 => Uint32x4, 5 => Uint32x4, 6 => Uint32x4,
            7 => Uint32x4, 8 => Uint32x4, 9 => Uint32x4, 10 => Uint32x4, 11 => Uint32
        ];
        let (stride, attributes): (usize, &[wgpu::VertexAttribute]) = match self {
            Self::Launch | Self::Floating => (size_of::<Instance>(), &INSTANCE),
            Self::Landscape => (size_of::<landscape::ShorePose>(), &SHORE),
        };
        [
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &VERTEX,
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: stride as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes,
            }),
        ]
    }
}

fn prepare_shadow(
    device: &thrum_render::runtime::DeviceSite,
    shadow: &thrum_render::contribution::SceneShadowSurface<'_>,
    geometry: Geometry,
) -> thrum_render::runtime::RenderPipeline {
    const PASS: &str = "floating craft Sun casters";
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(PASS),
        source: wgpu::ShaderSource::Wgsl(
            concat!(
                include_str!("draw/shore_transform.wgsl"),
                include_str!("shadow.wgsl")
            )
            .into(),
        ),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(PASS),
        bind_group_layouts: &[Some(shadow.view_layout)],
        immediate_size: 0,
    });
    device.render(&wgpu::RenderPipelineDescriptor {
        label: Some(PASS),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some(match geometry {
                Geometry::Launch | Geometry::Floating => "floating_shadow_vertex",
                Geometry::Landscape => "shore_shadow_vertex",
            }),
            buffers: &geometry.vertex_layouts(),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: None,
        primitive: wgpu::PrimitiveState {
            unclipped_depth: shadow.unclipped_depth,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: shadow.depth_format,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// At least as far as any point within `reach` of a body's origin moved, in metres.
fn moved(before: &Matrix, after: &Matrix, reach: f32) -> f32 {
    let by = Mat4::from_cols_array_2d(after) - Mat4::from_cols_array_2d(before);
    let turned = by.x_axis.length() + by.y_axis.length() + by.z_axis.length();
    by.w_axis.truncate().length() + turned * reach
}

fn pose(old: &Body, new: &Body, alpha: f64) -> Matrix {
    let rotation = old.rotation.slerp(new.rotation, alpha);
    let position = old.position.lerp(new.position, alpha);
    DMat4::from_rotation_translation(rotation, position)
        .as_mat4()
        .to_cols_array_2d()
}

fn triangle(vertices: &mut Vec<Vertex>, [a, b, c]: [Vec3; 3], colour: [f32; 3]) {
    let normal = (b - a).cross(c - a).normalize_or_zero().to_array();
    vertices.extend([a, b, c].map(|p| Vertex {
        position: p.to_array(),
        normal,
        colour,
    }));
}

fn strip<const N: usize>(
    vertices: &mut Vec<Vertex>,
    lower: [Vec3; N],
    upper: [Vec3; N],
    colour: [f32; 3],
) {
    for i in 0..N {
        let j = (i + 1) % N;
        triangle(vertices, [lower[i], upper[j], lower[j]], colour);
        triangle(vertices, [lower[i], upper[i], upper[j]], colour);
    }
}

fn cap<const N: usize>(vertices: &mut Vec<Vertex>, ring: [Vec3; N], colour: [f32; 3]) {
    for i in 1..N - 1 {
        triangle(vertices, [ring[0], ring[i + 1], ring[i]], colour);
    }
}

fn round_strip<const N: usize>(
    vertices: &mut Vec<Vertex>,
    lower: [Vec3; N],
    upper: [Vec3; N],
    colour: [f32; 3],
) {
    let rise = upper[0].y - lower[0].y;
    let run = lower[0].x - upper[0].x;
    let vertex = |p: Vec3| {
        let normal = (p.with_y(0.0).normalize_or_zero() * rise + Vec3::Y * run).normalize();
        Vertex {
            position: p.to_array(),
            normal: normal.to_array(),
            colour,
        }
    };
    for i in 0..N {
        let j = (i + 1) % N;
        vertices.extend([lower[i], upper[j], lower[j], lower[i], upper[i], upper[j]].map(vertex));
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "marker in local drawing precision"
)]
fn stone_radius() -> f32 {
    super::stone::Stone::radius() as f32
}

fn stone_mesh(vertices: &mut Vec<Vertex>) {
    let radius = stone_radius();
    let ring = |j: u8| {
        let (y, r) = ((f32::from(j) / 12.0 - 0.5) * std::f32::consts::PI).sin_cos();
        std::array::from_fn::<_, 20, _>(|i| {
            let a = f32::from(u8::try_from(i).expect("stone ring")) * std::f32::consts::TAU / 20.0;
            let (s, c) = a.sin_cos();
            let vein = (3.0 * a + 4.0 * y).sin() * (a * 5.0 - 1.6 * y).cos();
            radius * vec3(r * c * (1.0 + 0.07 * vein), y, r * s * (0.89 + 0.11 * vein))
        })
    };
    for j in 0..12 {
        let v = 0.082 + 0.037 * (2.0 * f32::from(j)).cos();
        strip(vertices, ring(j), ring(j + 1), [v, v * 0.88, v * 0.76]);
    }
}

fn float(vertices: &mut Vec<Vertex>) {
    const SIDES: u8 = 24;
    let ring = |y, radius| {
        std::array::from_fn::<_, { SIDES as usize }, _>(|i| {
            let angle = f32::from(u8::try_from(i).expect("buoy ring")) * std::f32::consts::TAU
                / f32::from(SIDES);
            vec3(radius * angle.cos(), y, radius * angle.sin())
        })
    };
    round_strip(
        vertices,
        ring(-0.10, 0.27),
        ring(0.21, 0.44),
        [0.21, 0.037, 0.019],
    );
    round_strip(
        vertices,
        ring(0.21, 0.44),
        ring(0.45, 0.44),
        [0.63, 0.087, 0.019],
    );
    round_strip(
        vertices,
        ring(0.45, 0.44),
        ring(0.56, 0.39),
        [0.74, 0.62, 0.29],
    );
    round_strip(
        vertices,
        ring(0.56, 0.39),
        ring(0.85, 0.11),
        [0.67, 0.12, 0.018],
    );
    cap(vertices, ring(0.85, 0.11), [0.49, 0.081, 0.015]);
    launch::eye(vertices);
}

fn local_bounds(vertices: &[Vertex]) -> [Vec3; 2] {
    vertices.iter().fold(
        [Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)],
        |[low, high], vertex| {
            let point = Vec3::from_array(vertex.position);
            [low.min(point), high.max(point)]
        },
    )
}

fn placed_bounds(model: Mat4, [low, high]: [Vec3; 2]) -> ([f32; 3], [f32; 3]) {
    let centre = model.transform_point3((low + high) * 0.5);
    let radius = (high - low) * 0.5;
    let extent = model.x_axis.truncate().abs() * radius.x
        + model.y_axis.truncate().abs() * radius.y
        + model.z_axis.truncate().abs() * radius.z
        + Vec3::splat(0.02);
    ((centre - extent).to_array(), (centre + extent).to_array())
}

fn opaque_pipeline(
    surface: &SceneSurface<'_>,
    material: &str,
    geometry: Geometry,
) -> thrum_render::runtime::RenderPipeline {
    colour_pipelines(surface, material, geometry).0
}

fn colour_pipelines(
    surface: &SceneSurface<'_>,
    material: &str,
    geometry: Geometry,
) -> (
    thrum_render::runtime::RenderPipeline,
    Option<thrum_render::runtime::RenderPipeline>,
) {
    let device = surface.device;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("floating craft and buoys"),
        source: wgpu::ShaderSource::Wgsl(
            [
                surface.shader_source,
                include_str!("draw.wgsl"),
                thrum_water::wet_ground::MovingWetness::custom_shader(surface.wetness),
                material,
                pane::shader(geometry, false),
                sun_source(surface.sun_path.is_some(), surface.shadow.is_some()),
                cloud_source(surface.sun_path.is_some() && surface.sun_optical_depth),
            ]
            .join("\n")
            .into(),
        ),
    });
    let targets: Vec<_> = surface
        .color_formats
        .iter()
        .map(|format| {
            Some(wgpu::ColorTargetState {
                format: *format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })
        })
        .collect();
    let layouts = geometry.vertex_layouts();
    let solid = device.render(&wgpu::RenderPipelineDescriptor {
        label: Some("floating craft and buoys"),
        layout: Some(surface.pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some(geometry.entry()),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &layouts,
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: surface.depth_format,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("floating_fragment"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &targets,
        }),
        multiview_mask: None,
        cache: None,
    });
    let panes = matches!(geometry, Geometry::Launch).then(|| {
        pane::pipeline(
            surface,
            &module,
            surface.pipeline_layout,
            surface.depth_format,
            &surface.color_formats,
        )
    });
    (solid, panes)
}
