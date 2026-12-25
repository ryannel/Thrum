use super::Uniform;
use super::schedule::{PlacedInput, ScheduleInput, SunSchedule, batch_sun_rows, placed_strip_rows};
use crate::{SunLevel, SunProfile, weather_volume::key_shader};
use std::time::Duration;
use thrum_cloud_model::{Parameters, State};
use thrum_render::contribution::EffectTime;

#[test]
fn batched_rows_respect_age_across_uneven_submissions_and_a_shorter_bound() {
    let stamp = |tick| crate::RowStamp {
        tick,
        time: f64::from(u32::try_from(tick).expect("short test")) / 60.0,
        parameters: Parameters {
            coverage: 0.5,
            kind: 1.0,
            wind: [0.0; 2],
            time_scale: 1.0,
            tower: None,
        },
        procedural_share: 1.0,
    };
    let mut rows = [stamp(0); 96];
    let mut row_placed = [0_u64; 96];
    let mut batches = 0;
    for tick in (1..96).filter(|tick| tick % 7 != 0 && tick % 11 != 0) {
        let next = stamp(tick);
        let age = if tick < 40 { 16.0 / 60.0 } else { 6.0 / 60.0 };
        let (_, count) = batch_sun_rows(&mut rows, &mut row_placed, next, 0, age);
        batches += u32::from(count > 0);
        assert!(rows.iter().all(|row| next.time - row.time < age));
    }
    assert!((1..65).contains(&batches));
}

fn schedule_profile() -> SunProfile {
    SunProfile {
        size: 32,
        levels: [
            SunLevel {
                texel: 10.0,
                slices: 32,
                maximum_age: 0.5,
            },
            SunLevel {
                texel: 30.0,
                slices: 32,
                maximum_age: 1.0,
            },
            SunLevel {
                texel: 80.0,
                slices: 32,
                maximum_age: 2.0,
            },
        ],
        ground_size: 32,
        lowest_elevation: 2.0_f64.to_radians(),
        border_fraction: 0.1,
    }
}

fn schedule_time(tick: u64, capture: bool) -> EffectTime {
    EffectTime {
        epoch: 1,
        timeline: 1,
        tick,
        tick_duration: Duration::from_secs_f64(1.0 / 60.0),
        alpha: 1.0,
        display_phase: 1.0,
        capture,
    }
}

fn schedule_state() -> State {
    State::new(
        Parameters {
            coverage: 0.4,
            kind: 1.0,
            wind: [0.0; 2],
            time_scale: 1.0,
            tower: None,
        },
        0.5,
        16,
    )
    .expect("schedule weather state")
}

#[test]
fn placed_rows_never_refill_at_120fps_on_60hz_ticks() {
    let profile = schedule_profile();
    let tick_dt = 1.0 / 60.0;
    let one_tick_strip: [u32; 3] = std::array::from_fn(|i| {
        placed_strip_rows(tick_dt, profile.levels[i].maximum_age, profile.size)
    });
    for (local_volumes, elevation_deg) in [(false, 20.0_f32), (true, 60.0_f32)] {
        let mut schedule = SunSchedule::new(profile.clone());
        let mut state = schedule_state();
        let elev = elevation_deg.to_radians();
        let sun = [elev.cos(), elev.sin(), 0.0];
        let seed_runs = schedule
            .plan(ScheduleInput {
                time: schedule_time(state.tick(), false),
                state: &state,
                camera: [0.0, 0.0],
                sun,
                cut: false,
                deck: 0.0,
                local_volumes,
                placed: Some(PlacedInput {
                    lease_changed: false,
                    map_dirty: false,
                }),
            })
            .expect("seed plan");
        assert!(seed_runs);
        assert_eq!(schedule.ranges(), [(0, profile.size); 3]);
        schedule.submitted();

        let mut last_tick = state.tick();
        // Two seconds at 120 frames/s over 60 Hz ticks (240 frames, 120 ticks).
        for frame in 0..240_u32 {
            let repeated = frame % 2 == 0;
            if !repeated {
                let next_tick = state.tick() + 1;
                state
                    .step(next_tick, tick_dt)
                    .expect("advance weather tick");
            }
            let tick = state.tick();
            assert_eq!(tick == last_tick, repeated);
            schedule
                .plan(ScheduleInput {
                    time: schedule_time(tick, false),
                    state: &state,
                    camera: [0.0, 0.0],
                    sun,
                    cut: false,
                    deck: 0.0,
                    local_volumes,
                    placed: Some(PlacedInput {
                        lease_changed: false,
                        map_dirty: true,
                    }),
                })
                .expect("frame plan");
            let ranges = schedule.ranges();
            for (level, &(_, count)) in ranges.iter().enumerate() {
                assert!(
                    count < profile.size,
                    "level {level} refilled on frame {frame} (local_volumes={local_volumes})"
                );
                if repeated {
                    assert!(
                        count <= one_tick_strip[level],
                        "repeated tick wrote {count} > {} rows on level {level}",
                        one_tick_strip[level]
                    );
                }
            }
            schedule.submitted();
            for (level, sun_level) in profile.levels.iter().enumerate() {
                let max_age = sun_level.maximum_age;
                for row in &schedule.row_stamps()[level] {
                    assert!(
                        state.time() - row.time <= max_age + 1e-9,
                        "level {level} exceeded max age {max_age} on frame {frame}"
                    );
                }
            }
            last_tick = tick;
        }
    }
}

