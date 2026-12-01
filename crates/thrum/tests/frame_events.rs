use std::sync::{Arc, Mutex};

use thrum::prelude::*;

#[derive(Event)]
struct Dust(TickNumber);

fn jump(tick: Tick, mut events: Emit<'_, Dust>) {
    events.send(Dust(tick.number()));
    if tick.number() == Tick::test(5).number() {
        events.send(Dust(tick.number()));
    }
}

#[test]
fn a_dropped_picture_consumes_events_and_keeps_its_burst_for_submission() -> Result {
    let output = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&output);
    let mut game = Game::new("Frame events")
        .tick_rate(4)
        .scene(move |scene: &mut Scene| {
            scene
                .players()
                .spawn(|| (Sprite::named("hero/idle"), Transform2d::ORIGIN));
            scene.rules(jump);
            scene.each_frame(
                move |events: Events<'_, Dust>,
                      mut draw: Draw2d<'_>,
                      players: Players<'_>,
                      mut shown: Shown<'_, Sprite>| {
                    let hero = players.character(Player::FIRST).unwrap();
                    let seen: Vec<_> = events.read().map(|event| event.0).collect();
                    if !seen.is_empty() {
                        shown.of(hero).tint(Color::GREY);
                        draw.burst(EffectAsset::new("dust"), vec2(1, 2))
                            .lasting(seconds(0.05));
                    }
                    log.lock().unwrap().push((seen, events.missed()));
                },
            );
        })
        .test()?;
    let hero = game.character(Player::FIRST)?;
    game.step_ticks(3)?;
    game.screen().advance(seconds(0.01))?;
    assert_eq!(game.screen().__sprite_dressing(hero).0, Some(Color::GREY));
    assert_eq!(game.screen().bursts(), [vec2(1, 2)]);
    game.screen().advance(seconds(0.1))?;
    assert_eq!(game.screen().__sprite_dressing(hero).0, None);
    assert_eq!(game.screen().bursts(), [vec2(1, 2)]);
    game.screen().__picture_submitted();
    game.screen().advance(seconds(0.06))?;
    let empty: [Vec2; 0] = [];
    assert_eq!(game.screen().bursts(), empty);
    game.step_ticks(7)?;
    game.screen().advance(seconds(0.01))?;
    let log = output.lock().unwrap();
    let ticks = |from, through| {
        (from..=through)
            .map(|tick| Tick::test(tick).number())
            .collect::<Vec<_>>()
    };
    assert_eq!(log[0], (ticks(1, 3), 0));
    assert_eq!(log[1], (Vec::new(), 0));
    assert_eq!(log[2], (Vec::new(), 0));
    assert_eq!(log[3], (ticks(7, 10), 4));
    Ok(())
}

#[derive(Resource)]
struct Count(u8);

#[test]
fn frame_reads_entry_once_and_receives_replacement_tick_after_rewind() -> Result {
    let output = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&output);
    let mut game = Game::new("Replacement events")
        .resource(Count(1))
        .scene(move |scene: &mut Scene| {
            scene.players().spawn(|| (Transform2d::ORIGIN,));
            scene.rules(
                |count: Res<'_, Count>, mut emit: Emit<'_, Dust>, tick: Tick| {
                    for _ in 0..count.0 {
                        emit.send(Dust(tick.number()));
                    }
                },
            );
            scene.each_frame(
                move |dust: Events<'_, Dust>, entry: Events<'_, CharacterSpawned>| {
                    log.lock().unwrap().push((
                        dust.read().len(),
                        dust.missed(),
                        entry.read().len(),
                    ));
                },
            );
        })
        .test()?;
    game.screen().advance(seconds(0.01))?;
    game.step_ticks(41)?;
    game.screen().advance(seconds(0.01))?;
    game.rewind(1)?;
    game.set_resource(Count(2))?;
    game.step()?;
    game.screen().advance(seconds(0.01))?;
    game.screen().advance(seconds(0.01))?;
    assert_eq!(
        *output.lock().unwrap(),
        [(0, 0, 1), (41, 0, 0), (2, 0, 0), (0, 0, 0)]
    );
    Ok(())
}

#[derive(Scene, Default)]
struct Next;

#[derive(Event)]
struct SceneMark(bool);

