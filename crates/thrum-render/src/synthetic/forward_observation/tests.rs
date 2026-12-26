use super::*;
use crate::contribution::{
    AfterOpaqueImages, AfterOpaqueKind, AfterOpaquePass, ContributionFrame, ContributionPasses,
    EffectAccess, EffectCadence, EffectGraph, EffectPass, SceneContribution, SceneContributions,
    SceneDrawStage, SceneSurface,
};
use crate::graph::{Access, AccessKind, CompiledGraph, FrameGraph, PassBody, PassScope};
use crate::pass_key::{PassKey, PipelineRole};
use crate::runtime::FrameError;
use crate::synthetic::{CaptureSource, after_opaque, scene_graph};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

fn primary_depth_uses_memoryless(
    recipe: Recipe,
    graph: &CompiledGraph,
    depth: &ResourceId,
    armed_observation_depth: bool,
) -> bool {
    !armed_observation_depth && recipe == Recipe::AppleTile && graph.memoryless_eligible(depth)
}

#[derive(Clone, Default)]
struct CpuSceneGraphOptions {
    mode: ForwardObservationMode,
    capture_source: CaptureSource,
    sampled_night: bool,
    temporal_inputs: bool,
    reconstruction_reader: bool,
    effect_graph: EffectGraph,
}

struct SyntheticGraphFixture {
    day: CompiledGraph,
    day_readback: CompiledGraph,
    night: Option<CompiledGraph>,
    depth: ResourceId,
    scene: ResourceId,
    motion: ResourceId,
    reactive: ResourceId,
    identity: Option<ResourceId>,
}

