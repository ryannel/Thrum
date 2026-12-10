use std::num::NonZeroU32;
use std::sync::Arc;

use thrum_cloud_model::{
    DayChange, DayEdit, DayRate, Ground, GroundState, Parameters, State, WeatherSelection,
};
use thrum_core::WorldEpoch;

use super::*;
use crate::simulation::{Command, SimConfig, Simulation, Weather};

fn test_ground() -> Arc<Ground> {
    crate::clouds::ground::for_content(crate::GroundWeather::ForestMist, crate::GameContent::Exit)
        .expect("valid forest ground")
        .fog
}

fn build_sim(seed: u64, initial_hour: f64) -> Simulation {
    let config = SimConfig {
        tick_hz: NonZeroU32::new(60).expect("non-zero tick rate"),
        entity_capacity: 1,
        peer_capacity: 2,
        actions_per_frame: 4,
        movement_speed: 6.0,
    };
    let mut sim = Simulation::new_clouded(WorldEpoch(1), config).expect("sim");
    let fog = test_ground();
    let mut state = State::new(
        Parameters {
            coverage: 0.0,
            kind: 0.66,
            wind: [2.0, 0.0],
            time_scale: 1.0,
        },
        0.7,
        0,
    )
    .expect("cloud state");
    state
        .set_ground(GroundState::new(vec![0.0; fog.rows().len()], 0.0, 244_000.0).expect("ground"));
    let bank = Arc::new(AnalyticBankGround::default());
    let weather = Weather::forest_with_rain(state, fog, initial_hour / 24.0, None)
        .expect("forest weather")
        .with_fauna(FaunaState::new(seed, bank));
    sim.seed_weather(Some(weather)).expect("seed weather");
    sim
}

fn fauna_of(sim: &mut Simulation) -> Arc<FaunaState> {
    Arc::clone(
        sim.published_page()
            .expect("published page")
            .fauna()
            .expect("fauna"),
    )
}

#[test]
fn seeded_offsets_are_independent_and_deterministic() {
    let a = FaunaState::new(42, Arc::new(AnalyticBankGround::default()));
    let b = FaunaState::new(42, Arc::new(AnalyticBankGround::default()));
    assert_eq!(a.phase_offsets(), b.phase_offsets());
    let (deer_off, bird_off) = a.phase_offsets();
    assert!((deer_off - bird_off).abs() >= 0.25);
}

#[test]
fn clear_vs_rain_at_held_hour_selects_cover_on_effective_tick() {
    let seed = 20_261_209;
    let mut clear = build_sim(seed, 16.0);
    let mut wet = build_sim(seed, 16.0);

    // Hold daylight hour on tick 1.
    let hold = [Command::EditForestDay(DayEdit {
        tick: 1,
        change: DayChange::Hold(true),
    })];
    clear.step(&hold).expect("clear hold");
    wet.step(&hold).expect("wet hold");

    // Advance 40 ticks approaching the bank in clear weather.
    for _ in 2..=40 {
        clear.step(&[]).expect("clear step");
        wet.step(&[]).expect("wet step");
    }
    let before_clear = fauna_of(&mut clear).deer();
    let before_wet = fauna_of(&mut wet).deer();
    assert_eq!(before_clear.activity, DeerActivity::ApproachingBank);
    assert_eq!(before_clear, before_wet);

    // Edit rain on effective tick 41 for the wet run only.
    let rain_cmd = [Command::EditForestDay(DayEdit {
        tick: 41,
        change: DayChange::Weather(WeatherSelection::Rain),
    })];
    clear.step(&[]).expect("clear tick 41");
    wet.step(&rain_cmd).expect("wet tick 41");

    let clear_41 = fauna_of(&mut clear).deer();
    let wet_41 = fauna_of(&mut wet).deer();
    assert_eq!(clear_41.activity, DeerActivity::ApproachingBank);
    assert_eq!(wet_41.activity, DeerActivity::ReturningToCover);
    // Position is continuous on the rain effective tick (no teleport).
    let jump = Vec3::from(wet_41.position).distance(Vec3::from(before_wet.position));
    assert!(
        jump < 0.03,
        "unexpected position jump on rain onset: {jump}"
    );

    // Clear run continues to bank and drinks; rain run retreats to cover.
    let mut clear_drank = false;
    let mut wet_reached_cover = false;
    // Turning back is limited by the hooves still held on the ground, so the deer walks a
    // short arc before heading uphill.
    for _ in 42..=900 {
        clear.step(&[]).expect("clear step");
        wet.step(&[]).expect("wet step");
        if fauna_of(&mut clear).deer().activity == DeerActivity::Drinking {
            clear_drank = true;
        }
        if fauna_of(&mut wet).deer().activity == DeerActivity::RestingInCover {
            wet_reached_cover = true;
        }
    }
    assert!(clear_drank, "clear deer should reach bank and drink");
    assert!(wet_reached_cover, "rain deer should return to cover");
}

