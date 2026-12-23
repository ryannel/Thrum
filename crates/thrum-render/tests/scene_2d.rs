//! Metal graph, resource, admission and unchanged 3D closure witnesses.

#[cfg_attr(
    not(feature = "creation-counters"),
    expect(
        dead_code,
        reason = "only the counted generation inventory opens a later fixture generation"
    )
)]
mod support {
    pub(crate) mod sprite_fixture;
    pub(crate) mod sprite_graph_snapshot;
    #[expect(
        dead_code,
        reason = "the cost case uses a subset of the lit scene fixture"
    )]
    pub(crate) mod sprite_lit_fixture;
}
use support::{sprite_fixture as fixture, sprite_graph_snapshot as graph_snapshot};

use std::time::Duration;
use thrum_render::{
    contribution::{
        AfterOpaqueKind, AfterOpaquePass, ContributionFrame, ContributionPasses, EffectCadence,
        EffectGraph, EffectPass, QualityError, QualityKnob, SceneContribution, SceneDrawStage,
        SceneSurface, SpriteContributionSurface,
    },
    runtime::{FrameError, FrameHost, SceneKind, SpriteSceneRequests, SurfaceOutput},
    sprite::{SpriteRect, SpriteRow, SpriteScene},
    synthetic::{CaptureSource, CullMode, Reconstruction},
};

const EXTENT: [u32; 2] = [64, 48];
const PLAIN: [&str; 3] = [
    "sprites",
    "display-referred tone encode",
    "V1 surface present",
];
const CAPTURE: [&str; 4] = [
    "sprites",
    "display-referred tone encode",
    "output readback",
    "V1 surface present",
];

fn inputs() -> (fixture::Scene, SpriteScene) {
    (
        fixture::Scene::new(vec![SpriteRow::new(0, [0.0, 0.0])], 2),
        SpriteScene::new(
            fixture::sheet(
                [1, 1],
                &[225, 6, 104, 255],
                &[SpriteRect {
                    origin: [0; 2],
                    size: [1; 2],
                }],
            ),
            32,
        ),
    )
}

