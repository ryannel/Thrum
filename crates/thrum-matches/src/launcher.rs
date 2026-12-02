use std::{
    io::{BufRead, BufReader, Read},
    net::SocketAddr,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        mpsc::{self, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

use serde::Deserialize;
use thrum_transport::Ticket;

use crate::{Service, http::Refusal};

const HOUSEKEEPING: Duration = Duration::from_millis(10);
const REPORT_BYTES: usize = 4096;
const LOG_BYTES: usize = 8192;

#[derive(Deserialize)]
struct Report {
    event: String,
    ticket: String,
    rule_set: String,
}

fn bounded_line(reader: &mut impl BufRead, storage: &mut Vec<u8>, limit: usize) -> bool {
    storage.clear();
    loop {
        let Ok(buffer) = reader.fill_buf() else {
            return false;
        };
        if buffer.is_empty() {
            return !storage.is_empty();
        }
        let end = buffer.iter().position(|byte| *byte == b'\n');
        let used = end.map_or(buffer.len(), |index| index + 1);
        let copied = used.min(limit - storage.len());
        storage.extend_from_slice(&buffer[..copied]);
        reader.consume(used);
        if end.is_some() {
            return true;
        }
    }
}

fn drain(
    pipe: impl Read,
    report: Option<SyncSender<Option<Report>>>,
    service: &Service,
    port: u16,
    stream: &str,
) {
    let mut reader = BufReader::new(pipe);
    let mut bytes = Vec::new();
    if let Some(report) = report {
        let parsed = bounded_line(&mut reader, &mut bytes, REPORT_BYTES)
            .then(|| serde_json::from_slice::<Report>(&bytes).ok())
            .flatten()
            .filter(|value| bytes.ends_with(b"\n") && value.event == "host");
        drop(report.try_send(parsed));
    }
    if service.config.host_logs {
        while bounded_line(&mut reader, &mut bytes, LOG_BYTES) {
            let line = String::from_utf8_lossy(&bytes);
            // The first stdout line is always consumed above. Ignore any later
            // line that repeats a ticket in its canonical form.
            if !line.contains("thrum1@") {
                service.log(format!("host {port} {stream} {}", line.trim_end()));
            }
        }
    } else {
        drop(std::io::copy(&mut reader, &mut std::io::sink()));
    }
}

struct ChildLifetime {
    child: Child,
    started: Instant,
    live: Option<Instant>,
    stopping: Option<Instant>,
}

impl ChildLifetime {
    fn stop(&mut self, now: Instant) {
        if self.stopping.is_none() {
            self.stopping = Some(now);
            drop(self.child.stdin.take());
        }
    }

    fn keep(
        &mut self,
        service: &Service,
        port: u16,
        report: &mpsc::Receiver<Option<Report>>,
        expected: &str,
        created: &SyncSender<Result<Ticket, Refusal>>,
    ) -> Refusal {
        let mut failure = Refusal::HostDidNotStart;
        loop {
            let now = Instant::now();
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
                        .is_some_and(|then| now.duration_since(then) >= service.config.longest)
                {
                    self.stop(now);
                } else if self.live.is_none() {
                    let result = match report.try_recv() {
                        Ok(Some(row)) => Some(check_report(&row, service, port, expected)),
                        Ok(None) | Err(mpsc::TryRecvError::Disconnected) => {
                            Some(Err(Refusal::HostDidNotStart))
                        }
                        Err(mpsc::TryRecvError::Empty)
                            if now.duration_since(self.started) >= service.config.report_wait =>
                        {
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
                .is_some_and(|then| now.duration_since(then) >= service.config.stop_wait)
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
    if report.rule_set != expected {
        return Err(Refusal::OtherBuild);
    }
    let ticket = report
        .ticket
        .parse::<Ticket>()
        .map_err(|_| Refusal::HostDidNotStart)?;
    let address = SocketAddr::new(service.config.bind_ip, port);
    if ticket.address != address.to_string() {
        return Err(Refusal::HostDidNotStart);
    }
    Ok(ticket.readdress(SocketAddr::new(service.config.public_ip, port)))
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
    let started = Instant::now();
    service.log(format!("host {port} start pid={}", child.id()));
    let output = child.stdout.take().expect("piped host stdout");
    let errors = child.stderr.take().expect("piped host stderr");
    let (send, report) = mpsc::sync_channel(1);
    let mut lifetime = ChildLifetime {
        child,
        started,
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
