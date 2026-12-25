use super::*;
#[cfg(not(target_arch = "wasm32"))]
mod history;
mod sun;

#[test]
fn weather_lapse_rejects_stale_refresh_phases() {
    use refresh::{RefreshCycle, WeatherResponse, WeatherSubmission};

    let eval_rate = |dt_per_sub: f64, stride: u32| {
        let mut cycle = RefreshCycle::default();
        let mut decision = None;
        for step in 0..=(stride * stride) {
            let sub = WeatherSubmission {
                weather_time: f64::from(step) * dt_per_sub,
                coverage: 0.5,
                kind: 1.0,
                ..Default::default()
            };
            let d = cycle.evaluate(sub, stride, step == 0);
            cycle.commit(sub, d.full_trace && !d.history_valid);
            decision = Some(d);
        }
        decision.unwrap()
    };

    assert!(eval_rate(0.0, 4).history_valid);
    assert!(eval_rate(1.0 / 30.0, 2).history_valid);
    let lapse = eval_rate(60.0 / 30.0, 2);
    assert_eq!(lapse.response, WeatherResponse::StaleTime);
    assert!(!lapse.history_valid);
    assert_eq!(lapse.trace_stride, 2);
}

#[test]
fn refresh_cycle_tracks_actual_tick_span_at_60_and_120_hz() {
    use refresh::{RefreshCycle, WeatherResponse, WeatherSubmission};

    let dt = 1.0 / 60.0;

    // 60 submissions/s on a 60 Hz tick: after warm-up (3 prior submissions),
    // the oldest phase spans exactly 3 ticks on every frame.
    let mut cycle_60 = RefreshCycle::default();
    for frame in 0..16u32 {
        let sub = WeatherSubmission {
            weather_time: f64::from(frame) * dt,
            coverage: 0.5,
            kind: 1.0,
            ..Default::default()
        };
        let d = cycle_60.evaluate(sub, 2, frame == 0);
        if frame > 0 {
            assert_eq!(d.response, WeatherResponse::Keep);
            assert_eq!(d.trace_stride, 2);
            assert!(d.history_valid);
            assert!(!d.full_trace);
        }
        if frame >= 3 {
            assert!(
                (d.cycle_age_secs - 3.0 * dt).abs() < 1e-12,
                "frame {frame} at 60 sub/s must span 3 ticks, got {}",
                d.cycle_age_secs / dt
            );
            assert_eq!(d.retained_submissions, 3);
        }
        cycle_60.commit(sub, d.full_trace && !d.history_valid);
    }

    // 120 submissions/s on a 60 Hz tick (two submissions per tick): after
    // warm-up, the oldest phase alternates between 1 and 2 ticks.
    let mut cycle_120 = RefreshCycle::default();
    let mut spans = Vec::new();
    for frame in 0..16u32 {
        let tick = frame / 2;
        let sub = WeatherSubmission {
            weather_time: f64::from(tick) * dt,
            coverage: 0.5,
            kind: 1.0,
            ..Default::default()
        };
        let d = cycle_120.evaluate(sub, 2, frame == 0);
        if frame > 0 {
            assert_eq!(d.response, WeatherResponse::Keep);
            assert_eq!(d.trace_stride, 2);
            assert!(d.history_valid);
            assert!(!d.full_trace);
        }
        if frame >= 3 {
            let expected_ticks = if frame % 2 == 1 { 1.0 } else { 2.0 };
            assert!(
                (d.cycle_age_secs - expected_ticks * dt).abs() < 1e-12,
                "frame {frame} at 120 sub/s must span {expected_ticks} ticks, got {}",
                d.cycle_age_secs / dt
            );
            spans.push(frame % 2 == 0);
            assert_eq!(d.retained_submissions, 3);
        }
        cycle_120.commit(sub, d.full_trace && !d.history_valid);
    }
    assert_eq!(spans.len(), 13);
}

