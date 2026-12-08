#[cfg(unix)]
use std::{
    fs,
    io::{Read, Write},
    net::UdpSocket,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[cfg(unix)]
use serde_json::json;

#[cfg(unix)]
use crate::fixture::{self, Folder, Process, port, unused, wait};

#[cfg(unix)]
const SECOND: Duration = Duration::from_secs(1);

#[cfg(unix)]
fn exists(pid: u32) -> bool {
    Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "pid="])
        .output()
        .expect("process list")
        .status
        .success()
}

#[cfg(unix)]
fn started(folder: &Folder, port: u16) -> (String, u32) {
    wait(SECOND, || {
        let row = fs::read_to_string(folder.mark(port, "start")).ok()?;
        let (settings, pid) = row.rsplit_once(' ')?;
        Some((settings.to_owned(), pid.parse::<u32>().ok()?))
    })
}

#[cfg(unix)]
struct Orphan(u32);
#[cfg(unix)]
impl Drop for Orphan {
    fn drop(&mut self) {
        if exists(self.0) {
            drop(
                Command::new("kill")
                    .args(["-KILL", &self.0.to_string()])
                    .status(),
            );
        }
    }
}

#[cfg(unix)]
#[test]
#[ignore = "long: ./dev long-tests (thrum-matches it); load-only subprocess startup timeout at fixture.rs:333"]
fn launcher_counts_bound_ports_and_reuses_an_exited_hosts_port() {
    let folder = Folder::new();
    let range = fixture::available_ports(3);
    let first = *range.start();
    let occupied = UdpSocket::bind(("127.0.0.1", first)).expect("external port holder");
    let cfg = fixture::config(&folder, range);
    let mut server = Process::start(&folder, &cfg, "allocator");
    assert_eq!(server.api.health().body, json!({"in_use":1, "allowed":4}));
    let first_live = server.api.create();
    let second_live = server.api.create();
    let a = port(&first_live.body);
    let b = port(&second_live.body);
    assert_eq!((a, b), (first + 1, first + 2));
    let (values, pid) = started(&folder, a);
    let (_, second_pid) = started(&folder, b);
    assert_eq!(
        values,
        format!(
            "127.0.0.1:{a} {} {}",
            cfg.empty.as_secs(),
            cfg.longest.as_secs()
        )
    );
    assert!(!unused(a) && !unused(b));
    let code = first_live.body["code"].as_str().expect("code");
    folder.end(a);
    wait(SECOND, || {
        (server.api.resolve(code).body["reason"] == "no_such_match").then_some(())
    });
    assert!(!exists(pid));
    assert_eq!(port(&server.api.create().body), a);
    let (_, again_pid) = started(&folder, a);
    assert_ne!(again_pid, pid);
    server.stop();
    for host in [second_pid, again_pid] {
        assert!(!exists(host));
    }
    assert!(unused(a) && unused(b));
    drop(occupied);
}

#[cfg(unix)]
#[test]
#[ignore = "long: ./dev long-tests (thrum-matches it); load-only subprocess startup timeout at fixture.rs:333"]
fn no_report_is_refused_and_both_pipes_are_drained_without_logging_the_ticket() {
    let folder = Folder::new();
    let ports = fixture::available_ports(1);
    let only = *ports.start();
    let mut config = fixture::config(&folder, ports);
    config.report_wait = Duration::from_millis(800);
    config.stop_wait = Duration::from_millis(500);
    config.host_logs = true;
    folder.mode("silent");
    let mut server = Process::start(&folder, &config, "pipes");
    server.api.create().refusal("host_did_not_start");
    assert!(folder.mark(only, "stop").exists());
    assert!(unused(only));
    let (_, silent) = started(&folder, only);
    assert!(!exists(silent));

    folder.mode("noisy");
    assert_eq!(server.api.create().status, 200);
    wait(Duration::from_secs(2), || {
        folder.mark(only, "noisy").exists().then_some(())
    });
    server.stop();
    assert_host_log(&fs::read_to_string(&server.log).expect("loaded log"), only);
}

#[cfg(unix)]
fn assert_host_log(log: &str, port: u16) {
    for (stream, fill) in [("stdout", "x"), ("stderr", "y")] {
        let prefix = format!("host {port} {stream} ");
        let mut rows = log.lines().filter_map(|line| line.strip_prefix(&prefix));
        for index in 0..10_000 {
            let row = format!("{stream} {index}");
            assert_eq!(rows.next(), Some(row.as_str()));
        }
        let row = format!("long {}  ", fill.repeat(24_000));
        assert_eq!(rows.next(), Some(row.as_str()));
        assert_eq!(
            rows.next(),
            Some("Ticket format is thrum1@<address>@<hash>")
        );
        let wide = format!("wide {}  ", "z".repeat(128 * 1024));
        assert_eq!(rows.next(), Some(wide.as_str()));
        let larger = format!("larger {}  ", "aB7!".repeat(288 * 1024));
        assert_eq!(rows.next(), Some(larger.as_str()));
        assert_eq!(rows.next(), Some("after large diagnostics"));
        assert_eq!(rows.next(), None);
    }
    assert_eq!(log.matches("thrum1@").count(), 2);
    assert!(!log.lines().any(|line| line.starts_with("log dropped ")));
    writeln!(
        std::io::stdout().lock(),
        "port {port}: both streams kept 10,000 numbered rows and all diagnostics up to 1,179,648 payload bytes; no ticket leaked"
    )
    .expect("record host rows");
}

