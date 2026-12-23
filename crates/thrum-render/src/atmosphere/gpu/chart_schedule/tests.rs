use super::*;

fn sun(degrees: f32) -> Inputs {
    let (y, x) = degrees.to_radians().sin_cos();
    Inputs {
        ground: crate::atmosphere::PLANET_GROUND,
        direction: [x, y, 0.0],
        altitude: 50.0,
        illuminance: 100.0,
        colour: [1.0; 3],
        profile: 0,
        aerosol: crate::atmosphere::Aerosol::default(),
        night: false,
    }
}

fn daylight(step: f32) -> Inputs {
    sun(30.0 + step * Tuning::default().sun.to_degrees() * 0.1)
}

fn submit(
    schedule: &mut ChartSchedule,
    inputs: Inputs,
    cadence: u32,
    camera_cut: bool,
    overlay: bool,
) -> ChartSubmission {
    let frame = schedule.plan(inputs, cadence, camera_cut, overlay, overlay);
    schedule.submitted(&frame);
    frame
}

#[test]
fn cadence_one_uses_chart_keys_and_actual_overlay_writes() {
    let mut schedule = ChartSchedule::default();
    let submit = |schedule: &mut ChartSchedule, input, cut, present, written| {
        let frame = schedule.plan(input, 1, cut, present, written);
        schedule.submitted(&frame);
        frame.writes
    };
    let mut light = sun(30.0);
    assert_eq!(submit(&mut schedule, light, false, false, false), ALL);
    light = sun(30.5);
    assert_eq!(submit(&mut schedule, light, false, false, false), ALL);
    light.altitude = 51.0;
    assert_eq!(submit(&mut schedule, light, false, false, false), ALL);
    for present in [false, true] {
        if present {
            assert_eq!(submit(&mut schedule, light, false, true, true), ALL ^ 1);
        }
        light.illuminance *= 0.5;
        assert_eq!(submit(&mut schedule, light, false, present, false), 2);
        light.colour[1] *= 0.5;
        assert_eq!(submit(&mut schedule, light, false, present, false), 2);
        assert_eq!(submit(&mut schedule, light, false, present, false), 0);
        assert_eq!(submit(&mut schedule, light, true, present, false), 0);
    }

    // A directly uploaded overlay has no graph notification. Every frame is
    // treated as a possible write by the caller, even after uploads stop.
    for dim in [false, true] {
        if dim {
            light.illuminance *= 0.5;
        }
        assert_eq!(submit(&mut schedule, light, false, true, true), ALL ^ 1);
    }
}

#[test]
fn governor_entry_recovers_reflections_with_stale_cloud_light() {
    let old = sun(30.0);
    let mut dim = old;
    dim.illuminance *= 0.5;
    let mut tinted = old;
    tinted.colour[1] *= 0.5;
    let mut close = old;
    close.illuminance *= 0.995;

    for cadence in [4, 6, 8] {
        for (overlay, edited, recovery) in [
            (true, dim, true),
            (true, tinted, true),
            (true, close, false),
            (true, old, false),
            (false, dim, false),
        ] {
            let mut schedule = ChartSchedule::default();
            submit(&mut schedule, old, 1, false, overlay);
            let edit = schedule.plan(edited, 1, false, overlay, false);
            schedule.submitted(&edit);
            let hold = schedule.plan(edited, 1, false, overlay, false);
            schedule.submitted(&hold);
            assert_eq!(schedule.sources[STAGES - 1].unwrap().inputs, old);

            let entry = schedule.plan(edited, cadence, false, overlay, false);
            assert_eq!(
                entry.whole_update,
                recovery.then_some(WholeUpdate::Recovery)
            );
            schedule.submitted(&entry);
            if recovery {
                assert_eq!(entry.writes, ALL);
                assert!(entry.is_live_snapshot());
                assert!(
                    schedule
                        .sources
                        .iter()
                        .all(|source| source.unwrap().inputs == edited)
                );
                assert_eq!(
                    schedule.plan(edited, cadence, false, overlay, false).writes,
                    0
                );
            }
        }
    }
}

