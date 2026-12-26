use std::{
    collections::{BTreeMap, VecDeque},
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use thrum_network::session::{Settings, World};
use thrum_transport::{Profile, conditioner::ConditionedLink, memory::Conditioner};

use super::super::{
    drive, prediction,
    world::{MatchWorld, Role},
};
use crate::{Multiplayer, TestGame, prelude::*};

#[derive(Actions)]
struct Move {
    #[bind(Keys::WASD)]
    go: Stick,
}

#[derive(Component)]
struct Runner;

#[derive(Scene, Default)]
struct Track;

fn spawn_runner(_: Joined) -> impl Spawn {
    (Transform2d::at(0, 0), Runner)
}

fn steer_runner(pos: &mut Transform2d, input: &Move) {
    pos.position.x += input.go.x * num(2.0);
}

fn track(scene: &mut Scene<Track>) {
    scene.players().spawn(spawn_runner).control(steer_runner);
}

fn track_game() -> Game {
    super::fixture_game(
        Game::new("Track")
            .multiplayer(Multiplayer::players(1..=2))
            .component::<Runner>()
            .scene(track),
    )
}

fn make_world(role: Role) -> MatchWorld {
    let game = track_game();
    let value = (game.first)();
    let test_game = game
        .start_with_entry(
            value,
            7,
            crate::game::DEFAULT_HISTORY,
            &crate::game::restart::Entry::Match {
                headless: false,
                startup_slot: matches!(role, Role::Listen),
            },
        )
        .unwrap();
    let identity = test_game.match_identity().unwrap();
    MatchWorld::new(
        test_game,
        identity,
        Settings::default().image_limit as usize,
        role,
    )
}

fn attach(game: &mut TestGame) -> BufReader<TcpStream> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    game.__dev_connect(listener.local_addr().unwrap()).unwrap();
    let (stream, _) = listener.accept().unwrap();
    stream.set_nodelay(true).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    BufReader::new(stream)
}

fn request(stream: &mut BufReader<TcpStream>, id: u64, mut body: Value) {
    body["id"] = Value::from(id);
    let mut line = body.to_string();
    line.push('\n');
    stream.get_mut().write_all(line.as_bytes()).unwrap();
}

fn read_reply_pumping(stream: &mut BufReader<TcpStream>, mut pump: impl FnMut()) -> Value {
    stream
        .get_ref()
        .set_read_timeout(Some(Duration::from_millis(10)))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut line = String::new();
    while Instant::now() < deadline {
        pump();
        line.clear();
        match stream.read_line(&mut line) {
            Ok(0) => panic!("dev link closed"),
            Ok(_) => return serde_json::from_str(&line).unwrap(),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(e) => panic!("dev link read error: {e}"),
        }
    }
    panic!("timed out waiting for dev link reply");
}