#[expect(
    clippy::too_many_lines,
    reason = "exercises production scene_graph and after_opaque wiring across day, night, simulate, after_opaque and reconstruction"
)]
fn compile_cpu_scene_graph(options: &CpuSceneGraphOptions) -> SyntheticGraphFixture {
    let mut graph = FrameGraph::default();
    let base_key = PipelineKey {
        device_generation: 1,
        revision: 1,
        role: PipelineRole::Opaque.value(),
    };
    let display_key = PipelineRole::Display.key(base_key);
    let stars_key = PipelineRole::Stars.key(base_key);
    let taau_key = PipelineRole::Taau.key(base_key);
    let history_key = PipelineRole::History.key(base_key);
    let mut keys = BTreeSet::from([base_key, display_key, stars_key, taau_key, history_key]);
    let extent = [64, 32];
    let [width, height] = extent;

    let mut accesses = Vec::new();
    let effect_resources = options
        .effect_graph
        .append(&mut graph, base_key, &mut keys, &[])
        .unwrap();
    accesses.extend_from_slice(&effect_resources.opaque_reads);

    let [depth, scene, motion, reactive] = scene_graph::forward_attachments_for(
        &options.effect_graph,
        options.sampled_night || options.temporal_inputs || options.reconstruction_reader,
        options.temporal_inputs || options.reconstruction_reader,
        false,
        &mut graph,
        &mut accesses,
        extent,
        options.capture_source,
        options.mode,
    )
    .unwrap();

    let identity_reads = if options.mode.has_identity() {
        accesses
            .iter()
            .filter(|access| {
                !matches!(
                    access.kind,
                    AccessKind::AttachmentClear
                        | AccessKind::AttachmentLoad
                        | AccessKind::DepthAttachmentRead
                )
            })
            .cloned()
            .collect()
    } else {
        Vec::new()
    };

    let forward = graph.declare(
        PassKey::Opaque,
        PassBody {
            scope: PassScope::View(1),
            pipeline: Some(base_key),
            accesses,
            external_side_effect: true,
        },
    );

    let (identity, last_opaque, obs_copy) = scene_graph::wire_forward_observation(
        &mut graph,
        &mut keys,
        base_key,
        extent,
        &wgpu::Limits::default(),
        forward,
        [&depth, &scene, &motion, &reactive],
        identity_reads,
        options.mode,
    )
    .unwrap();

    // Production epilogue ordering: simulate -> forward (Opaque), last_opaque -> History.
    for &pass in &effect_resources.simulate {
        graph.dependency(pass, forward).unwrap();
    }
    let history_buf = graph
        .resource(
            ResourceDescriptor::Buffer {
                bytes: 64,
                usage: wgpu::BufferUsages::STORAGE,
            },
            ResourceScope::History {
                owner: 1,
                epoch: 1,
                initialized: true,
            },
        )
        .unwrap();
    let history = graph.declare(
        PassKey::History,
        PassBody {
            scope: PassScope::View(1),
            pipeline: Some(history_key),
            accesses: vec![Access::new(history_buf, 0..64, AccessKind::StorageWrite)],
            external_side_effect: false,
        },
    );
    graph.dependency(last_opaque, history).unwrap();

    let early_stars = if options.sampled_night && !options.effect_graph.after_opaque.is_empty() {
        let pass = graph.declare(
            PassKey::Stars,
            PassBody {
                scope: PassScope::View(1),
                pipeline: Some(stars_key),
                accesses: vec![
                    Access::new(depth.clone(), 0..1, AccessKind::SampledRead),
                    Access::new(scene.clone(), 0..1, AccessKind::AttachmentLoad),
                    Access::new(motion.clone(), 0..1, AccessKind::AttachmentLoad),
                    Access::new(reactive.clone(), 0..1, AccessKind::AttachmentLoad),
                ],
                external_side_effect: false,
            },
        );
        graph.dependency(last_opaque, pass).unwrap();
        Some(pass)
    } else {
        None
    };

    let late = after_opaque::append_after_opaque_passes(
        &options.effect_graph,
        base_key,
        &mut graph,
        &mut keys,
        [&depth, &scene, &motion, &reactive],
        extent,
        &effect_resources,
        &[],
        (last_opaque, early_stars.unwrap_or(last_opaque)),
    )
    .unwrap();

    let taau = if options.reconstruction_reader {
        let taau_out = graph
            .resource(
                ResourceDescriptor::Texture {
                    dimension: TextureKind::D2,
                    width,
                    height,
                    layers: 1,
                    mips: 1,
                    samples: 1,
                    format: SCENE_FORMAT,
                    usage: wgpu::TextureUsages::STORAGE_BINDING
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                },
                ResourceScope::Transient,
            )
            .unwrap();
        let pass = graph.declare(
            PassKey::Taau,
            PassBody {
                scope: PassScope::View(1),
                pipeline: Some(taau_key),
                accesses: vec![
                    Access::new(scene.clone(), 0..1, AccessKind::SampledRead),
                    Access::new(depth.clone(), 0..1, AccessKind::SampledRead),
                    Access::new(motion.clone(), 0..1, AccessKind::SampledRead),
                    Access::new(reactive.clone(), 0..1, AccessKind::SampledRead),
                    Access::new(taau_out.clone(), 0..1, AccessKind::StorageWrite),
                ],
                external_side_effect: false,
            },
        );
        Some((taau_out, pass))
    } else {
        None
    };

    late.order_consumers(&mut graph, [taau.as_ref().map(|(_, pass)| *pass)])
        .unwrap();

    let display_colour = taau
        .as_ref()
        .map_or_else(|| scene.clone(), |(out, _)| out.clone());
    let output = graph
        .resource(
            ResourceDescriptor::Texture {
                dimension: TextureKind::D2,
                width,
                height,
                layers: 1,
                mips: 1,
                samples: 1,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            },
            ResourceScope::Transient,
        )
        .unwrap();
    let display = graph.declare(
        PassKey::Display,
        PassBody {
            scope: PassScope::View(1),
            pipeline: Some(display_key),
            accesses: vec![
                Access::new(display_colour, 0..1, AccessKind::SampledRead),
                Access::new(motion.clone(), 0..1, AccessKind::SampledRead),
                Access::new(output.clone(), 0..1, AccessKind::AttachmentClear),
            ],
            external_side_effect: true,
        },
    );
    late.order_consumers(&mut graph, [Some(display)]).unwrap();
    if let Some(copy) = obs_copy {
        for consumer in [
            early_stars,
            late.first,
            Some(display),
            taau.as_ref().map(|(_, pass)| *pass),
        ]
        .into_iter()
        .flatten()
        {
            graph.dependency(copy, consumer).unwrap();
        }
    }

    let readback_src = match options.capture_source {
        CaptureSource::SceneLinear => &scene,
        _ => &output,
    };
    let readback_dst = graph
        .resource(
            ResourceDescriptor::Buffer {
                bytes: 256 * 32,
                usage: wgpu::BufferUsages::COPY_DST,
            },
            ResourceScope::Imported { initialized: false },
        )
        .unwrap();
    let readback_body = PassBody {
        scope: PassScope::View(1),
        pipeline: None,
        accesses: vec![
            Access::new(readback_src.clone(), 0..1, AccessKind::CopyRead),
            Access::new(readback_dst, 0..256 * 32, AccessKind::CopyWrite),
        ],
        external_side_effect: true,
    };

    scene_graph::finalize_observation_day_producers(
        &mut graph,
        options.mode,
        last_opaque,
        [&depth, &scene, &motion, &reactive],
    )
    .unwrap();

    let day_producer = match options.capture_source {
        CaptureSource::SceneLinear => Some(late.colour),
        _ => None,
    };
    let day = graph
        .compile_surface_variant(None, 1, &keys, day_producer, None)
        .unwrap();
    let day_readback = graph
        .compile_surface_variant(
            Some((PassKey::Readback, readback_body)),
            1,
            &keys,
            day_producer,
            None,
        )
        .unwrap();

    let late_stars = if options.sampled_night && early_stars.is_none() {
        let pass = graph.declare(
            PassKey::Stars,
            PassBody {
                scope: PassScope::View(1),
                pipeline: Some(stars_key),
                accesses: vec![
                    Access::new(depth.clone(), 0..1, AccessKind::SampledRead),
                    Access::new(scene.clone(), 0..1, AccessKind::AttachmentLoad),
                    Access::new(motion.clone(), 0..1, AccessKind::AttachmentLoad),
                    Access::new(reactive.clone(), 0..1, AccessKind::AttachmentLoad),
                ],
                external_side_effect: false,
            },
        );
        graph.dependency(last_opaque, pass).unwrap();
        Some(pass)
    } else {
        None
    };

    scene_graph::finalize_observation_night_producers(
        &mut graph,
        options.mode,
        last_opaque,
        obs_copy,
        late_stars,
        [&depth, &scene, &motion, &reactive],
        [Some(display), taau.as_ref().map(|(_, pass)| *pass)],
    )
    .unwrap();

    let night = late_stars.map(|stars| {
        for consumer in [Some(display), taau.as_ref().map(|(_, pass)| *pass)]
            .into_iter()
            .flatten()
        {
            graph.dependency(stars, consumer).unwrap();
        }
        graph
            .compile_surface_variant(None, 1, &keys, None, None)
            .unwrap()
    });

    SyntheticGraphFixture {
        day,
        day_readback,
        night,
        depth,
        scene,
        motion,
        reactive,
        identity,
    }
}

