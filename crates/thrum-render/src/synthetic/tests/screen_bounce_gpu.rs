//! LIGHTING WP1 on Metal: the screen-space bounce inside the occlusion gather,
//! with the production forward and screen-space passes.
use super::*;
use crate::capabilities::{
    AmbientOcclusionMethod::{ScreenSpace, Traced},
    AmbientOcclusionRequest, DeviceProfile, GlobalIlluminationFallback, GlobalIlluminationMethod,
    GlobalIlluminationRequest, RayStructureSelection,
};
use glam::{Mat4, Vec3};

const EXTENT: u32 = 128;
const RADIUS: f32 = 1.0;
/// Open floor far from any blocker may move by this many 8-bit display steps.
const OPEN_TOLERANCE: u8 = 1;
const WHITE: [f32; 4] = [0.8, 0.8, 0.8, 1.0];
const RED: [f32; 4] = [0.8, 0.1, 0.1, 1.0];
// The red wall's luminance, 0.2126 * 0.8 + 0.7152 * 0.1 + 0.0722 * 0.1.
const GREY: [f32; 4] = [0.2445, 0.2445, 0.2445, 1.0];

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

/// A white floor beside a wall whose face looks along +x. The Sun stands
/// low over +x: it strikes the wall's face and grazes the floor, so the floor
/// beside the wall is in shade and sees the sunlit face.
fn scene(wall: [f32; 4]) -> SyntheticScene {
    let mut scene = SyntheticScene::grid(2).unwrap();
    scene.view = SyntheticView::perspective(
        [3.2, 2.2, -2.6],
        [0.6, 0.2, 0.0],
        [0.0, 1.0, 0.0],
        0.9,
        1.0,
        0.05,
        50.0,
    )
    .unwrap();
    scene.materials = vec![
        MaterialRecord {
            base_rgba: WHITE,
            ..Default::default()
        },
        MaterialRecord {
            base_rgba: wall,
            ..Default::default()
        },
    ];
    scene.instances = vec![
        cube(0, 0, Vec3::new(1.0, -0.1, 0.0), Vec3::new(4.0, 0.1, 4.0)),
        cube(1, 1, Vec3::new(-0.2, 0.75, 0.0), Vec3::new(0.2, 0.75, 1.6)),
    ];
    scene.ambient_occlusion = AmbientOcclusionRequest::Radius {
        metres: RADIUS,
        preferred: ScreenSpace,
    };
    scene
}

fn with_bounce(mut scene: SyntheticScene) -> SyntheticScene {
    scene.global_illumination = GlobalIlluminationRequest::Screen { reach: RADIUS };
    scene
}

fn light() -> FrameLighting {
    FrameLighting::Photometric(PhotometricEnvironment {
        toward_sun: [1.0, 0.12, 0.3],
        sun_lux: 12.0,
        sun_colour: [1.0; 3],
        ambient_lux: [0.6; 3],
        background_radiance: [0.0; 3],
    })
}

/// Floor in the wall's shade, a short step from its foot.
fn beside() -> Vec3 {
    Vec3::new(0.12, 0.0, -0.2)
}

