use std::{
    io::{BufRead, BufReader, ErrorKind, Read},
    net::SocketAddr,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        mpsc::{self, SyncSender},
    },
    thread,
    time::Duration,
};

use serde::Deserialize;
use thrum_transport::{TICKET_LIMIT, Ticket};

use crate::{Service, http::Refusal};

const HOUSEKEEPING: Duration = Duration::from_millis(10);
const REPORT_BYTES: usize = 4096;
const TICKET_PREFIX: &[u8] = b"thrum1@";

#[cfg(test)]
mod tests;

#[derive(Deserialize)]
pub(crate) struct Report {
    event: String,
    ticket: String,
    rule_set: String,
}

struct ReportLine {
    arrived: Duration,
    bytes: Vec<u8>,
}

impl ReportLine {
    fn before(self, deadline: Duration) -> Result<Report, Refusal> {
        if self.arrived >= deadline || !self.bytes.ends_with(b"\n") {
            return Err(Refusal::HostDidNotStart);
        }
        serde_json::from_slice::<Report>(&self.bytes)
            .ok()
            .filter(|value| value.event == "host")
            .ok_or(Refusal::HostDidNotStart)
    }
}

fn bounded_line(reader: &mut impl BufRead, storage: &mut Vec<u8>, limit: usize) -> Option<bool> {
    storage.clear();
    let mut fits = true;
    loop {
        let buffer = match reader.fill_buf() {
            Ok(buffer) => buffer,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return None,
        };
        if buffer.is_empty() {
            return (!storage.is_empty()).then_some(fits);
        }
        let end = buffer.iter().position(|byte| *byte == b'\n');
        let used = end.map_or(buffer.len(), |index| index + 1);
        let copied = used.min(limit - storage.len());
        storage.extend_from_slice(&buffer[..copied]);
        fits &= copied == used;
        reader.consume(used);
        if end.is_some() {
            return Some(fits);
        }
    }
}

fn contains_ticket(line: &[u8]) -> bool {
    line.windows(TICKET_PREFIX.len())
        .enumerate()
        .any(|(index, marker)| {
            if marker != TICKET_PREFIX {
                return false;
            }
            let candidate = &line[index..line.len().min(index + TICKET_LIMIT)];
            let Some(address_end) = candidate[TICKET_PREFIX.len()..]
                .iter()
                .position(|&b| b == b'@')
            else {
                return false;
            };
            candidate
                .get(..TICKET_PREFIX.len() + address_end + 1 + 64)
                .and_then(|text| std::str::from_utf8(text).ok())
                .is_some_and(|text| text.parse::<Ticket>().is_ok())
        })
}

fn drain_log(mut reader: impl BufRead, log: &crate::log::Log, prefix: &[u8]) {
    let mut row = log.host(prefix);
    let mut partial = false;
    loop {
        let buffer = match reader.fill_buf() {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        if buffer.is_empty() {
            if partial {
                enqueue_diagnostic(row);
            }
            break;
        }
        if let Some(end) = buffer.iter().position(|byte| *byte == b'\n') {
            row.append(&buffer[..end]);
            enqueue_diagnostic(row);
            row = log.host(prefix);
            reader.consume(end + 1);
            partial = false;
        } else {
            row.append(buffer);
            let len = buffer.len();
            reader.consume(len);
            partial = true;
        }
    }
}

fn enqueue_diagnostic(row: crate::log::HostRow<'_>) {
    // Defer all writes until the entire line has been examined. A ticket
    // near the end must not leak part of a diagnostic or the ticket itself.
    if row.body().is_some_and(|body| !contains_ticket(body)) {
        row.enqueue();
    }
}

fn drain(
    pipe: impl Read,
    report: Option<SyncSender<Option<ReportLine>>>,
    service: &Service,
    port: u16,
    stream: &str,
) {
    let mut reader = BufReader::new(pipe);
    let mut bytes = Vec::new();
    if let Some(report) = report {
        let complete =
            (bounded_line(&mut reader, &mut bytes, REPORT_BYTES) == Some(true)).then(|| {
                ReportLine {
                    arrived: (service.clock)(),
                    bytes: std::mem::take(&mut bytes),
                }
            });
        drop(report.try_send(complete));
    }
    if service.config.host_logs {
        let prefix = format!("host {port} {stream} ");
        drain_log(reader, &service.log, prefix.as_bytes());
    } else {
        drop(std::io::copy(&mut reader, &mut std::io::sink()));
    }
}

struct ChildLifetime {
    child: Child,
    report_deadline: Duration,
    live: Option<Duration>,
    stopping: Option<Duration>,
}

impl ChildLifetime {
    fn stop(&mut self, now: Duration) {
        if self.stopping.is_none() {
            self.stopping = Some(now);
            drop(self.child.stdin.take());
        }
    }

    fn keep(
        &mut self,
        service: &Service,
        port: u16,
        report: &mpsc::Receiver<Option<ReportLine>>,
        expected: &str,
        created: &SyncSender<Result<Ticket, Refusal>>,
    ) -> Refusal {
        let mut failure = Refusal::HostDidNotStart;
        loop {
            let now = (service.clock)();
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    service.log(format!("host {port} exit {status}"));
                    break;
                }
                Ok(None) => {}
                Err(_) => {
                    drop(self.child.kill());
                    drop(self.child.wait());
                    break;
                }
            }
            if self.stopping.is_none() {
                if service.stopping()
                    || self
                        .live
                        .is_some_and(|then| now.saturating_sub(then) >= service.config.longest)
                {
                    self.stop(now);
                } else if self.live.is_none() {
                    let result = match report.try_recv() {
                        Ok(Some(row)) => Some(
                            row.before(self.report_deadline)
                                .and_then(|row| check_report(&row, service, port, expected)),
                        ),
                        Ok(None) | Err(mpsc::TryRecvError::Disconnected) => {
                            Some(Err(Refusal::HostDidNotStart))
                        }
                        Err(mpsc::TryRecvError::Empty) if now >= self.report_deadline => {
                            Some(Err(Refusal::HostDidNotStart))
                        }
                        Err(mpsc::TryRecvError::Empty) => None,
                    };
                    match result {
                        Some(Ok(ticket)) => {
                            self.live = Some(now);
                            service.ready(port, &ticket);
                            drop(created.try_send(Ok(ticket)));
                        }
                        Some(Err(reason)) => {
                            failure = reason;
                            self.stop(now);
                        }
                        None => {}
                    }
                }
            } else if self
                .stopping
                .is_some_and(|then| now.saturating_sub(then) >= service.config.stop_wait)
            {
                drop(self.child.kill());
            }
            thread::sleep(HOUSEKEEPING);
        }
        failure
    }
}

