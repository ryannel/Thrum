//! Metal proof using the production forward and screen-space passes.
use super::*;
use crate::capabilities::{
    AmbientOcclusionMethod::{ScreenSpace, Traced},
    AmbientOcclusionRequest::{Off, Radius},
    DeviceProfile, RayStructureSelection,
};
use glam::{Mat4, Vec2, Vec3};

const EXTENT: u32 = 128;
const RADIUS: f32 = 0.8;
const BOX: Vec3 = Vec3::new(0.45, 0.45, 0.0);

fn cube(slot: u32, center: Vec3, half: Vec3) -> InstanceRecord {
    let mut record = InstanceRecord::identity(slot, 0);
    for axis in 0..3 {
        record.current[axis][axis] = half[axis];
        record.normal[axis][axis] = half[axis].recip();
    }
    record.current[3][..3].copy_from_slice(&center.to_array());
    record.previous = record.current;
    record
}

fn scene() -> SyntheticScene {
    let mut scene = SyntheticScene::grid(2).unwrap();
    scene.view = SyntheticView::perspective(
        [2.3, 2.1, -3.3],
        [0.0, 0.25, 0.0],
        [0.0, 1.0, 0.0],
        0.85,
        1.0,
        0.05,
        50.0,
    )
    .unwrap();
    scene.instances = vec![
        cube(0, Vec3::new(0.0, -0.1, 0.0), Vec3::new(4.0, 0.1, 4.0)),
        cube(1, BOX, Vec3::new(0.35, 0.45, 0.35)),
    ];
    scene
}

fn light(sun: f64, sky: f64) -> FrameLighting {
    FrameLighting::Photometric(PhotometricEnvironment {
        toward_sun: [0.2, 1.0, -0.4],
        sun_lux: sun,
        sun_colour: [1.0; 3],
        ambient_lux: [sky; 3],
        background_radiance: [0.0; 3],
    })
}

struct Draw<'a> {
    gpu: &'a crate::test_device::Opened,
    scene: SyntheticScene,
    prepared: PreparedSynthetic,
    target: OffscreenTarget,
    readback: PixelReadback,
    light: FrameLighting,
}

impl<'a> Draw<'a> {
    fn new(
        gpu: &'a crate::test_device::Opened,
        scene: SyntheticScene,
        light: FrameLighting,
    ) -> Self {
        Self::with_source(gpu, scene, light, CaptureSource::Sdr)
    }

    fn with_source(
        gpu: &'a crate::test_device::Opened,
        scene: SyntheticScene,
        light: FrameLighting,
        source: CaptureSource,
    ) -> Self {
        let prepared = pollster::block_on(PreparedSynthetic::prepare_with_capabilities(
            &gpu.capabilities,
            &gpu.queue,
            &scene,
            light,
            1.0,
        ))
        .unwrap();
        let target =
            OffscreenTarget::with_capture_source(&gpu.device, &prepared, EXTENT, EXTENT, source)
                .unwrap();
        let readback = target.readback(&gpu.device);
        Self {
            gpu,
            scene,
            prepared,
            target,
            readback,
            light,
        }
    }