#[test]
fn forward_observation_graph_depth_keeps_stored_depth_and_night_readers() {
    for recipe in [Recipe::AppleTile, Recipe::Portable] {
        let ordinary_day = compile_cpu_scene_graph(&CpuSceneGraphOptions {
            mode: ForwardObservationMode::None,
            ..Default::default()
        });
        assert!(ordinary_day.day.memoryless_eligible(&ordinary_day.depth));
        assert_eq!(
            primary_depth_uses_memoryless(recipe, &ordinary_day.day, &ordinary_day.depth, false),
            recipe == Recipe::AppleTile
        );

        // Depth-only observation on a discardable day switches to stored depth for the read
        // and adds no identity colour output.
        let depth_day = compile_cpu_scene_graph(&CpuSceneGraphOptions {
            mode: ForwardObservationMode::Depth,
            ..Default::default()
        });
        assert!(depth_day.identity.is_none());
        assert!(!depth_day.day.memoryless_eligible(&depth_day.depth));
        assert!(!primary_depth_uses_memoryless(
            recipe,
            &depth_day.day,
            &depth_day.depth,
            true
        ));
        assert_eq!(
            allocates_separate_day_depth(
                recipe,
                false,
                true,
                &ordinary_day.day,
                &ordinary_day.day_readback,
                &ordinary_day.depth,
            ),
            recipe == Recipe::AppleTile,
            "Apple Tile retains transient day depth for unselected frames"
        );
        let names: Vec<_> = depth_day.day.pass_names().collect();
        let opaque_pos = names
            .iter()
            .position(|&name| name == PassKey::Opaque.constant_name())
            .unwrap();
        let copy_pos = names
            .iter()
            .position(|&name| name == PassKey::ForwardObservationCopy.constant_name())
            .unwrap();
        let display_pos = names
            .iter()
            .position(|&name| name == PassKey::Display.constant_name())
            .unwrap();
        assert!(opaque_pos < copy_pos && copy_pos < display_pos);
        assert!(
            !names.contains(&PassKey::ForwardIdentity.constant_name()),
            "depth alone adds no identity continuation pass"
        );
        let opaque_pass = depth_day
            .day
            .pass_bindings()
            .map(|(_, pass)| pass)
            .find(|p| p.key == Some(PassKey::Opaque))
            .unwrap();
        for resource in [
            &depth_day.depth,
            &depth_day.scene,
            &depth_day.motion,
            &depth_day.reactive,
        ] {
            assert!(
                opaque_pass.attachment_ops(resource, 0..1, 0.0f32).is_some(),
                "depth alone keeps 3 colours + 1 depth"
            );
        }
        let opaque_depth = opaque_pass
            .attachment_ops(&depth_day.depth, 0..1, 0.0f32)
            .unwrap();
        assert!(matches!(opaque_depth.load, wgpu::LoadOp::Clear(_)));
        assert_eq!(opaque_depth.store, wgpu::StoreOp::Store);

        // Sampled night keeps its stars reader alongside the depth copy.
        let depth_night = compile_cpu_scene_graph(&CpuSceneGraphOptions {
            mode: ForwardObservationMode::Depth,
            sampled_night: true,
            ..Default::default()
        });
        let night = depth_night.night.as_ref().expect("night graph");
        let night_names: Vec<_> = night.pass_names().collect();
        let night_opaque = night_names
            .iter()
            .position(|&name| name == PassKey::Opaque.constant_name())
            .unwrap();
        let night_copy = night_names
            .iter()
            .position(|&name| name == PassKey::ForwardObservationCopy.constant_name())
            .unwrap();
        let night_stars = night_names
            .iter()
            .position(|&name| name == PassKey::Stars.constant_name())
            .unwrap();
        assert!(night_opaque < night_copy && night_copy < night_stars);
        assert!(!night.memoryless_eligible(&depth_night.depth));
        let stars_pass = night
            .pass_bindings()
            .map(|(_, pass)| pass)
            .find(|p| p.key == Some(PassKey::Stars))
            .unwrap();
        assert!(
            stars_pass
                .reads
                .iter()
                .any(|read| read.resource == depth_night.depth
                    && read.kind == AccessKind::SampledRead)
        );
        let depth_life = night
            .lifetimes
            .iter()
            .find(|life| life.resource == depth_night.depth)
            .unwrap();
        assert!(depth_life.last >= night_stars);
    }
}

