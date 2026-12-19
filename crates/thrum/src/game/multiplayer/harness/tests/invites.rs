//! WP26: friends find one match by an invite code through a match service, and a
//! player who drops comes back to their seat.

use crate::game::multiplayer::{
    service::{BUILD_MISMATCH, UNREADABLE, Word, rule_set_hex},
    tests::fixture_game,
};
use crate::prelude::*;

const SERVICE: &str = "http://127.0.0.1:47100";
const PAGE: &str = "http://127.0.0.1:47200/games/swarm/";

#[derive(Scene, Default)]
struct Arena;

#[derive(Component, Default)]
struct Score(u32);

mod rules {
    use super::*;

    pub(super) fn tally(score: &mut Score) {
        score.0 += 1;
    }

    pub(super) fn tally_twice(score: &mut Score) {
        score.0 += 2;
    }
}

fn character(_: Joined) -> impl Spawn {
    (Score(0),)
}

fn invited(seats: usize, line: fn(Multiplayer) -> Multiplayer, twice: bool) -> Game {
    let game = Game::new("Invites")
        .max_entities(8)
        .multiplayer(line(Multiplayer::players(1..=seats).grace(seconds(2))))
        .lobby(Lobby::standard().starts(Arena))
        .scene(move |arena: &mut Scene<Arena>| {
            if twice {
                arena.players().spawn(character).control(rules::tally_twice);
            } else {
                arena.players().spawn(character).control(rules::tally);
            }
        });
    fixture_game(game)
}

fn served(multiplayer: Multiplayer) -> Multiplayer {
    multiplayer.service(SERVICE).page(PAGE)
}

fn four() -> Game {
    invited(4, served, false)
}

fn two() -> Game {
    invited(2, served, false)
}

fn other_build() -> Game {
    invited(4, served, true)
}

fn no_page() -> Game {
    invited(4, |multiplayer| multiplayer.service(SERVICE), false)
}

fn no_service() -> Game {
    invited(4, |multiplayer| multiplayer, false)
}

fn table(factory: fn() -> Game, service: &TestService) -> TestMatch {
    TestMatch::setup(factory)
        .service(service)
        .start_match()
        .expect("the service's match starts")
}

fn hosted_code(table: &mut TestMatch, peer: Peer) -> String {
    match table.peer(peer).screen.session.state.clone() {
        SessionState::Hosting {
            invite: Some(invite),
            ..
        } => invite.code().to_owned(),
        state => panic!("the creator is not hosting with an invite: {state:?}"),
    }
}

/// A game description to build a table from.
type Factory = fn() -> Game;

#[test]
fn host_yields_a_code_and_two_peers_join_by_it() {
    let service = TestService::new();
    let mut table = table(four, &service);
    let creator = table.host_by_service(Link::default()).unwrap();
    table.step_for(seconds(0.5)).unwrap();
    let code = hosted_code(&mut table, creator);
    assert_eq!(code.len(), 8);
    assert!(table.peer(creator).screen().has_text(&code));
    let link = format!("{PAGE}#{code}");
    let first = table
        .join_by_code(&code, Link::delayed(seconds(0.03)))
        .unwrap();
    let second = table.join_by_code(&link, Link::default()).unwrap();
    table.step_for(seconds(1)).unwrap();
    let seats: Vec<_> = [creator, first, second]
        .into_iter()
        .map(|peer| table.peer(peer).my_player().unwrap().seat())
        .collect();
    assert_eq!(seats, [0, 1, 2]);
    assert_eq!(table.host().players().count(), 3);
    for peer in [first, second] {
        assert!(matches!(
            table.peer(peer).screen.session.state,
            SessionState::Playing
        ));
        assert!(table.peer(peer).screen().has_text(&code));
    }
    assert!(table.digests_agree());
    println!(
        "Host gave invite {code}; one peer joined by the code and one by the link {link}; seats {seats:?}; digests agree"
    );
}