#[cfg(unix)]
#[test]
#[ignore = "long: ./dev long-tests (thrum-matches it); load-only subprocess startup timeout at fixture.rs:333"]
fn host_finishes_a_burst_before_the_log_destination_resumes_reading() {
    let folder = Folder::new();
    let mut cfg = fixture::config(&folder, fixture::available_ports(1));
    cfg.host_logs = true;
    folder.mode("noisy");
    let mut server = Process::start_with_stdout(&folder, &cfg, "pipe", Some(Stdio::piped()));
    let live = port(&server.api.create().body);
    let mut output = server.child.stdout.take().expect("service output");
    // Nothing reads the service's log until the host has written both streams.
    wait(Duration::from_secs(3), || {
        folder.mark(live, "noisy").exists().then_some(())
    });
    server.signal_stop();
    let reader = thread::spawn(move || {
        // Past the former 500 ms idle timeout, but inside the stop window.
        thread::sleep(Duration::from_millis(900));
        let mut log = String::new();
        output.read_to_string(&mut log).expect("service log");
        log
    });
    server.wait_stopped();
    assert_host_log(&reader.join().expect("log reader"), live);
}

#[cfg(unix)]
#[test]
#[ignore = "long: ./dev long-tests (thrum-matches it); load-only subprocess startup timeout at fixture.rs:333"]
fn successive_hosts_retire_even_when_the_log_backlog_is_full() {
    let folder = Folder::new();
    let mut cfg = fixture::config(&folder, fixture::available_ports(1));
    cfg.host_logs = true;
    folder.mode("saturating");
    let mut server = Process::start_with_stdout(&folder, &cfg, "saturated", Some(Stdio::piped()));
    let mut output = server.child.stdout.take().expect("service output");
    for _ in 0..3 {
        let live = port(&server.api.create().body);
        let marker = folder.mark(live, "saturating");
        wait(Duration::from_secs(3), || marker.exists().then_some(()));
        fs::remove_file(marker).expect("reset burst witness");
        folder.end(live);
        wait(Duration::from_secs(2), || {
            (server.api.health().body["in_use"] == 0).then_some(())
        });
        assert!(unused(live));
    }
    let reader = thread::spawn(move || {
        let mut log = String::new();
        output.read_to_string(&mut log).expect("service log");
        log
    });
    server.stop();
    let log = reader.join().expect("log reader");
    let rows = log
        .lines()
        .filter(|line| line.ends_with("ssssssss"))
        .count();
    let dropped: usize = log
        .lines()
        .filter_map(|line| line.strip_prefix("log dropped "))
        .map(|report| report.split_once(' ').expect("dropped row count").0)
        .map(|count| count.parse::<usize>().expect("numeric drop count"))
        .sum();
    assert!((1..100).contains(&rows), "{rows} retained host rows");
    assert!(dropped >= 576 - rows, "{dropped} dropped rows");
}

#[cfg(unix)]
#[test]
#[ignore = "long: ./dev long-tests (thrum-matches it); load-only subprocess startup timeout at fixture.rs:333"]
fn a_closed_log_sink_does_not_hold_the_host_or_service_open() {
    let folder = Folder::new();
    let mut cfg = fixture::config(&folder, fixture::available_ports(1));
    cfg.host_logs = true;
    folder.mode("noisy");
    let mut server = Process::start_with_stdout(&folder, &cfg, "pipe", Some(Stdio::piped()));
    drop(server.child.stdout.take());
    let live = port(&server.api.create().body);
    let (_, pid) = started(&folder, live);
    wait(Duration::from_secs(3), || {
        folder.mark(live, "noisy").exists().then_some(())
    });
    server.stop();
    assert!(folder.mark(live, "stop").exists() && unused(live) && !exists(pid));
}

#[cfg(unix)]
#[test]
#[ignore = "long: ./dev long-tests (thrum-matches it); load-only subprocess startup timeout at fixture.rs:333"]
fn a_report_is_late_when_only_its_prefix_arrives_before_the_deadline() {
    let folder = Folder::new();
    let mut cfg = fixture::config(&folder, fixture::available_ports(1));
    let only = *cfg.ports.start();
    cfg.report_wait = Duration::from_millis(650);
    cfg.stop_wait = Duration::from_millis(750);
    folder.mode("partial");
    let mut server = Process::start(&folder, &cfg, "late-report");
    server.api.create().refusal("host_did_not_start");
    assert!(folder.mark(only, "partial").exists());
    assert_eq!(
        fs::read_to_string(folder.mark(only, "stop")).expect("late newline witness"),
        "stdin closed; late newline written"
    );
    let (_, pid) = started(&folder, only);
    assert!(unused(only) && !exists(pid));
    folder.mode("normal");
    assert_eq!(port(&server.api.create().body), only);
    server.stop();
}

