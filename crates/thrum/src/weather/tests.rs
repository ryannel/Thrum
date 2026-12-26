use super::*;
use crate::{TestGame, prelude::*};

/// A weather that has run for some ticks of a turn, with no game around it.
fn run(weather: &mut Weather, ticks: u32) {
    for _ in 0..ticks {
        weather.step();
    }
}

#[test]
fn a_turn_keeps_its_first_length_and_lands_exactly() {
    let mut weather = Weather::fair();
    for tick in 0..2400 {
        weather.turn_to(Weather::storm(), seconds(40));
        assert_ne!(weather.now(), Weather::storm().to, "tick {tick}");
        weather.step();
    }
    assert_eq!(weather.now(), Weather::storm().to);
    assert_eq!((weather.length, weather.gone), (Seconds::ZERO, 0));
}

#[test]
fn a_setter_leaves_the_rest_of_a_turn_alone() {
    let (mut set, mut plain) = (Weather::fair(), Weather::fair());
    for _ in 0..1200 {
        set.turn_to(Weather::storm(), seconds(40));
        set.set_wind(vec3(0, 5, 3));
        plain.turn_to(Weather::storm(), seconds(40));
        run(&mut set, 1);
        run(&mut plain, 1);
    }
    assert_eq!(set.wind_now(), vec3(0, 0, 3));
    assert_eq!(set.cover_now(), plain.cover_now());
    assert_eq!(set.rain_now(), plain.rain_now());
}

/// Cover and kind through a turn, at each hundredth.
fn path(from: Weather, to: Weather) -> Vec<Conditions> {
    (0..=100)
        .map(|at| from.to.turned(to.to, Num::ratio(at, 100)))
        .collect()
}

#[test]
fn a_sky_closes_and_opens_at_an_even_pace() {
    let skies = [
        Weather::fair(),
        Weather::cloudy(),
        Weather::overcast(),
        Weather::rainy(),
        Weather::storm(),
    ];
    for (at, open) in skies.iter().enumerate() {
        for shut in &skies[at + 1..] {
            let closing = path(*open, *shut);
            assert_eq!((closing[0], closing[100]), (open.to, shut.to));
            assert!(
                closing
                    .windows(2)
                    .all(|pair| { pair[1].kind <= pair[0].kind && pair[1].cover >= pair[0].cover })
            );
            // Banks close as far as each kind can, and heaps do not go before the banks are there.
            for step in &closing {
                let most = cover::most(step.kind);
                assert!(step.cover >= most * 0.79 || step.kind > 0.6, "{step:?}");
                assert!(step.cover <= most, "{step:?}");
            }
            let opening = path(*shut, *open);
            for (at, step) in opening.iter().enumerate() {
                let same = closing[100 - at];
                assert!(
                    (step.kind - same.kind).abs() < 0.001,
                    "{at}: {step:?} {same:?}"
                );
                assert!(
                    (step.cover - same.cover).abs() < 0.001,
                    "{at}: {step:?} {same:?}"
                );
            }
        }
    }
    // From the first bank to the last gap the sky needs a good part of the turn.
    let storm = path(Weather::fair(), Weather::storm());
    let broken = |step: &&Conditions| step.kind < 0.6 && step.kind > 0.42;
    assert!(storm.iter().filter(broken).count() > 20);
}

#[test]
fn a_cover_that_was_set_stays_through_a_turn() {
    for share in [0.3, 0.7, 1.0] {
        let mut weather = Weather::fair();
        weather.turn_to(Weather::storm(), seconds(10));
        run(&mut weather, 100);
        weather.set_cover(num(share));
        for _ in 0..500 {
            assert!((weather.cover_now() - share).abs() < 0.0001);
            run(&mut weather, 1);
        }
    }
}

