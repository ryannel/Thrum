//! LIGHTING WP3.2 on Metal: thin translucent closure absent byte identity,
//! backlit Sun ratio matching the CPU evaluator, shadow from another card,
//! lamp behind the card, and probe-volume far-side indirect read at `-n`.

use super::*;
use crate::atmosphere::AtmosphereFrame;
use crate::capabilities::{DeviceProfile, GlobalIlluminationRequest};
use crate::synthetic::translucent::{
    ThinTranslucentSurface, direct_radiance, indirect_diffuse_radiance,
};
use glam::Vec3;

const EXTENT: u32 = 64;
const TEST_EXPOSURE: f32 = 1.0 / 25_000.0;
const PROBE_SETTLE_FRAMES: u32 = 12;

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

fn look_view(eye: Vec3, target: Vec3) -> SyntheticView {
    SyntheticView::perspective(
        eye.to_array(),
        target.to_array(),
        [0.0, 1.0, 0.0],
        0.9,
        1.0,
        0.1,
        200.0,
    )
    .expect("perspective view")
}

fn srgb_to_linear(channel: u8) -> f32 {
    let s = f32::from(channel) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

/// Average linear RGB over a small patch at the centre of the 64×64 image.
fn center_linear(pixels: &[u8]) -> [f32; 3] {
    let mut sum = [0.0_f64; 3];
    let mut count = 0_u32;
    for y in 24..40 {
        for x in 24..40 {
            let idx = (y * EXTENT + x) as usize * 4;
            for c in 0..3 {
                sum[c] += f64::from(srgb_to_linear(pixels[idx + c]));
            }
            count += 1;
        }
    }
    let inv = 1.0 / f64::from(count);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "averaged linear RGB in [0, 1] fits f32"
    )]
    [
        (sum[0] * inv) as f32,
        (sum[1] * inv) as f32,
        (sum[2] * inv) as f32,
    ]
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

fn render_frames(
    gpu: &crate::test_device::Opened,
    scene: &SyntheticScene,
    lighting: FrameLighting,
    exposure: f32,
    frames: u32,
) -> (Vec<u8>, String, bool) {
    let mut prepared = pollster::block_on(PreparedSynthetic::prepare_with_capabilities(
        &gpu.capabilities,
        &gpu.queue,
        scene,
        lighting,
        exposure,
    ))
    .expect("prepare translucent test scene");
    let source = prepared.surface.shader_source.clone();
    let probes = prepared.global_illumination_selection().probes();
    let mut target = OffscreenTarget::with_capture_source(
        &gpu.device,
        &prepared,
        EXTENT,
        EXTENT,
        CaptureSource::Sdr,
    )
    .expect("offscreen target");
    let mut readback = target.readback(&gpu.device);
    let generation = prepared.capabilities().generation();
    let mut pixels = Vec::new();
    for frame in 0..frames {
        let capture = frame + 1 == frames;
        prepared
            .update_frame(&gpu.queue, &mut target, scene, lighting, exposure)
            .expect("update_frame");
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        if capture {
            prepared
                .encode_with_readback(&mut encoder, generation, &target, None, &mut readback)
                .expect("encode_with_readback");
        } else {
            prepared
                .encode(&mut encoder, generation, &target, None)
                .expect("encode");
        }
        let index = gpu.queue.submit([encoder.finish()]);
        prepared.commit_frame();
        if capture {
            gpu.device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(index),
                    timeout: Some(std::time::Duration::from_secs(10)),
                })
                .expect("poll Metal");
            pixels = readback.try_collect(generation).unwrap().unwrap();
        }
    }
    (pixels, source, probes)
}

fn render_once(
    gpu: &crate::test_device::Opened,
    scene: &SyntheticScene,
    lighting: FrameLighting,
    exposure: f32,
) -> (Vec<u8>, String) {
    let (pixels, source, _) = render_frames(gpu, scene, lighting, exposure, 1);
    (pixels, source)
}