#[test]
fn the_current_scene_delivers_its_own_arrival_once_on_entry_and_after_stepping() -> Result {
    // Both the immediate test-harness transition and the in-tick request must
    // work when the old scene has never had a picture.
    for (request_in_rule, steps_before_draw) in [(false, 0), (false, 1), (false, 2), (true, 0)] {
        let arrivals = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&arrivals);
        let mut game = Game::new("Scene arrivals")
            .scene(move |scene: &mut Scene| {
                scene.players().spawn(|| (Transform2d::ORIGIN,));
                if request_in_rule {
                    scene.rules(|mut scenes: Scenes<'_>, mut marks: Emit<'_, SceneMark>| {
                        marks.send(SceneMark(false));
                        assert!(scenes.go_to(Next));
                    });
                }
            })
            .scene(move |scene: &mut Scene<Next>| {
                scene.players().spawn(|| (Transform2d::ORIGIN,));
                scene.on_enter(|mut marks: Emit<'_, SceneMark>| marks.send(SceneMark(true)));
                scene.each_frame(
                    move |events: Events<'_, CharacterSpawned>,
                          marks: Events<'_, SceneMark>,
                          players: Players<'_>| {
                        for event in events.read() {
                            assert_eq!(players.character(event.player), Some(event.character));
                        }
                        log.lock().unwrap().push((
                            events
                                .read()
                                .map(|event| event.character)
                                .collect::<Vec<_>>(),
                            marks.read().map(|mark| mark.0).collect::<Vec<_>>(),
                        ));
                    },
                );
            })
            .test()?;
        let retired = game.character(Player::FIRST)?;
        let joined = if request_in_rule {
            let joined = game.join()?;
            game.step()?;
            Some(joined)
        } else {
            game.step_ticks(2)?;
            game.go_to(Next)?;
            None
        };
        let current = game.character(Player::FIRST)?;
        assert_ne!(retired, current);
        let mut expected = vec![current];
        if let Some(joined) = joined {
            expected.push(game.character(joined)?);
        }
        game.step_ticks(steps_before_draw)?;
        game.screen().advance(seconds(0.01))?;
        game.step()?;
        game.screen().advance(seconds(0.01))?;
        assert_eq!(
            *arrivals.lock().unwrap(),
            [(expected, vec![true]), (vec![], vec![])],
        );
    }
    Ok(())
}

#[test]
fn first_picture_after_rewind_counts_overrun_on_the_replacement_branch() -> Result {
    let receipts = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&receipts);
    let mut game = Game::new("Replacement event overrun")
        .tick_rate(4)
        .scene(move |scene: &mut Scene| {
            scene.rules(|tick: Tick, mut events: Emit<'_, Dust>| events.send(Dust(tick.number())));
            scene.each_frame(move |events: Events<'_, Dust>| {
                log.lock().unwrap().push((
                    events.read().map(|event| event.0).collect::<Vec<_>>(),
                    events.missed(),
                ));
            });
        })
        .test()?;
    game.step_ticks(6)?;
    game.screen().advance(seconds(0.01))?;
    game.rewind(1)?;
    game.step_ticks(7)?;
    game.screen().advance(seconds(0.01))?;
    game.screen().advance(seconds(0.01))?;
    game.rewind(8)?;
    game.step_ticks(5)?;
    game.screen().advance(seconds(0.01))?;
    let ticks = |first, last| {
        (first..=last)
            .map(|tick| Tick::test(tick).number())
            .collect()
    };
    assert_eq!(
        *receipts.lock().unwrap(),
        [
            (ticks(3, 6), 2),
            (ticks(9, 12), 3),
            (vec![], 0),
            (ticks(6, 9), 1)
        ],
    );
    Ok(())
}

#[test]
fn first_picture_after_a_scene_change_counts_only_that_scenes_missed_events() -> Result {
    let receipts = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&receipts);
    let mut game = Game::new("Scene event overrun")
        .tick_rate(4)
        .scene(|scene: &mut Scene| {
            scene.players().spawn(|| (Transform2d::ORIGIN,));
            scene.rules(|tick: Tick, mut events: Emit<'_, Dust>| events.send(Dust(tick.number())));
        })
        .scene(move |scene: &mut Scene<Next>| {
            scene.players().spawn(|| (Transform2d::ORIGIN,));
            scene.rules(|tick: Tick, mut events: Emit<'_, Dust>| events.send(Dust(tick.number())));
            scene.each_frame(
                move |dust: Events<'_, Dust>, entry: Events<'_, CharacterSpawned>| {
                    log.lock().unwrap().push((
                        dust.read().map(|event| event.0).collect::<Vec<_>>(),
                        dust.missed(),
                        entry.read().len(),
                        entry.missed(),
                    ));
                },
            );
        })
        .test()?;
    game.step_ticks(3)?;
    game.go_to(Next)?;
    game.step_ticks(6)?;
    game.screen().advance(seconds(0.01))?;
    assert_eq!(
        *receipts.lock().unwrap(),
        [(
            (6..=9).map(|tick| Tick::test(tick).number()).collect(),
            2,
            0,
            1,
        )]
    );
    Ok(())
}
