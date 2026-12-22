//! Native human rig inspection mode (ANIMATION WP13.3): runs the 20-joint human rig through
//! rising from a chair, taking two planted steps and gazing at a 30-degree marker, with the
//! independent second evaluator's joint samples (`human-samples.json`) drawn as points in the
//! same frames.
use std::error::Error;
use std::f32::consts::FRAC_PI_6;
use std::sync::{Arc, atomic::Ordering};
use std::time::Duration;

use bytemuck::{Pod, Zeroable};
use glam::{Quat, Vec3};
use thrum_animation::Label;
use thrum_app::sky::{
    Camera, ContentStatus, Controls, CookedMaterial, MeshPlacement, SkinnedPlacement, SkyGame,
};
use thrum_asset_gpu::{Published as GpuPublished, SkinningRequest};
use thrum_render::contribution::{
    ContributionFrame, ContributionPasses, SceneContribution, SceneSurface,
};
use thrum_render::runtime::FrameError;

use super::{Built, ControlState, TICK_RATE};

/// Entity ID whose `entity_offset` is 0.00034 (< 0.3 mm), so the two-step walk phase starts at
/// 0.0 and lines up with `human-samples.json`'s walk times.
const HUMAN_ENTITY: u64 = 558;
const HUMAN_LOCOMOTION: &str = "human/locomotion";
const WALK_STRIDE: f32 = 0.60;
const WALK_DURATION: f32 = 1.60;
const WALK_SPEED: f32 = WALK_STRIDE / WALK_DURATION;

/// Fixed timestamps captured in T2 `fixed` mode (20 frames, 4x5 contact sheet):
/// chair rise (0.0..=1.6), Step 1 start/early/lift/peak/land (2.05..=2.55), Step 2
/// start/lift/peak/land (2.85..=3.35), stop with both feet planted (3.65), and gaze (4.20..=5.40).
pub(super) const FIXED_FRAMES: [(f32, &str); 20] = [
    (0.0, "rise-00"),
    (0.4, "rise-04"),
    (0.8, "rise-08"),
    (1.2, "rise-12"),
    (1.6, "rise-16"),
    (2.05, "step1-start"),
    (2.15, "step1-early"),
    (2.25, "step1-lift"),
    (2.40, "step1-peak"),
    (2.55, "step1-land"),
    (2.85, "step2-start"),
    (3.05, "step2-lift"),
    (3.20, "step2-peak"),
    (3.35, "step2-land"),
    (3.65, "step-stop"),
    (4.20, "gaze-00"),
    (4.50, "gaze-03"),
    (4.80, "gaze-06"),
    (5.10, "gaze-09"),
    (5.40, "gaze-12"),
];

/// Time where the walk gait engages after `PACE_HALF_LIFE` start-up (3 ticks = 0.05 s at 60 Hz).
const WALK_START_T: f32 = 2.05;
/// World X where the walk gait engages (3 ticks at `WALK_SPEED`).
const WALK_START_X: f32 = 0.05 * WALK_SPEED;
/// Final world X after two planted steps (one full 0.60 m stride from `WALK_START_X`).
const WALK_END_X: f32 = WALK_START_X + WALK_STRIDE;
/// Time when the `"gaze"` activity starts after the stop settles into `idle`.
const GAZE_START_T: f32 = 4.20;

pub(super) fn enabled() -> bool {
    std::env::var_os("THRUM_NATIVE_RIG").is_some()
}