#[test]
fn gait_follows_achieved_distance_through_shortened_and_blocked_steps() {
    let mut sim = build_sim(7, 16.0);
    sim.step(&[Command::EditForestDay(DayEdit {
        tick: 1,
        change: DayChange::Hold(true),
    })])
    .expect("hold");
    for _ in 2..=10 {
        sim.step(&[]).expect("step");
    }

    // Normal full step on tick 11.
    let prev = fauna_of(&mut sim).deer();
    sim.step(&[]).expect("full step");
    let full = fauna_of(&mut sim).deer();
    let full_dist = full.achieved_distance_m;
    let full_phase_dt = (full.clip_seconds - prev.clip_seconds).rem_euclid(DEER_WALK_DURATION_S);
    let expected_full = (full_dist / DEER_WALK_CYCLE_M) * DEER_WALK_DURATION_S;
    assert!((full_phase_dt - expected_full).abs() < 1e-4);

    // Shortened 40% step on tick 12.
    sim.step(&[Command::EditFauna(FaunaEdit::StepScale(0.4))])
        .expect("short step");
    let short = fauna_of(&mut sim).deer();
    let short_phase_dt = (short.clip_seconds - full.clip_seconds).rem_euclid(DEER_WALK_DURATION_S);
    let expected_short = (short.achieved_distance_m / DEER_WALK_CYCLE_M) * DEER_WALK_DURATION_S;
    assert!((short.achieved_distance_m - full_dist * 0.4).abs() < 1e-3);
    assert!((short_phase_dt - expected_short).abs() < 1e-4);
    assert!(short.hoof_contacts.iter().filter(|&&c| c).count() >= 2);

    // Blocked 0% step on tick 13 consumes zero stride and holds all stance hooves.
    sim.step(&[Command::EditFauna(FaunaEdit::StepScale(0.0))])
        .expect("blocked step");
    let blocked = fauna_of(&mut sim).deer();
    assert_eq!(blocked.achieved_distance_m, 0.0);
    assert_eq!(blocked.clip_seconds, short.clip_seconds);
    assert_eq!(blocked.hoof_contacts, short.hoof_contacts);
    assert_eq!(blocked.hoof_pins, short.hoof_pins);
}

#[test]
fn held_hooves_keep_their_ground_point_through_stance() {
    let mut sim = build_sim(7, 16.0);
    sim.step(&[Command::EditForestDay(DayEdit {
        tick: 1,
        change: DayChange::Hold(true),
    })])
    .expect("hold");
    let mut prev = fauna_of(&mut sim).deer();
    let mut held_ticks = 0;
    for tick in 2..=200 {
        let scale = if (60..90).contains(&tick) { 0.4 } else { 1.0 };
        sim.step(&[Command::EditFauna(FaunaEdit::StepScale(scale))])
            .expect("walk");
        let curr = fauna_of(&mut sim).deer();
        if curr.activity != DeerActivity::ApproachingBank {
            break;
        }
        for hoof in 0..4 {
            if prev.hoof_contacts[hoof] && curr.hoof_contacts[hoof] {
                assert_eq!(
                    curr.hoof_pins[hoof], prev.hoof_pins[hoof],
                    "hoof {hoof} tick {tick}"
                );
                held_ticks += 1;
            }
        }
        // The lateral-sequence walk always has at least two hooves on the ground.
        assert!(curr.hoof_contacts.iter().filter(|&&c| c).count() >= 2);
        prev = curr;
    }
    assert!(held_ticks > 300);
}

#[test]
fn walk_contacts_follow_the_cooked_stance_windows() {
    // Hind-left touches down at phase 0, fore-left a quarter later, then hind-right, fore-right.
    let at = |phase: f32| deer_walk_contacts(phase * DEER_WALK_DURATION_S);
    assert_eq!(at(0.0), [true, true, true, false]);
    assert_eq!(at(0.70), [false, true, false, true]);
    let stance: usize = (0..84)
        .map(|frame| {
            #[expect(clippy::cast_precision_loss, reason = "frame index")]
            let phase = frame as f32 / 84.0;
            at(phase).iter().filter(|&&c| c).count()
        })
        .sum();
    // Each hoof in stance for 58 of 84 frames.
    assert_eq!(stance, 4 * 58);
}

#[test]
fn feed_draws_the_state_committed_at_the_presented_tick() {
    let mut sim = build_sim(7, 16.0);
    let feed = FaunaFeed::new();
    for _ in 1..=5 {
        sim.step(&[]).expect("step");
        feed.publish(fauna_of(&mut sim));
    }
    let time = |tick: u64| thrum_render::contribution::EffectTime {
        epoch: 1,
        timeline: 0,
        tick,
        tick_duration: std::time::Duration::from_secs_f64(1.0 / 60.0),
        alpha: 0.5,
        display_phase: 0.5,
        capture: false,
    };
    assert_eq!(feed.at_tick(3).expect("tick 3").tick(), 3);
    let presented = feed.deer_sample(time(4));
    // The world publishes tick 6 before tick 4 is presented again.
    sim.step(&[]).expect("step");
    feed.publish(fauna_of(&mut sim));
    let again = feed.deer_sample(time(4));
    assert_eq!(presented.translation, again.translation);
    assert_eq!(presented.clip_seconds, again.clip_seconds);
    // A replay branch restarting at tick 2 drops the later states.
    let mut replay = build_sim(7, 16.0);
    replay.step(&[]).expect("step");
    replay.step(&[]).expect("step");
    feed.publish(fauna_of(&mut replay));
    assert_eq!(feed.latest().expect("latest").tick(), 2);
}

