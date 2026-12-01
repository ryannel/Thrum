use std::sync::{Arc, Mutex};

use thrum::prelude::*;

#[derive(Resource)]
struct Wait {
    timer: Timer,
    gate: Cooldown,
    observed_left: Seconds,
}

#[test]
fn frame_time_samples_the_published_game_clock_and_keeps_dressing_local() -> Result {
    let output = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&output);
    let mut game = Game::new("Frame state")
        .component::<Sprite>()
        .resource(Wait {
            timer: Timer::after(Tick::test(0), seconds(1)),
            gate: Cooldown::ready_after(Tick::test(0), seconds(1)),
            observed_left: Seconds::ZERO,
        })
        .scene(move |scene: &mut Scene| {
            scene
                .players()
                .spawn(|| (Sprite::named("hero/idle"), Transform2d::ORIGIN));
            scene.rules(|tick: Tick, mut wait: ResMut<'_, Wait>| {
                wait.observed_left = wait.timer.left(tick);
            });
            scene.each_frame(
                move |frame: Frame,
                      tick: Tick,
                      wait: Res<'_, Wait>,
                      players: Players<'_>,
                      mut shown: Shown<'_, Sprite>| {
                    let mut dress = shown.of(players.character(Player::FIRST).unwrap());
                    dress.play(ClipAsset::new("hero/run"));
                    dress.tint(Color::GREY);
                    log.lock().unwrap().push((
                        tick.number(),
                        wait.timer.left(tick),
                        wait.observed_left,
                        wait.gate.left(tick),
                        frame.fraction(&wait.gate),
                    ));
                },
            );
        })
        .test()?;
    game.step_ticks(8)?;
    let hero = game.character(Player::FIRST)?;
    let sprite = game.get::<Sprite>(hero)?;
    let digest = game.digest();
    game.screen().advance(seconds(0.004))?;
    game.screen().advance(seconds(0.004))?;
    assert_eq!(game.get::<Sprite>(hero)?, sprite);
    assert_eq!(game.digest(), digest);
    let (tint, elapsed) = game.screen().__sprite_dressing(hero);
    assert_eq!(tint, Some(Color::GREY));
    assert!(elapsed.unwrap() > 0.003);
    game.pause();
    game.step()?;
    game.screen().advance(seconds(0.1))?;
    game.step_ticks(4)?;
    game.screen().advance(seconds(0.1))?;
    let log = output.lock().unwrap();
    assert_eq!(log.len(), 4);
    assert!(log[1].4 > log[0].4);
    assert_eq!(log[2], log[3]);
    for sample in log.iter() {
        assert_eq!(sample.0, Tick::test(8).number());
        assert_eq!(sample.1, sample.2);
        assert_eq!(sample.1, sample.3);
    }
    Ok(())
}

#[derive(Component)]
struct Hero(u32);

#[test]
fn frame_queries_newest_components_and_samples_pose_between_publications() -> Result {
    let samples = Arc::new(Mutex::new(Vec::new()));
    let output = Arc::clone(&samples);
    let mut game = Game::new("Frame query")
        .tick_rate(4)
        .scene(move |scene: &mut Scene| {
            scene.players().spawn(|| (Hero(0), Transform2d::ORIGIN));
            scene.rules(|hero: Single<'_, (&mut Hero, &mut Transform2d)>| {
                let (hero, at) = hero.into_inner();
                hero.0 += 1;
                at.position.x += num(4.0);
            });
            scene.each_frame(move |hero: Query<'_, (Entity, &Hero, &Pose2d)>| {
                let (_, hero, at) = hero.of_player(Player::FIRST).expect("published character");
                output.lock().unwrap().push((hero.0, at.position[0]));
            });
        })
        .test()?;
    game.step_ticks(2)?;
    game.screen().advance(seconds(0.0625))?;
    game.screen().advance(seconds(0.0625))?;
    assert_eq!(*samples.lock().unwrap(), [(2, 5.0), (2, 6.0)]);
    Ok(())
}

#[test]
fn drawing_prunes_clip_dressing_for_despawned_entities() -> Result {
    let mut game = Game::new("Clip retirement")
        .scene(|scene: &mut Scene| {
            scene.each_frame(
                |sprites: Query<'_, Entity, With<Sprite>>, mut looks: Shown<'_, Sprite>| {
                    for sprite in &sprites {
                        looks.of(sprite).play(ClipAsset::new("hero/run"));
                    }
                },
            );
        })
        .test()?;
    let sprite = game.spawn((Transform2d::ORIGIN, Sprite::named("hero/idle")))?;
    game.screen().advance(seconds(0.01))?;
    assert!(game.screen().__sprite_dressing(sprite).1.is_some());
    game.despawn(sprite)?;
    game.screen().advance(seconds(0.01))?;
    assert_eq!(game.screen().__sprite_dressing(sprite), (None, None));
    Ok(())
}