#[test]
fn forward_observation_graph_identity_loads_colours_and_depth_clears_code() {
    for recipe in [Recipe::AppleTile, Recipe::Portable] {
        let fixture = compile_cpu_scene_graph(&CpuSceneGraphOptions {
            mode: ForwardObservationMode::DepthAndIdentity,
            sampled_night: true,
            ..Default::default()
        });
        let identity = fixture.identity.as_ref().expect("identity resource");
        let night = fixture.night.as_ref().expect("night graph");
        let names: Vec<_> = night.pass_names().collect();
        let opaque_pos = names
            .iter()
            .position(|&name| name == PassKey::Opaque.constant_name())
            .unwrap();
        let identity_pos = names
            .iter()
            .position(|&name| name == PassKey::ForwardIdentity.constant_name())
            .unwrap();
        let copy_pos = names
            .iter()
            .position(|&name| name == PassKey::ForwardObservationCopy.constant_name())
            .unwrap();
        let stars_pos = names
            .iter()
            .position(|&name| name == PassKey::Stars.constant_name())
            .unwrap();
        let display_pos = names
            .iter()
            .position(|&name| name == PassKey::Display.constant_name())
            .unwrap();
        assert!(opaque_pos < identity_pos);
        assert!(identity_pos < copy_pos);
        assert!(copy_pos < stars_pos && stars_pos < display_pos);

        // Opaque clears and stores all 3 colours + depth for the continuation.
        let passes: Vec<_> = night.pass_bindings().map(|(_, pass)| pass).collect();
        let opaque_pass = passes[opaque_pos];
        for resource in [
            &fixture.depth,
            &fixture.scene,
            &fixture.motion,
            &fixture.reactive,
        ] {
            let ops = opaque_pass.attachment_ops(resource, 0..1, 0.0f32).unwrap();
            assert!(
                matches!(ops.load, wgpu::LoadOp::Clear(_)),
                "opaque clears its attachments"
            );
            assert_eq!(
                ops.store,
                wgpu::StoreOp::Store,
                "opaque stores attachments for identity reload"
            );
        }

        // ForwardIdentity loads the 3 original colours + depth and clears only identity.
        let id_pass = passes[identity_pos];
        for resource in [
            &fixture.depth,
            &fixture.scene,
            &fixture.motion,
            &fixture.reactive,
        ] {
            let ops = id_pass.attachment_ops(resource, 0..1, 0.0f32).unwrap();
            assert!(
                matches!(ops.load, wgpu::LoadOp::Load),
                "identity pass loads original attachment"
            );
        }
        let id_ops = id_pass.attachment_ops(identity, 0..1, 0.0f32).unwrap();
        assert!(
            matches!(id_ops.load, wgpu::LoadOp::Clear(_)),
            "identity pass clears only the code"
        );
        assert_eq!(
            id_ops.store,
            wgpu::StoreOp::Store,
            "identity pass stores code for copy"
        );

        assert!(!night.memoryless_eligible(&fixture.depth));
        assert!(!night.memoryless_eligible(identity));
        assert!(!primary_depth_uses_memoryless(
            recipe,
            night,
            &fixture.depth,
            true
        ));
    }
}

