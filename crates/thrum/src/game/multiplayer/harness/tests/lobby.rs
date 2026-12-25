use crate::game::multiplayer::tests::fixture_game;
use crate::prelude::*;

#[derive(Content)]
struct MapChoice {
    number: u16,
}

#[derive(Resource, Default)]
struct Setup(u16);

#[derive(Scene, Default)]
struct RegionA(u16);

#[derive(Scene)]
struct RegionB(u16);

#[derive(Save)]
struct Checkpoint(u16);

#[derive(Command)]
struct Travel;

fn panel(ui: &mut Ui<'_>, draft: &mut Setup, choices: Content<'_, MapChoice>) {
    for (_, choice) in choices.iter() {
        if ui.button(format!("Map {}", choice.number)).clicked() {
            draft.0 = choice.number;
        }
    }
}

mod rules {
    use super::*;

    pub(super) fn stepper() -> impl Spawn {
        (Stepped(Num::ZERO),)
    }

    pub(super) fn step_on(stepped: &mut Stepped, step: &Step) {
        stepped.0 += *step.go;
    }

    pub(super) fn saved(checkpoint: &Checkpoint) -> RegionB {
        RegionB(checkpoint.0)
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "rule parameters are value loans"
    )]
    pub(super) fn travel(
        mut commands: Commands<'_, Travel>,
        setup: Res<'_, Setup>,
        mut scenes: Scenes<'_>,
    ) {
        if commands.read().next().is_some() {
            scenes.go_to(RegionB(setup.0));
        }
    }

    pub(super) fn home(mut commands: Commands<'_, Travel>, mut scenes: Scenes<'_>) {
        if commands.read().next().is_some() {
            scenes.go_to(Lobby);
        }
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "rule parameters are value loans"
    )]
    pub(super) fn record(
        region: Res<'_, RegionB>,
        restored: Restored<'_, Checkpoint>,
        mut visible: ResMut<'_, Readback>,
    ) {
        visible.0 = restored.get().map(|save| save.0);
        if let Some(value) = visible.0 {
            assert_eq!(region.0, value);
        }
    }
}

#[derive(Resource, Default)]
struct Readback(Option<u16>);

fn outside(checkpoint: &Checkpoint) -> RegionB {
    RegionB(checkpoint.0)
}

fn describe(lobby: StandardLobby) -> Game {
    Game::new("Routes")
        .max_entities(8)
        .add(crate::RulesModule::declared(
            module_path!(),
            "crate::game::multiplayer::harness::tests::lobby::rules",
            None,
            None,
            (None, None, "thrum-engine", None),
        ))
        .multiplayer(Multiplayer::players(1..=4))
        .lobby(lobby.ready_up().starts(RegionA(1)).host_panel(panel))
        .resource(Readback::default())
        .scene(|region: &mut Scene<RegionA>| {
            region.accepts::<RegionB>();
            region.rules(rules::travel);
        })
        .scene(|region: &mut Scene<RegionB>| {
            region.accepts::<Lobby>();
            region.on_enter(rules::record);
            region.rules(rules::home);
        })
}

fn routes() -> Game {
    describe(Lobby::standard().continues_with(Slot::AUTO, rules::saved))
}

fn setup_wire(panel: bool) -> Game {
    let lobby = Lobby::standard().starts(RegionA(1));
    let game = Game::new("Setup wire")
        .max_entities(8)
        .multiplayer(Multiplayer::players(1..=2));
    let game = if panel {
        game.lobby(lobby.host_panel(self::panel))
    } else {
        game.lobby(lobby).resource(Setup::default())
    };
    fixture_game(game.scene(|_: &mut Scene<RegionA>| {}))
}

#[test]
fn hello_requires_the_lobby_setup_decoder_not_just_the_resource() {
    use crate::game::multiplayer::tests::baseline::assert_rule_set_refused;

    // The setup resource and starting scene are identical. In both directions
    // the only rule-visible difference is who can decode the setup action.
    let with_fixture = |panel| {
        setup_wire(panel)
            .test_setup()
            .with_content("cave", MapChoice { number: 8 })
            .game
    };
    assert_rule_set_refused(with_fixture(true), with_fixture(false));
    assert_rule_set_refused(with_fixture(false), with_fixture(true));

    let mut table = TestMatch::setup(|| setup_wire(true))
        .with_content("cave", MapChoice { number: 8 })
        .start_match()
        .unwrap();
    let peer = table.join(Link::delayed(seconds(0.03))).unwrap();
    table.step_for(seconds(0.25)).unwrap();
    let before = table.peer(peer).committed_tick();
    table.host().screen().click("Map 8").unwrap();
    table.step_for(seconds(0.5)).unwrap();
    assert_eq!(table.host().resource::<Setup>().unwrap().0, 8);
    assert_eq!(table.peer(peer).resource::<Setup>().unwrap().0, 8);
    let after = table.peer(peer).committed_tick();
    assert!(after > before + 10);
    assert!(table.digests_agree());
    table.step_for(seconds(0.25)).unwrap();
    assert!(table.peer(peer).committed_tick() > after + 8);
    assert!(table.digests_agree());
    println!(
        "Hello refused incompatible setup decoders before play. The matching guest confirmed Map 8 and advanced from tick {before} through tick {after} to tick {}.",
        table.peer(peer).committed_tick()
    );
}