#[test]
fn refresh_cycle_keeps_stride_two_and_history_through_5s_ramp_at_60_and_120_hz() {
    use refresh::{RefreshCycle, WeatherSubmission};
    use thrum_cloud_model::{Parameters, State};

    let fair = Parameters {
        coverage: 0.50,
        kind: 1.0,
        wind: [10.0, 0.0],
        time_scale: 1.0,
    };
    let overcast = Parameters {
        coverage: 1.0,
        kind: 0.0,
        wind: [10.0, 0.0],
        time_scale: 1.0,
    };
    let dt = 1.0 / 60.0;

    for subs_per_tick in [1u32, 2u32] {
        let mut state = State::new(fair, 5.0, 0).expect("valid cloud state");
        let mut cycle = RefreshCycle::default();
        let mut frame = 0u32;

        // 1 s steady fair, 5 s ramp to overcast, 1 s hold, 5 s ramp back to fair.
        for tick in 0..=(12 * 60u64) {
            if tick == 60 {
                state.set_target(overcast).expect("overcast target");
            } else if tick == 7 * 60 {
                state.set_target(fair).expect("fair target");
            }
            if tick > 0 {
                state.step(tick, dt).expect("step");
            }
            let p = state.parameters();
            let sub = WeatherSubmission {
                weather_time: state.time(),
                coverage: p.coverage,
                kind: p.kind,
                ..Default::default()
            };
            for _ in 0..subs_per_tick {
                let d = cycle.evaluate(sub, 2, frame == 0);
                if frame > 0 {
                    assert_eq!(
                        d.trace_stride, 2,
                        "5s ramp dropped stride at subs_per_tick={subs_per_tick} tick={tick} frame={frame}"
                    );
                    assert!(
                        d.history_valid,
                        "5s ramp dropped history at subs_per_tick={subs_per_tick} tick={tick} frame={frame}"
                    );
                    assert!(!d.full_trace);
                }
                cycle.commit(sub, d.full_trace && !d.history_valid);
                frame += 1;
            }
        }
    }
}

#[test]
fn refresh_cycle_one_tick_jump_forces_full_trace_and_recovers_within_one_cycle() {
    use refresh::{RefreshCycle, WeatherResponse, WeatherSubmission};

    let dt = 1.0 / 60.0;
    let mut cycle = RefreshCycle::default();

    // Warm up in clear weather at stride 2.
    for tick in 0..6u32 {
        let sub = WeatherSubmission {
            weather_time: f64::from(tick) * dt,
            coverage: 0.0,
            kind: 1.0,
            ..Default::default()
        };
        let d = cycle.evaluate(sub, 2, tick == 0);
        cycle.commit(sub, d.full_trace && !d.history_valid);
    }

    // One-tick jump from clear (0.0, 1.0) to overcast (1.0, 0.0).
    let jump = WeatherSubmission {
        weather_time: 6.0 * dt,
        coverage: 1.0,
        kind: 0.0,
        ..Default::default()
    };
    let d_jump = cycle.evaluate(jump, 2, false);
    assert_eq!(d_jump.response, WeatherResponse::FullTrace);
    assert_eq!(d_jump.trace_stride, 1);
    assert!(d_jump.full_trace);
    assert!(!d_jump.history_valid);
    cycle.commit(jump, d_jump.full_trace && !d_jump.history_valid);

    // Steady overcast afterwards must return to stride 2 within one cycle
    // (immediately on the next submission), with only the jump frame retained.
    let next = WeatherSubmission {
        weather_time: 7.0 * dt,
        coverage: 1.0,
        kind: 0.0,
        ..Default::default()
    };
    let d_next = cycle.evaluate(next, 2, false);
    assert_eq!(d_next.retained_submissions, 1);
    assert_eq!(d_next.response, WeatherResponse::Keep);
    assert_eq!(d_next.trace_stride, 2);
    assert!(d_next.history_valid);
    assert!(!d_next.full_trace);
}

