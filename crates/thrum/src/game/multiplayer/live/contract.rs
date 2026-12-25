//! The match service's launch contract for a windowless host
//! (MATCH-HOSTING, "The launch contract"; GAME-SDK, "Hosted play and invite codes").
//!
//! Started with the contract's three values, which `thrum serve` passes on from its environment
//! and an exported host's launcher passes on from theirs as launch options, the host binds what it was
//! given, reports its ticket and rule-set identity as its first line, keeps its saves in its own
//! memory, and ends itself on closed input, the empty time or the longest time. Run by hand
//! without them it ends when somebody asks its process to.

use std::{
    io::{self, Write as _},
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use thrum_network::session::HostState;

use super::Listen;
use crate::{Error, Result};

pub(super) const BIND: &str = "--thrum-host-bind";
pub(super) const EMPTY: &str = "--thrum-host-empty-seconds";
pub(super) const LONGEST: &str = "--thrum-host-longest-seconds";

/// The contract allows five seconds from a stop to exit. A connected player normally closes on
/// the stopped reason long before this, which ends the wait at once.
const DRAIN: Duration = Duration::from_secs(4);

/// The three values a match service's launcher gives a host.
pub(super) struct LaunchContract {
    pub(super) bind: SocketAddr,
    empty: Duration,
    longest: Duration,
}

impl LaunchContract {
    /// Read the contract from its launch options. None when no value is present: a hand run.
    pub(super) fn read(value: impl Fn(&str) -> Option<std::ffi::OsString>) -> Result<Option<Self>> {
        if [BIND, EMPTY, LONGEST]
            .iter()
            .all(|name| value(name).is_none())
        {
            return Ok(None);
        }
        let text = |name: &str| {
            value(name)
                .and_then(|value| value.into_string().ok())
                .ok_or_else(|| Error::invalid(name, "the launch contract needs all three values"))
        };
        let bind: SocketAddr = text(BIND)?
            .parse()
            .map_err(|_| Error::invalid(BIND, "expected an address and UDP port"))?;
        if bind.port() == 0 {
            return Err(Error::invalid(BIND, "the launch contract assigns a port"));
        }
        let seconds = |name: &str| -> Result<Duration> {
            text(name)?
                .parse::<u64>()
                .ok()
                .filter(|seconds| *seconds > 0)
                .map(Duration::from_secs)
                .ok_or_else(|| Error::invalid(name, "expected a positive number of seconds"))
        };
        Ok(Some(Self {
            bind,
            empty: seconds(EMPTY)?,
            longest: seconds(LONGEST)?,
        }))
    }
}

/// Decides when a windowless match stops and its process exits: when somebody asks the process to end, and for a
/// contract's host also by its input and clocks.
pub(super) struct Watch {
    contract: Option<LaunchContract>,
    input_closed: Arc<AtomicBool>,
    empty_since: Option<Duration>,
    stopped_at: Option<Duration>,
}

impl Watch {
    /// Begin watching. A match service holds a contract host's standard input open and never writes to it.
    pub(super) fn start(contract: Option<LaunchContract>) -> Self {
        asked::listen();
        let input_closed = Arc::new(AtomicBool::new(false));
        if contract.is_some() {
            let observed = Arc::clone(&input_closed);
            std::thread::spawn(move || {
                // Whatever arrives is ignored; the end of input, or a read error, is the stop.
                drop(io::copy(&mut io::stdin().lock(), &mut io::sink()));
                observed.store(true, Ordering::Relaxed);
            });
        }
        Self {
            contract,
            input_closed,
            empty_since: None,
            stopped_at: None,
        }
    }

    pub(super) const fn serves_a_contract(&self) -> bool {
        self.contract.is_some()
    }

    /// Observe the host after an advance. True when the host has stopped its match and every
    /// connected player has been told, or the stop's wait has passed: the process should exit.
    pub(super) fn exit(&mut self, host: &mut Listen, elapsed: Duration) -> bool {
        // The empty time is counted from the report. A seat is held by a connected player and
        // by one away inside the grace.
        if !host.ticket_announced || host.session.roster().occupied != 0 {
            self.empty_since = None;
        } else {
            self.empty_since.get_or_insert(elapsed);
        }
        if self.stopped_at.is_none() {
            let spent = self.contract.as_ref().is_some_and(|contract| {
                elapsed >= contract.longest
                    || self
                        .empty_since
                        .is_some_and(|since| elapsed.saturating_sub(since) >= contract.empty)
            });
            let stop = spent
                || self.input_closed.load(Ordering::Relaxed)
                || asked::to_end()
                || matches!(host.session.state(), HostState::Ended(_));
            if stop {
                // Ends with SESSION's stopped reason, unless the match already ended.
                host.session.stop();
                self.stopped_at = Some(elapsed);
            }
        }
        let Some(stopped_at) = self.stopped_at else {
            return false;
        };
        host.links.is_empty() || elapsed.saturating_sub(stopped_at) >= DRAIN
    }
}

/// Ctrl-C, the signal that asks a process to end, and the one it gets when its terminal closes.
mod asked {
    use std::sync::atomic::{AtomicBool, Ordering};

    const HANGUP: i32 = 1;
    const INTERRUPT: i32 = 2;
    const TERMINATE: i32 = 15;
    const DEFAULT: usize = 0;
    const IGNORE: usize = 1;
    static ASKED: AtomicBool = AtomicBool::new(false);

    #[expect(unsafe_code, reason = "only C's signal hears Ctrl-C")]
    unsafe extern "C" {
        fn signal(signal: i32, handler: usize) -> usize;
    }

    pub(super) fn to_end() -> bool {
        ASKED.load(Ordering::Relaxed)
    }

    #[expect(unsafe_code, reason = "only C's signal hears Ctrl-C")]
    pub(super) fn listen() {
        let hear: extern "C" fn(i32) = hear;
        for number in [INTERRUPT, TERMINATE] {
            // SAFETY: both numbers are the same on macOS and Linux, and `hear` has C's calling convention.
            unsafe { signal(number, hear as usize) };
        }
        // SAFETY: as above.
        if unsafe { signal(HANGUP, hear as usize) } == IGNORE {
            // `nohup` asked for a host that outlives its terminal.
            // SAFETY: as above.
            unsafe { signal(HANGUP, IGNORE) };
        }
    }

    /// The first one ends the match, and the next ends the process as it would any other.
    #[expect(unsafe_code, reason = "only C's signal hears Ctrl-C")]
    extern "C" fn hear(number: i32) {
        ASKED.store(true, Ordering::Relaxed);
        // SAFETY: a handler may store to a lock-free atomic and may call `signal`.
        unsafe { signal(number, DEFAULT) };
    }
}

/// Write the contract's report: one line of JSON, the first the host prints. A line the host
/// cannot write is dropped and ends nothing.
pub(super) fn report(ticket: &thrum_transport::Ticket, rule_set: &str) {
    let line = serde_json::json!({
        "event": "host",
        "ticket": ticket.to_string(),
        "rule_set": rule_set,
    });
    let mut stdout = io::stdout().lock();
    drop(writeln!(stdout, "{line}"));
    drop(stdout.flush());
}
