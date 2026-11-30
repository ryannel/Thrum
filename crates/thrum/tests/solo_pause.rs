use thrum::prelude::*;

#[derive(Component)]
struct MotionCount(u32);

#[derive(Resource, Default)]
struct Clock {
    tick: TickNumber,
    phase: Seconds,
    timer: Timer,
    cooldown: Cooldown,
    timer_left: Seconds,
    cooldown_left: Seconds,
    marked: u32,
    draws: [u32; 4],
}

#[derive(Phase)]
enum Stage {
    Playing,
}

fn control(body: &mut MotionCount) {
    body.0 += 1;
}

fn ordinary(tick: Tick, mut clock: ResMut<'_, Clock>) {
    if tick.number() == Tick::test(1).number() {
        clock.timer = Timer::after(tick, seconds(2));
        clock.cooldown = Cooldown::ready_after(tick, seconds(2));
    }
    clock.tick = tick.number();
    clock.phase = tick.in_phase();
    clock.timer_left = clock.timer.left(tick);
    clock.cooldown_left = clock.cooldown.left(tick);
}

fn admitted(tick: Tick, mut random: Random, mut clock: ResMut<'_, Clock>) {
    if tick.number() == Tick::test(40).number() {
        let index = clock.marked as usize;
        clock.draws[index] = random.below(u32::MAX);
        clock.marked += 1;
    }
}

fn game() -> Result<thrum::TestGame> {
    Game::new("Pause")
        .resource(Clock::default())
        .scene(|scene: &mut Scene| {
            scene.phases(Stage::Playing);
            scene.players().spawn(|| (MotionCount(0),)).control(control);
            scene.rules((ordinary, admitted.even_when_paused()));
        })
        .test_setup()
        .seed(17)
        .start()
}

#[test]
fn empty_paused_ticks_advance_only_the_committed_tick() -> Result {
    let mut empty = game()?;
    let mut held = game()?;
    for game in [&mut empty, &mut held] {
        game.step_ticks(40)?;
        game.pause();
        game.step()?;
    }
    let before = held.resource::<Clock>()?;
    let character = held.character(Player::FIRST)?;
    empty.step_ticks(10)?;
    assert_eq!(empty.resource::<Clock>()?, before);
    assert_eq!(
        empty.get::<MotionCount>(character)?.0,
        held.get::<MotionCount>(character)?.0
    );
    assert_ne!(empty.digest(), held.digest());
    assert_eq!(before.tick, Tick::test(40).number());
    assert_eq!(before.phase, Tick::test(40).seconds());
    assert_eq!(before.timer_left, before.cooldown_left);
    for game in [&mut empty, &mut held] {
        game.unpause();
        game.step()?;
        let clock = game.resource::<Clock>()?;
        assert_eq!(clock.tick, Tick::test(41).number());
        assert_eq!(clock.phase, Tick::test(41).seconds());
        assert!(clock.timer_left < before.timer_left);
        assert!(clock.cooldown_left < before.cooldown_left);
        assert_eq!(game.get::<MotionCount>(character)?.0, 41);
    }
    Ok(())
}

#[test]
fn paused_admission_runs_marked_rules_with_replayable_draws() -> Result {
    let mut with_empty = game()?;
    let mut consecutive = game()?;
    for game in [&mut with_empty, &mut consecutive] {
        game.step_ticks(40)?;
        game.pause();
        game.step()?;
        game.events::<PlayerJoined>();
    }
    let mut expected = None;
    for (game, gap) in [(&mut with_empty, 10), (&mut consecutive, 0)] {
        let initial_count = game.get::<MotionCount>(game.character(Player::FIRST)?)?.0;
        let before = game.resource::<Clock>()?;
        let first = game.join()?;
        game.step()?;
        let after_first = game.resource::<Clock>()?;
        assert_eq!(game.players().status(first), PlayerStatus::Here);
        let empty: [PlayerJoined; 0] = [];
        assert_eq!(game.events::<PlayerJoined>(), empty);
        assert!(game.character(first).is_err());
        assert_eq!(after_first.marked, before.marked + 1);
        game.step_ticks(gap)?;
        assert_eq!(game.resource::<Clock>()?, after_first);
        let second = game.join()?;
        game.step()?;
        let after_second = game.resource::<Clock>()?;
        assert_eq!(game.players().status(second), PlayerStatus::Here);
        assert_eq!(after_second.marked, before.marked + 2);
        assert_ne!(after_second.draws[2], after_second.draws[3]);
        assert_eq!(after_second.tick, Tick::test(40).number());
        assert_eq!(
            game.get::<MotionCount>(game.character(Player::FIRST)?)?.0,
            initial_count
        );
        if let Some(expected) = expected {
            assert_eq!(after_second, expected);
        }
        expected = Some(after_second.clone());

        let digest = game.digest();
        game.rewind(usize::try_from(gap + 2).unwrap())?;
        for _ in 0..gap + 2 {
            assert!(game.replay_next()?);
        }
        assert_eq!(game.digest(), digest);
        assert_eq!(game.resource::<Clock>()?, after_second);

        game.unpause();
        game.step()?;
        assert_eq!(
            game.events::<PlayerJoined>()
                .iter()
                .map(|event| event.player)
                .collect::<Vec<_>>(),
            [first, second]
        );
        assert!(game.character(first).is_ok());
        assert!(game.character(second).is_ok());
    }
    Ok(())
}
