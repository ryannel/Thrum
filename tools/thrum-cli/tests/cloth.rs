//! The cloak of the template's person: cooked from its glTF, worn by somebody a rule moves and read
//! as a test reads it, with no window.
use thrum::{ClothLook, ClothPart, TestGame, prelude::*};

use crate::figures::{
    game,
    rules::{PERSON, Walk, Walker},
};

const CLOAK: ClothPart = ClothPart::new("person", "Cloak");

/// The cloak of the hero in a picture at the last tick.
fn look(game: &mut TestGame, hero: Entity) -> Result<ClothLook> {
    game.screen().picture(true)?;
    Ok(game.screen().cloth(hero, CLOAK).expect("the hero wears it"))
}

/// Go this way for so many ticks, looking at each.
fn go(game: &mut TestGame, ticks: usize, way: Vec2) -> Result<ClothLook> {
    let hero = game.single::<With<Walker>>()?;
    let mut last = None;
    for _ in 0..ticks {
        game.steer(Walk::GO, way);
        game.step()?;
        let cloak = look(game, hero)?;
        assert!(cloak.inside < 0.01, "{cloak:?}");
        last = Some(cloak);
    }
    Ok(last.expect("a tick"))
}

/// How far behind somebody who runs to the right the cloak's hem is, and how high.
fn hem(game: &TestGame, cloak: &ClothLook) -> Result<[f32; 2]> {
    let hero = game.single::<With<Walker>>()?;
    let [x, y, _] = game.get::<Transform3d>(hero)?.position.f32();
    Ok([x - cloak.lowest[0], cloak.lowest[1] - y])
}

#[test]
fn the_cloak_stays_out_of_the_legs() -> Result {
    let mut game = game().test()?;
    for way in [vec2(0, 1), vec2(1, 0), vec2(-1, -1), vec2(0, 0)] {
        go(&mut game, 60, way)?;
    }
    let hero = game.single::<With<Walker>>()?;
    for tick in 0..60 {
        if tick == 5 {
            game.press(Walk::JUMP);
        }
        game.step()?;
        let cloak = look(&mut game, hero)?;
        assert!(cloak.inside < 0.01, "a jump, tick {tick}: {cloak:?}");
    }
    Ok(())
}

/// The limits that the book's example gives a game: they hold with room to spare while the hero is
/// turned right about three times a second.
#[test]
fn the_cloak_keeps_the_limits_of_the_book_in_quick_turns() -> Result {
    let mut game = game().test()?;
    let hero = game.single::<With<Walker>>()?;
    for tick in 0..180 {
        let way = if tick / 20 % 2 == 0 { -1 } else { 1 };
        game.steer(Walk::GO, vec2(way, 0));
        game.step()?;
        let cloak = look(&mut game, hero)?;
        assert!(cloak.inside < 0.02, "tick {tick}: {cloak:?}");
        assert!(cloak.stretch < 0.2, "tick {tick}: {cloak:?}");
    }
    Ok(())
}

/// It lifts behind somebody who runs, and hangs again when they have stood for a while.
#[test]
fn the_cloak_streams_and_settles() -> Result {
    let mut game = game().test()?;
    let stood = go(&mut game, 60, vec2(0, 0))?;
    let hung = hem(&game, &stood)?;
    let ran = go(&mut game, 90, vec2(1, 0))?;
    let [behind, _] = hem(&game, &ran)?;
    assert!(behind > 0.3, "{hung:?}, then {ran:?}");
    go(&mut game, 240, vec2(0, 0))?;
    let rests = go(&mut game, 1, vec2(0, 0))?;
    let later = go(&mut game, 1, vec2(0, 0))?;
    let moved = (0..3).map(|axis| (rests.lowest[axis] - later.lowest[axis]).abs());
    assert!(
        moved.fold(0.0, f32::max) < 0.002,
        "{rests:?}, then {later:?}"
    );
    Ok(())
}

#[test]
fn the_same_cloak_however_many_pictures_were_drawn() -> Result {
    let looks = [1, 3, 8].map(|every| -> Result<ClothLook> {
        let mut game = game().test()?;
        let hero = game.single::<With<Walker>>()?;
        for tick in 0..96 {
            let way = if tick < 48 { vec2(0, 1) } else { vec2(-1, 0) };
            game.steer(Walk::GO, way);
            game.step()?;
            if tick % every == every - 1 {
                game.screen().picture(true)?;
            }
        }
        look(&mut game, hero)
    });
    let [often, seldom, hardly] = looks;
    let often = often?;
    assert_eq!(often, seldom?);
    assert_eq!(often, hardly?);
    Ok(())
}

/// Pictures go on while the rules wait, and the cloth waits with the rules.
#[test]
fn the_cloak_holds_still_while_the_rules_do() -> Result {
    let mut game = game().test()?;
    let ran = go(&mut game, 70, vec2(1, 0))?;
    let hero = game.single::<With<Walker>>()?;
    for _ in 0..30 {
        assert_eq!(look(&mut game, hero)?, ran);
    }
    // It goes on from there.
    let on = go(&mut game, 1, vec2(1, 0))?;
    let [before, after] = [hem(&game, &ran)?[1], hem(&game, &on)?[1]];
    assert!((before - after).abs() < 0.03, "{ran:?}, then {on:?}");
    Ok(())
}

/// It hangs there as it hung here, and streams on.
#[test]
fn the_cloak_goes_along_when_its_wearer_is_put_elsewhere() -> Result {
    let mut game = game().test()?;
    let ran = go(&mut game, 70, vec2(1, 0))?;
    let hero = game.single::<With<Walker>>()?;
    let from = game.get::<Transform3d>(hero)?.position;
    let hung = hem(&game, &ran)?;
    game.press(Walk::HOP);
    game.step()?;
    let put = look(&mut game, hero)?;
    let there = hem(&game, &put)?;
    let moved = (there[0] - hung[0]).hypot(there[1] - hung[1]);
    assert!(moved < 0.002, "by {moved} m to {put:?}");
    let on = go(&mut game, 30, vec2(1, 0))?;
    assert!(hem(&game, &on)?[0] > 0.3, "it streams on: {on:?}");
    let there = game.get::<Transform3d>(hero)?.position;
    assert!(there.x < from.x - 30, "{from:?} to {there:?}");
    Ok(())
}

#[test]
fn only_a_model_with_a_cloak_has_one() -> Result {
    let mut game = game().test()?;
    let hero = game.single::<With<Walker>>()?;
    assert!(game.screen().cloth(hero, CLOAK).is_none(), "no picture yet");
    go(&mut game, 5, vec2(0, 1))?;
    assert!(
        game.screen()
            .cloth(hero, ClothPart::new("person", "Scarf"))
            .is_none()
    );
    assert!(
        game.screen()
            .cloth(hero, ClothPart::new("queen", "Cloak"))
            .is_none()
    );
    game.set(hero, Model::cuboid(1, 1, 2))?;
    game.step_for(seconds(0.1))?;
    game.screen().picture(true)?;
    assert!(game.screen().cloth(hero, CLOAK).is_none());
    game.set(hero, Model::new(PERSON))?;
    go(&mut game, 5, vec2(0, 1))?;
    Ok(())
}
