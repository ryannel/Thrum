use crate::game::multiplayer::tests::fixture_game;
use thrum_network::session::{ClientState, Refusal};

use super::super::tests::seats::{Arrivals, Award, two_seats};
use crate::prelude::*;

#[derive(Scene, Default)]
struct Arena;

#[derive(Scene, Default)]
struct Menu;

fn request_arena(mut ui: Ui<'_>, mut request: Request<'_>) {
    if ui.button("Enter arena").clicked() {
        request.scene(Arena);
    }
}

fn menu_game() -> Game {
    Game::new("Menu")
        .multiplayer(Multiplayer::players(1..=2))
        .scene(|scene: &mut Scene<Menu>| {
            scene.accepts::<Arena>();
            scene.each_frame(request_arena);
        })
        .scene(|_: &mut Scene<Arena>| {})
}

fn count_sketch() {}

fn sketch() -> Game {
    Game::new("Sketch")
        .multiplayer(Multiplayer::players(1..=2))
        .scene(|scene: &mut Scene| {
            scene.rules(count_sketch);
        })
}

fn checked_sketch() -> Game {
    sketch().add(crate::RulesModule::declared(
        module_path!(),
        module_path!(),
        None,
        None,
        (None, None, "checked-sketch", None),
    ))
}

#[test]
fn match_start_requires_a_declared_rules_module() {
    sketch().test().unwrap().step().unwrap();
    let Err(error) = TestMatch::new(sketch) else {
        panic!("match admitted a sketch")
    };
    assert!(error.to_string().contains("count_sketch"), "{error}");
    assert!(
        error
            .to_string()
            .contains(".add(rules_module!(crate::rules))"),
        "{error}"
    );
    let mut table = TestMatch::new(checked_sketch).unwrap();
    let peer = table.join(Link::default()).unwrap();
    table.step_for(seconds(0.5)).unwrap();
    assert!(table.peer(peer).my_player().is_ok());
    assert!(table.digests_agree());
}

#[test]
fn an_ordinary_scene_request_is_admitted_from_the_listen_host_only() {
    let mut solo = menu_game().test().unwrap();
    solo.screen().click("Enter arena").unwrap();
    solo.step().unwrap();
    assert!(solo.in_scene::<Arena>());

    let mut table = TestMatch::new(|| fixture_game(menu_game())).unwrap();
    let peer = table.join(Link::delayed(seconds(0.12))).unwrap();
    table.step_for(seconds(1)).unwrap();
    table.peer(peer).screen().click("Enter arena").unwrap();
    table.step_for(seconds(0.5)).unwrap();
    assert!(table.host().in_scene::<Menu>());
    assert!(table.peer(peer).in_scene::<Menu>());

    table.host().screen().click("Enter arena").unwrap();
    table.step_for(seconds(0.5)).unwrap();
    assert!(table.host().in_scene::<Arena>());
    assert!(table.peer(peer).in_scene::<Arena>());
    assert!(table.digests_agree());
}

#[derive(Resource, Default)]
struct EditRate(u32);

#[derive(Resource, Default)]
struct EditTotal(u32);

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
fn accumulate(rate: Res<'_, EditRate>, mut total: ResMut<'_, EditTotal>) {
    total.0 += rate.0;
}

fn edited_game() -> Game {
    Game::new("Table edits")
        .max_entities(2)
        .multiplayer(Multiplayer::players(1..=2))
        .component::<Transform2d>()
        .resource(EditRate::default())
        .resource(EditTotal::default())
        .scene(|scene: &mut Scene| {
            scene.rules(accumulate);
        })
}

#[test]
fn table_edits_share_one_boundary_with_a_delayed_peer() {
    let mut table = TestMatch::new(|| fixture_game(edited_game())).unwrap();
    let peer = table.join(Link::delayed(seconds(0.12))).unwrap();
    table.step_for(seconds(1)).unwrap();
    let tick = table.host().committed_tick();
    assert_ne!(table.peer(peer).committed_tick(), tick);
    table.set_resource(EditRate(1)).unwrap();
    let entity = table.spawn((Transform2d::at(1, 2),)).unwrap();
    table.set(entity, Transform2d::at(3, 4)).unwrap();
    table
        .run(|mut total: ResMut<'_, EditTotal>| total.0 = 5)
        .unwrap();
    assert_eq!(table.host().committed_tick(), tick);
    assert_eq!(table.peer(peer).committed_tick(), tick);
    assert_eq!(
        table
            .peer(peer)
            .get::<Transform2d>(entity)
            .unwrap()
            .position,
        vec2(3, 4)
    );
    let mut previous = tick;
    for _ in 0..60 {
        table.step_for(seconds(1.0 / 60.0)).unwrap();
        assert!(table.digests_agree());
        let peer_game = table.peer(peer);
        assert!(peer_game.committed_tick() >= previous);
        previous = peer_game.committed_tick();
        assert_eq!(
            u64::from(peer_game.resource::<EditTotal>().unwrap().0),
            5 + peer_game.committed_tick() - tick
        );
    }
    assert!(previous > tick);
    println!(
        "Table edits shared tick {tick}, continued through peer tick {previous}, and agreed on the resource and digest across 60 steps"
    );
}

fn picture_game() -> Game {
    Game::new("Pictures")
        .max_entities(4)
        .multiplayer(Multiplayer::players(1..=4))
        .scene(|scene: &mut Scene| {
            let mut pictures = 0;
            scene.each_frame(move |mut ui: Ui<'_>| {
                pictures += 1;
                ui.text(format!("Picture {pictures}"));
            });
        })
}

