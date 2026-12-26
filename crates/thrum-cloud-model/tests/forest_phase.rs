use std::time::Duration;

use thrum_cloud_model::{DayChange, DayEdit, DayRate, Error, ForestDay, Parameters, State};
use thrum_core::{ClockConfig, TickClock};

const DT: f64 = 1.0 / 60.0;
const FRAME: Duration = Duration::from_nanos(16_666_667);
const TICKS: [&[DayChange]; 5] = [
    &[],
    &[DayChange::Rate(DayRate::Fastest)],
    &[DayChange::Hold(true)],
    &[DayChange::Jump(0.28)],
    &[DayChange::Hold(false), DayChange::Rate(DayRate::Ordinary)],
];

fn initial(wind: f64) -> ForestDay {
    let mut clouds = State::new(
        Parameters {
            coverage: 0.0,
            kind: 0.0,
            wind: [wind, 0.0],
            time_scale: 1.0,
            tower: None,
        },
        5.0,
        0,
    )
    .expect("valid forest replay fixture");
    super::ground_support::controls(&mut clouds, vec![0.0; 3], 0.0);
    ForestDay::new(clouds, 1.0 - 1.0 / 1200.0).expect("valid forest replay fixture")
}

fn step(day: &mut ForestDay, changes: &[DayChange]) -> Result<(), Error> {
    let tick = day.clouds().tick() + 1;
    let edits = changes
        .iter()
        .copied()
        .map(|change| DayEdit { tick, change })
        .collect::<Vec<_>>();
    day.step(tick, DT, &edits, None, |_| unreachable!("no ground"))
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-12, "{a} vs {b}");
}

#[test]
fn fastest_wraps_the_sun_without_accelerating_wind_or_prediction() {
    let mut day = initial(10.0);
    for (index, edit) in TICKS[..2].iter().enumerate() {
        let phase = day.phase().sample(1.0);
        let travel = day.clouds().travel();
        let time = day.clouds().time();
        step(&mut day, edit).expect("valid forest replay fixture");
        let cloud = day.clouds();
        let (evolution, advance) = if index == 0 {
            (DT, 1.0 / 18_000.0)
        } else {
            (1.0, 1.0 / 300.0)
        };
        close(day.cloud_height_wind()[0], 10.0);
        close(day.cloud_height_wind()[1], 0.0);
        close(cloud.travel()[0] - travel[0], 1.0 / 6.0);
        close(cloud.travel()[1] - travel[1], 0.0);
        close(cloud.time() - time, evolution);
        close(day.phase().sample(1.0), (phase + advance).rem_euclid(1.0));
        close(
            day.phase().sample(0.5),
            (phase + 0.5 * advance).rem_euclid(1.0),
        );
        close(
            cloud.display_travel(1.5, DT, false)[0] - cloud.travel()[0],
            1.0 / 12.0,
        );
        assert_eq!(day.phase().cut_epoch(), 0, "midnight is continuous");
    }
    assert!(day.phase().sample(0.0) > 0.99);
    assert!(day.phase().sample(1.0) < 0.01);
}

#[test]
fn replay_matches_through_f1_pause_hold_and_jump() {
    let seed = initial(10.0);
    let mut clocked = seed.clone();
    let mut direct = seed;
    let mut clock = TickClock::new(ClockConfig::default(), Duration::ZERO)
        .expect("valid forest replay fixture");
    let mut now = Duration::ZERO;
    for (i, changes) in TICKS.iter().enumerate() {
        if i == 3 {
            let held = clocked.clone();
            clock.pause();
            now += Duration::from_secs(5);
            clock
                .advance(now, 1, || -> Result<(), Error> {
                    panic!("F1 pause admitted a tick")
                })
                .expect("valid forest replay fixture");
            assert_eq!(held, clocked);
            clock.resume(now).expect("valid forest replay fixture");
        }
        let before = clocked.phase().sample(1.0);
        now += FRAME;
        clock
            .advance(now, 1, || step(&mut clocked, changes))
            .expect("valid forest replay fixture");
        step(&mut direct, changes).expect("valid forest replay fixture");
        assert_eq!(clocked, direct);
        if i == 2 {
            assert!(clocked.phase().held());
            close(clocked.phase().sample(1.0), before);
            close(clocked.clouds().time(), 2.0 * DT + 1.0);
        }
        if i == 3 {
            close(clocked.phase().sample(0.0), 0.28);
            close(clocked.phase().sample(1.0), 0.28);
            assert_eq!(clocked.phase().cut_epoch(), clocked.phase().control_epoch());
        }
        if i == 4 {
            close(clocked.phase().sample(1.0) - before, 1.0 / 18_000.0);
        }
    }
}

#[test]
fn refusal_is_atomic_and_ground_cooling_uses_elapsed_solar_time_only() {
    let mut day = initial(0.0);
    let bank = super::ground_support::row();
    let mist = thrum_cloud_model::Fog {
        radiative: true,
        ..bank
    };
    let ground = super::ground_support::table(vec![mist, bank, mist])
        .with_noise_rate(32.0)
        .expect("valid fog noise rate");
    let attempt = |day: &mut ForestDay, tick, change, sun| {
        day.step(tick, DT, &[DayEdit { tick, change }], Some(&ground), |_| {
            sun
        })
    };
    let before = day.clone();
    assert_eq!(
        attempt(&mut day, 2, DayChange::Hold(true), -12.0),
        Err(Error::Tick)
    );
    assert_eq!(
        attempt(&mut day, 1, DayChange::LowMist(true), f64::NAN),
        Err(Error::Invalid)
    );
    assert_eq!(day, before);
    attempt(&mut day, 1, DayChange::LowMist(true), -12.0).expect("valid forest replay fixture");
    let cooling = day.clouds().ground().cooling();
    assert!(day.clouds().ground().visual_range() < before.clouds().ground().visual_range());
    assert!(
        day.clouds().ground().angstrom_exponent() > before.clouds().ground().angstrom_exponent()
    );
    assert!(day.clouds().ground().amount(0, true) > 0.0);
    close(day.clouds().ground().amount(1, false), 0.0);
    close(
        day.clouds().ground().amount(2, true),
        day.clouds().ground().amount(0, true),
    );
    let noise_before_hold = ground.noise_time(day.clouds().time());
    assert!(cooling > 0.0);
    attempt(&mut day, 2, DayChange::Hold(true), -12.0).expect("valid forest replay fixture");
    close(day.clouds().ground().cooling(), cooling);
    close(
        ground.noise_time(day.clouds().time()) - noise_before_hold,
        32.0 * DT,
    );
    attempt(&mut day, 3, DayChange::Jump(0.5), 50.0).expect("valid forest replay fixture");
    close(day.clouds().ground().cooling(), cooling);
    attempt(&mut day, 4, DayChange::Hold(false), 50.0).expect("valid forest replay fixture");
    assert!(day.clouds().ground().cooling() < cooling);
    let misted = day.clone();
    attempt(&mut day, 5, DayChange::LowMist(false), 50.0).expect("valid forest replay fixture");
    assert!(day.clouds().ground().visual_range() > misted.clouds().ground().visual_range());
    assert!(
        day.clouds().ground().angstrom_exponent() < misted.clouds().ground().angstrom_exponent()
    );
}