#[test]
fn spread_submissions_latch_inputs_retry_and_drain() {
    let phase_edit = crate::synthetic::SyntheticView::default().with_phase_history_reset();
    assert!(phase_edit.history_reset());
    assert!(!phase_edit.camera_cut());
    let cut_with_edit = phase_edit
        .with_history_reset(true)
        .with_phase_history_reset();
    assert!(cut_with_edit.camera_cut());
    for cadence in [4, 6, 8] {
        let mut schedule = ChartSchedule::default();
        submit(&mut schedule, sun(30.0), cadence, false, false);
        let mut light = sun(30.0);
        let mut next_stage = 0;
        for step in 1..=cadence {
            light = daylight(step as f32);
            let abandoned = schedule.plan(light, cadence, false, false, false);
            let submitted = submit(
                &mut schedule,
                light,
                cadence,
                phase_edit.camera_cut(),
                false,
            );
            assert_eq!(abandoned.writes, submitted.writes);
            assert_eq!(submitted.whole_update, None);
            assert_eq!(submitted.written.submission, 1);
            assert!(submitted.writes.count_ones() <= 9_u32.div_ceil(cadence));
            for (index, source) in schedule.sources.iter().enumerate() {
                if submitted.writes & (1 << index) != 0 {
                    assert_eq!(index, next_stage);
                    let source = source.unwrap();
                    assert_eq!(source.submission, 1);
                    assert_eq!(source.inputs, daylight(1.0));
                    next_stage += 1;
                }
            }
        }
        assert_eq!(next_stage, STAGES);
        for _ in 0..cadence {
            submit(&mut schedule, light, cadence, false, false);
        }
        assert_eq!(
            submit(&mut schedule, light, cadence, false, false).writes,
            0
        );
        assert!(schedule.refresh.is_none());
        assert!(
            schedule
                .sources
                .iter()
                .all(|source| source.unwrap().inputs == light)
        );
    }
}

#[test]
fn late_overlay_write_reaches_each_product_and_drains() {
    let mut schedule = ChartSchedule::default();
    let light = sun(30.0);
    submit(&mut schedule, light, 4, false, false);
    let frame = submit(&mut schedule, light, 4, false, true);
    assert_eq!(frame.writes, 0b110);
    for position in 1..8 {
        submit(&mut schedule, light, 4, false, position == 1);
    }
    assert_eq!(submit(&mut schedule, light, 4, false, false).writes, 0);
    assert_eq!(schedule.sources[0].unwrap().overlay_revision, 0);
    for source in &schedule.sources[1..] {
        assert_eq!(source.unwrap().overlay_revision, 2);
    }
}

#[test]
fn discontinuities_publish_the_current_snapshot() {
    let control = sun(30.0);
    for (inputs, cut, reason) in [
        (control, true, WholeUpdate::CameraCut),
        (
            Inputs {
                profile: 1,
                ..control
            },
            false,
            WholeUpdate::AirChange,
        ),
        (
            Inputs {
                night: true,
                ..control
            },
            false,
            WholeUpdate::AirChange,
        ),
        (
            Inputs {
                aerosol: crate::atmosphere::Aerosol::new(control.aerosol.extinction_550_per_m, 1.0)
                    .unwrap(),
                ..control
            },
            false,
            WholeUpdate::AirChange,
        ),
        (sun(32.1), false, WholeUpdate::SunJump),
    ] {
        let mut schedule = ChartSchedule::default();
        let first = submit(&mut schedule, control, 8, false, false);
        assert_eq!(first.writes, ALL);
        assert_eq!(first.whole_update, Some(WholeUpdate::Initialization));
        let frame = submit(&mut schedule, inputs, 8, cut, false);
        assert_eq!(frame.writes, ALL);
        assert_eq!(frame.whole_update, Some(reason));
        assert!(
            schedule
                .sources
                .iter()
                .all(|source| source.unwrap().submission == 1)
        );
    }
    // A new prepared generation owns a fresh schedule.
    assert_eq!(
        submit(&mut ChartSchedule::default(), control, 8, false, false).writes,
        ALL
    );
}