#[test]
fn refresh_cycle_per_tick_rate_within_stride_two_exceeds_on_longer_cycle() {
    use refresh::{RefreshCycle, WEATHER_BOUND_TOLERANCE, WeatherResponse, WeatherSubmission};

    let dt = 1.0 / 60.0;
    // Proving ground 5 s ramp rate: 1/300 per tick.
    // Over stride 2 (3 ticks): 0.01 <= WEATHER_BOUND_TOLERANCE (0.015).
    // Over stride 4 (15 ticks): 0.05 > WEATHER_BOUND_TOLERANCE (0.015).
    let rate_per_tick = 1.0 / 300.0;
    assert!(3.0 * rate_per_tick <= WEATHER_BOUND_TOLERANCE);
    assert!(15.0 * rate_per_tick > WEATHER_BOUND_TOLERANCE);

    let run = |stride: u32| {
        let mut cycle = RefreshCycle::default();
        let mut last = None;
        for tick in 0..=20u32 {
            let sub = WeatherSubmission {
                weather_time: f64::from(tick) * dt,
                coverage: (0.50 + f64::from(tick) * rate_per_tick).min(1.0),
                kind: (1.0 - f64::from(tick) * rate_per_tick).max(0.0),
                ..Default::default()
            };
            let d = cycle.evaluate(sub, stride, tick == 0);
            cycle.commit(sub, d.full_trace && !d.history_valid);
            last = Some(d);
        }
        last.unwrap()
    };

    let d2 = run(2);
    assert_eq!(d2.response, WeatherResponse::Keep);
    assert_eq!(d2.trace_stride, 2);
    assert!(d2.history_valid);
    assert!(!d2.bound_history);

    let d4 = run(4);
    assert_eq!(d4.response, WeatherResponse::BoundHistory);
    assert_eq!(d4.trace_stride, 4);
    assert!(d4.history_valid);
    assert!(d4.bound_history);
}

#[test]
fn refresh_cycle_equal_cycle_change_over_different_tick_counts_decides_alike() {
    use refresh::{RefreshCycle, WeatherResponse, WeatherSubmission};

    let dt = 1.0 / 60.0;

    // Evaluate a stride-2 cycle (3 prior submissions) where the same total
    // coverage delta is split across either 1 advancing tick (+ 2 repeated
    // ticks) or 3 advancing ticks.
    let eval_split = |deltas: [f64; 3]| {
        let mut cycle = RefreshCycle::default();
        let mut cov = 0.50;
        let base = WeatherSubmission {
            weather_time: 0.0,
            coverage: cov,
            kind: 1.0,
            ..Default::default()
        };
        let d0 = cycle.evaluate(base, 2, true);
        cycle.commit(base, d0.full_trace && !d0.history_valid);

        let mut last = d0;
        for (step, delta) in (1u32..=3).zip(deltas) {
            cov += delta;
            let sub = WeatherSubmission {
                weather_time: f64::from(step) * dt,
                coverage: cov,
                kind: 1.0,
                ..Default::default()
            };
            last = cycle.evaluate(sub, 2, false);
            cycle.commit(sub, last.full_trace && !last.history_valid);
        }
        last
    };

    // Within tolerance (0.009)
    let keep_one = eval_split([0.009, 0.0, 0.0]);
    let keep_three = eval_split([0.003, 0.003, 0.003]);
    assert_eq!(keep_one.response, WeatherResponse::Keep);
    assert_eq!(keep_one.response, keep_three.response);
    assert_eq!(keep_one.trace_stride, keep_three.trace_stride);
    assert_eq!(keep_one.history_valid, keep_three.history_valid);
    assert_eq!(keep_one.bound_history, keep_three.bound_history);

    // Over tolerance, continuous (0.024)
    let bound_one = eval_split([0.024, 0.0, 0.0]);
    let bound_three = eval_split([0.008, 0.008, 0.008]);
    assert_eq!(bound_one.response, WeatherResponse::BoundHistory);
    assert_eq!(bound_one.response, bound_three.response);
    assert_eq!(bound_one.trace_stride, bound_three.trace_stride);
    assert_eq!(bound_one.history_valid, bound_three.history_valid);
    assert_eq!(bound_one.bound_history, bound_three.bound_history);

    // Over discontinuity threshold (0.30): one tick of +0.30 on the 3rd
    // submission (after 2 repeated ticks) vs 3 ticks of +0.10 each.
    let jump_one = eval_split([0.0, 0.0, 0.30]);
    let jump_three = eval_split([0.10, 0.10, 0.10]);
    assert_eq!(jump_one.response, WeatherResponse::FullTrace);
    assert_eq!(jump_one.response, jump_three.response);
    assert_eq!(jump_one.trace_stride, jump_three.trace_stride);
    assert_eq!(jump_one.history_valid, jump_three.history_valid);
    assert_eq!(jump_one.full_trace, jump_three.full_trace);
}

