//! Proof authority started by the match service, without a control file or a save.

use std::{
    io::{self, Write},
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use serde_json::json;
use thrum_network::session::{Host, Settings, World};
use thrum_transport::native;

use super::{
    CrowdWorld, FaultWire, ProofResult, Shared, configure_workers, emit, micros, profile, timestamp,
};

struct Launch {
    bind: SocketAddr,
    empty: Duration,
    longest: Duration,
}

impl Launch {
    fn from_env() -> ProofResult<Self> {
        let config = Self {
            bind: std::env::var("THRUM_HOST_BIND")?.parse()?,
            empty: Duration::from_secs(std::env::var("THRUM_HOST_EMPTY_SECONDS")?.parse()?),
            longest: Duration::from_secs(std::env::var("THRUM_HOST_LONGEST_SECONDS")?.parse()?),
        };
        if config.bind.port() == 0 || config.empty.is_zero() || config.longest.is_zero() {
            return Err("the launch contract needs a port and positive times".into());
        }
        Ok(config)
    }
}

fn stopped() -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let observed = Arc::clone(&stop);
    thread::spawn(move || {
        let _read = io::copy(&mut io::stdin().lock(), &mut io::sink());
        observed.store(true, Ordering::Relaxed);
    });
    stop
}

fn row(value: serde_json::Value) {
    // All rows after the report are best effort. A dead service drops its log
    // pipes at the same time as it closes stdin. Neither cancels session I/O.
    drop(emit(&mut io::stdout().lock(), &timestamp(value)));
}

/// Run the engine proof host under the match service's launch contract.
///
/// # Errors
/// Environment, transport startup or session setup failed.
pub fn hosted(bodies: u32) -> ProofResult<()> {
    let launch = Launch::from_env()?;
    let stop = stopped();
    super::super::scheduling::interactive()?;
    configure_workers(bodies)?;
    let transport = native::Host::start(launch.bind, profile("bbr")?)?;
    let settings = Settings {
        digest_interval: 1,
        behind: 240,
        catch_up: 32,
        playout_catch_up: 1250,
        catch_up_deadline: 3600,
        repeats: 4,
        ..Settings::default()
    };
    let seed = (u64::from(std::process::id()) << 16) | u64::from(launch.bind.port());
    let world = Shared::new(CrowdWorld::new(bodies, 1, true, false).without_publication());
    let mut epoch = [0; 16];
    epoch[8..].copy_from_slice(&seed.to_be_bytes());
    let mut host = Host::new(world, FaultWire, settings, epoch, seed, false, 0)?;
    let startup = Instant::now();
    let ticket = loop {
        if let Some(ticket) = transport.ticket() {
            break ticket;
        }
        if transport.failed() || startup.elapsed() >= Duration::from_secs(5) {
            return Err("hosted transport failed to bind".into());
        }
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(1));
    };
    let mut stdout = io::stdout().lock();
    emit(
        &mut stdout,
        &timestamp(json!({
            "event": "host", "pid": std::process::id(), "ticket": ticket.to_string(),
            "rule_set": crate::hex(&host.world().identity().0),
        })),
    )?;
    stdout.flush()?;
    drop(stdout);
    let clock = Instant::now();
    host.start(0);
    run(&mut host, &transport, &launch, &stop, clock, &settings)
}

fn run(
    host: &mut Host<Shared, FaultWire>,
    transport: &native::Host,
    launch: &Launch,
    stop: &AtomicBool,
    clock: Instant,
    settings: &Settings,
) -> ProofResult<()> {
    let mut empty_since = Some(Duration::ZERO);
    let mut finish = None;
    let mut next_tick = 0;
    let mut previous_roster = host.roster();
    loop {
        let elapsed = clock.elapsed();
        let now = micros(elapsed);
        if finish.is_none() {
            let reason = if stop.load(Ordering::Relaxed) {
                Some("stdin")
            } else if elapsed >= launch.longest {
                Some("longest")
            } else if empty_since.is_some_and(|then| elapsed.saturating_sub(then) >= launch.empty) {
                Some("empty")
            } else {
                None
            };
            if let Some(reason) = reason {
                row(json!({"event": "stopping", "reason": reason, "tick": host.world().tick()}));
                host.stop();
                finish = Some(elapsed);
            }
        }
        if finish.is_none() {
            while let Some(link) = transport.accept() {
                host.connect(link, now)?;
            }
        }
        let prior = host.world().tick();
        host.advance(now, prior + u64::from(now >= next_tick));
        if let Some(error) = host.take_step_error() {
            return Err(error.into());
        }
        let tick = host.world().tick();
        if tick != prior {
            next_tick = now + u64::from(settings.tick_us) * 97 / 100;
            let mut world = host.world().0.borrow_mut();
            // The session digest witness may also be taken when a baseline is
            // made. Record one authority digest per committed tick.
            let digest = world
                .crowd
                .digests
                .borrow_mut()
                .drain(..)
                .rev()
                .find_map(|(recorded, digest)| (recorded == tick).then_some(digest))
                .ok_or("session missed an authority digest")?;
            world.steps.clear();
            row(json!({"event": "digest", "tick": tick, "digest": format!("{digest:016x}")}));
        }
        let roster = host.roster();
        if roster != previous_roster {
            row(
                json!({"event": "roster", "tick": tick, "occupied": roster.occupied, "away": roster.away}),
            );
            previous_roster = roster;
        }
        if roster.occupied != 0 {
            empty_since = None;
        } else {
            empty_since.get_or_insert(elapsed);
        }
        while let Some(closed) = host.take_disconnect() {
            row(
                json!({"event": "disconnect", "tick": closed.tick, "reason": format!("{:?}", closed.reason)}),
            );
        }
        while let Some(fault) = host.take_divergence() {
            row(json!({"event": "divergence", "tick": fault.tick, "slot": fault.slot}));
        }
        // The session keeps sending the reliable terminal endpoint through its
        // response window. An empty host has no connected player to drain.
        let drain = Duration::from_millis(u64::from(settings.response_ms) + 100);
        if finish.is_some_and(|then| {
            roster.occupied & !roster.away == 0 || elapsed.saturating_sub(then) >= drain
        }) {
            row(json!({"event": "finish", "tick": tick}));
            return Ok(());
        }
        if tick == prior {
            thread::sleep(Duration::from_millis(1));
        }
    }
}
