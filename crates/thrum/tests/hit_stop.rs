//! A blow that stops the world for a moment: rules, timers and pictures stand still, and what the
//! screen shows by itself goes on.
use std::sync::{Arc, Mutex};

use thrum::{TestGame, prelude::*};

const LAYER: Layer = Layer::new("ground");
/// The hammer lands in this tick, and the six after it stand still.
const LANDS: u64 = 10;
const HELD: u64 = 6;

#[derive(Actions)]
struct Walk {
    #[bind(Key::Space)]
    jump: Button,
}

#[derive(Component)]
struct Fighter {
    jumps: u32,
}

#[derive(Resource, Default)]
struct Swing {
    ticks: u64,
    ready: Cooldown,
    left: Seconds,
}

#[derive(Event)]
struct Landed;

#[derive(Command)]
struct Taunt;

#[derive(Resource, Default)]
struct Taunts(u32);

mod rules {
    use super::*;

    pub(super) fn fighter() -> impl Spawn {
        (Transform2d::at(0, 0), Fighter { jumps: 0 })
    }

    pub(super) fn floor(mut level: LevelMut2d<'_>) {
        level.add_rect(Rect::new(vec2(-1, -1), vec2(1, 0)), LAYER);
    }

    pub(super) fn jump(fighter: &mut Fighter, at: &mut Transform2d, walk: &Walk) {
        fighter.jumps += u32::from(walk.jump.pressed);
        at.position.x += num(0.25);
    }

    pub(super) fn swing(
        tick: Tick,
        mut swing: ResMut<'_, Swing>,
        mut landed: Emit<'_, Landed>,
        mut stop: HitStop<'_>,
    ) {
        if swing.ticks == 0 {
            swing.ready = Cooldown::ready_after(tick, seconds(1));
        }
        swing.ticks += 1;
        swing.left = swing.ready.left(tick);
        if tick.number() == Tick::test(LANDS).number() {
            landed.send(Landed);
            stop.hold(seconds(0.02));
            stop.hold(seconds(0.1));
        }
    }

    /// It asks for too long a stop.
    pub(super) fn endless(mut stop: HitStop<'_>, tick: Tick) {
        if tick.number() == Tick::test(2).number() {
            stop.hold(seconds(40));
        }
    }

    pub(super) fn taunts(mut commands: Commands<'_, Taunt>, mut taunts: ResMut<'_, Taunts>) {
        for _ in commands.read() {
            taunts.0 += 1;
        }
    }
}

fn arena(scene: &mut Scene) {
    scene.level_shapes(4);
    scene.players().spawn(rules::fighter).control(rules::jump);
    scene.rules((rules::swing, rules::taunts.even_when_paused()));
    scene.on_enter(rules::floor);
}

fn game() -> Game {
    Game::new("Hammer")
        .add(thrum::RulesModule::declared(
            module_path!(),
            "crate::hit_stop::rules",
            Some("hit-stop"),
            None,
            (None, None, "it", None),
        ))
        .multiplayer(Multiplayer::players(1..=4))
        .resource(Swing::default())
        .resource(Taunts::default())
        .scene(arena)
}

fn jumps(game: &TestGame) -> Result<u32> {
    Ok(game.get::<Fighter>(game.character(Player::FIRST)?)?.jumps)
}

#[test]
fn a_blow_holds_the_rules_and_their_timers_for_as_long_as_it_says() -> Result {
    let mut game = game().test()?;
    game.step_ticks(LANDS)?;
    let struck = game.resource::<Swing>()?;
    assert_eq!(struck.ticks, LANDS, "the tick that lands the blow runs");
    let at = game.get::<Transform2d>(game.character(Player::FIRST)?)?;
    for _ in 0..HELD {
        game.step()?;
        assert_eq!(game.resource::<Swing>()?, struck);
        assert_eq!(game.get::<Transform2d>(game.character(Player::FIRST)?)?, at);
    }
    game.step()?;
    let after = game.resource::<Swing>()?;
    assert_eq!(after.ticks, LANDS + 1);
    assert!(struck.left.num() - after.left.num() < num(2.0) / 60);
    Ok(())
}

#[test]
fn a_hold_ends_by_itself_and_never_lasts_more_than_half_a_second() -> Result {
    let mut game = Game::new("Endless")
        .resource(Swing::default())
        .scene(|scene: &mut Scene| {
            scene.rules((rules::endless, |mut swing: ResMut<'_, Swing>| {
                swing.ticks += 1;
            }));
        })
        .test()?;
    game.step_ticks(2 + 30)?;
    assert_eq!(game.resource::<Swing>()?.ticks, 2);
    game.step()?;
    assert_eq!(game.resource::<Swing>()?.ticks, 3);
    Ok(())
}

