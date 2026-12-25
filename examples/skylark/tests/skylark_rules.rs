use skylark::rules::{
    Coin, Controls, FOUNDRY, Facing, Feel, Hero, Jumped, Level, ROOFTOPS, Run, Stage,
};
use thrum::prelude::*;

fn hero(game: &thrum::TestGame) -> Result<(Entity, Hero, Transform2d)> {
    let entity = game.character(Player::FIRST)?;
    Ok((entity, game.get(entity)?, game.get(entity)?))
}

fn leave_the_ledge(game: &mut thrum::TestGame) -> Result {
    game.step_until(seconds(1), |game| Ok(hero(game)?.1.on_floor))?;
    game.steer(Controls::RUN, 1);
    game.step_until(seconds(2), |game| Ok(!hero(game)?.1.on_floor))
}

#[test]
fn two_ticks_of_coyote_time_jump_but_eight_ticks_are_too_late() -> Result {
    for (ticks, jumps) in [(2, true), (8, false)] {
        let mut game = skylark::game().test()?;
        assert_eq!(game.scene::<Level>()?.def, ROOFTOPS);
        assert_eq!(hero(&game)?.2.position, vec2(1.5, 4.5));
        leave_the_ledge(&mut game)?;
        game.step_ticks(ticks - 1)?;
        game.press(Controls::JUMP);
        game.step()?;
        let (_, hero, _) = hero(&game)?;
        assert_eq!(hero.velocity.y > 0, jumps);
        assert!(!hero.on_floor);
        if !jumps {
            assert!(hero.velocity.y < 0);
        }
        assert_eq!(game.events::<Jumped>().len(), usize::from(jumps));
    }
    Ok(())
}

#[test]
fn a_buffered_press_before_landing_jumps_once() -> Result {
    let mut game = skylark::game().test()?;
    leave_the_ledge(&mut game)?;
    game.step_until(seconds(1), |game| {
        let (_, rider, at) = hero(game)?;
        Ok(!rider.on_floor && rider.velocity.y < 0 && at.position.y < 2.2)
    })?;
    game.press(Controls::JUMP);
    game.step()?;
    assert_eq!(game.events::<Jumped>(), []);
    game.step_until(seconds(0.12), |game| Ok(hero(game)?.1.velocity.y > 0))?;
    assert_eq!(game.events::<Jumped>().len(), 1);
    game.step_ticks(8)?;
    assert_eq!(game.events::<Jumped>(), []);
    Ok(())
}

#[test]
fn spikes_kill_the_hero_and_expiry_cuts_to_the_last_flag() -> Result {
    let mut game = skylark::game().test()?;
    leave_the_ledge(&mut game)?;
    let checkpoint = hero(&game)?.1.checkpoint;
    assert_eq!(checkpoint, vec2(4.5, 4.5));
    for _ in 0..120 {
        if hero(&game)?.1.dying != Timer::IDLE {
            break;
        }
        game.step()?;
    }
    assert!(hero(&game)?.2.position.x > 14);
    let dying = game.run(|hero: Single<'_, &Hero>, tick: Tick| hero.dying.running(tick))?;
    assert!(dying);
    game.steer(Controls::RUN, 0);
    game.step_until(
        seconds(0.7),
        |game| Ok(hero(game)?.2.position == checkpoint),
    )?;
    let (_, hero, at) = hero(&game)?;
    assert_eq!(at.position, checkpoint);
    assert_eq!(hero.dying, Timer::IDLE);
    Ok(())
}

#[test]
fn enters_a_route_reads_settings_and_runs_the_pickup_group_only_in_its_two_phases() -> Result {
    let mut game = skylark::game().test()?;
    assert_eq!(game.scene::<Level>()?.route, List::from([FOUNDRY]));
    assert_eq!(game.resource::<Run>()?.next, Some(FOUNDRY));
    assert_eq!(game.run(|feel: Res<'_, Feel>| feel.run_speed)?, 9);
    game.set_settings(Feel {
        run_speed: num(11.0),
        ..Feel::default()
    })?;
    assert_eq!(game.run(|feel: Res<'_, Feel>| feel.run_speed)?, 11);
    game.steer(Controls::RUN, -1);
    game.step()?;
    let (player, hero_state, _) = hero(&game)?;
    assert_eq!(hero_state.velocity.x, -11);
    assert_eq!(game.get::<Facing>(player)?.0, Side::Left);
    game.steer(Controls::RUN, 0);

    let coin = game.find::<With<Coin>>()[0];
    let checkpoint = game.get::<Transform2d>(coin)?;
    for (phase, collected) in [
        (Stage::Cleared, false),
        (Stage::Practice, true),
        (Stage::Playing, true),
    ] {
        if !game.alive(coin) {
            game.spawn((
                Coin,
                checkpoint,
                Collider2d::circle(0.3).on(Layer::new("coins")),
            ))?;
        }
        let before = game.resource::<Run>()?.coins;
        game.go_to_phase(phase)?;
        game.set(player, checkpoint)?;
        game.step()?;
        assert_eq!(game.resource::<Run>()?.coins, before + u32::from(collected));
    }
    Ok(())
}

#[test]
fn dusk_and_day_leave_the_coins_and_a_fall_off_the_roofs_ends_at_the_checkpoint() -> Result {
    let mut game = skylark::game().test()?;
    game.step()?;
    let coins = game.find::<With<Coin>>();
    for _ in 0..4 {
        game.press(Controls::RELIGHT);
        game.step()?;
        game.release(Controls::RELIGHT);
        game.step()?;
    }
    assert_eq!(game.find::<With<Coin>>(), coins);

    let checkpoint = hero(&game)?.1.checkpoint;
    game.steer(Controls::RUN, -1);
    game.step_until(seconds(5), |game| Ok(hero(game)?.2.position.y < -1))?;
    game.steer(Controls::RUN, 0);
    game.step_until(seconds(1), |game| Ok(hero(game)?.2.position == checkpoint))?;
    Ok(())
}