/// Equinox Sun direction at −45° latitude (matches `DayCycle::sample`),
/// indexed by solar hour in `[0, 24)`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "unit Sun direction narrows to f32 as in EnvironmentProducts"
)]
fn day_cycle_sun(solar_hours: f64) -> [f32; 3] {
    let hour_angle = std::f64::consts::TAU * ((solar_hours - 12.0) / 24.0);
    let (sin_h, cos_h) = hour_angle.sin_cos();
    let (sin_lat, cos_lat) = (-std::f64::consts::FRAC_PI_4).sin_cos();
    [
        (-sin_h) as f32,
        (cos_lat * cos_h) as f32,
        (sin_lat * cos_h) as f32,
    ]
}

#[test]
fn sun_cycle_keeps_stride_and_history_at_1x_noon_and_five_degrees() {
    use refresh::{RefreshCycle, WeatherResponse, WeatherSubmission};

    // Proving ground 1x day cycle: 18,000 ticks (300 s) per 24 solar hours.
    let dt = 1.0 / 60.0;
    let hours_per_tick = 24.0 / 18_000.0;
    let five_deg_hour = 12.0
        + (5.0_f64.to_radians().sin() * std::f64::consts::SQRT_2)
            .acos()
            .to_degrees()
            / 15.0;

    for (label, start_hour, expect_keep_stride_4) in
        [("noon", 12.0, true), ("five_deg", five_deg_hour, false)]
    {
        for stride in [2u32, 4u32] {
            for subs_per_tick in [1u32, 2u32] {
                let mut cycle = RefreshCycle::default();
                let mut frame = 0u32;
                for tick in 0..32u32 {
                    for sub_in_tick in 0..subs_per_tick {
                        let frac_tick =
                            f64::from(tick) + f64::from(sub_in_tick) / f64::from(subs_per_tick);
                        let sub = WeatherSubmission {
                            weather_time: f64::from(tick) * dt,
                            coverage: 0.5,
                            kind: 1.0,
                            sun_direction: day_cycle_sun(start_hour + frac_tick * hours_per_tick),
                        };
                        let d = cycle.evaluate(sub, stride, frame == 0);
                        if frame > 0 {
                            assert_eq!(
                                d.trace_stride, stride,
                                "{label} stride={stride} subs_per_tick={subs_per_tick} frame={frame} dropped stride"
                            );
                            assert!(
                                d.history_valid,
                                "{label} stride={stride} subs_per_tick={subs_per_tick} frame={frame} dropped history"
                            );
                            assert!(!d.full_trace);
                            if stride == 2 || expect_keep_stride_4 {
                                assert_eq!(
                                    d.response,
                                    WeatherResponse::Keep,
                                    "{label} stride={stride} subs_per_tick={subs_per_tick} frame={frame}"
                                );
                            }
                        }
                        cycle.commit(sub, d.full_trace && !d.history_valid);
                        frame += 1;
                    }
                }
            }
        }
    }
}

