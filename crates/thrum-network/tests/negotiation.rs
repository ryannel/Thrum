//! Session negotiation before input admission.
/// The shared integer rule set and carrier fixture.
use crate::support;

use support::{Codec, Game, Match, Rule, local, shaped};
use thrum_network::{
    envelope::{self, Header, Kind},
    session::{
        ClientState, Controls, Host, PROTOCOL, Refusal, RosterEvents, SLOTS, SessionError,
        Settings, World,
    },
};
use thrum_transport::{Lane, LinkError, Profile, memory::Memory};

#[test]
fn two_player_limit_preserves_the_returning_guest() {
    let mut game = limited(true);
    game.add(Rule::Add, PROTOCOL);
    poll_until(&mut game, 0, |game| game.host.ready(1));
    assert_eq!(game.clients[0].slot(), Some(1));
    let token = game.clients[0].token().expect("guest token");
    let epoch = game.clients[0].epoch().expect("guest epoch");
    game.host.start(game.now);
    commit_through(&mut game, 1);
    assert_eq!(game.host.roster().occupied, 0b0011);

    game.add(Rule::Add, PROTOCOL);
    assert_full(&mut game, 1);
    commit_through(&mut game, 2);

    game.links[0][0].close(90);
    commit_through(&mut game, 3);
    assert_eq!(game.host.roster().away, 0b0010);

    game.add(Rule::Add, PROTOCOL);
    assert_full(&mut game, 2);
    commit_through(&mut game, 4);
    assert_eq!(game.host.roster().away, 0b0010);

    game.add_token(Rule::Add, PROTOCOL, Some(token));
    poll_until(&mut game, 4, |game| game.host.ready(1));
    let guest = &game.clients[3];
    assert_eq!(guest.slot(), Some(1));
    assert!(guest.token() == Some(token));
    assert_eq!(guest.epoch(), Some(epoch + 1));
    commit_through(&mut game, 5);
    assert_eq!(game.host.roster().occupied, 0b0011);
    assert_eq!(game.host.roster().away, 0);

    let rows = game.host.world().roster_log();
    assert_eq!(
        rows.iter().map(|row| row.events).collect::<Vec<_>>(),
        [
            RosterEvents {
                joined: 0b0011,
                ..RosterEvents::default()
            },
            RosterEvents::default(),
            RosterEvents {
                away: 0b0010,
                ..RosterEvents::default()
            },
            RosterEvents::default(),
            RosterEvents {
                back: 0b0010,
                ..RosterEvents::default()
            },
        ]
    );
    assert_eq!(rows[0].heroes, rows[4].heroes);
}

#[test]
fn pending_joins_count_toward_the_host_limit() {
    let mut game = limited(false);
    for _ in 0..3 {
        game.add(Rule::Add, PROTOCOL);
    }
    assert_full(&mut game, 2);
    for slot in 0..2 {
        let stream = game
            .host
            .stream(game.links[slot][1].id())
            .expect("reserved slot has a stream");
        assert_eq!(stream.slot, Some(slot));
        assert!(stream.synchronizing);
        assert!(!game.host.ready(slot));
    }
    assert_eq!(game.host.roster().occupied, 0);
    poll_until(&mut game, 0, |game| {
        (0..2).all(|slot| game.host.ready(slot))
    });
    assert_eq!(game.clients[0].slot(), Some(0));
    assert_eq!(game.clients[1].slot(), Some(1));

    let mut default_host = Match::new(local(), SLOTS, None, false);
    poll_until(&mut default_host, 0, |game| {
        (0..SLOTS).all(|slot| game.host.ready(slot))
    });
    for (slot, client) in default_host.clients.iter().enumerate() {
        assert_eq!(client.slot(), Some(slot));
    }
    default_host.add(Rule::Add, PROTOCOL);
    assert_full(&mut default_host, SLOTS);
}

#[test]
fn host_construction_requires_a_limit_from_one_through_its_slots() {
    for limit in [0, 1, 2, 4, SLOTS, SLOTS + 1, usize::MAX] {
        let host = host_with_limit(false, limit);
        if (1..=SLOTS).contains(&limit) {
            assert!(host.is_ok(), "valid limit {limit} was rejected");
        } else {
            assert_eq!(host.err(), Some(SessionError::Settings), "limit {limit}");
        }
    }
}

fn host_with_limit(listen: bool, limit: usize) -> Result<Host<Game, Codec>, SessionError> {
    Host::with_player_limit(
        Game::new(10, Rule::Add, None, 0, true),
        Codec,
        Settings::default(),
        [4; 16],
        341,
        listen,
        0,
        limit,
    )
}

fn limited(listen: bool) -> Match {
    Match::from_host(
        Memory::new(Profile::default(), local()).expect("valid in-memory carrier"),
        host_with_limit(listen, 2).expect("two is a valid player limit"),
        Settings::default(),
    )
}

