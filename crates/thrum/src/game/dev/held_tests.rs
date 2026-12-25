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

#[cfg(target_os = "macos")]
#[test]
fn a_tool_chooses_how_large_the_pictures_of_a_game_with_no_window_are() {
    let (mut game, _tool, _) = attached();
    let extent = |game: &TestGame| game.dev_link.as_ref().unwrap().offscreen_extent;
    let refused = game.size_pictures(Some([1920, 1080])).unwrap_err();
    assert!(
        refused.to_string().contains("Start it offscreen"),
        "{refused}"
    );
    assert_eq!(extent(&game), None, "a window keeps its size");
    game.dev_link.as_mut().unwrap().offscreen_extent = Some([960, 540]);
    for never in [[0, 540], [960, 5000]] {
        assert!(game.size_pictures(Some(never)).is_err());
    }
    game.size_pictures(Some([1920, 1080])).unwrap();
    game.size_pictures(None).unwrap();
    assert_eq!(extent(&game), Some([1920, 1080]));
}

/// Draw as the off-screen host does until the picture that was asked for is taken. Returns how many
/// were drawn, and the ticks the game had run at each.
#[cfg(target_os = "macos")]
fn until_taken(game: &mut TestGame, step: u32) -> Vec<u64> {
    let asked = Some(7);
    let link = game.dev_link.as_mut().unwrap();
    (link.picture, link.picture_steps) = (asked, step);
    let mut ticks = Vec::new();
    loop {
        // What the last frame learned is what this one is armed with.
        let link = game.dev_link.as_ref().unwrap();
        let armed = asked.filter(|_| !ticks.is_empty() && !link.still_builds_up());
        game.cut_after_unseen_ticks().unwrap();
        game.run_picture_steps(armed).unwrap();
        display(game);
        ticks.push(game.runtime.tick());
        let link = game.dev_link.as_mut().unwrap();
        link.settling = link.settling.saturating_sub(1);
        if armed.is_some() {
            link.picture = None;
            return ticks;
        }
        assert!(ticks.len() < 100, "the picture was never taken");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_picture_a_few_ticks_on_shows_each_and_one_after_a_jump_is_built_anew() {
    let mut game = Game::new("Held")
        .scene(|scene: &mut Scene| {
            scene.camera(crate::Camera3d::looking_at([0.0, 1.0, 12.0], [0.0; 3]));
        })
        .test()
        .unwrap();
    let tool = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    game.__dev_connect(tool.local_addr().unwrap()).unwrap();
    game.dev_link.as_mut().unwrap().offscreen_extent = Some([320, 180]);
    game.dev_pause().unwrap();
    display(&mut game);
    let (from, cuts) = (game.runtime.tick(), game.screen.view3d_cuts);
    // Six ticks are six pictures, as a player sees them.
    let ticks = until_taken(&mut game, 6);
    assert_eq!(ticks, (from + 1..=from + 6).collect::<Vec<_>>());
    assert_eq!(game.screen.view3d_cuts, cuts);
    // Thirty are a jump. What was there says nothing about what is.
    let ticks = until_taken(&mut game, 30);
    assert_eq!(ticks, [from + 36; 8]);
    assert_eq!(game.screen.view3d_cuts, cuts + 1);
    // Asked again, it is there.
    assert!(until_taken(&mut game, 0).len() <= 2);
    // With the walkers' ways over it, six ticks are run first, because the last leaves the ways.
    game.dev_link.as_mut().unwrap().always_shows.minds = true;
    assert_eq!(until_taken(&mut game, 6), [from + 42; 8]);
    assert_eq!(game.screen.view3d_cuts, cuts + 2);
    // One to compare with another starts from nothing though nothing moved, in a window too.
    game.dev_link.as_mut().unwrap().offscreen_extent = None;
    game.dev_link.as_mut().unwrap().fresh = true;
    assert_eq!(until_taken(&mut game, 1), [from + 43; 8]);
    assert_eq!(game.screen.view3d_cuts, cuts + 3);
}
