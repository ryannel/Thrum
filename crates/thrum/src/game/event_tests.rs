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

const YELL: SoundAsset = SoundAsset::new("yell");

#[derive(Event)]
struct Died;

#[derive(crate::Scene, Default)]
struct Yard;

#[derive(crate::Scene, Default)]
struct Over;

/// How many ticks in somebody dies, and how many in the game goes on elsewhere.
#[derive(Resource)]
struct Fate {
    dies: u64,
    goes: u64,
    again: bool,
}

#[derive(LocalActions)]
struct Hands {
    #[bind(Key::Space)]
    wave: Button,
}

fn stand(mut entities: Entities<'_>) {
    let cart = entities.spawn((Transform2d::at(5, 0),));
    let hammer = entities.spawn((Transform2d::ORIGIN, Hammer));
    let place = Transform2d::at(1, 0);
    entities.attach(hammer).to(cart).keep_local(place);
}

#[expect(clippy::needless_pass_by_value, reason = "rules do so too")]
fn end(tick: Tick, fate: Res<'_, Fate>, mut died: Emit<'_, Died>, mut scenes: Scenes<'_>) {
    if tick.number() == TickNumber(fate.dies) {
        died.send(Died);
    }
    if tick.number() == TickNumber(fate.goes) {
        if fate.again {
            scenes.go_to(Yard);
        } else {
            scenes.go_to(Over);
        }
    }
}

/// Which scene's function ran, how many deaths it read, where it found the hammer, and whether the
/// player had just pressed the button.
type Told = Arc<Mutex<Vec<(&'static str, usize, Option<f32>, bool)>>>;

fn tell<S: crate::SceneType>(scene: &mut Scene<S>, told: &Told, name: &'static str) {
    let told = Arc::clone(told);
    scene.each_frame(
        move |died: Events<'_, Died>,
              hammers: Query<'_, &Pose2d, With<Hammer>>,
              hands: MyInput<'_, Hands>,
              mut audio: Audio<'_>,
              mut request: Request<'_>| {
            let count = died.read().count();
            if count > 0 {
                audio.play(YELL);
                let _ = request.scene(Yard);
            }
            let at = hammers.iter().next().map(|at| at.position[0]);
            let mut told = told.lock().unwrap();
            told.push((name, count, at, hands.wave.pressed));
        },
    );
}

fn ending(told: &Told, fate: Fate) -> Game {
    let (yard, over) = (Arc::clone(told), Arc::clone(told));
    Game::new("Ending")
        .resource(fate)
        .scene(move |scene: &mut Scene<Yard>| {
            scene.accepts::<Yard>();
            scene.on_enter(stand);
            scene.rules(end);
            tell(scene, &yard, "yard");
        })
        .scene(move |scene: &mut Scene<Over>| tell(scene, &over, "over"))
}

/// The scene that is left reads what its last tick told, wherever in the tick its last picture was, and
/// finds its world as that tick left it.
#[test]
fn the_last_tick_of_a_scene_is_told_once_by_that_scene() -> Result {
    for again in [false, true] {
        for alphas in [&[0.0_f32][..], &[0.0, 0.5], &[0.3], &[0.1, 0.6], &[1.0]] {
            let told = Told::default();
            let fate = Fate {
                dies: 3,
                goes: 4,
                again,
            };
            let mut game = ending(&told, fate).test()?;
            for tick in 1..=4 {
                if tick == 4 {
                    game.screen().key(Key::Space, true);
                }
                game.step()?;
                for &alpha in alphas {
                    game.draw_sample(1.0 / 240.0, Some(alpha), None)?;
                }
            }
            let told = told.lock().unwrap().clone();
            // The new scene is not asked for a second time.
            assert_eq!(game.authority.state.scene_entry, 2);
            let deaths: Vec<_> = told.iter().filter(|(_, died, ..)| *died > 0).collect();
            assert_eq!(
                deaths,
                [&("yard", 1, Some(6.0), false)],
                "{alphas:?}: {told:?}"
            );
            // The press after that scene's last picture is for the new one's first.
            let waved: Vec<_> = told.iter().filter(|(.., waved)| *waved).collect();
            assert_eq!(waved.len(), 1, "{alphas:?}: {told:?}");
            assert_eq!(game.screen().sounds().len(), 1, "{alphas:?}");
            // Where the game goes is no longer the old scene's to say.
            assert!(game.screen.requested_scene.get_mut().is_none());
        }
    }
    Ok(())
}

/// A test that changes the scene between two ticks leaves nothing unsaid either.
#[test]
fn a_scene_left_between_ticks_tells_its_last_tick() -> Result {
    let told = Told::default();
    let fate = Fate {
        dies: 3,
        goes: 99,
        again: false,
    };
    let mut game = ending(&told, fate).test()?;
    for _ in 0..3 {
        game.step()?;
        game.draw_sample(1.0 / 240.0, Some(0.5), None)?;
    }
    game.go_to(Over)?;
    assert!(game.publish_screen_page(), "a host does so before it draws");
    game.draw_sample(1.0 / 240.0, Some(0.5), None)?;
    let told = told.lock().unwrap().clone();
    assert_eq!(told[told.len() - 2], ("yard", 1, Some(6.0), false));
    assert_eq!(told[told.len() - 1], ("over", 0, None, false));
    Ok(())
}
