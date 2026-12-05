use thrum_network::session::{ClientState, Refusal};

use super::super::tests::seats::{Arrivals, two_seats};
use crate::prelude::*;

#[derive(Scene, Default)]
struct Arena;

fn picture_game() -> Game {
    Game::new("Pictures")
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
    let mut table = TestMatch::new(picture_game).unwrap();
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
}

fn lobby_game() -> Game {
    Game::new("Full lobby")
        .multiplayer(Multiplayer::players(1..=2))
        .lobby(Lobby::standard().starts(Arena))
        .add(crate::game::multiplayer::tests::seats::add_two_seat_rules::<Arena>)
}

#[test]
fn public_match_join_reports_full_and_token_resumes_the_same_stay() {
    let mut table = TestMatch::new(lobby_game).unwrap();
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
        assert!(table.host().events::<PlayerJoined>().is_empty());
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
    let mut table = TestMatch::new(two_seats).unwrap();
    assert_eq!(table.host().players().count(), 1);
}

#[derive(Save)]
struct Checkpoint(u32);

#[derive(Resource, Default)]
struct Progress(u32);

fn resume(save: Restored<'_, Checkpoint>, mut progress: ResMut<'_, Progress>) {
    progress.0 = save.get().map_or(1, |save| save.0);
}

fn journey() -> Game {
    Game::new("Windowless journey")
        .multiplayer(Multiplayer::players(1..=4))
        .lobby(
            Lobby::standard()
                .starts(Arena)
                .continues::<Checkpoint>(Slot::AUTO),
        )
        .resource(Progress::default())
        .scene(|arena: &mut Scene<Arena>| arena.on_enter(resume))
}

#[test]
fn a_windowless_startup_checkpoint_belongs_to_the_world_not_the_first_guest() {
    for (resume, expected) in [(true, 23), (false, 1)] {
        let mut table = TestMatch::setup(journey)
            .with_save(Slot::AUTO, Checkpoint(23))
            .start_match_with_no_window()
            .unwrap();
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
        for game in [table.host() /* peer checked below */] {
            assert_eq!(game.resource::<Progress>().unwrap().0, expected);
            assert!(
                game.resource::<super::super::lobby::LobbyCheckpoint>()
                    .is_err()
            );
        }
        assert_eq!(table.peer(peer).resource::<Progress>().unwrap().0, expected);
        assert!(
            table
                .peer(peer)
                .resource::<super::super::lobby::LobbyCheckpoint>()
                .is_err()
        );
        assert!(table.digests_agree());
    }
}