#[test]
fn host_and_guest_register_independent_frame_callbacks() {
    let mut table = TestMatch::new(|| fixture_game(picture_game())).unwrap();
    assert!(table.host().screen().has_text("Picture 1"));
    let peer = table.join(Link::delayed(seconds(0.12))).unwrap();
    assert!(table.peer(peer).my_player().is_err());
    table.step_for(seconds(2)).unwrap();
    assert_eq!(table.peer(peer).my_player().unwrap().index(), 1);
    assert!(table.peer(peer).screen().has_text("Picture 1"));
    assert!(table.host().screen().has_text("Picture 2"));
    assert!(table.host().screen().has_text("Picture 3"));
    assert!(table.peer(peer).screen().has_text("Picture 2"));
    assert!(table.digests_agree());
    println!("Host and peer frame callbacks retain independent captured state");
}

fn lobby_game() -> Game {
    Game::new("Full lobby")
        .multiplayer(Multiplayer::players(1..=2))
        .lobby(Lobby::standard().starts(Arena))
        .add(crate::game::multiplayer::tests::seats::add_two_seat_rules::<Arena>)
}

#[test]
fn public_match_join_reports_full_and_token_resumes_the_same_stay() {
    let mut table = TestMatch::new(|| fixture_game(lobby_game())).unwrap();
    table.host().start().unwrap();
    table.step_for(seconds(0.25)).unwrap();
    assert!(table.host().in_scene::<Arena>());
    let peer = table.join(Link::default()).unwrap();
    table.step_for(seconds(1)).unwrap();
    let player = table.peer(peer).my_player().unwrap();
    let character = table.peer(peer).my_character().unwrap();
    let offer = table.peer(peer).offer::<u8>(player).unwrap().offer;
    let progress = table.host().resource::<Arrivals>().unwrap().0;
    assert!(
        table
            .host()
            .events::<PlayerJoined>()
            .iter()
            .any(|entry| entry.player == player)
    );
    let token = table.peers[peer.0].replica.token().unwrap();

    for away in [false, true] {
        if away {
            table.disconnect(peer);
            table.step_for(seconds(0.5)).unwrap();
            assert!(matches!(
                table.host().players().status(player),
                PlayerStatus::Away { .. }
            ));
        }
        let error = table.join(Link::default()).unwrap_err();
        assert_eq!(error.code(), "T0801");
        let rejected = table.refused.as_mut().unwrap();
        assert_eq!(
            rejected.replica.state(),
            &ClientState::Refused(Refusal::Full)
        );
        let world = rejected.replica.world_mut();
        assert!(world.game.screen().has_text("The match is full."));
        assert!(world.game.players().iter().next().is_none());
        assert!(!world.game.alive(character));
        let joins = table.host().events::<PlayerJoined>();
        assert_eq!(joins.len(), 0);
        assert_eq!(table.host().resource::<Arrivals>().unwrap().0, progress);
        assert_eq!(table.host().count::<With<Transform2d>>(), 2);
    }

    table.reconnect(peer).unwrap();
    table.step_for(seconds(1)).unwrap();
    assert!(table.peers[peer.0].replica.token() == Some(token));
    assert_eq!(table.peer(peer).my_player().unwrap(), player);
    assert_eq!(table.peer(peer).my_character().unwrap(), character);
    assert_eq!(table.peer(peer).offer::<u8>(player).unwrap().offer, offer);
    assert!(table.digests_agree());
    table.peer(peer).screen().choose(2u8).unwrap();
    table.step_for(seconds(0.5)).unwrap();
    assert_eq!(table.host().resource::<Award>().unwrap().0, 2);
    assert_eq!(table.peer(peer).resource::<Award>().unwrap().0, 2);
    assert!(table.peer(peer).offer::<u8>(player).is_none());
    assert!(table.digests_agree());
    table.set_resource(Arrivals(23)).unwrap();
    assert_eq!(table.host().resource::<Arrivals>().unwrap().0, 23);
    assert_eq!(table.peer(peer).resource::<Arrivals>().unwrap().0, 23);
    assert!(table.peer(peer).despawn(character).unwrap());
    assert_eq!(table.peer(peer).my_player().unwrap(), player);
    assert!(table.peer(peer).my_character().is_err());
    println!(
        "Full refused in SESSION, TestMatch and the lobby while here and away. Token returned {player:?}, {character:?}, and {offer:?}."
    );
}