fn check_report(
    report: &Report,
    service: &Service,
    port: u16,
    expected: &str,
) -> Result<Ticket, Refusal> {
    checked_ticket(
        report,
        SocketAddr::new(service.config.bind_ip, port),
        SocketAddr::new(service.config.public_ip, port),
        expected,
    )
}

pub(crate) fn checked_ticket(
    report: &Report,
    bind: SocketAddr,
    public: SocketAddr,
    expected: &str,
) -> Result<Ticket, Refusal> {
    if report.event != "host" {
        return Err(Refusal::HostDidNotStart);
    }
    if report.rule_set != expected {
        return Err(Refusal::OtherBuild);
    }
    let ticket = report
        .ticket
        .parse::<Ticket>()
        .map_err(|_| Refusal::HostDidNotStart)?;
    if ticket.address != bind.to_string() {
        return Err(Refusal::HostDidNotStart);
    }
    Ok(ticket.readdress(public))
}

fn run(
    service: &Arc<Service>,
    port: u16,
    expected: &str,
    created: &SyncSender<Result<Ticket, Refusal>>,
) -> Refusal {
    let config = &service.config;
    let address = SocketAddr::new(config.bind_ip, port);
    let Ok(mut child) = Command::new(&config.host)
        .args(&config.host_args)
        .env("THRUM_HOST_BIND", address.to_string())
        .env(
            "THRUM_HOST_EMPTY_SECONDS",
            config.empty.as_secs().to_string(),
        )
        .env(
            "THRUM_HOST_LONGEST_SECONDS",
            config.longest.as_secs().to_string(),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    else {
        return Refusal::HostDidNotStart;
    };
    let started = (service.clock)();
    service.log(format!("host {port} start pid={}", child.id()));
    let output = child.stdout.take().expect("piped host stdout");
    let errors = child.stderr.take().expect("piped host stderr");
    let (send, report) = mpsc::sync_channel(1);
    let mut lifetime = ChildLifetime {
        child,
        report_deadline: started.saturating_add(config.report_wait),
        live: None,
        stopping: None,
    };
    thread::scope(|scope| {
        scope.spawn(|| drain(output, Some(send), service, port, "stdout"));
        scope.spawn(|| drain(errors, None, service, port, "stderr"));
        lifetime.keep(service, port, &report, expected, created)
    })
}

pub(crate) fn launch(
    service: &Arc<Service>,
    port: u16,
    expected: String,
) -> Result<Ticket, Refusal> {
    let (send, receive) = mpsc::sync_channel(1);
    let worker = Arc::clone(service);
    if thread::Builder::new()
        .spawn(move || {
            let result = if worker.stopping() {
                Refusal::HostDidNotStart
            } else {
                run(&worker, port, &expected, &send)
            };
            worker.release(port);
            drop(send.try_send(Err(result)));
        })
        .is_err()
    {
        service.release(port);
        return Err(Refusal::HostDidNotStart);
    }
    receive.recv().unwrap_or(Err(Refusal::HostDidNotStart))
}