#[test]
fn another_build_is_refused_before_a_link_opens() {
    let service = TestService::new();
    let mut table = table(four, &service);
    let creator = table.host_by_service(Link::default()).unwrap();
    table.step_for(seconds(0.5)).unwrap();
    let code = hosted_code(&mut table, creator);
    assert_ne!(
        rule_set_hex(four().test().unwrap().match_identity().unwrap()),
        rule_set_hex(other_build().test().unwrap().match_identity().unwrap())
    );
    let peers_before = table.peers.len();
    let error = table
        .join_by_code_with(other_build, &code, Link::default())
        .unwrap_err();
    assert_eq!(error.code(), "T0804");
    assert!(error.to_string().contains(BUILD_MISMATCH), "{error}");
    assert_eq!(table.peers.len(), peers_before, "no link was opened");
    assert!(table.refused.is_none());
    let machine = table.attempt().unwrap();
    assert!(machine.screen().has_text(BUILD_MISMATCH));
    // Asking again cannot help another build; the lobby offers only the way back.
    assert!(!machine.screen().has_text("Join again"));
    table.step_for(seconds(0.5)).unwrap();
    assert_eq!(table.host().players().count(), 1);
    println!("Another build was refused by the service before any link: {BUILD_MISMATCH}");
}

#[test]
fn a_restart_inside_grace_returns_to_the_seat_and_score_and_after_grace_is_a_new_stay() {
    let service = TestService::new();
    let mut table = table(four, &service);
    let creator = table.host_by_service(Link::default()).unwrap();
    table.step_for(seconds(0.5)).unwrap();
    let code = hosted_code(&mut table, creator);
    let friend = table.join_by_code(&code, Link::default()).unwrap();
    table.step_for(seconds(0.5)).unwrap();
    table.peer(creator).start().unwrap();
    table.step_for(seconds(1)).unwrap();
    assert!(table.peer(friend).in_scene::<Arena>());
    let player = table.peer(friend).my_player().unwrap();
    let hero = table.peer(friend).my_character().unwrap();
    let kept = table
        .peer(friend)
        .kept_stay()
        .expect("the stay is kept in storage");
    assert_eq!(kept.code, code);

    table.restart(friend).unwrap();
    let before = table.host().get::<Score>(hero).unwrap().0;
    table.step_for(seconds(0.5)).unwrap();
    assert_eq!(table.peer(friend).my_player().unwrap(), player);
    assert_eq!(table.peer(friend).my_character().unwrap(), hero);
    let score = table.peer(friend).get::<Score>(hero).unwrap().0;
    assert!(score > before && before > 20, "{before} -> {score}");
    assert!(table.digests_agree());

    table.disconnect(friend);
    table.step_for(seconds(3)).unwrap();
    assert!(!table.host().alive(hero));
    table.restart(friend).unwrap();
    table.step_for(seconds(0.5)).unwrap();
    let stay = table.peer(friend).my_player().unwrap();
    assert_ne!(stay, player, "after the grace the return is a new stay");
    let fresh = table.peer(friend).my_character().unwrap();
    assert_ne!(fresh, hero);
    let restarted = table.peer(friend).get::<Score>(fresh).unwrap().0;
    assert!(restarted < score, "{restarted} < {score}");
    assert!(table.digests_agree());
    println!(
        "Restart inside grace returned {player:?} to {hero:?} with score {before} -> {score} by code {code}; after grace the restart joined as new stay {stay:?} with score {restarted}"
    );
}

#[test]
fn two_seats_refuse_a_third_as_full_and_four_seats_seat_it() {
    let cases: [(fn() -> Game, usize); 2] = [(two, 2), (four, 4)];
    for (factory, seats) in cases {
        let service = TestService::new();
        let mut table = table(factory, &service);
        let creator = table.host_by_service(Link::default()).unwrap();
        table.step_for(seconds(0.5)).unwrap();
        let code = hosted_code(&mut table, creator);
        table.join_by_code(&code, Link::default()).unwrap();
        let third = table.join_by_code(&code, Link::default());
        if seats == 2 {
            let error = third.unwrap_err();
            assert_eq!(error.code(), "T0801");
            let refused = table.refused.as_mut().unwrap();
            assert!(
                refused
                    .replica
                    .world_mut()
                    .game
                    .screen()
                    .has_text("The match is full.")
            );
            assert_eq!(table.host().players().count(), 2);
        } else {
            third.unwrap();
            table.step_for(seconds(0.5)).unwrap();
            assert_eq!(table.host().players().count(), 3);
        }
        println!(
            "A {seats}-seat game hosted through the service: third join {}",
            if seats == 2 {
                "refused as full"
            } else {
                "seated"
            }
        );
    }
}