#[test]
fn forward_observation_graph_identity_with_after_opaque_early_stars_simulate_and_taau() {
    for recipe in [Recipe::AppleTile, Recipe::Portable] {
        let mut effect_graph = EffectGraph::default();
        effect_graph.resources.push((
            ResourceDescriptor::Buffer {
                bytes: 64,
                usage: wgpu::BufferUsages::STORAGE,
            },
            ResourceScope::Transient,
        ));
        effect_graph.passes.push(EffectPass {
            name: "water simulate".into(),
            cadence: EffectCadence::EveryFrame,
            async_eligible: false,
            accesses: vec![EffectAccess {
                resource: 0,
                range: 0..64,
                kind: AccessKind::StorageWrite,
                history: None,
                view: None,
            }],
        });
        effect_graph.after_opaque.push(AfterOpaquePass {
            name: "water surface".into(),
            kind: AfterOpaqueKind::LitRender,
            cadence: EffectCadence::EveryFrame,
            depth: false,
            write_depth: true,
            refraction: false,
            images: AfterOpaqueImages::None,
            accesses: vec![EffectAccess {
                resource: 0,
                range: 0..64,
                kind: AccessKind::StorageRead,
                history: None,
                view: None,
            }],
        });
        effect_graph.after_opaque.push(AfterOpaquePass {
            name: "water foam".into(),
            kind: AfterOpaqueKind::Render,
            cadence: EffectCadence::EveryFrame,
            depth: true,
            write_depth: false,
            refraction: false,
            images: AfterOpaqueImages::None,
            accesses: Vec::new(),
        });

        let fixture = compile_cpu_scene_graph(&CpuSceneGraphOptions {
            mode: ForwardObservationMode::DepthAndIdentity,
            capture_source: CaptureSource::SceneLinear,
            sampled_night: true,
            temporal_inputs: true,
            reconstruction_reader: true,
            effect_graph,
        });

        // With after_opaque + stars, early_stars runs inside the compiled day graph,
        // followed by after_opaque, then Taau and Display — no AmbiguousProducer!
        let names: Vec<_> = fixture.day.pass_names().collect();
        let sim_pos = names
            .iter()
            .position(|&n| n.contains("water simulate"))
            .unwrap();
        let opaque_pos = names
            .iter()
            .position(|&n| n == PassKey::Opaque.constant_name())
            .unwrap();
        let id_pos = names
            .iter()
            .position(|&n| n == PassKey::ForwardIdentity.constant_name())
            .unwrap();
        let copy_pos = names
            .iter()
            .position(|&n| n == PassKey::ForwardObservationCopy.constant_name())
            .unwrap();
        let stars_pos = names
            .iter()
            .position(|&n| n == PassKey::Stars.constant_name())
            .unwrap();
        let after_pos = names
            .iter()
            .position(|&n| n.contains("water surface"))
            .unwrap();
        let taau_pos = names
            .iter()
            .position(|&n| n == PassKey::Taau.constant_name())
            .unwrap();
        let display_pos = names
            .iter()
            .position(|&n| n == PassKey::Display.constant_name())
            .unwrap();

        assert!(
            sim_pos < opaque_pos,
            "simulate must run before Opaque, not only ForwardIdentity"
        );
        assert!(opaque_pos < id_pos);
        assert!(id_pos < copy_pos);
        assert!(copy_pos < stars_pos);
        assert!(stars_pos < after_pos);
        assert!(after_pos < taau_pos);
        assert!(taau_pos < display_pos);
        assert!(!fixture.day.memoryless_eligible(&fixture.depth));
        assert!(!primary_depth_uses_memoryless(
            recipe,
            &fixture.day,
            &fixture.depth,
            true
        ));
    }
}

