//! Restartable reservations for the loopback Compute Engine launcher.

mod compute;
mod store;

use std::{
    collections::HashMap,
    io,
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    sync::{Mutex, mpsc},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use thrum_transport::Ticket;

use self::{
    compute::{Instance, Operation, OperationStatus, request, segment},
    store::Store,
};
use crate::{Config, ConfigError, Service, http::Refusal, invite, launcher};

const POLL: Duration = Duration::from_millis(25);

/// Local endpoints and placement settings for the Google Cloud stand-in.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CloudConfig {
    /// Private directory shared by consecutive service processes.
    pub directory: PathBuf,
    /// Loopback endpoint for the zonal Compute Engine requests.
    pub compute: SocketAddr,
    /// Loopback endpoint for the independent supervisor status.
    pub supervisor: SocketAddr,
    /// Fixture project identifier.
    pub project: String,
    /// Zone used when the admitted client address has no mapping.
    pub default_zone: String,
    /// Zones indexed by admitted client address.
    #[serde(default)]
    pub zones: HashMap<IpAddr, String>,
}

impl CloudConfig {
    pub(crate) fn validate(&self) -> Result<(), ConfigError> {
        if self.directory.as_os_str().is_empty()
            || [self.compute, self.supervisor]
                .iter()
                .any(|addr| !addr.ip().is_loopback() || addr.port() == 0)
            || !segment(&self.project)
            || !segment(&self.default_zone)
            || !self.zones.values().all(|zone| segment(zone))
        {
            return Err(ConfigError(
                "invalid loopback Google Cloud launcher settings",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Reservation {
    name: String,
    zone: String,
    insert_id: String,
    code: [u8; 8],
    rule_set: String,
    bind: SocketAddr,
    empty_seconds: u64,
    longest_seconds: u64,
    stop_ms: u64,
    deadline_ms: u64,
    phase: Phase,
}

#[derive(Clone, Serialize, Deserialize)]
enum Phase {
    Insert(Option<String>),
    Starting,
    Live {
        instance: String,
        host: String,
        ticket: String,
    },
    Retire {
        request_id: String,
        operation: Option<String>,
    },
    ConfirmAbsent,
}

impl Reservation {
    fn valid(&self) -> bool {
        segment(&self.name)
            && segment(&self.zone)
            && segment(&self.insert_id)
            && match &self.phase {
                Phase::Insert(op) => op.as_deref().is_none_or(segment),
                Phase::Retire {
                    request_id,
                    operation,
                } => segment(request_id) && operation.as_deref().is_none_or(segment),
                Phase::Starting | Phase::Live { .. } | Phase::ConfirmAbsent => true,
            }
    }

    fn expired(&self) -> bool {
        now_ms() >= self.deadline_ms
    }
}

fn now_ms() -> u64 {
    milliseconds(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default(),
    )
}

fn milliseconds(span: Duration) -> u64 {
    u64::try_from(span.as_millis()).unwrap_or(u64::MAX)
}

fn request_id() -> io::Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    // Compute Engine requestId is a nonzero UUID. Use random (version 4) IDs.
    bytes[6] = (bytes[6] & 15) | 64;
    bytes[8] = (bytes[8] & 63) | 128;
    let hex = u128::from_be_bytes(bytes);
    Ok(format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        hex >> 96,
        (hex >> 80) & 0xffff,
        (hex >> 64) & 0xffff,
        (hex >> 48) & 0xffff,
        hex & 0xffff_ffff_ffff
    ))
}

fn retire() -> io::Result<Phase> {
    Ok(Phase::Retire {
        request_id: request_id()?,
        operation: None,
    })
}

#[derive(Deserialize)]
struct HostStatus {
    instance_id: String,
    host_id: String,
    state: HostState,
    report: Option<launcher::Report>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum HostState {
    Starting,
    Running,
    Exited,
}

enum Host {
    Unknown,
    Ended,
    Running {
        instance: String,
        host: String,
        ticket: Ticket,
    },
    Refused(Refusal),
}

pub(crate) struct Cloud {
    config: CloudConfig,
    store: Mutex<Store>,
}

impl Cloud {
    pub(crate) fn open(config: CloudConfig) -> io::Result<Self> {
        let store = Store::open(&config)?;
        Ok(Self {
            config,
            store: Mutex::new(store),
        })
    }

    pub(crate) fn usage(&self) -> usize {
        self.store.lock().expect("cloud directory").entries().len()
    }

    pub(crate) fn create(
        &self,
        service: &Service,
        client: IpAddr,
        rule_set: String,
    ) -> Result<([u8; 8], Ticket), Refusal> {
        let config = &service.config;
        let (send, receive) = mpsc::sync_channel(1);
        let launch = self.reserve(config, client, rule_set, send)?;
        while !service.stopping() && !launch.expired() {
            match receive.recv_timeout(POLL) {
                Ok(result) => return result.map(|ticket| (launch.code, ticket)),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
        // Serialize withdrawal with publishing. If the launcher won, its
        // durable answer is already queued rather than reported as a failure.
        self.store
            .lock()
            .expect("cloud directory")
            .abandon(&launch.name);
        receive
            .try_recv()
            .unwrap_or(Err(Refusal::HostDidNotStart))
            .map(|ticket| (launch.code, ticket))
    }

    fn reserve(
        &self,
        config: &Config,
        client: IpAddr,
        rule_set: String,
        creator: store::Creator,
    ) -> Result<Reservation, Refusal> {
        let failure = |_| Refusal::HostDidNotStart;
        let mut store = self.store.lock().expect("cloud directory");
        if store.entries().len() >= config.matches {
            return Err(Refusal::Full);
        }
        let code = invite::unique(|code| store.entries().iter().any(|launch| &launch.code == code))
            .map_err(|_| Refusal::HostDidNotStart)?;
        let insert_id = request_id().map_err(failure)?;
        let deadline_ms = now_ms().saturating_add(milliseconds(config.report_wait));
        let launch = Reservation {
            name: format!("thrum-{insert_id}"),
            zone: self
                .config
                .zones
                .get(&client)
                .unwrap_or(&self.config.default_zone)
                .clone(),
            insert_id,
            code,
            rule_set,
            bind: SocketAddr::new(config.bind_ip, *config.ports.start()),
            empty_seconds: config.empty.as_secs(),
            longest_seconds: config.longest.as_secs(),
            stop_ms: milliseconds(config.stop_wait),
            deadline_ms,
            phase: Phase::Insert(None),
        };
        store.add(launch.clone(), creator).map_err(failure)?;
        Ok(launch)
    }

    pub(crate) fn resolve(&self, code: [u8; 8]) -> Option<(String, Ticket)> {
        let launch = {
            let store = self.store.lock().expect("cloud directory");
            store
                .entries()
                .iter()
                .find(|row| row.code == code && matches!(row.phase, Phase::Live { .. }))?
                .clone()
        };
        // A saved report is not liveness. Ask both owners before releasing the
        // saved pin even on the first request after a restart.
        let Host::Running {
            instance,
            host,
            ticket,
        } = self.observe(&launch).ok()?
        else {
            return None;
        };
        let store = self.store.lock().expect("cloud directory");
        let row = store.entries().iter().find(|row| row.name == launch.name)?;
        matches!(&row.phase, Phase::Live { instance: saved_instance, host: saved_host, ticket: saved_ticket }
            if *saved_instance == instance && *saved_host == host && *saved_ticket == ticket.to_string())
            .then(|| (launch.rule_set, ticket))
    }

    pub(crate) fn run(&self, service: &Service) {
        while !service.stopping() {
            let launches = self
                .store
                .lock()
                .expect("cloud directory")
                .entries()
                .to_vec();
            for launch in launches {
                if service.stopping() {
                    return;
                }
                if let Err(error) = self.advance(launch) {
                    // A transport failure is uncertainty, not a released place.
                    // Retry on the next pass without exposing the ticket.
                    if service.config.request_logs {
                        service.log(format!("cloud reconciliation deferred: {error}"));
                    }
                }
            }
            thread::sleep(POLL);
        }
    }

    fn observe(&self, launch: &Reservation) -> io::Result<Host> {
        let Some(instance) = self.config.instance(launch)? else {
            return Ok(if matches!(launch.phase, Phase::Live { .. }) {
                Host::Ended
            } else {
                Host::Unknown
            });
        };
        if let Phase::Live {
            instance: saved, ..
        } = &launch.phase
            && *saved != instance.id
        {
            return Ok(Host::Ended);
        }
        if instance.status != "RUNNING" {
            return Ok(
                if matches!(
                    instance.status.as_str(),
                    "TERMINATED" | "STOPPING" | "SUSPENDED" | "SUSPENDING"
                ) {
                    Host::Ended
                } else {
                    Host::Unknown
                },
            );
        }
        self.observe_supervisor(launch, instance)
    }

    fn observe_supervisor(&self, launch: &Reservation, instance: Instance) -> io::Result<Host> {
        if instance.id.is_empty() {
            return Ok(Host::Unknown);
        }
        let Some(status): Option<HostStatus> = request(
            self.config.supervisor,
            "GET",
            &format!("/status/{}/{}", launch.zone, launch.name),
            None,
        )?
        else {
            return Ok(Host::Unknown);
        };
        if status.instance_id != instance.id || status.host_id.is_empty() {
            return Ok(Host::Unknown);
        }
        if let Phase::Live { host, .. } = &launch.phase
            && *host != status.host_id
        {
            return Ok(Host::Ended);
        }
        match status.state {
            HostState::Exited => Ok(Host::Ended),
            HostState::Starting => Ok(Host::Unknown),
            HostState::Running => {
                let Some(report) = status.report else {
                    return Ok(Host::Unknown);
                };
                let Some(address) = instance.address(launch.bind.port()) else {
                    return Ok(Host::Unknown);
                };
                Ok(
                    match launcher::checked_ticket(&report, launch.bind, address, &launch.rule_set)
                    {
                        Ok(ticket) => Host::Running {
                            instance: instance.id,
                            host: status.host_id,
                            ticket,
                        },
                        Err(reason) => Host::Refused(reason),
                    },
                )
            }
        }
    }

    fn advance(&self, mut launch: Reservation) -> io::Result<()> {
        let mut answer = None;
        let next = match &launch.phase {
            Phase::Insert(None) => {
                Some(Phase::Insert(Some(op_name(self.config.insert(&launch)?)?)))
            }
            Phase::Insert(Some(name)) => {
                let op = operation(self.config.operation(&launch, name)?, name)?;
                if op.status != OperationStatus::Done {
                    return Ok(());
                }
                if op.error.is_some() || !self.can_publish(&launch) {
                    answer = Some(Err(Refusal::HostDidNotStart));
                    Some(retire()?)
                } else {
                    Some(Phase::Starting)
                }
            }
            Phase::Starting if !self.can_publish(&launch) => {
                answer = Some(Err(Refusal::HostDidNotStart));
                Some(retire()?)
            }
            Phase::Starting => match self.observe(&launch)? {
                Host::Unknown => return Ok(()),
                Host::Running {
                    instance,
                    host,
                    ticket,
                } => {
                    let pinned = ticket.to_string();
                    answer = Some(Ok(ticket));
                    Some(Phase::Live {
                        instance,
                        host,
                        ticket: pinned,
                    })
                }
                Host::Refused(reason) => {
                    answer = Some(Err(reason));
                    Some(retire()?)
                }
                Host::Ended => {
                    answer = Some(Err(Refusal::HostDidNotStart));
                    Some(retire()?)
                }
            },
            Phase::Live { ticket: saved, .. } => match self.observe(&launch)? {
                Host::Unknown => return Ok(()),
                Host::Running { ticket, .. } if ticket.to_string() == *saved => return Ok(()),
                _ => Some(retire()?),
            },
            Phase::Retire {
                request_id,
                operation: None,
            } => match self.config.delete(&launch, request_id)? {
                Some(op) => Some(Phase::Retire {
                    request_id: request_id.clone(),
                    operation: Some(op_name(Some(op))?),
                }),
                None => Some(Phase::ConfirmAbsent),
            },
            Phase::Retire {
                operation: Some(name),
                ..
            } => {
                if operation(self.config.operation(&launch, name)?, name)?.status
                    != OperationStatus::Done
                {
                    return Ok(());
                }
                Some(Phase::ConfirmAbsent)
            }
            Phase::ConfirmAbsent => match self.config.instance(&launch)? {
                None => None,
                Some(_) => Some(retire()?),
            },
        };
        let mut store = self.store.lock().expect("cloud directory");
        // The supervisor query ran outside this lock. The create may have
        // timed out or withdrawn while we waited. Recheck at the only
        // transition that makes a new invite resolvable.
        let next = if matches!(answer, Some(Ok(_))) && !store.can_publish(&launch) {
            answer = Some(Err(Refusal::HostDidNotStart));
            Some(retire()?)
        } else {
            next
        };
        let name = launch.name.clone();
        let change = next.map(|phase| {
            launch.phase = phase;
            launch
        });
        store.update(&name, change, answer)
    }

    fn can_publish(&self, launch: &Reservation) -> bool {
        self.store
            .lock()
            .expect("cloud directory")
            .can_publish(launch)
    }
}

fn op_name(op: Option<Operation>) -> io::Result<String> {
    op.map(|op| op.name)
        .filter(|name| segment(name))
        .ok_or_else(|| io::Error::other("missing zonal operation identity"))
}

fn operation(op: Option<Operation>, expected: &str) -> io::Result<Operation> {
    op.filter(|op| op.name == expected)
        .ok_or_else(|| io::Error::other("zonal operation identity did not match"))
}
