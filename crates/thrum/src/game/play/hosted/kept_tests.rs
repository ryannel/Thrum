//! What a player keeps on this machine, when a saved change replaces the game that runs.
use thrum_test_support::Scratch;

use super::{RunningGame, content};
use crate::{TestGame, frame::seats::Wish, game::assets::Assets, prelude::*, save::Backend};

const RECORDS: Slot = Slot::new("records");

#[derive(Save, Default)]
struct Records(u32);

#[derive(Resource)]
struct More;

#[derive(LocalActions)]
struct Menu {
    #[bind(Key::Escape)]
    close: Button,
}

#[derive(Settings)]
struct View {
    #[toggle(default = true)]
    shake: bool,
}

fn bank(mut records: ResMut<'_, Records>) {
    records.0 += 1;
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
fn close(menu: MyInput<'_, Menu>, mut closed: Screen<'_, u32>) {
    *closed += u32::from(menu.close.pressed);
}

/// The game, or with `more` a build whose changed world cannot take the running one over.
fn build(more: bool) -> Game {
    let game = Game::new("Progress")
        .saved::<Records>(RECORDS)
        .local_options::<View>()
        .scene(|scene: &mut Scene| {
            scene.rules(bank);
            scene.each_frame(close);
        });
    if more { game.resource(More) } else { game }
}

fn running(game: TestGame) -> RunningGame {
    #[cfg(feature = "multiplayer")]
    return RunningGame::Solo(Box::new(game));
    #[cfg(not(feature = "multiplayer"))]
    game
}

fn closes(game: &mut TestGame, key: Key) -> bool {
    let closed = |game: &TestGame| game.screen.value::<u32>().unwrap_or_default();
    let before = closed(game);
    game.screen().key(key, true);
    game.screen().key(key, false);
    game.screen().advance(seconds(0.01)).expect("a picture");
    game.screen().picture(true).expect("a picture");
    closed(game) != before
}

/// Go on in the next build, as a saved change does.
fn change(game: &mut RunningGame, next: Game, keeps_the_world: bool) {
    let handoff = game.take_reload_handoff().expect("a world to hand over");
    let (next, outcome) = content::start(game, next, handoff).expect("the next build");
    assert_eq!(outcome.kept_world, keeps_the_world);
    content::replace(game, next, &Assets::default());
}

/// The records on the disk, once every write has ended.
fn on_disk(folder: &std::path::Path) -> u32 {
    let mut game = build(false);
    game.description.save_setup.backend = Backend::native(folder.to_owned());
    game.test()
        .expect("a game")
        .saved::<Records>()
        .expect("records")
        .0
}

#[test]
fn a_saved_change_keeps_what_the_player_keeps() {
    for (choices_kept, more) in [(true, false), (true, true), (false, false)] {
        let folder = Scratch::new("kept-over-a-reload");
        let mut first = build(false);
        first.description.save_setup.backend = Backend::native(folder.path().to_owned());
        let mut first = first.test().expect("a game");
        if choices_kept {
            first.use_choices_in(folder.path()).expect("a folder");
        }
        first.step_ticks(5).expect("ticks");
        first
            .screen()
            .edit_setting("view.shake", false)
            .expect("a setting");
        let close = crate::frame::pad::field_key(crate::names::type_name::<Menu>(), "close");
        let remap = first.screen.input.remap.get_mut();
        remap.bindings.push((close, vec!["Key::Q".to_owned()]));
        remap.changed = true;
        let mut game = running(first);
        assert!(closes(&mut game, Key::Q));

        // Twice, since the second build has to hand on what it was handed.
        for ticks in [15, 25] {
            let more = more && ticks == 15;
            change(&mut game, build(more), !more);
            assert!(closes(&mut game, Key::Q), "the player's own control");
            assert!(!closes(&mut game, Key::Escape));
            let panel = game.screen().settings_panel().expect("a panel");
            assert_eq!(panel.value("view.shake"), Some(false.into()));
            assert_eq!(game.saved::<Records>().expect("records").0, ticks - 10);
            game.step_ticks(10).expect("ticks");
            assert_eq!(game.saved::<Records>().expect("records").0, ticks);
            if more {
                break;
            }
        }
        game.screen()
            .edit_setting("view.shake", true)
            .expect("a setting");
        game.screen()
            .edit_setting("view.shake", false)
            .expect("a setting");
        drop(game);
        assert_eq!(on_disk(folder.path()), if more { 15 } else { 25 });
        let kept = |name: &str| std::fs::read_to_string(folder.join(name)).ok();
        assert_eq!(kept("settings.json").is_some(), choices_kept);
        if choices_kept {
            assert!(kept("settings.json").unwrap().contains("false"));
            assert!(kept("bindings.json").unwrap().contains("Key::Q"));
        }
    }
}

#[derive(Actions)]
struct Run {
    #[bind(Keys::A_D, Pad::LEFT_STICK_X)]
    go: Axis,
}

#[derive(Component)]
struct Runner(Num);

fn runner() -> impl Spawn {
    (Runner(Num::ZERO),)
}

fn run(runner: &mut Runner, run: &Run) {
    runner.0 += *run.go;
}

/// A yard for two, or with `more` one whose changed world cannot take the running one over.
fn yard(more: bool) -> Game {
    let game = Game::new("Yard").local_players(LocalPlayers::up_to(2));
    let game = game.scene(|scene: &mut Scene| {
        scene.players().spawn(runner).control(run);
    });
    if more { game.resource(More) } else { game }
}

/// Two people in it, the first at the keys and the second with this pad, who have both let go.
fn two_in_a_yard() -> (RunningGame, PadId, Player) {
    let mut game = yard(false).test().expect("a game");
    let mut game = {
        game.screen().key(Key::D, true);
        game.step().expect("a tick");
        game.screen().key(Key::D, false);
        running(game)
    };
    let pad = game.plug_in_pad();
    for button in [Pad::START, Pad::SOUTH] {
        game.pad(pad).press(button);
        game.step().expect("a tick");
    }
    let second = game.players().iter().nth(1).expect("a second player");
    (game, pad, second)
}

/// How far each player goes in a tick, by seat.
fn moved(game: &mut TestGame) -> Vec<(Player, Num)> {
    let places = |game: &TestGame| -> Vec<_> {
        let players = game.players().iter();
        let at = |player| {
            let character = game.character(player).expect("their character");
            game.get::<Runner>(character).expect("a runner").0
        };
        players.map(|player| (player, at(player))).collect()
    };
    let before = places(game);
    game.step().expect("a tick");
    let after = places(game).into_iter().zip(before);
    after
        .map(|((player, now), (_, before))| (player, now - before))
        .collect()
}

#[test]
fn whoever_touches_a_device_first_after_a_saved_change_has_their_own() {
    let (mut game, pad, second) = two_in_a_yard();
    change(&mut game, yard(false), true);
    game.pad(pad).stick(Pad::LEFT_STICK, 1.0, 0.0);
    assert_eq!(
        moved(&mut game),
        [(Player::FIRST, num(0.0)), (second, num(1.0))]
    );
    game.screen().key(Key::A, true);
    assert_eq!(
        moved(&mut game),
        [(Player::FIRST, num(-1.0)), (second, num(1.0))]
    );
}

#[test]
fn somebody_who_plays_on_alone_is_the_same_player_after_a_saved_change() {
    let (mut game, pad, second) = two_in_a_yard();
    game.screen
        .seats
        .wishes
        .get_mut()
        .push(Wish::Leave(Player::FIRST));
    game.grant_seat_wishes();
    game.step().expect("a tick");
    change(&mut game, yard(false), true);
    game.pad(pad).stick(Pad::LEFT_STICK, 1.0, 0.0);
    assert_eq!(moved(&mut game), [(second, num(1.0))]);
    game.pad(pad).stick(Pad::LEFT_STICK, 0.0, 0.0);
    game.screen().key(Key::A, true);
    assert_eq!(moved(&mut game), [(second, num(-1.0))]);
    game.screen().key(Key::A, false);

    // A world that had to begin again has only the first player, whom they play now.
    change(&mut game, yard(true), false);
    game.pad(pad).stick(Pad::LEFT_STICK, 1.0, 0.0);
    assert_eq!(moved(&mut game), [(Player::FIRST, num(1.0))]);
}

#[test]
#[cfg(all(feature = "sound", feature = "dev", target_os = "macos"))]
fn the_ticks_go_on_after_a_saved_change_however_long_the_game_ran() {
    let game = Game::new("Long").scene(|_: &mut Scene| {}).test();
    let hosted =
        super::Hosted::new(game.expect("a game"), Assets::default(), None).expect("a host");
    let mut unseen = hosted.unseen([640, 360]).expect("a run");
    let play = |unseen: &mut super::unseen::Unseen, pictures: std::ops::Range<u32>| {
        let before = unseen.tick();
        for picture in pictures {
            let now = std::time::Duration::from_micros(16_667) * picture;
            unseen.picture(now).expect("a picture");
        }
        unseen.tick() - before
    };
    assert_eq!(play(&mut unseen, 0..200), 199);
    unseen
        .world
        .renew_clock()
        .expect("the next program's clock");
    assert_eq!(play(&mut unseen, 200..300), 99);
    // The pause is taken by one more tick.
    unseen.world.game.borrow_mut().pause();
    assert_eq!(play(&mut unseen, 300..302), 1);
    unseen
        .world
        .renew_clock()
        .expect("the next program's clock");
    assert_eq!(play(&mut unseen, 302..400), 0);
}