#[test]
fn forward_observation_graph_none_and_colour_only_preserve_original_passes_and_usages() {
    for recipe in [Recipe::AppleTile, Recipe::Portable] {
        for source in [CaptureSource::Sdr, CaptureSource::SceneLinear] {
            let none = compile_cpu_scene_graph(&CpuSceneGraphOptions {
                mode: ForwardObservationMode::None,
                capture_source: source,
                ..Default::default()
            });
            assert!(none.identity.is_none());
            let day_names: Vec<_> = none.day.pass_names().collect();
            let rb_names: Vec<_> = none.day_readback.pass_names().collect();
            assert!(!day_names.contains(&PassKey::ForwardIdentity.constant_name()));
            assert!(!day_names.contains(&PassKey::ForwardObservationCopy.constant_name()));
            assert!(!rb_names.contains(&PassKey::ForwardIdentity.constant_name()));
            assert!(!rb_names.contains(&PassKey::ForwardObservationCopy.constant_name()));
            assert!(rb_names.contains(&PassKey::Readback.constant_name()));
            assert!(none.day.memoryless_eligible(&none.depth));
            assert!(none.day_readback.memoryless_eligible(&none.depth));
            assert_eq!(
                primary_depth_uses_memoryless(recipe, &none.day_readback, &none.depth, false),
                recipe == Recipe::AppleTile
            );
            assert!(!allocates_separate_day_depth(
                recipe,
                false,
                false,
                &none.day,
                &none.day_readback,
                &none.depth
            ));
            let depth_desc = none.day.resource_descriptor(&none.depth).unwrap();
            match depth_desc {
                ResourceDescriptor::Texture { usage, .. } => {
                    assert_eq!(*usage, wgpu::TextureUsages::RENDER_ATTACHMENT);
                }
                _ => panic!("expected depth texture"),
            }
            let scene_desc = none.day.resource_descriptor(&none.scene).unwrap();
            match scene_desc {
                ResourceDescriptor::Texture { usage, .. } => {
                    assert_eq!(
                        usage.contains(wgpu::TextureUsages::COPY_SRC),
                        source == CaptureSource::SceneLinear,
                        "colour-only SDR adds no COPY_SRC to scene; SceneLinear does"
                    );
                }
                _ => panic!("expected scene texture"),
            }
        }
    }
}

// --- WP20.2: CPU selection and contribution tests ---

struct LegacyOpaqueContribution;

impl SceneContribution for LegacyOpaqueContribution {
    fn passes(&self) -> ContributionPasses {
        ContributionPasses::default()
    }
    fn rebuild(&mut self, _surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        Ok(())
    }
    fn encode_upload(&mut self, _encoder: &mut wgpu::CommandEncoder, _frame: &ContributionFrame) {}
}

struct ComputeOnlyContribution {
    grant_calls: Arc<Mutex<u32>>,
}

impl SceneContribution for ComputeOnlyContribution {
    fn draw_stages(&self) -> Vec<SceneDrawStage> {
        Vec::new()
    }
    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: false,
            compute: true,
        }
    }
    fn rebuild(&mut self, _surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        Ok(())
    }
    fn encode_upload(&mut self, _encoder: &mut wgpu::CommandEncoder, _frame: &ContributionFrame) {}
    fn apply_forward_identity_grants(
        &mut self,
        _grants: &mut &[ForwardIdentityGrant],
    ) -> Result<(), ForwardObservationRefusal> {
        *self.grant_calls.lock().unwrap() += 1;
        Ok(())
    }
}

struct ParticipantContribution {
    producer: u64,
    primitive_ids: Vec<u64>,
    received_base: Arc<Mutex<Option<u32>>>,
    grant_order: Arc<Mutex<Vec<(u64, u32, u32)>>>,
}

impl SceneContribution for ParticipantContribution {
    fn passes(&self) -> ContributionPasses {
        ContributionPasses::default()
    }
    fn rebuild(&mut self, _surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        Ok(())
    }
    fn encode_upload(&mut self, _encoder: &mut wgpu::CommandEncoder, _frame: &ContributionFrame) {}
    fn supports_forward_identity(&self) -> bool {
        true
    }
    fn collect_forward_identity_demands(
        &self,
        _frame: &ContributionFrame,
        demands: &mut Vec<ForwardIdentityDemand>,
    ) {
        let primitives = self
            .primitive_ids
            .iter()
            .map(|&primitive| ForwardIdentityPrimitiveKey {
                producer: self.producer,
                primitive,
            })
            .collect();
        demands.push(ForwardIdentityDemand::new(primitives));
    }
    fn apply_forward_identity_grants(
        &mut self,
        grants: &mut &[ForwardIdentityGrant],
    ) -> Result<(), ForwardObservationRefusal> {
        let expected = u32::try_from(self.primitive_ids.len()).unwrap();
        let grant = ForwardIdentityGrant::take_for_demand(grants, expected)?;
        *self.received_base.lock().unwrap() = Some(grant.base_code);
        self.grant_order
            .lock()
            .unwrap()
            .push((self.producer, grant.base_code, grant.count));
        Ok(())
    }
    fn clear_forward_identity_grants(&mut self) {
        *self.received_base.lock().unwrap() = None;
    }
}

