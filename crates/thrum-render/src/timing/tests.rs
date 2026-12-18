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
    names.push("depth", TimingCategory::Forward, || "depth".into());
    names.push("forward", TimingCategory::Forward, || "forward".into());
    let first = Arc::clone(&names.slots[0]);
    let second = Arc::clone(&names.slots[1]);
    names.clear();
    names.push("depth", TimingCategory::Forward, || "depth".into());
    names.push("forward", TimingCategory::Forward, || "forward".into());
    assert!(Arc::ptr_eq(&first, &names.slots[0]));
    assert!(Arc::ptr_eq(&second, &names.slots[1]));
    names.clear();
    names.push("shadow", TimingCategory::Forward, || "shadow".into());
    assert!(!Arc::ptr_eq(&first, &names.slots[0]));
    assert_eq!(names.slots[1].as_ref(), "forward");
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