#[test]
fn placed_rows_drain_in_one_strip_turn_while_paused_and_stop() {
    let profile = schedule_profile();
    let tick_dt = 1.0 / 60.0;
    let one_tick_strip: [u32; 3] = std::array::from_fn(|i| {
        placed_strip_rows(tick_dt, profile.levels[i].maximum_age, profile.size)
    });
    let full_turn: [u32; 3] = std::array::from_fn(|i| profile.size.div_ceil(one_tick_strip[i]));
    let max_turn = *full_turn.iter().max().expect("three levels");

    let mut schedule = SunSchedule::new(profile.clone());
    let mut state = schedule_state();
    state.step(1, tick_dt).expect("initial tick");
    let elev = 20.0_f32.to_radians();
    let sun = [elev.cos(), elev.sin(), 0.0];

    // Seed on first frame.
    schedule
        .plan(ScheduleInput {
            time: schedule_time(state.tick(), false),
            state: &state,
            camera: [0.0, 0.0],
            sun,
            cut: false,
            deck: 0.0,
            local_volumes: false,
            placed: Some(PlacedInput {
                lease_changed: false,
                map_dirty: false,
            }),
        })
        .expect("seed");
    schedule.submitted();

    // Paused world with nothing changed writes nothing.
    for _ in 0..4 {
        let runs = schedule
            .plan(ScheduleInput {
                time: schedule_time(state.tick(), false),
                state: &state,
                camera: [0.0, 0.0],
                sun,
                cut: false,
                deck: 0.0,
                local_volumes: false,
                placed: Some(PlacedInput {
                    lease_changed: false,
                    map_dirty: false,
                }),
            })
            .expect("idle paused");
        assert!(!runs);
        assert_eq!(schedule.ranges(), [(0, 0); 3]);
        assert!((0..5).all(|pass| !schedule.runs(pass)));
        schedule.submitted();
    }

    // One placed-map change while paused drains over one turn of the strips, then stops.
    let mut finished_on = [None; 3];
    let mut target_revision = None;
    for step in 1..=max_turn + 4 {
        let dirty = step == 1;
        let runs = schedule
            .plan(ScheduleInput {
                time: schedule_time(state.tick(), false),
                state: &state,
                camera: [0.0, 0.0],
                sun,
                cut: false,
                deck: 0.0,
                local_volumes: false,
                placed: Some(PlacedInput {
                    lease_changed: false,
                    map_dirty: dirty,
                }),
            })
            .expect("paused drain");
        let ranges = schedule.ranges();
        for (level, &(_, count)) in ranges.iter().enumerate() {
            assert!(
                count < profile.size,
                "paused change must never refill level {level}"
            );
            assert!(
                count <= one_tick_strip[level],
                "paused strip exceeded one tick's strip on level {level}"
            );
            if finished_on[level].is_some() {
                assert_eq!(
                    count, 0,
                    "level {level} kept writing after every row was fresh"
                );
                assert!(!schedule.runs(level));
            }
        }
        if step > max_turn {
            assert!(
                !runs,
                "schedule kept running after full turn on step {step}"
            );
            assert!((0..5).all(|pass| !schedule.runs(pass)));
        }
        schedule.submitted();
        let revision = *target_revision.get_or_insert(schedule.placed_revision);
        for (level, done) in finished_on.iter_mut().enumerate() {
            let all_fresh = schedule.row_placed[level]
                .iter()
                .all(|&row_rev| row_rev >= revision);
            if all_fresh && done.is_none() {
                *done = Some(step);
            }
        }
    }
    for (level, (&done, &turn)) in finished_on.iter().zip(&full_turn).enumerate() {
        let done_at = done.expect("level must finish draining");
        assert!(
            done_at <= turn,
            "level {level} finished in {done_at} frames > full turn {turn}"
        );
    }
}