fn dummy_contribution_frame() -> ContributionFrame {
    ContributionFrame {
        time: crate::contribution::EffectTime {
            epoch: 1,
            timeline: 1,
            tick: 1,
            tick_duration: std::time::Duration::from_millis(16),
            alpha: 0.0,
            display_phase: 0.0,
            capture: false,
        },
        exposure_side: 0,
        environment: None,
        view_proj: glam::Mat4::IDENTITY.to_cols_array_2d(),
        unjittered_view_proj: glam::Mat4::IDENTITY.to_cols_array_2d(),
        sun_casters: None,
        lamps: crate::contribution::LampsReached::default(),
        sun_layers: crate::contribution::SunLayers::default(),
        render_extent: [64, 32],
        view_uniform_offset: 0,
        camera: [0.0; 3],
        generation: 1,
        history_reset: true,
    }
}

#[test]
fn forward_observation_selection_limits_usages_and_refusals() {
    assert_eq!(IDENTITY_COLOR_TARGETS, 4);
    assert_eq!(IDENTITY_COLOR_BYTES_PER_SAMPLE, 20);
    assert_eq!(color_bytes_per_sample(&IDENTITY_COLOR_FORMATS), 20);

    let full_usages = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
    let exact_limits = wgpu::Limits {
        max_color_attachments: 4,
        max_color_attachment_bytes_per_sample: 20,
        ..wgpu::Limits::default()
    };

    // Fits at exactly 4 colour targets and 20 bytes per sample.
    let admitted = select_forward_observation(
        ForwardObservationRequest::DEPTH_AND_IDENTITY,
        &exact_limits,
        full_usages,
        full_usages,
        true,
        true,
    );
    assert!(admitted.depth && admitted.depth_refusal.is_none());
    assert!(admitted.identity && admitted.identity_refusal.is_none());

    // One fewer target declines identity with a reason, leaving depth valid.
    let three_targets = wgpu::Limits {
        max_color_attachments: 3,
        ..exact_limits.clone()
    };
    let refused_targets = select_forward_observation(
        ForwardObservationRequest::DEPTH_AND_IDENTITY,
        &three_targets,
        full_usages,
        full_usages,
        true,
        true,
    );
    assert!(refused_targets.depth && refused_targets.depth_refusal.is_none());
    assert!(!refused_targets.identity);
    assert_eq!(
        refused_targets.identity_refusal,
        Some(ForwardObservationRefusal::ColorAttachmentLimit {
            limit: 3,
            required: 4
        })
    );

    // One fewer byte declines identity with a reason, leaving depth valid.
    let nineteen_bytes = wgpu::Limits {
        max_color_attachment_bytes_per_sample: 19,
        ..exact_limits.clone()
    };
    let refused_bytes = select_forward_observation(
        ForwardObservationRequest::DEPTH_AND_IDENTITY,
        &nineteen_bytes,
        full_usages,
        full_usages,
        true,
        true,
    );
    assert!(refused_bytes.depth && refused_bytes.depth_refusal.is_none());
    assert!(!refused_bytes.identity);
    assert_eq!(
        refused_bytes.identity_refusal,
        Some(ForwardObservationRefusal::ColorAttachmentBytesPerSample {
            limit: 19,
            required: 20
        })
    );

    // Unsupported identity usage declines identity with a reason, leaving depth valid.
    for bad_usage in [
        wgpu::TextureUsages::RENDER_ATTACHMENT,
        wgpu::TextureUsages::COPY_SRC,
        wgpu::TextureUsages::TEXTURE_BINDING,
    ] {
        let refused_usage = select_forward_observation(
            ForwardObservationRequest::DEPTH_AND_IDENTITY,
            &exact_limits,
            full_usages,
            bad_usage,
            true,
            true,
        );
        assert!(refused_usage.depth && refused_usage.depth_refusal.is_none());
        assert!(!refused_usage.identity);
        assert_eq!(
            refused_usage.identity_refusal,
            Some(ForwardObservationRefusal::UnsupportedIdentityFormatUsage)
        );
    }

    // Pipeline layout limit declines identity, leaving depth valid.
    let refused_layout = select_forward_observation(
        ForwardObservationRequest::DEPTH_AND_IDENTITY,
        &exact_limits,
        full_usages,
        full_usages,
        false,
        true,
    );
    assert!(refused_layout.depth && refused_layout.depth_refusal.is_none());
    assert_eq!(
        refused_layout.identity_refusal,
        Some(ForwardObservationRefusal::PipelineLayoutLimit)
    );
}