#[cfg(unix)]
#[test]
#[ignore = "long: ./dev long-tests (thrum-matches it); load-only subprocess startup timeout at fixture.rs:333"]
fn service_stop_releases_pending_heads_and_bodies_without_waiting_for_the_deadline() {
    let folder = Folder::new();
    let mut cfg = fixture::config(&folder, fixture::available_ports(1));
    cfg.request_wait = Duration::from_secs(12);
    cfg.stop_wait = Duration::from_secs(6);
    cfg.request_logs = true;
    let mut server = Process::start(&folder, &cfg, "stop-pending");
    let live = port(&server.api.create().body);
    let (_, pid) = started(&folder, live);
    let mut head = server.api.socket(false).expect("pending head");
    head.write_all(b"GET /health HTTP/1.1\r\nHost:")
        .expect("head prefix");
    let mut body = server.api.socket(false).expect("pending body");
    let prefix = fixture::Api::headers("/create", 64, "") + "{";
    body.write_all(prefix.as_bytes()).expect("body prefix");
    wait(SECOND, || {
        assert_eq!(server.api.health().status, 200);
        fs::read_to_string(&server.log)
            .ok()?
            .contains("request answered unfinished=3")
            .then_some(())
    });
    let stopping = Instant::now();
    server.stop();
    assert!(stopping.elapsed() < Duration::from_secs(10));
    assert!(folder.mark(live, "stop").exists() && unused(live) && !exists(pid));
    for mut socket in [head, body] {
        match socket.read(&mut [0]) {
            Ok(0) => {}
            Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => {}
            result => panic!("unfinished request was not closed: {result:?}"),
        }
    }
    writeln!(
        std::io::stdout().lock(),
        "service exited and both pending sockets closed after {:?}",
        stopping.elapsed()
    )
    .expect("record shutdown time");
}

#[cfg(unix)]
#[test]
#[ignore = "long: ./dev long-tests (thrum-matches it); load-only subprocess startup timeout at fixture.rs:333"]
fn longest_and_service_stop_force_hosts_that_ignore_eof() {
    let folder = Folder::new();
    let mut cfg = fixture::config(&folder, fixture::available_ports(2));
    cfg.longest = SECOND;
    folder.mode("ignore");
    let mut server = Process::start(&folder, &cfg, "longest");
    let a = port(&server.api.create().body);
    let (_, pid) = started(&folder, a);
    wait(Duration::from_secs(2), || {
        folder.mark(a, "stop").exists().then_some(())
    });
    assert!(exists(pid));
    wait(SECOND, || (unused(a) && !exists(pid)).then_some(()));
    fs::remove_file(folder.mark(a, "stop")).expect("reset witness");
    let b = port(&server.api.create().body);
    folder.mode("normal");
    let c = port(&server.api.create().body);
    let (_, b_pid) = started(&folder, b);
    let (_, c_pid) = started(&folder, c);
    server.stop();
    assert!(folder.mark(b, "stop").exists() && folder.mark(c, "stop").exists());
    assert!(!exists(b_pid) && !exists(c_pid));
    assert!(unused(b) && unused(c));
}

#[cfg(unix)]
#[test]
#[ignore = "long: ./dev long-tests (thrum-matches it); load-only subprocess startup timeout at fixture.rs:333"]
fn killed_service_closes_input_and_restart_counts_an_occupied_orphan() {
    let folder = Folder::new();
    let range = fixture::available_ports(1);
    let only = *range.start();
    let mut cfg = fixture::config(&folder, range);
    cfg.matches = 1;
    let mut server = Process::start(&folder, &cfg, "first");
    server.api.create();
    let (_, pid) = started(&folder, only);
    let _protection = Orphan(pid);
    server.child.kill().expect("kill service");
    server.child.wait().expect("reap service");
    wait(Duration::from_secs(5), || {
        (folder.mark(only, "stop").exists() && !exists(pid) && unused(only)).then_some(())
    });

    fs::remove_file(folder.mark(only, "stop")).expect("reset witness");
    folder.mode("ignore");
    let mut server = Process::start(&folder, &cfg, "second");
    let live = server.api.create();
    let code = live.body["code"].as_str().expect("original code");
    let (_, pid) = started(&folder, only);
    let _protection = Orphan(pid);
    server.child.kill().expect("kill service");
    server.child.wait().expect("reap service");
    wait(SECOND, || folder.mark(only, "stop").exists().then_some(()));
    assert!(exists(pid) && !unused(only));
    let mut restarted = Process::start(&folder, &cfg, "restarted");
    assert_eq!(restarted.api.health().body, json!({"in_use":1,"allowed":1}));
    restarted.api.create().refusal("full");
    restarted.api.resolve(code).refusal("no_such_match");
    folder.end(only);
    wait(SECOND, || (unused(only) && !exists(pid)).then_some(()));
    folder.mode("normal");
    assert_eq!(port(&restarted.api.create().body), only);
    restarted.stop();
    assert!(unused(only));
}
