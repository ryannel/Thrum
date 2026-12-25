//! A frame keeps its GPU times whether or not its light has more to do than usual: the first frame
//! fills the probes and draws the lamps' surroundings, and most later ones do neither.
#[cfg(target_os = "macos")]
use crate::{ray_support, support};

thrum_test_support::macos_gpu_test! {
fn frames_that_fill_the_light_and_frames_that_do_not_are_both_timed() {
    use ray_support::support as ray_test;
    use std::time::Duration;
    use support::{Source, World};
    use thrum_render::{
        atmosphere::AtmosphereFrame,
        capabilities::GlobalIlluminationRequest,
        present::SurfaceProfile,
        runtime::{FrameConfig, FrameHost, SurfaceOutput},
        synthetic::{FrameLighting, SyntheticPointLight, SyntheticScene, SyntheticView},
    };

    let Some(gpu) = ray_test::gate("light timing") else {
        return;
    };
    let extent = [32, 32];
    for (hardware, extra) in [("ray-query", "probe volume fill"), ("", "lamp casters")] {
        let (device, queue, caps) = ray_test::device(&gpu, hardware, 1);
        let mut scene = SyntheticScene::grid(1).expect("one cube");
        scene.view = SyntheticView::perspective(
            [1.4, 1.1, -2.6],
            [0.0; 3],
            [0.0, 1.0, 0.0],
            0.8,
            1.0,
            0.1,
            50.0,
        )
        .expect("a camera on the cube");
        scene.global_illumination = GlobalIlluminationRequest::Probes { reach: 1.0 };
        scene.lamp_shadows = true;
        scene.local_lights = vec![SyntheticPointLight {
            position: [0.0, 1.5, -1.5],
            radius: 5.0,
            candela: [100.0; 3],
            ..SyntheticPointLight::DARK
        }];
        let sun = AtmosphereFrame::new([0.2, 0.7, 0.6], 80_000.0, [1.0; 3], 40.0, 1);
        let lighting = FrameLighting::Atmosphere(sun.expect("a day"));
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let view = support::drawable(&device, format, extent);
        let mut host = pollster::block_on(FrameHost::new(
            &caps,
            &queue,
            FrameConfig {
                render_extent: extent,
                surface: Some(SurfaceProfile { format, extent }),
            },
            World,
            Source {
                instances: vec![([0.0, 0.0, 0.5], 0)],
                lights: scene.local_lights.clone(),
                view: scene.view,
                lighting,
            },
            scene,
            1.0,
        ))
        .expect("a lit scene");
        host.finish_preparation();
        host.set_timing_requested(true);
        // The probes take seven pictures to fill.
        let timed: Vec<bool> = (1..=8)
            .map(|frame| {
                let surface = SurfaceOutput { view: &view, extent };
                host.drive(Duration::from_millis(16 * frame), Some(&surface))
                    .expect("a frame");
                let sample =
                    thrum_test_support::wait::until("its times", Duration::from_secs(4), || {
                        device.poll(wgpu::PollType::Poll).expect("poll");
                        host.poll_completed().expect("a completed frame")
                    });
                assert!(!sample.timing_fault, "frame {frame} with {extra}");
                let times = sample.gpu_pass_ns.expect("pass times");
                times.passes().iter().any(|pass| pass.name.as_ref() == extra)
            })
            .collect();
        assert!(timed[0], "the first frame records {extra}");
        assert!(!timed[7], "a settled frame records no {extra}: {timed:?}");
    }
}
}
