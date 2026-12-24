//! The game `thrum new my-game --template 3d` writes, built so that its own tests run.
#![expect(
    missing_docs,
    unreachable_pub,
    elided_lifetimes_in_paths,
    clippy::pedantic,
    reason = "a new game starts without these lints"
)]

include!("3d/src/lib.rs");

#[test]
fn a_program_that_takes_its_game_whole_knows_the_games_rules() {
    assert!(game().__rules_digest().is_some());
}

#[test]
fn escape_pauses_the_climb_and_offers_the_players_options() {
    let mut game = game().test().unwrap();
    let mut press = |key| {
        game.step().unwrap();
        game.screen().key(key, true);
        game.screen().advance(seconds(0.02)).unwrap();
        game.screen().key(key, false);
        game.screen().advance(seconds(0.02)).unwrap();
        game.step().unwrap();
    };
    press(Key::Escape);
    let mut screen = game.screen();
    assert!(screen.has_text("Paused"));
    screen.click("Options").unwrap();
    screen.advance(seconds(0.02)).unwrap();
    for page in ["Sound", "Controls", "Picture", "Accessibility"] {
        assert!(screen.has_text(page), "{page}");
    }
    assert!(!screen.has_text("Game"), "what the maker tunes has no page");
}
