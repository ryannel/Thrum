//! LIGHTING WP2 on Metal: cascaded probe volume indirect lighting (WP2.2)
//! and lifecycle, admission, fallback, cut/teleport/device-replace, discard
//! and determinism (WP2.3).
use super::*;
use crate::capabilities::{
    AmbientOcclusionMethod::ScreenSpace, AmbientOcclusionRequest, DeviceProfile,
    GlobalIlluminationFallback, GlobalIlluminationMethod, GlobalIlluminationRequest, RayProvider,
    RayStructureSelection,
};
use glam::{Mat4, Vec3};

const EXTENT: u32 = 128;
const RADIUS: f32 = 2.0;
const SETTLE_FRAMES: u32 = 24;
const SUN_FOLLOW_FRAMES: u32 = 32;
/// Fixed display gain calibrated for 100,000 lux noon sunlight so all indirect
/// comparisons (open ground, closed box, doorway, roof underside, horizon Sun)
/// share one linear exposure scale without auto-exposure masking changes.
const TEST_EXPOSURE: f32 = 1.0 / 25_000.0;

const WHITE: [f32; 4] = [0.85, 0.85, 0.85, 1.0];
const BLACK: [f32; 4] = [0.03, 0.03, 0.03, 1.0];
const RED: [f32; 4] = [0.82, 0.10, 0.08, 1.0];
const GREY: [f32; 4] = [0.252, 0.252, 0.252, 1.0];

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

fn sky_light(sun_dir: Vec3, eye_y: f32) -> FrameLighting {
    FrameLighting::Atmosphere(
        AtmosphereFrame::new(
            sun_dir.normalize().to_array(),
            100_000.0,
            [1.0; 3],
            eye_y,
            1,
        )
        .expect("valid atmosphere frame"),
    )
}

fn noon_sun() -> Vec3 {
    Vec3::new(0.25, 0.94, 0.22).normalize()
}

fn horizon_sun() -> Vec3 {
    Vec3::new(0.99, 0.04, 0.12).normalize()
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

fn portable_device(test: &str) -> Option<crate::test_device::Opened> {
    crate::test_device::open(
        test,
        Some(wgpu::Backend::Metal),
        DeviceProfile::Portable,
        &support::NO_FEATURES,
    )
}

struct Draw<'a> {
    gpu: &'a crate::test_device::Opened,
    scene: SyntheticScene,
    lighting: FrameLighting,
    prepared: PreparedSynthetic,
    target: OffscreenTarget,
    readback: PixelReadback,
}

impl<'a> Draw<'a> {
    fn new(
        gpu: &'a crate::test_device::Opened,
        scene: SyntheticScene,
        lighting: FrameLighting,
    ) -> Self {
        Self::with_caps(gpu, &gpu.capabilities, scene, lighting)
    }

    fn with_caps(
        gpu: &'a crate::test_device::Opened,
        caps: &DeviceCapabilities,
        scene: SyntheticScene,
        lighting: FrameLighting,
    ) -> Self {
        let prepared = pollster::block_on(PreparedSynthetic::prepare_with_capabilities(
            caps,
            &gpu.queue,
            &scene,
            lighting,
            TEST_EXPOSURE,
        ))
        .expect("prepare probe scene");
        let target = OffscreenTarget::with_capture_source(
            &gpu.device,
            &prepared,
            EXTENT,
            EXTENT,
            CaptureSource::Sdr,
        )
        .expect("offscreen target");
        let readback = target.readback(&gpu.device);
        Self {
            gpu,
            scene,
            lighting,
            prepared,
            target,
            readback,
        }
    }