#[test]
fn placed_rows_still_refill_on_lease_sun_jump_moved_window_reset_and_capture() {
    let profile = schedule_profile();
    let tick_dt = 1.0 / 60.0;
    let mut schedule = SunSchedule::new(profile.clone());
    let mut state = schedule_state();
    state.step(1, tick_dt).expect("initial tick");
    let elev = 20.0_f32.to_radians();
    let sun = [elev.cos(), elev.sin(), 0.0];

    let run_frame = |schedule: &mut SunSchedule,
                     time: EffectTime,
                     camera: [f64; 2],
                     sun: [f32; 3],
                     lease_changed: bool,
                     placed_map_dirty: bool| {
        let runs = schedule
            .plan(ScheduleInput {
                time,
                state: &state,
                camera,
                sun,
                cut: false,
                deck: 0.0,
                local_volumes: false,
                placed: Some(PlacedInput {
                    lease_changed,
                    map_dirty: placed_map_dirty,
                }),
            })
            .expect("plan");
        let ranges = schedule.ranges();
        schedule.submitted();
        (runs, ranges)
    };

    // Initial seed.
    let (runs, ranges) = run_frame(
        &mut schedule,
        schedule_time(state.tick(), false),
        [0.0, 0.0],
        sun,
        false,
        false,
    );
    assert!(runs);
    assert_eq!(ranges, [(0, profile.size); 3]);

    // Lease change refills all three levels in its frame.
    let (runs, ranges) = run_frame(
        &mut schedule,
        schedule_time(state.tick(), false),
        [0.0, 0.0],
        sun,
        true,
        false,
    );
    assert!(runs);
    assert_eq!(ranges, [(0, profile.size); 3]);

    // Sun jump over the bound refills all three levels in its frame.
    let jumped_elev = 25.0_f32.to_radians();
    let jumped_sun = [jumped_elev.cos(), jumped_elev.sin(), 0.0];
    let (runs, ranges) = run_frame(
        &mut schedule,
        schedule_time(state.tick(), false),
        [0.0, 0.0],
        jumped_sun,
        false,
        false,
    );
    assert!(runs);
    assert_eq!(ranges, [(0, profile.size); 3]);

    // Moved window refills the shifted level in its frame.
    let (runs, ranges) = run_frame(
        &mut schedule,
        schedule_time(state.tick(), false),
        [0.0, 180.0],
        jumped_sun,
        false,
        false,
    );
    assert!(runs);
    assert_eq!(ranges[0], (0, profile.size));
    assert_eq!(ranges[1], (0, 0));
    assert_eq!(ranges[2], (0, 0));

    // Reset (invalidate) refills all three levels in its frame.
    schedule.invalidate();
    let (runs, ranges) = run_frame(
        &mut schedule,
        schedule_time(state.tick(), false),
        [0.0, 180.0],
        jumped_sun,
        false,
        false,
    );
    assert!(runs);
    assert_eq!(ranges, [(0, profile.size); 3]);

    // Capture frame with a changed placed map still refills so read-only captures show current forms.
    let (runs, ranges) = run_frame(
        &mut schedule,
        schedule_time(state.tick(), true),
        [0.0, 180.0],
        jumped_sun,
        false,
        true,
    );
    assert!(runs);
    assert_eq!(ranges, [(0, profile.size); 3]);
}

