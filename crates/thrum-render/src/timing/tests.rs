use super::{
    Completion, PassExecution, PassNames, PassTiming, SceneGpuTimings, TimingCategory, TimingError,
};
use std::sync::Arc;

#[cfg(target_os = "macos")]
pub(crate) use super::held_mapping::{HeldMapping, hold_mapping};

#[cfg(target_os = "macos")]
pub(crate) fn mapping_ready(timings: &super::GpuTimings) -> bool {
    let enabled = timings.enabled.as_ref().expect("timestamps enabled");
    assert!(matches!(enabled.phase, super::Phase::Mapping));
    enabled
        .completion
        .ready()
        .expect("Metal timestamp buffer mapped")
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn inject_readback(
    timings: &mut super::GpuTimings,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pair: impl Fn(usize) -> [u64; 2],
) -> wgpu::SubmissionIndex {
    let enabled = timings.enabled.as_mut().unwrap();
    assert!(matches!(enabled.phase, super::Phase::Rendering));
    assert!(enabled.names.len() > 1);
    assert_eq!(enabled.completion.ready(), Ok(true));
    std::mem::swap(&mut enabled.cleared, &mut enabled.collected_cleared);
    enabled.cleared.clear();
    let bytes: Vec<_> = (0..enabled.names.len())
        .flat_map(pair)
        .flat_map(u64::to_le_bytes)
        .collect();
    queue.write_buffer(&enabled.readback, 0, &bytes);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    enabled.map_readback(&mut encoder, bytes.len() as u64);
    queue.submit([encoder.finish()])
}

#[test]
fn completion_reports_failed_and_dropped_callbacks_and_reuses_the_owner() {
    let completion = Completion::new();
    let mut first = completion.arm();
    assert_eq!(completion.ready(), Ok(false));
    first.complete(false);
    assert_eq!(completion.ready(), Err(TimingError::MapFailed));
    let second = completion.arm();
    drop(first);
    assert_eq!(completion.ready(), Ok(false));
    drop(second);
    assert_eq!(completion.ready(), Err(TimingError::MapFailed));
    let mut third = completion.arm();
    third.complete(true);
    assert_eq!(completion.ready(), Ok(true));
}

#[test]
fn distinct_timing_owners_complete_independently() {
    let first = Completion::new();
    let second = Completion::new();
    let mut first_ticket = first.arm();
    let mut second_ticket = second.arm();
    second_ticket.complete(true);
    assert_eq!(first.ready(), Ok(false));
    assert_eq!(second.ready(), Ok(true));
    first_ticket.complete(false);
    assert_eq!(first.ready(), Err(TimingError::MapFailed));
    assert_eq!(second.ready(), Ok(true));
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn completed_callback_drop_cannot_poison_concurrent_reuse() {
    use std::sync::Barrier;

    let completion = Completion::new();
    let mut previous = completion.arm();
    let boundary = Arc::new(Barrier::new(2));
    let callback_boundary = Arc::clone(&boundary);
    let callback = std::thread::spawn(move || {
        previous.complete(true);
        callback_boundary.wait();
        callback_boundary.wait();
        drop(previous);
    });
    boundary.wait();
    assert_eq!(completion.ready(), Ok(true));
    let mut current = completion.arm();
    boundary.wait();
    callback.join().expect("previous callback completed");
    assert_eq!(completion.ready(), Ok(false));
    current.complete(true);
    assert_eq!(completion.ready(), Ok(true));
}

#[test]
fn pass_names_reuse_slots_across_batches_and_replace_changed_roles() {
    let mut names = PassNames::with_capacity(2);
    let renderer = super::PassOwners::system(super::RENDERER_SYSTEM);
    let sky = super::PassOwners::system(super::SKY_SYSTEM);
    names.push("depth", TimingCategory::Forward, &renderer, || {
        "depth".into()
    });
    names.push("forward", TimingCategory::Forward, &renderer, || {
        "forward".into()
    });
    let first = Arc::clone(&names.slots[0]);
    let second = Arc::clone(&names.slots[1]);
    names.clear();
    names.push("depth", TimingCategory::Forward, &renderer, || {
        "depth".into()
    });
    names.push("forward", TimingCategory::Forward, &renderer, || {
        "forward".into()
    });
    assert!(Arc::ptr_eq(&first, &names.slots[0]));
    assert!(Arc::ptr_eq(&second, &names.slots[1]));
    assert!(names.owners()[0].same_storage(&renderer));
    names.clear();
    names.push("shadow", TimingCategory::Forward, &sky, || "shadow".into());
    assert!(!Arc::ptr_eq(&first, &names.slots[0]));
    assert_eq!(names.slots[1].as_ref(), "forward");
    assert_eq!(names.owners()[0], sky);
}

#[test]
fn named_scene_timings_preserve_optional_pass_identity_and_unavailable_transfers() {
    let passes = [
        PassTiming {
            name: "synthetic forward opaque".into(),
            category: crate::pass_key::tests::timing_of("synthetic forward opaque"),
            nanoseconds: 7.0,
        },
        PassTiming {
            name: "atmosphere stars".into(),
            category: crate::pass_key::tests::timing_of("atmosphere stars"),
            nanoseconds: 3.0,
        },
        PassTiming {
            name: "synthetic tone encode".into(),
            category: crate::pass_key::tests::timing_of("synthetic tone encode"),
            nanoseconds: 0.0,
        },
        PassTiming {
            name: crate::present::PASS_NAME.into(),
            category: crate::pass_key::tests::timing_of(crate::present::PASS_NAME),
            nanoseconds: 2.0,
        },
    ];
    let mut named = SceneGpuTimings::new(&passes);
    let record = Arc::get_mut(&mut named.0).unwrap();
    record.frame = Some(super::TimingFrame {
        device_generation: 1,
        submission_order: 2,
    });
    record.unmeasured(["contribution upload".into()].into_iter());
    record.skippable_passes(
        [
            "effect 0: skipped",
            "atmosphere aerial perspective",
            "synthetic tone encode",
        ]
        .into_iter()
        .map(Arc::from),
    );
    assert_eq!(
        named.execution("effect 0: skipped"),
        Some(PassExecution::NotRun)
    );
    assert_eq!(
        named.execution("atmosphere aerial perspective"),
        Some(PassExecution::NotRun)
    );
    assert_eq!(named.execution("atmosphere chart overlay lighting"), None);
    assert_eq!(
        named.execution("synthetic tone encode"),
        Some(PassExecution::Timed(0.0))
    );
    assert_eq!(
        named.execution("contribution upload"),
        Some(PassExecution::Unmeasured)
    );
    assert_eq!(named.get("synthetic tone encode"), Some(0.0));
    assert_eq!(named.get("synthetic cluster build"), None);
    assert_eq!(named.forward(), 10.0);
    assert_eq!(named.atmosphere(), 0.0, "stars belong to opaque work once");
    assert_eq!(named.sum(), 10.0, "surface stays separate");
    assert_eq!(named.values()["contribution upload"], None);
    assert_eq!(named.values()["timestamp query resolve/readback"], None);
    let mut reordered = passes.to_vec();
    reordered.reverse();
    assert_eq!(SceneGpuTimings::new(&reordered).forward(), named.forward());
    assert_eq!(SceneGpuTimings::new(&[]).get("atmosphere stars"), None);
}

#[test]
fn shadow_timing_feedback_refuses_a_cleared_pass_from_a_stale_generation() {
    // A cleared Sun pass recorded against a replaced device cannot enter the new
    // generation's expectation, so it can never excuse a missing pair there.
    let mut timings = super::GpuTimings {
        generation: 4,
        query: None,
        enabled: None,
        last_counter: 0,
        owners: super::TimedOwners::default(),
    };
    let name: Arc<str> = Arc::from("synthetic Sun shadow near");
    assert_eq!(
        timings.record_cleared_pass(3, &name, TimingCategory::ShadowNear),
        Err(TimingError::StaleGeneration)
    );
    assert_eq!(
        timings.record_cleared_pass(4, &name, TimingCategory::ShadowNear),
        Ok(())
    );
    assert!(
        timings.collected().is_none(),
        "no timestamps, no collected batch"
    );
}

/// Feed one batch's pairs through a frame host's cross-batch checks.
fn observe_batch(
    counters: &mut super::FrameCounters,
    resolved: &mut [[u64; 2]],
    order: u64,
    pairs: &[[u64; 2]],
) -> Vec<Result<(), TimingError>> {
    counters.pair = 0;
    counters.repeats = 0;
    counters.span = None;
    pairs
        .iter()
        .zip(resolved.iter_mut())
        .map(|([start, end], slot)| counters.observe(order, *start, *end, slot))
        .collect()
}

#[test]
fn shadow_timing_feedback_accepts_a_browser_timeline_that_steps_between_batches() {
    // Chrome on Apple returned counters about 59 s ahead for the first submissions,
    // then fell back and climbed in ~8.43 s jumps (WP3 review, clean1). Each batch
    // is internally valid; none repeats another, so every pair is fresh.
    const Q: u64 = 65_536;
    let mut counters = super::FrameCounters::default();
    let mut slots = [[[0; 2]; 3]; 2];
    let base = 1_000_000 * Q;
    let ahead = base + 900_000 * Q; // ~59 s later
    let jump = 128_700 * Q; // ~8.43 s
    let starts = [
        ahead,
        ahead + 300 * Q,
        ahead + 600 * Q,
        base,
        base + 300 * Q,
        base + jump,
        base + jump + 300 * Q,
        base + 2 * jump,
    ];
    for (index, start) in starts.into_iter().enumerate() {
        let order = u64::try_from(index).expect("small index");
        counters.submit(order.checked_sub(1), 3);
        let pairs = [
            [start, start + 2 * Q],
            [start + 2 * Q, start + 5 * Q],
            [start + 5 * Q, start + 6 * Q],
        ];
        let slot = &mut slots[index % 2];
        let results = observe_batch(&mut counters, slot, order, &pairs);
        assert!(
            results.iter().all(Result::is_ok),
            "batch {order}: {results:?}"
        );
        assert_eq!(counters.span, Some([start, start + 6 * Q]));
        assert_eq!(counters.repeats, 0);
    }
}

#[test]
fn shadow_timing_feedback_refuses_a_query_the_gpu_did_not_write() {
    // An unwritten query resolves to the value its slot held last time.
    let mut counters = super::FrameCounters::default();
    let mut slot = [[0; 2]; 2];
    counters.submit(None, 2);
    let first = [[100, 200], [200, 300]];
    assert!(
        observe_batch(&mut counters, &mut slot, 0, &first)
            .iter()
            .all(Result::is_ok)
    );
    counters.submit(Some(0), 2);
    let results = observe_batch(&mut counters, &mut slot, 1, &[[900, 1_000], [1_000, 1_200]]);
    assert!(results.iter().all(Result::is_ok));
    counters.submit(Some(1), 2);
    // Pass 1's end query was not written this time: it still reads 1_200.
    let results = observe_batch(
        &mut counters,
        &mut slot,
        2,
        &[[1_500, 1_600], [1_100, 1_200]],
    );
    assert!(results[0].is_ok());
    assert!(matches!(
        results[1],
        Err(TimingError::InvalidTimestamp {
            reason: super::TimingRefusal::Repeated,
            ..
        })
    ));
    assert_eq!(
        counters.last_repeat,
        Some((1, 2)),
        "names its own submission"
    );
}

#[test]
fn shadow_timing_feedback_refuses_a_pair_another_batch_in_flight_owns() {
    let mut counters = super::FrameCounters::default();
    let mut slots = [[[0; 2]; 1]; 3];
    counters.submit(None, 1);
    assert!(observe_batch(&mut counters, &mut slots[0], 7, &[[400, 500]])[0].is_ok());
    counters.submit(Some(7), 1);
    let results = observe_batch(&mut counters, &mut slots[1], 8, &[[400, 500]]);
    assert!(results[0].is_err());
    assert_eq!(
        counters.last_repeat,
        Some((0, 7)),
        "names the earlier submission"
    );
    // Once submission 7 is no longer pending, its pairs are forgotten.
    counters.last_repeat = None;
    counters.submit(Some(9), 1);
    assert!(observe_batch(&mut counters, &mut slots[2], 9, &[[400, 500]])[0].is_ok());
}

#[test]
fn shadow_timing_feedback_lists_a_voided_pass_as_cleared_not_timed() {
    // A pass that reserved a pair but drew nothing (a contribution culled every
    // caster for that Sun layer) is voided: its pair is never read.
    let mut names = PassNames::with_capacity(4);
    let renderer = super::PassOwners::system(super::RENDERER_SYSTEM);
    for (name, category) in [
        ("synthetic Sun shadow near", TimingCategory::ShadowNear),
        ("synthetic Sun shadow far", TimingCategory::ShadowFar),
    ] {
        names.push(name, category, &renderer, || Arc::from(name));
    }
    assert!(
        !names.void_last("synthetic Sun shadow near"),
        "only the last pass"
    );
    assert!(names.void_last("synthetic Sun shadow far"));
    assert!(!names.is_void(0));
    assert!(names.is_void(1));
    names.clear();
    names.push(
        "synthetic Sun shadow far",
        TimingCategory::ShadowFar,
        &renderer,
        || Arc::from("synthetic Sun shadow far"),
    );
    assert!(!names.is_void(0), "a reused slot starts unvoided");
}

struct StubContributor {
    system: Option<&'static str>,
    stages: Vec<crate::contribution::SceneDrawStage>,
    secondary: bool,
}

impl crate::contribution::SceneContribution for StubContributor {
    fn passes(&self) -> crate::contribution::ContributionPasses {
        crate::contribution::ContributionPasses::default()
    }

    fn draw_stages(&self) -> Vec<crate::contribution::SceneDrawStage> {
        self.stages.clone()
    }

    fn secondary_views_enabled(&self) -> bool {
        self.secondary
    }

    fn rebuild(
        &mut self,
        _surface: &crate::contribution::SceneSurface<'_>,
    ) -> Result<(), crate::runtime::FrameError> {
        Ok(())
    }

    fn encode_upload(
        &mut self,
        _encoder: &mut wgpu::CommandEncoder,
        _frame: &crate::contribution::ContributionFrame,
    ) {
    }

    fn pass_owners(&self, _pass: super::ContributedPass) -> super::PassOwners {
        self.system
            .map_or_else(super::PassOwners::unknown, super::PassOwners::system)
    }
}

/// The resolver a timing batch reserves its slots with, for a scene drawing `contribution`.
fn timed_owners(
    contribution: &dyn crate::contribution::SceneContribution,
    scene: super::ScenePassContext,
) -> super::TimedOwners {
    let mut timed = super::TimedOwners::default();
    timed.time_scene(
        &super::ContributionOwners::of(contribution, &contribution.effect_graph()),
        scene,
    );
    timed
}

/// Each compiled pass and the systems its timing slot takes, in recorded order.
fn recorded_systems(
    graph: &crate::graph::CompiledGraph,
    timed: &mut super::TimedOwners,
) -> Vec<(Arc<str>, TimingCategory, super::PassOwners)> {
    graph
        .pass_bindings()
        .map(|(_, pass)| {
            (
                Arc::clone(&pass.name),
                pass.timing,
                timed.of(pass.key).clone(),
            )
        })
        .collect()
}

fn compile_declared_graph(generation: u64) -> crate::graph::CompiledGraph {
    use crate::graph::{
        Access, AccessKind, FrameGraph, PassBody, PassScope, ResourceDescriptor, ResourceScope,
        TextureKind,
    };
    use crate::pass_key::PassKey;
    use std::collections::BTreeSet;

    let mut graph = FrameGraph::default();
    let colour = graph
        .resource(
            ResourceDescriptor::Texture {
                dimension: TextureKind::D2,
                width: 8,
                height: 8,
                layers: 1,
                mips: 1,
                samples: 1,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
            },
            ResourceScope::Transient,
        )
        .expect("colour texture");
    let key_for = |pass: PassKey| {
        pass.pipeline_role()
            .expect("timed pipeline role")
            .pipeline_key(generation, 1)
    };
    let stars_key = key_for(PassKey::Stars);
    let opaque_key = key_for(PassKey::Opaque);
    let surface_key = key_for(PassKey::Surface);
    let stars = graph.declare(
        PassKey::Stars,
        PassBody {
            scope: PassScope::View(1),
            pipeline: Some(stars_key),
            accesses: vec![Access::new(
                colour.clone(),
                0..1,
                AccessKind::AttachmentClear,
            )],
            external_side_effect: false,
        },
    );
    let opaque = graph.declare(
        PassKey::Opaque,
        PassBody {
            scope: PassScope::View(1),
            pipeline: Some(opaque_key),
            accesses: vec![Access::new(
                colour.clone(),
                0..1,
                AccessKind::AttachmentLoad,
            )],
            external_side_effect: false,
        },
    );
    let surface = graph.declare(
        PassKey::Surface,
        PassBody {
            scope: PassScope::View(1),
            pipeline: Some(surface_key),
            accesses: vec![Access::new(colour, 0..1, AccessKind::SampledRead)],
            external_side_effect: true,
        },
    );
    graph
        .dependency(stars, opaque)
        .expect("stars before opaque");
    graph
        .dependency(opaque, surface)
        .expect("opaque before surface");
    graph
        .compile(
            generation,
            &BTreeSet::from([stars_key, opaque_key, surface_key]),
        )
        .expect("compiled graph")
}

#[test]
fn pass_ownership_two_batches_reusing_a_pass_name_keep_distinct_submissions_owners_and_endpoints() {
    use super::{
        Collected, FrameCounters, PassEndpoints, PassOwners, RENDERER_SYSTEM, SKY_SYSTEM,
        ScenePassContext, TimingFrame, TimingRecords,
    };
    use crate::contribution::{SceneContributions, SceneDrawStage};

    let ground_only = SceneContributions::new(vec![Box::new(StubContributor {
        system: Some("ground"),
        stages: vec![SceneDrawStage::Opaque],
        secondary: false,
    })]);
    let fused_ground_and_plants = SceneContributions::new(vec![
        Box::new(StubContributor {
            system: Some("ground"),
            stages: vec![SceneDrawStage::Opaque],
            secondary: false,
        }),
        Box::new(StubContributor {
            system: Some("plants"),
            stages: vec![SceneDrawStage::Opaque],
            secondary: false,
        }),
    ]);

    // With zero active synthetic instances and no inline sky, forward opaque carries ONLY the
    // contributing systems (single-system ground, then fused ground + plants).
    let no_synthetic = ScenePassContext {
        has_synthetic_geometry: false,
        has_inline_sky: false,
    };
    let graph = compile_declared_graph(1);

    // One compiled graph serves both contributions; only the slots' owners differ.
    let declared1 = recorded_systems(&graph, &mut timed_owners(&ground_only, no_synthetic));
    let declared2 = recorded_systems(
        &graph,
        &mut timed_owners(&fused_ground_and_plants, no_synthetic),
    );
    assert_eq!(declared1.len(), 3);
    assert_eq!(declared1[0].0, declared2[0].0);
    assert_eq!(declared1[1].0, declared2[1].0);
    assert_eq!(declared1[2].0, declared2[2].0);
    assert_eq!(declared1[0].2, PassOwners::system(SKY_SYSTEM));
    assert_eq!(declared1[1].2, PassOwners::system("ground"));
    assert_eq!(declared1[2].2, PassOwners::system(RENDERER_SYSTEM));
    assert_eq!(declared2[1].2, PassOwners::of(["ground", "plants"]));

    let mut names = PassNames::with_capacity(4);
    let mut collected = Collected::with_capacity(4);
    let mut pool = TimingRecords::new(3, 4, 4);
    let mut counters = FrameCounters::default();
    let mut resolved = [[0u64; 2]; 4];

    let run_batch = |declared: &[(Arc<str>, TimingCategory, PassOwners)],
                     names: &mut PassNames,
                     collected: &mut Collected,
                     pool: &mut TimingRecords,
                     counters: &mut FrameCounters,
                     resolved: &mut [[u64; 2]; 4],
                     frame: TimingFrame,
                     pairs: &[[u64; 2]]|
     -> SceneGpuTimings {
        names.clear();
        for (name, category, owners) in declared {
            names.push(name, *category, owners, || Arc::clone(name));
        }
        let bytes: Vec<u8> = pairs
            .iter()
            .flat_map(|pair| pair.iter().copied())
            .flat_map(u64::to_le_bytes)
            .collect();
        counters.submit(frame.submission_order.checked_sub(1), 4);
        collected
            .read(names, &bytes, 1.0, |index, start, end| {
                counters.observe(frame.submission_order, start, end, &mut resolved[index])
            })
            .expect("valid injected counters");
        pool.publish(|record| {
            record.frame = Some(frame);
            collected.move_into(record, &[]);
        })
        .expect("free record in pool")
    };

    let sample1 = run_batch(
        &declared1,
        &mut names,
        &mut collected,
        &mut pool,
        &mut counters,
        &mut resolved,
        TimingFrame {
            device_generation: 1,
            submission_order: 10,
        },
        &[[1_000, 3_000], [3_000, 7_000], [7_000, 8_000]],
    );
    let sample2 = run_batch(
        &declared2,
        &mut names,
        &mut collected,
        &mut pool,
        &mut counters,
        &mut resolved,
        TimingFrame {
            device_generation: 1,
            submission_order: 11,
        },
        &[[20_000, 22_000], [21_000, 26_000], [26_000, 27_000]],
    );

    // Sample 1 stayed immutable after batch 2 reused the exact same pass names and slots.
    assert_eq!(
        sample1.frame(),
        Some(TimingFrame {
            device_generation: 1,
            submission_order: 10,
        })
    );
    assert_eq!(
        sample1
            .passes()
            .iter()
            .map(|pass| pass.name.as_ref())
            .collect::<Vec<_>>(),
        declared1
            .iter()
            .map(|(name, ..)| name.as_ref())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        sample1.pass_owners(),
        &[
            PassOwners::system(SKY_SYSTEM),
            PassOwners::system("ground"),
            PassOwners::system(RENDERER_SYSTEM),
        ]
    );
    assert_eq!(
        sample1.pass_endpoints(),
        &[
            PassEndpoints {
                begin: 0.0,
                end: 2_000.0,
            },
            PassEndpoints {
                begin: 2_000.0,
                end: 6_000.0,
            },
            PassEndpoints {
                begin: 6_000.0,
                end: 7_000.0,
            },
        ]
    );
    assert_eq!(sample1.timed_pass_span_nanoseconds(), Some(7_000.0));

    // Sample 2 kept its own submission, fused ground + plants owners, and unmodified endpoints.
    assert_eq!(
        sample2.frame(),
        Some(TimingFrame {
            device_generation: 1,
            submission_order: 11,
        })
    );
    assert_eq!(
        sample2.pass_owners(),
        &[
            PassOwners::system(SKY_SYSTEM),
            PassOwners::of(["ground", "plants"]),
            PassOwners::system(RENDERER_SYSTEM),
        ]
    );
    assert_eq!(
        sample2.pass_endpoints(),
        &[
            PassEndpoints {
                begin: 0.0,
                end: 2_000.0,
            },
            PassEndpoints {
                begin: 1_000.0,
                end: 6_000.0,
            },
            PassEndpoints {
                begin: 6_000.0,
                end: 7_000.0,
            },
        ]
    );
    assert_eq!(sample2.timed_pass_span_nanoseconds(), Some(7_000.0));
}

#[test]
fn pass_ownership_leaves_the_compiled_graph_unchanged_and_follows_the_recorded_scene() {
    use super::{ContributionOwners, PassOwners, RENDERER_SYSTEM, SKY_SYSTEM, ScenePassContext};
    use crate::contribution::{SceneContribution as _, SceneDrawStage};
    use crate::pass_key::PassKey;

    // A contributor that names no system, as an attached observer with nothing to draw.
    let unnamed = StubContributor {
        system: None,
        stages: vec![SceneDrawStage::Opaque],
        secondary: false,
    };
    let ground = StubContributor {
        system: Some("ground"),
        stages: vec![SceneDrawStage::Opaque],
        secondary: false,
    };
    let scene = ScenePassContext {
        has_synthetic_geometry: true,
        has_inline_sky: true,
    };
    let default = ContributionOwners::default();
    let mut timed = super::TimedOwners::default();
    timed.time_scene(&default, scene);
    let base = compile_declared_graph(1);
    let base_systems = recorded_systems(&base, &mut timed);
    assert_eq!(
        base_systems[1].2,
        PassOwners::of([RENDERER_SYSTEM, SKY_SYSTEM])
    );

    // Attaching either one changes the slot's owners and nothing in the graph.
    for (contribution, expected) in [
        (
            &unnamed,
            PassOwners::of([RENDERER_SYSTEM, SKY_SYSTEM]).union(&PassOwners::unknown()),
        ),
        (
            &ground,
            PassOwners::of(["ground", RENDERER_SYSTEM, SKY_SYSTEM]),
        ),
    ] {
        let attached = ContributionOwners::of(contribution, &contribution.effect_graph());
        timed.time_scene(&attached, scene);
        let graph = compile_declared_graph(1);
        let systems = recorded_systems(&graph, &mut timed);
        assert_eq!(systems[1].2, expected);
        assert_eq!(systems[0], base_systems[0]);
        assert_eq!(systems[2], base_systems[2]);
        assert_eq!(format!("{base:?}"), format!("{graph:?}"));
    }

    // One scene resolves each pass once; another scene's owners never outlive it.
    timed.time_scene(&default, scene);
    let first = timed.of(Some(PassKey::Opaque)).clone();
    timed.time_scene(&default, scene);
    assert!(timed.of(Some(PassKey::Opaque)).same_storage(&first));
    timed.time_scene(&default, ScenePassContext::default());
    assert_eq!(
        *timed.of(Some(PassKey::Opaque)),
        PassOwners::system(RENDERER_SYSTEM)
    );
}

#[test]
fn pass_ownership_discarded_batch_retired_device_and_unknown_contributors_cannot_falsify_owners() {
    use super::{Collected, FrameCounters, MAX_PASS_OWNERS, PassOwners};
    use crate::contribution::{SceneContributions, SceneDrawStage};
    use crate::graph::{FrameGraph, PassScope, PipelineKey};

    // A Forward category alone never infers an owner; an undeclared pass stays unknown.
    let mut raw_graph = FrameGraph::default();
    raw_graph.pass(crate::graph::Pass {
        name: "custom forward".into(),
        timing: TimingCategory::Forward,
        scope: PassScope::View(1),
        pipeline: Some(PipelineKey {
            device_generation: 1,
            revision: 1,
            role: 1,
        }),
        accesses: Vec::new(),
        external_side_effect: true,
    });
    let raw_graph = raw_graph
        .compile(
            1,
            &std::collections::BTreeSet::from([PipelineKey {
                device_generation: 1,
                revision: 1,
                role: 1,
            }]),
        )
        .expect("compiled unkeyed pass");
    let raw = recorded_systems(&raw_graph, &mut super::TimedOwners::default());
    assert_eq!(raw.len(), 1);
    assert_eq!(raw[0].2, PassOwners::unknown());

    // A fused draw where one contributor leaves pass_owners at its unknown default stays unknown.
    let mixed = SceneContributions::new(vec![
        Box::new(StubContributor {
            system: Some("ground"),
            stages: vec![SceneDrawStage::Opaque],
            secondary: false,
        }),
        Box::new(StubContributor {
            system: None,
            stages: vec![SceneDrawStage::Opaque],
            secondary: false,
        }),
    ]);
    let mut timed = timed_owners(
        &mixed,
        super::ScenePassContext {
            has_synthetic_geometry: true,
            has_inline_sky: true,
        },
    );
    assert!(
        timed
            .of(Some(crate::pass_key::PassKey::Opaque))
            .has_unknown(),
        "unknown contributor in fused draw marks the pass unknown"
    );

    // Overflowing MAX_PASS_OWNERS marks the set unknown instead of silently dropping systems.
    let many = PassOwners::of((0..=MAX_PASS_OWNERS).map(|i| format!("sys_{i}")));
    assert_eq!(many.systems().len(), MAX_PASS_OWNERS);
    assert!(many.has_unknown());

    // A discarded or refused batch leaves no owners or results behind.
    let mut names = PassNames::with_capacity(2);
    names.push(
        "forward",
        TimingCategory::Forward,
        &PassOwners::of(["ground", "plants"]),
        || Arc::from("forward"),
    );
    names.clear();
    assert_eq!(names.len(), 0);
    assert_eq!(names.owners().len(), 0);

    let mut collected = Collected::with_capacity(2);
    let mut counters = FrameCounters::default();
    let mut resolved = [[0u64; 2]; 2];
    names.push(
        "forward",
        TimingCategory::Forward,
        &PassOwners::of(["ground", "plants"]),
        || Arc::from("forward"),
    );
    // Inverted counter (end < start) refuses the whole batch and clears collected owners.
    let invalid_bytes: Vec<u8> = [500u64, 400u64]
        .into_iter()
        .flat_map(u64::to_le_bytes)
        .collect();
    let refused = collected.read(&names, &invalid_bytes, 1.0, |index, start, end| {
        counters.observe(1, start, end, &mut resolved[index])
    });
    assert!(refused.is_err());
    assert_eq!(collected.results.len(), 0);
    assert_eq!(collected.endpoints.len(), 0);
    assert_eq!(collected.owners.len(), 0);

    // A late result or discard from a retired device generation is rejected, and disabled
    // timing collects nothing.
    let mut timings = super::GpuTimings {
        generation: 7,
        query: None,
        enabled: None,
        last_counter: 0,
        owners: super::TimedOwners::default(),
    };
    assert_eq!(
        timings.discard_unsubmitted(6),
        Err(TimingError::StaleGeneration)
    );
    assert_eq!(timings.try_collect(6), Err(TimingError::StaleGeneration));
    assert_eq!(timings.try_collect(7), Ok(None));
    assert!(timings.collected().is_none());
}

struct EffectOnlyWater {
    return_empty_for_fused: bool,
}

impl crate::contribution::SceneContribution for EffectOnlyWater {
    fn passes(&self) -> crate::contribution::ContributionPasses {
        crate::contribution::ContributionPasses::default()
    }
    fn rebuild(
        &mut self,
        _surface: &crate::contribution::SceneSurface<'_>,
    ) -> Result<(), crate::runtime::FrameError> {
        Ok(())
    }
    fn encode_upload(
        &mut self,
        _encoder: &mut wgpu::CommandEncoder,
        _frame: &crate::contribution::ContributionFrame,
    ) {
    }
    fn effect_graph(&self) -> crate::contribution::EffectGraph {
        use crate::contribution::{EffectAccess, EffectCadence, EffectGraph, EffectPass};
        use crate::graph::{AccessKind, ResourceDescriptor, ResourceScope};
        EffectGraph {
            resources: vec![(
                ResourceDescriptor::Buffer {
                    bytes: 16,
                    usage: wgpu::BufferUsages::STORAGE,
                },
                ResourceScope::Imported { initialized: true },
            )],
            passes: vec![EffectPass {
                name: "water spectrum".into(),
                cadence: EffectCadence::EveryFrame,
                async_eligible: false,
                accesses: vec![EffectAccess {
                    resource: 0,
                    range: 0..16,
                    kind: AccessKind::StorageWrite,
                    history: None,
                    view: None,
                }],
            }],
            ..Default::default()
        }
    }
    fn pass_owners(&self, pass: super::ContributedPass) -> super::PassOwners {
        match pass {
            super::ContributedPass::Effect(_) => super::PassOwners::system("water"),
            _ if self.return_empty_for_fused => super::PassOwners::of::<&str>([]),
            _ => super::PassOwners::system("water"),
        }
    }
}

struct ShadowCastingGround;

impl crate::contribution::SceneContribution for ShadowCastingGround {
    fn passes(&self) -> crate::contribution::ContributionPasses {
        crate::contribution::ContributionPasses::default()
    }
    fn rebuild(
        &mut self,
        _surface: &crate::contribution::SceneSurface<'_>,
    ) -> Result<(), crate::runtime::FrameError> {
        Ok(())
    }
    fn encode_upload(
        &mut self,
        _encoder: &mut wgpu::CommandEncoder,
        _frame: &crate::contribution::ContributionFrame,
    ) {
    }
    fn shadow_bounds(&self) -> Option<crate::contribution::ShadowBounds> {
        crate::contribution::ShadowBounds::new([-1.0; 3], [1.0; 3])
    }
    fn pass_owners(&self, _pass: super::ContributedPass) -> super::PassOwners {
        super::PassOwners::system("ground")
    }
}

#[test]
fn pass_ownership_fused_shadow_horizon_ambient_secondary_and_inline_sky_match_actual_participants()
{
    use super::{
        ContributionOwners, FusedPassRole, PassOwners, RENDERER_SYSTEM, SKY_SYSTEM,
        ScenePassContext,
    };
    use crate::contribution::{EffectGraph, SceneContributions, SceneDrawStage};
    use crate::pass_key::{PassKey, SecondaryStage};

    // Standard 3D contributors with default draw_stages() = [Opaque] still draw into shadow,
    // horizon heights, ambient receiver and (when opted in) secondary views.
    let fused = SceneContributions::new(vec![
        Box::new(StubContributor {
            system: Some("ground"),
            stages: vec![SceneDrawStage::Opaque],
            secondary: true,
        }),
        Box::new(StubContributor {
            system: Some("plants"),
            stages: vec![SceneDrawStage::Opaque],
            secondary: true,
        }),
    ]);
    let owners = ContributionOwners::of(&fused, &EffectGraph::default());
    let no_synthetic_no_sky = ScenePassContext {
        has_synthetic_geometry: false,
        has_inline_sky: false,
    };
    let no_synthetic_with_sky = ScenePassContext {
        has_synthetic_geometry: false,
        has_inline_sky: true,
    };
    let with_synthetic_and_sky = ScenePassContext {
        has_synthetic_geometry: true,
        has_inline_sky: true,
    };
    let gp = PassOwners::of(["ground", "plants"]);
    let gp_sky = PassOwners::of(["ground", "plants", SKY_SYSTEM]);
    let gp_renderer = PassOwners::of(["ground", "plants", RENDERER_SYSTEM]);
    let gp_renderer_sky = PassOwners::of(["ground", "plants", RENDERER_SYSTEM, SKY_SYSTEM]);

    let default_declared = PassOwners::system(RENDERER_SYSTEM);

    // Zero synthetic instances + no inline sky: every fused pass carries ONLY ground + plants.
    for key in [
        PassKey::Opaque,
        PassKey::ShadowNear,
        PassKey::ShadowFar,
        PassKey::SunCascade(2),
        PassKey::HorizonHeights,
        PassKey::AmbientReceiver,
        PassKey::Secondary {
            view: 0,
            stage: SecondaryStage::Opaque,
        },
        PassKey::Secondary {
            view: 0,
            stage: SecondaryStage::Sun(0),
        },
    ] {
        assert_eq!(
            owners.resolve(key, &default_declared, no_synthetic_no_sky),
            gp,
            "{key:?} must carry fused ground + plants without renderer"
        );
    }

    // The identity continuation draws the contribution alone, whatever Opaque also draws.
    assert_eq!(
        owners.resolve(
            PassKey::ForwardIdentity,
            &default_declared,
            with_synthetic_and_sky
        ),
        gp
    );

    // Inline atmosphere sky adds SKY_SYSTEM to Opaque alone, not shadow/ambient/secondary.
    assert_eq!(
        owners.resolve(PassKey::Opaque, &default_declared, no_synthetic_with_sky),
        gp_sky
    );
    assert_eq!(
        owners.resolve(
            PassKey::ShadowNear,
            &default_declared,
            no_synthetic_with_sky
        ),
        gp
    );
    assert_eq!(
        owners.resolve(
            PassKey::HorizonHeights,
            &default_declared,
            no_synthetic_with_sky
        ),
        gp
    );
    assert_eq!(
        owners.resolve(
            PassKey::AmbientReceiver,
            &default_declared,
            no_synthetic_with_sky
        ),
        gp
    );

    // Active synthetic geometry + inline sky includes renderer on all fused passes and sky on Opaque.
    assert_eq!(
        owners.resolve(PassKey::Opaque, &default_declared, with_synthetic_and_sky),
        gp_renderer_sky
    );
    assert_eq!(
        owners.resolve(
            PassKey::HorizonHeights,
            &default_declared,
            with_synthetic_and_sky
        ),
        gp_renderer
    );
    assert_eq!(
        owners.resolve(
            PassKey::AmbientReceiver,
            &default_declared,
            with_synthetic_and_sky
        ),
        gp_renderer
    );

    // Dynamic per-frame shadow resolution drops contributor when shadow_bounds() is None, and
    // drops renderer when synthetic casters did not draw.
    assert_eq!(
        owners.resolve_fused(FusedPassRole::Shadow, true, false, false),
        PassOwners::system(RENDERER_SYSTEM)
    );
    assert_eq!(
        owners.resolve_fused(FusedPassRole::Shadow, false, false, true),
        gp
    );
    assert_eq!(
        owners.resolve_fused(FusedPassRole::Shadow, true, false, true),
        gp_renderer
    );

    // A default-pass_owners contribution (like CookedAssets) marks ALL fused passes unknown so
    // shadow, horizon-height and ambient-receiver draws never falsely report exclusive renderer.
    let unknown_contrib = StubContributor {
        system: None,
        stages: vec![SceneDrawStage::Opaque],
        secondary: true,
    };
    let unknown_owners = ContributionOwners::of(&unknown_contrib, &EffectGraph::default());
    for key in [
        PassKey::Opaque,
        PassKey::ShadowNear,
        PassKey::ShadowFar,
        PassKey::SunCascade(2),
        PassKey::HorizonHeights,
        PassKey::AmbientReceiver,
        PassKey::Secondary {
            view: 0,
            stage: SecondaryStage::Opaque,
        },
        PassKey::Secondary {
            view: 0,
            stage: SecondaryStage::Sun(0),
        },
    ] {
        assert!(
            unknown_owners
                .resolve(key, &default_declared, with_synthetic_and_sky)
                .has_unknown(),
            "{key:?} with unknown contributor must be marked unknown"
        );
    }

    assert_mixed_scene_contributions(
        &default_declared,
        no_synthetic_no_sky,
        no_synthetic_with_sky,
        &gp,
    );
}

fn assert_mixed_scene_contributions(
    default_declared: &super::PassOwners,
    no_synthetic_no_sky: super::ScenePassContext,
    no_synthetic_with_sky: super::ScenePassContext,
    gp: &super::PassOwners,
) {
    use super::{ContributionOwners, FusedPassRole, PassOwners, SKY_SYSTEM};
    use crate::contribution::{
        EffectGraph, SceneContribution as _, SceneContributions, SceneDrawStage,
    };
    use crate::pass_key::{PassKey, SecondaryStage};

    // PassOwners::none() and PassOwners::of([]) are non-participating union identities, distinct
    // from PassOwners::unknown() / Default.
    assert!(PassOwners::none().is_empty());
    assert!(!PassOwners::none().has_unknown());
    assert_eq!(PassOwners::of::<&str>([]), PassOwners::none());
    assert!(PassOwners::unknown().has_unknown());
    assert!(!PassOwners::unknown().is_empty());
    assert_eq!(
        PassOwners::system("ground").union(&PassOwners::none()),
        PassOwners::system("ground")
    );
    assert_eq!(
        PassOwners::none().union(&PassOwners::system("ground")),
        PassOwners::system("ground")
    );
    assert!(
        PassOwners::system("ground")
            .union(&PassOwners::unknown())
            .has_unknown()
    );

    // Mixed secondary_views_enabled() in SceneContributions excludes opt-out members from
    // SecondaryOpaque and SecondaryShadow while keeping them in main Opaque and Shadow.
    let mixed_secondary = SceneContributions::new(vec![
        Box::new(StubContributor {
            system: Some("ground"),
            stages: vec![SceneDrawStage::Opaque],
            secondary: true,
        }),
        Box::new(StubContributor {
            system: Some("plants"),
            stages: vec![SceneDrawStage::Opaque],
            secondary: false,
        }),
    ]);
    let mixed_sec_owners = ContributionOwners::of(&mixed_secondary, &EffectGraph::default());
    assert_eq!(
        mixed_sec_owners.resolve(PassKey::Opaque, default_declared, no_synthetic_no_sky),
        *gp
    );
    assert_eq!(
        mixed_sec_owners.resolve(PassKey::ShadowNear, default_declared, no_synthetic_no_sky),
        *gp
    );
    assert_eq!(
        mixed_sec_owners.resolve(
            PassKey::Secondary {
                view: 0,
                stage: SecondaryStage::Opaque,
            },
            default_declared,
            no_synthetic_no_sky
        ),
        PassOwners::system("ground")
    );
    assert_eq!(
        mixed_sec_owners.resolve(
            PassKey::Secondary {
                view: 0,
                stage: SecondaryStage::Sun(0),
            },
            default_declared,
            no_synthetic_no_sky
        ),
        PassOwners::system("ground")
    );

    // A 3D effect-only contributor (default draw_stages() = [Opaque], shadow_bounds = None)
    // alongside a geometry contributor is excluded from fused passes when returning
    // PassOwners::none() / PassOwners::of([]) and from live Shadow passes by shadow_bounds().
    let composite_clean = SceneContributions::new(vec![
        Box::new(ShadowCastingGround),
        Box::new(EffectOnlyWater {
            return_empty_for_fused: true,
        }),
    ]);
    let composite_graph = composite_clean.effect_graph();
    let composite_owners = ContributionOwners::of(&composite_clean, &composite_graph);
    assert_eq!(
        composite_owners.resolve(PassKey::Opaque, default_declared, no_synthetic_with_sky),
        PassOwners::of(["ground", SKY_SYSTEM])
    );
    assert_eq!(
        composite_owners.resolve(PassKey::ShadowNear, default_declared, no_synthetic_with_sky),
        PassOwners::system("ground")
    );
    assert_eq!(
        composite_owners.resolve(
            PassKey::HorizonHeights,
            default_declared,
            no_synthetic_with_sky
        ),
        PassOwners::system("ground")
    );
    assert_eq!(
        composite_owners.resolve(
            PassKey::AmbientReceiver,
            default_declared,
            no_synthetic_with_sky
        ),
        PassOwners::system("ground")
    );
    assert_eq!(
        composite_owners.resolve(PassKey::Effect(0), default_declared, no_synthetic_with_sky),
        PassOwners::system("water")
    );

    // Even if an effect-only contributor returns PassOwners::system("water") for Shadow,
    // live shadow_bounds() filtering excludes it when ShadowCastingGround provides bounds.
    let composite_naive_water = SceneContributions::new(vec![
        Box::new(ShadowCastingGround),
        Box::new(EffectOnlyWater {
            return_empty_for_fused: false,
        }),
    ]);
    let live_shadow = composite_naive_water.pass_owners(super::ContributedPass::Shadow);
    assert_eq!(
        ContributionOwners::resolve_fused_live(
            FusedPassRole::Shadow,
            false,
            false,
            Some(&live_shadow)
        ),
        PassOwners::system("ground")
    );

    // Empty SceneContributions does not poison fused passes with unknown.
    let empty_list = SceneContributions::default();
    let empty_owners = ContributionOwners::of(&empty_list, &EffectGraph::default());
    assert_eq!(
        empty_owners.resolve(PassKey::Opaque, default_declared, no_synthetic_with_sky),
        PassOwners::system(SKY_SYSTEM)
    );
}