#[derive(Actions)]
struct Step {
    #[bind(Keys::A_D, Pad::LEFT_STICK_X)]
    go: Axis,
}

#[derive(Component)]
struct Stepped(Num);

#[derive(Actions)]
struct Looks {
    #[bind(Mouse::look_x())]
    look: Heading,
}

fn couch(looks: bool) -> crate::TestGame {
    let lobby = Lobby::standard().starts(RegionA(0));
    let game = Game::new("Couch").multiplayer(Multiplayer::players(1..=2));
    let game = game.lobby(lobby).scene(move |scene: &mut Scene<RegionA>| {
        scene
            .players()
            .spawn(rules::stepper)
            .control(rules::step_on);
        if looks {
            scene.camera(Camera3d::orbiting_my_character().look(Looks::LOOK));
        }
    });
    let mut game = fixture_game(game).test().unwrap();
    game.screen().key(Key::D, true);
    game.screen().key(Key::D, false);
    game.screen().advance(seconds(0.016)).unwrap();
    game
}

#[test]
fn a_second_pad_joins_in_the_lobby_and_both_play_on_from_it() {
    let mut game = couch(false);
    let pad = game.plug_in_pad();
    game.screen().advance(seconds(0.016)).unwrap();
    assert!(
        game.screen()
            .has_text("Press Start on a pad to play together here.")
    );
    for button in [Pad::START, Pad::SOUTH] {
        game.pad(pad).press(button);
        game.step().unwrap();
        game.screen().advance(seconds(0.016)).unwrap();
    }
    assert!(game.screen().has_text("Player 1 / Keyboard"));
    assert!(game.screen().has_text("Player 2 / Pad"));
    assert!(!game.screen().has_text("Host"));
    game.screen().click("Play together").unwrap();
    for _ in 0..2 {
        game.step().unwrap();
        game.screen().advance(seconds(0.016)).unwrap();
    }
    let friend = game.players().iter().nth(1).expect("a second player");
    game.pad(pad).stick(Pad::LEFT_STICK, 1.0, 0.0);
    game.step().unwrap();
    let character = game.character(friend).unwrap();
    assert_eq!(game.get::<Stepped>(character).unwrap().0, num(1.0));
}

#[test]
fn a_match_game_whose_camera_turns_with_a_look_seats_one_here_until_it_says_more() {
    let mut game = couch(true);
    let pad = game.plug_in_pad();
    game.pad(pad).press(Pad::START);
    game.step().unwrap();
    game.screen().advance(seconds(0.016)).unwrap();
    assert!(!game.screen().has_text("One more player?"));
}

#[test]
fn ready_and_setup_travel_with_the_match_and_everyone_returns() {
    use super::super::{Link, TestMatch};

    let mut solo = routes()
        .test_setup()
        .with_content("cave", MapChoice { number: 8 })
        .start()
        .unwrap();
    solo.screen().click("Map 8").unwrap();
    solo.step().unwrap();
    solo.screen().click("Play alone").unwrap();
    solo.step().unwrap();
    assert_eq!(solo.resource::<Setup>().unwrap().0, 8);
    assert_eq!(solo.send(Travel), Delivery::Queued);
    solo.step().unwrap();
    assert_eq!(solo.scene::<RegionB>().unwrap().0, 8);

    let mut table = TestMatch::setup(|| fixture_game(routes()))
        .with_content("cave", MapChoice { number: 8 })
        .with_content("forest", MapChoice { number: 4 })
        .with_save(Slot::AUTO, Checkpoint(24))
        .start_match()
        .unwrap();
    let peer = table.join(Link::default()).unwrap();
    table.step_for(seconds(1)).unwrap();
    table.host().screen().click("Ready").unwrap();
    table.peer(peer).screen().click("Ready").unwrap();
    table.host().screen().click("Map 8").unwrap();
    table.step_for(seconds(0.5)).unwrap();
    assert!(table.host().screen().has_text("Player 2 / Here / Ready"));
    assert!(
        table
            .peer(peer)
            .screen()
            .has_text("Player 1 / Here / Ready")
    );
    assert_eq!(table.peer(peer).resource::<Setup>().unwrap().0, 8);

    table.host().start().unwrap();
    table.step_for(seconds(0.5)).unwrap();
    assert_eq!(table.host().scene::<RegionA>().unwrap().0, 1);
    assert_eq!(table.peer(peer).scene::<RegionA>().unwrap().0, 1);
    assert_eq!(table.host().resource::<Setup>().unwrap().0, 8);
    assert_eq!(table.peer(peer).resource::<Setup>().unwrap().0, 8);
    assert_eq!(table.host().send(Travel), Delivery::Queued);
    table.step_for(seconds(0.5)).unwrap();
    let read = table.peer(peer).resource::<Readback>().unwrap();
    assert_eq!(read.0, None);
    assert_eq!(table.peer(peer).scene::<RegionB>().unwrap().0, 8);
    assert_eq!(table.host().scene::<RegionB>().unwrap().0, 8);
    assert_eq!(table.host().send(Travel), Delivery::Queued);
    table.step_for(seconds(0.5)).unwrap();
    assert!(table.host().in_scene::<Lobby>() && table.peer(peer).in_scene::<Lobby>());
    assert!(table.digests_agree());
    println!(
        "Both ready marks and Map 8 arrived, Start entered A, travel read 8 in B, and both returned"
    );
}

