//! When a host's pictures read what a tick told, against where they draw what moved in it.
use std::sync::{Arc, Mutex};

use crate::{Result, TestGame, prelude::*};

#[derive(Component)]
struct Hammer;

/// The hammer reached the anvil.
#[derive(Event)]
struct Struck;

/// The button let the hammer go.
#[derive(Event)]
struct Pressed;

#[derive(Actions)]
struct Forge {
    #[bind(Key::Space)]
    drop: Button,
}

fn set_up(mut entities: Entities<'_>) {
    entities.spawn((Transform2d::ORIGIN, Hammer));
}

#[expect(clippy::needless_pass_by_value, reason = "rules do so too")]
fn swing(
    input: Inputs<'_, Forge>,
    mut hammers: Query<'_, &mut Transform2d, With<Hammer>>,
    mut pressed: Emit<'_, Pressed>,
) {
    if input.any(|forge| forge.drop.pressed) {
        pressed.send(Pressed);
        for at in &mut hammers {
            at.position.y = num(2.0);
        }
    }
}

/// It falls by one in each tick, and lands in the second after it was let go.
fn fall(mut hammers: Query<'_, &mut Transform2d, With<Hammer>>, mut struck: Emit<'_, Struck>) {
    for at in &mut hammers {
        if at.position.y > Num::ZERO {
            at.position.y -= num(1.0);
            if at.position.y == Num::ZERO {
                struck.send(Struck);
            }
        }
    }
}

/// What one picture read, and how high it drew the hammer.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Seen {
    pressed: usize,
    struck: usize,
    height: f32,
}

type Log = Arc<Mutex<Vec<Seen>>>;

fn forge(log: &Log) -> Game {
    let log = Arc::clone(log);
    let rules = crate::RulesModule::declared(
        module_path!(),
        "crate::game::event_tests",
        Some("forge"),
        None,
        (None, None, "thrum", None),
    );
    Game::new("Forge")
        .add(rules)
        .scene(move |scene: &mut Scene| {
            let log = Arc::clone(&log);
            scene.on_enter(set_up);
            scene.rules((swing, fall));
            scene.each_frame(
                move |hammers: Query<'_, &Pose2d, With<Hammer>>,
                      pressed: Events<'_, Pressed>,
                      struck: Events<'_, Struck>| {
                    log.lock().unwrap().push(Seen {
                        pressed: pressed.read().count(),
                        struck: struck.read().count(),
                        height: hammers.iter().next().unwrap().position[1],
                    });
                },
            );
        })
}

/// The pictures of a display that shows `alphas` of each tick, for four ticks from the press on.
fn pictures(game: &mut TestGame, alphas: &[f32]) -> Result {
    game.press(Forge::DROP);
    for _ in 0..4 {
        game.step()?;
        for &alpha in alphas {
            game.draw_sample(1.0 / 240.0, Some(alpha), None)?;
        }
    }
    Ok(())
}

#[test]
fn a_blow_is_told_when_the_picture_lands_it_and_a_press_at_once() -> Result {
    // A display in step with the ticks, faster ones, and one whose pictures fall between.
    for alphas in [&[0.0_f32][..], &[0.0, 0.5], &[0.1, 0.35, 0.6, 0.85], &[0.7]] {
        let log = Log::default();
        let mut game = forge(&log).test()?;
        pictures(&mut game, alphas)?;
        let seen = log.lock().unwrap().clone();
        assert_eq!(seen[0].pressed, 1, "{alphas:?}: {seen:?}");
        let told = seen.iter().position(|picture| picture.struck > 0).unwrap();
        // The first picture that has it on the anvil, and not the one before.
        assert!(seen[told].height.abs() < 1e-6, "{alphas:?}: {seen:?}");
        assert!(seen[told - 1].height > 0.0, "{alphas:?}: {seen:?}");
        let all: (usize, usize) = seen.iter().fold((0, 0), |(pressed, struck), picture| {
            (pressed + picture.pressed, struck + picture.struck)
        });
        assert_eq!(all, (1, 1), "{alphas:?}: {seen:?}");
    }
    Ok(())
}

/// A replay's pictures are its own, and each tells what it shows as the window's did.
#[test]
fn a_replay_tells_them_as_the_game_did() -> Result {
    let (played, again) = (Log::default(), Log::default());
    let mut game = forge(&played).test()?;
    game.start_recording()?;
    pictures(&mut game, &[0.0, 0.5])?;
    let run = game.finish_recording().expect("four ticks");
    let mut replay = forge(&again).open_recording(run)?;
    while replay.playback.is_some() {
        replay.replay_commit()?;
        for alpha in [0.0, 0.5] {
            replay.draw_sample(1.0 / 240.0, Some(alpha), None)?;
        }
    }
    let played = played.lock().unwrap();
    assert!(played.iter().any(|picture| picture.struck == 1));
    assert_eq!(*played, *again.lock().unwrap());
    Ok(())
}

/// A pause shows the end of its tick, and the clock goes on from where it was.
#[test]
fn a_pause_part_way_through_a_tick_tells_it_once() -> Result {
    let log = Log::default();
    let mut game = forge(&log).test()?;
    game.press(Forge::DROP);
    game.step_ticks(2)?;
    for alpha in [0.4, 1.0, 0.4, 0.9] {
        game.draw_sample(0.0, Some(alpha), None)?;
    }
    game.step()?;
    game.draw_sample(0.0, Some(0.0), None)?;
    let struck: Vec<_> = log.lock().unwrap().iter().map(|seen| seen.struck).collect();
    assert_eq!(struck, [0, 1, 0, 0, 0]);
    Ok(())
}
