use crate::{RulesModule, TestGame, prelude::*};

#[derive(Actions)]
struct Hands {
    #[bind(Key::Space)]
    lift: Button,
}

#[derive(Resource, Default)]
struct Height(u32);

#[expect(clippy::needless_pass_by_value, reason = "a rule takes its inputs")]
fn climb(hands: Inputs<'_, Hands>, mut height: ResMut<'_, Height>) {
    height.0 += if hands.of(Player::FIRST).lift.held {
        3
    } else {
        1
    };
}

fn game() -> Game {
    Game::new("Climb")
        .tick_rate(10)
        .add(RulesModule::declared(
            module_path!(),
            "crate::game::recording::live::history::tests",
            Some("climb"),
            None,
            (None, None, "thrum", None),
        ))
        .resource(Height::default())
        .scene(|scene: &mut Scene| scene.rules(climb))
}

/// Play on for some ticks, with the button held in every other ten of them.
fn play(game: &mut TestGame, ticks: u64) -> Result<Vec<u64>> {
    (0..ticks)
        .map(|_| {
            if game.committed_tick() % 20 < 10 {
                game.hold(Hands::LIFT);
            } else {
                game.release(Hands::LIFT);
            }
            game.step()?;
            Ok(game.digest())
        })
        .collect()
}

/// Send a game to a tick, as the host of a running one does.
fn go(live: &mut TestGame, tick: u64) -> Result<TestGame> {
    let (mut next, outcome) = game().start_for_reload(live.world_at(game(), tick)?)?;
    assert!(outcome.kept_world, "{:?}", outcome.diagnostic);
    next.retain_inputs()?;
    let stands = live.stand_at(&mut next, tick)?;
    assert_eq!(stands["tick"], tick);
    Ok(next)
}

#[test]
fn a_game_goes_to_any_tick_it_remembers_and_on_as_it_went() -> Result {
    let mut live = game().test()?;
    live.retain_inputs()?;
    let played = play(&mut live, 330)?;
    let digest = |tick: u64| played[usize::try_from(tick).expect("a small tick") - 1];

    // Backwards, forwards, and across the images between.
    let mut there = go(&mut live, 215)?;
    for tick in [215, 40, 300, 100, 330, 99, 215] {
        there = go(&mut there, tick)?;
        assert_eq!(there.digest(), digest(tick), "tick {tick}");
        assert!(there.carry_waits(), "it takes no tick to stand there");
        assert_eq!(there.retained_range(), Some((1, 330)));
    }
    // What happened next happens again, over the next image and to the end.
    there.dev_step(115)?;
    assert_eq!((there.committed_tick(), there.digest()), (330, digest(330)));
    assert!(there.stands_at_the_end());
    // Past the end there is nothing to go forward to.
    assert!(go(&mut there, 331).is_err());
    Ok(())
}

#[test]
fn playing_on_from_an_earlier_tick_makes_another_play() -> Result {
    let mut live = game().test()?;
    live.retain_inputs()?;
    let played = play(&mut live, 250)?;
    let mut there = go(&mut live, 105)?;
    there.take_over()?;
    assert_eq!(there.digest(), played[104]);
    assert_eq!(there.retained_range(), Some((1, 105)));
    there.dev_resume()?;
    assert!(!there.carry_waits());
    there.release(Hands::LIFT);
    there.step_ticks(5)?;
    assert_ne!(there.digest(), played[109]);
    // The new play is remembered as any other, with what came before it.
    let now = there.digest();
    let mut before = go(&mut there, 60)?;
    assert_eq!(before.digest(), played[59]);
    let again = go(&mut before, 110)?;
    assert_eq!(again.digest(), now);
    Ok(())
}

#[test]
fn a_kept_moment_holds_the_seconds_asked_for_and_the_very_tick() -> Result {
    let mut live = game().test()?;
    live.retain_inputs()?;
    let played = play(&mut live, 270)?;
    let kept = live.moment(None, 10)?;
    assert_eq!((&kept["from"], &kept["to"]), (&100.into(), &270.into()));
    let run = live.retained_span(100, 270)?.into_owned();
    let run = crate::game::recording::Recording(run)
        .__starting_from(kept["handoff"].as_str().unwrap())?;
    let again = game().play_run(run)?;
    assert_eq!((again.committed_tick(), again.digest()), (270, played[269]));
    // Near the start, there is less to keep.
    assert_eq!(live.moment(Some(35), 30)?["from"], 0);
    assert!(live.moment(Some(271), 30).is_err());
    assert!(live.moment(None, 0).is_err());
    Ok(())
}

#[test]
fn a_long_play_forgets_its_beginning_and_no_more_than_that() -> Result {
    let mut live = game().test()?;
    live.retain_inputs()?;
    live.step_ticks(18_500)?;
    let (first, latest) = live.retained_range().unwrap();
    assert_eq!(latest, 18_500);
    assert!((400..=700).contains(&first), "{first}");
    let there = go(&mut live, first)?;
    assert_eq!(there.committed_tick(), first);
    Ok(())
}

#[test]
fn a_world_that_is_dear_to_copy_is_copied_less_often() {
    let length = |millis| super::stretch_length(std::time::Duration::from_millis(millis), 60);
    assert_eq!([0, 4, 16, 1000].map(length), [600, 600, 2400, 4096]);
}
