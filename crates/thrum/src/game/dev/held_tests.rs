//! The screen of a game that a tool holds paused, in a window or a browser tab.

use std::sync::{Arc, Mutex};

use crate::{Frame, Game, Scene, TestGame};

/// What a display draws in one picture, a sixtieth of a second after the last.
fn display(game: &mut TestGame) {
    let viewport = [320.0, 180.0];
    let dt = game.picture_dt(1.0 / 60.0, viewport);
    assert!(game.publish_screen_page());
    game.draw_sample(dt, Some(1.0), Some(viewport)).unwrap();
    game.submit_screen_interface();
}

/// A game attached to a tool, and the screen time that its pictures took.
fn attached() -> (TestGame, std::net::TcpListener, impl FnMut() -> Vec<f32>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let pictures = Arc::clone(&seen);
    let mut game = Game::new("Held")
        .scene(move |scene: &mut Scene| {
            scene.each_frame(move |frame: Frame| pictures.lock().unwrap().push(frame.dt()));
        })
        .test()
        .unwrap();
    let tool = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    game.__dev_connect(tool.local_addr().unwrap()).unwrap();
    (game, tool, move || {
        std::mem::take(&mut *seen.lock().unwrap())
    })
}

#[test]
fn a_held_game_draws_no_screen_time_but_that_of_the_ticks_it_is_stepped() {
    const DISPLAY: f32 = 1.0 / 60.0;
    let (mut game, _tool, mut seen) = attached();
    display(&mut game);
    assert_eq!(seen(), [DISPLAY]);
    game.dev_pause().unwrap();
    display(&mut game);
    display(&mut game);
    assert_eq!(seen(), [0.0, 0.0], "time went on in a pause");
    // Each stepped tick is one interval, and the one before the last is drawn unseen.
    let tick = 1.0 / game.authority.program.rate() as f32;
    game.dev_step(3).unwrap();
    display(&mut game);
    display(&mut game);
    assert_eq!(seen(), [tick, tick, tick, 0.0]);
    game.dev_resume().unwrap();
    game.step().unwrap();
    display(&mut game);
    assert_eq!(seen(), [DISPLAY]);
}

#[test]
fn the_players_own_pause_leaves_the_screen_running() {
    let (mut game, _tool, mut seen) = attached();
    display(&mut game);
    game.pause();
    game.step().unwrap();
    assert!(game.authority.state.paused());
    display(&mut game);
    assert_eq!(seen(), [1.0 / 60.0; 2]);
}

#[test]
fn a_pause_of_the_players_after_the_tools_leaves_the_screen_running() {
    let (mut game, _tool, mut seen) = attached();
    game.dev_pause().unwrap();
    display(&mut game);
    assert_eq!(seen(), [0.0]);
    // The player goes on from the game's own menu, and later pauses there.
    game.unpause();
    game.step().unwrap();
    game.pause();
    game.step().unwrap();
    assert!(game.authority.state.paused());
    display(&mut game);
    assert_eq!(seen(), [1.0 / 60.0]);
}
