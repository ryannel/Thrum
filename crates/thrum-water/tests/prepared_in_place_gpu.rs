//! An effect that can only be prepared in place, as a liquid and the navigation overlay are, leaves
//! a scene its rays, the light they bounce and the shadows of its lamps.

thrum_test_support::macos_gpu_test! {
fn effects_prepared_in_place_leave_a_scene_its_rays_and_bounced_light() {
    use crate::frame_fixture::{Clock, Source};
    use std::time::Duration;
    use thrum_nav_overlay::OverlayStyle;
    use thrum_render::{
        atmosphere::AtmosphereFrame,
        capabilities::{GlobalIlluminationMethod, GlobalIlluminationRequest, HardwareRequest},
        contribution::SceneContribution,
        present::SurfaceProfile,
        runtime::{FrameConfig, FrameHost, SurfaceOutput},
        synthetic::{FrameLighting, OUTPUT_FORMAT, SyntheticScene, SyntheticView},
    };
    use thrum_test_support::{Profile, Restriction, wait};
    use thrum_water::liquid::{Liquid, Vertex};

    const TEST: &str = "effects prepared in place beside rays";
    let Some(gpu) = thrum_test_support::gpu(TEST, Some(wgpu::Backend::Metal)) else {
        return;
    };
    let rays = wgpu::Features::EXPERIMENTAL_RAY_QUERY;
    if !gpu.adapter.features().contains(rays) {
        thrum_test_support::skip(TEST, "Metal adapter has no ray queries");
        return;
    }
    let request = HardwareRequest::parse("ray-query").expect("ray-query request");
    let (device, queue, caps) = gpu
        .fresh_adapter()
        .device_with_hardware(Profile::Portable, &Restriction::default(), 1, &request)
        .expect("a device with rays");
    let caps = caps.with_recipe_override("apple-tile").expect("the recipe that traces");
    let extent = [64, 64];
    let view = SyntheticView::perspective(
        [3.0, 2.0, 4.0], [0.0; 3], [0.0, 1.0, 0.0], 0.8, 1.0, 0.1, 100.0,
    )
    .expect("a camera");
    let sun = AtmosphereFrame::new([0.3, 0.8, 0.5], 100_000.0, [1.0; 3], 20.0, 1);
    let lighting = FrameLighting::Atmosphere(sun.expect("a day"));
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(TEST),
        size: wgpu::Extent3d { width: extent[0], height: extent[1], depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: OUTPUT_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let output = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let liquid = |scene_paths| -> Box<dyn SceneContribution> {
        let empty = |_: &_, _, vertices: &mut Vec<Vertex>| vertices.clear();
        Box::new(Liquid::new(1, empty).with_scene_paths(scene_paths))
    };
    for effect in [
        liquid(false),
        liquid(true),
        Box::new(thrum_nav_overlay::NavOverlay::new(OverlayStyle::default())),
    ] {
        let mut scene = SyntheticScene::grid(1).expect("a cube");
        scene.view = view;
        scene.global_illumination = GlobalIlluminationRequest::Probes { reach: 1.0 };
        scene.lamp_shadows = true;
        let mut host = pollster::block_on(FrameHost::new(
            &caps,
            &queue,
            FrameConfig {
                render_extent: extent,
                surface: Some(SurfaceProfile { extent, format: OUTPUT_FORMAT }),
            },
            Clock::new(false),
            Source { view, lighting },
            scene,
            1.0,
        ))
        .expect("a scene");
        let name = effect.name();
        assert!(name.ends_with("::Liquid") || name.ends_with("::NavOverlay"), "{name}");
        assert!(!effect.supports_candidate_preparation(), "{name} is prepared in place");
        host.attach_scene_contribution(effect).expect("an effect beside rays");
        host.finish_preparation();
        let look = host.resolved_look();
        assert_eq!(look.refusal, None, "{name}");
        let lit = look.global_illumination.method;
        assert_eq!(lit, Some(GlobalIlluminationMethod::Probes), "{name}: {look}");
        let surface = SurfaceOutput { view: &output, extent };
        let drawn = host.drive(Duration::from_millis(17), Some(&surface));
        assert!(drawn.expect("a frame").submitted);
        wait::until("the frame", Duration::from_secs(5), || {
            device.poll(wgpu::PollType::Poll).expect("Metal progress");
            host.poll_completed().expect("completion")
        });
    }
}
}