#[test]
fn forward_observation_selection_nested_list_with_legacy_opaque_declines_identity() {
    let order = Arc::new(Mutex::new(Vec::new()));
    let participant = ParticipantContribution {
        producer: 1,
        primitive_ids: vec![100, 101],
        received_base: Arc::new(Mutex::new(None)),
        grant_order: Arc::clone(&order),
    };
    let inner = SceneContributions::new(vec![
        Box::new(participant),
        Box::new(LegacyOpaqueContribution),
    ]);
    let outer = SceneContributions::new(vec![Box::new(inner)]);
    assert!(!outer.supports_forward_identity());

    let full_usages = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
    let limits = wgpu::Limits {
        max_color_attachments: 4,
        max_color_attachment_bytes_per_sample: 20,
        ..wgpu::Limits::default()
    };
    let selection = select_forward_observation(
        ForwardObservationRequest::DEPTH_AND_IDENTITY,
        &limits,
        full_usages,
        full_usages,
        true,
        outer.supports_forward_identity(),
    );
    assert!(selection.depth && selection.depth_refusal.is_none());
    assert!(!selection.identity);
    assert_eq!(
        selection.identity_refusal,
        Some(ForwardObservationRefusal::UnsupportedOpaqueContributor)
    );
}

#[test]
fn forward_observation_selection_nested_list_forwards_code_ranges_in_order() {
    let grant_order = Arc::new(Mutex::new(Vec::new()));
    let base_a = Arc::new(Mutex::new(None));
    let base_b = Arc::new(Mutex::new(None));
    let compute_calls = Arc::new(Mutex::new(0u32));

    let participant_a = ParticipantContribution {
        producer: 1,
        primitive_ids: vec![10, 11],
        received_base: Arc::clone(&base_a),
        grant_order: Arc::clone(&grant_order),
    };
    let compute_only = ComputeOnlyContribution {
        grant_calls: Arc::clone(&compute_calls),
    };
    let participant_b = ParticipantContribution {
        producer: 2,
        primitive_ids: vec![20, 21, 22],
        received_base: Arc::clone(&base_b),
        grant_order: Arc::clone(&grant_order),
    };

    let inner = SceneContributions::new(vec![Box::new(participant_a), Box::new(compute_only)]);
    let mut outer = SceneContributions::new(vec![Box::new(inner), Box::new(participant_b)]);

    assert!(outer.supports_forward_identity());

    let frame = dummy_contribution_frame();
    let mut demands = Vec::new();
    outer.collect_forward_identity_demands(&frame, &mut demands);
    assert_eq!(demands.len(), 2);
    assert_eq!(demands[0].count, 2);
    assert_eq!(
        demands[0].primitives,
        vec![
            ForwardIdentityPrimitiveKey {
                producer: 1,
                primitive: 10
            },
            ForwardIdentityPrimitiveKey {
                producer: 1,
                primitive: 11
            },
        ]
    );
    assert_eq!(demands[1].count, 3);
    assert_eq!(
        demands[1].primitives,
        vec![
            ForwardIdentityPrimitiveKey {
                producer: 2,
                primitive: 20
            },
            ForwardIdentityPrimitiveKey {
                producer: 2,
                primitive: 21
            },
            ForwardIdentityPrimitiveKey {
                producer: 2,
                primitive: 22
            },
        ]
    );

    let grants = [
        ForwardIdentityGrant {
            base_code: 100,
            count: 2,
        },
        ForwardIdentityGrant {
            base_code: 200,
            count: 3,
        },
    ];
    ForwardIdentityGrant::validate_disjoint(&grants).unwrap();
    let mut slice: &[ForwardIdentityGrant] = &grants;
    outer.apply_forward_identity_grants(&mut slice).unwrap();
    assert_eq!(slice, []);
    assert_eq!(*base_a.lock().unwrap(), Some(100));
    assert_eq!(*base_b.lock().unwrap(), Some(200));
    assert_eq!(*grant_order.lock().unwrap(), vec![(1, 100, 2), (2, 200, 3)]);
    // Compute-only member is visited in traversal order, consumes zero grants.
    assert_eq!(*compute_calls.lock().unwrap(), 1);

    // Overlapping or zero-based grants are rejected.
    assert_eq!(
        ForwardIdentityGrant::validate_disjoint(&[
            ForwardIdentityGrant {
                base_code: 10,
                count: 5,
            },
            ForwardIdentityGrant {
                base_code: 14,
                count: 2,
            },
        ]),
        Err(ForwardObservationRefusal::InvalidCodeGrant)
    );
    assert_eq!(
        ForwardIdentityGrant::validate_disjoint(&[ForwardIdentityGrant {
            base_code: 0,
            count: 2,
        }]),
        Err(ForwardObservationRefusal::InvalidCodeGrant)
    );
}