/// CPU probe of `Body` on the cooked human rig across the exact clearing timeline, printing
/// 3D joint errors against `human-samples.json` at every `FIXED_FRAMES` timestamp and checking
/// planted foot holds across the entire walk and stop.
#[expect(clippy::print_stdout, reason = "diagnostic probe output")]
pub(super) fn probe() -> Result<(), Box<dyn Error>> {
    use thrum_animation::{Body, Locomotion, Pose, Published as AnimPublished};
    use thrum_asset::{
        AssetStore, Profile,
        animation::{LocomotionSet, Skeleton},
    };

    let store_path = std::env::var_os("THRUM_ASSET_STORE")
        .ok_or("THRUM_ASSET_STORE must be set for native rig probe")?;
    let store = AssetStore::new(store_path);
    let head = store.read_head()?.ok_or("asset store has no HEAD")?;
    let manifest = store.load_manifest(&head)?;
    let load = |name: &str| -> Result<thrum_asset::ProductBytes, Box<dyn Error>> {
        let entry = manifest
            .resolve(name, &[Profile::Portable])
            .ok_or_else(|| format!("missing '{name}'"))?;
        Ok(store.map(&entry.product)?)
    };
    let skeleton = Arc::new(Skeleton::open(load("human/skeleton")?)?);
    let set = Arc::new(LocomotionSet::open(load("human/locomotion")?)?);
    let locomotion = Locomotion::new(Arc::clone(&set), &skeleton)?;

    let raw = include_str!("../human-samples.json");
    let rise = parse_clip_samples(raw, "chair-rise")?;
    let walk = parse_clip_samples(raw, "walk")?;
    let gaze = parse_clip_samples(raw, "gaze")?;

    let mut sample_sets: Vec<(f32, Vec<Vec3>)> = Vec::new();
    for (t, pts) in &rise {
        sample_sets.push((*t, pts.clone()));
    }
    for (t, pts) in &walk {
        sample_sets.push((
            WALK_START_T + *t,
            pts.iter()
                .map(|p| *p + Vec3::new(WALK_START_X, 0.0, 0.0))
                .collect(),
        ));
    }
    if let Some((_, pts)) = walk.first() {
        sample_sets.push((
            WALK_START_T + WALK_DURATION,
            pts.iter()
                .map(|p| *p + Vec3::new(WALK_END_X, 0.0, 0.0))
                .collect(),
        ));
    }
    for (t, pts) in &gaze {
        sample_sets.push((
            GAZE_START_T + *t,
            pts.iter()
                .map(|p| *p + Vec3::new(WALK_END_X, 0.0, 0.0))
                .collect(),
        ));
    }

    let to_anim = |tick: u64| -> AnimPublished {
        let g = published_at(tick);
        let mut a = AnimPublished::new(g.position, g.yaw);
        a.activity = g.activity;
        a.stance = g.stance;
        a.support = g.support;
        a.look = g.look;
        a
    };

    let dt = 1.0 / TICK_RATE;
    let mut body = Body::new(
        &locomotion,
        HUMAN_ENTITY,
        glam::Mat4::IDENTITY,
        dt,
        0,
        to_anim(0),
    );
    let mut pose = Pose::default();
    let mut frame_idx = 0;
    let max_tick = 335_u64;
    let mut prev_l: Option<Vec3> = None;
    let mut prev_r: Option<Vec3> = None;
    let mut floor_travel_l = 0.0_f32;
    let mut floor_travel_r = 0.0_f32;
    let mut max_lift_r_step1 = 0.0_f32;
    let mut max_lift_l_step2 = 0.0_f32;
    let mut both_air_ticks = 0_usize;

    println!("=== Native Rig Joint Error & Foot Slide Probe ===");
    for tick in 0..=max_tick {
        if tick > 0 {
            body.advance(&locomotion, to_anim(tick));
        }
        let t = tick as f32 * dt;
        let _report = body.pose(&locomotion, 1.0, &mut pose);
        pose.globals(locomotion.parents());
        let world = body.presented(1.0).world(glam::Mat4::IDENTITY);

        let lf = world.transform_point3(pose.model_position(16));
        let rf = world.transform_point3(pose.model_position(19));
        let both_air = lf.y > 0.055 && rf.y > 0.055;
        if both_air {
            both_air_ticks += 1;
        }
        if let Some(pl) = prev_l
            && lf.y < 0.051
            && pl.y < 0.051
        {
            floor_travel_l += (lf.x - pl.x).abs();
        }
        if let Some(pr) = prev_r
            && rf.y < 0.051
            && pr.y < 0.051
        {
            floor_travel_r += (rf.x - pr.x).abs();
        }
        if (120..=165).contains(&tick) {
            max_lift_r_step1 = max_lift_r_step1.max(rf.y - 0.05);
        }
        if (165..=225).contains(&tick) {
            max_lift_l_step2 = max_lift_l_step2.max(lf.y - 0.05);
        }
        prev_l = Some(lf);
        prev_r = Some(rf);

        if (118..=260).contains(&tick) && (tick % 3 == 0 || both_air) {
            println!(
                "tick {tick:3} (t={t:4.2}s, x={:5.3}): loop={:10} phase={:5.3} both_air={both_air} | L=({:6.3},{:5.3}) R=({:6.3},{:5.3})",
                body.presented(1.0).position.x,
                set.loops()[body.playing()].name(),
                body.phase(),
                lf.x,
                lf.y,
                rf.x,
                rf.y,
            );
        }

        while frame_idx < FIXED_FRAMES.len() && (FIXED_FRAMES[frame_idx].0 - t).abs() <= dt * 0.51 {
            let (ft, label) = FIXED_FRAMES[frame_idx];
            let (_, want) = sample_sets
                .iter()
                .min_by(|a, b| (a.0 - ft).abs().total_cmp(&(b.0 - ft).abs()))
                .expect("sample set");
            let mut max_err = 0.0_f32;
            let mut max_j = 0_usize;
            let mut errs = [0.0_f32; 20];
            for (j, &wp) in want.iter().enumerate() {
                let got = world.transform_point3(pose.model_position(j));
                let err = got.distance(wp);
                errs[j] = err * 1000.0;
                if err > max_err {
                    max_err = err;
                    max_j = j;
                }
            }
            println!(
                "FRAME {label:11} (t={ft:4.2}s, tick={tick:3}): max_err={:6.2} mm (joint {max_j:2}) LH={:5.2} RH={:5.2} LF={:5.2} RF={:5.2} loop={} phase={:.3}",
                max_err * 1000.0,
                errs[9],
                errs[13],
                errs[16],
                errs[19],
                set.loops()[body.playing()].name(),
                body.phase(),
            );
            frame_idx += 1;
        }
    }
    println!(
        "SUMMARY: both_air_ticks={both_air_ticks}, total_floor_travel_below_1mm=(L:{:.2}mm, R:{:.2}mm), step1_R_lift={:.1}mm, step2_L_lift={:.1}mm",
        floor_travel_l * 1000.0,
        floor_travel_r * 1000.0,
        max_lift_r_step1 * 1000.0,
        max_lift_l_step2 * 1000.0,
    );
    Ok(())
}

