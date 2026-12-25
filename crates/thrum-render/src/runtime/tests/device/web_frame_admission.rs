//! Browser frame admission (PLATFORM-RUNTIME-WEB WP2) on a real Metal device standing in
//! for Chrome WebGPU: a completed render releases its target at the next poll, an outstanding
//! render keeps it, a delayed optional report never holds a target, and a stale completion
//! from a replaced device cannot release a new render.

use super::*;
use crate::{
    runtime::{SlotPhase, SlotState},
    timing::TimingRefusal,
};
use std::sync::atomic::AtomicBool;

fn wait_idle(host: &Host) {
    host.device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(Duration::from_secs(5)),
        })
        .expect("GPU idle");
}

/// Submit one frame into each current slot, without the admission poll in between.
fn submit_ring(host: &mut Host) -> Vec<u64> {
    let mut report = host
        .advance(Duration::ZERO)
        .expect("world observation")
        .submit(None)
        .expect("no optional view");
    let mut orders = Vec::new();
    for slot in 0..IN_FLIGHT {
        assert!(matches!(host.slots[slot].state, SlotState::Free));
        orders.push(host.next_submission_order);
        let frame = host.extract_serial(Duration::ZERO, 0, 0).expect("extract");
        host.submit_extracted(
            slot,
            &mut report,
            None,
            frame,
            crate::runtime::Instant::now(),
        )
        .expect("slot submission");
    }
    orders
}

/// Replace a slot's completion flag with one only the test sets.
fn gate(host: &mut Host, slot: usize) -> Arc<AtomicBool> {
    let gate = Arc::new(AtomicBool::new(false));
    host.slots[slot].render_done = Arc::clone(&gate);
    gate
}

fn drain(host: &mut Host, count: usize) -> Vec<FrameSample> {
    let mut samples = Vec::new();
    thrum_test_support::wait::until("reports", Duration::from_secs(10), || {
        while let Some(sample) = host.poll_completed().expect("poll") {
            samples.push(sample);
        }
        (samples.len() >= count).then_some(())
    });
    samples
}

async fn timed_host(test_gpu: &thrum_test_support::Gpu) -> Host {
    let (capabilities, queue) = gpu(test_gpu, 7).await;
    let mut host = host(&capabilities, &queue, Policy::default()).await;
    host.set_release_targets_before_reports(true);
    host.set_timing_requested(true);
    host
}

/// One device test, three hosts: the WP2.2 admission cases.
#[test]
fn web_frame_admission_releases_completed_targets_and_refuses_stale_completions() {
    outstanding_render_holds_its_target_until_completion();
    delayed_reports_never_hold_targets_and_recover();
    stale_completion_cannot_release_a_replacement_render();
}

fn outstanding_render_holds_its_target_until_completion() {
    let Some(test_gpu) = thrum_test_support::gpu("web frame admission", Some(wgpu::Backend::Metal))
    else {
        return;
    };
    pollster::block_on(async {
        let mut host = timed_host(&test_gpu).await;
        let orders = submit_ring(&mut host);
        let outstanding = gate(&mut host, 0);
        wait_idle(&host);
        host.poll_completed().expect("poll");
        // The GPU finished both, but slot 0's completion has not been delivered.
        let views = host.slot_views();
        assert_eq!(views[0].phase, SlotPhase::Rendering);
        assert_eq!(views[0].submission, Some(orders[0]));
        assert_eq!(
            views[1].phase,
            SlotPhase::Free,
            "a completed render frees its target"
        );
        assert_eq!(views[1].stored_report, Some(orders[1]));
        assert!(host.has_free_slot());
        assert_eq!(host.admissible_slot(), Some(1));
        // Ring full: with both renders outstanding, nothing is admissible.
        let mut report = host.advance(Duration::ZERO).unwrap().submit(None).unwrap();
        let frame = host.extract_serial(Duration::ZERO, 0, 0).unwrap();
        host.submit_extracted(1, &mut report, None, frame, crate::runtime::Instant::now())
            .unwrap();
        let second = gate(&mut host, 1);
        wait_idle(&host);
        host.poll_completed().expect("poll");
        assert!(!host.has_free_slot());
        assert_eq!(host.admissible_slot(), None);
        // Completion: the next poll admits a frame. Both complete before it, because a poll of its
        // own for the second would sometimes find slot 0's report published and slot 1's storage free.
        outstanding.store(true, Ordering::Release);
        second.store(true, Ordering::Release);
        assert!(host.poll_completed().expect("poll").is_none());
        assert!(host.has_free_slot());
        assert_eq!(host.admissible_slot(), Some(0));
        let samples = drain(&mut host, 3);
        let published: Vec<u64> = samples.iter().map(|s| s.submission_order).collect();
        assert_eq!(published, vec![orders[0], orders[1], orders[1] + 1]);
        assert!(samples[..2].iter().all(|s| s.gpu_pass_ns.is_some()));
        // Slot 1's storage still held its earlier report, which publishes only
        // after slot 0's: the later optional report is counted unavailable and
        // never holds the target.
        assert!(samples[2].timing_fault && samples[2].gpu_pass_ns.is_none());
        assert_eq!(
            host.timing_stats().refused(TimingRefusal::ReportCapacity),
            1
        );
        assert_eq!(host.pending_frames(), 0);
    });
}