#[test]
fn continue_selects_the_saved_region_and_refuses_an_outside_selector() {
    use super::super::{Link, TestMatch};

    fn invalid() -> Game {
        describe(Lobby::standard().continues_with(Slot::AUTO, outside))
    }
    let Err(error) = TestMatch::new(|| fixture_game(invalid())) else {
        panic!("the selector must be in the rules module")
    };
    assert_eq!(error.code(), "T0208");
    assert!(error.to_string().contains("outside"));

    let mut table = TestMatch::setup(|| fixture_game(routes()))
        .with_save(Slot::AUTO, Checkpoint(24))
        .start_match()
        .unwrap();
    let peer = table.join(Link::default()).unwrap();
    table.step_for(seconds(1)).unwrap();
    table.host().continue_saved().unwrap();
    table.step_for(seconds(0.5)).unwrap();
    for world in [
        table.host().resource::<Readback>(),
        table.peer(peer).resource::<Readback>(),
    ] {
        let read = world.unwrap();
        assert_eq!(read.0, Some(24));
    }
    assert!(table.digests_agree());
    assert_eq!(table.host().scene::<RegionB>().unwrap().0, 24);
    assert_eq!(table.peer(peer).scene::<RegionB>().unwrap().0, 24);
    println!(
        "Continue selected saved Region B on both worlds and rejected an outside selector at registration"
    );
}

#[test]
fn continue_restores_the_host_checkpoint_in_the_starting_scene() {
    use super::super::{Link, TestMatch};

    for (resume, expected) in [(true, 23), (false, 1)] {
        let mut table = TestMatch::setup(|| fixture_game(super::journey()))
            .with_save(Slot::AUTO, super::Checkpoint(23))
            .start_match()
            .unwrap();
        let peer = table.join(Link::default()).unwrap();
        table.step_for(seconds(1)).unwrap();
        assert!(table.peer(peer).save_bytes(Slot::AUTO).unwrap().is_none());
        if resume {
            table.host().continue_saved().unwrap();
        } else {
            // A physical key arrives in the picture path before the match
            // admits the Start request on a later tick.
            table.host().screen().key(Key::F, true);
            table.host().screen().picture(true).unwrap();
            table.host().screen().key(Key::F, false);
            assert!(table.host().in_scene::<Lobby>());
        }
        table.step_for(seconds(0.5)).unwrap();
        assert_eq!(
            table.host().resource::<super::Progress>().unwrap().0,
            expected
        );
        assert_eq!(
            table.peer(peer).resource::<super::Progress>().unwrap().0,
            expected
        );
        assert!(table.digests_agree());
    }
    println!(
        "Continue restored 23 from the host checkpoint across the table and Start entered at 1"
    );
}

/// Sixteen names, the buttons and all fit beside each other in a window, a phone held either way and a small page.
#[test]
#[cfg(all(feature = "ui", target_os = "macos"))]
fn a_lobby_of_sixteen_says_all_of_it_on_every_screen() -> Result {
    let fair = || {
        let game = Game::new("Fair").max_entities(32);
        let game = game.multiplayer(Multiplayer::players(1..=16));
        let lobby = Lobby::standard().ready_up().starts(RegionA(1));
        fixture_game(game.lobby(lobby).scene(|_: &mut Scene<RegionA>| {}))
    };
    let mut table = TestMatch::setup(fair)
        .tick_cost(seconds(0.01))
        .start_match()?;
    for _ in 1..16 {
        table.join(Link::default())?;
    }
    table.step_for(seconds(0.1))?;
    let host = table.host();
    assert!(host.screen().has_text("Seats 16 / 16"));
    assert!(host.screen().has_text("Player 16 / Here"));
    for (size, density) in [
        ([1280, 720], 1.0),
        ([800, 450], 1.0),
        ([2532, 1170], 3.0),
        ([1170, 2532], 3.0),
    ] {
        let cut = host.screen().cut_text(size, density)?;
        assert!(cut.is_empty(), "{size:?}: {cut:?}");
    }
    Ok(())
}