#[test]
#[cfg(feature = "creation-counters")]
fn generation_prepares_only_the_sprite_and_output_resources() {
    for recipe in fixture::RECIPES {
        let Some(thrum_test_support::Opened {
            gpu,
            device,
            queue,
            capabilities: caps,
        }) = fixture::open("2D generation inventory", recipe)
        else {
            return;
        };
        assert!(caps.features().contains(wgpu::Features::TIMESTAMP_QUERY));
        let (policy, scene) = inputs();
        settle_uploads(&device, &queue);
        let before = allocations(&device);
        let mut host = pollster::block_on(FrameHost::new_2d(
            &caps,
            &queue,
            fixture::scene_config(EXTENT),
            fixture::World::default(),
            policy,
            scene,
            SpriteSceneRequests::default(),
        ))
        .expect("prepare the sprite scene");
        // Retire the one-off staging for the sheet and frame table before
        // inspecting the live generation, with no scene frame submitted yet.
        settle_uploads(&device, &queue);
        let counts = allocations(&device);
        // Cross-check the named inventory against every live HAL buffer/texture/query.
        // The sheet, shared transparent placeholder, and shared frame, row and
        // order buffers. Two slots each bind colour, SDR and a view, plus the
        // host's timestamp query, resolve and readback. Mac preparation also
        // keeps the float transfer's headroom uniform.
        assert_eq!(
            (
                counts.0 - before.0,
                counts.1 - before.1,
                counts.2 - before.2
            ),
            (9 + isize::from(cfg!(target_os = "macos")), 6, 2)
        );
        assert_eq!(host.scene_kind(), SceneKind::TwoD);
        assert_eq!(host.resolved_reconstructor(), None);
        assert_eq!(
            host.scene_graph()
                .expect("inspect the prepared graph")
                .pass_names()
                .collect::<Vec<_>>(),
            PLAIN
        );
        assert_eq!(
            host.scene_graph_variant(true)
                .expect("inspect the prepared graph")
                .pass_names()
                .collect::<Vec<_>>(),
            CAPTURE
        );
        let storage = host.storage_report();
        let slot = "sprite colour Rgba16Float bytes=24576\nSDR output Rgba8Unorm bytes=12288\n\
            sprite view bytes=32\nsprite rows bytes=4096\nsprite order bytes=128\nunique textures/nominal bytes=(2, 36864)";
        assert_eq!(
            storage,
            format!(
                "embedded sprite sheet Rgba16Float 12x12\nsprite frames bytes=32\nslot=0\n{slot}\nslot=1\n{slot}"
            )
        );
        let pipelines = host.creation_report().pipelines;
        assert_eq!(
            pipelines.iter().map(|row| row.render).sum::<u64>(),
            3 + u64::from(cfg!(target_os = "macos"))
        );
        assert_eq!(
            pipelines
                .iter()
                .map(|row| row.compute + row.mesh)
                .sum::<u64>(),
            0
        );
        let output = fixture::drawable(&device, EXTENT);
        let report = host
            .drive(
                Duration::ZERO,
                Some(&SurfaceOutput {
                    view: &output,
                    extent: EXTENT,
                }),
            )
            .expect("drive the real frame executor");
        assert!(report.surface_presented);
        let completed = fixture::drain(&mut host);
        assert_eq!(completed.len(), 1);
        let timings = completed[0]
            .gpu_pass_ns
            .as_ref()
            .expect("required prepared state or timing sample");
        assert_eq!(
            timings
                .passes()
                .iter()
                .map(|pass| pass.name.as_ref())
                .collect::<Vec<_>>(),
            PLAIN
        );

        let (device3, queue3, caps3) = fixture::metal(&gpu, recipe, 2);
        settle_uploads(&device3, &queue3);
        let before3 = allocations(&device3);
        let (scene, light) = graph_snapshot::scene(
            true,
            CullMode::Frustum,
            Reconstruction::Taau,
            thrum_render::synthetic::DisplayOverlay::Off,
        );
        let mut scene = scene;
        scene
            .local_lights
            .push(thrum_render::synthetic::SyntheticPointLight {
                position: [0.0, 1.0, 3.0],
                radius: 4.0,
                candela: [100.0; 3],
                ..thrum_render::synthetic::SyntheticPointLight::DARK
            });
        let extent = [64, 48];
        let control_config = thrum_render::runtime::FrameConfig {
            render_extent: extent,
            surface: Some(fixture::profile(extent)),
        };
        let mut policy = fixture::Scene::new(vec![], 1);
        policy.view = scene.view;
        policy.lighting = Some(light);
        let mut control = pollster::block_on(FrameHost::new(
            &caps3,
            &queue3,
            control_config,
            fixture::World::default(),
            policy,
            scene,
            1.0,
        ))
        .expect("prepare the 3D control");
        let counts3 = allocations(&device3);
        assert!(counts3.0 - before3.0 > counts.0 - before.0);
        assert!(counts3.1 - before3.1 > counts.1 - before.1);
        assert_eq!(control.scene_kind(), SceneKind::ThreeD);
        assert_eq!(
            control.resolved_reconstructor(),
            Some(thrum_render::capabilities::Reconstructor::Taau)
        );
        assert!(
            control
                .pipeline_creation_count()
                .expect("creation instrumentation is enabled")
                > 3
        );
        for role in ["depth", "motion", "reactive"] {
            assert!(control.storage_report().contains(&format!("role={role}")));
        }
        let graph = control.scene_graph().expect("inspect the prepared graph");
        let names = graph.pass_names().collect::<Vec<_>>();
        report_control_inventory(recipe, &graph, &control);

        for pass in [
            "atmosphere sky view",
            "atmosphere stars",
            "synthetic Sun shadow near",
            "synthetic cluster build",
            "camera visibility",
            "synthetic forward opaque",
            "portable TAAU",
        ] {
            assert!(
                names.contains(&pass),
                "3D control missing {pass}: {names:?}"
            );
        }
        let output3 = fixture::drawable(&device3, extent);
        assert!(
            control
                .drive(
                    Duration::ZERO,
                    Some(&SurfaceOutput {
                        view: &output3,
                        extent
                    })
                )
                .expect("drive the real frame executor")
                .surface_presented
        );
        let completed = fixture::drain(&mut control);
        assert!(
            completed[0]
                .gpu_pass_ns
                .as_ref()
                .expect("required prepared state or timing sample")
                .get("synthetic forward opaque")
                .is_some()
        );
        println!(
            "{recipe}: 2D/3D HAL buffers, textures, queries {counts:?}/{counts3:?}; 3D named passes {names:?}"
        );
    }
}

#[cfg(feature = "creation-counters")]
#[expect(
    clippy::print_stdout,
    reason = "the proof compares the 3D inventory with the pre-change run"
)]
fn report_control_inventory(
    recipe: &str,
    graph: &thrum_render::graph::CompiledGraph,
    control: &fixture::Host,
) {
    let pipelines = control
        .pipeline_creation_count()
        .expect("creation counters");
    let storage = control.storage_report();
    let attachment_storage: Vec<_> = graph
        .attachment_storage
        .iter()
        .map(|entry| entry.reason)
        .collect();
    println!(
        "{recipe}: 3D control snapshot: {} transient slots; {attachment_storage:?}; {} pipelines; {:?}",
        graph.transient_slots, pipelines, storage,
    );
}

