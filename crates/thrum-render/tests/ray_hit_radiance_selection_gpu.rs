//! Metal guard for WP8.3: radiance-at-a-hit selection, no-demand absence,
//! Maps coexistence, forced fallback reasons, and device replacement.
#[cfg(all(target_os = "macos", feature = "creation-counters"))]
use crate::ray_support;
#[cfg(all(target_os = "macos", feature = "creation-counters"))]
use crate::support;

#[cfg(feature = "creation-counters")]
thrum_test_support::macos_gpu_test! {
fn hit_radiance_selection_fallback_and_device_replacement() {
    use ray_support::support as ray_test;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    };
    use std::time::Duration;
    use support::{Source, World};
    use thrum_render::{
        atmosphere::AtmosphereFrame,
        capabilities::{HitRadianceSelection, RayStructureSelection as Reason},
        contribution::{
            ContributionCandidate, ContributionFrame, ContributionPasses, SceneContribution,
            SceneContributions, SceneSurface,
        },
        present::SurfaceProfile,
        runtime::{FrameConfig, FrameHost, SurfaceOutput},
        synthetic::{FrameLighting, SunShadowMethod, SyntheticScene},
    };

    struct AskingContribution {
        asks: bool,
        supports_candidates: bool,
        refuses_rays: bool,
        saw_hit_radiance: Arc<AtomicBool>,
        rebuilds: Arc<AtomicUsize>,
    }

    impl AskingContribution {
        fn new(asks: bool, supports_candidates: bool) -> (Self, Arc<AtomicBool>, Arc<AtomicUsize>) {
            let saw = Arc::new(AtomicBool::new(false));
            let rebuilds = Arc::new(AtomicUsize::new(0));
            (
                Self {
                    asks,
                    supports_candidates,
                    refuses_rays: false,
                    saw_hit_radiance: Arc::clone(&saw),
                    rebuilds: Arc::clone(&rebuilds),
                },
                saw,
                rebuilds,
            )
        }
    }

    impl SceneContribution for AskingContribution {
        fn passes(&self) -> ContributionPasses {
            ContributionPasses::default()
        }

        fn requests_ray_hit_radiance(&self) -> bool {
            self.asks
        }

        fn supports_candidate_preparation(&self) -> bool {
            self.supports_candidates
        }

        fn prepare_candidate(
            &self,
            surface: &SceneSurface<'_>,
        ) -> Result<ContributionCandidate, thrum_render::runtime::FrameError> {
            let has_hit = surface.ray_hit_radiance().is_some();
            let saw = Arc::clone(&self.saw_hit_radiance);
            let rebuilds = Arc::clone(&self.rebuilds);
            Ok(ContributionCandidate::new(
                self.passes(),
                self.effect_graph(),
                move |_owner: &mut Self| {
                    saw.store(has_hit, Ordering::Relaxed);
                    rebuilds.fetch_add(1, Ordering::Relaxed);
                },
            ))
        }

        fn rebuild(
            &mut self,
            surface: &SceneSurface<'_>,
        ) -> Result<(), thrum_render::runtime::FrameError> {
            let has_hit = surface.ray_hit_radiance().is_some();
            self.saw_hit_radiance.store(has_hit, Ordering::Relaxed);
            self.rebuilds.fetch_add(1, Ordering::Relaxed);
            if self.refuses_rays && has_hit {
                return Err(thrum_render::runtime::FrameError::Scene("no rays".into()));
            }
            Ok(())
        }

        fn encode_upload(
            &mut self,
            _encoder: &mut wgpu::CommandEncoder,
            _frame: &ContributionFrame,
        ) {
        }
    }

    let Some(gpu) = ray_test::gate("hit radiance selection") else {
        return;
    };
    let (plain_device, plain_queue, plain_caps) = ray_test::device(&gpu, "", 1);
    let (ray_device, ray_queue, ray_caps) = ray_test::device(&gpu, "ray-query", 2);
    let (ray_device_2, ray_queue_2, ray_caps_2) = ray_test::device(&gpu, "ray-query", 3);
    let portable_caps = ray_caps
        .clone()
        .with_recipe_override("portable")
        .expect("portable");

    let extent = [32, 32];
    let surface = SurfaceProfile {
        format: wgpu::TextureFormat::Rgba8Unorm,
        extent,
    };
    let sun = glam::Vec3::new(0.2, 0.7, 0.6).normalize().to_array();
    let lighting =
        FrameLighting::Atmosphere(AtmosphereFrame::new(sun, 80_000.0, [1.0; 3], 40.0, 1).unwrap());

    let make_host = |caps: &thrum_render::capabilities::DeviceCapabilities,
                     queue: &wgpu::Queue| {
        let scene = SyntheticScene::grid(1).expect("grid");
        pollster::block_on(FrameHost::new(
            caps,
            queue,
            FrameConfig {
                render_extent: extent,
                surface: Some(surface),
            },
            World,
            Source {
                instances: vec![([0.0, 0.0, 0.5], 0)],
                lights: Vec::new(),
                view: scene.view,
                lighting,
            },
            scene,
            1.0,
        ))
        .expect("host")
    };

    let draw_bytes = |device: &wgpu::Device,
                      queue: &wgpu::Queue,
                      host: &mut FrameHost<World, Source>,
                      ms: u64|
     -> (Vec<u8>, Option<thrum_render::runtime::FrameSample>) {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("selection output"),
            size: wgpu::Extent3d {
                width: extent[0],
                height: extent[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: surface.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        let report = host
            .drive(
                Duration::from_millis(ms),
                Some(&SurfaceOutput {
                    view: &view,
                    extent,
                }),
            )
            .expect("drive");
        assert!(report.submitted);
        let bytes = thrum_test_support::readback::texture(
            device,
            queue,
            &tex,
            thrum_test_support::readback::Mip::level(0),
            ..,
        );
        let mut sample = None;
        for _ in 0..200 {
            let _ = device.poll(wgpu::PollType::Poll);
            if let Some(done) = host.poll_completed().expect("poll completed") {
                sample = Some(done);
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        (bytes, sample)
    };

    // 1. No-request control on a ray-query device: no hit table, identical bytes.
    let mut control = make_host(&ray_caps, &ray_queue);
    control.finish_preparation();
    let (baseline, _) = draw_bytes(&ray_device, &ray_queue, &mut control, 16);

    let mut no_ask = make_host(&ray_caps, &ray_queue);
    let (contrib_no_ask, saw_no_ask, _) = AskingContribution::new(false, true);
    no_ask
        .attach_scene_contribution(Box::new(contrib_no_ask))
        .expect("attach no-ask");
    no_ask.finish_preparation();
    assert_eq!(
        no_ask.hit_radiance_selection(),
        HitRadianceSelection {
            requested: false,
            enabled: false,
            fallback: None,
        }
    );
    assert!(!saw_no_ask.load(Ordering::Relaxed));
    assert_eq!(
        draw_bytes(&ray_device, &ray_queue, &mut no_ask, 16).0,
        baseline
    );

    // 2. Maps scene with asking contribution: admitted with Maps Sun shadows.
    let mut maps_asking = make_host(&ray_caps, &ray_queue);
    let (contrib_ask, saw_ask, rebuilds_ask) = AskingContribution::new(true, true);
    maps_asking
        .attach_scene_contribution(Box::new(contrib_ask))
        .expect("attach asking");
    maps_asking.finish_preparation();
    assert_eq!(
        maps_asking.hit_radiance_selection(),
        HitRadianceSelection {
            requested: true,
            enabled: true,
            fallback: None,
        }
    );
    assert!(saw_ask.load(Ordering::Relaxed));
    let (_, sample) = draw_bytes(&ray_device, &ray_queue, &mut maps_asking, 16);
    let sample = sample.expect("sample");
    assert_eq!(
        sample.shadow_selection.sun,
        SunShadowMethod::Maps,
        "Maps scene keeps Maps shadows when asking only for radiance at a hit"
    );
    assert_eq!(sample.shadow_selection.lamps, None);

    // 3. Three unmet cases: MissingRayQuery, UnsupportedRecipe, UnsupportedContribution.
    // 3a. Device without ray-query
    let mut no_feature = make_host(&plain_caps, &plain_queue);
    let (c_nf, saw_nf, _) = AskingContribution::new(true, true);
    no_feature
        .attach_scene_contribution(Box::new(c_nf))
        .expect("attach on no-ray device");
    no_feature.finish_preparation();
    assert_eq!(
        no_feature.hit_radiance_selection(),
        HitRadianceSelection {
            requested: true,
            enabled: false,
            fallback: Some(Reason::MissingRayQuery),
        }
    );
    assert!(!saw_nf.load(Ordering::Relaxed));
    drop(draw_bytes(&plain_device, &plain_queue, &mut no_feature, 16));

    // 3b. Portable recipe
    let mut portable = make_host(&portable_caps, &ray_queue);
    let (c_port, saw_port, _) = AskingContribution::new(true, true);
    portable
        .attach_scene_contribution(Box::new(c_port))
        .expect("attach on portable");
    portable.finish_preparation();
    assert_eq!(
        portable.hit_radiance_selection(),
        HitRadianceSelection {
            requested: true,
            enabled: false,
            fallback: Some(Reason::UnsupportedRecipe),
        }
    );
    assert!(!saw_port.load(Ordering::Relaxed));
    drop(draw_bytes(&ray_device, &ray_queue, &mut portable, 16));

    // 3c. A list with a member that can only be prepared in place keeps its rays, and keeps them
    // when the scene is prepared again. One that refuses the scene takes them away and is named.
    for refuses_rays in [false, true] {
        let mut host = make_host(&ray_caps, &ray_queue);
        let (able, saw, _) = AskingContribution::new(true, true);
        let (mut in_place, _, rebuilds) = AskingContribution::new(false, false);
        in_place.refuses_rays = refuses_rays;
        let list = SceneContributions::new(vec![Box::new(able), Box::new(in_place)]);
        host.attach_scene_contribution(Box::new(list))
            .expect("attach a list with a member prepared in place");
        host.finish_preparation();
        for attempt in 0..2 {
            assert_eq!(
                host.hit_radiance_selection(),
                HitRadianceSelection {
                    requested: true,
                    enabled: !refuses_rays,
                    fallback: refuses_rays.then_some(Reason::UnsupportedContribution),
                },
                "attempt {attempt}"
            );
            assert_eq!(saw.load(Ordering::Relaxed), !refuses_rays);
            let look = host.resolved_look();
            let refusal = look.refusal.as_deref().unwrap_or_default();
            assert_eq!(
                refusal.ends_with("::AskingContribution refused: no rays"),
                refuses_rays,
                "{refusal}"
            );
            assert!(look.to_string().ends_with(refusal));
            drop(draw_bytes(&ray_device, &ray_queue, &mut host, 16));
            let before = rebuilds.load(Ordering::Relaxed);
            let mut again =
                pollster::block_on(host.visual_prepare_inputs().prepare(lighting, 1.0, None))
                    .expect("prepare the scene again");
            assert!(host.publish_visual(&mut again).expect("publish it"));
            assert!(rebuilds.load(Ordering::Relaxed) > before);
        }
        // The effect goes with the scene it was in, and so does what is said of it.
        let next = SyntheticScene::grid(1).expect("grid");
        pollster::block_on(host.replace_scene(next, None)).expect("replace the scene");
        let look = host.resolved_look();
        assert_eq!(look.refusal, None, "{look}");
    }

    // 4. Device replacement rebuilds the hit table before its first ready frame.
    let before_rebuilds = rebuilds_ask.load(Ordering::Relaxed);
    let mut prepared = pollster::block_on(
        maps_asking
            .device_prepare_inputs()
            .expect("replacement inputs")
            .prepare(&ray_caps_2, &ray_queue_2, Some(surface)),
    )
    .expect("prepare replacement");
    maps_asking
        .publish_device(&mut prepared)
        .expect("publish replacement");
    assert!(maps_asking.hit_radiance_selection().enabled);
    assert!(saw_ask.load(Ordering::Relaxed));
    assert!(rebuilds_ask.load(Ordering::Relaxed) > before_rebuilds);
    drop(draw_bytes(&ray_device_2, &ray_queue_2, &mut maps_asking, 32));

    // 5. Diagnostic traced reflection view prepares and draws on Apple tile with atmosphere.
    let mut diag_scene = SyntheticScene::grid(1).expect("diag grid");
    diag_scene.ray_hit_radiance = true;
    diag_scene.view = diag_scene
        .view
        .with_display_overlay(thrum_render::synthetic::DisplayOverlay::TracedReflection);
    let mut diag_host = pollster::block_on(FrameHost::new(
        &ray_caps,
        &ray_queue,
        FrameConfig {
            render_extent: extent,
            surface: Some(surface),
        },
        World,
        Source {
            instances: Vec::new(),
            lights: Vec::new(),
            view: diag_scene.view,
            lighting,
        },
        diag_scene,
        1.0,
    ))
    .expect("traced reflection view host");
    diag_host.finish_preparation();
    assert!(
        diag_host.hit_radiance_selection().enabled,
        "traced reflection view must be admitted on Apple tile: {:?}",
        diag_host.hit_radiance_selection()
    );
    drop(draw_bytes(&ray_device, &ray_queue, &mut diag_host, 16));
}
}
