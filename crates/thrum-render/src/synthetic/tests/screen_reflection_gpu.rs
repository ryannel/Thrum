//! LIGHTING WP4 on Metal: screen-space reflections marched in the forward light
//! step against the view's one kept copy of the last submitted frame.

use super::*;
use crate::atmosphere::AtmosphereFrame;
use crate::capabilities::{
    AmbientOcclusionMethod, AmbientOcclusionRequest, DeviceProfile, GlobalIlluminationRequest,
    ReflectionsMethod, ReflectionsRequest, ReflectionsSelection,
};
use glam::{Mat4, Vec3};

const EXTENT: u32 = 128;
const TEST_EXPOSURE: f32 = 1.0 / 25_000.0;
const RED: [f32; 4] = [0.92, 0.08, 0.06, 1.0];
const FLOOR: [f32; 4] = [0.75, 0.75, 0.75, 1.0];
const WALL: [f32; 4] = [0.70, 0.70, 0.70, 1.0];

fn cube(slot: u32, material: u32, center: Vec3, half: Vec3) -> InstanceRecord {
    let mut record = InstanceRecord::identity(slot, material);
    for axis in 0..3 {
        record.current[axis][axis] = half[axis];
        record.normal[axis][axis] = half[axis].recip();
    }
    record.current[3][..3].copy_from_slice(&center.to_array());
    record.previous = record.current;
    record
}

fn sky_light() -> FrameLighting {
    FrameLighting::Atmosphere(
        AtmosphereFrame::new(
            Vec3::new(0.3, 0.85, 0.42).normalize().to_array(),
            100_000.0,
            [1.0; 3],
            1.6,
            1,
        )
        .expect("valid atmosphere frame"),
    )
}

fn post_scene(
    floor_roughness: f32,
    include_post: bool,
    reflections: ReflectionsRequest,
) -> SyntheticScene {
    let mut scene = SyntheticScene::grid(2).unwrap();
    scene.view = SyntheticView::perspective(
        [0.0, 1.4, 3.6],
        [0.0, 0.55, -1.0],
        [0.0, 1.0, 0.0],
        0.9,
        1.0,
        0.05,
        80.0,
    )
    .unwrap();
    scene.materials = vec![
        MaterialRecord {
            base_rgba: FLOOR,
            surface: [1.0, floor_roughness, 0.85, 0.0],
            ..Default::default()
        },
        MaterialRecord {
            base_rgba: RED,
            surface: [1.0, 0.75, 0.0, 0.0],
            ..Default::default()
        },
    ];
    scene.instances = vec![cube(
        0,
        0,
        Vec3::new(0.0, -0.1, 0.0),
        Vec3::new(6.0, 0.1, 6.0),
    )];
    if include_post {
        scene.instances.push(cube(
            1,
            1,
            Vec3::new(0.0, 1.25, -1.2),
            Vec3::new(0.45, 1.25, 0.45),
        ));
    }
    scene.reflections = reflections;
    scene
}