    fn frame(&mut self, capture: bool) -> Vec<u8> {
        let generation = self.gpu.capabilities.generation();
        self.prepared
            .update_frame(
                &self.gpu.queue,
                &mut self.target,
                &self.scene,
                self.light,
                1.0,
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

    fn settled(&mut self) -> Vec<u8> {
        for _ in 0..SCREEN_OCCLUSION_SETTLE_FRAMES {
            self.frame(false);
        }
        self.frame(true)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "fixture projects inside the draw"
)]
fn sample(view: &SyntheticView, bytes: &[u8], point: Vec3) -> u8 {
    let clip = Mat4::from_cols_array_2d(&view.view_proj_columns()) * point.extend(1.0);
    let x = ((0.5 + 0.5 * clip.x / clip.w) * EXTENT as f32) as usize;
    let y = ((0.5 - 0.5 * clip.y / clip.w) * EXTENT as f32) as usize;
    bytes[(y * EXTENT as usize + x) * 4]
}

fn portable(test: &str) -> Option<crate::test_device::Opened> {
    crate::test_device::open(
        test,
        Some(wgpu::Backend::Metal),
        DeviceProfile::Portable,
        &support::NO_FEATURES,
    )
}

#[test]
fn screen_occlusion_gpu_off_creates_only_ordinary_resources_with_screen_reflection_gpu() {
    use thrum_test_support::creation_trace::{Creations, with_default};

    let Some(gpu) = portable("off preparation creation events") else {
        return;
    };
    let creations = Creations::default();
    let off = with_default(&creations.dispatch(), || {
        Draw::new(&gpu, scene(), sky_light())
    });
    assert_method_passes(&off, false, false);
    let calls = creations.on(std::thread::current().id());
    let textures = calls
        .iter()
        .filter(|event| event.starts_with("Device::create_texture"))
        .count();
    let compute = calls
        .iter()
        .filter(|&&event| event == "Device::create_compute_pipeline")
        .count();
    // The ordinary fixture prepares four scene textures and six target
    // attachments. Its two compute pipelines prepare the scene and target.
    // The trace counts each call, including a create followed by a drop.
    assert_eq!(
        (textures, compute),
        (10, 2),
        "ordinary target creation events: {calls:?}"
    );
    let report = gpu.capabilities.site().ledger().report();
    assert!(
        report
            .named_pipelines
            .keys()
            .all(|label| !label.contains("occlusion")
                && !label.contains("reflection")
                && !label.starts_with("ambient ")),
        "off preparation created an occlusion or reflection pipeline: {:?}",
        report.named_pipelines
    );
    screen_reflection_gpu::run_all();
}

#[test]
fn screen_occlusion_gpu_draws_contact_and_preserves_open_ground_with_screen_bounce_gpu() {
    screen_bounce_gpu::verify_contacts();
    let Some(gpu) = portable("screen-space occlusion contact") else {
        return;
    };
    let sky = light(0.0, 2.0);
    let mut scene = scene();
    let mut off = Draw::new(&gpu, scene.clone(), sky);
    let open = off.frame(true);
    scene.ambient_occlusion = Radius {
        metres: RADIUS,
        preferred: Traced,
    };
    let mut on = Draw::new(&gpu, scene.clone(), sky);
    assert_eq!(
        on.prepared.ambient_occlusion_selection().method,
        Some(ScreenSpace)
    );
    assert_eq!(
        on.prepared.ambient_occlusion_selection().fallback,
        Some(RayStructureSelection::MissingRayQuery)
    );
    assert_eq!(on.frame(true), open, "first frame has no occlusion history");
    let settled = on.settled();
    let contact = Vec3::new(0.45, 0.0, -0.43);
    let face = Vec3::new(0.45, 0.10, -0.35);
    let untouched = Vec3::new(-1.6, 0.0, 0.5);
    for point in [contact, face, untouched] {
        println!(
            "{point:?} off {} on {}",
            sample(&scene.view, &open, point),
            sample(&scene.view, &settled, point)
        );
    }
    assert!(
        sample(&scene.view, &open, contact).saturating_sub(sample(&scene.view, &settled, contact))
            >= 2
    );
    assert!(
        sample(&scene.view, &open, face).saturating_sub(sample(&scene.view, &settled, face)) >= 2
    );
    assert!(
        sample(&scene.view, &open, untouched).abs_diff(sample(&scene.view, &settled, untouched))
            <= 1
    );
}

#[test]
fn screen_occlusion_gpu_leaves_direct_sun_bytes_equal_with_translucent_closure_gpu() {
    translucent_closure_gpu::verify();
    let Some(gpu) = portable("screen-space occlusion direct light") else {
        return;
    };
    let sun = light(8_000.0, 0.0);
    let mut scene = scene();
    let mut off = Draw::new(&gpu, scene.clone(), sun);
    scene.ambient_occlusion = Radius {
        metres: RADIUS,
        preferred: ScreenSpace,
    };
    let mut on = Draw::new(&gpu, scene, sun);
    assert_eq!(off.frame(true), on.settled());
    assert_eq!(off.prepared.ambient_occlusion_selection().requested, Off);
}

fn request(metres: f32) -> crate::capabilities::AmbientOcclusionRequest {
    Radius {
        metres,
        preferred: ScreenSpace,
    }
}

fn contact() -> Vec3 {
    Vec3::new(0.45, 0.0, -0.43)
}

fn open_ground() -> Vec3 {
    Vec3::new(-1.6, 0.0, 0.5)
}

fn sky_light() -> FrameLighting {
    light(0.0, 2.0)
}

/// A box 0.2 m from the eye, 0.4 m in front of a wall: something that floats there darkens the wall
/// beside it, and something in the player's hand does not.
fn leaves_the_wall_behind_a_held_thing_clean(gpu: &crate::test_device::Opened) {
    let mut scene = scene();
    scene.instances = vec![
        cube(0, Vec3::new(0.0, 0.0, 0.1), Vec3::new(4.0, 4.0, 0.1)),
        cube(1, Vec3::new(0.06, 0.0, -0.4), Vec3::splat(0.03)),
    ];
    scene.view = SyntheticView::perspective(
        [0.0, 0.0, -0.6],
        [0.0; 3],
        [0.0, 1.0, 0.0],
        0.85,
        1.0,
        0.003,
        50.0,
    )
    .unwrap();
    let beside = Vec3::new(0.01, 0.0, 0.0);
    let clean = Draw::new(gpu, scene.clone(), sky_light()).frame(true);
    scene.ambient_occlusion = request(RADIUS);
    let floating = Draw::new(gpu, scene.clone(), sky_light()).settled();
    scene.view = scene.view.with_hand(0.3);
    let held = Draw::new(gpu, scene.clone(), sky_light()).settled();
    let [clean, floating, held] =
        [&clean, &floating, &held].map(|bytes| sample(&scene.view, bytes, beside));
    println!("A wall behind a box: off {clean}, floating {floating}, held {held}");
    assert!(clean.saturating_sub(floating) >= 2);
    assert!(clean.abs_diff(held) <= 1);
}

#[test]
fn screen_occlusion_gpu_respects_radius_and_leaves_an_empty_plane_equal() {
    let Some(gpu) = portable("screen-space occlusion radius") else {
        return;
    };
    leaves_the_wall_behind_a_held_thing_clean(&gpu);
    let mut scene = scene();
    let point = Vec3::new(0.45, 0.0, -0.60);
    let reference = Draw::new(&gpu, scene.clone(), sky_light()).frame(true);
    scene.ambient_occlusion = request(0.15);
    let small = Draw::new(&gpu, scene.clone(), sky_light()).settled();
    scene.ambient_occlusion = request(RADIUS);
    let large = Draw::new(&gpu, scene.clone(), sky_light()).settled();
    let [reference, small, large] =
        [&reference, &small, &large].map(|bytes| sample(&scene.view, bytes, point));
    println!("Receiver 0.25 m beyond the box: off {reference}, 0.15 m {small}, 0.8 m {large}");
    assert!(small.abs_diff(reference) <= 1);
    assert!(reference.saturating_sub(large) >= 2);

    scene.instances[1].deactivate();
    let plane = Draw::new(&gpu, scene.clone(), sky_light()).settled();
    scene.ambient_occlusion = Off;
    let plane_off = Draw::new(&gpu, scene, sky_light()).frame(true);
    let worst = plane
        .iter()
        .zip(&plane_off)
        .enumerate()
        .max_by_key(|&(_, (&a, &b))| a.abs_diff(b))
        .unwrap();
    println!("Empty plane largest difference: {worst:?}");
    assert!(
        plane
            .iter()
            .zip(plane_off)
            .all(|(&a, b)| a.abs_diff(b) <= 1)
    );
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

fn assert_method_passes(draw: &Draw<'_>, screen: bool, traced: bool) {
    let graph = draw.prepared.graph(&draw.target, false).unwrap();
    for (pass, should_record) in [
        ("screen-space occlusion gather", screen),
        ("traced ambient visibility", traced),
        ("ambient receiver raster", traced),
    ] {
        assert_eq!(
            graph.pass_names().filter(|name| *name == pass).count(),
            usize::from(should_record),
            "{pass}"
        );
    }
    assert_eq!(draw.target.screen_occlusion.is_some(), screen);
    assert_eq!(draw.target.ambient.is_some(), traced);
}

#[test]
fn screen_occlusion_gpu_candidate_fallback_draws_on_both_recipes_with_probe_volume_lifecycle_gpu() {
    probe_volume_gpu::verify_lifecycle();
    let Some(portable) = portable("screen-space admission fallbacks") else {
        return;
    };
    let mut missing = portable;
    let mut rays = ray_device(&missing.gpu, 2);
    let off_scene = scene();
    let mut off = Draw::new(&missing, off_scene.clone(), sky_light());
    let reference = off.frame(true);
    assert_method_passes(&off, false, false);
    drop(off);
    missing.capabilities = missing
        .capabilities
        .with_recipe_override("apple-tile")
        .unwrap();
    let mut traced_scene = off_scene;
    traced_scene.ambient_occlusion = Radius {
        metres: RADIUS,
        preferred: Traced,
    };
    let make_check = |gpu: &crate::test_device::Opened, reason| {
        let mut draw = Draw::new(gpu, traced_scene.clone(), sky_light());
        let selection = draw.prepared.ambient_occlusion_selection();
        assert_eq!(selection.radius, Some(RADIUS));
        assert_eq!(selection.requested, traced_scene.ambient_occlusion);
        assert_eq!(selection.method, Some(ScreenSpace));
        assert_eq!(selection.fallback, Some(reason));
        assert_method_passes(&draw, true, false);
        let pixels = draw.settled();
        assert!(
            sample(&traced_scene.view, &reference, contact()).saturating_sub(sample(
                &traced_scene.view,
                &pixels,
                contact()
            )) >= 2
        );
    };
    make_check(&missing, RayStructureSelection::MissingRayQuery);
    let apple = rays.capabilities.clone();
    rays.capabilities = apple.clone().with_recipe_override("portable").unwrap();
    make_check(&rays, RayStructureSelection::UnsupportedRecipe);
    rays.capabilities = apple.with_traced_pipeline_failure();
    make_check(&rays, RayStructureSelection::PreparationFailed);
}

#[test]
fn screen_occlusion_gpu_traced_history_reads_full_and_half_at_the_same_contact_with_probe_volume_gpu()
 {
    probe_volume_gpu::verify_volume();
    let Some(portable) = portable("shared ambient reader at traced history extents") else {
        return;
    };
    let ray = ray_device(&portable.gpu, 2);
    let mut scene = scene();
    let mut off = Draw::new(&ray, scene.clone(), sky_light());
    let reference = off.frame(true);
    scene.ambient_occlusion = Radius {
        metres: RADIUS,
        preferred: Traced,
    };
    let mut traced = Draw::new(&ray, scene.clone(), sky_light());
    assert_method_passes(&traced, false, true);
    for extent in [1, 2] {
        traced
            .prepared
            .set_ambient_extent_for_probe(extent)
            .unwrap();
        for _ in 0..16 {
            traced.frame(false);
        }
        let actual = traced.frame(true);
        let darkening = sample(&scene.view, &reference, contact()).saturating_sub(sample(
            &scene.view,
            &actual,
            contact(),
        ));
        println!("Traced extent {extent}: contact darkened {darkening} stored steps");
        assert!(darkening >= 2);
        assert!(
            sample(&scene.view, &reference, open_ground()).abs_diff(sample(
                &scene.view,
                &actual,
                open_ground()
            )) <= 1
        );
    }
}

#[test]
fn screen_occlusion_gpu_history_publishes_only_on_submit_and_clears_by_settle_length() {
    let Some(gpu) = portable("screen-space history submission and reset") else {
        return;
    };
    let mut scene = scene();
    let reference = Draw::new(&gpu, scene.clone(), sky_light()).frame(true);
    scene.ambient_occlusion = request(RADIUS);
    let mut draw = Draw::new(&gpu, scene.clone(), sky_light());
    let settled = draw.settled();
    assert!(
        sample(&scene.view, &reference, contact()).saturating_sub(sample(
            &scene.view,
            &settled,
            contact()
        )) >= 2
    );

    draw.scene.view = scene.view.with_history_reset(true);
    draw.prepared
        .update_frame(&gpu.queue, &mut draw.target, &draw.scene, draw.light, 1.0)
        .unwrap();
    let mut unsubmitted = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    draw.prepared
        .encode(
            &mut unsubmitted,
            gpu.capabilities.generation(),
            &draw.target,
            None,
        )
        .unwrap();
    drop(unsubmitted);
    draw.scene.view = scene.view;
    let after_drop = draw.frame(true);
    assert!(
        sample(&scene.view, &reference, contact()).saturating_sub(sample(
            &scene.view,
            &after_drop,
            contact()
        )) >= 2
    );

    draw.scene.view = scene.view.with_history_reset(true);
    assert_eq!(draw.frame(true), reference);
    draw.scene.view = scene.view;
    draw.settled();
    draw.scene.instances[1].deactivate();
    draw.prepared
        .upload_instances(&gpu.queue, &draw.scene.instances, &[1])
        .unwrap();
    let after_removal = draw.settled();
    draw.scene.ambient_occlusion = Off;
    let empty = Draw::new(&gpu, draw.scene.clone(), sky_light()).frame(true);
    assert!(
        sample(&scene.view, &after_removal, contact()).abs_diff(sample(
            &scene.view,
            &empty,
            contact()
        )) <= 1
    );

    let fresh = portable("screen-space history on a replaced device").unwrap();
    assert_eq!(Draw::new(&fresh, scene, sky_light()).frame(true), reference);
}

fn allocations(device: &wgpu::Device) -> [isize; 6] {
    let hal = device.get_internal_counters().hal;
    [
        hal.textures.read(),
        hal.texture_views.read(),
        hal.bind_groups.read(),
        hal.compute_pipelines.read(),
        hal.render_pipelines.read(),
        hal.buffers.read(),
    ]
}

fn projection(view: &SyntheticView) -> Mat4 {
    Mat4::from_cols_array_2d(&view.view_proj_columns())
}

fn fraction(view: &SyntheticView, point: Vec3) -> Vec2 {
    projection(view).project_point3(point).truncate() * Vec2::new(0.5, -0.5) + Vec2::splat(0.5)
}

fn unconverted_patch(view: &SyntheticView, contact: Vec3, previous: f32, current: f32) -> Vec3 {
    let wrong_fraction = fraction(view, contact) * (previous / current);
    assert!(wrong_fraction.cmpgt(Vec2::ZERO).all() && wrong_fraction.cmplt(Vec2::ONE).all());
    let clip = wrong_fraction * Vec2::new(2.0, -2.0) + Vec2::new(-1.0, 1.0);
    let point = projection(view).inverse().project_point3(clip.extend(0.02));
    let eye = Vec3::from_array(view.camera_position());
    let ray = point - eye;
    eye - ray * (eye.y / ray.y)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "fixture projects within the drawn rectangle"
)]
fn scene_linear_value(draw: &Draw<'_>, bytes: &[u8], point: Vec3) -> u16 {
    let view = &draw.prepared.view_sample;
    let [width, height] = view.render_scale().extent([EXTENT; 2]);
    let pixel = fraction(view, point) * Vec2::new(width as f32, height as f32)
        + Vec2::from_array(view.raster_jitter_pixels());
    let offset = (pixel.y as usize * EXTENT as usize + pixel.x as usize) * 8;
    // Nonnegative half-float words are ordered by radiance.
    u16::from_le_bytes(bytes[offset..offset + 2].try_into().unwrap())
}

#[test]
fn screen_occlusion_gpu_scale_steps_preserve_contacts_and_allocate_nothing() {
    let Some(gpu) = portable("screen-space history through render scale steps") else {
        return;
    };
    let mut scene = scene();
    let view = scene.view.with_reconstruction(true);
    scene.view = view;
    let mut off = Draw::with_source(&gpu, scene.clone(), sky_light(), CaptureSource::SceneLinear);
    let radius = 0.62;
    scene.ambient_occlusion = request(radius);
    let mut draw = Draw::with_source(&gpu, scene, sky_light(), CaptureSource::SceneLinear);
    draw.settled();
    off.settled();
    let before = allocations(&gpu.device);
    let mut previous = RenderScale::Native;
    for (scale, quality) in [(RenderScale::Percent67, 0), (RenderScale::Native, 2)] {
        for arm in [&mut off, &mut draw] {
            arm.scene.view = view.with_render_scale(scale);
        }
        draw.prepared
            .set_ambient_quality(screen_occlusion::QUALITY, quality)
            .unwrap()
            .unwrap();
        draw.prepared.commit_ambient_quality();
        let control = off.frame(true);
        let actual = draw.frame(true);
        let width = |scale: RenderScale| scale.extent([EXTENT; 2])[0] as f32;
        // At the upscale, use the near right corner. Its wrong address
        // lands past the box's projected edge rather than on its face.
        let contact_point = if scale == RenderScale::Native {
            Vec3::new(0.83, 0.0, -0.43)
        } else {
            contact()
        };
        let wrong = unconverted_patch(&view, contact_point, width(previous), width(scale));
        let distance = ((wrong - BOX).abs() - Vec3::new(0.35, 0.45, 0.35))
            .max(Vec3::ZERO)
            .length();
        assert!(
            distance > 2.0 * radius,
            "{wrong:?} is only {distance} m from the box"
        );
        println!("At {scale:?} the wrong-address patch is {wrong:?}, {distance} m from the box");
        assert!(
            scene_linear_value(&off, &control, contact_point).saturating_sub(scene_linear_value(
                &draw,
                &actual,
                contact_point
            )) >= 2
        );
        assert!(
            scene_linear_value(&off, &control, wrong)
                .abs_diff(scene_linear_value(&draw, &actual, wrong))
                <= 1
        );
        previous = scale;
    }
    assert_eq!(allocations(&gpu.device), before);
}

#[test]
fn screen_occlusion_gpu_does_not_fill_the_depth_behind_a_thin_post() {
    let Some(gpu) = portable("screen-space thin occluder") else {
        return;
    };
    let mut scene = SyntheticScene::grid(2).unwrap();
    scene.view = SyntheticView::perspective(
        [0.95, 1.15, -3.2],
        [0.0, 1.15, 0.7],
        [0.0, 1.0, 0.0],
        0.75,
        1.0,
        0.05,
        30.0,
    )
    .unwrap();
    scene.instances[0] = cube(0, Vec3::new(0.0, 1.5, 0.85), Vec3::new(2.0, 1.5, 0.15));
    let post = |center_z| cube(1, Vec3::new(0.0, 1.2, center_z), Vec3::new(0.09, 1.2, 0.05));
    scene.instances[1] = post(0.35);
    scene.ambient_occlusion = request(RADIUS);
    let thin = Draw::new(&gpu, scene.clone(), sky_light()).settled();
    scene.instances[1] = cube(1, Vec3::new(0.0, 1.2, 0.51), Vec3::new(0.09, 1.2, 0.21));
    let solid = Draw::new(&gpu, scene.clone(), sky_light()).settled();
    // Both casters show the same front face. The wall just to the right
    // of it sees the block's side all the way back to the wall.
    let wall = Vec3::new(0.12, 1.15, 0.70);
    let thin_value = sample(&scene.view, &thin, wall);
    let solid_value = sample(&scene.view, &solid, wall);
    println!("Wall near the silhouette: thin {thin_value}, solid {solid_value}");
    assert!(thin_value.saturating_sub(solid_value) >= 2);

    scene.instances[1] = post(-1.25);
    let far = Draw::new(&gpu, scene.clone(), sky_light()).settled();
    let adjacent = Vec3::new(-0.71, 1.15, 0.70);
    let clear = Vec3::new(1.0, 1.15, 0.70);
    assert!(sample(&scene.view, &far, adjacent).abs_diff(sample(&scene.view, &far, clear)) <= 1);
}