#[test]
fn unmodified_solo_rules_run_without_session_from_the_same_lobby() {
    let mut solo = lobby_game().test().unwrap();
    solo.screen().click("Play alone").unwrap();
    solo.step().unwrap();
    assert!(solo.in_scene::<Arena>());
    assert_eq!(solo.players().count(), 1);
    assert!(solo.my_character().is_ok());
    // The seat rehearsal does not require the standard lobby to start a game.
    let mut table = TestMatch::new(|| fixture_game(two_seats())).unwrap();
    assert_eq!(table.host().players().count(), 1);
}

#[test]
fn solo_uses_the_same_offer_choice_as_the_returning_guest() {
    let mut solo = lobby_game()
        .start(std::sync::Arc::new(Arena), 0, crate::game::DEFAULT_HISTORY)
        .unwrap();
    solo.step_for(seconds(0.4)).unwrap();
    solo.screen().choose(2u8).unwrap();
    solo.step_for(seconds(0.5)).unwrap();
    assert_eq!(solo.resource::<Award>().unwrap().0, 2);
}

#[derive(Save)]
struct Checkpoint(u32);

#[derive(Resource, Default)]
struct Progress(u32);

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are value loans"
)]
fn resume(save: Restored<'_, Checkpoint>, mut progress: ResMut<'_, Progress>) {
    progress.0 = save.get().map_or(1, |save| save.0);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are value loans"
)]
fn capture(progress: Res<'_, Progress>) -> Checkpoint {
    Checkpoint(progress.0)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are value loans"
)]
fn arena_saves(mut ui: Ui<'_>, saves: Saves<'_>, mut request: Request<'_>) {
    ui.text(if saves.can_save::<Checkpoint>() {
        "Can save"
    } else {
        "Cannot save"
    });
    if ui.button("Save progress").clicked() {
        saves.save::<Checkpoint>(Slot::AUTO);
    }
    if ui.button("Restore progress").clicked() {
        request.scene(Arena).restoring::<Checkpoint>(Slot::AUTO);
    }
}

fn journey() -> Game {
    Game::new("Windowless journey")
        .add(crate::RulesModule::declared(
            module_path!(),
            module_path!(),
            Some("windowless-journey"),
            None,
            (None, None, "windowless-journey", None),
        ))
        .multiplayer(Multiplayer::players(1..=4))
        .save(capture)
        .lobby(
            Lobby::standard()
                .starts(Arena)
                .continues::<Checkpoint>(Slot::AUTO),
        )
        .resource(Progress::default())
        .scene(|arena: &mut Scene<Arena>| {
            arena.accepts::<Arena>();
            arena.on_enter(resume);
            arena.each_frame(arena_saves);
        })
}

#[test]
fn a_windowless_startup_checkpoint_belongs_to_the_world_not_the_first_guest() {
    for (resume, expected) in [(true, 23), (false, 1)] {
        let mut table = TestMatch::setup(|| fixture_game(journey()))
            .with_save(Slot::AUTO, Checkpoint(23))
            .start_match_with_no_window()
            .unwrap();
        table.host().start_recording().unwrap();
        let peer = table.join(Link::default()).unwrap();
        table.step_for(seconds(1)).unwrap();
        assert!(table.peer(peer).screen().has_text("Lobby"));
        assert!(table.peer(peer).save_bytes(Slot::AUTO).unwrap().is_none());
        assert!(
            table
                .peer(peer)
                .resource::<super::super::lobby::LobbyCheckpoint>()
                .is_ok_and(|save| save.held())
        );
        if resume {
            table.peer(peer).continue_saved().unwrap();
        } else {
            table.peer(peer).start().unwrap();
        }
        table.step_for(seconds(1)).unwrap();
        assert_eq!(table.host().resource::<Progress>().unwrap().0, expected);
        assert!(
            table
                .host()
                .resource::<super::super::lobby::LobbyCheckpoint>()
                .is_err()
        );
        assert_eq!(table.peer(peer).resource::<Progress>().unwrap().0, expected);
        assert!(
            table
                .peer(peer)
                .resource::<super::super::lobby::LobbyCheckpoint>()
                .is_err()
        );
        assert!(table.digests_agree());
        assert!(table.peer(peer).screen().has_text("Cannot save"));
        for (action, reason) in [
            ("Save progress", "no host screen"),
            ("Restore progress", "continues"),
        ] {
            table.peer(peer).screen().click(action).unwrap();
            let SaveStatus::Failed(issue) = table.peer(peer).save_status(Slot::AUTO) else {
                panic!("a windowless host must refuse {action} on its lowest seat");
            };
            assert!(issue.contains(reason), "{issue}");
        }
        let digest = table.host().digest();
        let tick = table.host().committed_tick();
        let recording = table.host().finish_recording().unwrap();
        assert!(recording.checkpoint_is_only_at_entry(Slot::AUTO));
        let replay = journey()
            .test_setup()
            .with_save(Slot::AUTO, Checkpoint(999))
            .game
            .play_run(recording)
            .unwrap();
        assert_eq!((replay.committed_tick(), replay.digest()), (tick, digest));
        assert_eq!(replay.resource::<Progress>().unwrap().0, expected);
    }
    println!(
        "The windowless checkpoint was in neither guest's local slot and left the world after both Start and Continue"
    );
}