/// Floor more than twice the reach from every blocker.
fn open_floor() -> Vec3 {
    Vec3::new(2.8, 0.0, 1.6)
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
            light(),
            1.0,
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
            .update_frame(&self.gpu.queue, &mut self.target, &self.scene, light(), 1.0)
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
        self.wait(index);
        self.readback.try_collect(generation).unwrap().unwrap()
    }

    fn wait(&self, index: wgpu::SubmissionIndex) {
        self.gpu
            .device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(index),
                timeout: Some(std::time::Duration::from_secs(5)),
            })
            .unwrap();
    }

    fn settled(&mut self) -> Vec<u8> {
        for _ in 0..2 * SCREEN_OCCLUSION_SETTLE_FRAMES {
            self.frame(false);
        }
        self.frame(true)
    }

    /// The bytes of a texture the next light step reads.
    fn texture_bytes(&self, texture: &wgpu::Texture) -> Vec<u8> {
        use thrum_test_support::readback::{Mip, texture as read_texture};
        read_texture(
            &self.gpu.device,
            &self.gpu.queue,
            texture,
            Mip::level(0),
            ..,
        )
    }

    fn occlusion_history(&self) -> Vec<u8> {
        let screen = self.target.screen_occlusion.as_ref().unwrap();
        self.texture_bytes(screen.latest(&self.prepared).0)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "fixture projects inside the draw"
)]
fn rgb(view: &SyntheticView, bytes: &[u8], point: Vec3) -> [u8; 3] {
    let clip = Mat4::from_cols_array_2d(&view.view_proj_columns()) * point.extend(1.0);
    let x = ((0.5 + 0.5 * clip.x / clip.w) * EXTENT as f32) as usize;
    let y = ((0.5 - 0.5 * clip.y / clip.w) * EXTENT as f32) as usize;
    let at = (y * EXTENT as usize + x) * 4;
    [bytes[at], bytes[at + 1], bytes[at + 2]]
}

/// Red less green, in display steps.
fn redness([r, g, _]: [u8; 3]) -> i32 {
    i32::from(r) - i32::from(g)
}