#[cfg(feature = "creation-counters")]
fn allocations(device: &wgpu::Device) -> (isize, isize, isize) {
    let hal = device.get_internal_counters().hal;
    (
        hal.buffers.read(),
        hal.textures.read(),
        hal.query_sets.read(),
    )
}

#[cfg(feature = "creation-counters")]
fn settle_uploads(device: &wgpu::Device, queue: &wgpu::Queue) {
    let uploads = queue.submit([]);
    device
        .poll(wgpu::PollType::Wait {
            submission_index: Some(uploads),
            timeout: Some(Duration::from_secs(10)),
        })
        .expect("retire pending initialization uploads");
}

/// One device case for the 2D scene's admission: it refuses each 3D request without changing
/// the sprite scene, and attaches and runs only upload and simulate before the sprites.
#[test]
fn admits_only_2d_requests_and_runs_upload_and_simulate_before_sprites() {
    rejects_each_3d_request_without_changing_the_sprite_scene();
    attaches_and_runs_only_upload_and_simulate_before_sprites();
}

fn rejects_each_3d_request_without_changing_the_sprite_scene() {
    let Some(thrum_test_support::Opened {
        device,
        queue,
        capabilities: caps,
        ..
    }) = fixture::open("2D admission", fixture::RECIPES[0])
    else {
        return;
    };
    let (source, sprites) = inputs();
    let mut host = fixture::host(
        &caps,
        &queue,
        EXTENT,
        source.clone(),
        sprites.sheets[0].sheet.clone(),
    );
    assert_eq!(host.quality_knobs(), Vec::<QualityKnob>::new());
    assert!(matches!(
        host.set_quality_knob("Sun penumbra", 1),
        Err(QualityError::NoContribution)
    ));
    let reference = fixture::capture(&mut host, &device, EXTENT, CaptureSource::Sdr).rgba;
    for (label, requests) in [
        (
            "temporal sampling",
            SpriteSceneRequests {
                temporal_sampling: true,
                ..Default::default()
            },
        ),
        (
            "camera culling mode Direct",
            SpriteSceneRequests {
                culling: Some(CullMode::Direct),
                ..Default::default()
            },
        ),
        (
            "camera culling mode Frustum",
            SpriteSceneRequests {
                culling: Some(CullMode::Frustum),
                ..Default::default()
            },
        ),
        (
            "camera culling mode Occlusion",
            SpriteSceneRequests {
                culling: Some(CullMode::Occlusion),
                ..Default::default()
            },
        ),
        (
            "reconstructor Taau",
            SpriteSceneRequests {
                reconstruction: Reconstruction::Taau,
                ..Default::default()
            },
        ),
        (
            "reconstructor Reference",
            SpriteSceneRequests {
                reconstruction: Reconstruction::Reference,
                ..Default::default()
            },
        ),
    ] {
        let result = pollster::block_on(FrameHost::new_2d(
            &caps,
            &queue,
            fixture::scene_config(EXTENT),
            fixture::World::default(),
            source.clone(),
            sprites.clone(),
            requests,
        ));
        let error = result.err().expect("3D-only request was admitted");
        assert!(error.to_string().contains(label), "{error}");
        assert_unchanged(&mut host, &device, &reference);
    }
    for (stage, late, label) in [
        (Some(SceneDrawStage::Shadow), false, "shadow stage"),
        (Some(SceneDrawStage::Opaque), false, "opaque stage"),
        (None, true, "after-opaque stage"),
    ] {
        let entry = Contribution {
            stage,
            late,
            ..Default::default()
        };
        let error = host
            .set_scene_contribution(Box::new(entry))
            .expect_err("a 3D contribution is refused by the 2D scene");
        assert!(error.to_string().contains(label), "{error}");
        assert_unchanged(&mut host, &device, &reference);
    }
}

fn assert_unchanged(host: &mut fixture::Host, device: &wgpu::Device, reference: &[u8]) {
    assert_eq!(host.scene_kind(), SceneKind::TwoD);
    assert_eq!(
        host.scene_graph()
            .expect("inspect the prepared graph")
            .pass_names()
            .collect::<Vec<_>>(),
        PLAIN
    );
    assert_eq!(
        host.scene_graph_variant(true)
            .expect("inspect the prepared capture graph")
            .pass_names()
            .collect::<Vec<_>>(),
        CAPTURE
    );
    assert_eq!(
        fixture::capture(host, device, EXTENT, CaptureSource::Sdr).rgba,
        reference
    );
}