#[test]
fn lengthening_finishes_the_active_refresh() {
    let mut schedule = ChartSchedule::default();
    submit(&mut schedule, sun(30.0), 4, false, false);
    for step in 1..=4 {
        let frame = submit(
            &mut schedule,
            daylight(step as f32),
            if step < 2 { 4 } else { 8 },
            false,
            false,
        );
        assert_eq!(frame.written.submission, 1);
    }
    let frame = submit(&mut schedule, daylight(5.0), 8, false, false);
    assert_eq!(frame.written.submission, 5);
    assert_eq!(schedule.refresh.unwrap().spread, 8);
}

#[test]
fn recovery_satisfies_the_new_age_bound_from_its_first_submission() {
    for (old, new, moving) in [(6, 4, 6), (8, 6, 3)] {
        let mut schedule = ChartSchedule::default();
        submit(&mut schedule, sun(30.0), old, false, false);
        for step in 1..=moving {
            submit(&mut schedule, daylight(step as f32), old, false, false);
        }
        for offset in 0..2 * new {
            let step = moving + 1 + offset;
            let frame = submit(
                &mut schedule,
                daylight(step as f32),
                u32::try_from(new).unwrap(),
                false,
                false,
            );
            if offset == 0 {
                assert_eq!(frame.writes, ALL);
                assert_eq!(frame.whole_update, Some(WholeUpdate::Recovery));
            } else {
                assert_eq!(frame.whole_update, None);
            }
            for (index, source) in schedule.sources.iter().enumerate() {
                let age = step - source.unwrap().submission;
                let bound = if index == 0 { new - 1 } else { 2 * new - 2 };
                assert!(
                    age <= bound,
                    "stage {index}, age {age}, bound {bound}, frame {step}"
                );
            }
        }
    }
}

fn assert_source_bound(schedule: &ChartSchedule) {
    let live = schedule.last.unwrap().inputs;
    let widest = Tuning {
        twilight: None,
        ..schedule.tuning
    };
    for source in schedule.sources {
        assert!(live.change(source.unwrap().inputs, widest) <= 3.0);
    }
}

#[test]
fn governed_light_edits_dirty_the_cloudy_levels_without_an_overlay_write() {
    let initial = daylight(0.0);
    for overlay in [false, true] {
        let due = if overlay { ALL ^ 1 } else { 2 };
        let mut schedule = ChartSchedule::default();
        let mut step = |inputs| {
            let frame = schedule.plan(inputs, 8, false, overlay, false);
            schedule.submitted(&frame);
            frame
        };
        step(initial);
        let mut light = initial;
        light.illuminance *= 0.5;
        assert_eq!(step(light).writes, due);
        light.colour[0] *= 0.5;
        assert_eq!(step(light).writes, due);
        light.illuminance = 0.0;
        assert_eq!(step(light).writes, due);
        assert_eq!(step(light).writes, 0);
        light.illuminance = initial.illuminance;
        assert_eq!(step(light).writes, due);
        for _ in 0..3 {
            let mut writes = 0;
            for position in 0..8 {
                light.illuminance /= 1.0 - 0.1 * Tuning::default().light;
                let frame = step(light);
                assert_eq!(frame.position, Some((8, position)));
                assert_eq!(frame.whole_update, None);
                assert_eq!(writes & frame.writes, 0);
                writes |= frame.writes;
            }
            assert_eq!(writes, due);
        }
    }
}