#[cfg(target_os = "macos")]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end loopback conditioning test"
)]
#[test]
fn real_loopback_conditioner_raises_rtt_preserves_digests_and_reports_metrics() {
    let host_carrier =
        thrum_transport::native::Host::start("127.0.0.1:0".parse().unwrap(), Profile::default())
            .unwrap();
    let ticket = thrum_test_support::wait::until("host ticket", Duration::from_secs(5), || {
        host_carrier.ticket()
    });

    let host_world = make_world(Role::Listen);
    let mut host = host_world.host(Settings::default(), [9; 16], 0).unwrap();
    host.start(0);

    let raw_guest_link = thrum_transport::native::connect(&ticket, Profile::default()).unwrap();
    let zero = Conditioner {
        delay_ms: 0,
        jitter_ms: 0,
        loss_ppm: 0,
        ..Conditioner::default()
    };
    let (guest_link, mut cond) = ConditionedLink::wrap(raw_guest_link, zero).unwrap();

    let mut guest_world = make_world(Role::Replica {
        windowed_host: true,
    });
    let mut guest_dev = attach(&mut guest_world.game);
    let mut replica = prediction::connect(guest_world, guest_link, 0);
    let mut ordered = VecDeque::new();
    let mut host_digests = BTreeMap::new();

    let start = Instant::now();
    let step_once = |host: &mut thrum_network::session::Host<
        MatchWorld,
        crate::input::frame::session::Wire,
    >,
                     replica: &mut prediction::Replica,
                     cond: &mut ConditionedLink,
                     ordered: &mut VecDeque<_>,
                     host_digests: &mut BTreeMap<u64, u64>| {
        let now_us = u64::try_from(start.elapsed().as_micros()).unwrap_or(u64::MAX);
        let now_ms = now_us / 1_000;
        while let Some(link) = host_carrier.accept() {
            let _ = host.connect(link, now_us);
        }
        for _ in 0..4 {
            if host.next_tick_at().is_none_or(|due| now_us < due) {
                break;
            }
            let target = host.world().tick() + 1;
            drive::stage(host, target).unwrap();
            host.advance(now_us, target);
            assert!(host.take_step_error().is_none());
            host_digests.insert(host.world().tick(), host.world().digest());
        }
        host.advance(now_us, host.world().tick());

        if let Some((_, next)) = replica
            .world_mut()
            .game
            .match_network
            .pending_recondition
            .take()
        {
            cond.recondition(next).unwrap();
        }
        cond.pump(now_ms);
        drive::advance_replica(replica, ordered, now_us, 4, |_| {}).unwrap();
        if let Some((_, next)) = replica
            .world_mut()
            .game
            .match_network
            .pending_recondition
            .take()
        {
            cond.recondition(next).unwrap();
        }
        cond.pump(now_ms);
        let rtt_ms = cond
            .measured_rtt_us(now_ms)
            .map_or(0.0, |us| us as f64 / 1_000.0);
        let (lost, sent) = cond.loss_counts(now_ms);
        let loss_rate = if sent == 0 {
            0.0
        } else {
            (lost as f64 / sent as f64).clamp(0.0, 1.0)
        };
        let net = &mut replica.world_mut().game.match_network;
        net.rtt_ms = rtt_ms;
        net.loss_rate = loss_rate;
    };

    // Wait for guest to join and reach playing state.
    thrum_test_support::wait::until("guest joined loopback host", Duration::from_secs(5), || {
        step_once(
            &mut host,
            &mut replica,
            &mut cond,
            &mut ordered,
            &mut host_digests,
        );
        replica.world().game.my_player().ok().map(|_| ())
    });

    // Run baseline for 250ms and read baseline network snapshot.
    let base_until = Instant::now() + Duration::from_millis(250);
    while Instant::now() < base_until {
        step_once(
            &mut host,
            &mut replica,
            &mut cond,
            &mut ordered,
            &mut host_digests,
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    request(&mut guest_dev, 1, json!({"request": "network"}));
    let baseline = read_reply_pumping(&mut guest_dev, || {
        step_once(
            &mut host,
            &mut replica,
            &mut cond,
            &mut ordered,
            &mut host_digests,
        );
    });
    assert!(baseline["error"].is_null(), "{baseline}");
    let baseline_rtt = baseline["result"]["metrics"]["rtt_ms"].as_f64().unwrap();
    assert!(
        baseline_rtt < 30.0,
        "expected low loopback baseline RTT: {baseline}"
    );

    // Apply 60ms one-way delay, 10ms jitter, 2% loss (20_000 ppm) over the dev link.
    request(
        &mut guest_dev,
        2,
        json!({"request": "set_network", "delay_ms": 60, "jitter_ms": 10, "loss_ppm": 20_000}),
    );
    // Steer the guest character while delayed so prediction and reconciliation run.
    request(
        &mut guest_dev,
        3,
        json!({"request": "input", "seat": 1, "map": "Move", "field": "go", "edit": {"kind": "steer", "x": 1.0, "y": 0.0}, "ticks": 45}),
    );

    let set_reply = read_reply_pumping(&mut guest_dev, || {
        step_once(
            &mut host,
            &mut replica,
            &mut cond,
            &mut ordered,
            &mut host_digests,
        );
    });
    assert_eq!(set_reply["id"], 2);
    assert!(set_reply["error"].is_null(), "{set_reply}");
    let input_reply = read_reply_pumping(&mut guest_dev, || {
        step_once(
            &mut host,
            &mut replica,
            &mut cond,
            &mut ordered,
            &mut host_digests,
        );
    });
    assert_eq!(input_reply["id"], 3);
    assert!(input_reply["error"].is_null(), "{input_reply}");

    let cond_until = Instant::now() + Duration::from_millis(800);
    while Instant::now() < cond_until {
        step_once(
            &mut host,
            &mut replica,
            &mut cond,
            &mut ordered,
            &mut host_digests,
        );
        std::thread::sleep(Duration::from_millis(5));
    }

    request(&mut guest_dev, 4, json!({"request": "network"}));
    let after = read_reply_pumping(&mut guest_dev, || {
        step_once(
            &mut host,
            &mut replica,
            &mut cond,
            &mut ordered,
            &mut host_digests,
        );
    });
    assert_eq!(after["id"], 4);
    assert!(after["error"].is_null(), "{after}");

    let cond_json = &after["result"]["conditions"];
    assert_eq!(cond_json["delay_ms"], 60);
    assert_eq!(cond_json["jitter_ms"], 10);
    assert_eq!(cond_json["loss_ppm"], 20_000);

    let metrics = &after["result"]["metrics"];
    let rtt_after = metrics["rtt_ms"].as_f64().unwrap();
    let delta_rtt = rtt_after - baseline_rtt;
    // A busy machine only adds to it. The transport's own test holds it to twice the delay by a
    // clock of its own.
    assert!(
        delta_rtt >= 85.0,
        "expected RTT to rise by 2x 60ms or more (baseline={baseline_rtt:.1}ms, after={rtt_after:.1}ms, delta={delta_rtt:.1}ms): {after}"
    );
    assert!(metrics["loss_rate"].as_f64().is_some(), "{after}");
    assert!(metrics["ticks_ahead"].as_u64().unwrap() > 0, "{after}");
    assert!(metrics["corrections"].as_u64().is_some(), "{after}");
    let ahead = &after["result"]["ahead"];
    assert_eq!(ahead["whole_world"], true, "{after}");
    assert!(
        ahead["why"].as_str().unwrap().contains("a tick costs"),
        "{after}"
    );

    // Confirmed digests remain equal on host and guest!
    replica.settle();
    let guest_tick = replica.world().tick();
    assert_eq!(
        host_digests.get(&guest_tick),
        Some(&replica.world().digest()),
        "host and guest confirmed digests must agree under conditioned link"
    );
    assert!(host.take_divergence().is_none());
    println!(
        "loopback_conditioner_verified baseline_rtt_ms={baseline_rtt:.1} after_rtt_ms={rtt_after:.1} ticks_ahead={} corrections={} digest={:016x} tick={guest_tick}",
        metrics["ticks_ahead"],
        metrics["corrections"],
        replica.world().digest(),
    );
}

#[cfg(target_os = "macos")]
#[test]
fn real_loopback_match_for_mcp_network_tool() {
    let Ok(addr_text) = std::env::var("THRUM_WP31_DEV_ADDR") else {
        return;
    };
    let dev_addr: std::net::SocketAddr = addr_text.parse().expect("valid loopback dev addr");
    let host_carrier =
        thrum_transport::native::Host::start("127.0.0.1:0".parse().unwrap(), Profile::default())
            .unwrap();
    let ticket = thrum_test_support::wait::until("host ticket", Duration::from_secs(5), || {
        host_carrier.ticket()
    });

    let host_world = make_world(Role::Listen);
    let mut host = host_world.host(Settings::default(), [11; 16], 0).unwrap();
    host.start(0);

    let raw_guest_link = thrum_transport::native::connect(&ticket, Profile::default()).unwrap();
    let zero = Conditioner {
        delay_ms: 0,
        jitter_ms: 0,
        loss_ppm: 0,
        ..Conditioner::default()
    };
    let (guest_link, mut cond) = ConditionedLink::wrap(raw_guest_link, zero).unwrap();

    let mut guest_world = make_world(Role::Replica {
        windowed_host: true,
    });
    guest_world.game.__dev_connect(dev_addr).unwrap();
    let mut replica = prediction::connect(guest_world, guest_link, 0);
    let mut ordered = VecDeque::new();
    let mut host_digests = BTreeMap::new();

    let start = Instant::now();
    let max_run = Duration::from_secs(8);
    while start.elapsed() < max_run {
        let now_us = u64::try_from(start.elapsed().as_micros()).unwrap_or(u64::MAX);
        let now_ms = now_us / 1_000;
        while let Some(link) = host_carrier.accept() {
            let _ = host.connect(link, now_us);
        }
        for _ in 0..4 {
            if host.next_tick_at().is_none_or(|due| now_us < due) {
                break;
            }
            let target = host.world().tick() + 1;
            drive::stage(&mut host, target).unwrap();
            host.advance(now_us, target);
            assert!(host.take_step_error().is_none());
            host_digests.insert(host.world().tick(), host.world().digest());
        }
        host.advance(now_us, host.world().tick());

        if let Some((_, next)) = replica
            .world_mut()
            .game
            .match_network
            .pending_recondition
            .take()
        {
            cond.recondition(next).unwrap();
        }
        cond.pump(now_ms);
        drive::advance_replica(&mut replica, &mut ordered, now_us, 4, |_| {}).unwrap();
        if let Some((_, next)) = replica
            .world_mut()
            .game
            .match_network
            .pending_recondition
            .take()
        {
            cond.recondition(next).unwrap();
        }
        cond.pump(now_ms);
        let rtt_ms = cond
            .measured_rtt_us(now_ms)
            .map_or(0.0, |us| us as f64 / 1_000.0);
        let (lost, sent) = cond.loss_counts(now_ms);
        let loss_rate = if sent == 0 {
            0.0
        } else {
            (lost as f64 / sent as f64).clamp(0.0, 1.0)
        };
        let net = &mut replica.world_mut().game.match_network;
        net.rtt_ms = rtt_ms;
        net.loss_rate = loss_rate;

        if !replica.world_mut().game.__dev_pump() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    // It has played ahead of what the host confirmed.
    replica.settle();
    let guest_tick = replica.world().tick();
    assert!(guest_tick > 0, "guest never stepped");
    assert_eq!(
        host_digests.get(&guest_tick),
        Some(&replica.world().digest()),
        "host and guest confirmed digests diverged during MCP session"
    );
    assert!(host.take_divergence().is_none());
}