/// Closed box around the camera and a smooth floor inside it, for testing that
/// an off-screen reflected ray falls back to the environment dimmed by `open_sky`
/// when probes are selected.
fn closed_box_scene(reflections: ReflectionsRequest, probes: bool) -> SyntheticScene {
    let mut scene = SyntheticScene::grid(2).unwrap();
    scene.view = SyntheticView::perspective(
        [0.0, 1.2, 1.4],
        [0.0, 0.3, -1.5],
        [0.0, 1.0, 0.0],
        0.9,
        1.0,
        0.05,
        80.0,
    )
    .unwrap();
    scene.materials = vec![
        MaterialRecord {
            base_rgba: FLOOR,
            surface: [1.0, 0.04, 0.9, 0.0],
            ..Default::default()
        },
        MaterialRecord {
            base_rgba: WALL,
            surface: [1.0, 0.9, 0.0, 0.0],
            ..Default::default()
        },
    ];
    // Floor + ceiling + 4 walls enclosing a 6x4x6 box.
    scene.instances = vec![
        cube(0, 0, Vec3::new(0.0, -0.1, 0.0), Vec3::new(3.2, 0.1, 3.2)),
        cube(1, 1, Vec3::new(0.0, 3.6, 0.0), Vec3::new(3.2, 0.2, 3.2)),
        cube(2, 1, Vec3::new(0.0, 1.8, -3.0), Vec3::new(3.2, 2.0, 0.2)),
        cube(3, 1, Vec3::new(0.0, 1.8, 3.0), Vec3::new(3.2, 2.0, 0.2)),
        cube(4, 1, Vec3::new(-3.0, 1.8, 0.0), Vec3::new(0.2, 2.0, 3.2)),
        cube(5, 1, Vec3::new(3.0, 1.8, 0.0), Vec3::new(0.2, 2.0, 3.2)),
    ];
    scene.sun_shadows = true;
    scene.ambient_occlusion = AmbientOcclusionRequest::Radius {
        metres: 1.5,
        preferred: AmbientOcclusionMethod::ScreenSpace,
    };
    scene.global_illumination = if probes {
        GlobalIlluminationRequest::Probes { reach: 1.5 }
    } else {
        GlobalIlluminationRequest::Off
    };
    scene.reflections = reflections;
    scene
}

struct Draw<'a> {
    gpu: &'a crate::test_device::Opened,
    scene: SyntheticScene,
    prepared: PreparedSynthetic,
    target: OffscreenTarget,
    readback: PixelReadback,
}

impl<'a> Draw<'a> {
    fn new(gpu: &'a crate::test_device::Opened, scene: SyntheticScene) -> Self {
        let prepared = pollster::block_on(PreparedSynthetic::prepare_with_capabilities(
            &gpu.capabilities,
            &gpu.queue,
            &scene,
            sky_light(),
            TEST_EXPOSURE,
        ))
        .unwrap();
        let target = OffscreenTarget::with_capture_source(
            &gpu.device,
            &prepared,
            EXTENT,
            EXTENT,
            CaptureSource::Sdr,
        )
        .unwrap();
        let readback = target.readback(&gpu.device);
        Self {
            gpu,
            scene,
            prepared,
            target,
            readback,
        }
    }

    fn frame(&mut self, capture: bool) -> Vec<u8> {
        let generation = self.gpu.capabilities.generation();
        self.prepared
            .update_frame(
                &self.gpu.queue,
                &mut self.target,
                &self.scene,
                sky_light(),
                TEST_EXPOSURE,
            )
            .unwrap();
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        if capture {
            self.prepared
                .encode_with_readback(
                    &mut encoder,
                    generation,
                    &self.target,
                    None,
                    &mut self.readback,
                )
                .unwrap();
        } else {
            self.prepared
                .encode(&mut encoder, generation, &self.target, None)
                .unwrap();
        }
        let index = self.gpu.queue.submit([encoder.finish()]);
        self.prepared.commit_frame();
        if !capture {
            return Vec::new();
        }
        self.gpu
            .device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(index),
                timeout: Some(std::time::Duration::from_secs(5)),
            })
            .unwrap();
        self.readback.try_collect(generation).unwrap().unwrap()
    }
}

/// Draw `scene` moved by `step` before each of `frames` frames, and return the last.
fn moving(
    gpu: &crate::test_device::Opened,
    scene: SyntheticScene,
    slot: u32,
    step: Vec3,
    frames: u32,
) -> Vec<u8> {
    let mut draw = Draw::new(gpu, scene);
    let mut last = draw.frame(true);
    for _ in 1..frames {
        for (at, by) in draw.scene.instances[slot as usize].current[3]
            .iter_mut()
            .zip(step.to_array())
        {
            *at += by;
        }
        let row = &mut draw.scene.instances[slot as usize];
        row.previous = row.current;
        draw.prepared
            .upload_instances(&gpu.queue, &draw.scene.instances, &[slot])
            .unwrap();
        last = draw.frame(true);
    }
    last
}

