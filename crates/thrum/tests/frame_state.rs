use std::sync::{Arc, Mutex};

use thrum::prelude::*;

#[test]
fn frame_pose_reports_a_cut_once_without_discarding_interpolation() -> Result {
    for (gap, expected_x) in [(1, 12.0), (2, 12.25)] {
        let samples = Arc::new(Mutex::new(Vec::new()));
        let first = Arc::clone(&samples);
        let second = Arc::clone(&samples);
        let mut game = Game::new("Published cuts")
            .tick_rate(4)
            .scene(move |scene: &mut Scene| {
                scene.players().spawn(|| (Transform2d::ORIGIN,));
                scene.rules(|tick: Tick, at: Single<'_, &mut Transform2d>| {
                    let at = at.into_inner();
                    if tick.number() == Tick::test(2).number() {
                        at.teleport(vec2(12, 4));
                    } else {
                        at.position.x += num(1.0);
                    }
                });
                for (index, log) in [(0, first), (1, second)] {
                    scene.each_frame(move |poses: Query<'_, &Pose2d>| {
                        let pose = poses.of_player(Player::FIRST).expect("published character");
                        log.lock().unwrap().push((index, pose.position, pose.cut));
                    });
                }
            })
            .test()?;
        game.step()?;
        game.screen().advance(seconds(0.0625))?;
        game.step_ticks(gap)?;
        game.screen().advance(seconds(0.0625))?;
        game.screen().advance(seconds(0.0625))?;
        {
            let log = samples.lock().unwrap();
            assert_eq!(log[2], (0, [expected_x, 4.0], true));
            assert_eq!(log[3], (1, [expected_x, 4.0], true));
            assert!(!log[4].2 && !log[5].2);
            assert_eq!(log[4].1[0], if gap == 1 { 12.0 } else { 12.5 });
        }

        game.rewind(usize::try_from(gap).unwrap())?;
        assert!(game.replay_next()?);
        game.rewind(1)?;
        game.screen().advance(seconds(0.0625))?;
        assert!(!samples.lock().unwrap().last().unwrap().2);
        assert!(game.replay_next()?);
        game.screen().advance(seconds(0.0625))?;
        assert_eq!(
            *samples.lock().unwrap().last().unwrap(),
            (1, [12.0, 4.0], true)
        );
    }
    Ok(())
}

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

#[test]
fn frame_pose_includes_height_and_the_short_turn_between_committed_poses() -> Result {
    let output = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&output);
    let mut game = Game::new("Published 3D pose")
        .tick_rate(4)
        .scene(move |scene: &mut Scene| {
            scene
                .players()
                .spawn(|| (Transform3d::at(0, 0.5, 0).facing(vec3(-1, 0, -4)),))
                .control(|at: &mut Transform3d| {
                    at.position += vec3(1, 2, -2);
                    at.face(vec3(1, 2, -4));
                });
            scene.each_frame(move |poses: Query<'_, &Pose3d>| {
                let pose = poses.of_player(Player::FIRST).expect("published character");
                log.lock().unwrap().push(*pose);
            });
        })
        .test()?;

    game.step()?;
    game.screen().advance(seconds(0.125))?;
    let pose = output.lock().unwrap()[0];
    assert_eq!(
        pose.position.map(f32::to_bits),
        [0.5_f32, 1.5, -1.0].map(f32::to_bits)
    );
    let forward = pose.rotation.forward();
    assert!(forward.z < -0.9 && forward.y > 0.1 && forward.y < 0.4);
    let hero = game.character(Player::FIRST)?;
    assert_eq!(game.get::<Transform3d>(hero)?.position, vec3(1, 2.5, -2));
    Ok(())
}
