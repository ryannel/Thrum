//! How a match fills, repairs, ends and turns players away, over links that take 50 ms each way.

/// The shared integer rule set and carrier fixture.
use crate::support;

use support::{Codec, Game, Match, Rule};
use thrum_network::session::{Client, ClientState, Close, Controls, PROTOCOL, Refusal, Settings};
use thrum_transport::{CloseReason, Profile, memory::Conditioner};

fn far() -> Conditioner {
    Conditioner {
        jitter_ms: 0,
        loss_ppm: 0,
        ..Conditioner::default()
    }
}

fn run(game: &mut Match, us: u64) {
    let until = game.now + us;
    while game.now < until {
        game.neutral(u64::MAX);
        for client in &mut game.clients {
            while client.result().is_some() {}
        }
    }
}

#[test]
fn cancelling_before_the_welcome_frees_the_reserved_seat() {
    let mut game = Match::new(far(), 0, None, false);
    game.host.start(0);
    game.add(Rule::Add, PROTOCOL);
    let link = game.links[0][1].id();
    while game.host.stream(link).expect("offered link").slot.is_none() {
        run(&mut game, 2_500);
    }
    assert_eq!(game.clients[0].state(), &ClientState::Negotiating);
    game.clients[0].leave();
    run(&mut game, 100_000);
    assert!(game.host.stream(link).is_none(), "the link is still served");
    assert!(!game.links[0][0].is_open());
    game.add(Rule::Add, PROTOCOL);
    run(&mut game, 1_000_000);
    assert_eq!(game.clients[1].slot(), Some(0));
}

#[test]
fn a_leaving_player_frees_the_seat_and_a_lost_one_keeps_it() {
    let mut game = Match::new(far(), 2, None, false);
    game.ready();
    run(&mut game, 1_000_000);
    game.clients[0].leave();
    game.links[1][0].close(0);
    run(&mut game, 150_000);
    assert_eq!(game.host.roster().occupied, 0b10);
    assert_eq!(game.host.roster().away, 0b10);
}

#[test]
fn a_player_who_arrives_as_the_match_ends_is_told_so() {
    let mut game = Match::new(far(), 0, None, false);
    game.host.start(0);
    run(&mut game, 100_000);
    game.add(Rule::Add, PROTOCOL);
    run(&mut game, 50_000);
    game.host.stop();
    run(&mut game, 500_000);
    assert_eq!(
        game.clients[0].state(),
        &ClientState::Refused(Refusal::Ended)
    );
}

#[test]
fn a_link_beyond_the_cap_is_told_the_match_is_full() {
    let settings = Settings {
        link_cap: 4,
        ..Settings::default()
    };
    let mut game = Match::with_settings(far(), 4, None, false, settings);
    let [link, authority] = game.memory.connect().expect("carrier has room");
    assert!(game.host.connect(authority, game.now).is_err());
    let world = Game::new(99, Rule::Add, None, 0, false);
    game.clients
        .push(Client::adaptive(world, Codec, link, game.now));
    run(&mut game, 500_000);
    assert_eq!(
        game.clients[4].state(),
        &ClientState::Refused(Refusal::Full)
    );
}

#[test]
fn friends_who_arrive_on_one_tick_cost_the_host_one_image() {
    let mut game = Match::new(far(), 0, None, false);
    game.host.start(0);
    run(&mut game, 500_000);
    let before = game.host.world().images();
    for _ in 0..3 {
        game.add(Rule::Add, PROTOCOL);
    }
    run(&mut game, 1_000_000);
    assert_eq!(game.host.roster().occupied, 0b111);
    assert_eq!(game.host.world().images() - before, 1);
    // A later friend starts from a later tick, and so from an image of its own.
    game.add(Rule::Add, PROTOCOL);
    run(&mut game, 1_000_000);
    assert_eq!(game.host.roster().occupied, 0b1111);
    assert_eq!(game.host.world().images() - before, 2);
}

#[test]
fn repairs_far_apart_never_close_a_player_and_repairs_in_a_row_do() {
    let settings = Settings {
        digest_interval: 1,
        ..Settings::default()
    };
    let mut game = Match::with_settings(far(), 1, None, false, settings);
    game.ready();
    run(&mut game, 500_000);
    for _ in 0..6 {
        game.clients[0].world_mut().go_wrong();
        run(&mut game, 65_000_000);
        assert_eq!(game.clients[0].state(), &ClientState::Playing);
    }
    for _ in 0..4 {
        game.clients[0].world_mut().go_wrong();
        run(&mut game, 1_000_000);
    }
    assert_eq!(
        game.clients[0].state(),
        &ClientState::Closed(CloseReason::Peer(Close::RepairLimit as u32))
    );
}

#[test]
fn a_join_that_takes_forty_seconds_succeeds_at_120_ticks_a_second() {
    let settings = Settings::at(8_333);
    let profile = Profile {
        idle_ms: 50_000,
        ..Profile::default()
    };
    let mut game = Match::with_profile(far(), 0, None, false, settings, profile);
    game.host.start(0);
    game.add(Rule::Add, PROTOCOL);
    while game.clients[0].slot().is_none() {
        run(&mut game, 2_500);
    }
    game.memory.stall(true);
    run(&mut game, 40_000_000);
    game.memory.stall(false);
    run(&mut game, 5_000_000);
    assert_eq!(game.clients[0].state(), &ClientState::Playing);
}

#[test]
fn a_host_that_goes_without_draining_still_says_the_match_ended() {
    let mut game = Match::new(far(), 2, None, false);
    game.ready();
    run(&mut game, 1_000_000);
    game.host.stop();
    game.host.advance(game.now, u64::MAX);
    let Match {
        host,
        mut memory,
        mut clients,
        mut now,
        ..
    } = game;
    drop(host);
    for _ in 0..200 {
        now += 2_500;
        memory.advance(now / 1_000);
        for client in &mut clients {
            client
                .advance(now, |_| Controls::axes([0.0; 3]))
                .expect("neutral controls");
        }
    }
    for client in clients {
        assert_eq!(
            client.state(),
            &ClientState::Closed(CloseReason::Peer(Close::Ended as u32))
        );
    }
}

#[test]
fn bounds_counted_in_ticks_last_as_long_at_every_rate() {
    let lasts = |settings: Settings, ticks: u16| f64::from(settings.tick_us) * f64::from(ticks);
    let usual = Settings::default();
    for rate in [10, 30, 60, 120, 240, 1_000] {
        let settings = Settings::at(1_000_000 / rate);
        assert!(settings.valid(), "{rate} ticks a second");
        for bound in [
            |settings: Settings| settings.digest_interval,
            |settings: Settings| settings.staging,
            |settings: Settings| settings.backlog,
            |settings: Settings| settings.behind,
            |settings: Settings| settings.catch_up_deadline,
            |settings: Settings| settings.held_expiry,
            |settings: Settings| settings.absence,
            |settings: Settings| settings.grace,
            |settings: Settings| settings.steady,
        ] {
            let ratio = lasts(settings, bound(settings)) / lasts(usual, bound(usual));
            assert!((ratio - 1.0).abs() < 0.01, "{rate}: {ratio}");
        }
    }
    assert_eq!(usual.backlog, 3_600);
    assert_eq!(usual.catch_up, 8);
    assert_eq!(usual.prediction_ticks(), 64);
}
