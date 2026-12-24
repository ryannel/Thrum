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
    assert_eq!((weather.length, weather.gone), (0, 0));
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
        .map(|at| from.to.turned(&to.to, Num::ratio(at, 100)))
        .collect()
}

#[test]
fn heaps_never_grow_in_a_deck_that_is_still_there() {
    for deck in [Weather::overcast(), Weather::rainy(), Weather::storm()] {
        for heaps in [Weather::fair(), Weather::cloudy()] {
            let steps = path(deck, heaps);
            assert_eq!((steps[0], steps[100]), (deck.to, heaps.to));
            let hidden = |step: &&Conditions| step.kind > deck.to.kind && step.kind < heaps.to.kind;
            assert!(steps.iter().filter(hidden).all(|step| step.cover < 0.001));
            let gathered = path(heaps, deck);
            assert_eq!((gathered[0], gathered[100]), (heaps.to, deck.to));
            assert_eq!(gathered[80].cover, deck.to.cover);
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
