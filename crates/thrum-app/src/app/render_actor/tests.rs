use super::{FrameError, RenderOutcome, drain_wait, ensure_running, frame_failure};
use std::sync::atomic::{AtomicBool, Ordering};

#[test]
fn only_gpu_failures_with_a_device_loss_signal_become_recovery() {
    assert!(matches!(
        frame_failure(FrameError::NativeCommandBuffer { generation: 7 }, false),
        RenderOutcome::DeviceLost
    ));
    for error in [
        FrameError::World("authority failure".into()),
        FrameError::Scene("scene failure".into()),
        FrameError::InvalidState("stale source"),
    ] {
        assert!(matches!(
            frame_failure(error, true),
            RenderOutcome::Frame(Err(_))
        ));
    }
    assert!(matches!(
        frame_failure(
            FrameError::gpu(
                "validation",
                thrum_render::error::RenderError::InvalidLighting
            ),
            false
        ),
        RenderOutcome::Frame(Err(_))
    ));
    assert!(matches!(
        frame_failure(FrameError::DeviceLost("lost".into()), false),
        RenderOutcome::DeviceLost
    ));
}

#[test]
fn shutdown_gate_refuses_work_without_a_gpu_or_world_operation() {
    let stopped = AtomicBool::new(false);
    ensure_running(&stopped).unwrap();
    stopped.store(true, Ordering::Release);
    assert!(matches!(
        ensure_running(&stopped),
        Err(FrameError::InvalidState(_))
    ));
}

#[test]
fn final_wait_reports_observed_loss_but_preserves_genuine_wait_failures() {
    assert!(!drain_wait(Ok(wgpu::PollStatus::QueueEmpty), false).unwrap());
    assert!(drain_wait(Ok(wgpu::PollStatus::QueueEmpty), true).unwrap());
    assert!(drain_wait(Err(wgpu::PollError::Timeout), true).unwrap());
    assert!(drain_wait(Err(wgpu::PollError::Timeout), false).is_err());
    assert!(drain_wait(Err(wgpu::PollError::WrongSubmissionIndex(2, 1)), true).is_err());
}

#[test]
fn tick_work_before_slot_wait_with_and_without_a_free_slot_before_deadline() {
    use super::{FrameSample, SlotWaitHost, wait_for_frame_slot};
    use std::{cell::RefCell, time::Duration};

    struct Host<'a> {
        calls: &'a RefCell<Vec<&'static str>>,
        free_on_poll: bool,
        free: bool,
    }

    impl SlotWaitHost for Host<'_> {
        fn ask_tick_stage(&mut self) -> Result<(), FrameError> {
            self.calls.borrow_mut().push("ask");
            Ok(())
        }

        fn has_free_slot(&self) -> bool {
            self.free
        }

        fn poll_completed(&mut self) -> Result<Option<FrameSample>, FrameError> {
            self.calls.borrow_mut().push("poll");
            self.free = self.free_on_poll;
            Ok(None)
        }
    }

    for (free_on_poll, expected) in [
        (true, &["ask", "poll"][..]),
        (false, &["ask", "poll", "sleep"][..]),
    ] {
        let calls = RefCell::new(Vec::new());
        let mut host = Host {
            calls: &calls,
            free_on_poll,
            free: false,
        };
        let mut remaining = Duration::from_micros(250);
        let stopped = AtomicBool::new(false);
        wait_for_frame_slot(
            &mut host,
            &mut [None],
            &stopped,
            || std::mem::take(&mut remaining),
            |_| calls.borrow_mut().push("sleep"),
        )
        .unwrap();
        assert_eq!(calls.borrow().as_slice(), expected);
        assert_eq!(host.free, free_on_poll);
    }
}

#[test]
fn frame_admission_refuses_expired_and_served_fixed_rate_targets() {
    use super::{SurfaceStatus, TargetLeadStatus, frame_admission};
    use crate::app::refresh_account::{Account, Place};

    let mut account = Account::default();
    account.set_fixed_rate(true);
    account.callback(0.125, 0.125);
    assert!(matches!(
        frame_admission(true, account.begin(0.125, 0.125), TargetLeadStatus::Late),
        Some(SurfaceStatus::DisplayTargetExpired)
    ));
    account.complete(Place::EncodeSubmit, None);

    account.callback(0.25, 0.125);
    assert!(frame_admission(true, account.begin(0.25, 0.20), TargetLeadStatus::Future).is_none());
    // A timely admission can still serve the next interval after encoding.
    account.present(0.26, 4);
    account.complete(Place::EncodeSubmit, Some((0.26, 4)));
    account.callback(0.375, 0.125);
    assert!(matches!(
        frame_admission(true, account.begin(0.375, 0.27), TargetLeadStatus::Future),
        Some(SurfaceStatus::DisplayIntervalServed)
    ));
    assert!(frame_admission(false, true, TargetLeadStatus::Late).is_none());
}

#[test]
fn frame_admission_reply_keeps_the_sample_already_taken_during_a_slot_wait() {
    use super::drain_frame_reports;

    let mut published = [8, 9].into_iter();
    let mut reply = [Some(7), None];
    drain_frame_reports(&mut reply, || published.next());
    assert_eq!(reply, [Some(7), Some(8)]);
    assert_eq!(published.next(), Some(9));
}

#[test]
fn frame_admission_policy_rejects_old_extent_edits_and_leases() {
    use super::{ExtentPolicy, ExtentRequest};

    let initial = ExtentPolicy {
        extent: ExtentRequest {
            extent: [640, 480],
            output_scale: thrum_render::synthetic::RenderScale::Native,
            output_scale_forced: false,
            backing_scale: 2.0_f64.to_bits(),
            format: wgpu::TextureFormat::Bgra8UnormSrgb,
            device: 3,
        },
        surface: 5,
        edits: 9,
    };
    assert!(initial.reuses(Some(initial), false, false));
    assert!(!initial.reuses(Some(initial), true, false));
    assert!(!initial.reuses(Some(initial), false, true));
    for changed in [
        ExtentPolicy {
            edits: 10,
            ..initial
        },
        ExtentPolicy {
            surface: 6,
            ..initial
        },
        ExtentPolicy {
            extent: ExtentRequest {
                device: 4,
                ..initial.extent
            },
            ..initial
        },
        ExtentPolicy {
            extent: ExtentRequest {
                extent: [800, 480],
                ..initial.extent
            },
            ..initial
        },
        ExtentPolicy {
            extent: ExtentRequest {
                format: wgpu::TextureFormat::Rgba16Float,
                ..initial.extent
            },
            ..initial
        },
    ] {
        assert!(!changed.reuses(Some(initial), false, false));
    }
}