#[test]
fn sun_cycle_replays_wp51_2_four_over_tolerance_descent_submissions() {
    use refresh::{
        RefreshCycle, SUN_LOW_Y_BOUND_TOLERANCE, SUN_LOW_Y_CEILING, WeatherResponse,
        WeatherSubmission,
    };

    // Literal per-submission `(weather_time, sun_direction)` sequence recorded
    // from WP51.2's Metal WP39 descent (`descent-s2`, submission IDs 102..=108,
    // ticks 465..=492, elevation 3.88° -> 2.99°): 3 preceding cycle submissions
    // (phases 2, 3, 0) followed by 4 consecutive over-tolerance submissions
    // (phases 1, 2, 3, 0).
    #[expect(
        clippy::excessive_precision,
        reason = "literal f32 Sun directions logged from the Metal WP51.2 descent capture"
    )]
    let sequence: [(f64, [f32; 3]); 7] = [
        (7.750_000, [-0.995_421_59, 0.067_586_66, -0.067_586_66]),
        (7.833_333, [-0.995_814_38, 0.064_628_06, -0.064_628_06]),
        (7.916_667, [-0.996_163_01, 0.061_884_15, -0.061_884_15]),
        (7.966_667, [-0.996_469_62, 0.059_364_65, -0.059_364_65]),
        (7.966_667, [-0.996_587_99, 0.058_362_10, -0.058_362_10]),
        (8.116_667, [-0.997_117_16, 0.053_653_64, -0.053_653_64]),
        (8.200_000, [-0.997_273_86, 0.052_177_00, -0.052_177_00]),
    ];

    let mut cycle = RefreshCycle::default();
    let mut prev_y = sequence[0].1[1];
    for (idx, (weather_time, sun_direction)) in sequence.into_iter().enumerate() {
        let sub = WeatherSubmission {
            weather_time,
            coverage: 0.5,
            kind: 1.0,
            sun_direction,
        };
        let d = cycle.evaluate(sub, 2, idx == 0);
        if idx >= 3 {
            let step_dy = (sun_direction[1] - prev_y).abs();
            assert!(
                f64::from(sun_direction[1]) < SUN_LOW_Y_CEILING,
                "submission {idx} must be in low-Sun regime"
            );
            assert!(
                step_dy > 2.5e-4,
                "submission {idx} step_dy={step_dy} would trigger old low-Sun full trace"
            );
            assert!(
                d.cycle_sun_y_delta > SUN_LOW_Y_BOUND_TOLERANCE,
                "submission {idx} must exceed cycle low-Sun tolerance"
            );
            assert_eq!(d.response, WeatherResponse::BoundHistory);
            assert_eq!(d.trace_stride, 2);
            assert!(d.history_valid);
            assert!(d.bound_history);
            assert!(!d.full_trace);
        }
        cycle.commit(sub, d.full_trace && !d.history_valid);
        prev_y = sun_direction[1];
    }
}

#[test]
fn sun_cycle_time_of_day_jump_forces_full_trace_and_recovers_within_one_cycle() {
    use refresh::{RefreshCycle, WeatherResponse, WeatherSubmission};

    let dt = 1.0 / 60.0;
    for stride in [2u32, 4u32] {
        let mut cycle = RefreshCycle::default();
        for tick in 0..8u32 {
            let sub = WeatherSubmission {
                weather_time: f64::from(tick) * dt,
                coverage: 0.5,
                kind: 1.0,
                sun_direction: day_cycle_sun(12.0),
            };
            let d = cycle.evaluate(sub, stride, tick == 0);
            cycle.commit(sub, d.full_trace && !d.history_valid);
        }

        // Jump from noon (12.0) to sunset (17.8).
        let jump = WeatherSubmission {
            weather_time: 8.0 * dt,
            coverage: 0.5,
            kind: 1.0,
            sun_direction: day_cycle_sun(17.8),
        };
        let d_jump = cycle.evaluate(jump, stride, false);
        assert_eq!(d_jump.response, WeatherResponse::FullTrace);
        assert_eq!(d_jump.trace_stride, 1);
        assert!(d_jump.full_trace);
        assert!(!d_jump.history_valid);
        cycle.commit(jump, d_jump.full_trace && !d_jump.history_valid);

        // Next submission restores the selected stride with history valid.
        let next = WeatherSubmission {
            weather_time: 9.0 * dt,
            coverage: 0.5,
            kind: 1.0,
            sun_direction: day_cycle_sun(17.8),
        };
        let d_next = cycle.evaluate(next, stride, false);
        assert_eq!(d_next.retained_submissions, 1);
        assert_eq!(d_next.response, WeatherResponse::Keep);
        assert_eq!(d_next.trace_stride, stride);
        assert!(d_next.history_valid);
        assert!(!d_next.full_trace);
    }
}

