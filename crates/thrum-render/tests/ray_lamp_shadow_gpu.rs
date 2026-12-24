//! Lamps behind walls, on a device that traces rays and on one that draws what stands round a lamp.
#[cfg(all(target_os = "macos", feature = "creation-counters"))]
use crate::ray_shadow_support;
#[cfg(all(target_os = "macos", feature = "creation-counters"))]
use crate::ray_support;

#[cfg(feature = "creation-counters")]
mod metal {
    #[cfg(target_os = "macos")]
    use super::{ray_shadow_support as fixture, ray_support::support};
    #[cfg(target_os = "macos")]
    use glam::Vec3;
    #[cfg(target_os = "macos")]
    use thrum_render::{
        contribution::ShadowBounds,
        synthetic::{LampShadowMethod, SyntheticPointLight, SyntheticView},
    };

    #[cfg(target_os = "macos")]
    fn lamp(position: Vec3, radius: f32, candela: [f32; 3]) -> SyntheticPointLight {
        SyntheticPointLight {
            position: position.to_array(),
            radius,
            candela,
            ..SyntheticPointLight::DARK
        }
    }

    thrum_test_support::macos_gpu_test! {
    fn direct_lamps_obey_distance_overlap_and_quality() {
        let Some(gpu) = support::gate("lamp visibility") else {
            return;
        };
        for (hardware, method) in [
            ("ray-query", LampShadowMethod::Traced),
            ("", LampShadowMethod::Drawn),
        ] {
            println!("lamps {method:?}");
            let (device, queue, caps) = support::device(&gpu, hardware, 1);
            walls_stop_lamps(&device, &queue, &caps, method);
            wall_outside_camera_and_sun_volumes_still_casts(&device, &queue, &caps);
            mirrored_receiver_keeps_its_exposed_lamp_light(&device, &queue, &caps);
            a_long_lamp_beside_a_wall_lights_its_own_side_only(&device, &queue, &caps);
        }
    }
    }

    #[cfg(target_os = "macos")]
    #[expect(clippy::print_stdout, reason = "test proof log")]
    fn walls_stop_lamps(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        caps: &thrum_render::capabilities::DeviceCapabilities,
        method: LampShadowMethod,
    ) {
        let source = Vec3::new(0.0, 1.0, 2.0);
        let half = Vec3::new(0.65, 0.65, 0.09);
        let wall = |distance| fixture::box_at(1, Vec3::new(0.0, 0.62, distance), half);
        let lighting = fixture::sun(Vec3::Y, 0.0);
        let red = lamp(source, 2.36, [10_000.0, 0.0, 0.0]);
        let green = lamp(Vec3::new(1.4, 1.0, -0.4), 4.0, [0.0, 500.0, 0.0]);
        let mut scene = fixture::scene(Vec3::ZERO, &[wall(1.0)]);
        scene.lamp_shadows = true;
        for (description, caster, lights, blocked, green_light) in [
            (
                "one lamp, near range edge",
                wall(1.0),
                vec![red],
                true,
                false,
            ),
            (
                "overlapping cluster lights",
                wall(1.0),
                vec![red, green],
                true,
                true,
            ),
            ("wall beyond lamp", wall(3.0), vec![red], false, false),
        ] {
            scene.instances[1] = caster;
            scene.local_lights = lights;
            let (prepared, target) = fixture::prepare(device, caps, queue, &scene, lighting);
            assert_eq!(prepared.shadow_selection().lamps, Some(method));
            let pixels = support::submit_bytes(device, queue, &prepared, &target);
            let color = fixture::sample(&scene.view, &pixels, Vec3::ZERO);
            assert_eq!(color[0] <= 2, blocked, "{description}: {color:?}");
            assert_eq!(color[1] > 20, green_light, "{description}: {color:?}");
            scene.lamp_shadows = false;
            let (prepared, target) = fixture::prepare(device, caps, queue, &scene, lighting);
            scene.lamp_shadows = true;
            let pixels = support::submit_bytes(device, queue, &prepared, &target);
            let unshadowed = fixture::sample(&scene.view, &pixels, Vec3::ZERO);
            assert!(unshadowed[0] > 20, "{description}: {unshadowed:?}");
            println!("{description}: {color:?}, without shadows {unshadowed:?}");
        }
    }