fn gaze_marker() -> [f32; 3] {
    let dist = 1.80_f32;
    [
        WALK_END_X + dist * FRAC_PI_6.cos(),
        1.58,
        -dist * FRAC_PI_6.sin(),
    ]
}

fn published_at(tick: u64) -> GpuPublished {
    let t = tick as f32 / TICK_RATE;
    if t <= 1.6 {
        GpuPublished::at([0.0, 0.0, 0.0], 0.0).doing(Some(Label::new("chair-rise")))
    } else if t <= 2.0 {
        GpuPublished::at([0.0, 0.0, 0.0], 0.0)
    } else if t <= WALK_START_T + WALK_DURATION {
        let x = ((t - 2.0) * WALK_SPEED).min(WALK_END_X);
        GpuPublished::at([x, 0.0, 0.0], 0.0)
    } else if t < GAZE_START_T {
        GpuPublished::at([WALK_END_X, 0.0, 0.0], 0.0)
    } else {
        GpuPublished::at([WALK_END_X, 0.0, 0.0], 0.0).doing(Some(Label::new("gaze")))
    }
}

fn camera(shot: u32) -> Camera {
    match shot {
        // Side view (+Z looking at the body moving along +X).
        0 => Camera::look_at([0.45, 1.00, 3.10], [0.45, 0.86, 0.0], 40.0),
        // Three-quarters front view (+X, +Z looking back-left so body, chair and gaze marker show).
        _ => Camera::look_at([3.20, 1.35, 2.75], [0.90, 0.90, -0.25], 44.0),
    }
}