#[test]
fn sun_cycle_equal_cycle_change_over_different_frame_counts_decides_alike() {
    use refresh::{RefreshCycle, WeatherResponse, WeatherSubmission};

    let dt = 1.0 / 60.0;
    // Compare splitting a total solar-hour delta across 1 advancing tick
    // (+ 2 repeated ticks) vs 3 advancing ticks in a stride-2 cycle at low Sun.
    let eval_split = |base_hour: f64, deltas: [f64; 3]| {
        let mut cycle = RefreshCycle::default();
        let mut hour = base_hour;
        let base = WeatherSubmission {
            weather_time: 0.0,
            coverage: 0.5,
            kind: 1.0,
            sun_direction: day_cycle_sun(hour),
        };
        let d0 = cycle.evaluate(base, 2, true);
        cycle.commit(base, d0.full_trace && !d0.history_valid);

        let mut last = d0;
        for (step, delta) in (1u32..=3).zip(deltas) {
            hour += delta;
            let sub = WeatherSubmission {
                weather_time: f64::from(step) * dt,
                coverage: 0.5,
                kind: 1.0,
                sun_direction: day_cycle_sun(hour),
            };
            last = cycle.evaluate(sub, 2, false);
            cycle.commit(sub, last.full_trace && !last.history_valid);
        }
        last
    };

    // Within low-Sun tolerance (~0.00055 Δy): Keep
    let keep_one = eval_split(17.5, [0.003, 0.0, 0.0]);
    let keep_three = eval_split(17.5, [0.001, 0.001, 0.001]);
    assert_eq!(keep_one.response, WeatherResponse::Keep);
    assert_eq!(keep_one.response, keep_three.response);
    assert_eq!(keep_one.trace_stride, keep_three.trace_stride);
    assert_eq!(keep_one.history_valid, keep_three.history_valid);
    assert_eq!(keep_one.bound_history, keep_three.bound_history);

    // Over low-Sun tolerance, continuous (~0.0033 Δy): BoundHistory
    let bound_one = eval_split(17.5, [0.018, 0.0, 0.0]);
    let bound_three = eval_split(17.5, [0.006, 0.006, 0.006]);
    assert_eq!(bound_one.response, WeatherResponse::BoundHistory);
    assert_eq!(bound_one.response, bound_three.response);
    assert_eq!(bound_one.trace_stride, bound_three.trace_stride);
    assert_eq!(bound_one.history_valid, bound_three.history_valid);
    assert_eq!(bound_one.bound_history, bound_three.bound_history);

    // Discontinuity (~0.118 rad > 0.08 rad): FullTrace
    let jump_one = eval_split(17.5, [0.0, 0.0, 0.45]);
    let jump_three = eval_split(17.5, [0.15, 0.15, 0.15]);
    assert_eq!(jump_one.response, WeatherResponse::FullTrace);
    assert_eq!(jump_one.response, jump_three.response);
    assert_eq!(jump_one.trace_stride, jump_three.trace_stride);
    assert_eq!(jump_one.history_valid, jump_three.history_valid);
    assert_eq!(jump_one.full_trace, jump_three.full_trace);
}

#[test]
fn sun_cycle_rate_within_stride_two_exceeds_at_stride_four() {
    use refresh::{RefreshCycle, SUN_LOW_Y_BOUND_TOLERANCE, WeatherResponse, WeatherSubmission};

    let dt = 1.0 / 60.0;
    // 1x proving-ground DayCycle at 5 degrees (60 sub/s):
    // 3 ticks (stride 2) -> Δy ≈ 0.000735 <= 0.0015 (Keep)
    // 15 ticks (stride 4) -> Δy ≈ 0.00367 > 0.0015 (BoundHistory)
    let hours_per_tick = 24.0 / 18_000.0;
    let five_deg_hour = 12.0
        + (5.0_f64.to_radians().sin() * std::f64::consts::SQRT_2)
            .acos()
            .to_degrees()
            / 15.0;

    let run = |stride: u32| {
        let mut cycle = RefreshCycle::default();
        let mut last = None;
        for tick in 0..=20u32 {
            let sub = WeatherSubmission {
                weather_time: f64::from(tick) * dt,
                coverage: 0.5,
                kind: 1.0,
                sun_direction: day_cycle_sun(five_deg_hour + f64::from(tick) * hours_per_tick),
            };
            let d = cycle.evaluate(sub, stride, tick == 0);
            cycle.commit(sub, d.full_trace && !d.history_valid);
            last = Some(d);
        }
        last.unwrap()
    };

    let d2 = run(2);
    assert!(d2.cycle_sun_y_delta <= SUN_LOW_Y_BOUND_TOLERANCE);
    assert_eq!(d2.response, WeatherResponse::Keep);
    assert_eq!(d2.trace_stride, 2);
    assert!(d2.history_valid);
    assert!(!d2.bound_history);

    let d4 = run(4);
    assert!(d4.cycle_sun_y_delta > SUN_LOW_Y_BOUND_TOLERANCE);
    assert_eq!(d4.response, WeatherResponse::BoundHistory);
    assert_eq!(d4.trace_stride, 4);
    assert!(d4.history_valid);
    assert!(d4.bound_history);
}

