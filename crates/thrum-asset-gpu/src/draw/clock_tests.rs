//! WP5.1: the cooked clock is the committed endpoint's seconds and nothing else.

use std::{cell::Cell, time::Duration};

use thrum_render::contribution::EffectTime;

use super::{simulation_seconds, stage_clock};

fn at(tick: u64, step_ms: u64) -> EffectTime {
    EffectTime {
        epoch: 7,
        timeline: 1,
        tick,
        tick_duration: Duration::from_millis(step_ms),
        alpha: 0.0,
        display_phase: 0.0,
        capture: false,
    }
}

fn bits(time: &EffectTime) -> u32 {
    simulation_seconds(time).to_bits()
}

/// What the GPU holds after the recordings in `frames` reach the queue in order: every staged
/// write lands at the next submission, in order, whether or not its own recording was submitted.
fn uploaded(staged: &Cell<u32>, frames: &[EffectTime], gpu: &mut f32) -> usize {
    let mut writes = 0;
    for frame in frames {
        if let Some([seconds, ..]) = stage_clock(staged, frame) {
            *gpu = seconds;
            writes += 1;
        }
    }
    writes
}

#[test]
fn tick_zero_is_zero_and_the_fresh_buffer_needs_no_upload() {
    assert_eq!(bits(&at(0, 10)), 0);
    assert_eq!(bits(&at(0, 20)), 0);
    // A new buffer is zeroed and its staged bits start at zero, so tick zero uploads nothing.
    let staged = Cell::new(0);
    let mut gpu = 0.0;
    assert_eq!(uploaded(&staged, &[at(0, 10), at(0, 10)], &mut gpu), 0);
    assert_eq!(gpu.to_bits(), 0);
}

#[test]
fn two_tick_rates_at_equal_elapsed_time_share_the_bits() {
    for (fast, slow, seconds) in [(100, 50, 1.0_f32), (200, 100, 2.0), (30, 15, 0.3)] {
        let fast = at(fast, 10);
        assert_eq!(bits(&fast), seconds.to_bits(), "{fast:?}");
        assert_eq!(bits(&fast), bits(&at(slow, 20)));
    }
    // Not a frame counter or a fixed 60 Hz conversion: 60 ticks at 10 ms are 0.6 s.
    assert_eq!(bits(&at(60, 10)), 0.6_f32.to_bits());
    // The exact f64 product, rounded once: 3 ticks of 1/3 s are 0.999 999 999 s, whose nearest
    // f32 is 1.0, not three rounded thirds.
    let third = EffectTime {
        tick_duration: Duration::from_nanos(333_333_333),
        ..at(3, 10)
    };
    assert_eq!(bits(&third), 1.0_f32.to_bits());
    // Long runs are not accumulated: tick 10 000 000 at 10 ms is exactly 100 000 s.
    assert_eq!(bits(&at(10_000_000, 10)), 100_000.0_f32.to_bits());
}

#[test]
fn a_repeated_tick_with_new_alpha_display_phase_or_capture_keeps_the_bits_and_uploads_nothing() {
    let staged = Cell::new(0);
    let mut gpu = 0.0;
    assert_eq!(uploaded(&staged, &[at(100, 10)], &mut gpu), 1);
    let held: Vec<_> = [(0.25, 0.1, false), (0.75, 0.9, true), (0.999, 1.4, false)]
        .into_iter()
        .map(|(alpha, display_phase, capture)| EffectTime {
            alpha,
            display_phase,
            capture,
            ..at(100, 10)
        })
        .collect();
    for time in &held {
        assert_eq!(bits(time), 1.0_f32.to_bits());
    }
    assert_eq!(uploaded(&staged, &held, &mut gpu), 0);
    assert_eq!(gpu, 1.0);
}

#[test]
fn a_skipped_frame_jumps_straight_to_the_next_sampled_tick() {
    let staged = Cell::new(0);
    let mut gpu = 0.0;
    uploaded(&staged, &[at(100, 10)], &mut gpu);
    // Ticks 101 to 139 were never sampled; nothing interpolates or catches up.
    assert_eq!(uploaded(&staged, &[at(140, 10)], &mut gpu), 1);
    assert_eq!(gpu.to_bits(), 1.4_f32.to_bits());
}

#[test]
fn a_discarded_recording_cannot_advance_the_submitted_clock() {
    let staged = Cell::new(0);
    let mut gpu = 0.0;
    uploaded(&staged, &[at(100, 10)], &mut gpu);
    // Tick 200 is recorded then discarded; the next submitted recording is back at 100.
    let writes = uploaded(&staged, &[at(200, 10), at(100, 10)], &mut gpu);
    assert_eq!(writes, 2);
    assert_eq!(gpu, 1.0);
    // Discarded at 200, then resubmitted at 200: the one staged write is that endpoint's.
    uploaded(&staged, &[at(200, 10)], &mut gpu);
    assert_eq!(uploaded(&staged, &[at(200, 10)], &mut gpu), 0);
    assert_eq!(gpu, 2.0);
}

#[test]
fn rewind_and_a_replacement_timeline_use_the_selected_endpoint_at_once() {
    let staged = Cell::new(0);
    let mut gpu = 0.0;
    uploaded(&staged, &[at(200, 10)], &mut gpu);
    let rewound = EffectTime {
        timeline: 2,
        ..at(100, 10)
    };
    assert_eq!(uploaded(&staged, &[rewound], &mut gpu), 1);
    assert_eq!(gpu, 1.0);
    // A new epoch and timeline at the same endpoint keep the same bits: neither enters the value.
    let replaced = EffectTime {
        epoch: 99,
        timeline: 5,
        ..at(100, 10)
    };
    assert_eq!(bits(&replaced), bits(&at(100, 10)));
    assert_eq!(uploaded(&staged, &[replaced], &mut gpu), 0);
    // Replay at a different cadence reaches the same bits at the same endpoint.
    let mut replay = 0.0;
    let fresh = Cell::new(0);
    uploaded(
        &fresh,
        &[at(0, 10), at(37, 10), at(81, 10), at(100, 10)],
        &mut replay,
    );
    assert_eq!(replay.to_bits(), gpu.to_bits());
}