    fn frame(&mut self, capture: bool) -> Vec<u8> {
        let generation = self.prepared.capabilities().generation();
        self.prepared
            .update_frame(
                &self.gpu.queue,
                &mut self.target,
                &self.scene,
                self.lighting,
                TEST_EXPOSURE,
            )
            .expect("update_frame");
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
                .expect("encode_with_readback");
        } else {
            self.prepared
                .encode(&mut encoder, generation, &self.target, None)
                .expect("encode");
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
                timeout: Some(std::time::Duration::from_secs(10)),
            })
            .expect("poll Metal");
        self.readback.try_collect(generation).unwrap().unwrap()
    }

    /// Run `update_frame` and encode without submitting or calling `commit_frame` (discarded frame).
    fn discard_frame(&mut self) {
        let generation = self.prepared.capabilities().generation();
        self.prepared
            .update_frame(
                &self.gpu.queue,
                &mut self.target,
                &self.scene,
                self.lighting,
                TEST_EXPOSURE,
            )
            .expect("update_frame discarded");
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.prepared
            .encode(&mut encoder, generation, &self.target, None)
            .expect("encode discarded");
        drop(encoder);
    }

    fn settle(&mut self, frames: u32) -> Vec<u8> {
        for _ in 0..frames {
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
fn rgb(view: &SyntheticView, bytes: &[u8], point: Vec3) -> [u8; 3] {
    let clip = Mat4::from_cols_array_2d(&view.view_proj_columns()) * point.extend(1.0);
    let x = (((0.5 + 0.5 * clip.x / clip.w) * EXTENT as f32) as usize).min(EXTENT as usize - 1);
    let y = (((0.5 - 0.5 * clip.y / clip.w) * EXTENT as f32) as usize).min(EXTENT as usize - 1);
    let at = (y * EXTENT as usize + x) * 4;
    [bytes[at], bytes[at + 1], bytes[at + 2]]
}

fn srgb_to_linear(c: u8) -> f32 {
    let s = f32::from(c) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_lum([r, g, b]: [u8; 3]) -> f32 {
    0.2126 * srgb_to_linear(r) + 0.7152 * srgb_to_linear(g) + 0.0722 * srgb_to_linear(b)
}

fn redness([r, g, _]: [u8; 3]) -> i32 {
    i32::from(r) - i32::from(g)
}

fn base_scene(eye: [f32; 3], target: [f32; 3], probes: bool) -> SyntheticScene {
    let mut scene = SyntheticScene::grid(1).unwrap();
    scene.view =
        SyntheticView::perspective(eye, target, [0.0, 1.0, 0.0], 0.9, 1.0, 0.05, 80.0).unwrap();
    scene.sun_shadows = true;
    scene.ambient_occlusion = AmbientOcclusionRequest::Radius {
        metres: RADIUS,
        preferred: ScreenSpace,
    };
    scene.global_illumination = if probes {
        GlobalIlluminationRequest::Probes { reach: RADIUS }
    } else {
        GlobalIlluminationRequest::Off
    };
    scene
}

/// 4m x 4m x 4m box centred on x=0, z=0, floor at y=0, ceiling at y=4.
/// When `doorway` is true, the +z wall has a 2m wide x 2.6m tall opening.
fn box_scene(doorway: bool, probes: bool) -> SyntheticScene {
    let eye = if doorway {
        [-1.3, 1.8, 0.8]
    } else {
        [-1.3, 1.8, 1.2]
    };
    let mut scene = base_scene(eye, [0.0, 0.0, -0.3], probes);
    scene.materials = vec![MaterialRecord {
        base_rgba: WHITE,
        ..Default::default()
    }];
    let mut instances = vec![
        // Floor (large enough to extend outside the doorway into the Sun)
        cube(0, 0, Vec3::new(0.0, -0.2, 2.0), Vec3::new(12.0, 0.2, 12.0)),
        // Roof at y = 4.0
        cube(1, 0, Vec3::new(0.0, 4.2, 0.0), Vec3::new(2.4, 0.2, 2.4)),
        // Left wall (x = -2)
        cube(2, 0, Vec3::new(-2.2, 2.0, 0.0), Vec3::new(0.2, 2.2, 2.4)),
        // Right wall (x = +2)
        cube(3, 0, Vec3::new(2.2, 2.0, 0.0), Vec3::new(0.2, 2.2, 2.4)),
        // Back wall (z = -2)
        cube(4, 0, Vec3::new(0.0, 2.0, -2.2), Vec3::new(2.4, 2.2, 0.2)),
    ];
    if doorway {
        // Front wall (z = +2) split into left jamb, right jamb, and lintel above y = 2.6
        instances.push(cube(
            5,
            0,
            Vec3::new(-1.6, 2.0, 2.2),
            Vec3::new(0.6, 2.2, 0.2),
        ));
        instances.push(cube(
            6,
            0,
            Vec3::new(1.6, 2.0, 2.2),
            Vec3::new(0.6, 2.2, 0.2),
        ));
        instances.push(cube(
            7,
            0,
            Vec3::new(0.0, 3.3, 2.2),
            Vec3::new(1.0, 0.7, 0.2),
        ));
    } else {
        // Solid front wall (z = +2)
        instances.push(cube(
            5,
            0,
            Vec3::new(0.0, 2.0, 2.2),
            Vec3::new(2.4, 2.2, 0.2),
        ));
    }
    scene.instances = instances;
    scene
}

/// Open ground with a white floor at y = 0 under open sky.
fn open_ground_scene(probes: bool) -> SyntheticScene {
    let mut scene = base_scene([-1.3, 1.8, 1.2], [0.0, 0.0, -0.3], probes);
    scene.materials = vec![MaterialRecord {
        base_rgba: WHITE,
        ..Default::default()
    }];
    scene.instances = vec![cube(
        0,
        0,
        Vec3::new(0.0, -0.2, 0.0),
        Vec3::new(12.0, 0.2, 12.0),
    )];
    scene
}

/// Off-screen sunlit wall behind the camera (+z = +1.8, facing -z) beside a shaded white floor.
/// A blocker high on -z shades the floor at (0, 0, -0.8) from direct Sun while leaving the
/// wall behind the camera brightly lit by the Sun coming from -z.
fn offscreen_wall_scene(wall_color: [f32; 4]) -> SyntheticScene {
    let mut scene = base_scene([0.0, 1.5, 0.2], [0.0, 0.0, -1.8], true);
    scene.materials = vec![
        MaterialRecord {
            base_rgba: WHITE,
            ..Default::default()
        },
        MaterialRecord {
            base_rgba: wall_color,
            ..Default::default()
        },
    ];
    scene.instances = vec![
        // White floor
        cube(0, 0, Vec3::new(0.0, -0.2, 0.0), Vec3::new(10.0, 0.2, 10.0)),
        // Tall sunlit red/grey wall behind the camera at z = +1.6 (completely off screen!)
        cube(1, 1, Vec3::new(0.0, 2.5, 1.6), Vec3::new(6.0, 2.5, 0.2)),
        // Overhead awning shading the floor in front of the camera from direct Sun
        cube(2, 0, Vec3::new(0.0, 3.6, -2.0), Vec3::new(5.0, 0.2, 2.2)),
    ];
    scene
}

/// Roof at y = 3.0 above a sunlit floor (white vs black); camera looks up at the roof underside.
fn roof_underside_scene(floor_color: [f32; 4]) -> SyntheticScene {
    let mut scene = base_scene([0.0, 1.0, 3.2], [0.0, 3.0, 0.0], true);
    scene.materials = vec![
        MaterialRecord {
            base_rgba: WHITE,
            ..Default::default()
        },
        MaterialRecord {
            base_rgba: floor_color,
            ..Default::default()
        },
    ];
    scene.instances = vec![
        // Large sunlit floor at y = 0
        cube(0, 1, Vec3::new(0.0, -0.2, 0.0), Vec3::new(14.0, 0.2, 14.0)),
        // Roof slab at y = 3.0 (underside at y = 2.8)
        cube(1, 0, Vec3::new(0.0, 3.0, 0.0), Vec3::new(3.0, 0.2, 2.5)),
    ];
    scene
}

/// WP2.2: closed box dark, doorway brighter than back wall and closed box,
/// off-screen red wall tint, roof underside over white vs black floor,
/// moving Sun convergence, and absent-probes ray hit byte equality.
pub(super) fn verify_volume() {
    let Some(base) = portable_device("probe volume WP2.2") else {
        return;
    };
    let gpu = ray_device(&base.gpu, 10);
    if gpu.capabilities.resolve_ray_structure(true) != RayStructureSelection::Enabled {
        return;
    }

    // 1. Open ground vs closed 4m box under noon Sun.
    let noon = sky_light(noon_sun(), 1.8);
    let mut open_draw = Draw::new(&gpu, open_ground_scene(true), noon);
    assert_eq!(
        open_draw.prepared.global_illumination_selection().method,
        Some(GlobalIlluminationMethod::Probes)
    );
    assert_eq!(
        open_draw
            .prepared
            .global_illumination_selection()
            .ray_provider,
        Some(RayProvider::Hardware)
    );
    assert!(open_draw.prepared.probe_volume_stats().is_some());
    let open_bytes = open_draw.settle(SETTLE_FRAMES);
    let open_rgb = rgb(&open_draw.scene.view, &open_bytes, Vec3::new(0.0, 0.0, 0.0));
    let open_lum = linear_lum(open_rgb);

    let mut closed_draw = Draw::new(&gpu, box_scene(false, true), noon);
    let closed_bytes = closed_draw.settle(SETTLE_FRAMES);
    let closed_rgb = rgb(
        &closed_draw.scene.view,
        &closed_bytes,
        Vec3::new(0.0, 0.0, 0.0),
    );
    let closed_lum = linear_lum(closed_rgb);
    println!(
        "WP2.2 closed box vs open ground: open {open_rgb:?} (lum {open_lum:.4}), closed {closed_rgb:?} (lum {closed_lum:.4})"
    );
    assert!(
        closed_lum < open_lum / 20.0,
        "closed box centre lum {closed_lum:.4} must be under 1/20 of open ground {open_lum:.4}"
    );

    // 2. Room with one doorway: brighter near doorway than at back wall, and both brighter than closed box.
    let door_sun = sky_light(Vec3::new(0.15, 0.65, 0.74), 1.8);
    let mut room_draw = Draw::new(&gpu, box_scene(true, true), door_sun);
    let room_bytes = room_draw.settle(SETTLE_FRAMES);
    let near_door = rgb(&room_draw.scene.view, &room_bytes, Vec3::new(0.0, 0.0, 0.6));
    let back_wall = rgb(
        &room_draw.scene.view,
        &room_bytes,
        Vec3::new(0.0, 0.0, -1.6),
    );
    let near_lum = linear_lum(near_door);
    let back_lum = linear_lum(back_wall);
    println!(
        "WP2.2 room doorway: near_door {near_door:?} ({near_lum:.4}), back_wall {back_wall:?} ({back_lum:.4}), closed ({closed_lum:.4})"
    );
    assert!(
        near_lum > back_lum,
        "near doorway ({near_lum:.4}) must be brighter than back wall ({back_lum:.4})"
    );
    assert!(
        near_lum > closed_lum * 2.0,
        "room near doorway ({near_lum:.4}) must be brighter than closed box ({closed_lum:.4})"
    );

    // 3. Off-screen red wall vs grey wall behind the camera.
    let wall_sun = sky_light(Vec3::new(0.0, 0.45, -0.89), 1.5);
    let mut red_draw = Draw::new(&gpu, offscreen_wall_scene(RED), wall_sun);
    let red_bytes = red_draw.settle(SETTLE_FRAMES);
    let mut grey_draw = Draw::new(&gpu, offscreen_wall_scene(GREY), wall_sun);
    let grey_bytes = grey_draw.settle(SETTLE_FRAMES);
    let red_floor = rgb(&red_draw.scene.view, &red_bytes, Vec3::new(0.0, 0.0, -0.8));
    let grey_floor = rgb(
        &grey_draw.scene.view,
        &grey_bytes,
        Vec3::new(0.0, 0.0, -0.8),
    );
    println!(
        "WP2.2 offscreen wall bounce: red_floor {red_floor:?} (r-g {}), grey_floor {grey_floor:?} (r-g {})",
        redness(red_floor),
        redness(grey_floor)
    );
    assert!(
        redness(red_floor) > redness(grey_floor),
        "floor beside off-screen red wall ({red_floor:?}) must be redder than grey ({grey_floor:?})"
    );

    // 4. Porch roof underside 3 m above white floor vs black floor.
    let roof_sun = sky_light(Vec3::new(0.3, 0.6, 0.74), 1.0);
    let mut white_roof = Draw::new(&gpu, roof_underside_scene(WHITE), roof_sun);
    let white_roof_bytes = white_roof.settle(SETTLE_FRAMES);
    let mut black_roof = Draw::new(&gpu, roof_underside_scene(BLACK), roof_sun);
    let black_roof_bytes = black_roof.settle(SETTLE_FRAMES);
    let over_white = rgb(
        &white_roof.scene.view,
        &white_roof_bytes,
        Vec3::new(0.0, 2.8, 0.0),
    );
    let over_black = rgb(
        &black_roof.scene.view,
        &black_roof_bytes,
        Vec3::new(0.0, 2.8, 0.0),
    );
    let over_white_lum = linear_lum(over_white);
    let over_black_lum = linear_lum(over_black);
    println!(
        "WP2.2 roof underside: over_white {over_white:?} ({over_white_lum:.4}), over_black {over_black:?} ({over_black_lum:.4})"
    );
    assert!(
        over_white_lum > over_black_lum * 1.5,
        "roof underside over white floor ({over_white_lum:.4}) must be brighter than over black ({over_black_lum:.4})"
    );

    // 5. Moving Sun from noon to horizon: roof underside far field follows within SUN_FOLLOW_FRAMES.
    white_roof.lighting = sky_light(horizon_sun(), 1.0);
    let dusk_bytes = white_roof.settle(SUN_FOLLOW_FRAMES);
    let dusk_roof = rgb(
        &white_roof.scene.view,
        &dusk_bytes,
        Vec3::new(0.0, 2.8, 0.0),
    );
    let dusk_lum = linear_lum(dusk_roof);
    println!(
        "WP2.2 Sun noon -> horizon ({SUN_FOLLOW_FRAMES} frames): noon {over_white:?} ({over_white_lum:.4}), horizon {dusk_roof:?} ({dusk_lum:.4})"
    );
    assert!(
        dusk_lum < over_white_lum * 0.5,
        "far field after moving Sun to horizon ({dusk_lum:.4}) must drop well below noon ({over_white_lum:.4})"
    );

    // 6. Scene without probes: TracedReflectionView returns identical bytes with no probe resources.
    let mut ref_a = open_ground_scene(false);
    ref_a.ray_hit_radiance = true;
    ref_a.view = ref_a
        .view
        .with_display_overlay(DisplayOverlay::TracedReflection);
    let mut draw_a = Draw::new(&gpu, ref_a.clone(), noon);
    assert!(draw_a.prepared.probe_volume_stats().is_none());
    let bytes_a = draw_a.frame(true);
    let mut draw_b = Draw::new(&gpu, ref_a, noon);
    let bytes_b = draw_b.frame(true);
    assert_eq!(
        bytes_a, bytes_b,
        "scene without probes ray-hit bytes must match"
    );
}

/// WP2.3: absent probes create nothing, unadmitted recipes/features/contributions fall back to
/// Screen with reason, preparation failure drops candidate and prepares at Screen, camera cut /
/// teleport / replaced device never read black, discarded frame commits nothing, and two fixed
/// runs produce identical bytes.
pub(super) fn verify_lifecycle() {
    let Some(portable) = portable_device("probe volume WP2.3") else {
        return;
    };
    let gpu = ray_device(&portable.gpu, 20);
    if gpu.capabilities.resolve_ray_structure(true) != RayStructureSelection::Enabled {
        return;
    }
    let noon = sky_light(noon_sun(), 1.8);

    // 1. Scene without Probes creates nothing of the probe volume and draws identical bytes.
    let mut off_scene = open_ground_scene(false);
    off_scene.global_illumination = GlobalIlluminationRequest::Off;
    let mut off_a = Draw::new(&gpu, off_scene.clone(), noon);
    assert!(off_a.prepared.probe_volume_stats().is_none());
    assert_eq!(off_a.prepared.global_illumination_selection().method, None);
    let off_bytes_a = off_a.frame(true);
    let mut off_b = Draw::new(&gpu, off_scene, noon);
    let off_bytes_b = off_b.frame(true);
    assert_eq!(off_bytes_a, off_bytes_b);

    // 2a. Portable recipe resolves Probes -> Screen with UnsupportedRecipe and still draws.
    {
        let portable_caps = gpu
            .capabilities
            .clone()
            .with_recipe_override("portable")
            .unwrap();
        let mut draw = Draw::with_caps(&gpu, &portable_caps, open_ground_scene(true), noon);
        let sel = draw.prepared.global_illumination_selection();
        assert_eq!(sel.method, Some(GlobalIlluminationMethod::Screen));
        assert_eq!(
            sel.fallback,
            Some(GlobalIlluminationFallback::RayStructure(
                RayStructureSelection::UnsupportedRecipe
            ))
        );
        assert!(draw.prepared.probe_volume_stats().is_none());
        let bytes = draw.frame(true);
        assert!(bytes.iter().any(|&b| b != 0));
    }

    // 2b. Device generation without ray queries resolves Probes -> Screen with MissingRayQuery.
    {
        let no_ray_caps = portable
            .capabilities
            .clone()
            .with_recipe_override("apple-tile")
            .unwrap();
        let mut draw = Draw::with_caps(&portable, &no_ray_caps, open_ground_scene(true), noon);
        let sel = draw.prepared.global_illumination_selection();
        assert_eq!(sel.method, Some(GlobalIlluminationMethod::Screen));
        assert_eq!(
            sel.fallback,
            Some(GlobalIlluminationFallback::RayStructure(
                RayStructureSelection::MissingRayQuery
            ))
        );
        assert!(draw.prepared.probe_volume_stats().is_none());
        let bytes = draw.frame(true);
        assert!(bytes.iter().any(|&b| b != 0));
    }

    // 2c. Contribution lacking candidate preparation resolves Probes -> Screen with UnsupportedContribution.
    {
        let prepared = pollster::block_on(PreparedSynthetic::prepare_candidate(
            &gpu.capabilities,
            &gpu.queue,
            &open_ground_scene(true),
            noon,
            1.0,
            None,
            None,
            RayStructureSelection::UnsupportedContribution,
        ))
        .expect("prepare with UnsupportedContribution");
        let sel = prepared.global_illumination_selection();
        assert_eq!(sel.method, Some(GlobalIlluminationMethod::Screen));
        assert_eq!(
            sel.fallback,
            Some(GlobalIlluminationFallback::RayStructure(
                RayStructureSelection::UnsupportedContribution
            ))
        );
        assert!(prepared.probe_volume_stats().is_none());
    }

    // 3. Probe candidate preparation failure drops candidate and prepares at Screen.
    {
        let failing_caps = gpu
            .capabilities
            .clone()
            .with_probe_volume_preparation_failure();
        let mut draw = Draw::with_caps(&gpu, &failing_caps, open_ground_scene(true), noon);
        let sel = draw.prepared.global_illumination_selection();
        assert_eq!(sel.method, Some(GlobalIlluminationMethod::Screen));
        assert_eq!(
            sel.fallback,
            Some(GlobalIlluminationFallback::RayStructure(
                RayStructureSelection::PreparationFailed
            ))
        );
        assert!(draw.prepared.probe_volume_stats().is_none());
        let bytes = draw.frame(true);
        assert!(bytes.iter().any(|&b| b != 0));
    }

    // 4. Camera cut, teleport > innermost grid (20 m), and replaced device: first frame is never black.
    {
        let mut draw = Draw::new(&gpu, open_ground_scene(true), noon);
        drop(draw.settle(12));

        // Camera cut
        draw.scene.view = draw.scene.view.with_history_reset(true);
        let after_cut = draw.frame(true);
        let cut_rgb = rgb(&draw.scene.view, &after_cut, Vec3::new(0.0, 0.0, 0.0));
        assert!(
            linear_lum(cut_rgb) > 0.05,
            "first frame after camera cut must not be black: {cut_rgb:?}"
        );
        draw.scene.view = draw.scene.view.with_history_reset(false);

        // Teleport 40 m (> 20 m innermost grid)
        let far_eye = [40.0, 1.8, 1.2];
        let far_target = [40.0, 0.0, -0.3];
        draw.scene.instances[0] =
            cube(0, 0, Vec3::new(40.0, -0.2, 0.0), Vec3::new(12.0, 0.2, 12.0));
        draw.scene.view =
            SyntheticView::perspective(far_eye, far_target, [0.0, 1.0, 0.0], 0.9, 1.0, 0.05, 80.0)
                .unwrap();
        let after_teleport = draw.frame(true);
        let tp_rgb = rgb(&draw.scene.view, &after_teleport, Vec3::new(40.0, 0.0, 0.0));
        assert!(
            linear_lum(tp_rgb) > 0.05,
            "first frame after teleport must not be black: {tp_rgb:?}"
        );

        // Replaced device (new generation)
        let gpu2 = ray_device(&portable.gpu, 25);
        let mut draw2 = Draw::new(&gpu2, open_ground_scene(true), noon);
        let first = draw2.frame(true);
        let first_rgb = rgb(&draw2.scene.view, &first, Vec3::new(0.0, 0.0, 0.0));
        assert!(
            linear_lum(first_rgb) > 0.05,
            "first frame after device replace must not be black: {first_rgb:?}"
        );
    }

    // 5. Discarded frame commits no probe update, and two fixed runs give identical bytes.
    {
        let mut run_a = Draw::new(&gpu, box_scene(true, true), noon);
        let mut run_b = Draw::new(&gpu, box_scene(true, true), noon);
        for _ in 0..8 {
            run_a.frame(false);
            run_b.frame(false);
        }
        // Discard a frame on run_b before submitting the 9th frame.
        run_b.discard_frame();
        let bytes_a = run_a.frame(true);
        let bytes_b = run_b.frame(true);
        assert_eq!(
            bytes_a, bytes_b,
            "discarded frame must commit no probe update and fixed runs must be byte-identical"
        );
    }
}