#[test]
fn sparse_view_admission_uses_layer_pixels() {
    let projection =
        glam::camera::rh::proj::directx::perspective_infinite_reverse(1.0, 16.0 / 9.0, 0.1);
    let extent = [960, 540];
    let moved = |view: Mat4, camera: Vec3| {
        view_crosses_refresh_block((projection * view).inverse(), projection, camera, extent, 2)
    };
    assert!(!moved(Mat4::IDENTITY, Vec3::ZERO));
    assert!(!moved(Mat4::from_rotation_y(0.0001), Vec3::ZERO));
    assert!(moved(Mat4::from_rotation_y(0.03), Vec3::ZERO));
    assert!(!moved(Mat4::from_translation(-Vec3::X), Vec3::X));
}

#[test]
fn shader_record_matches_rust_offsets() {
    thrum_test_support::records::named(
        "cloud layer parameters",
        include_str!("params.wgsl"),
        &[thrum_test_support::record!(
            Uniform as "CloudParams",
            weather,
            physical,
            erosion,
            scattering,
            drift,
            heights,
            light_samples,
            sun_angular_radius,
            render_extent,
            temporal,
            noise,
            bank_noise,
            density_profile,
            per_pixel_stops,
            ground_stops,
            active_extent,
            sample_cap,
            field_overlay,
            inverse_raster,
            previous_raster,
            volume,
            puff_noise,
            previous_camera,
            look
        )],
    );
}