#[derive(Actions)]
struct Buttons {
    #[bind(Key::Space)]
    shoot: Button,
}

#[derive(Resource, Default)]
struct Presses(u16);

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are value loans"
)]
fn delayed_presses(mut total: ResMut<'_, Presses>, pressed: Inputs<'_, Buttons>) {
    for (_, map) in pressed.iter() {
        total.0 += u16::from(map.shoot.presses);
    }
}

fn press_game() -> Game {
    Game::new("Repeated input")
        .multiplayer(Multiplayer::players(1..=4).pause(Pausing::Anyone))
        .resource(Presses::default())
        .scene(|scene: &mut Scene| scene.rules(delayed_presses))
}

fn lose_datagrams(table: &mut TestMatch, peer: Peer, lose: bool) {
    table.peers[peer.0]
        .carrier
        .recondition(thrum_transport::memory::Conditioner {
            delay_ms: 0,
            jitter_ms: 0,
            loss_ppm: if lose { 1_000_000 } else { 0 },
            ..thrum_transport::memory::Conditioner::default()
        })
        .unwrap();
}

#[test]
fn a_late_press_and_one_across_neutral_are_each_admitted_once() {
    let mut table = TestMatch::new(|| fixture_game(press_game())).unwrap();
    let peer = table.join(Link::default()).unwrap();
    table.step_for(seconds(1)).unwrap();
    for (count, outage) in [(1, seconds(0.1)), (2, seconds(0.65))] {
        lose_datagrams(&mut table, peer, true);
        table.peer(peer).press(Buttons::SHOOT);
        table.step_for(outage).unwrap();
        assert_eq!(table.host().resource::<Presses>().unwrap().0, count - 1);
        lose_datagrams(&mut table, peer, false);
        table.step_for(seconds(1)).unwrap();
        assert_eq!(table.host().resource::<Presses>().unwrap().0, count);
        assert_eq!(table.peer(peer).resource::<Presses>().unwrap().0, count);
        assert!(table.digests_agree());
    }
    println!("Late frame and neutral gap each delivered one press");
}

#[test]
fn dropped_frames_through_unpause_do_not_revive_a_paused_press() {
    let mut table = TestMatch::new(|| fixture_game(press_game())).unwrap();
    let peer = table.join(Link::default()).unwrap();
    table.step_for(seconds(1)).unwrap();
    for _ in 0..5 {
        table.peer(peer).press(Buttons::SHOOT);
        table.step_for(seconds(0.2)).unwrap();
    }
    assert_eq!(table.host().resource::<Presses>().unwrap().0, 5);
    table.host().pause();
    table.step_for(seconds(0.4)).unwrap();
    assert!(table.peer(peer).authority.state.paused());
    lose_datagrams(&mut table, peer, true);
    table.peer(peer).press(Buttons::SHOOT);
    table.host().unpause();
    table.step_for(seconds(0.65)).unwrap();
    assert_eq!(table.host().resource::<Presses>().unwrap().0, 5);
    lose_datagrams(&mut table, peer, false);
    table.step_for(seconds(0.5)).unwrap();
    assert!(!table.peer(peer).authority.state.paused());
    lose_datagrams(&mut table, peer, true);
    table.peer(peer).press(Buttons::SHOOT);
    table.step_for(seconds(0.15)).unwrap();
    assert_eq!(table.host().resource::<Presses>().unwrap().0, 5);
    lose_datagrams(&mut table, peer, false);
    table.step_for(seconds(1)).unwrap();
    assert_eq!(table.host().resource::<Presses>().unwrap().0, 6);
    assert_eq!(table.peer(peer).resource::<Presses>().unwrap().0, 6);
    assert!(table.digests_agree());
    println!(
        "Five presses before pause, five through the dropped frames, six after the next press"
    );
}

mod lobby;

mod hop;

mod restores;

mod profiles;

mod prediction;

mod sound;

mod invites;

mod weather;

mod ahead;

mod crossfire;

mod sixteen;