#[test]
fn chooses_spread_from_each_input_measure() {
    type InputSequence = fn(Inputs, Tuning, f32, f32, i32) -> Inputs;
    let first = daylight(0.0);
    let tuning = Tuning::default();
    for (change, spread) in [(0.3, 3), (0.19, 5), (0.6, 1)] {
        let relative = 1.0 - tuning.light * change;
        let inputs: [InputSequence; 4] = [
            |_, tune, change, _, step| sun(30.0 + tune.sun.to_degrees() * change * step as f32),
            |first, tune, change, _, step| Inputs {
                altitude: first.altitude + tune.altitude * change * step as f32,
                ..first
            },
            |first, _, _, relative, step| Inputs {
                illuminance: first.illuminance / relative.powi(step),
                ..first
            },
            |first, _, _, relative, step| Inputs {
                colour: [1.0 / relative.powi(step), 1.0, 1.0],
                ..first
            },
        ];
        for (axis, input_at) in inputs.into_iter().enumerate() {
            let mut schedule = ChartSchedule::default();
            submit(&mut schedule, first, 8, false, false);
            let due = if axis < 2 { ALL } else { 2 };
            let mut step = 0;
            for _ in 0..3 {
                let mut visited = 0;
                for position in 0..spread {
                    step += 1;
                    let current = input_at(first, tuning, change, relative, step);
                    let frame = submit(&mut schedule, current, 8, false, false);
                    assert_eq!(frame.position, Some((spread, position)));
                    assert!((frame.change.unwrap() - change).abs() < 0.001);
                    assert_eq!(frame.whole_update, None);
                    let first_stage = (position * 9).div_ceil(spread);
                    let end_stage = ((position + 1) * 9).div_ceil(spread);
                    let mask = ((1 << end_stage) - 1) ^ ((1 << first_stage) - 1);
                    assert_eq!(frame.writes, due & mask);
                    visited |= frame.writes;
                }
                assert_eq!(visited, due);
            }
        }
    }
}

#[test]
fn fast_first_steps_shorten_only_the_refresh_they_start() {
    for (cadence, change, expected) in [(8, 1.1, 1), (4, 0.4, 2)] {
        let mut schedule = ChartSchedule::default();
        submit(&mut schedule, daylight(0.0), cadence, false, false);
        for step in 1..=cadence {
            submit(&mut schedule, daylight(step as f32), cadence, false, false);
        }
        let first = cadence as f32 + 10.0 * change;
        for position in 0..expected {
            let frame = submit(
                &mut schedule,
                daylight(first + position as f32),
                cadence,
                false,
                false,
            );
            assert_eq!(frame.position, Some((expected, position)));
            assert_eq!(frame.whole_update, None);
            assert!(frame.writes.count_ones() <= 9_u32.div_ceil(expected));
            assert_source_bound(&schedule);
        }
        let frame = submit(
            &mut schedule,
            daylight(first + expected as f32),
            cadence,
            false,
            false,
        );
        assert_eq!(frame.position, Some((cadence, 0)));
        assert_source_bound(&schedule);
    }
}

#[test]
fn cutting_and_resuming_obeys_the_three_tolerance_bound() {
    let mut schedule = ChartSchedule::default();
    submit(&mut schedule, daylight(0.0), 8, false, false);
    for step in 1..=7 {
        submit(&mut schedule, daylight(step as f32), 8, false, false);
        assert_source_bound(&schedule);
    }
    let cut = submit(&mut schedule, daylight(12.0), 8, false, false);
    assert_eq!(cut.whole_update, Some(WholeUpdate::Motion));
    assert_eq!(cut.writes, ALL);
    assert_source_bound(&schedule);
    assert_eq!(
        submit(&mut schedule, daylight(13.0), 8, false, false).position,
        Some((8, 0))
    );
    let mut degrees = 30.0 + 13.0 * schedule.tuning.sun.to_degrees() * 0.1;
    for step in (0..=20).chain((0..20).rev()) {
        degrees += 0.02 + (1.5 - 0.02) * step as f32 / 20.0;
        submit(&mut schedule, sun(degrees), 8, false, false);
        assert_source_bound(&schedule);
    }
}