fn poll_until(game: &mut Match, through: u64, reached: impl Fn(&Match) -> bool) {
    for _ in 0..100 {
        if reached(game) {
            return;
        }
        game.neutral(through);
    }
    assert!(
        reached(game),
        "condition did not hold within 250 virtual ms"
    );
}

fn commit_through(game: &mut Match, tick: u64) {
    poll_until(game, tick, |game| game.host.world().tick() == tick);
}

fn assert_full(game: &mut Match, index: usize) {
    poll_until(game, game.host.world().tick(), |game| {
        game.clients[index].state() == &ClientState::Refused(Refusal::Full)
    });
    let client = &game.clients[index];
    assert_eq!(client.slot(), None);
    assert!(client.token().is_none());
    assert_eq!(client.epoch(), None);
}

#[test]
fn a_queued_hello_cannot_renew_an_expired_negotiation() {
    for (hello_ms, welcomed) in [(3_999, true), (4_000, false), (4_001, false)] {
        let mut fixture = Match::new(local(), 1, None, false);
        fixture.memory.advance(0);
        fixture.host.advance(3_999_000, 0);
        let at = hello_ms * 1_000;
        fixture.clients[0]
            .advance(at, |_| Controls::axes([0.0; 3]))
            .unwrap();
        fixture.memory.advance(hello_ms);
        fixture.host.advance(at, 0);
        fixture.memory.advance(hello_ms);
        fixture.clients[0]
            .advance(at, |_| Controls::axes([0.0; 3]))
            .unwrap();
        assert_eq!(fixture.clients[0].slot(), welcomed.then_some(0));
        if !welcomed {
            assert!(matches!(fixture.clients[0].state(), ClientState::Closed(_)));
        }
    }
}

#[test]
fn refusals_cross_a0_before_link_close_and_bad_startups_expire() {
    let mut fixture = Match::new(shaped(), 0, None, false);
    let add = Game::new(20, Rule::Add, None, 0, true);
    let subtract = Game::new(21, Rule::Subtract, None, 0, true);
    assert_ne!(add.identity(), subtract.identity());

    fixture.add(Rule::Add, PROTOCOL + 1);
    fixture.add(Rule::Subtract, PROTOCOL);
    for _ in 0..SLOTS {
        fixture.add(Rule::Add, PROTOCOL);
    }
    let [bad, bad_host] = fixture.memory.connect().unwrap();
    let [silent, silent_host] = fixture.memory.connect().unwrap();
    fixture.host.connect(bad_host, 0).unwrap();
    fixture.host.connect(silent_host, 0).unwrap();
    let mut sent_wrong_kind = false;
    let mut observed = [false; 3];
    for _ in 0..2_100 {
        if fixture.clients.len() == 2 + SLOTS && (0..SLOTS).all(|slot| fixture.host.ready(slot)) {
            fixture.add(Rule::Add, PROTOCOL);
        }
        if bad.is_open() && !sent_wrong_kind {
            let mut packet = [0; 64];
            let size = envelope::encode(
                Header {
                    kind: Kind::Command,
                    match_id: [0; 16],
                    connection_epoch: 0,
                    message_sequence: 0,
                    server_tick: 0,
                    acknowledged_sequence: 0,
                },
                &[],
                &mut packet,
            )
            .unwrap();
            bad.send(Lane::Reliable, &packet[..size], fixture.now / 1_000)
                .unwrap();
            sent_wrong_kind = true;
        }

        fixture.neutral(0);
        for (slot, (index, reason)) in [
            (0, Refusal::Protocol),
            (1, Refusal::RuleSet),
            (2 + SLOTS, Refusal::Full),
        ]
        .into_iter()
        .enumerate()
        {
            if index >= fixture.clients.len() {
                continue;
            }
            if fixture.clients[index].state() == &ClientState::Refused(reason) && !observed[slot] {
                assert!(
                    fixture.links[index][1].is_open(),
                    "host waited for the refusal to arrive"
                );
                assert_eq!(fixture.clients[index].slot(), None);
                assert_eq!(fixture.clients[index].last_frame(), (0, 0));
                observed[slot] = true;
            }
        }
    }
    assert_eq!(observed, [true; 3]);
    assert!(sent_wrong_kind);
    assert_eq!(
        bad.send(Lane::Reliable, &[1], fixture.now / 1_000),
        Err(LinkError::NotOpen)
    );
    assert_eq!(
        silent.send(Lane::Reliable, &[1], fixture.now / 1_000),
        Err(LinkError::NotOpen)
    );
    let mut slots = fixture.clients[2..2 + SLOTS]
        .iter()
        .map(|client| client.slot().unwrap())
        .collect::<Vec<_>>();
    slots.sort_unstable();
    assert_eq!(slots, (0..SLOTS).collect::<Vec<_>>());
    for client in &fixture.clients[2..2 + SLOTS] {
        let slot = client.slot().unwrap();
        assert_eq!(client.settings(), Some(fixture.settings));
        assert_eq!(client.seed(), Some(341));
        assert!(fixture.host.ready(slot));
    }
    assert_eq!(fixture.host.world().tick(), 0);
}
