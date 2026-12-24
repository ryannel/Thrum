use crate::{Recording, RulesModule, TestGame, prelude::*};

/// What both editions of the rules write, so that one's world fits the other.
#[derive(Resource, Default)]
struct Climb {
    height: i32,
    jumps: i32,
    held: i32,
    turned: Num,
}

/// The rules a turn was recorded under.
mod first {
    use super::Climb;
    use crate::prelude::*;

    #[derive(Actions)]
    pub(super) struct Steer {
        #[bind(Key::S)]
        pub(super) brake: Button,
        #[bind(Key::Space)]
        pub(super) jump: Button,
        #[bind(Keys::A_D)]
        pub(super) turn: Axis,
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "SDK rule parameters are passed by value"
    )]
    pub(super) fn climb(steer: Inputs<'_, Steer>, mut climb: ResMut<'_, Climb>) {
        let steer = steer.of(Player::FIRST);
        climb.height += 2 * i32::from(steer.jump.pressed);
        climb.jumps += i32::from(steer.jump.pressed);
        climb.held += i32::from(steer.jump.held);
        climb.turned += *steer.turn;
    }
}

/// The same rules after an edit: a jump goes higher, one action went and another came.
mod edited {
    use super::Climb;
    use crate::prelude::*;

    #[derive(Actions)]
    pub(super) struct Steer {
        #[bind(Keys::A_D)]
        pub(super) turn: Axis,
        #[bind(Key::F)]
        pub(super) dash: Button,
        #[bind(Key::Space)]
        pub(super) jump: Button,
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "SDK rule parameters are passed by value"
    )]
    pub(super) fn climb(steer: Inputs<'_, Steer>, mut climb: ResMut<'_, Climb>) {
        let steer = steer.of(Player::FIRST);
        climb.height += 3 * i32::from(steer.jump.pressed) + 100 * i32::from(steer.dash.pressed);
        climb.jumps += i32::from(steer.jump.pressed);
        climb.held += i32::from(steer.jump.held);
        climb.turned += *steer.turn;
    }
}

const fn declared(path: &'static str, digest: &'static str) -> RulesModule {
    RulesModule::declared(
        module_path!(),
        path,
        Some(digest),
        None,
        (None, None, "thrum-engine", None),
    )
}

fn game() -> Game {
    let module = "crate::game::recording::carried::tests::first";
    Game::new("Climb")
        .add(declared(module, "first"))
        .resource(Climb::default())
        .scene(|scene: &mut Scene| scene.rules(first::climb))
}

fn edited() -> Game {
    let module = "crate::game::recording::carried::tests::edited";
    Game::new("Climb")
        .add(declared(module, "edited"))
        .resource(Climb::default())
        .scene(|scene: &mut Scene| scene.rules(edited::climb))
}

/// Ten ticks from the middle of a play: a jump at once, one more, a turn and, at last, the brake.
fn turn() -> Recording {
    use first::Steer;
    let mut game = game().test().expect("a game");
    for _ in 0..3 {
        game.press(Steer::JUMP);
        game.step().expect("a tick");
    }
    game.start_recording().expect("a recording");
    for tick in 0..10 {
        if [0, 4].contains(&tick) {
            game.press(Steer::JUMP);
        }
        if tick == 5 {
            game.hold(Steer::JUMP);
        }
        game.steer(Steer::TURN, i32::from(tick > 6));
        if tick == 9 {
            game.press(Steer::BRAKE);
        }
        game.step().expect("a tick");
    }
    let climb = game.resource::<Climb>().expect("a climb");
    assert_eq!((climb.height, climb.jumps, climb.held), (12, 6, 10));
    game.finish_recording().expect("a recorded turn")
}

fn climbed(game: &TestGame) -> (u64, i32, i32, i32, Num) {
    let climb = game.resource::<Climb>().expect("a climb");
    (
        game.committed_tick(),
        climb.height,
        climb.jumps,
        climb.held,
        climb.turned,
    )
}

#[test]
fn a_turn_goes_on_under_rules_that_were_edited_since() -> Result {
    let mut game = edited().carry(turn())?;
    // The world of the old rules, though the actions in it are not the ones these rules declare.
    assert_eq!(climbed(&game), (3, 6, 3, 3, num(0.0)));
    let status = game.carried_status().expect("a turn");
    assert_eq!(status["world"], "kept", "{status}");
    assert_eq!(status["same_rules"], false);
    assert!(game.carry_waits());

    game.dev_step(9)?;
    assert_eq!(climbed(&game), (12, 15, 6, 9, num(2.0)));
    assert_eq!(
        game.carried_status().expect("a turn")["left_out"],
        serde_json::json!([])
    );
    game.dev_step(1)?;
    let status = game.carried_status().expect("a turn");
    assert_eq!(
        status["left_out"],
        serde_json::json!(["these rules have no action Steer.brake, from tick 13"])
    );
    // The first jump already takes the world elsewhere.
    assert_eq!(status["parted_from_recording"], 4);
    assert!(!game.is_carrying());
    // The turn is over, and the world stands under the tool's own pause.
    assert!(game.authority.state.paused());
    assert_eq!(climbed(&game).1, 15);
    Ok(())
}

#[test]
fn a_turn_under_its_own_rules_makes_its_own_world_again() -> Result {
    let run = turn();
    let digests: Vec<_> = run.digests().collect();
    let mut game = game().carry(run)?;
    for (tick, digest) in digests {
        while game.committed_tick() < tick {
            game.dev_step(1)?;
        }
        if tick < 13 {
            assert_eq!(game.digest(), digest, "at tick {tick}");
        }
    }
    let status = game.carried_status().expect("a turn");
    assert_eq!(status["same_rules"], true);
    assert_eq!(status["parted_from_recording"], serde_json::Value::Null);
    assert_eq!(status["played"], 10);
    Ok(())
}

#[test]
fn a_replay_reads_moved_actions_by_name_and_refuses_one_that_went() {
    let mut run = turn();
    run.truncate(12);
    let played = edited()
        .play_run(run)
        .expect("the brake was not worked yet");
    assert_eq!(climbed(&played), (12, 15, 6, 9, num(2.0)));
    let refused = edited()
        .play_run(turn())
        .err()
        .expect("a refusal")
        .to_string();
    assert!(refused.contains("Steer.brake at tick 13"), "{refused}");
}

#[test]
fn a_saved_rule_that_declares_another_action_keeps_the_world_and_what_is_held() -> Result {
    let mut game = game().test()?;
    game.hold(first::Steer::JUMP);
    game.step_ticks(5)?;
    let handoff = game.take_reload_handoff()?;
    let (mut game, outcome) = edited().start_for_reload(handoff)?;
    assert_eq!(outcome.diagnostic, None);
    game.step_ticks(2)?;
    // Still held, and not pressed again.
    assert_eq!(climbed(&game), (7, 2, 1, 7, num(0.0)));
    Ok(())
}
