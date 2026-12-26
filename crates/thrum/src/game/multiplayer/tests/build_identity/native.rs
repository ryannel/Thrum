//! Two-process control for the simulation build fingerprint. Invoked by the
//! device probe, not the normal simulated-time test tier.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use thrum_core::WorldEpoch;
use thrum_network::session::{ClientState, Refusal, Settings, World};
use thrum_transport::Profile;

use super::{game, rules::SurfaceRead};
use crate::TestGame;
use crate::game::{
    multiplayer::{
        drive,
        live::RunningGame,
        prediction,
        world::{MatchWorld, Role},
    },
    restart::Entry,
};

pub(super) fn probe(mode: &str) {
    let rules = game().__rules_digest().expect("checked probe rules");
    let mut solo = game().test().unwrap();
    let identity = solo.match_identity().unwrap();
    let hex: String = identity.0.iter().fold(String::new(), |mut output, byte| {
        use std::fmt::Write;
        write!(output, "{byte:02x}").unwrap();
        output
    });
    let up = solo
        .level2d()
        .ray(crate::vec2(1, 1), crate::vec2(1, 5))
        .on(super::rules::FLOOR)
        .first_hit()
        .unwrap()
        .normal
        .y
        .to_i32();
    solo.step().unwrap();
    println!(
        "build {rules} {hex} {} {} {:016x}",
        solo.resource::<SurfaceRead>().unwrap().0,
        up,
        solo.digest()
    );
    let game = game();
    let authority = mode == "host";
    let first = (game.first)();
    let game = game
        .start_with_entry(
            first,
            0,
            std::num::NonZeroUsize::new(240).unwrap(),
            &Entry::Match {
                headless: true,
                startup_slot: authority,
            },
        )
        .unwrap();
    assert_eq!(game.match_identity().unwrap(), identity);
    if authority {
        host(game);
    } else {
        join(game, mode == "refused");
    }
}

fn host(game: TestGame) {
    let identity = game.match_identity().unwrap();
    let mut host =
        RunningGame::listen(game, identity, "127.0.0.1:0".parse().unwrap(), false).unwrap();
    let clock = Instant::now();
    while clock.elapsed() < Duration::from_secs(60) {
        if host.advance_match(clock.elapsed()).unwrap().unwrap() != 0 {
            sample(&host, host.committed_tick(), host.digest());
        }
        std::thread::sleep(Duration::from_millis(4));
    }
}

fn join(game: TestGame, refused: bool) {
    let ticket = std::env::var("THRUM_MATCH_BUILD_TICKET")
        .unwrap()
        .parse()
        .unwrap();
    let link = thrum_transport::native::connect(&ticket, Profile::default()).unwrap();
    let identity = game.match_identity().unwrap();
    let mut world = MatchWorld::new(
        game,
        identity,
        Settings::default().image_limit as usize,
        Role::Replica {
            windowed_host: false,
        },
    );
    // The guest's world soon plays ahead of the host. What agrees is each tick that the host confirmed.
    world.guesses.endpoints = Some(VecDeque::new());
    let mut client = prediction::connect(world, link, 0);
    let mut ordered = VecDeque::new();
    let clock = Instant::now();
    let mut seated = None;
    let mut previous = 0;
    let mut samples = 0;
    while clock.elapsed() < Duration::from_secs(15) {
        let now = u64::try_from(clock.elapsed().as_micros()).unwrap();
        drive::advance_replica(
            &mut client,
            &mut ordered,
            now,
            Settings::default().catch_up,
            |_| {},
        )
        .unwrap();
        let world = client.world();
        match client.state() {
            ClientState::Refused(reason) => {
                assert!(refused);
                assert_eq!(*reason, Refusal::RuleSet);
                assert_eq!(client.slot(), None);
                assert_eq!(world.epoch(), WorldEpoch(0));
                assert_eq!(world.tick(), 0);
                println!("refused RuleSet with no seat, baseline, or committed tick");
                return;
            }
            ClientState::Playing => {
                assert!(!refused, "an incompatible peer entered play");
                // The baseline can predate the tick that commits the seat.
                if seated.is_none() && world.game.players().count() == 1 {
                    seated = Some(world.tick());
                }
                for &(tick, digest) in world.guesses.endpoints.iter().flatten() {
                    if tick <= previous || seated.is_none_or(|seated| tick < seated) {
                        continue;
                    }
                    previous = tick;
                    sample(&world.game, tick, digest);
                    samples += 1;
                    if samples == 20 {
                        return;
                    }
                }
            }
            _ => {}
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    panic!("native match did not finish in {:?}", client.state());
}

fn sample(game: &TestGame, tick: u64, digest: u64) {
    println!(
        "sample {} {} {} {:016x}",
        tick,
        game.players().count(),
        game.resource::<SurfaceRead>().unwrap().0,
        digest
    );
}