#[test]
fn banks_asked_for_more_than_they_can_cover_become_a_deck() {
    let kinds = [0.3, 0.7, 0.8, 0.9, 1.0].map(|share| {
        let mut weather = Weather::cloudy().cover(num(share));
        assert_eq!(weather.cover_now(), num(share));
        let kind = weather.now().kind;
        assert!(cover::most(kind) >= share - 0.0001, "{share} at {kind:?}");
        // Less cover brings the banks back.
        weather.set_cover(num(0.5));
        assert_eq!(weather.now().kind, Weather::cloudy().to.kind);
        kind
    });
    assert_eq!(kinds[0], kinds[1]);
    assert!(kinds[1..].windows(2).all(|pair| pair[1] < pair[0]));
    // Heaps and decks keep their kind at any cover.
    for weather in [Weather::fair(), Weather::overcast(), Weather::storm()] {
        assert_eq!(weather.cover(1).now().kind, weather.to.kind);
    }
}

/// No tick of a turn takes the cover or the kind far, wherever the turn starts and whatever it replaces.
#[test]
fn a_turn_never_rushes() {
    let custom = |cover: f32, kind: f32| {
        let mut weather = Weather::fair().cover(num(cover));
        weather.to.kind = num(kind);
        weather.from.kind = num(kind);
        weather
    };
    let opens = [
        Weather::fair(),
        Weather::fair().cover(1),
        custom(0.1, 0.51),
        custom(0.1, 0.49),
        custom(0.8, 0.55),
        Weather::cloudy().cover(0.2),
        Weather::cloudy().cover(0.9),
    ];
    let shuts = [
        Weather::cloudy(),
        Weather::storm(),
        Weather::storm().cover(0.4),
        Weather::overcast().cover(0.43),
    ];
    for open in opens {
        for shut in shuts {
            for [from, to] in [[open, shut], [shut, open]] {
                let mut weather = from;
                let mut last = weather.now();
                weather.turn_to(to, seconds(40));
                for tick in 0..2400 {
                    run(&mut weather, 1);
                    let now = weather.now();
                    let [cover, kind] = [now.cover - last.cover, now.kind - last.kind];
                    assert!(
                        cover.abs() < 0.004 && kind.abs() < 0.002,
                        "tick {tick}: {last:?} {now:?}"
                    );
                    last = now;
                }
            }
        }
    }
}

#[test]
fn a_sky_clears_before_its_cloud_changes_kind() {
    let steps = path(Weather::storm(), Weather::clear());
    assert!(steps[..100].iter().all(|step| step.kind == Num::ZERO));
    assert!(steps.windows(2).all(|pair| pair[1].cover <= pair[0].cover));
    assert_eq!(steps[100], Weather::clear().to);
    // Out of a clear sky there is no cloud to show the change.
    let gathers = path(Weather::clear(), Weather::storm());
    assert!(gathers.iter().all(|step| step.kind == Num::ZERO));
}

#[test]
fn rain_starts_late_and_stops_early() {
    let on = path(Weather::fair(), Weather::storm());
    assert_eq!((on[50].rain, on[100].rain), (num(0.0), num(30.0)));
    let off = path(Weather::storm(), Weather::fair());
    assert_eq!(off[34].rain, 0);
}

#[test]
fn a_gust_stays_in_its_range_and_rides_with_the_air() {
    let mut weather = Weather::fair().wind(vec3(8, 0, -4));
    let (mut least, mut most) = (num(2.0), Num::ZERO);
    for at in 0..1000 {
        let gust = weather.air.gust(vec3(at * 7, 3, at * -13));
        least = least.min(gust);
        most = most.max(gust);
    }
    assert!(least >= 0.6, "{least:?}");
    assert!(least < 0.75, "{least:?}");
    assert!(most <= 1.4 && most > 1.25, "{most:?}");
    let before = weather.air.gust(vec3(100, 0, 100));
    run(&mut weather, 600);
    // The air went 80 m along x and 40 m back along z in 10 seconds.
    let after = weather.air.gust(vec3(180, 0, 60));
    assert!((after - before).abs() < 0.001, "{before:?} {after:?}");
}

#[test]
fn ground_wets_in_minutes_and_dries_more_slowly() {
    let mut weather = Weather::rainy();
    run(&mut weather, 3600);
    let wet = weather.wetness_now();
    assert!(wet > 0.6 && wet < 0.66, "{wet:?}");
    weather.set_rain(0);
    run(&mut weather, 3600);
    assert!((wet - weather.wetness_now() - 0.1).abs() < 0.001);
}

#[derive(Resource)]
struct Alarm(bool);