    #[cfg(target_os = "macos")]
    #[expect(clippy::print_stdout, reason = "test proof log")]
    fn wall_outside_camera_and_sun_volumes_still_casts(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        caps: &thrum_render::capabilities::DeviceCapabilities,
    ) {
        // See the receiver at the edge of the camera-centred height map.
        // The wall and the lamp are just past that edge, within a local light's reach.
        let receiver = Vec3::new(16_378.0, 0.0, 0.0);
        let wall = receiver + Vec3::new(16.0, 8.0, 0.0);
        let half = Vec3::new(0.15, 2.0, 2.0);
        let bounds = ShadowBounds::new((wall - half).to_array(), (wall + half).to_array())
            .expect("valid wall bounds");
        let mut scene = fixture::scene(receiver, &[fixture::box_at(1, wall, half)]);
        scene.lamp_shadows = true;
        scene.sun_shadows = true;
        scene.local_lights = vec![lamp(
            receiver + Vec3::new(26.0, 13.0, 0.0),
            40.0,
            [10_000.0; 3],
        )];
        for side in [-600.0, 800.0] {
            let eye = Vec3::new(0.0, 2300.0, side);
            let forward = (receiver - eye).normalize();
            let far = eye.distance(receiver) + 6.0;
            let nearest_wall = (wall - eye).dot(forward) - half.dot(forward.abs());
            assert!(
                nearest_wall > far,
                "wall near depth {nearest_wall}, camera far {far}"
            );
            scene.view = SyntheticView::perspective(
                eye.to_array(),
                receiver.to_array(),
                Vec3::Y.to_array(),
                0.0006,
                1.0,
                5.0,
                far,
            )
            .expect("camera stopping before the wall")
            .with_sun_shadow_profile(2, 12.0)
            .expect("valid sun shadow profile");
            let lighting = fixture::sun(Vec3::Y, 0.0);
            let (prepared, target) = fixture::prepare(device, caps, queue, &scene, lighting);
            let graph = prepared
                .graph(&target, true)
                .expect("off-screen fixture graph");
            let passes: Vec<_> = graph.pass_names().collect();
            assert_eq!(
                passes
                    .iter()
                    .filter(|name| name.starts_with("synthetic Sun shadow "))
                    .count(),
                2
            );
            assert!(passes.contains(&"synthetic Sun horizon heights"));
            let volumes = prepared.ray_inspection_shadow_volumes(None);
            let overlaps: Vec<_> = volumes
                .iter()
                .map(|volume| volume.overlaps(bounds))
                .collect();
            assert_eq!(overlaps, [false, false, false], "camera at {eye:?}");
            let blocked = support::submit_bytes(device, queue, &prepared, &target);
            let blocked = fixture::sample(&scene.view, &blocked, receiver);
            assert!(blocked[0] <= 2, "blocked receiver: {blocked:?}");
            let mut control = scene.clone();
            control.instances[1].deactivate();
            let (prepared, target) = fixture::prepare(device, caps, queue, &control, lighting);
            let clear = support::submit_bytes(device, queue, &prepared, &target);
            let clear = fixture::sample(&scene.view, &clear, receiver);
            assert!(clear[0] > 12, "clear receiver: {clear:?}");
            println!(
                "camera at {eye:?}, Sun overlap {overlaps:?}: wall {blocked:?}, removed {clear:?}"
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[expect(clippy::print_stdout, reason = "test proof log")]
    fn mirrored_receiver_keeps_its_exposed_lamp_light(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        caps: &thrum_render::capabilities::DeviceCapabilities,
    ) {
        let mut scene = fixture::scene(Vec3::ZERO, &[]);
        scene.local_lights = vec![lamp(Vec3::new(0.4, 1.0, -0.3), 4.0, [500.0; 3])];
        let mut samples = Vec::new();
        for mirrored in [false, true] {
            if mirrored {
                let row = &mut scene.instances[0];
                row.current[0][0] *= -1.0;
                row.previous = row.current;
                row.normal[0][0] *= -1.0;
            }
            for lamps in [false, true] {
                scene.lamp_shadows = lamps;
                let (prepared, target) =
                    fixture::prepare(device, caps, queue, &scene, fixture::sun(Vec3::Y, 0.0));
                let pixels = support::submit_bytes(device, queue, &prepared, &target);
                let rgb = fixture::sample(&scene.view, &pixels, Vec3::ZERO);
                println!("mirrored={mirrored}, traced lamps={lamps}: top {rgb:?}");
                assert!(rgb.into_iter().all(|component| component > 0));
                samples.push(rgb);
            }
        }
        assert!(samples.iter().all(|rgb| *rgb == samples[0]));
    }

    /// A tube a metre long stands 15 cm from a wall that runs along it. The wall is nearer than the
    /// tube is long, and the tube's own ends do not shade what they point at.
    #[cfg(target_os = "macos")]
    #[expect(clippy::print_stdout, reason = "test proof log")]
    fn a_long_lamp_beside_a_wall_lights_its_own_side_only(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        caps: &thrum_render::capabilities::DeviceCapabilities,
    ) {
        let at = Vec3::new(0.0, 0.1, 1.0);
        let half = Vec3::new(0.5, 0.03, 0.03);
        let wall = fixture::box_at(1, Vec3::new(0.0, 0.6, 0.8), Vec3::new(1.2, 0.6, 0.05));
        let mut scene = fixture::scene(Vec3::ZERO, &[wall, fixture::box_at(2, at, half)]);
        scene.lamp_shadows = true;
        scene.local_lights = vec![SyntheticPointLight {
            body: glam::Mat3::from_diagonal(half).to_cols_array_2d(),
            ..lamp(at, 5.0, [500.0; 3])
        }];
        let [behind, beyond_the_end] = [Vec3::ZERO, Vec3::new(-1.9, 0.0, 1.0)];
        let mut seen = |shadows: bool, drawn: bool| {
            scene.lamp_shadows = shadows;
            if !drawn {
                scene.instances[2].deactivate();
            }
            let (prepared, target) =
                fixture::prepare(device, caps, queue, &scene, fixture::sun(Vec3::Y, 0.0));
            let pixels = support::submit_bytes(device, queue, &prepared, &target);
            [behind, beyond_the_end].map(|point| fixture::sample(&scene.view, &pixels, point)[0])
        };
        let ([through, _], [dark, lit]) = (seen(false, true), seen(true, true));
        let [_, without_tube] = seen(true, false);
        println!("long lamp: behind the wall {dark}, unshadowed {through}");
        println!("long lamp: past its end {lit}, with no tube drawn {without_tube}");
        assert!(dark <= 2 && through > 20, "{dark} of {through}");
        assert!(
            lit.abs_diff(without_tube) <= 1 && lit > 20,
            "{lit} of {without_tube}"
        );
    }
}