#[expect(
    clippy::print_stdout,
    reason = "the case reports what Metal saw, as it did when it ran alone"
)]
fn attaches_and_runs_only_upload_and_simulate_before_sprites() {
    let Some(thrum_test_support::Opened {
        device,
        queue,
        capabilities: caps,
        ..
    }) = fixture::open("2D upload and simulate", "portable")
    else {
        return;
    };
    let (mut source, sprites) = inputs();
    source.centre = [10.0, 5.0];
    source.rows[0].position = [13.0, 3.0];
    let mut host = fixture::host(
        &caps,
        &queue,
        EXTENT,
        source,
        sprites.sheets[0].sheet.clone(),
    );
    let entry = Contribution::default();
    let actions = std::sync::Arc::clone(&entry.actions);
    host.set_scene_contribution(Box::new(entry))
        .expect("attach the upload and simulation contribution");
    assert_eq!(
        host.scene_graph()
            .expect("inspect the prepared graph")
            .pass_names()
            .collect::<Vec<_>>(),
        [
            "contribution upload",
            "effect 0: simulation witness",
            PLAIN[0],
            PLAIN[1],
            PLAIN[2]
        ]
    );
    let output = fixture::drawable(&device, EXTENT);
    assert!(
        host.drive(
            Duration::ZERO,
            Some(&SurfaceOutput {
                view: &output,
                extent: EXTENT
            })
        )
        .expect("drive the real frame executor")
        .surface_presented
    );
    let completed = fixture::drain(&mut host);
    assert_eq!(
        *actions.lock().expect("contribution log is not poisoned"),
        ["rebuild", "upload", "simulate", "submitted"]
    );
    let times = completed[0]
        .gpu_pass_ns
        .as_ref()
        .expect("required prepared state or timing sample");
    assert!(times.get("effect 0: simulation witness").is_some());
    let image = fixture::capture(&mut host, &device, EXTENT, CaptureSource::Sdr);
    let pixel = (28 * EXTENT[0] as usize + 38) * 4;
    assert_eq!(image.rgba[pixel..pixel + 4], [225, 6, 104, 255]);
    assert_eq!(image.rgba[pixel - 4..pixel], [0, 0, 0, 255]);
    println!(
        "Metal upload and simulate see camera (10, 5) and project the sprite pivot to (38, 28)"
    );
}

#[derive(Default)]
struct Contribution {
    stage: Option<SceneDrawStage>,
    late: bool,
    prepared: Option<(wgpu::Buffer, thrum_render::runtime::ComputePipeline)>,
    actions: std::sync::Arc<std::sync::Mutex<Vec<&'static str>>>,
}

fn assert_contribution_view(frame: &ContributionFrame) {
    assert_eq!(
        frame.camera.map(f32::to_bits),
        [10.0_f32, 5.0, 0.0].map(f32::to_bits)
    );
    let clip = glam::Mat4::from_cols_array_2d(&frame.view_proj)
        .project_point3(glam::Vec3::new(13.0, 3.0, 0.0));
    let x = (clip.x + 1.0) * 32.0;
    let y = (1.0 - clip.y) * 24.0;
    assert!(
        (x - 38.0).abs() < 1e-5 && (y - 28.0).abs() < 1e-5,
        "{x}, {y}"
    );
}