/// A mirror-smooth floor reaching past every distance a pixel covers more
/// ground than the ray's first step, under an open sky.
fn open_ground(reflections: ReflectionsRequest) -> SyntheticScene {
    let mut scene = post_scene(0.04, false, reflections);
    scene.view = SyntheticView::perspective(
        [0.0, 1.7, 0.0],
        [0.0, 1.55, -1.0],
        [0.0, 1.0, 0.0],
        0.9,
        1.0,
        0.05,
        2000.0,
    )
    .unwrap();
    scene.instances = vec![cube(
        0,
        0,
        Vec3::new(0.0, -1.0, 0.0),
        Vec3::new(900.0, 1.0, 900.0),
    )];
    scene
}

/// A mirror block standing alone, whose only neighbour in the kept frame is itself.
fn lone_mirror(reflections: ReflectionsRequest) -> SyntheticScene {
    let mut scene = post_scene(0.04, false, reflections);
    scene.instances = vec![cube(
        0,
        0,
        Vec3::new(0.0, 0.2, -0.6),
        Vec3::new(0.9, 0.5, 0.9),
    )];
    scene
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped UV in [0, 1] maps to valid pixel indices"
)]
fn pixel_at(bytes: &[u8], view: &SyntheticView, world: Vec3) -> [u8; 4] {
    let vp = Mat4::from_cols_array_2d(&view.view_proj_columns());
    let clip = vp * world.extend(1.0);
    let ndc = clip.truncate() / clip.w;
    let u = (ndc.x * 0.5 + 0.5).clamp(0.0, 1.0);
    let v = (0.5 - ndc.y * 0.5).clamp(0.0, 1.0);
    let px = ((u * EXTENT as f32) as u32).min(EXTENT - 1);
    let py = ((v * EXTENT as f32) as u32).min(EXTENT - 1);
    let i = ((py * EXTENT + px) * 4) as usize;
    [bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]
}

fn luma(px: [u8; 4]) -> f32 {
    0.2126 * f32::from(px[0]) + 0.7152 * f32::from(px[1]) + 0.0722 * f32::from(px[2])
}

fn portable_device(test: &str) -> Option<crate::test_device::Opened> {
    crate::test_device::open(
        test,
        Some(wgpu::Backend::Metal),
        DeviceProfile::Portable,
        &support::NO_FEATURES,
    )
}

fn ray_device(gpu: &thrum_test_support::Gpu, generation: u64) -> crate::test_device::Opened {
    use crate::capabilities::{DeviceRecipe, HardwareRequest};
    let hardware = HardwareRequest::parse("ray-query").unwrap();
    let opened = pollster::block_on(
        DeviceRecipe {
            profile: DeviceProfile::Portable,
            generation,
            hardware: &hardware,
            ..DeviceRecipe::default()
        }
        .open_admitted(&gpu.instance, &gpu.adapter),
    )
    .unwrap();
    crate::test_device::Opened {
        gpu: gpu.fresh_adapter(),
        device: opened.device,
        queue: opened.queue,
        capabilities: opened
            .capabilities
            .with_recipe_override("apple-tile")
            .unwrap(),
    }
}