fn human_clothes() -> MeshPlacement {
    MeshPlacement::new("human/skin", "coat").material(CookedMaterial {
        base_colour: [1.0, 1.0, 1.0, 1.0],
        roughness: 0.78,
        metalness: 0.0,
    })
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "shot slider is bounded 0..=1"
)]
pub(super) fn build(
    isolate_skin_draw: bool,
    skinning: SkinningRequest,
) -> Result<Built, Box<dyn Error>> {
    let mut controls = Controls::new();
    let shot = controls
        .slider(
            "clearing.shot",
            "Native rig view (0 side, 1 3/4 front)",
            0.0..=1.0,
        )
        .default(0.0)
        .step(1.0)
        .add()?;
    let time = controls
        .slider("clearing.sample", "Fixed sample (seconds)", -1.0..=7.0)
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
    .with_tick_duration(Duration::from_secs_f64(1.0 / f64::from(TICK_RATE)))?;

    let skin_state = Arc::clone(&state);
    let human_skin = SkinnedPlacement::new(human_clothes(), "human/skeleton", "human/clip")
        .moved_by(HUMAN_LOCOMOTION, HUMAN_ENTITY, 0, published_at)
        .presented_at(move |clock| skin_state.presented(clock.tick, clock.alpha));

    let backdrop = vec![
        MeshPlacement::new("floor", "soil").material(CookedMaterial {
            base_colour: [0.62, 0.72, 0.58, 1.0],
            roughness: 0.96,
            metalness: 0.0,
        }),
    ];
    let (game, stats) =
        game.with_skinned_meshes_request(backdrop, vec![human_skin], isolate_skin_draw, skinning)?;

    let cam_state = Arc::clone(&state);
    let game =
        game.with_endpoint_camera(move |_, _| camera(cam_state.shot.load(Ordering::Relaxed)));

    let overlay = NativeRigOverlay::new(Arc::clone(&state))?;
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

fn add_box(verts: &mut Vec<OverlayVertex>, centre: Vec3, half: Vec3, colour: [f32; 3]) {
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
        *slot = centre + Quat::IDENTITY * Vec3::new(sx * half.x, sy * half.y, sz * half.z);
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

/// Static scene props: a simple wooden chair behind the origin, floor stride markers at
/// `WALK_START_X`, `+0.30 m` and `WALK_END_X` (0.019, 0.319, 0.619 m), and the 30-degree gaze
/// marker beacon.
fn build_props() -> Vec<OverlayVertex> {
    let mut v = Vec::new();
    let wood = [260.0, 165.0, 95.0];
    // Chair seat at y = 0.44, x in [-0.46, -0.06], z in [-0.22, 0.22].
    add_box(
        &mut v,
        Vec3::new(-0.26, 0.42, 0.0),
        Vec3::new(0.20, 0.025, 0.22),
        wood,
    );
    // Backrest.
    add_box(
        &mut v,
        Vec3::new(-0.44, 0.72, 0.0),
        Vec3::new(0.022, 0.28, 0.22),
        wood,
    );
    // Four chair legs.
    for x in [-0.43, -0.09] {
        for z in [-0.19, 0.19] {
            add_box(
                &mut v,
                Vec3::new(x, 0.21, z),
                Vec3::new(0.02, 0.21, 0.02),
                wood,
            );
        }
    }
    // Floor distance ticks at x = WALK_START_X, +0.30 m, +0.60 m (one full 0.60 m stride).
    let tick_col = [950.0, 950.0, 950.0];
    for x in [WALK_START_X, WALK_START_X + WALK_STRIDE * 0.5, WALK_END_X] {
        add_box(
            &mut v,
            Vec3::new(x, 0.004, 0.0),
            Vec3::new(0.008, 0.004, 0.30),
            tick_col,
        );
    }
    // Gaze marker at 30 degrees left of WALK_END_X (0.619 m): stand + orange-gold beacon.
    let m = Vec3::from(gaze_marker());
    add_box(
        &mut v,
        Vec3::new(m.x, m.y * 0.5, m.z),
        Vec3::new(0.015, m.y * 0.5, 0.015),
        [200.0, 200.0, 220.0],
    );
    add_box(&mut v, m, Vec3::splat(0.065), [1800.0, 750.0, 80.0]);
    v
}

struct SamplePointSet {
    time: f32,
    range: std::ops::Range<u32>,
}

type ClipSample = (f32, Vec<Vec3>);

/// Parse the 20 joint `[x, y, z]` arrays for each sample entry in `human-samples.json` without
/// pulling `serde_json` into the clearing binary.
fn parse_clip_samples(json: &str, clip_name: &str) -> Result<Vec<ClipSample>, Box<dyn Error>> {
    let key = format!("\"{clip_name}\":");
    let start = json
        .find(&key)
        .ok_or_else(|| format!("missing clip '{clip_name}' in human-samples.json"))?;
    let rest = &json[start + key.len()..];
    let samples_pos = rest
        .find("\"samples\":")
        .ok_or_else(|| format!("missing samples array for '{clip_name}'"))?;
    let mut s = &rest[samples_pos..];
    // End of this clip's samples array is the closing `]` of `"samples": [ ... ]`, followed by `}`.
    let mut out = Vec::new();
    while let Some(t_pos) = s.find("\"time\":") {
        // Stop if we crossed into the next clip block.
        if let Some(next_clip) = s[..t_pos].find("\"duration\":")
            && next_clip < t_pos
        {
            break;
        }
        let after_t = &s[t_pos + "\"time\":".len()..];
        let comma = after_t.find(',').ok_or("malformed time field")?;
        let time: f32 = after_t[..comma].trim().parse()?;
        let joints_pos = after_t
            .find("\"joints\":")
            .ok_or("missing joints field in sample")?;
        let j_start = after_t[joints_pos..]
            .find('[')
            .ok_or("missing joints '['")?
            + joints_pos;
        // Walk nested brackets to find the end of `"joints": [[x,y,z], ...]`.
        let mut depth = 0_i32;
        let mut j_end = j_start;
        for (idx, b) in after_t[j_start..].bytes().enumerate() {
            if b == b'[' {
                depth += 1;
            } else if b == b']' {
                depth -= 1;
                if depth == 0 {
                    j_end = j_start + idx + 1;
                    break;
                }
            }
        }
        let block = &after_t[j_start..j_end];
        let nums: Vec<f32> = block
            .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == 'e' || c == 'E'))
            .filter(|tok| !tok.is_empty())
            .map(str::parse::<f32>)
            .collect::<Result<_, _>>()?;
        if nums.len() != 60 {
            return Err(format!("expected 60 joint floats (20*3), got {}", nums.len()).into());
        }
        let pts = nums
            .as_chunks::<3>()
            .0
            .iter()
            .map(|c| Vec3::new(c[0], c[1], c[2]))
            .collect();
        out.push((time, pts));
        s = &after_t[j_end..];
    }
    Ok(out)
}

