//! The sweep scene's effects, read through the test screen with no window.

use std::f32::consts::FRAC_PI_4;

use horde_sweep::rules::{Body, Close, Drawn, Dressed, Figure, Hits, Plain, Sweep};
use horde_sweep::{ARC, MARK, MOTE, MOTES, OVER, RING, TOP, UNDER};
use thrum::prelude::*;

fn figure(game: &thrum::TestGame) -> Entity {
    game.find::<With<Figure>>()[0]
}

#[test]
fn close_counts_hits_on_the_same_tick_as_the_burst() -> Result {
    let mut game = horde_sweep::game().test_in(Close { bodies: 600 })?;
    let mut previous = 0;
    for _ in 0..120 {
        game.step()?;
        game.screen().advance(seconds(1.0 / 30.0))?;
        let hits = game.resource::<Hits>()?.0;
        if hits > previous {
            let motes = game
                .screen()
                .drawn_sprites()
                .iter()
                .filter(|sprite| sprite.look.asset == MOTE)
                .count();
            assert_eq!(motes % MOTES, 0);
            assert_eq!(u32::try_from(motes / MOTES), Ok(hits - previous));
        }
        assert_eq!(game.screen().texts()[0].text, format!("Hits {hits}"));
        previous = hits;
    }
    assert!(previous > 0);
    Ok(())
}

#[test]
fn a_sweep_turns_to_the_heading_fades_and_bursts_motes() -> Result {
    let mut game = horde_sweep::game().test_in(Sweep { bodies: 600 })?;
    let mut faded = Vec::new();
    let mut motes = 0;
    let mut swept_headings = std::collections::BTreeSet::new();
    // Twelve seconds walk all eight headings once; a sweep comes every second.
    for _ in 0..12 * 30 {
        game.step()?;
        game.screen().advance(seconds(1.0 / 30.0))?;
        let heading = game.get::<Figure>(figure(&game))?.heading;
        let drawn = game.screen().drawn_sprites();
        for arc in drawn.iter().filter(|sprite| sprite.look.asset == ARC) {
            assert_eq!(arc.look.layer, OVER);
            #[expect(clippy::cast_precision_loss, reason = "a heading is below eight")]
            let expected = heading as f32 * FRAC_PI_4;
            if (arc.look.turn - expected).abs() < 1e-6 {
                swept_headings.insert(heading);
            }
            faded.push(arc.look.alpha);
        }
        let count = drawn
            .iter()
            .filter(|sprite| sprite.look.asset == MOTE)
            .count();
        assert_eq!(count % MOTES, 0, "every burst has twelve motes");
        motes = motes.max(count);
        assert!(
            drawn
                .iter()
                .any(|s| s.look.asset == RING && s.look.layer == UNDER)
        );
        assert!(
            drawn
                .iter()
                .any(|s| s.look.asset == MARK && s.look.layer == TOP)
        );
    }
    assert_eq!(
        swept_headings.len(),
        8,
        "a sweep at every heading: {swept_headings:?}"
    );
    assert!(faded.iter().any(|&a| a > 0.9) && faded.iter().any(|&a| a < 0.3));
    assert!(motes >= MOTES, "a sweep removed a body and burst its motes");
    assert!(
        game.find::<With<Body>>().len() == 600,
        "fallen bodies are replaced"
    );
    Ok(())
}

#[test]
fn the_figure_squashes_about_its_feet_and_returns() -> Result {
    let mut game = horde_sweep::game().test_in(Sweep { bodies: 50 })?;
    let mut widths = Vec::new();
    for _ in 0..30 {
        game.step()?;
        game.screen().advance(seconds(1.0 / 60.0))?;
        let hero = figure(&game);
        let look = game
            .screen()
            .sprite_look(hero)
            .expect("the figure's sprite");
        assert!(look.scale[0] >= 1.0 && look.scale[1] <= 1.0);
        widths.push(look.scale[0]);
    }
    assert!(widths.iter().any(|&w| w > 1.1) && widths.iter().any(|&w| w < 1.02));
    Ok(())
}

#[test]
fn the_cost_arms_dress_or_draw_every_body() -> Result {
    let mut plain = horde_sweep::game().test_in(Plain { bodies: 500 })?;
    plain.step()?;
    plain.screen().advance(seconds(0.02))?;
    assert_eq!(plain.screen().drawn_sprites(), Vec::new());
    let body = plain.find::<With<Body>>()[0];
    assert_eq!(
        plain.screen().sprite_look(body).expect("a sprite").scale,
        [1.0, 1.0]
    );

    let mut dressed = horde_sweep::game().test_in(Dressed { bodies: 500 })?;
    dressed.step()?;
    dressed.screen().advance(seconds(0.02))?;
    for body in dressed.find::<With<Body>>() {
        let look = dressed.screen().sprite_look(body).expect("a sprite");
        assert_eq!(
            (look.scale, look.flip_x, look.flip_y, look.alpha),
            ([1.25, 0.8], true, true, 0.5)
        );
    }

    let mut drawn = horde_sweep::game().test_in(Drawn { bodies: 500 })?;
    drawn.step()?;
    drawn.screen().advance(seconds(0.02))?;
    assert_eq!(drawn.screen().drawn_sprites().len(), 500);
    let body = drawn.find::<With<Body>>()[0];
    assert!(drawn.screen().sprite_look(body).is_none());
    Ok(())
}