impl SceneContribution for Contribution {
    fn draw_stages(&self) -> Vec<SceneDrawStage> {
        self.stage.into_iter().collect()
    }
    fn rebuild(&mut self, _: &SceneSurface<'_>) -> Result<(), FrameError> {
        panic!("called 3D rebuild")
    }
    fn rebuild_2d(&mut self, surface: &SpriteContributionSurface<'_>) -> Result<(), FrameError> {
        self.actions
            .lock()
            .expect("contribution log is not poisoned")
            .push("rebuild");
        let device = surface.capabilities.site();
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sprite contribution staging witness"),
            size: 4,
            usage: wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl("@compute @workgroup_size(1) fn update() {}".into()),
        });
        let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &shader,
            entry_point: Some("update"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        self.prepared = Some((buffer, pipeline));
        Ok(())
    }
    fn effect_graph(&self) -> EffectGraph {
        EffectGraph {
            passes: vec![EffectPass {
                name: "simulation witness".into(),
                cadence: EffectCadence::EveryFrame,
                async_eligible: false,
                accesses: vec![],
            }],
            after_opaque: self
                .late
                .then(|| AfterOpaquePass {
                    name: "late draw".into(),
                    kind: AfterOpaqueKind::Render,
                    cadence: EffectCadence::EveryFrame,
                    accesses: vec![],
                    depth: false,
                    write_depth: false,
                    refraction: false,
                    images: thrum_render::contribution::AfterOpaqueImages::None,
                })
                .into_iter()
                .collect(),
            ..EffectGraph::default()
        }
    }
    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: true,
            compute: false,
        }
    }
    fn encode_upload(&mut self, encoder: &mut wgpu::CommandEncoder, frame: &ContributionFrame) {
        assert_contribution_view(frame);
        self.actions
            .lock()
            .expect("contribution log is not poisoned")
            .push("upload");
        encoder.clear_buffer(
            &self
                .prepared
                .as_ref()
                .expect("required prepared state or timing sample")
                .0,
            0,
            None,
        );
    }
    fn encode_effect(
        &mut self,
        index: usize,
        pass: &mut wgpu::ComputePass<'_>,
        frame: &ContributionFrame,
    ) {
        assert_contribution_view(frame);
        assert_eq!(index, 0);
        self.actions
            .lock()
            .expect("contribution log is not poisoned")
            .push("simulate");
        pass.set_pipeline(
            &self
                .prepared
                .as_ref()
                .expect("required prepared state or timing sample")
                .1,
        );
        pass.dispatch_workgroups(1, 1, 1);
    }
    fn encode_compute(&mut self, _: &mut wgpu::ComputePass<'_>, _: &ContributionFrame) {
        panic!("unexpected legacy compute")
    }
    fn draw(&self, _: &mut wgpu::RenderPass<'_>) {
        panic!("unexpected opaque draw")
    }
    fn submitted(&mut self, advanced: bool) {
        assert!(advanced);
        self.actions
            .lock()
            .expect("contribution log is not poisoned")
            .push("submitted");
    }
}

#[test]
fn retained_3d_graphs_match_the_starting_commit() {
    let Some(gpu) = thrum_test_support::gpu("3D graph baseline", Some(wgpu::Backend::Metal)) else {
        return;
    };
    let actual = graph_snapshot::snapshot(&gpu);
    let baseline = include_str!("support/scene-3d-starting.txt");
    assert_eq!(
        actual, baseline,
        "3D pass order, attachment residency or transient lifetimes changed"
    );
}

