use thrum::{PointerCapture, prelude::*};

const SHOP: InputContext = InputContext::new("shop");

#[derive(Actions)]
struct PlayKeys {
    #[bind(Key::Space)]
    jump: Button,
    #[bind(Key::D)]
    walk: Button,
    #[bind(Mouse::LEFT)]
    fire: Button,
    #[bind(Mouse::look_x())]
    look: Heading,
}

#[derive(LocalActions)]
#[context(SHOP)]
struct ShopKeys {
    #[bind(Key::Space)]
    buy: Button,
}

#[derive(LocalActions)]
struct Menu {
    #[bind(Key::Escape)]
    pause: Button,
    #[bind(Key::Tab)]
    switch: Button,
}

#[derive(Resource, Default)]
struct Seen {
    jumps: u32,
    fired: u32,
    walking: bool,
    walk_released: bool,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the engine supplies rule parameters"
)]
fn moves(keys: Inputs<'_, PlayKeys>, mut seen: ResMut<'_, Seen>) {
    let keys = keys.of(Player::FIRST);
    seen.jumps += u32::from(keys.jump.presses);
    seen.fired += u32::from(keys.fire.presses);
    seen.walking = keys.walk.held;
    seen.walk_released = keys.walk.released;
}

#[test]
fn contexts_suppress_held_keys_and_follow_mouse_capture() -> Result {
    use std::sync::{Arc, Mutex};
    let buys = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&buys);
    let mut game = Game::new("Contexts")
        .resource(Seen::default())
        .scene(move |scene: &mut Scene| {
            scene.rules(moves);
            scene.each_frame(
                move |menu: MyInput<'_, Menu>,
                      shop: MyInput<'_, ShopKeys>,
                      mut context: Screen<'_, InputContext>| {
                    log.lock().unwrap().push((shop.buy.held, shop.buy.pressed));
                    if menu.switch.pressed {
                        *context = if *context == SHOP {
                            InputContext::PLAY
                        } else {
                            SHOP
                        };
                    }
                },
            );
        })
        .test()?;
    game.screen().advance(seconds(0.01))?;
    assert_eq!(
        game.screen().pointer_capture(),
        Some(PointerCapture::Acquire)
    );
    game.screen().pointer_click(true);
    game.step()?;
    assert_eq!(game.resource::<Seen>()?.fired, 0);
    assert_eq!(game.screen().pointer_capture(), None);
    game.screen().key(Key::Space, true);
    game.step()?;
    assert_eq!(game.resource::<Seen>()?.jumps, 1);
    game.screen().key(Key::Tab, true);
    game.screen().key(Key::Tab, false);
    game.screen().advance(seconds(0.01))?;
    assert_eq!(
        game.screen().pointer_capture(),
        Some(PointerCapture::Release)
    );
    game.screen().pointer_captured(false);
    game.screen().advance(seconds(0.01))?;
    assert_eq!(buys.lock().unwrap().last(), Some(&(false, false)));
    game.screen().key(Key::Space, false);
    game.screen().key(Key::Space, true);
    game.screen().advance(seconds(0.01))?;
    assert_eq!(buys.lock().unwrap().last(), Some(&(true, true)));
    game.step()?;
    assert_eq!(game.resource::<Seen>()?.jumps, 1);
    game.screen().key(Key::Tab, true);
    game.screen().key(Key::Tab, false);
    game.screen().advance(seconds(0.01))?;
    assert_eq!(
        game.screen().pointer_capture(),
        Some(PointerCapture::Acquire)
    );
    Ok(())
}

#[test]
fn local_pause_keeps_frames_running_without_leaking_play_edges() -> Result {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let pictures = Arc::new(AtomicUsize::new(0));
    let log = Arc::clone(&pictures);
    let mut game = Game::new("Pause input")
        .resource(Seen::default())
        .scene(move |scene: &mut Scene| {
            scene.rules(moves);
            scene.each_frame(move |menu: MyInput<'_, Menu>, pause: Pause<'_>| {
                log.fetch_add(1, Ordering::Relaxed);
                if menu.pause.pressed {
                    pause.toggle();
                }
            });
        })
        .test()?;
    game.screen().key(Key::D, true);
    game.step()?;
    let pause_key = |game: &mut thrum::TestGame| {
        game.screen().key(Key::Escape, true);
        game.screen().key(Key::Escape, false);
        game.screen().advance(seconds(0.01))
    };
    pause_key(&mut game)?;
    game.step()?;
    game.screen().key(Key::Space, true);
    game.screen().key(Key::Space, false);
    game.screen().advance(seconds(0.1))?;
    game.step_ticks(10)?;
    pause_key(&mut game)?;
    game.step()?;
    let seen = game.resource::<Seen>()?;
    assert_eq!(seen.jumps, 0);
    assert!(seen.walking && !seen.walk_released);
    game.screen().key(Key::Space, true);
    game.screen().key(Key::Space, false);
    game.step_ticks(2)?;
    assert_eq!(game.resource::<Seen>()?.jumps, 1);
    assert_eq!(pictures.load(Ordering::Relaxed), 3);
    Ok(())
}

#[test]
fn scene_context_is_active_before_its_first_input_sample() -> Result {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    #[derive(Scene, Default)]
    struct Shop;

    let buys = Arc::new(AtomicUsize::new(0));
    let log = Arc::clone(&buys);
    let mut game = Game::new("Contexts")
        .resource(Seen::default())
        .scene(move |scene: &mut Scene<Shop>| {
            scene.input_context(SHOP);
            scene.rules(moves);
            scene.each_frame(move |shop: MyInput<'_, ShopKeys>| {
                log.fetch_add(usize::from(shop.buy.presses), Ordering::Relaxed);
            });
        })
        .scene(|scene: &mut Scene| scene.rules(moves))
        .test()?;

    for enter_shop in [false, true] {
        if enter_shop {
            game.go_to(())?;
            game.go_to(Shop)?;
        }
        game.screen().key(Key::Space, true);
        game.step()?;
        game.screen().advance(seconds(0.01))?;
        game.screen().key(Key::Space, false);
        assert_eq!(game.resource::<Seen>()?.jumps, 0);
    }
    assert_eq!(buys.load(Ordering::Relaxed), 2);
    Ok(())
}
