//! Ragdoll rig overlay inspection mode (ANIMATION WP12.3): draws the two-legged fixture's
//! cooked ragdoll shapes and joint axes over the skinned body in bind pose and mid-stride.
use std::error::Error;
use std::f32::consts::TAU;
use std::sync::{Arc, atomic::Ordering};
use std::time::Duration;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3};
use thrum_animation::{Body, Locomotion, Pose, Published as AnimPublished, RagdollMap};
use thrum_app::sky::{
    Camera, ContentStatus, Controls, CookedMaterial, MeshPlacement, SkinnedPlacement, SkyGame,
};
use thrum_asset::animation::{
    JointTransform, LocomotionSet, RagdollJointKind, RagdollRig, RagdollShapeKind, Skeleton,
};
use thrum_asset::{AssetStore, Profile};
use thrum_asset_gpu::{AnimationSample, Published as GpuPublished, SkinningRequest};
use thrum_render::contribution::{
    ContributionFrame, ContributionPasses, SceneContribution, SceneSurface,
};
use thrum_render::runtime::FrameError;

use super::{Built, ControlState, TICK_RATE, WALKER_LOCOMOTION, clothes};

const STRIDE_ENTITY: u64 = 1001;
const STRIDE_Z: f32 = 12.0;
const STRIDE_SPEED: f32 = 0.90;
const STRIDE_START_X: f32 = -1.50;
/// Tick at which the walking fixture is frozen in full mid-stride (left foot forward, right back).
const STRIDE_TICK: u64 = 104;

pub(super) fn enabled() -> bool {
    std::env::var_os("THRUM_RAGDOLL").is_some()
}

fn stride_x(tick: u64) -> f32 {
    STRIDE_START_X + (tick as f32 / TICK_RATE) * STRIDE_SPEED
}

fn stride_published_gpu(tick: u64) -> GpuPublished {
    GpuPublished::at([stride_x(tick), 0.0, STRIDE_Z], 0.0)
}

fn stride_published_anim(tick: u64) -> AnimPublished {
    AnimPublished::new(Vec3::new(stride_x(tick), 0.0, STRIDE_Z), 0.0)
}