fn delayed_reports_never_hold_targets_and_recover() {
    let Some(test_gpu) = thrum_test_support::gpu("web delayed reports", Some(wgpu::Backend::Metal))
    else {
        return;
    };
    pollster::block_on(async {
        let mut host = timed_host(&test_gpu).await;
        let fresh = submit_ring(&mut host);
        let measured = drain(&mut host, IN_FLIGHT);
        assert!(measured.iter().all(|s| s.gpu_pass_ns.is_some()));
        // Delay optional report collection, as a late map would.
        host.hold_report_collection(true);
        let stored = submit_ring(&mut host);
        wait_idle(&host);
        host.poll_completed().expect("poll");
        let views = host.slot_views();
        for (slot, view) in views.iter().enumerate() {
            assert_eq!(
                view.phase,
                SlotPhase::Free,
                "stored report releases slot {slot}"
            );
            assert_eq!(view.stored_report, Some(stored[slot]));
        }
        // Report storage is full: the next renders still release their targets
        // and their optional reports are counted unavailable.
        let refused = submit_ring(&mut host);
        wait_idle(&host);
        assert!(
            host.poll_completed().expect("poll").is_none(),
            "order waits on stored reports"
        );
        assert!(host.has_free_slot());
        assert_eq!(host.admissible_slot(), Some(0));
        assert_eq!(
            host.timing_stats().refused(TimingRefusal::ReportCapacity),
            2
        );
        // Release: stored reports publish first, in submission order.
        host.hold_report_collection(false);
        let samples = drain(&mut host, 2 * IN_FLIGHT);
        let orders: Vec<u64> = samples.iter().map(|s| s.submission_order).collect();
        assert_eq!(orders, [stored.clone(), refused.clone()].concat());
        for sample in &samples[..IN_FLIGHT] {
            let timing = sample.gpu_pass_ns.as_ref().expect("stored report measured");
            let frame = timing.frame().expect("timing identity");
            assert_eq!(frame.submission_order, sample.submission_order);
            assert_eq!(frame.device_generation, 7);
        }
        for sample in &samples[IN_FLIGHT..] {
            assert!(sample.timing_requested && sample.timing_fault && sample.gpu_pass_ns.is_none());
        }
        // Fresh delivery from the first new submission with space.
        let after = submit_ring(&mut host);
        let samples = drain(&mut host, IN_FLIGHT);
        assert_eq!(
            samples
                .iter()
                .map(|s| s.submission_order)
                .collect::<Vec<_>>(),
            after
        );
        assert!(samples.iter().all(|s| s.gpu_pass_ns.is_some()));
        assert_eq!(host.pending_frames(), 0);
        assert!(fresh[0] < stored[0]);
        let stats = host.timing_stats();
        assert_eq!(stats.gathered, stats.published + stats.total_refused());
    });
}

fn stale_completion_cannot_release_a_replacement_render() {
    let Some(test_gpu) =
        thrum_test_support::gpu("web stale completion", Some(wgpu::Backend::Metal))
    else {
        return;
    };
    pollster::block_on(async {
        let mut host = timed_host(&test_gpu).await;
        submit_ring(&mut host);
        let stale: Vec<_> = (0..IN_FLIGHT).map(|slot| gate(&mut host, slot)).collect();
        let inputs = host.device_prepare_inputs().expect("replacement inputs");
        let (replacement, new_queue) = gpu(&test_gpu.fresh_adapter(), 8).await;
        let mut candidate = inputs
            .prepare(&replacement, &new_queue, Some(surface()))
            .await
            .expect("replacement");
        host.publish_device(&mut candidate).expect("publish");
        let orders = submit_ring(&mut host);
        let current: Vec<_> = (0..IN_FLIGHT).map(|slot| gate(&mut host, slot)).collect();
        // The retired device's completions arrive late.
        for flag in &stale {
            flag.store(true, Ordering::Release);
        }
        wait_idle(&host);
        host.poll_completed().expect("poll");
        assert!(
            !host.has_free_slot(),
            "a stale completion released a new render"
        );
        for (slot, view) in host.slot_views().iter().enumerate() {
            assert_eq!(view.phase, SlotPhase::Rendering);
            assert_eq!(view.submission, Some(orders[slot]));
        }
        for flag in &current {
            flag.store(true, Ordering::Release);
        }
        let samples = drain(&mut host, IN_FLIGHT);
        for sample in &samples {
            let frame = sample.gpu_pass_ns.as_ref().unwrap().frame().unwrap();
            assert_eq!(frame.device_generation, 8);
        }
    });
}