fn build_sample_points() -> Result<(Vec<OverlayVertex>, Vec<SamplePointSet>), Box<dyn Error>> {
    let raw = include_str!("../human-samples.json");
    let rise = parse_clip_samples(raw, "chair-rise")?;
    let walk = parse_clip_samples(raw, "walk")?;
    let gaze = parse_clip_samples(raw, "gaze")?;

    let mut verts = Vec::new();
    let mut sets = Vec::new();
    let point_col = [120.0, 1700.0, 1800.0];
    let foot_col = [1800.0, 1600.0, 120.0];
    let half = Vec3::splat(0.018);

    let mut push_frame = |scene_time: f32, pts: &[Vec3], offset_x: f32| {
        let start = u32::try_from(verts.len()).unwrap_or(0);
        for (i, &p) in pts.iter().enumerate() {
            // Highlight left/right foot joints (16, 19) in bright gold, all others in bright cyan.
            let col = if i == 16 || i == 19 {
                foot_col
            } else {
                point_col
            };
            add_box(&mut verts, p + Vec3::new(offset_x, 0.0, 0.0), half, col);
        }
        let end = u32::try_from(verts.len()).unwrap_or(0);
        sets.push(SamplePointSet {
            time: scene_time,
            range: start..end,
        });
    };

    for (t, pts) in &rise {
        push_frame(*t, pts, 0.0);
    }
    for (t, pts) in &walk {
        push_frame(WALK_START_T + *t, pts, WALK_START_X);
    }
    // End of second step (t = 3.65): walk frame 0 shifted by one full stride to WALK_END_X.
    if let Some((_, pts)) = walk.first() {
        push_frame(WALK_START_T + WALK_DURATION, pts, WALK_END_X);
    }
    // Gaze samples mapped onto scene times GAZE_START_T + t (standing at WALK_END_X).
    for (t, pts) in &gaze {
        push_frame(GAZE_START_T + *t, pts, WALK_END_X);
    }
    Ok((verts, sets))
}

