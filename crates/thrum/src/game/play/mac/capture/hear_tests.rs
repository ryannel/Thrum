//! A recording is heard to its end, also one that a tool made of a game it held.

use super::{Hosted, hear};
use crate::{Recording, RulesModule, game::assets::Assets, prelude::*};

const HUM: SoundAsset = SoundAsset::new("sounds/hum");
const TICK: SoundAsset = SoundAsset::new("sounds/tick");

fn hums(mut entities: Entities<'_>) {
    entities.spawn((Sound::looping(HUM),));
}

fn game() -> Game {
    Game::new("Hall")
        .add(RulesModule::declared(
            module_path!(),
            "crate::game::play::mac::capture::hear_tests",
            Some("hall"),
            None,
            (None, None, "thrum", None),
        ))
        .scene(|scene: &mut Scene| {
            scene.on_enter(hums);
            let mut pictures = 0;
            scene.each_frame(move |mut audio: Audio<'_>| {
                pictures += 1;
                if pictures == 40 {
                    audio.play(TICK);
                }
            });
        })
}

/// The game that plays a recording, with its sounds.
fn replayed(run: Recording) -> Result<Hosted> {
    let mut game = game().open_recording(run)?;
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sound");
    let sounds = ["hum", "tick"].map(|name| {
        let bytes = std::fs::read(folder.join(format!("sounds-{name}.sound")));
        (format!("sounds/{name}"), bytes.expect("a cooked fixture"))
    });
    game.__listen_to(sounds.into())?;
    // Its pictures are the host's.
    game.listening = false;
    Hosted::new(game, Assets::default(), None)
}

#[test]
fn a_take_of_a_held_game_is_heard_to_its_end() -> Result {
    let mut played = game().start_for_tool(None, None)?;
    played.screen.tool_hold = Some(false);
    played.pause();
    played.step()?;
    let start = played.__take_reload_handoff()?;
    played.start_recording()?;
    played.dev_step(90)?;
    let run = played.finish_recording().expect("a turn");
    let run = run.__starting_from(&start)?;

    let scratch = thrum_test_support::Scratch::new("hear-take");
    let file = scratch.path().join("heard.wav");
    hear(replayed(run)?, &file, None, true, [320, 180]).expect("it ends");
    let report = thrum_hearing::wav::report(&std::fs::read(file).expect("the sound"));
    let report = report.expect("a report");
    assert!((report.seconds - 1.5).abs() < 0.05, "{report}");
    // Nobody paused the turn, so its loop sounds from the first tick to the last.
    let hum = report.sounds.iter().find(|own| own.name == "sounds/hum");
    assert!(hum.is_some_and(|own| own.seconds > 1.4), "{report}");
    let tick = report.sounds.iter().find(|own| own.name == "sounds/tick");
    let at = tick.expect("it was played").plays[0].from;
    assert!((at - 40.0 / 60.0).abs() < 0.05, "{report}");
    Ok(())
}

/// A run that is to last as long as its recording and commits no tick is refused, and not waited for.
#[test]
fn a_recording_that_stands_still_is_an_error() -> Result {
    let mut paused = game().start_for_tool(None, None)?;
    paused.pause();
    paused.step()?;
    let hosted = Hosted::new(paused, Assets::default(), None)?;
    let file = std::path::Path::new("never-written.wav");
    let refused = hear(hosted, file, None, true, [320, 180]).expect_err("it never ends");
    assert!(
        refused.to_string().contains("stopped at tick 1"),
        "{refused}"
    );
    Ok(())
}