#[derive(Resource)]
struct Felt(Vec3);

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
fn mood(mut weather: ResMut<'_, Weather>, alarm: Res<'_, Alarm>) {
    let next = if alarm.0 {
        Weather::storm()
    } else {
        Weather::fair()
    };
    weather.turn_to(next, seconds(4));
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
fn feel(weather: Res<'_, Weather>, mut felt: ResMut<'_, Felt>) {
    felt.0 = weather.wind_at(vec3(12, 0, 5));
}

#[derive(Scene, Default)]
struct Cabin;

fn windy() -> TestGame {
    Game::new("Windy")
        .resource(Alarm(false))
        .resource(Felt(Vec3::ZERO))
        .scene(|scene: &mut Scene| {
            scene.weather(Weather::clear());
            scene.weather(Weather::fair());
            scene.accepts::<Cabin>();
            scene.rules((mood, feel));
        })
        .scene(|scene: &mut Scene<Cabin>| {
            scene.weather(Weather::overcast());
        })
        .test()
        .unwrap()
}

#[test]
fn a_rule_turns_the_weather_and_a_rewind_brings_it_back() -> Result {
    let mut game = windy();
    game.step_ticks(120)?;
    let then = game.resource::<Weather>()?;
    game.set_resource(Alarm(true))?;
    game.step_ticks(100)?;
    let stormy = game.resource::<Weather>()?;
    assert!(stormy.wind_now().x > 7 && stormy.air.travel[0] > then.air.travel[0]);
    game.rewind(100)?;
    assert_eq!(game.resource::<Weather>()?, then);
    game.set_resource(Alarm(true))?;
    game.step_ticks(100)?;
    assert_eq!(game.resource::<Weather>()?, stormy);
    Ok(())
}

#[test]
fn the_air_outlives_its_scene() -> Result {
    let mut game = windy();
    game.step_ticks(90)?;
    let outside = game.resource::<Weather>()?;
    game.go_to(Cabin)?;
    let inside = game.resource::<Weather>()?;
    assert_eq!(inside.now(), Weather::overcast().to);
    assert!(inside.air.age >= outside.air.age);
    assert!(inside.air.travel[0] >= outside.air.travel[0]);
    Ok(())
}

#[test]
fn weather_in_no_scene_is_refused_with_the_line_to_write() {
    let refused = Game::new("Still")
        .resource(Felt(Vec3::ZERO))
        .scene(|scene: &mut Scene| scene.rules(feel))
        .test()
        .err()
        .expect("no weather");
    assert_eq!(refused.code(), "T0201");
    assert!(refused.to_string().contains("scene.weather("), "{refused}");
}

/// How a turn of ten seconds is asked for.
#[derive(Clone, Copy, Debug)]
enum Asked {
    OfTheScene,
    OfAReplacement,
    BeforeTheScene,
}

#[derive(Resource)]
struct Go(bool);

/// The wind of a turn from 4 to 16 metres a second, just before and just after it should end.
fn around_ten_seconds(asked: Asked, rate: u32) -> [Num; 2] {
    let turned = || {
        let mut weather = Weather::fair();
        weather.turn_to(Weather::storm(), seconds(10));
        weather
    };
    let rule = move |mut weather: ResMut<'_, Weather>, mut go: ResMut<'_, Go>| {
        if !std::mem::take(&mut go.0) {
            return;
        }
        match asked {
            Asked::OfTheScene => weather.turn_to(Weather::storm(), seconds(10)),
            Asked::OfAReplacement => {
                *weather = Weather::fair();
                weather.turn_to(Weather::storm(), seconds(10));
            }
            Asked::BeforeTheScene => {}
        }
    };
    let mut game = Game::new("Rate")
        .tick_rate(rate)
        .resource(Go(true))
        .scene(move |scene: &mut Scene| {
            scene.weather(match asked {
                Asked::BeforeTheScene => turned(),
                Asked::OfTheScene | Asked::OfAReplacement => Weather::fair(),
            });
            scene.rules(rule);
        })
        .test()
        .unwrap();
    [9.9, 0.2].map(|time| {
        game.step_for(seconds(time)).unwrap();
        game.resource::<Weather>().unwrap().wind_now().x
    })
}

#[test]
fn a_turn_takes_its_seconds_at_every_tick_rate() {
    for asked in [
        Asked::OfTheScene,
        Asked::OfAReplacement,
        Asked::BeforeTheScene,
    ] {
        for rate in [30, 60, 120] {
            let [before, after] = around_ten_seconds(asked, rate);
            assert!(
                before > 15.8 && before < 16,
                "{asked:?} at {rate}: {before:?}"
            );
            assert_eq!(after, 16, "{asked:?} at {rate}");
        }
    }
}

#[derive(Save)]
struct Point {
    weather: Weather,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
fn resume(save: Restored<'_, Point>, mut weather: ResMut<'_, Weather>) {
    if let Some(save) = save.get() {
        *weather = save.weather;
    }
}

fn saved(rate: u32) -> TestGame {
    Game::new("Saved")
        .tick_rate(rate)
        .save(|weather: Res<'_, Weather>| Point { weather: *weather })
        .scene(|scene: &mut Scene<Cabin>| {
            scene.weather(Weather::fair());
            scene.accepts::<Cabin>();
            scene.on_enter(resume);
        })
        .test()
        .unwrap()
}

#[test]
fn a_save_brings_back_its_clouds_gusts_and_wet_ground() -> Result {
    let mut game = saved(60);
    game.set_resource(Weather::storm())?;
    game.step_for(seconds(120))?;
    let mut turning = game.resource::<Weather>()?;
    turning.turn_to(Weather::fair(), seconds(40));
    game.set_resource(turning)?;
    game.step_for(seconds(10))?;
    let was = game.resource::<Weather>()?;
    let point = game.save::<Point>()?;
    assert!(was.wetness_now() > 0.9 && was.length > Seconds::ZERO);

    let mut fresh = saved(60);
    fresh.restore(Cabin, point.clone())?;
    // The run that goes on is older than its own save, and must go back to it too.
    game.step_for(seconds(20))?;
    game.restore(Cabin, point.clone())?;
    let mut faster = saved(120);
    faster.restore(Cabin, point)?;
    for restored in [&fresh, &game] {
        let now = restored.resource::<Weather>()?;
        assert_eq!(now, was);
        assert_eq!(now.wind_at(vec3(5, 0, 5)), was.wind_at(vec3(5, 0, 5)));
        #[cfg(feature = "outdoors")]
        assert_eq!(now.shown(false), was.shown(false));
    }
    fresh.step_for(seconds(1))?;
    faster.step_for(seconds(1))?;
    let [slow, fast] = [&fresh, &faster].map(|game| game.resource::<Weather>().unwrap());
    let apart = |of: fn(&Weather) -> Num| (of(&slow) - of(&fast)).abs();
    assert!(apart(Weather::wetness_now) < 0.001);
    assert!(apart(Weather::cover_now) < 0.001);
    assert!(apart(|weather| weather.wind_at(vec3(5, 0, 5)).x) < 0.02);
    Ok(())
}

#[test]
fn an_older_weather_of_the_same_run_moves_no_cloud() -> Result {
    let mut game = saved(60);
    let calm = game.resource::<Weather>()?;
    game.set_resource(Weather::storm())?;
    game.step_for(seconds(60))?;
    let stormy = game.resource::<Weather>()?;
    game.set_resource(calm)?;
    let after = game.resource::<Weather>()?;
    assert_eq!(after.now(), calm.now());
    assert!(after.air.age >= stormy.air.age);
    assert!(after.air.travel[0] >= stormy.air.travel[0]);
    assert!(after.wetness_now() > 0.9);
    Ok(())
}

/// A thunderhead that is called up at the first tick, west of the player.
fn omen(mut weather: ResMut<'_, Weather>) {
    weather.call_thunderhead(vec3(-3000, 0, 0), seconds(20));
}

#[test]
fn a_thunderhead_comes_on_the_wind_rains_and_goes() {
    let mut weather = Weather::fair();
    weather.call_thunderhead(vec3(-2400, 0, 500), seconds(20));
    let called = weather.thunderhead().unwrap();
    assert_eq!(called.position, vec3(-2400, 0, 500));
    assert_eq!(called.grown, 0);
    run(&mut weather, 60 * 20);
    let grown = weather.thunderhead().unwrap();
    assert_eq!(grown.grown, 1);
    // The clouds' wind is twice the 4 metres a second at the ground.
    assert!((grown.position - vec3(-2240, 0, 500)).length() < num(0.5));
    assert_eq!(weather.rain_at(grown.position), 40);
    assert_eq!(weather.rain_at(vec3(1000, 0, 500)), 0);
    // While it is there another is not called, and another weather leaves it alone.
    weather.call_thunderhead(vec3(0, 0, 0), seconds(1));
    weather.turn_to(Weather::overcast(), seconds(5));
    run(&mut weather, 60 * 280);
    let overhead = weather.thunderhead().unwrap();
    assert!(overhead.position.x > grown.position.x + 2000);
    run(&mut weather, 60 * 600);
    let thin = weather.thunderhead().unwrap();
    assert!(thin.grown < 1 && weather.rain_at(thin.position) < 40);
    run(&mut weather, 60 * 60);
    assert_eq!(weather.thunderhead(), None);
}

/// Another weather at once, as a rule sets it.
fn renew(mut weather: ResMut<'_, Weather>, tick: Tick) {
    if tick.seconds() == seconds(1) {
        *weather = Weather::storm();
    }
}

#[test]
fn a_thunderhead_is_the_worlds_and_a_rewind_brings_it_back() -> Result {
    let mut game = Game::new("Omen")
        .scene(|scene: &mut Scene| {
            scene.weather(Weather::fair());
            scene.rules((omen, renew));
        })
        .test()?;
    game.step_ticks(180)?;
    let seen = |game: &TestGame| game.resource::<Weather>().map(|now| now.thunderhead());
    let before = seen(&game)?;
    assert!(before.is_some());
    game.step_ticks(180)?;
    let later = seen(&game)?;
    assert!(later.unwrap().grown > before.unwrap().grown);
    game.rewind(180)?;
    assert_eq!(seen(&game)?, before);
    game.step_ticks(180)?;
    assert_eq!(seen(&game)?, later);
    Ok(())
}

/// Another weather at once and its thunderhead, in one rule.
fn break_out(mut weather: ResMut<'_, Weather>, tick: Tick) {
    if tick.seconds() == seconds(2) {
        *weather = Weather::storm();
        weather.call_thunderhead(vec3(-3000, 0, 700), seconds(20));
    }
}

#[test]
fn a_rule_sets_a_weather_and_calls_its_thunderhead_at_once() -> Result {
    let mut game = Game::new("Break")
        .scene(|scene: &mut Scene| {
            scene.weather(Weather::fair());
            scene.rules(break_out);
        })
        .test()?;
    game.step_ticks(240)?;
    let cloud = game.resource::<Weather>()?.thunderhead().unwrap();
    // Two seconds on a storm's wind, which is 32 metres a second where the clouds are.
    assert!((cloud.position - vec3(-2936, 0, 700)).length() < num(0.1));
    assert!((cloud.grown - num(0.1)).abs() < num(0.001));
    Ok(())
}

#[test]
fn a_weather_brings_the_thunderhead_that_was_called_in_it_to_an_older_world() {
    let mut world = Weather::fair();
    run(&mut world, 60 * 100);
    let mut stormy = Weather::storm();
    stormy.call_thunderhead(vec3(-3000, 0, 700), seconds(20));
    let called = stormy.thunderhead();

    // At the place it was called for, and only now beginning to grow, at any rate of the world.
    for air in [world.air, world.air.at(30)] {
        let mut set = stormy;
        set.join(air);
        assert_eq!(set.thunderhead(), called);
    }
    // The one that is in the world's sky stays, and one that a rule kept from earlier is not called again.
    let mut held = world;
    held.call_thunderhead(vec3(500, 0, 0), seconds(20));
    let mut set = stormy;
    set.join(held.air);
    assert_eq!(set.thunderhead(), held.thunderhead());
    let mut kept = stormy;
    run(&mut kept, 1);
    kept.join(world.air);
    assert_eq!(kept.thunderhead(), None);
}