/// The last blow of a fight may leave the scene. The next one owes it nothing, and holds only for
/// a blow of its own.
#[test]
fn a_hold_ends_with_the_scene_that_asked_for_it() -> Result {
    #[derive(Scene)]
    struct Won {
        thud: bool,
    }
    for (thud, waits) in [(false, 0), (true, HELD)] {
        let mut game = Game::new("Last blow")
            .resource(Swing::default())
            .scene(move |scene: &mut Scene| {
                scene.rules(
                    move |tick: Tick, mut stop: HitStop<'_>, mut scenes: Scenes<'_>| {
                        if tick.number() == Tick::test(5).number() {
                            stop.hold(seconds(0.3));
                            scenes.go_to(Won { thud });
                        }
                    },
                );
            })
            .scene(|scene: &mut Scene<Won>| {
                scene.on_enter(|won: Res<'_, Won>, mut stop: HitStop<'_>| {
                    if won.thud {
                        stop.hold(seconds(0.1));
                    }
                });
                scene.rules(|mut swing: ResMut<'_, Swing>| swing.ticks += 1);
            })
            .test()?;
        game.step_ticks(5 + waits)?;
        assert_eq!(game.resource::<Swing>()?.ticks, 0);
        game.step_ticks(3)?;
        assert_eq!(game.resource::<Swing>()?.ticks, 3, "thud: {thud}");
    }
    Ok(())
}

/// The scene's time holds in every picture of a stop at a rate the ticks do not share, and goes on
/// from there. The screen's own time never stops.
#[test]
fn every_picture_of_a_hold_shows_one_moment_and_the_screen_goes_on() -> Result {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let writes = Arc::clone(&seen);
    let mut game = Game::new("Pictures")
        .resource(Swing::default())
        .scene(move |scene: &mut Scene| {
            scene.rules(rules::swing);
            let writes = Arc::clone(&writes);
            scene.each_frame(move |frame: Frame| {
                let time = (frame.in_scene(), frame.seconds());
                writes.lock().unwrap().push(time);
            });
        })
        .test()?;
    // Four pictures to a tick, as a panel at 240 has.
    for _ in 0..LANDS + HELD + 4 {
        for _ in 0..4 {
            game.screen().advance(seconds(1.0 / 240.0))?;
        }
        game.step()?;
    }
    let seen = seen.lock().unwrap();
    for pair in seen.windows(2) {
        assert!(
            pair[1].0 >= pair[0].0,
            "the scene's time went back: {pair:?}"
        );
        assert!(pair[1].0 - pair[0].0 < 0.02, "it jumped: {pair:?}");
        assert!(pair[1].1 > pair[0].1, "the screen's time stood still");
    }
    #[expect(clippy::cast_precision_loss, reason = "a small tick count")]
    let struck = LANDS as f32 / 60.0;
    let still = seen
        .iter()
        .filter(|(scene, _)| (scene - struck).abs() < 1e-5)
        .count();
    assert_eq!(
        still as u64,
        HELD * 4 + 1,
        "the pictures of the hold: {seen:?}"
    );
    Ok(())
}

#[test]
fn a_press_during_a_hold_counts_once_when_the_rules_go_on() -> Result {
    let mut game = game().test()?;
    game.step_ticks(LANDS + 2)?;
    game.press(Walk::JUMP);
    game.step()?;
    let _ = game.send(Taunt);
    game.step()?;
    assert_eq!((jumps(&game)?, game.resource::<Taunts>()?.0), (0, 0));
    game.step_ticks(HELD - 4)?;
    assert_eq!((jumps(&game)?, game.resource::<Taunts>()?.0), (0, 0));
    game.step()?;
    assert_eq!((jumps(&game)?, game.resource::<Taunts>()?.0), (1, 1));
    game.step_ticks(5)?;
    assert_eq!((jumps(&game)?, game.resource::<Taunts>()?.0), (1, 1));
    Ok(())
}

/// A pause in the middle of a hold keeps what is left of it.
#[test]
fn a_pause_does_not_use_up_a_hold() -> Result {
    let mut game = game().test()?;
    game.step_ticks(LANDS + 2)?;
    game.pause();
    game.step_ticks(20)?;
    game.unpause();
    game.step_ticks(HELD - 2)?;
    assert_eq!(game.resource::<Swing>()?.ticks, LANDS);
    game.step()?;
    assert_eq!(game.resource::<Swing>()?.ticks, LANDS + 1);
    Ok(())
}

#[test]
fn a_rewind_and_a_replay_from_inside_a_hold_agree() -> Result {
    let mut game = game().test()?;
    game.start_recording()?;
    game.step_ticks(LANDS + 3)?;
    game.press(Walk::JUMP);
    game.step_ticks(12)?;
    let digest = game.digest();
    let run = game.finish_recording().expect("a recording");
    assert_eq!(self::game().play_run(run)?.digest(), digest);
    // Into the middle of the hold, before the press, and on.
    game.rewind(12)?;
    for _ in 0..12 {
        assert!(game.replay_next()?);
    }
    assert_eq!(game.digest(), digest);
    assert_eq!(jumps(&game)?, 1);
    Ok(())
}

/// A match keeps in step through a hold, and somebody who joins in the middle of one gets it with
/// the world. Its maker is told that a hold suits no match.
#[test]
fn a_match_and_a_late_joiner_stay_in_step_through_a_hold() -> Result {
    let mut table = TestMatch::new(game)?;
    let early = table.join(Link::delayed(seconds(0.03)))?;
    let mut held = 0;
    let mut late = None;
    for _ in 0..90 {
        let before = table.host().resource::<Swing>()?.ticks;
        table.step_for(seconds(1.0 / 60.0))?;
        table.peer(early).screen().advance(seconds(1.0 / 60.0))?;
        if table.host().resource::<Swing>()?.ticks == before && before == LANDS {
            held += 1;
            if held == 2 {
                late = Some(table.join(Link::delayed(seconds(0.03)))?);
            }
        }
    }
    assert!(late.is_some(), "nobody joined in the hold");
    assert!(table.digests_agree());
    let late = table.peer(late.unwrap()).resource::<Swing>()?.ticks;
    assert!(
        late > LANDS,
        "the late joiner's world never went on: {late}"
    );
    Ok(())
}
