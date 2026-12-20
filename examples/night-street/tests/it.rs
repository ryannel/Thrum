//! The night street's light, read through the test screen with no window.

use night_street::rules::{Beam, Figure, Flame, LAMPS, Lit, Street, Unlit};
use night_street::{EMBER, FLAME, HALO, NIGHT};
use thrum::prelude::*;

const TICK: f64 = 1.0 / 30.0;

fn step(game: &mut thrum::TestGame) -> Result {
    game.step()?;
    game.screen().advance(seconds(TICK))
}

#[test]
fn the_street_is_night_its_lamps_come_on_in_turn_and_lightning_strikes_once() -> Result {
    let mut game = night_street::game().test_in(Street::default())?;
    step(&mut game)?;
    assert_eq!(
        game.screen().ambient(),
        Some(NIGHT),
        "the whole picture is dark"
    );
    let figure = game.find::<With<Figure>>()[0];
    let beam = game.find::<With<Beam>>()[0];
    let mut lit_at = Vec::new();
    let mut flashes = 0;
    let mut flashing = false;
    let mut beam_directions: Vec<f32> = Vec::new();
    let mut ember_strengths = Vec::new();
    for tick in 1..22 * 30 {
        step(&mut game)?;
        let lamps = game.find::<With<Flame>>().len();
        if lamps > lit_at.len() {
            assert_eq!(lamps, lit_at.len() + 1, "lamps come on one at a time");
            lit_at.push(tick);
        }
        let lights = game.screen().lights();
        let ember = lights
            .iter()
            .find(|light| light.entity == Some(figure))
            .expect("the figure carries its ember's light");
        let pose = game.get::<Transform2d>(figure)?.position;
        assert!(
            (num(ember.at[0]) - pose.x).abs() < num(0.5)
                && (num(ember.at[1]) - pose.y).abs() < num(0.5),
            "the ember's light is on the figure"
        );
        ember_strengths.push(ember.strength);
        let cone = lights
            .iter()
            .find(|light| light.entity == Some(beam))
            .and_then(|light| light.cone)
            .expect("the tower's beam is a cone");
        beam_directions.push(cone.direction);
        let drawn = game.screen().drawn_sprites();
        let held = drawn
            .iter()
            .find(|sprite| sprite.look.asset == EMBER)
            .expect("the ember is drawn in the figure's hand");
        assert!(held.look.unlit, "the ember stays bright in the dark");
        let ambient = game.screen().ambient().expect("the scene is lit");
        let raised = ambient != NIGHT;
        if raised && !flashing {
            flashes += 1;
        }
        flashing = raised;
        let drawn_lights = lights.iter().filter(|light| light.entity.is_none()).count();
        assert!(
            drawn_lights <= 1 && (drawn_lights == 1 || !raised),
            "the strike's light is drawn while it lasts"
        );
    }
    assert_eq!(lit_at.len(), 3, "three lamps come on: {lit_at:?}");
    assert!(
        lit_at.windows(2).all(|pair| pair[1] - pair[0] > 30),
        "{lit_at:?}"
    );
    assert_eq!(flashes, 1, "lightning strikes once");
    let swing = beam_directions
        .iter()
        .fold((f32::MAX, f32::MIN), |(low, high), d| {
            (low.min(*d), high.max(*d))
        });
    assert!(swing.1 - swing.0 > 1.0, "the beam sweeps: {swing:?}");
    let flicker = ember_strengths
        .iter()
        .fold((f32::MAX, f32::MIN), |(low, high), s| {
            (low.min(*s), high.max(*s))
        });
    assert!(
        flicker.1 - flicker.0 > 0.2,
        "the ember flickers: {flicker:?}"
    );

    // Every lit lamp's flame carries its light; its flame and halo stay bright in the dark.
    let flames = game.find::<With<Flame>>();
    let lights = game.screen().lights();
    for flame in &flames {
        let light = lights
            .iter()
            .find(|light| light.entity == Some(*flame))
            .expect("a lit lamp's flame carries its light");
        assert!(
            LAMPS
                .iter()
                .any(|x| (num(light.at[0]) - *x).abs() < num(0.001))
        );
        let look = game
            .screen()
            .sprite_look(*flame)
            .expect("the flame is drawn");
        assert_eq!((look.asset, look.unlit), (FLAME, true));
    }
    Ok(())
}

#[test]
fn a_lamps_halo_is_an_unlit_glow() -> Result {
    let mut game = night_street::game().test_in(Street::default())?;
    for _ in 0..5 * 30 {
        step(&mut game)?;
    }
    let halos: Vec<_> = game
        .find::<With<Sprite>>()
        .into_iter()
        .filter_map(|entity| game.screen().sprite_look(entity))
        .filter(|look| look.asset == HALO)
        .collect();
    assert!(!halos.is_empty(), "the first lamp is lit and has its halo");
    assert!(halos.iter().all(|look| look.unlit && look.glow >= 1.0));
    Ok(())
}

#[test]
fn the_cost_arms_light_the_street_with_their_count_of_lights_or_not_at_all() -> Result {
    for count in [1, 16, 256] {
        let mut game = night_street::game().test_in(Lit { lights: count })?;
        step(&mut game)?;
        let lights = game.screen().lights();
        assert_eq!(lights.len(), count as usize);
        assert!(
            lights
                .iter()
                .all(|light| (light.radius - 4.0).abs() < 1e-6 && light.cone.is_none())
        );
    }
    let mut game = night_street::game().test_in(Unlit::default())?;
    step(&mut game)?;
    assert_eq!(game.screen().ambient(), None, "the arm that is not lit");
    assert_eq!(game.screen().lights().len(), 0);
    Ok(())
}