#[test]
fn night_hour_jump_selects_cover_with_continuous_position_and_pose() {
    let mut sim = build_sim(99, 16.0);
    sim.step(&[Command::EditForestDay(DayEdit {
        tick: 1,
        change: DayChange::Hold(true),
    })])
    .expect("hold");
    for _ in 2..=30 {
        sim.step(&[]).expect("approach");
    }
    let before = fauna_of(&mut sim).deer();
    assert_eq!(before.activity, DeerActivity::ApproachingBank);

    // Jump to 23:00 (night) on tick 31.
    sim.step(&[Command::EditForestDay(DayEdit {
        tick: 31,
        change: DayChange::Jump(23.0 / 24.0),
    })])
    .expect("night jump");
    let at_jump = fauna_of(&mut sim).deer();
    assert_eq!(at_jump.activity, DeerActivity::ReturningToCover);
    assert_eq!(
        [at_jump.position[0], at_jump.position[2]],
        [before.position[0], before.position[2]]
    );
    assert_eq!(at_jump.clip_seconds, before.clip_seconds);
}

#[test]
fn accelerated_solar_rate_keeps_strides_and_wingbeats_at_physical_rates() {
    let mut ordinary = build_sim(13, 15.0);
    let mut fastest = build_sim(13, 15.0);
    fastest
        .step(&[Command::EditForestDay(DayEdit {
            tick: 1,
            change: DayChange::Rate(DayRate::Fastest),
        })])
        .expect("fastest");
    ordinary.step(&[]).expect("ordinary");

    for _ in 2..=180 {
        ordinary.step(&[]).expect("ordinary");
        fastest.step(&[]).expect("fastest");
    }
    let ord_f = fauna_of(&mut ordinary);
    let fast_f = fauna_of(&mut fastest);
    assert_eq!(ord_f.bird().activity, fast_f.bird().activity);
    assert!((ord_f.bird().clip_seconds - fast_f.bird().clip_seconds).abs() < 1e-4);
    assert_ne!(
        ordinary
            .published_page()
            .unwrap()
            .forest_phase()
            .unwrap()
            .sample(1.0),
        fastest
            .published_page()
            .unwrap()
            .forest_phase()
            .unwrap()
            .sample(1.0)
    );
}

#[test]
fn pause_resume_and_replay_reproduce_exact_poses() {
    let seed = 314_159;
    let run_with_edits = |sim: &mut Simulation| {
        let mut samples = Vec::new();
        for tick in 1..=200_u64 {
            let mut cmds = Vec::new();
            if tick == 1 {
                cmds.push(Command::EditForestDay(DayEdit {
                    tick,
                    change: DayChange::Hold(true),
                }));
            }
            if tick == 120 {
                cmds.push(Command::EditForestDay(DayEdit {
                    tick,
                    change: DayChange::Weather(WeatherSelection::Rain),
                }));
            }
            sim.step(&cmds).expect("step");
            if tick == 150 || tick == 200 {
                let f = fauna_of(sim);
                samples.push((
                    tick,
                    f.deer().activity,
                    f.deer().hoof_contacts,
                    f.deer_sample(0.35),
                    f.bird_sample(0.35),
                ));
            }
        }
        samples
    };

    let mut first = build_sim(seed, 16.0);
    let mut replay = build_sim(seed, 16.0);
    let s1 = run_with_edits(&mut first);
    let s2 = run_with_edits(&mut replay);

    for (a, b) in s1.iter().zip(&s2) {
        assert_eq!(a.0, b.0);
        assert_eq!(a.1, b.1);
        assert_eq!(a.2, b.2);
        assert_eq!(a.3.translation, b.3.translation);
        assert_eq!(a.3.rotation, b.3.rotation);
        assert_eq!(a.3.clip_seconds, b.3.clip_seconds);
        assert_eq!(a.4.translation, b.4.translation);
        assert_eq!(a.4.rotation, b.4.rotation);
        assert_eq!(a.4.clip_seconds, b.4.clip_seconds);
    }

    // Pause holds identical pose across repeated draws; resume continues from that exact phase.
    let paused = fauna_of(&mut first);
    let draw_a = paused.bird_sample(0.5);
    let draw_b = paused.bird_sample(0.5);
    assert_eq!(draw_a.translation, draw_b.translation);
    assert_eq!(draw_a.clip_seconds, draw_b.clip_seconds);

    first.step(&[]).expect("resume tick");
    let resumed = fauna_of(&mut first);
    assert_eq!(resumed.bird_previous(), paused.bird());
}
