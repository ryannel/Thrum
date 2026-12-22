//! The night street's light, read through the test screen with no window.

use night_street::rules::{Beam, Effects, Figure, Flame, LAMPS, Lit, Street, Unlit, VIEW};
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

/// Rain falls over every part of the view from the first picture on, through both gusts, and
/// no drop is born or dies inside the view.
#[test]
fn the_rain_fills_the_view_evenly_through_both_gusts() -> Result {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut game = night_street::game()
        .test_setup()
        .__effects_dir(&assets)
        .start()?;
    game.go_to(Effects::default())?;
    step(&mut game)?;
    game.screen().picture(true)?;
    let half = [VIEW[0] / 2.0, VIEW[1] / 2.0];
    for second in 0..20 {
        let [cx, cy] = game.screen().camera2d().centre();
        let mut cells = [[0_u32; 3]; 6];
        for drop in game.screen().particles() {
            let [x, y] = [drop.at[0] - cx + half[0], drop.at[1] - cy + half[1]];
            let inside = x > 0.0 && x < 2.0 * half[0] && y > 0.0 && y < 2.0 * half[1];
            // The drops are the only particles that live 0.96 seconds.
            if inside && (drop.life - 0.96).abs() < 1e-3 {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a cell's index inside the view"
                )]
                let (column, row) = ((x / 5.0) as usize, (y / 5.625) as usize);
                cells[column.min(5)][row.min(2)] += 1;
                if second > 0 {
                    let left = drop.life - drop.age;
                    assert!(
                        drop.age > 0.05 || y > 2.0 * half[1] - 1.0,
                        "born in view: {drop:?}"
                    );
                    assert!(left > 0.02 || y < 1.0, "dies in view: {drop:?}");
                }
            }
        }
        for (column, rows) in cells.iter().enumerate() {
            for (row, &count) in rows.iter().enumerate() {
                assert!(
                    (12..=60).contains(&count),
                    "{second} s, cell {column},{row}: {count}"
                );
            }
        }
        for _ in 0..30 {
            step(&mut game)?;
        }
    }
    assert_eq!(game.screen().skipped_particles(), 0);
    Ok(())
}
