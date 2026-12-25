//! A save leaves somebody in the middle of a stride as he was: the same feet on the ground, and the
//! cloak in the same folds.
use thrum::{ClothLook, ClothPart, FigureLook, TestGame, prelude::*};

use super::{Walk, Walker, game};

const CLOAK: ClothPart = ClothPart::new("person", "Cloak");

fn look(game: &mut TestGame) -> Result<(FigureLook, ClothLook)> {
    let hero = game.single::<With<Walker>>()?;
    let mut screen = game.screen();
    screen.picture(true)?;
    let figure = screen.figure(hero).expect("the person walks");
    Ok((figure, screen.cloth(hero, CLOAK).expect("he wears it")))
}

/// Run and turn, and then let go for `stop` ticks, so that the cloak still flies.
fn run(game: &mut TestGame, stop: u16) -> Result<(FigureLook, ClothLook)> {
    for tick in 0..40 + stop {
        let way = match tick {
            0..20 => vec2(0, 1),
            20..40 => vec2(1, 0),
            _ => Vec2::ZERO,
        };
        game.steer(Walk::GO, way);
        game.step()?;
        look(game)?;
    }
    look(game)
}

#[test]
fn a_save_finds_somebody_in_the_same_stride_and_his_cloak_in_the_same_folds() -> Result {
    let mut before = game().test()?;
    let was = run(&mut before, 4)?;
    // Two ticks that no picture has shown go over with the rest, and then the tool holds the game.
    before.step_ticks(2)?;
    before.pause();
    before.step()?;
    let save = |before: &TestGame| -> Result<TestGame> {
        let handoff = before.__take_reload_handoff()?;
        let (after, kept, refusal, ..) = game().__start_for_reload(&handoff)?;
        assert!(kept, "{refusal:?}");
        Ok(after)
    };
    let mut anew = save(&before)?;
    let mut after = save(&before)?;
    after.__walk_on_from(&before);
    let stood = look(&mut before)?;
    assert_ne!(stood, was, "he still moves");
    assert_ne!(look(&mut anew)?, stood, "a body made anew stands");
    assert_eq!(look(&mut after)?, stood);
    // A second save of the same moment, which has shown a picture since the first.
    let mut again = save(&after)?;
    again.__walk_on_from(&after);
    assert_eq!(look(&mut again)?, stood);
    for game in [&mut before, &mut again] {
        game.unpause();
    }
    for tick in 0..30 {
        for game in [&mut before, &mut again] {
            game.steer(Walk::GO, vec2(-1, 0));
            game.step()?;
        }
        assert_eq!(
            look(&mut again)?,
            look(&mut before)?,
            "tick {tick} after it"
        );
    }
    Ok(())
}