#[test]
fn authored_clock_and_scrub_steps_anchor_the_tuning() {
    for cadence in [4, 6, 8] {
        let mut schedule = ChartSchedule::default();
        submit(&mut schedule, sun(30.0), cadence, false, false);
        assert_eq!(
            submit(&mut schedule, sun(30.02), cadence, false, false).position,
            Some((cadence, 0))
        );
        let first = submit(&mut schedule, sun(31.52), cadence, false, false);
        assert_eq!(first.whole_update, Some(WholeUpdate::Motion));
        assert_eq!(first.writes, ALL);
        let full = submit(&mut schedule, sun(33.02), cadence, false, false);
        assert_eq!(full.position, Some((1, 0)));
        assert_eq!(full.writes, ALL);
        assert_source_bound(&schedule);
        assert_eq!(
            submit(&mut schedule, sun(33.04), cadence, false, false).position,
            Some((cadence, 0))
        );

        let mut schedule = ChartSchedule::default();
        submit(&mut schedule, sun(1.5), cadence, false, false);
        for elevation in [0.0, -1.5, -3.0] {
            let frame = submit(&mut schedule, sun(elevation), cadence, false, false);
            assert_eq!(frame.position, Some((1, 0)));
            assert_eq!(frame.writes, ALL);
            assert_source_bound(&schedule);
        }
    }
}

#[test]
fn clock_remains_fresh_through_darkening_after_a_scrub() {
    let mut schedule = ChartSchedule::default();
    submit(&mut schedule, sun(-4.2), 8, false, false);
    for step in 1_u16..=280 {
        let frame = submit(
            &mut schedule,
            sun(-4.2 - f32::from(step) * 0.02),
            8,
            false,
            false,
        );
        assert_eq!(frame.position, Some((1, 0)));
        assert_eq!(frame.writes, ALL);
    }

    let mut night = ChartSchedule::default();
    submit(&mut night, sun(-18.0), 8, false, false);
    for step in 1_u16..=16 {
        let frame = submit(
            &mut night,
            sun(-18.0 - f32::from(step) * 0.02),
            8,
            false,
            false,
        );
        assert_eq!(frame.position, Some((8, u32::from((step - 1) % 8))));
        assert_source_bound(&night);
    }
}

#[test]
fn tighter_sun_tolerance_shortens_a_new_refresh_or_cuts_a_running_one() {
    let widest = Tuning {
        twilight: None,
        ..Tuning::default()
    };
    let step = widest.sun.to_degrees() * 0.1;
    for crossing in [5, 9] {
        let elevation = 8.0_f32;
        let mut schedule = ChartSchedule {
            tuning: Tuning {
                twilight: Some(Twilight {
                    tight_band: [-1.0, elevation.to_radians().sin()],
                    widest_at: [-1.0, elevation.to_radians().sin()],
                    sun: widest.sun / 4.0,
                }),
                ..widest
            },
            ..ChartSchedule::default()
        };
        let input = |index: u32| sun(elevation + (crossing as f32 - 0.5 - index as f32) * step);
        submit(&mut schedule, input(0), 8, false, false);
        for index in 1..crossing {
            let frame = submit(&mut schedule, input(index), 8, false, false);
            assert_eq!(frame.position, Some((8, index - 1)));
            assert_source_bound(&schedule);
        }
        let frame = submit(&mut schedule, input(crossing), 8, false, false);
        if crossing == 5 {
            assert_eq!(frame.whole_update, Some(WholeUpdate::Motion));
            assert_eq!(frame.writes, ALL);
        } else {
            assert_eq!(frame.position, Some((2, 0)));
            assert_eq!(frame.writes.count_ones(), 5);
            let retained = schedule.sources[STAGES - 1].unwrap();
            assert_eq!(retained.submission, 1);
            assert!((input(crossing).change(retained.inputs, widest) - 0.8).abs() < 0.001);
            let next = submit(&mut schedule, input(crossing + 1), 8, false, false);
            assert_eq!(next.position, Some((2, 1)));
            assert_eq!(next.writes.count_ones(), 4);
        }
        assert_source_bound(&schedule);
    }
}

fn assert_one_sky(schedule: &ChartSchedule) {
    let sky = schedule.sources[REFLECTION];
    assert!(schedule.sources[REFLECTION..].iter().all(|s| *s == sky));
}