pub(super) fn run_all() {
    let Some(gpu) = portable_device("screen_reflection_gpu") else {
        return;
    };

    // 1. Off creates no reflection pass, reports Off/None, and draws identical bytes.
    {
        let mut off_a = Draw::new(&gpu, post_scene(0.04, true, ReflectionsRequest::Off));
        assert_eq!(
            off_a.prepared.reflections_selection(),
            ReflectionsSelection {
                requested: ReflectionsRequest::Off,
                method: None,
            }
        );
        assert!(
            !off_a
                .prepared
                .scene_shader_source()
                .contains("fn screen_reflection("),
            "off scene must compose no screen_reflection shader text"
        );
        let bytes_a = off_a.frame(true);
        let mut off_b = Draw::new(&gpu, post_scene(0.04, true, ReflectionsRequest::Off));
        let bytes_b = off_b.frame(true);
        assert_eq!(bytes_a, bytes_b, "off scene must draw identical bytes");
    }

    // 2. With Screen: a red post standing on a mirror-smooth floor appears mirrored
    //    below its foot in the frame after it is drawn.
    let floor_below_post = Vec3::new(0.0, 0.0, 0.25);
    let off_smooth_bytes = {
        let mut off = Draw::new(&gpu, post_scene(0.04, true, ReflectionsRequest::Off));
        drop(off.frame(false));
        off.frame(true)
    };
    let on_smooth_bytes = {
        let mut on = Draw::new(&gpu, post_scene(0.04, true, ReflectionsRequest::Screen));
        assert_eq!(
            on.prepared.reflections_selection(),
            ReflectionsSelection {
                requested: ReflectionsRequest::Screen,
                method: Some(ReflectionsMethod::Screen),
            }
        );
        // Frame 1 populates the kept frame (no prior frame to read).
        let f1 = on.frame(true);
        assert_eq!(
            f1, off_smooth_bytes,
            "first frame has no prior kept frame and must match Off"
        );
        // Frame 2 marches against Frame 1's kept colour and depth.
        on.frame(true)
    };
    let view = post_scene(0.04, true, ReflectionsRequest::Screen).view;
    let off_px = pixel_at(&off_smooth_bytes, &view, floor_below_post);
    let on_px = pixel_at(&on_smooth_bytes, &view, floor_below_post);
    let off_redness = i32::from(off_px[0]) - i32::from(off_px[2]);
    let on_redness = i32::from(on_px[0]) - i32::from(on_px[2]);
    assert!(
        on_redness > off_redness + 25,
        "red post must appear mirrored below its foot: off={off_px:?} (r-b={off_redness}), on={on_px:?} (r-b={on_redness})"
    );

    // 3. Same floor at roughness above the limit shows the environment's reflection as before.
    {
        let mut off_rough = Draw::new(&gpu, post_scene(0.70, true, ReflectionsRequest::Off));
        drop(off_rough.frame(false));
        let off_bytes = off_rough.frame(true);

        let mut on_rough = Draw::new(&gpu, post_scene(0.70, true, ReflectionsRequest::Screen));
        drop(on_rough.frame(false));
        let on_bytes = on_rough.frame(true);
        assert_eq!(
            on_bytes, off_bytes,
            "roughness above limit must show the environment's reflection unchanged"
        );
    }

    // 4. Pixel whose reflected ray leaves the screen shows the environment's reflection,
    //    and with Probes selected inside a closed box, dimmed by the open-sky ratio.
    {
        // Open floor with no post: reflected rays go straight up into the sky (no hit).
        let mut off_empty = Draw::new(&gpu, post_scene(0.04, false, ReflectionsRequest::Off));
        drop(off_empty.frame(false));
        let off_bytes = off_empty.frame(true);

        let mut on_empty = Draw::new(&gpu, post_scene(0.04, false, ReflectionsRequest::Screen));
        drop(on_empty.frame(false));
        let on_bytes = on_empty.frame(true);
        let off_open_px = pixel_at(&off_bytes, &view, floor_below_post);
        let on_open_px = pixel_at(&on_bytes, &view, floor_below_post);
        assert_eq!(
            on_open_px, off_open_px,
            "ray leaving screen must fall back to the environment reflection"
        );
    }
    {
        let ray_gpu = ray_device(&gpu.gpu, gpu.capabilities.generation() + 10);
        let mut closed = Draw::new(&ray_gpu, closed_box_scene(ReflectionsRequest::Screen, true));
        if closed.prepared.global_illumination_selection().probes() {
            // Settle probes inside the closed box.
            for _ in 0..48 {
                drop(closed.frame(false));
            }
            let closed_bytes = closed.frame(true);
            let mut open = Draw::new(
                &ray_gpu,
                post_scene(0.04, false, ReflectionsRequest::Screen),
            );
            drop(open.frame(false));
            let open_bytes = open.frame(true);
            let box_view = closed_box_scene(ReflectionsRequest::Screen, true).view;
            // Near the bottom of the frame, looking down toward the floor whose
            // reflected ray aims upward out of the top of the screen.
            let sample = Vec3::new(0.0, 0.0, 0.25);
            let closed_px = pixel_at(&closed_bytes, &box_view, sample);
            let open_px = pixel_at(&open_bytes, &view, sample);
            assert!(
                luma(closed_px) < luma(open_px) * 0.35,
                "indoor off-screen fallback must be dimmed by open_sky: closed={closed_px:?}, open={open_px:?}"
            );
        }
    }

    // 5. After a camera cut and after a replaced device, no frame reads the frame before.
    {
        let mut cut_draw = Draw::new(&gpu, post_scene(0.04, true, ReflectionsRequest::Screen));
        // Frame 1 populates the kept frame; Frame 2 reflects the red post.
        drop(cut_draw.frame(false));
        let with_reflection = cut_draw.frame(true);
        assert_ne!(
            with_reflection, off_smooth_bytes,
            "before the cut the mirror floor reflects the red post"
        );
        // Frame 3 signals a camera cut: must NOT read Frame 2's kept frame, so it matches Off byte for byte.
        cut_draw.scene.view = cut_draw.scene.view.with_history_reset(true);
        let after_cut = cut_draw.frame(true);
        assert_eq!(
            after_cut, off_smooth_bytes,
            "after a camera cut no frame may read the frame before"
        );
    }
    {
        // Replaced device: a fresh device generation must read no frame from before.
        let gpu2 = portable_device("screen_reflection_gpu_replaced").expect("second device");
        let mut replaced = Draw::new(&gpu2, post_scene(0.04, true, ReflectionsRequest::Screen));
        let first_on_new = replaced.frame(true);
        assert_eq!(
            first_on_new, off_smooth_bytes,
            "first frame on a replaced device must read no prior frame"
        );
    }

    // 6. Open ground reflects the sky at every distance, never its own last frame.
    {
        let ground = |reflections| {
            let mut draw = Draw::new(&gpu, open_ground(reflections));
            drop(draw.frame(false));
            draw.frame(true)
        };
        assert_eq!(
            ground(ReflectionsRequest::Screen),
            ground(ReflectionsRequest::Off),
            "open ground met itself"
        );
    }

    // 7. A moving mirror shows no last frame of itself, at any speed, and the reflection
    //    of a post gives way to the environment once the post moves too far in a frame.
    for (speed, toward) in [
        (5.0_f32, Vec3::NEG_Y),
        (20.0, Vec3::NEG_Y),
        (20.0, Vec3::NEG_Z),
    ] {
        let step = toward * speed / 60.0;
        let draw = |reflections| moving(&gpu, lone_mirror(reflections), 0, step, 3);
        assert_eq!(
            draw(ReflectionsRequest::Screen),
            draw(ReflectionsRequest::Off),
            "a mirror moving at {speed} m/s along {toward} shows its last frame"
        );
    }
    {
        let redness = |reflections, speed: f32| {
            let step = Vec3::X * speed / 60.0;
            let mut scene = post_scene(0.04, true, reflections);
            // The kept frame, the second of three, holds the post in the middle.
            scene.instances[1].current[3][0] -= step.x;
            scene.instances[1].previous = scene.instances[1].current;
            let px = pixel_at(&moving(&gpu, scene, 1, step, 3), &view, floor_below_post);
            i32::from(px[0]) - i32::from(px[2])
        };
        let environment = redness(ReflectionsRequest::Off, 20.0);
        let slow = redness(ReflectionsRequest::Screen, 0.5);
        let fast = redness(ReflectionsRequest::Screen, 20.0);
        assert!(
            slow > environment + 25,
            "a slow post stays mirrored: {slow} against {environment}"
        );
        assert!(
            (fast - environment).abs() <= 2,
            "a fast post fades to the environment: {fast} against {environment}"
        );
    }
}