#[test]
#[cfg(all(target_os = "macos", feature = "creation-counters"))]
fn float_mode_retires_the_8_bit_attachment_and_only_runs_two_plain_passes() {
    use thrum_render::{runtime::CaptureLimits, synthetic::CaptureSource};

    const FLOAT_PASSES: [&str; 2] = ["sprites", "V1 surface present"];
    generation_prepares_only_the_sprite_and_output_resources();
    for recipe in fixture::RECIPES {
        let Some(thrum_test_support::Opened {
            device,
            queue,
            capabilities,
            ..
        }) = fixture::open("float sprite inventory", recipe)
        else {
            return;
        };
        let (policy, scene) = inputs();
        let mut host =
            fixture::host_for_format(&capabilities, &queue, EXTENT, policy, scene, fixture::FLOAT);
        let surface = fixture::drawable_for_format(&device, EXTENT, fixture::FLOAT);
        settle_uploads(&device, &queue);
        let counts = allocations(&device);
        let storage = host.storage_report();
        let graph = host.scene_graph().expect("inspect plain float graph");
        assert_eq!(graph.pass_names().collect::<Vec<_>>(), FLOAT_PASSES);
        assert_eq!(graph.transient_slots, 1);
        assert!(!storage.contains("SDR output"));
        assert_eq!(
            storage
                .matches("unique textures/nominal bytes=(1, 24576)")
                .count(),
            2
        );
        let pipelines = host.creation_report().pipelines;
        assert_eq!(pipelines.iter().map(|row| row.render).sum::<u64>(), 4);
        assert_eq!(
            pipelines
                .iter()
                .map(|row| row.compute + row.mesh)
                .sum::<u64>(),
            0
        );
        for before_capture in [true, false] {
            if !before_capture {
                host.enable_submitted_capture_from(
                    60,
                    CaptureLimits::default(),
                    CaptureSource::Sdr,
                )
                .expect("enable named 8-bit tap");
                assert!(
                    host.storage_report()
                        .contains("SDR output Rgba8Unorm bytes=12288")
                );
                assert_eq!(
                    host.scene_graph_variant(true)
                        .expect("inspect 8-bit capture graph")
                        .pass_names()
                        .collect::<Vec<_>>(),
                    CAPTURE,
                );
                fixture::submit(&mut host, &surface, EXTENT);
                let image = fixture::submitted(&mut host, EXTENT, CaptureSource::Sdr);
                host.recycle_submitted_image(image);
                // Also leave a submitted frame in flight at disable.
                fixture::submit(&mut host, &surface, EXTENT);
                assert_eq!(host.pending_frames(), 1);
                host.disable_submitted_capture();
                assert_eq!(
                    host.storage_report()
                        .matches("SDR output Rgba8Unorm bytes=12288")
                        .count(),
                    1,
                    "only the pending slot retains its 8-bit display image"
                );
            }
            fixture::submit(&mut host, &surface, EXTENT);
            let submitted = host.last_submission().expect("submitted float frame");
            let completed = fixture::drain(&mut host);
            let sample = completed
                .iter()
                .find(|s| s.submission_order == submitted)
                .expect("retired float frame");
            assert_eq!(
                sample
                    .gpu_pass_ns
                    .as_ref()
                    .expect("float pass timings")
                    .passes()
                    .iter()
                    .map(|pass| pass.name.as_ref())
                    .collect::<Vec<_>>(),
                FLOAT_PASSES,
            );
            settle_uploads(&device, &queue);
            assert_eq!(host.storage_report(), storage);
            assert_eq!(
                host.scene_graph()
                    .expect("reinspect plain float graph")
                    .transient_slots,
                1
            );
            assert_eq!(allocations(&device), counts);
            assert_eq!(host.submitted_capture_usage(), None);
        }
        host.enable_submitted_capture_from(61, CaptureLimits::default(), CaptureSource::Sdr)
            .expect("enable the 8-bit tap before checking idle disable");
        fixture::submit(&mut host, &surface, EXTENT);
        let image = fixture::submitted(&mut host, EXTENT, CaptureSource::Sdr);
        host.recycle_submitted_image(image);
        fixture::drain(&mut host);
        assert_eq!(host.pending_frames(), 0);
        assert_eq!(
            host.storage_report()
                .matches("SDR output Rgba8Unorm bytes=12288")
                .count(),
            2
        );
        host.disable_submitted_capture();
        assert_eq!(
            host.storage_report(),
            storage,
            "idle disable must release both display images before another poll"
        );
        assert_eq!(host.submitted_capture_usage(), None);
        settle_uploads(&device, &queue);
        assert_eq!(allocations(&device), counts);
        println!("{recipe}: idle disable restored storage immediately with zero frames pending");

        println!(
            "{recipe}: float-only passes {FLOAT_PASSES:?}, 1 slot, HAL counts {counts:?} restored"
        );
    }
}

/// WP12.3: a 2D scene that declares no lighting compiles, creates and submits what
/// it did before lights existed; a lit scene adds one pass, the light pass before
/// the sprite pass, and creates nothing after its first pictures. The creation
/// counters need `--features creation-counters`; without it the case proves the
/// pass lists, the resident storage and the submitted pixels. One device case.
#[cfg(test)]
mod lighting {
    use crate::fixture;
    use crate::support::sprite_lit_fixture as lit;
    use std::fmt::Write as _;
    use thrum_render::{
        runtime::CaptureLimits,
        sprite::{SpriteLight, SpriteLighting, SpriteRect, SpriteRow, SpriteScene},
        synthetic::CaptureSource,
    };