#[test]
fn every_refusal_has_its_own_line_and_unreadable_answers_ask_again() {
    let service = TestService::new();
    let mut table = table(four, &service);
    let mut lines = std::collections::BTreeSet::new();
    for word in Word::ALL {
        service.refuse(word.word()).unwrap();
        let error = table.host_by_service(Link::default()).unwrap_err();
        assert!(error.to_string().contains(word.line()), "{error}");
        let machine = table.attempt().unwrap();
        assert!(machine.screen().has_text(word.line()), "{word:?}");
        assert_eq!(
            machine.screen().has_text("Host again"),
            crate::game::multiplayer::service::retry_helps(word.line()),
            "{word:?}"
        );
        assert!(lines.insert(word.line()));
        println!("{} -> {}", word.word(), word.line());
    }
    assert!(!lines.contains(UNREADABLE));

    service.unreachable();
    table.host_by_service(Link::default()).unwrap_err();
    assert!(table.attempt().unwrap().screen().has_text(UNREADABLE));
    let asked = service.requests();
    table.ask_again().unwrap_err();
    assert_eq!(service.requests(), asked + 1, "the press asked again");
    service.answer();
    let creator = table.ask_again().unwrap();
    table.step_for(seconds(0.5)).unwrap();
    let code = hosted_code(&mut table, creator);
    println!("unreachable -> {UNREADABLE}; Host again succeeded once the service answered");

    service.answer_unreadably();
    table.join_by_code(&code, Link::default()).unwrap_err();
    assert!(table.attempt().unwrap().screen().has_text(UNREADABLE));
    service.answer();
    let friend = table.ask_again().unwrap();
    table.step_for(seconds(0.5)).unwrap();
    assert_eq!(table.peer(friend).my_player().unwrap().seat(), 1);
    assert!(table.digests_agree());
    println!("non-JSON answer -> {UNREADABLE}; Join again succeeded once the service answered");
}

#[test]
fn without_a_service_the_game_hosts_and_joins_by_ticket() {
    let mut table = TestMatch::new(no_service).unwrap();
    let peer = table.join(Link::default()).unwrap();
    table.step_for(seconds(0.5)).unwrap();
    assert_eq!(table.host().players().count(), 2);
    assert!(table.peer(peer).screen.session.service.is_none());
    assert!(table.digests_agree());
    let error = table.host_by_service(Link::default()).unwrap_err();
    assert!(error.to_string().contains("no service"), "{error}");
    let solo = no_service().test().unwrap();
    assert!(solo.screen.session.service.is_none());
    println!("With no service named the match hosts and joins by ticket");
}

#[test]
fn invite_links_keep_the_page_path_and_without_a_page_the_button_copies_the_code() {
    let cases: [(Factory, Option<&str>); 2] = [(four, Some(PAGE)), (no_page, None)];
    for (factory, page) in cases {
        let service = TestService::new();
        let mut table = table(factory, &service);
        let creator = table.host_by_service(Link::default()).unwrap();
        table.step_for(seconds(0.5)).unwrap();
        let code = hosted_code(&mut table, creator);
        let game = table.peer(creator);
        let SessionState::Hosting {
            invite: Some(invite),
            ..
        } = game.screen.session.state.clone()
        else {
            unreachable!()
        };
        let expected = page.map(|page| format!("{page}#{code}"));
        assert_eq!(invite.link(), expected.as_deref());
        let (label, copied) = match &expected {
            Some(link) => ("Copy invite link", link.clone()),
            None => ("Copy invite code", code.clone()),
        };
        game.screen().click(label).unwrap();
        assert_eq!(
            game.screen.session.ticket_copy.get_mut().as_deref(),
            Some(copied.as_str())
        );
        println!("{label} copied {copied}");
    }
}

#[test]
fn startup_refuses_a_relative_page_or_one_with_a_fragment() {
    fn relative() -> Game {
        invited(2, |m| m.service(SERVICE).page("/games/swarm/"), false)
    }
    fn fragment() -> Game {
        invited(
            2,
            |m| m.service(SERVICE).page("https://play.example.org/#lobby"),
            false,
        )
    }
    fn bare_service() -> Game {
        invited(2, |m| m.service("matches.example.org"), false)
    }
    let cases: [(Factory, &str); 3] = [
        (relative, "absolute"),
        (fragment, "fragment"),
        (bare_service, "absolute"),
    ];
    for (factory, needle) in cases {
        let Err(error) = factory().test() else {
            panic!("startup admitted a bad address");
        };
        assert!(error.to_string().contains(needle), "{error}");
        assert!(TestMatch::new(factory).is_err());
        println!("Startup refused: {error}");
    }
}