#[test]
fn reflection_filter_round_trip_rebuilds_every_level() {
    let mut knobs =
        crate::contribution::QualitySettings::new(vec![ReflectionFilter::knob()]).unwrap();
    let shipped = knobs.knobs()[0].value;
    assert_eq!(
        ReflectionFilter::from_knob(shipped),
        ReflectionFilter::default()
    );
    assert!(knobs.set(ReflectionFilter::KNOB, 2).is_err());
    for cadence in [1, 4, 8] {
        let mut schedule = ChartSchedule::default();
        submit(&mut schedule, sun(30.0), cadence, false, false);
        for (value, filter) in [
            (1, ReflectionFilter::Full),
            (0, ReflectionFilter::Chain),
            (1, ReflectionFilter::Full),
        ] {
            let changed = schedule.filter != filter;
            knobs.set(ReflectionFilter::KNOB, value).unwrap();
            knobs.commit();
            schedule.filter = ReflectionFilter::from_knob(knobs.knobs()[0].value);
            assert_eq!(schedule.filter, filter);
            // A submission that never lands leaves the change to the next one.
            let abandoned = schedule.plan(sun(30.0), cadence, false, false, false);
            let frame = submit(&mut schedule, sun(30.0), cadence, false, false);
            assert_eq!(abandoned.writes, frame.writes);
            assert_eq!(frame.filter(), filter);
            if changed {
                assert_eq!(frame.whole_update, Some(WholeUpdate::FilterChange));
                assert_eq!(frame.writes, ALL);
            }
            assert!(schedule.sources.iter().all(|s| s.unwrap().filter == filter));
            assert_one_sky(&schedule);
            assert_eq!(
                submit(&mut schedule, sun(30.0), cadence, false, false).writes,
                0
            );
        }
    }
}

#[test]
fn reflection_filter_change_during_a_spread_refresh_keeps_each_level_consistent() {
    for (from, to) in [
        (ReflectionFilter::Full, ReflectionFilter::Chain),
        (ReflectionFilter::Chain, ReflectionFilter::Full),
    ] {
        for position in 1..8 {
            let mut schedule = ChartSchedule {
                filter: from,
                ..ChartSchedule::default()
            };
            submit(&mut schedule, daylight(0.0), 8, false, true);
            for step in 1..=position {
                let frame = submit(&mut schedule, daylight(step as f32), 8, false, step == 2);
                assert_eq!(frame.filter(), from);
                assert_eq!(frame.position, Some((8, step - 1)));
            }
            assert!(schedule.refresh.is_some());
            schedule.filter = to;
            let light = daylight(position as f32 + 1.0);
            let frame = schedule.plan(light, 8, false, true, false);
            // Nothing claims the new filter before its submission lands.
            assert!(schedule.sources.iter().all(|s| s.unwrap().filter == from));
            schedule.submitted(&frame);
            assert_eq!(frame.whole_update, Some(WholeUpdate::FilterChange));
            assert!(frame.is_live_snapshot());
            assert!(schedule.refresh.is_none());
            for source in schedule.sources {
                let source = source.unwrap();
                assert_eq!((source.filter, source.inputs), (to, light));
            }
            assert_one_sky(&schedule);
        }
    }
}

#[test]
fn chained_levels_record_the_sky_of_their_own_refresh() {
    let mut schedule = ChartSchedule {
        filter: ReflectionFilter::Chain,
        ..ChartSchedule::default()
    };
    submit(&mut schedule, daylight(0.0), 4, false, true);
    let mut sky = schedule.sources[REFLECTION];
    for step in 1..=24 {
        // Weather draws the overlay on every submission.
        let frame = submit(&mut schedule, daylight(step as f32), 4, false, true);
        if frame.writes & (1 << REFLECTION) != 0 {
            sky = Some(frame.written);
        }
        for (level, source) in schedule.sources.iter().enumerate().skip(REFLECTION) {
            if frame.writes & (1 << level) != 0 {
                assert_eq!(*source, sky, "step {step}, stage {level}");
            }
        }
        if frame.position == Some((4, 3)) {
            assert_one_sky(&schedule);
        }
    }
    // Once the sky holds still, the levels catch up with it and stop.
    for _ in 0..8 {
        submit(&mut schedule, daylight(24.0), 4, false, false);
    }
    assert_eq!(
        submit(&mut schedule, daylight(24.0), 4, false, false).writes,
        0
    );
    assert_one_sky(&schedule);
}
