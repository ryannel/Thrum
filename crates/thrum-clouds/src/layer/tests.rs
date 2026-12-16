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
        };
        let d = cycle.evaluate(sub, 2, tick == 0);
        cycle.commit(sub, d.full_trace && !d.history_valid);
    }

    // One-tick jump from clear (0.0, 1.0) to overcast (1.0, 0.0).
    let jump = WeatherSubmission {
        weather_time: 6.0 * dt,
        coverage: 1.0,
        kind: 0.0,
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
            sparse_stops,
            active_extent,
            sample_cap,
            field_overlay,
            inverse_raster,
            previous_raster,
            volume,
            puff_noise,
            previous_camera
        )],
    );
}

#[test]
fn trace_shader_variants_validate_and_omit_dead_entry_points() {
    use wgpu::naga;
    const ENV_STUB: &str = r"
const PI: f32 = 3.14159265;
struct AtmosphereStub {
    camera_altitude: vec4<f32>,
    sun_lux: vec4<f32>,
}
struct AerialStub {
    transmission: vec3<f32>,
    scatter: vec3<f32>,
}
@group(0) @binding(0) var<uniform> atmosphere: AtmosphereStub;
fn environment_storage_scale() -> f32 { return 1.0; }
fn environment_sky_radiance(dir: vec3<f32>) -> vec3<f32> { return vec3(0.0); }
fn environment_aerial(world: vec3<f32>, uv: vec2<f32>) -> AerialStub {
    return AerialStub(vec3(1.0), vec3(0.0));
}
fn sun_irradiance(world: vec3<f32>) -> vec3<f32> { return vec3(1.0); }
";
    let cases = [
        // Centre + shapes + plumes + no coarse + no light cache + no sparse trace
        (Stops::Centre, true, true, false, false, true, false),
        // SparseSky + stride 1 + plumes + no coarse + no light cache + no sparse trace
        (Stops::SparseSky, false, true, false, false, true, false),
        // SparseSky + stride 1 + plumes + coarse + light cache + no sparse trace
        (Stops::SparseSky, false, true, true, false, true, true),
        // SparseSky + stride > 1 + plumes + coarse + light cache + sparse trace
        (Stops::SparseSky, false, true, true, true, true, true),
        // SparseSky + stride > 1 + portable buffers + no coarse + no light cache + sparse trace
        (Stops::SparseSky, false, false, false, true, true, false),
        // PerPixel + plumes + coarse + no light cache + no sparse trace
        (Stops::PerPixel, false, true, false, false, true, true),
        // Centre + puffs (local_volumes = false)
        (Stops::Centre, false, false, false, false, false, false),
    ];
    for (
        stops,
        shapes,
        use_textures,
        light_cache_enabled,
        compile_sparse_trace,
        local_volumes,
        has_coarse,
    ) in cases
    {
        let source = crate::weather_volume::key_shader(
            prepare::trace_shader_source(
                ENV_STUB,
                shapes,
                stops,
                use_textures,
                light_cache_enabled,
                4,
                compile_sparse_trace,
            ),
            local_volumes,
            has_coarse,
        );
        let module = naga::front::wgsl::parse_str(&source).expect("parse trace WGSL");
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .expect("validate trace WGSL");
        let entries: Vec<&str> = module
            .entry_points
            .iter()
            .map(|ep| ep.name.as_str())
            .collect();
        assert!(entries.contains(&"trace"), "trace always present");
        assert!(
            !entries.contains(&"fill_light_cache"),
            "fill_light_cache compiles in its own module outside trace"
        );
        assert_eq!(
            entries.contains(&"trace_sky"),
            compile_sparse_trace,
            "trace_sky matches compile_sparse_trace"
        );
        assert_eq!(
            entries.contains(&"trace_surface"),
            compile_sparse_trace,
            "trace_surface matches compile_sparse_trace"
        );
    }
    for use_textures in [false, true] {
        let source = crate::weather_volume::key_shader(
            prepare::fill_light_shader_source(ENV_STUB, use_textures, 4),
            true,
            true,
        );
        let module = naga::front::wgsl::parse_str(&source).expect("parse fill_light WGSL");
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .expect("validate fill_light WGSL");
        let entries: Vec<&str> = module
            .entry_points
            .iter()
            .map(|ep| ep.name.as_str())
            .collect();
        assert_eq!(entries, vec!["fill_light_cache"]);
    }
}