#[test]
fn each_cloud_program_is_valid_and_has_one_entry_point() {
    use wgpu::naga;
    const ENV_STUB: &str = r"
const PI: f32 = 3.14159265;
struct AtmosphereStub {
    camera_altitude: vec4<f32>,
    sun_lux: vec4<f32>,
}
struct EnvironmentAerial {
    transmission: vec3<f32>,
    scatter: vec3<f32>,
}
struct DirectionalStub { direction_to_light: vec4<f32>, irradiance: vec4<f32> }
struct EnvironmentStub { horizontal_irradiance: vec4<f32>, sky_diffuse: array<vec4<f32>, 9> }
@group(0) @binding(0) var<uniform> atmosphere: AtmosphereStub;
@group(0) @binding(3) var<uniform> environment_light: EnvironmentStub;
@group(0) @binding(11) var<uniform> environment_directional: DirectionalStub;
fn seen_brightness(air: AtmosphereStub, sky: vec3<f32>) -> f32 { return 1.0; }
fn environment_storage_scale() -> f32 { return 1.0; }
fn environment_sky_radiance(dir: vec3<f32>) -> vec3<f32> { return vec3(0.0); }
fn environment_aerial(world: vec3<f32>, uv: vec2<f32>) -> EnvironmentAerial {
    return EnvironmentAerial(vec3(1.0), vec3(0.0));
}
fn environment_aerial_to_cloud(world: vec3<f32>, uv: vec2<f32>, under: f32) -> EnvironmentAerial {
    return environment_aerial(world, uv);
}
fn sun_irradiance(world: vec3<f32>) -> vec3<f32> { return vec3(1.0); }
";
    let shader =
        |stops, shapes, use_textures, cached: bool, [local_volumes, has_coarse]: [bool; 2]| {
            programs::Shader {
                environment: ENV_STUB.into(),
                shapes,
                stops,
                use_textures,
                light_requests: cached.then_some(4),
                local_volumes,
                has_coarse,
                deck_light: if cached {
                    DeckLight::Shared
                } else {
                    DeckLight::Own
                },
            }
        };
    for (shader, choices, expected) in [
        (
            shader(Stops::Centre, true, true, false, [true, false]),
            false,
            &["trace"][..],
        ),
        (
            shader(Stops::Centre, false, false, false, [false, false]),
            false,
            &["trace"],
        ),
        (
            shader(Stops::SparseGround, false, false, false, [false, false]),
            false,
            &["trace_sky", "trace_surface"],
        ),
        (
            shader(Stops::SparseGround, true, true, false, [true, true]),
            false,
            &["trace_sky", "trace_surface"],
        ),
        (
            shader(Stops::SparseSky, false, false, false, [true, false]),
            false,
            &["trace_sky", "trace_surface"],
        ),
        (
            shader(Stops::SparseSky, false, true, true, [true, true]),
            false,
            &["trace_sky", "trace_surface", "fill_light_cache"],
        ),
        (
            shader(Stops::SparseSky, false, false, true, [true, true]),
            true,
            &["trace_sky", "trace_surface", "fill_light_cache"],
        ),
    ] {
        let sources = shader.sources(choices);
        let entries: Vec<_> = sources.iter().map(|(_, entry, _)| *entry).collect();
        assert_eq!(entries, expected);
        for (_, entry, source) in sources {
            let module = naga::front::wgsl::parse_str(&source).expect("parse cloud WGSL");
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::all(),
            )
            .validate(&module)
            .expect("validate cloud WGSL");
            // One program holds one entry point, so no pass compiles another's.
            let made: Vec<_> = module.entry_points.iter().map(|it| &it.name).collect();
            assert_eq!(made, [entry]);
        }
    }
}

#[test]
fn only_a_sky_of_banks_closes_far_off() {
    let sky = |deck| Type {
        base: 1600.0,
        depth: [700.0, 1900.0],
        liquid_water: 0.000_33,
        droplet_radius: 0.000_011,
        deck,
        profile: [0.45, 0.33],
    };
    assert_eq!(
        far_banks(sky(0.0), 1.0),
        0.0,
        "heaps keep blue sky between them"
    );
    assert_eq!(
        far_banks(sky(0.82), 0.3),
        0.0,
        "a few banks leave the horizon open"
    );
    assert_eq!(far_banks(sky(0.82), 0.9), 1.0, "broken banks close it");
    let closing = [0.6, 0.65, 0.7].map(|deck| far_banks(sky(deck), 1.0));
    assert!(closing.is_sorted() && closing[0] > 0.0 && closing[2] < 1.0);
}

#[test]
fn a_light_cache_that_does_not_fit_says_what_it_needs() {
    use super::light_cache::{LightCache, LightRecord, NoLightCache};

    let Some(gpu) = thrum_test_support::open(
        "cloud light cache size",
        None,
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let device = thrum_render::runtime::DeviceSite::untracked(gpu.device.clone());
    let record = |slots, ground| {
        let cache = LightCache::new(&device, &gpu.queue, &[], slots, ground);
        let mut record = LightRecord::default();
        cache.record_into(&mut record);
        assert_eq!(cache.applies(), slots.is_some());
        assert_eq!(cache.enabled(), slots.is_some() && record.without.is_none());
        record
    };
    assert_eq!(record(None, false).without, None);
    assert_eq!(record(Some(64), false).without, None);
    assert_eq!(record(Some(64), true).without, Some(NoLightCache::Ground));
    // Every slot holds a brick of 5 by 5 by 5 nodes of three words.
    let slots = u32::try_from(device.limits().max_storage_buffer_binding_size / 1500).unwrap() + 1;
    let large = record(Some(slots), false);
    let Some(NoLightCache::TooLarge { bytes }) = large.without else {
        panic!("a cache over the limit is refused: {large:?}");
    };
    assert!(bytes > large.binding_limit);
    assert!(large.bytes < 1024, "and holds no memory: {}", large.bytes);
}
