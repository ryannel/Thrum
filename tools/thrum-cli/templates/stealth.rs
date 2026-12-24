//! The game `thrum new my-game --template stealth` writes, built so that its own tests run.
#![expect(
    missing_docs,
    unreachable_pub,
    elided_lifetimes_in_paths,
    clippy::pedantic,
    reason = "a new game starts without these lints"
)]

include!("stealth/src/lib.rs");

#[test]
fn escape_stops_the_guards_and_offers_the_players_options() {
    let mut game = game().test().unwrap();
    game.step().unwrap();
    game.screen().key(Key::Escape, true);
    game.screen().advance(seconds(0.02)).unwrap();
    game.screen().key(Key::Escape, false);
    game.screen().advance(seconds(0.02)).unwrap();
    game.step().unwrap();
    let mut screen = game.screen();
    assert!(screen.has_text("Paused") && screen.has_text("Options"));
    let guards = game.find::<With<rules::Guard>>();
    let stand = |game: &thrum::TestGame| {
        let at = |guard: &Entity| game.get::<Transform3d>(*guard).unwrap().position;
        guards.iter().map(at).collect::<Vec<_>>()
    };
    let before = stand(&game);
    game.step_for(seconds(2)).unwrap();
    assert_eq!(
        stand(&game),
        before,
        "nobody walks while the player chooses"
    );
}