/// WP3.2 Metal verification: absent byte identity, Sun backlit ratio + shadow,
/// lamp behind card, and probe-volume far-side indirect read at `-n`.
#[expect(
    clippy::too_many_lines,
    reason = "runs the four WP3.2 Metal closure guards sequentially on one device"
)]
pub(super) fn verify() {
    let Some(gpu) = portable_device("translucent closure") else {
        return;
    };

    // 1. A scene with no translucent material composes no text for the closure and draws
    //    byte-for-byte identically to a baseline opaque scene.
    {
        let mut scene = SyntheticScene::grid(1).expect("grid");
        scene.view = look_view(Vec3::new(0.0, 1.5, 4.0), Vec3::new(0.0, 1.5, 0.0));
        scene.materials = vec![MaterialRecord {
            base_rgba: [0.5, 0.7, 0.3, 1.0],
            surface: [1.0, 0.65, 0.0, 1.0],
            ..MaterialRecord::default()
        }];
        scene.instances = vec![cube(
            0,
            0,
            Vec3::new(0.0, 1.5, 0.0),
            Vec3::new(1.5, 1.5, 0.005),
        )];
        let light = FrameLighting::Photometric(PhotometricEnvironment {
            toward_sun: [0.0, 0.3, 1.0],
            sun_lux: 20_000.0,
            sun_colour: [1.0; 3],
            ambient_lux: [4_000.0; 3],
            background_radiance: [0.0; 3],
        });
        let (a, src_a) = render_once(&gpu, &scene, light, TEST_EXPOSURE);
        let (b, src_b) = render_once(&gpu, &scene, light, TEST_EXPOSURE);
        assert!(
            !src_a.contains("direct_brdf_translucent"),
            "opaque scene must compose no translucent closure text"
        );
        assert_eq!(src_a, src_b);
        assert_eq!(a, b);
    }

    // 2. Thin card with the Sun behind it: brighter at transmission = 0.5 than at 0 by the
    //    closure's own ratio, and NOT brighter when inside another card's shadow.
    {
        let base = [0.45, 0.80, 0.25];
        let tc = [0.90, 0.85, 0.35];
        let sun_dir = Vec3::new(0.0, 0.15, -1.0).normalize();
        let sun_lux = 22_000.0_f32;
        let ambient_lux = 3_000.0_f32;
        let light = FrameLighting::Photometric(PhotometricEnvironment {
            toward_sun: [
                f64::from(sun_dir.x),
                f64::from(sun_dir.y),
                f64::from(sun_dir.z),
            ],
            sun_lux: f64::from(sun_lux),
            sun_colour: [1.0; 3],
            ambient_lux: [f64::from(ambient_lux); 3],
            background_radiance: [0.0; 3],
        });

        let make_card_scene = |transmission: f32, with_blocker: bool| {
            let mut scene = SyntheticScene::grid(1).expect("grid");
            scene.sun_shadows = true;
            scene.view = look_view(Vec3::new(0.0, 1.5, 4.0), Vec3::new(0.0, 1.5, 0.0));
            scene.materials = vec![
                MaterialRecord {
                    base_rgba: [base[0], base[1], base[2], 1.0],
                    surface: [1.0, 0.85, 0.0, 1.0],
                    transmission: [tc[0], tc[1], tc[2], transmission],
                    ..MaterialRecord::default()
                },
                MaterialRecord {
                    base_rgba: [0.5, 0.5, 0.5, 1.0],
                    surface: [1.0, 0.9, 0.0, 1.0],
                    ..MaterialRecord::default()
                },
            ];
            let mut instances = vec![cube(
                0,
                0,
                Vec3::new(0.0, 1.5, 0.0),
                Vec3::new(1.5, 1.5, 0.005),
            )];
            if with_blocker {
                // Second card 0.8 m behind the first, squarely between it and the Sun.
                instances.push(cube(
                    1,
                    1,
                    Vec3::new(0.0, 1.65, -0.8),
                    Vec3::new(3.0, 3.0, 0.02),
                ));
            }
            scene.instances = instances;
            scene
        };

        let (px_off, src_off) =
            render_once(&gpu, &make_card_scene(0.0, false), light, TEST_EXPOSURE);
        let (px_half, src_half) =
            render_once(&gpu, &make_card_scene(0.5, false), light, TEST_EXPOSURE);
        let (px_shad_off, _) = render_once(&gpu, &make_card_scene(0.0, true), light, TEST_EXPOSURE);
        let (px_shad_half, _) =
            render_once(&gpu, &make_card_scene(0.5, true), light, TEST_EXPOSURE);

        assert!(!src_off.contains("direct_brdf_translucent"));
        assert!(src_half.contains("fn direct_brdf_translucent("));

        let c_off = center_linear(&px_off);
        let c_half = center_linear(&px_half);
        let c_shad_off = center_linear(&px_shad_off);
        let c_shad_half = center_linear(&px_shad_half);

        // Predict the exact linear ratio from the CPU closure evaluator (Photometric has no
        // environment reflection ess = 0, so indirect is pure diffuse).
        let n = Vec3::Z;
        let v = Vec3::Z;
        let eval_total = |t: f32| {
            let s = ThinTranslucentSurface {
                base,
                metalness: 0.0,
                roughness: 0.85,
                transmission: t,
                transmission_colour: tc,
            };
            direct_radiance(&s, n, sun_dir, v, Vec3::splat(sun_lux))
                + indirect_diffuse_radiance(
                    &s,
                    1.0,
                    Vec3::ZERO,
                    Vec3::splat(ambient_lux),
                    Vec3::splat(ambient_lux),
                )
        };
        let cpu_off = eval_total(0.0);
        let cpu_half = eval_total(0.5);
        // Check green channel (highest SNR, away from 0 and 1 saturation).
        let expected_ratio = cpu_half.y / cpu_off.y;
        let actual_ratio = c_half[1] / c_off[1];
        assert!(
            c_half[1] > c_off[1] * 2.0,
            "backlit card at t=0.5 must be much brighter than t=0: off={c_off:?}, half={c_half:?}"
        );
        let rel_err = (actual_ratio - expected_ratio).abs() / expected_ratio;
        assert!(
            rel_err < 0.08,
            "backlit ratio must match closure equation within 8%: actual={actual_ratio:.3}, \
             expected={expected_ratio:.3} (off={c_off:?}, half={c_half:?})"
        );
        // Inside another card's shadow, transmission=0.5 must NOT be brighter than t=0.
        assert!(
            c_shad_half[1] <= c_shad_off[1] + 0.005,
            "shadowed card must not brighten with transmission: shad_off={c_shad_off:?}, \
             shad_half={c_shad_half:?}"
        );
    }

    // 3. A lamp behind the card lights its near side.
    {
        let make_lamp_scene = |transmission: f32| {
            let mut scene = SyntheticScene::grid(1).expect("grid");
            scene.view = look_view(Vec3::new(0.0, 1.5, 4.0), Vec3::new(0.0, 1.5, 0.0));
            scene.materials = vec![MaterialRecord {
                base_rgba: [0.8, 0.8, 0.8, 1.0],
                surface: [1.0, 0.7, 0.0, 1.0],
                transmission: [0.9, 0.6, 0.25, transmission],
                ..MaterialRecord::default()
            }];
            scene.instances = vec![cube(
                0,
                0,
                Vec3::new(0.0, 1.5, 0.0),
                Vec3::new(1.5, 1.5, 0.005),
            )];
            scene.local_lights = vec![SyntheticPointLight {
                position: [0.0, 1.5, -0.8],
                radius: 6.0,
                candela: [120.0, 80.0, 30.0],
                ..SyntheticPointLight::DARK
            }];
            scene
        };
        let dark = FrameLighting::Photometric(PhotometricEnvironment {
            toward_sun: [0.0, 1.0, 0.0],
            sun_lux: 0.0,
            sun_colour: [1.0; 3],
            ambient_lux: [0.0; 3],
            background_radiance: [0.0; 3],
        });
        let (px_off, _) = render_once(&gpu, &make_lamp_scene(0.0), dark, 0.1);
        let (px_on, _) = render_once(&gpu, &make_lamp_scene(0.5), dark, 0.1);
        let c_off = center_linear(&px_off);
        let c_on = center_linear(&px_on);
        assert!(
            c_off[0] < 1e-4 && c_off[1] < 1e-4 && c_off[2] < 1e-4,
            "lamp behind opaque card must not light near side: {c_off:?}"
        );
        assert!(
            c_on[0] > 0.08 && c_on[0] > c_on[1] && c_on[1] > c_on[2],
            "lamp behind translucent card must light near side warmly: {c_on:?}"
        );
    }

    // 4. With probes selected, the card's far-side indirect light reads the probe volume at `-n`:
    //    a shaded translucent card facing away from a sunlit red wall vs a sunlit grey wall of
    //    equal luminance reads redder on the camera's side with the red wall behind it.
    if gpu
        .gpu
        .adapter
        .features()
        .contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY)
    {
        let ray_gpu = ray_device(&gpu.gpu, 1);
        let sun_dir = Vec3::new(0.35, 0.75, 0.55).normalize();
        let light = FrameLighting::Atmosphere(
            AtmosphereFrame::new(sun_dir.to_array(), 100_000.0, [1.0; 3], 1.5, 1)
                .expect("valid atmosphere"),
        );
        let red_wall = [0.82_f32, 0.10, 0.08, 1.0];
        let grey_luma = 0.2126 * red_wall[0] + 0.7152 * red_wall[1] + 0.0722 * red_wall[2];
        let grey_wall = [grey_luma, grey_luma, grey_luma, 1.0];

        let run_probe_card = |wall_colour: [f32; 4], transmission: f32| {
            let mut scene = SyntheticScene::grid(1).expect("grid");
            scene.sun_shadows = true;
            scene.global_illumination = GlobalIlluminationRequest::Probes { reach: 2.0 };
            scene.view = look_view(Vec3::new(0.0, 1.5, 3.2), Vec3::new(0.0, 1.5, 0.0));
            scene.materials = vec![
                // 0: white thin card at z = 0, facing +Z toward camera.
                MaterialRecord {
                    base_rgba: [0.85, 0.85, 0.85, 1.0],
                    surface: [1.0, 0.9, 0.0, 1.0],
                    transmission: [1.0, 1.0, 1.0, transmission],
                    ..MaterialRecord::default()
                },
                // 1: sunlit wall behind the card at z = -2.2 (its +Z face is sunlit).
                MaterialRecord {
                    base_rgba: wall_colour,
                    surface: [1.0, 0.9, 0.0, 1.0],
                    ..MaterialRecord::default()
                },
                // 2: neutral ground and shade blocker.
                MaterialRecord {
                    base_rgba: [0.4, 0.4, 0.4, 1.0],
                    surface: [1.0, 0.9, 0.0, 1.0],
                    ..MaterialRecord::default()
                },
            ];
            scene.instances = vec![
                // Thin translucent card in shade.
                cube(0, 0, Vec3::new(0.0, 1.5, 0.0), Vec3::new(1.2, 1.2, 0.005)),
                // Sunlit wall behind the card (facing +Z, hit by Sun from +Z/+Y/+X).
                cube(1, 1, Vec3::new(0.0, 2.5, -2.5), Vec3::new(6.0, 3.0, 0.2)),
                // Ground.
                cube(2, 2, Vec3::new(0.0, -0.2, 0.0), Vec3::new(12.0, 0.2, 12.0)),
                // Overhead/front blocker shading the card itself from the Sun, while leaving
                // the lower/mid wall behind the card in direct Sun.
                cube(3, 2, Vec3::new(2.2, 5.2, 3.4), Vec3::new(2.2, 0.2, 2.2)),
            ];
            let (pixels, _, probes) =
                render_frames(&ray_gpu, &scene, light, TEST_EXPOSURE, PROBE_SETTLE_FRAMES);
            assert!(probes, "expected Probes to resolve on ray-capable Metal");
            center_linear(&pixels)
        };

        let red_on = run_probe_card(red_wall, 0.75);
        let grey_on = run_probe_card(grey_wall, 0.75);
        let red_off = run_probe_card(red_wall, 0.0);
        let warmth_red_on = red_on[0] - red_on[1];
        let warmth_grey_on = grey_on[0] - grey_on[1];
        let warmth_red_off = red_off[0] - red_off[1];
        assert!(
            warmth_red_on > warmth_grey_on + 0.015,
            "probes far-side read must tint card redder with red wall behind it: \
             red_on={red_on:?} (R-G={warmth_red_on:.4}), grey_on={grey_on:?} (R-G={warmth_grey_on:.4})"
        );
        assert!(
            warmth_red_on > warmth_red_off + 0.015,
            "translucent card must be redder than opaque card facing away from red wall: \
             red_on={red_on:?} (R-G={warmth_red_on:.4}), red_off={red_off:?} (R-G={warmth_red_off:.4})"
        );
    }
}