#[test]
fn the_ground_goes_evenly_from_step_to_step_of_a_turning_sky() {
    for sun_moves in [false, true] {
        ground_goes_evenly(sun_moves);
    }
}

fn ground_goes_evenly(sun_moves: bool) {
    let mut schedule = SunSchedule::new(schedule_profile());
    let mut light: f32 = 1.0;
    let mut darkest_step: f32 = 0.0;
    // Coverage moves on by 1/512 every 14 ticks, and the ground takes a tenth less light each time.
    for tick in 0_u16..140 {
        let steps = tick / 14;
        let state = State::at(
            u64::from(tick),
            Parameters {
                coverage: 0.4 + f64::from(steps) / 512.0,
                kind: 1.0,
                wind: [0.0; 2],
                time_scale: 1.0,
                tower: None,
            },
            [0.0; 2],
            [0.0; 2],
            f64::from(tick) / 60.0,
        )
        .expect("a state");
        let time = schedule_time(u64::from(tick), false);
        let input = ScheduleInput {
            time,
            state: &state,
            camera: [0.0; 2],
            // A tenth of a degree in a tick is a day of a minute, and refills every row.
            sun: if sun_moves {
                let height = 1.0 - f32::from(tick) * 0.001_7;
                [height.cos(), height.sin(), 0.0]
            } else {
                [0.0, 1.0, 0.0]
            },
            cut: false,
            deck: 1.0,
            local_volumes: false,
            placed: None,
        };
        schedule.plan(input).expect("a plan");
        assert!(schedule.runs(3), "tick {tick}");
        let target = 1.0 - 0.1 * f32::from(steps);
        let before = light;
        light += (target - light) * schedule.ground_share();
        darkest_step = darkest_step.max(before - light);
        // The first step has none before it to tell how long it lasts, and ends within the second.
        if tick % 14 == 13 && steps != 1 {
            assert!((light - target).abs() < 0.001, "tick {tick}: {light}");
        }
        schedule.submitted();
    }
    // Fourteen even parts of a tenth, and not the tenth at once.
    assert!(darkest_step < 0.008, "{darkest_step}");
}

#[test]
fn sun_shader_and_uniform_layout_validate() {
    let plain = format!("{}\n{}", super::SHADER, include_str!("without_placed.wgsl"));
    let shaped = super::shaped_shader();
    validate_uniform_layout(super::COMPOSE_SHADER);
    for use_textures in [false, true] {
        let prefix = format!(
            "{}\n{}\n",
            crate::weather_volume::read_bindings(0, 11, 12, 14, use_textures),
            crate::weather_volume::read_impl(use_textures),
        );
        for local_volumes in [false, true] {
            for has_coarse in [false, true] {
                if has_coarse && !local_volumes {
                    continue;
                }
                for source in [
                    plain.as_str(),
                    shaped.as_str(),
                    super::GROUND_REFERENCE_SHADER,
                ] {
                    validate_uniform_layout(&key_shader(
                        format!("{prefix}{source}"),
                        local_volumes,
                        has_coarse,
                    ));
                }
            }
        }
    }
}

fn validate_uniform_layout(source: &str) {
    use wgpu::naga;
    let module = naga::front::wgsl::parse_str(source).expect("Sun path WGSL");
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .expect("valid Sun compute entries");
    thrum_test_support::records::named(
        "Sun path shader",
        source,
        &[thrum_test_support::record!(
            Uniform as "Params",
            weather,
            origin,
            direction,
            physical,
            erosion,
            bank_noise,
            rows,
            volume,
            puff_noise
        )],
    );
}
