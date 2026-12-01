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