fn camera(shot: u32) -> Camera {
    let sx = stride_x(STRIDE_TICK);
    match shot {
        // Bind pose at origin, facing +X: front (+X), side (+Z), three-quarters above.
        0 => Camera::look_at([2.55, 1.05, 0.0], [0.0, 0.92, 0.0], 42.0),
        1 => Camera::look_at([0.0, 1.05, 2.55], [0.0, 0.92, 0.0], 42.0),
        2 => Camera::look_at([1.95, 2.15, 1.95], [0.0, 0.88, 0.0], 42.0),
        // Mid-stride at (sx, 0, STRIDE_Z), facing +X: front, side, three-quarters above.
        3 => Camera::look_at([sx + 2.55, 1.05, STRIDE_Z], [sx, 0.90, STRIDE_Z], 42.0),
        4 => Camera::look_at([sx, 1.05, STRIDE_Z + 2.55], [sx, 0.90, STRIDE_Z], 42.0),
        _ => Camera::look_at(
            [sx + 1.95, 2.15, STRIDE_Z + 1.95],
            [sx, 0.86, STRIDE_Z],
            42.0,
        ),
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "shot slider is bounded 0..=5"
)]
pub(super) fn build(
    isolate_skin_draw: bool,
    skinning: SkinningRequest,
) -> Result<Built, Box<dyn Error>> {
    let mut controls = Controls::new();
    let shot = controls
        .slider(
            "clearing.shot",
            "Ragdoll view (0-2 bind, 3-5 mid-stride)",
            0.0..=5.0,
        )
        .default(0.0)
        .step(1.0)
        .add()?;
    let time = controls
        .slider("clearing.sample", "Fixed sample", -1.0..=10.0)
        .default(0.0)
        .add()?;

    let state = Arc::new(ControlState::default());
    let control = Arc::clone(&state);
    let game = SkyGame::new(controls, camera(0), move |c, sky| {
        sky.sun_elevation_degrees = 36.0;
        sky.sun_azimuth_degrees = 128.0;
        control
            .shot
            .store(c.get(shot).round() as u32, Ordering::Relaxed);
        control.time.store(c.get(time).to_bits(), Ordering::Relaxed);
    })
    .with_ground(None)
    .with_land_colour(crate::LAND)
    .with_tick_duration(Duration::from_secs_f64(1.0 / f64::from(TICK_RATE)))?;

    let bind_skin =
        SkinnedPlacement::new(clothes(), "walker/skeleton", "walker/clip").driven_by(|_| {
            AnimationSample {
                blend: 0.0,
                ..AnimationSample::default()
            }
        });
    let stride_skin = SkinnedPlacement::new(clothes(), "walker/skeleton", "walker/clip")
        .moved_by(WALKER_LOCOMOTION, STRIDE_ENTITY, 0, stride_published_gpu)
        .presented_at(|_| (STRIDE_TICK, 0.0));

    let backdrop = vec![
        MeshPlacement::new("floor", "soil").material(CookedMaterial {
            base_colour: [0.62, 0.72, 0.58, 1.0],
            roughness: 0.96,
            metalness: 0.0,
        }),
    ];
    let (game, stats) = game.with_skinned_meshes_request(
        backdrop,
        vec![bind_skin, stride_skin],
        isolate_skin_draw,
        skinning,
    )?;

    let cam_state = Arc::clone(&state);
    let game =
        game.with_endpoint_camera(move |_, _| camera(cam_state.shot.load(Ordering::Relaxed)));

    let vertices = build_overlay_vertices()?;
    let overlay = RagdollOverlay::new(vertices);
    Ok((
        game.with_contribution(Box::new(overlay), || ContentStatus::Drawn(1)),
        stats,
    ))
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct OverlayVertex {
    position: [f32; 3],
    colour: [f32; 3],
}

fn build_overlay_vertices() -> Result<Vec<OverlayVertex>, Box<dyn Error>> {
    let store_path = std::env::var_os("THRUM_ASSET_STORE")
        .ok_or("THRUM_ASSET_STORE must be set for ragdoll overlay")?;
    let store = AssetStore::new(store_path);
    let head = store
        .read_head()?
        .ok_or("asset store has no published HEAD")?;
    let manifest = store.load_manifest(&head)?;

    let load = |name: &str| -> Result<thrum_asset::ProductBytes, Box<dyn Error>> {
        let entry = manifest
            .resolve(name, &[Profile::Portable])
            .ok_or_else(|| format!("missing cooked product '{name}'"))?;
        Ok(store.map(&entry.product)?)
    };

    let skeleton = Arc::new(Skeleton::open(load("walker/skeleton")?)?);
    let loco_set = Arc::new(LocomotionSet::open(load("walker/locomotion")?)?);
    let ragdoll = Arc::new(RagdollRig::open(load("walker/ragdoll")?)?);
    let map = RagdollMap::new(Arc::clone(&skeleton), Arc::clone(&ragdoll))?;

    let mut verts = Vec::new();

    // 1. Bind pose at origin.
    let bind_pose: Vec<_> = skeleton.joints().iter().map(|j| j.rest).collect();
    append_pose_overlay(&mut verts, &map, Mat4::IDENTITY, &bind_pose)?;

    // 2. Mid-stride pose at (stride_x(STRIDE_TICK), 0, STRIDE_Z), matching `moved_by`.
    let locomotion = Locomotion::new(loco_set, &skeleton)?;
    let dt = 1.0 / TICK_RATE;
    let mut body = Body::new(
        &locomotion,
        STRIDE_ENTITY,
        Mat4::IDENTITY,
        dt,
        0,
        stride_published_anim(0),
    );
    for tick in 1..=STRIDE_TICK {
        body.advance(&locomotion, stride_published_anim(tick));
    }
    let mut pose_buf = Pose::default();
    let _report = body.pose(&locomotion, 0.0, &mut pose_buf);
    let stride_pose: Vec<JointTransform> = (0..pose_buf.rotations.len())
        .map(|i| JointTransform {
            translation: pose_buf.translations[i].to_array(),
            rotation: pose_buf.rotations[i].to_array(),
            scale: pose_buf.scales[i].to_array(),
        })
        .collect();
    let stride_root = Mat4::from_translation(Vec3::new(stride_x(STRIDE_TICK), 0.0, STRIDE_Z));
    append_pose_overlay(&mut verts, &map, stride_root, &stride_pose)?;

    Ok(verts)
}

fn append_pose_overlay(
    verts: &mut Vec<OverlayVertex>,
    map: &RagdollMap,
    root: Mat4,
    pose: &[JointTransform],
) -> Result<(), Box<dyn Error>> {
    let shapes = map.pose_to_shapes(root, pose)?;
    let joints = map.joint_frames(root, pose)?;

    // Sunlit HDR radiance colours (cd/m^2) so cages and axes read clearly over the coat.
    let capsule_col = [120.0, 900.0, 1400.0];
    let cuboid_col = [120.0, 1100.0, 320.0];
    let sphere_col = [1400.0, 950.0, 100.0];
    let wire_r = 0.0045;

    for (body, sp) in map.rig().bodies().iter().zip(&shapes) {
        let Some(kind) = body.shape_kind() else {
            continue;
        };
        match kind {
            RagdollShapeKind::Capsule => {
                let radius = body.params[0];
                let half_h = body.params[1];
                add_capsule_cage(
                    verts,
                    sp.position,
                    sp.rotation,
                    radius,
                    half_h,
                    wire_r,
                    capsule_col,
                );
            }
            RagdollShapeKind::Cuboid => {
                let half = Vec3::new(body.params[0], body.params[1], body.params[2]);
                add_cuboid_cage(verts, sp.position, sp.rotation, half, wire_r, cuboid_col);
            }
            RagdollShapeKind::Sphere => {
                let radius = body.params[0];
                add_sphere_cage(verts, sp.position, sp.rotation, radius, wire_r, sphere_col);
            }
        }
    }

    // Draw joint pivot markers and axes.
    for jf in &joints {
        let x_dir = jf.rotation * Vec3::X;
        let y_dir = jf.rotation * Vec3::Y;
        let z_dir = jf.rotation * Vec3::Z;
        // Bright white pivot diamond.
        add_box(
            verts,
            jf.position,
            jf.rotation,
            Vec3::splat(0.015),
            [1600.0, 1600.0, 1600.0],
        );
        if jf.kind == RagdollJointKind::Hinge {
            // Bold magenta double-ended hinge axis protruding clearly on both sides.
            let a = jf.position - x_dir * 0.14;
            let b = jf.position + x_dir * 0.14;
            add_rod(verts, a, b, 0.009, [1800.0, 120.0, 1200.0]);
        } else {
            // Primary twist/cone axis in bright red-orange, secondary axes in green/blue.
            add_rod(
                verts,
                jf.position,
                jf.position + x_dir * 0.095,
                0.0065,
                [1600.0, 320.0, 80.0],
            );
            add_rod(
                verts,
                jf.position,
                jf.position + y_dir * 0.065,
                0.0045,
                [160.0, 1400.0, 160.0],
            );
            add_rod(
                verts,
                jf.position,
                jf.position + z_dir * 0.065,
                0.0045,
                [160.0, 480.0, 1600.0],
            );
        }
    }
    Ok(())
}

fn add_rod(verts: &mut Vec<OverlayVertex>, a: Vec3, b: Vec3, radius: f32, colour: [f32; 3]) {
    let d = b - a;
    let len = d.length();
    if len <= 1e-6 {
        return;
    }
    let dir = d / len;
    let ref_v = if dir.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
    let u = dir.cross(ref_v).normalize() * radius;
    let v = dir.cross(u.normalize()).normalize() * radius;
    let corners_a = [a + u + v, a - u + v, a - u - v, a + u - v];
    let corners_b = [b + u + v, b - u + v, b - u - v, b + u - v];
    let push = |verts: &mut Vec<OverlayVertex>, p: Vec3| {
        verts.push(OverlayVertex {
            position: p.to_array(),
            colour,
        });
    };
    for i in 0..4 {
        let j = (i + 1) % 4;
        push(verts, corners_a[i]);
        push(verts, corners_b[i]);
        push(verts, corners_b[j]);
        push(verts, corners_a[i]);
        push(verts, corners_b[j]);
        push(verts, corners_a[j]);
    }
}

fn add_box(verts: &mut Vec<OverlayVertex>, centre: Vec3, rot: Quat, half: Vec3, colour: [f32; 3]) {
    const FACES: [[usize; 4]; 6] = [
        [0, 1, 3, 2],
        [4, 6, 7, 5],
        [0, 4, 5, 1],
        [2, 3, 7, 6],
        [0, 2, 6, 4],
        [1, 5, 7, 3],
    ];
    let mut c = [Vec3::ZERO; 8];
    for (i, slot) in c.iter_mut().enumerate() {
        let sx = if i & 1 != 0 { 1.0 } else { -1.0 };
        let sy = if i & 2 != 0 { 1.0 } else { -1.0 };
        let sz = if i & 4 != 0 { 1.0 } else { -1.0 };
        *slot = centre + rot * Vec3::new(sx * half.x, sy * half.y, sz * half.z);
    }
    for [a, b, d, e] in FACES {
        for p in [c[a], c[b], c[d], c[a], c[d], c[e]] {
            verts.push(OverlayVertex {
                position: p.to_array(),
                colour,
            });
        }
    }
}

fn add_cuboid_cage(
    verts: &mut Vec<OverlayVertex>,
    centre: Vec3,
    rot: Quat,
    half: Vec3,
    wire_r: f32,
    colour: [f32; 3],
) {
    const EDGES: [(usize, usize); 12] = [
        (0, 1),
        (2, 3),
        (4, 5),
        (6, 7),
        (0, 2),
        (1, 3),
        (4, 6),
        (5, 7),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    let mut c = [Vec3::ZERO; 8];
    for (i, slot) in c.iter_mut().enumerate() {
        let sx = if i & 1 != 0 { 1.0 } else { -1.0 };
        let sy = if i & 2 != 0 { 1.0 } else { -1.0 };
        let sz = if i & 4 != 0 { 1.0 } else { -1.0 };
        *slot = centre + rot * Vec3::new(sx * half.x, sy * half.y, sz * half.z);
    }
    for (a, b) in EDGES {
        add_rod(verts, c[a], c[b], wire_r, colour);
    }
}

fn add_ring(
    verts: &mut Vec<OverlayVertex>,
    centre: Vec3,
    u: Vec3,
    v: Vec3,
    radius: f32,
    segments: usize,
    wire_r: f32,
    colour: [f32; 3],
) {
    for i in 0..segments {
        let t0 = TAU * (i as f32) / (segments as f32);
        let t1 = TAU * ((i + 1) as f32) / (segments as f32);
        let p0 = centre + (u * t0.cos() + v * t0.sin()) * radius;
        let p1 = centre + (u * t1.cos() + v * t1.sin()) * radius;
        add_rod(verts, p0, p1, wire_r, colour);
    }
}

fn add_sphere_cage(
    verts: &mut Vec<OverlayVertex>,
    centre: Vec3,
    rot: Quat,
    radius: f32,
    wire_r: f32,
    colour: [f32; 3],
) {
    let x = rot * Vec3::X;
    let y = rot * Vec3::Y;
    let z = rot * Vec3::Z;
    add_ring(verts, centre, x, y, radius, 20, wire_r, colour);
    add_ring(verts, centre, y, z, radius, 20, wire_r, colour);
    add_ring(verts, centre, z, x, radius, 20, wire_r, colour);
}

fn add_capsule_cage(
    verts: &mut Vec<OverlayVertex>,
    centre: Vec3,
    rot: Quat,
    radius: f32,
    half_h: f32,
    wire_r: f32,
    colour: [f32; 3],
) {
    let x = rot * Vec3::X;
    let y = rot * Vec3::Y;
    let z = rot * Vec3::Z;
    let top = centre + y * half_h;
    let bot = centre - y * half_h;
    // Three horizontal rings.
    add_ring(verts, top, x, z, radius, 16, wire_r, colour);
    add_ring(verts, centre, x, z, radius, 16, wire_r, colour);
    add_ring(verts, bot, x, z, radius, 16, wire_r, colour);
    // Four meridian ribs with hemispherical end caps.
    let dirs = [x, -x, z, -z];
    let cap_steps = 5;
    for d in dirs {
        add_rod(verts, bot + d * radius, top + d * radius, wire_r, colour);
        for k in 0..cap_steps {
            let a0 = (std::f32::consts::FRAC_PI_2) * (k as f32) / (cap_steps as f32);
            let a1 = (std::f32::consts::FRAC_PI_2) * ((k + 1) as f32) / (cap_steps as f32);
            let t0 = top + (d * a0.cos() + y * a0.sin()) * radius;
            let t1 = top + (d * a1.cos() + y * a1.sin()) * radius;
            add_rod(verts, t0, t1, wire_r, colour);
            let b0 = bot + (d * a0.cos() - y * a0.sin()) * radius;
            let b1 = bot + (d * a1.cos() - y * a1.sin()) * radius;
            add_rod(verts, b0, b1, wire_r, colour);
        }
    }
}

struct RagdollOverlay {
    vertices: Vec<OverlayVertex>,
    pipeline: Option<thrum_render::runtime::RenderPipeline>,
    buffer: Option<wgpu::Buffer>,
}

impl RagdollOverlay {
    fn new(vertices: Vec<OverlayVertex>) -> Self {
        Self {
            vertices,
            pipeline: None,
            buffer: None,
        }
    }
}

impl SceneContribution for RagdollOverlay {
    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        let device = surface.device;
        let source = format!(
            "{}\n{}",
            surface.shader_source,
            include_str!("ragdoll.wgsl")
        );
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ragdoll overlay"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ragdoll overlay"),
            bind_group_layouts: &[Some(surface.view_layout), Some(surface.light_layout)],
            immediate_size: 0,
        });
        let targets: Vec<_> = surface
            .color_formats
            .iter()
            .map(|&format| {
                Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })
            })
            .collect();
        let pipeline = device.render(&wgpu::RenderPipelineDescriptor {
            label: Some("ragdoll overlay"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("overlay_vertex"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<OverlayVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: surface.depth_format,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("overlay_fragment"),
                targets: &targets,
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            multiview_mask: None,
            cache: None,
        });
        let bytes: &[u8] = bytemuck::cast_slice(&self.vertices);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ragdoll overlay vertices"),
            size: bytes.len().max(24) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if !bytes.is_empty() {
            surface.queue.write_buffer(&buffer, 0, bytes);
        }
        self.pipeline = Some(pipeline);
        self.buffer = Some(buffer);
        Ok(())
    }

    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: false,
            compute: false,
        }
    }

    fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, _: &ContributionFrame) {}

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let (Some(pipeline), Some(buffer)) = (&self.pipeline, &self.buffer)
            && !self.vertices.is_empty()
        {
            pass.set_pipeline(pipeline);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..u32::try_from(self.vertices.len()).unwrap_or(0), 0..1);
        }
    }
}