    /// The unlit 2D graph record of `interface_absent`'s snapshot: pass list, order,
    /// storage, lifetimes and resident storage for each recipe, display mode and capture.
    fn snapshot_2d(
        gpu: &thrum_test_support::Gpu,
        lighting: Option<SpriteLighting>,
    ) -> (String, Vec<Vec<String>>) {
        let mut record = String::new();
        let mut passes = Vec::new();
        for recipe in fixture::RECIPES {
            let (device, queue, caps) = fixture::metal(gpu, recipe, 1);
            lit::watch_device(&device);
            for format in [fixture::FORMAT, fixture::FLOAT] {
                let extent = [16, 12];
                let sheet = fixture::sheet(
                    [1, 1],
                    &[255; 4],
                    &[SpriteRect {
                        origin: [0; 2],
                        size: [1; 2],
                    }],
                );
                let mut scene = SpriteScene::new(sheet, 1);
                scene.set_lighting(lighting);
                let source = fixture::Scene::new(vec![SpriteRow::new(0, [0.0; 2])], 1);
                let mut host =
                    fixture::host_for_format(&caps, &queue, extent, source, scene, format);
                for capture in [
                    None,
                    Some(CaptureSource::Sdr),
                    Some(CaptureSource::SceneLinear),
                ] {
                    if let Some(capture) = capture {
                        host.enable_submitted_capture_from(1, CaptureLimits::default(), capture)
                            .expect("prepare the captured graph");
                    }
                    let graph = host
                        .scene_graph_variant(capture.is_some())
                        .expect("prepared 2D graph");
                    writeln!(record, "2D {recipe} {format:?} {capture:?}").expect("write");
                    writeln!(
                        record,
                        "{:?} order={:?} slots={}",
                        graph.pass_names().collect::<Vec<_>>(),
                        graph.pass_order,
                        graph.transient_slots
                    )
                    .expect("write");
                    writeln!(
                        record,
                        "storage={:?}\nlifetimes={:?}",
                        graph.attachment_storage, graph.lifetimes
                    )
                    .expect("write");
                    writeln!(record, "{}", host.storage_report()).expect("write");
                    passes.push(graph.pass_names().map(str::to_owned).collect());
                    #[cfg(feature = "creation-counters")]
                    {
                        let counts = host.creation_report();
                        let light = |label: &str| label.contains("light");
                        assert_eq!(
                            lighting.is_some(),
                            counts.pipelines.iter().any(|row| light(row.label))
                                || counts.named_pipelines.keys().any(|label| light(label)),
                            "{recipe} {format:?}: a light pipeline exactly when the scene is lit"
                        );
                    }
                    host.disable_submitted_capture();
                }
            }
        }
        (record, passes)
    }

    fn lighting_costs_nothing_unasked_in_the_pass_list_and_storage() {
        let Some(gpu) = thrum_test_support::gpu("lighting absent", Some(wgpu::Backend::Metal))
        else {
            return;
        };
        let (revision, expected) = include_str!("fixtures/lighting_absent.txt")
            .split_once('\n')
            .expect("baseline revision and graph records");
        // The commit before RENDER-2D WP12, in both display modes and every capture.
        assert_eq!(revision, "1f83f22d3");
        let (unlit, unlit_passes) = snapshot_2d(&gpu, None);
        for (line, (before, after)) in expected.lines().zip(unlit.lines()).enumerate() {
            assert_eq!(before, after, "an unlit 2D scene's record, line {line}");
        }
        assert_eq!(expected.lines().count(), unlit.lines().count());
        assert!(
            !unlit.contains("light"),
            "no light buffer or storage unasked"
        );

        let (lit_record, lit_passes) = snapshot_2d(&gpu, Some(SpriteLighting::default()));
        assert_eq!(lit_passes.len(), unlit_passes.len());
        for (lit, unlit) in lit_passes.iter().zip(&unlit_passes) {
            let mut expected = unlit.clone();
            let sprites = expected
                .iter()
                .position(|pass| pass == "sprites")
                .expect("a sprite pass");
            expected.insert(sprites, "sprite lights".to_owned());
            assert_eq!(
                lit, &expected,
                "one pass more, the light pass, before the sprite pass"
            );
        }
        // The 16 by 12 view's light buffer is half its extent on each axis.
        assert!(lit_record.contains("sprite light buffer Rgba16Float 8x6"));
        assert!(lit_record.contains("sprite lights bytes=12288"));
        println!(
            "an unlit scene's record equals the record at {revision}; a lit scene adds the light pass"
        );
    }

    fn lighting_costs_nothing_unasked_and_dithers_only_a_lit_scene() {
        for recipe in fixture::RECIPES {
            let Some(opened) = fixture::open("lighting absent dither", recipe) else {
                return;
            };
            // A flat colour 0.4 of a code above code 100 shows a dither where there is one.
            let tint = ((100.4_f32 / 255.0 + 0.055) / 1.055).powf(2.4);
            let mut source = lit::Lit::new([1.0; 3], Vec::new());
            let mut flat = lit::block(lit::WHITE_FRAME, [80, 8], [120, 56], 1);
            flat.tint = [tint, tint, tint, 1.0];
            source.base.rows.push(flat);
            let mut codes = Vec::new();
            for lighting in [None, lit::lighting(false)] {
                let mut host = lit::host(
                    &opened.capabilities,
                    &opened.queue,
                    source.clone(),
                    lighting,
                    fixture::FORMAT,
                );
                let image = lit::codes(&mut host, &opened.device);
                // The aligned card and swatches still leave their source texels.
                for i in 0..256 {
                    let [x, y] = [
                        lit::CARD_AT[0][0] + 2 * (i % 16),
                        lit::CARD_AT[0][1] + 2 * (i / 16),
                    ];
                    assert_eq!(
                        image.at([x, y]),
                        lit::card_texel(i),
                        "{recipe} {lighting:?}"
                    );
                }
                let flat: Vec<_> = (10..54)
                    .flat_map(|y| (82..118).map(move |x| [x, y]))
                    .map(|pixel| image.at(pixel)[0])
                    .collect();
                codes.push(flat);
            }
            assert!(
                codes[0].iter().all(|&code| code == 100),
                "{recipe}: a scene with no lighting submits no dither"
            );
            let raised = codes[1].iter().copied().filter(|code| *code == 101).count();
            assert!(
                codes[1].iter().all(|&code| code == 100 || code == 101)
                    && raised > codes[1].len() / 4,
                "{recipe}: the lit scene's dither rounds some of the flat colour up ({raised})"
            );
            println!(
                "{recipe}: unlit flat colour all code 100; lit {raised} of {} at 101",
                codes[1].len()
            );
        }
    }