struct NativeRigOverlay {
    state: Arc<ControlState>,
    props: Vec<OverlayVertex>,
    points: Vec<OverlayVertex>,
    sets: Vec<SamplePointSet>,
    depth_pipeline: Option<wgpu::RenderPipeline>,
    overlay_pipeline: Option<wgpu::RenderPipeline>,
    props_buffer: Option<wgpu::Buffer>,
    points_buffer: Option<wgpu::Buffer>,
}

impl NativeRigOverlay {
    fn new(state: Arc<ControlState>) -> Result<Self, Box<dyn Error>> {
        let props = build_props();
        let (points, sets) = build_sample_points()?;
        Ok(Self {
            state,
            props,
            points,
            sets,
            depth_pipeline: None,
            overlay_pipeline: None,
            props_buffer: None,
            points_buffer: None,
        })
    }

    fn active_points(&self) -> std::ops::Range<u32> {
        let t = f32::from_bits(self.state.time.load(Ordering::Relaxed)).max(0.0);
        self.sets
            .iter()
            .min_by(|a, b| (a.time - t).abs().total_cmp(&(b.time - t).abs()))
            .map_or(0..0, |s| s.range.clone())
    }
}

impl SceneContribution for NativeRigOverlay {
    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        let device = surface.device;
        let source = format!(
            "{}\n{}",
            surface.shader_source,
            include_str!("ragdoll.wgsl")
        );
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("native rig overlay"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("native rig overlay"),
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
        let make_pipeline = |label, compare, write| {
            device.render(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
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
                    depth_write_enabled: Some(write),
                    depth_compare: Some(compare),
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
            })
        };

        self.depth_pipeline = Some(make_pipeline(
            "native rig props",
            wgpu::CompareFunction::Greater,
            true,
        ));
        self.overlay_pipeline = Some(make_pipeline(
            "native rig sample points",
            wgpu::CompareFunction::Always,
            false,
        ));

        let upload = |label, verts: &[OverlayVertex]| {
            let bytes: &[u8] = bytemuck::cast_slice(verts);
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes.len().max(24) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            if !bytes.is_empty() {
                surface.queue.write_buffer(&buffer, 0, bytes);
            }
            buffer
        };
        self.props_buffer = Some(upload("native rig props vertices", &self.props));
        self.points_buffer = Some(upload("native rig point vertices", &self.points));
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
        if let (Some(pipeline), Some(buffer)) = (&self.depth_pipeline, &self.props_buffer)
            && !self.props.is_empty()
        {
            pass.set_pipeline(pipeline);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..u32::try_from(self.props.len()).unwrap_or(0), 0..1);
        }
        let range = self.active_points();
        if let (Some(pipeline), Some(buffer)) = (&self.overlay_pipeline, &self.points_buffer)
            && !range.is_empty()
        {
            pass.set_pipeline(pipeline);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(range, 0..1);
        }
    }
}