fn portable(test: &str) -> Option<crate::test_device::Opened> {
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

fn bounce_passes(draw: &Draw<'_>) -> usize {
    draw.prepared
        .graph(&draw.target, false)
        .unwrap()
        .pass_names()
        .filter(|name| name.contains("bounce"))
        .count()
}

fn creations(gpu: &crate::test_device::Opened, scene: SyntheticScene) -> (Draw<'_>, Vec<String>) {
    use thrum_test_support::creation_trace::{Creations, with_default};
    let creations = Creations::default();
    let draw = with_default(&creations.dispatch(), || Draw::new(gpu, scene));
    let calls = creations
        .on(std::thread::current().id())
        .into_iter()
        .map(ToString::to_string)
        .collect();
    (draw, calls)
}

fn count(calls: &[String], name: &str) -> usize {
    calls.iter().filter(|event| event.starts_with(name)).count()
}

fn screen_bounce_gpu_off_creates_nothing_of_this_module_and_draws_the_same_bytes() {
    let Some(gpu) = portable("bounce off creation events") else {
        return;
    };
    let (mut off, off_calls) = creations(&gpu, scene(RED));
    let (on, on_calls) = creations(&gpu, with_bounce(scene(RED)));
    assert_eq!(
        off.prepared.global_illumination_selection(),
        crate::capabilities::GlobalIlluminationSelection::default()
    );
    assert_eq!(bounce_passes(&off), 0);
    assert_eq!(bounce_passes(&on), 1);
    assert!(
        off.target
            .screen_occlusion
            .as_ref()
            .unwrap()
            .bounce_inputs(0)
            .is_none()
    );
    // The bounce adds one gather target, a history pair, its resolve pipeline,
    // and the second exposure side's gather group. Off adds none of them.
    for name in [
        "Device::create_texture",
        "Device::create_compute_pipeline",
        "Device::create_bind_group",
    ] {
        println!(
            "{name}: off {}, on {}",
            count(&off_calls, name),
            count(&on_calls, name)
        );
        assert!(count(&on_calls, name) > count(&off_calls, name), "{name}");
    }
    let report = gpu.capabilities.site().ledger().report();
    println!("pipelines: {:?}", report.named_pipelines.keys());
    // The off scene's forward and gather text is the text without the bounce.
    let source = off.prepared.scene_shader_source();
    assert!(!source.contains("screen_bounce"));
    assert!(!source.contains("@binding(33)") && !source.contains("@binding(34)"));
    // And it draws the bytes the scene drew with no request at all.
    let mut plain_scene = scene(RED);
    plain_scene.global_illumination = GlobalIlluminationRequest::Off;
    let mut plain = Draw::new(&gpu, plain_scene);
    assert_eq!(off.settled(), plain.settled());
}

fn screen_bounce_gpu_red_wall_tints_its_shade_and_open_floor_holds() {
    let Some(gpu) = portable("bounce colour beside a sunlit wall") else {
        return;
    };
    let view = scene(RED).view;
    let red_off = Draw::new(&gpu, scene(RED)).settled();
    let red = Draw::new(&gpu, with_bounce(scene(RED))).settled();
    let grey = Draw::new(&gpu, with_bounce(scene(GREY))).settled();
    let grey_off = Draw::new(&gpu, scene(GREY)).settled();
    let [red_off_beside, red_beside, grey_beside, grey_off_beside] =
        [&red_off, &red, &grey, &grey_off].map(|bytes| rgb(&view, bytes, beside()));
    println!(
        "beside the wall: red off {red_off_beside:?}, red {red_beside:?}, grey {grey_beside:?}, grey off {grey_off_beside:?}"
    );
    assert!(
        redness(red_beside) >= redness(grey_beside) + 3,
        "the floor beside a red wall is redder than beside a grey one"
    );
    assert!(redness(red_beside) >= redness(red_off_beside) + 3);
    assert!(
        red_beside
            .iter()
            .zip(red_off_beside)
            .all(|(&on, off)| on >= off)
    );
    for (on, off) in [(&red, &red_off), (&grey, &grey_off)] {
        let [on, off] = [on, off].map(|bytes| rgb(&view, bytes, open_floor()));
        println!("open floor: on {on:?}, off {off:?}");
        assert!(
            on.iter()
                .zip(off)
                .all(|(&a, b)| a.abs_diff(b) <= OPEN_TOLERANCE),
            "open sunlit floor moved: {on:?} against {off:?}"
        );
    }
}

fn screen_bounce_gpu_leaves_the_occlusion_value_the_light_step_reads() {
    let Some(gpu) = portable("bounce leaves occlusion") else {
        return;
    };
    let mut off = Draw::new(&gpu, scene(RED));
    let mut on = Draw::new(&gpu, with_bounce(scene(RED)));
    for _ in 0..SCREEN_OCCLUSION_SETTLE_FRAMES {
        off.frame(false);
        on.frame(false);
    }
    let [off_history, on_history] = [&off, &on].map(Draw::occlusion_history);
    let [off_words, on_words] =
        [&off_history, &on_history].map(|bytes| bytemuck::cast_slice::<u8, f32>(bytes).to_vec());
    assert!(
        off_words
            .as_chunks::<2>()
            .0
            .iter()
            .any(|texel| texel[0] > 0.0 && texel[0] < 1.0)
    );
    // Each texel holds the occlusion value and the depth it was found at.
    // The depth is the same bit for bit. Metal compiles with fast math, so the
    // gather's text with the bounce in it may round the value differently in
    // the last place; anything beyond two units there would be a change.
    let mut rounded = 0;
    for (texel, (off, on)) in off_words.chunks(2).zip(on_words.chunks(2)).enumerate() {
        assert_eq!(off[1].to_bits(), on[1].to_bits(), "depth at texel {texel}");
        let units = off[0].to_bits().abs_diff(on[0].to_bits());
        assert!(
            units <= 2,
            "occlusion at texel {texel}: {} against {}",
            off[0],
            on[0]
        );
        rounded += usize::from(units != 0);
    }
    println!(
        "occlusion values equal in {} of {} texels; the rest within two units in the last place",
        off_words.len() / 2 - rounded,
        off_words.len() / 2
    );
}

fn screen_bounce_gpu_reads_no_earlier_frame_after_a_camera_cut() {
    let Some(gpu) = portable("bounce after a camera cut") else {
        return;
    };
    let mut plain = scene(RED);
    plain.ambient_occlusion = AmbientOcclusionRequest::Off;
    let reference = Draw::new(&gpu, plain).frame(true);
    let mut draw = Draw::new(&gpu, with_bounce(scene(RED)));
    let first = draw.frame(true);
    assert_eq!(first, reference, "the first frame has no history to read");
    let settled = draw.settled();
    assert_ne!(settled, reference);
    let view = draw.scene.view;
    draw.scene.view = view.with_history_reset(true);
    assert_eq!(
        draw.frame(true),
        reference,
        "after a cut neither occlusion nor bounce is read from an earlier frame"
    );
    draw.scene.view = view;
    let again = draw.settled();
    assert_eq!(rgb(&view, &again, beside()), rgb(&view, &settled, beside()));
}

fn screen_bounce_gpu_serves_alone_without_occlusion_and_beside_traced_occlusion() {
    let Some(portable) = portable("bounce without screen occlusion") else {
        return;
    };
    let view = scene(RED).view;
    let mut alone = scene(RED);
    alone.ambient_occlusion = AmbientOcclusionRequest::Off;
    let alone_off = Draw::new(&portable, alone.clone()).settled();
    let mut probes = alone.clone();
    probes.global_illumination = GlobalIlluminationRequest::Probes { reach: RADIUS };
    let draw = Draw::new(&portable, probes);
    let selection = draw.prepared.global_illumination_selection();
    assert_eq!(selection.method, Some(GlobalIlluminationMethod::Screen));
    assert_eq!(
        selection.fallback,
        Some(GlobalIlluminationFallback::RayStructure(
            RayStructureSelection::MissingRayQuery
        ))
    );
    drop(draw);
    let alone_on = Draw::new(&portable, with_bounce(alone)).settled();
    let [off, on] = [&alone_off, &alone_on].map(|bytes| rgb(&view, bytes, beside()));
    println!("bounce alone beside the wall: off {off:?}, on {on:?}");
    assert!(redness(on) >= redness(off) + 3);
    let [off, on] = [&alone_off, &alone_on].map(|bytes| rgb(&view, bytes, open_floor()));
    assert!(
        on.iter()
            .zip(off)
            .all(|(&a, b)| a.abs_diff(b) <= OPEN_TOLERANCE)
    );

    // Occlusion culling runs a depth prepass that binds the unextended light
    // group, so its pipeline layout must match even when bounce runs alone.
    let mut occlusion_alone = scene(RED);
    occlusion_alone.camera_culling = CullMode::Occlusion;
    occlusion_alone.ambient_occlusion = AmbientOcclusionRequest::Off;
    let occ_off = Draw::new(&portable, occlusion_alone.clone()).settled();
    let mut occ_draw = Draw::new(&portable, with_bounce(occlusion_alone.clone()));
    assert_eq!(occ_draw.prepared.camera_culling(), CullMode::Occlusion);
    assert_eq!(occ_draw.prepared.ambient_occlusion_selection().method, None);
    assert_eq!(
        occ_draw.prepared.global_illumination_selection().method,
        Some(GlobalIlluminationMethod::Screen)
    );
    let occ_on = occ_draw.settled();
    let [off, on] = [&occ_off, &occ_on].map(|bytes| rgb(&view, bytes, beside()));
    println!("occlusion-culled bounce alone beside the wall: off {off:?}, on {on:?}");
    assert!(redness(on) >= redness(off) + 3);
    let [off, on] = [&occ_off, &occ_on].map(|bytes| rgb(&view, bytes, open_floor()));
    assert!(
        on.iter()
            .zip(off)
            .all(|(&a, b)| a.abs_diff(b) <= OPEN_TOLERANCE)
    );
    let mut occ_probes = occlusion_alone;
    occ_probes.global_illumination = GlobalIlluminationRequest::Probes { reach: RADIUS };
    let mut occ_probes_draw = Draw::new(&portable, occ_probes);
    assert_eq!(
        occ_probes_draw.prepared.camera_culling(),
        CullMode::Occlusion
    );
    assert_eq!(
        occ_probes_draw
            .prepared
            .global_illumination_selection()
            .method,
        Some(GlobalIlluminationMethod::Screen)
    );
    let occ_probes_on = occ_probes_draw.settled();
    assert_eq!(
        rgb(&view, &occ_probes_on, beside()),
        rgb(&view, &occ_on, beside())
    );

    let rays = ray_device(&portable.gpu, 2);
    let mut traced = scene(RED);
    traced.ray_structure = true;
    traced.ambient_occlusion = AmbientOcclusionRequest::Radius {
        metres: RADIUS,
        preferred: Traced,
    };
    let traced_off = Draw::new(&rays, traced.clone()).settled();
    let mut draw = Draw::new(&rays, with_bounce(traced));
    assert_eq!(
        draw.prepared.ambient_occlusion_selection().method,
        Some(Traced)
    );
    assert!(draw.target.ambient.is_some());
    assert_eq!(bounce_passes(&draw), 1);
    let traced_on = draw.settled();
    let [off, on] = [&traced_off, &traced_on].map(|bytes| rgb(&view, bytes, beside()));
    println!("bounce beside traced occlusion: off {off:?}, on {on:?}");
    assert!(redness(on) >= redness(off) + 3);
}

/// The eye `step` small moves along from the fixture's, looking at the same point.
fn moved(step: u32) -> SyntheticView {
    #[expect(clippy::cast_precision_loss, reason = "a few frames")]
    let along = 0.01 * step as f32;
    SyntheticView::perspective(
        [3.2, 2.2, -2.6 + along],
        [0.6, 0.2, 0.0],
        [0.0, 1.0, 0.0],
        0.9,
        1.0,
        0.05,
        50.0,
    )
    .unwrap()
}

fn screen_bounce_gpu_holds_its_tint_while_the_camera_moves() {
    let Some(gpu) = portable("bounce while the camera moves") else {
        return;
    };
    let mut still = Draw::new(&gpu, with_bounce(scene(RED)));
    let settled = still.settled();
    let mut off = Draw::new(&gpu, scene(RED));
    let mut on = Draw::new(&gpu, with_bounce(scene(RED)));
    for draw in [&mut off, &mut on] {
        draw.settled();
    }
    let frames = 2 * SCREEN_OCCLUSION_SETTLE_FRAMES;
    let (mut off_bytes, mut on_bytes) = (Vec::new(), Vec::new());
    for step in 1..=frames {
        for draw in [&mut off, &mut on] {
            draw.scene.view = moved(step);
        }
        let capture = step == frames;
        off_bytes = off.frame(capture);
        on_bytes = on.frame(capture);
    }
    let view = moved(frames);
    let [off_beside, on_beside] = [&off_bytes, &on_bytes].map(|bytes| rgb(&view, bytes, beside()));
    let still_beside = rgb(&scene(RED).view, &settled, beside());
    println!("beside, moving: off {off_beside:?}, on {on_beside:?}; still on {still_beside:?}");
    assert!(
        redness(on_beside) >= redness(off_beside) + 3,
        "the tint stays on the floor while the camera moves"
    );
}

pub(super) fn verify_contacts() {
    screen_bounce_gpu_off_creates_nothing_of_this_module_and_draws_the_same_bytes();
    screen_bounce_gpu_red_wall_tints_its_shade_and_open_floor_holds();
    screen_bounce_gpu_leaves_the_occlusion_value_the_light_step_reads();
    screen_bounce_gpu_reads_no_earlier_frame_after_a_camera_cut();
    screen_bounce_gpu_serves_alone_without_occlusion_and_beside_traced_occlusion();
    screen_bounce_gpu_holds_its_tint_while_the_camera_moves();
}
