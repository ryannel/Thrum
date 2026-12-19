//! The match service's launch contract for a windowless host
//! (MATCH-HOSTING, "The launch contract"; GAME-SDK, "Hosted play and invite codes").
//!
//! Started with the contract's three values, which `thrum serve` passes on from its environment
//! as launch options and an exported host reads from its own, the host binds what it was
//! given, reports its ticket and rule-set identity as its first line, keeps its saves in its own
//! memory, and ends itself on closed input, the empty time or the longest time. Run by hand
//! without them it watches nothing here.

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

/// The environment variable a match service sets for each launch option, when it starts a host
/// directly rather than through `thrum serve`.
pub(super) fn environment(option: &str) -> &'static str {
    match option {
        BIND => "THRUM_HOST_BIND",
        EMPTY => "THRUM_HOST_EMPTY_SECONDS",
        _ => "THRUM_HOST_LONGEST_SECONDS",
    }
}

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

/// Watches a contract host's input and clocks, and decides when it stops and exits.
pub(super) struct Watch {
    contract: LaunchContract,
    input_closed: Arc<AtomicBool>,
    empty_since: Option<Duration>,
    stopped_at: Option<Duration>,
}

impl Watch {
    /// Begin watching standard input, which the service holds open and never writes.
    pub(super) fn start(contract: LaunchContract) -> Self {
        let input_closed = Arc::new(AtomicBool::new(false));
        let observed = Arc::clone(&input_closed);
        std::thread::spawn(move || {
            // Whatever arrives is ignored; the end of input, or a read error, is the stop.
            drop(io::copy(&mut io::stdin().lock(), &mut io::sink()));
            observed.store(true, Ordering::Relaxed);
        });
        Self {
            contract,
            input_closed,
            empty_since: None,
            stopped_at: None,
        }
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
            let stop = self.input_closed.load(Ordering::Relaxed)
                || elapsed >= self.contract.longest
                || self
                    .empty_since
                    .is_some_and(|since| elapsed.saturating_sub(since) >= self.contract.empty)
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
        host.links
            .retain(|link| host.session.stream(*link).is_some());
        host.links.is_empty() || elapsed.saturating_sub(stopped_at) >= DRAIN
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

#[cfg(test)]
mod tests {
    use super::{EMPTY, LONGEST, LaunchContract, environment};
    use std::time::Duration;

    /// An exported host has no `thrum serve` in front of it: it reads the names MATCH-HOSTING's
    /// launcher sets.
    #[test]
    fn an_exported_host_reads_the_launchers_names() {
        let given = [
            ("THRUM_HOST_BIND", "127.0.0.1:47000"),
            ("THRUM_HOST_EMPTY_SECONDS", "60"),
            ("THRUM_HOST_LONGEST_SECONDS", "600"),
        ];
        let read = |name: &str| {
            given
                .iter()
                .find(|(key, _)| *key == environment(name))
                .map(|(_, value)| (*value).into())
        };
        let contract = LaunchContract::read(read)
            .expect("a whole contract")
            .expect("the contract's values");
        assert_eq!(contract.bind.port(), 47000);
        assert_eq!(contract.empty, Duration::from_secs(60));
        assert_eq!(contract.longest, Duration::from_secs(600));
        assert_ne!(environment(EMPTY), environment(LONGEST));
    }
}
