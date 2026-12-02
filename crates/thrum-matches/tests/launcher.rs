#[cfg(unix)]
use std::{fs, net::UdpSocket, process::Command, time::Duration};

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
    let log = fs::read_to_string(&server.log).expect("loaded log");
    assert!(log.contains("stdout 0") && log.contains("stderr 0"));
    assert!(!log.contains("thrum1@"));
}

#[cfg(unix)]
#[test]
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