    #[cfg(feature = "creation-counters")]
    #[derive(Debug, PartialEq, Eq)]
    struct Live([isize; 8], u64);

    #[cfg(feature = "creation-counters")]
    fn live(host: &lit::LitHost, device: &wgpu::Device) -> Live {
        let hal = device.get_internal_counters().hal;
        let pipelines = host
            .creation_report()
            .pipelines
            .iter()
            .map(|row| row.render + row.compute + row.mesh)
            .sum();
        Live(
            [
                hal.buffers.read(),
                hal.textures.read(),
                hal.texture_views.read(),
                hal.bind_groups.read(),
                hal.render_pipelines.read(),
                hal.compute_pipelines.read(),
                hal.shader_modules.read(),
                hal.samplers.read(),
            ],
            pipelines,
        )
    }

    fn lighting_costs_nothing_unasked_when_lights_appear_multiply_or_change() {
        for recipe in fixture::RECIPES {
            let Some(opened) = fixture::open("lit scene creates nothing in play", recipe) else {
                return;
            };
            let mut host = lit::host(
                &opened.capabilities,
                &opened.queue,
                lit::Lit::new(lit::AMBIENT, Vec::new()),
                lit::lighting(false),
                fixture::FORMAT,
            );
            let output = fixture::drawable(&opened.device, lit::EXTENT);
            let picture = |host: &mut lit::LitHost| {
                fixture::submit(host, &output, lit::EXTENT);
                let samples = fixture::drain(host);
                samples
                    .last()
                    .and_then(|sample| sample.sprites)
                    .expect("a sprite frame record")
            };
            for _ in 0..3 {
                picture(&mut host);
            }
            #[cfg(feature = "creation-counters")]
            let first = live(&host, &opened.device);
            let storage = host.storage_report();
            // The first light appears.
            host.source_mut().lights = vec![lit::light_at(lit::LIGHT_PIXEL, [1.0; 3], 10.0, 2.0)];
            assert_eq!(picture(&mut host).lights, 1);
            // The lights go from 1 to 256, all in view.
            host.source_mut().lights = (0..256)
                .map(|index| {
                    SpriteLight::point(
                        [
                            f64::from(index % 32) * 3.0 - 48.0,
                            f64::from(index / 32) * 6.0 - 24.0,
                        ],
                        [0.1, 0.08, 0.05],
                        4.0,
                    )
                })
                .collect();
            let stats = picture(&mut host);
            assert_eq!((stats.lights, stats.dropped_lights), (256, 0));
            // The ambient colour changes.
            host.source_mut().ambient = [0.6, 0.1, 0.05];
            picture(&mut host);
            assert_eq!(host.storage_report(), storage);
            #[cfg(feature = "creation-counters")]
            {
                assert_eq!(live(&host, &opened.device), first, "{recipe}");
                let report = host.creation_report();
                assert_eq!(
                    report.violations, 0,
                    "{recipe}: no pipeline after readiness"
                );
            }
            println!("{recipe}: lights 0 → 1 → 256 and a new ambient colour created nothing");
        }
    }

    #[test]
    fn lighting_costs_nothing_unasked() {
        // No case leaves an uncaptured error on a device it prepared a scene on.
        lighting_costs_nothing_unasked_in_the_pass_list_and_storage();
        lit::assert_no_device_error("pass lists and storage");
        lighting_costs_nothing_unasked_and_dithers_only_a_lit_scene();
        lit::assert_no_device_error("dither");
        lighting_costs_nothing_unasked_when_lights_appear_multiply_or_change();
        lit::assert_no_device_error("lights appear, multiply and change");
    }
}
