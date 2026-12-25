use std::{
    io::{Read, Write},
    net::TcpStream,
    process::Command,
    sync::{Arc, Barrier},
    thread,
    time::Duration,
};

use serde_json::json;

use crate::fixture::{self, Answer, Api, Folder, InProcess, ORIGIN, RULE, read_answer, wait};

#[test]
fn starting_hosts_count_against_capacity() {
    let folder = Folder::new();
    folder.mode("held");
    let mut cfg = fixture::config(&folder, folder.available_ports(3));
    cfg.matches = 1;
    let service = InProcess::start(cfg);
    let api = service.api;
    let start = Arc::new(Barrier::new(3));
    thread::scope(|scope| {
        let join = || {
            let at_once = Arc::clone(&start);
            scope.spawn(move || {
                at_once.wait();
                api.create()
            })
        };
        let one = join();
        let two = join();
        start.wait();
        wait(|| (api.health().body["in_use"] == 1).then_some(()));
        wait(|| (one.is_finished() || two.is_finished()).then_some(()));
        assert!(
            one.is_finished() ^ two.is_finished(),
            "one create stays pending until the report"
        );
        std::fs::write(folder.0.join("report"), "").expect("allow the host to report");
        let a = one.join().expect("create");
        let b = two.join().expect("create");
        let (live, refused) = if a.status == 200 { (a, b) } else { (b, a) };
        live.created_port();
        refused.refusal("full");
    });
}

#[test]
fn direct_rates_ignore_a_header_and_reset_on_the_manual_clock() {
    let folder = Folder::new();
    let mut cfg = fixture::config(&folder, folder.available_ports(5));
    cfg.creates_per_minute = 1;
    let service = InProcess::dual_stack(cfg);
    let api = service.api;
    let first = api.create();
    first.created_port();
    let code = first.body["code"].as_str().expect("code");
    let body = json!({"rule_set": RULE});
    api.post(false, "/create", &body, "X-Forwarded-For: 192.0.2.1\r\n")
        .refusal("too_many_requests");
    api.post(true, "/create", &body, "").created_port();
    let never = if code == "22222222" {
        "33333333"
    } else {
        "22222222"
    };
    for _ in 0..10 {
        api.resolve(never).refusal("no_such_match");
    }
    api.resolve(never).refusal("too_many_requests");
    api.resolve(code).refusal("too_many_requests");
    assert_eq!(
        api.post(
            true,
            "/resolve",
            &json!({"rule_set": RULE, "code": code}),
            ""
        )
        .body["ticket"],
        first.body["ticket"]
    );
    service.set_seconds(59);
    api.resolve(code).refusal("too_many_requests");
    service.set_seconds(60);
    assert_eq!(api.resolve(code).body["ticket"], first.body["ticket"]);
    api.create().created_port();
}

#[test]
fn configured_proxy_counts_the_last_address_only_for_trusted_peers() {
    let folder = Folder::new();
    let mut cfg = fixture::config(&folder, folder.available_ports(5));
    cfg.creates_per_minute = 1;
    cfg.proxy_header = Some("X-Forwarded-For".into());
    cfg.proxies = vec!["127.0.0.0/24".parse().expect("trusted range")];
    let service = InProcess::dual_stack(cfg);
    let api = service.api;
    let body = json!({"rule_set": RULE});
    api.post(false, "/create", &body, "X-Forwarded-For: 192.0.2.1\r\n")
        .created_port();
    api.post(
        false,
        "/create",
        &body,
        "X-Forwarded-For: 192.0.2.2, 192.0.2.1\r\n",
    )
    .refusal("too_many_requests");
    api.post(false, "/create", &body, "X-Forwarded-For: 192.0.2.2\r\n")
        .created_port();
    api.post(true, "/create", &body, "X-Forwarded-For: 192.0.2.1\r\n")
        .created_port();
    api.post(true, "/create", &body, "X-Forwarded-For: 192.0.2.3\r\n")
        .refusal("too_many_requests");

    let result = Command::new(env!("CARGO_BIN_EXE_thrum-matches"))
        .env("THRUM_MATCH_PROXY_HEADER", "x-forwarded-for")
        .env_remove("THRUM_MATCH_PROXIES")
        .output()
        .expect("invalid service configuration");
    assert!(!result.status.success());
    assert!(
        String::from_utf8_lossy(&result.stderr)
            .contains("trusted proxy addresses must be configured together")
    );
}

#[test]
fn a_home_network_counts_as_one_client() {
    let folder = Folder::new();
    let mut cfg = fixture::config(&folder, folder.available_ports(5));
    cfg.creates_per_minute = 1;
    cfg.unfinished_per_ip = 1;
    cfg.request_wait = Duration::from_secs(1);
    cfg.proxy_header = Some("X-Forwarded-For".into());
    cfg.proxies = vec!["127.0.0.1".parse().expect("trusted peer")];
    let service = InProcess::start(cfg);
    let api = service.api;
    let body = json!({"rule_set": RULE});
    let from = |address| format!("X-Forwarded-For: {address}\r\n");
    let create = |address| api.post(false, "/create", &body, &from(address));
    create("2001:db8:0:1::1").created_port();
    create("2001:db8:0:1:9:8:7:6").refusal("too_many_requests");
    create("2001:db8:0:2::1").created_port();
    // Neighbours on IPv4 share nothing, and are two clients.
    create("192.0.2.1").created_port();
    create("192.0.2.2").created_port();

    // The network's one unfinished request may come from any of its machines.
    let machines = ["2001:db8:0:3::1", "2001:db8:0:3::2"];
    let (busy, held) = first_answer(
        machines
            .map(|address| pending(api, false, &from(address)))
            .into(),
    );
    busy.refusal("busy");
    service.set_seconds(1);
    for socket in held {
        read_answer(socket).refusal("too_slow");
    }
}

#[test]
fn health_answers_from_what_is_known_without_trying_the_ports() {
    let folder = Folder::new();
    let service = InProcess::start(fixture::config(&folder, folder.available_ports(3)));
    let api = service.api;
    assert_eq!(api.health().body["in_use"], 0);
    let port = api.create().created_port();
    assert_eq!(api.health().body["in_use"], 1);
    // Another program takes a port. No check of health looks for that; the next create does.
    let next = std::net::UdpSocket::bind(("127.0.0.1", port + 1)).expect("a free port");
    assert_eq!(api.health().body["in_use"], 1);
    assert_eq!(api.create().created_port(), port + 2);
    assert_eq!(api.health().body["in_use"], 3);
    drop(next);
}

fn pending(api: Api, v6: bool, extra: &str) -> TcpStream {
    let mut socket = api.socket(v6).expect("pending client");
    if !extra.is_empty() {
        // The global limit can answer before the request even arrives.
        drop(socket.write_all(Api::headers("/resolve", 90, extra).as_bytes()));
    }
    socket
}

// Slow probes keep their lease if admitted. Whichever connection is scheduled
// last must be refused, rather than a quick probe racing the slow requests for
// the last lease and accidentally causing one of the holders to be refused.
fn first_answer(mut sockets: Vec<TcpStream>) -> (Answer, Vec<TcpStream>) {
    for socket in &sockets {
        socket.set_nonblocking(true).expect("poll response");
    }
    let answered = wait(|| {
        sockets
            .iter()
            .position(|socket| socket.peek(&mut [0]).is_ok_and(|bytes| bytes > 0))
    });
    let refused = sockets.swap_remove(answered);
    for socket in sockets.iter().chain([&refused]) {
        socket.set_nonblocking(false).expect("read response");
    }
    (read_answer(refused), sockets)
}

#[test]
fn direct_pending_total_form_and_deadline() {
    let folder = Folder::new();
    let mut cfg = fixture::config(&folder, folder.available_ports(1));
    cfg.request_bytes = 512;
    cfg.request_wait = Duration::from_millis(450);
    cfg.unfinished = 4;
    cfg.unfinished_per_ip = 2;
    let service = InProcess::dual_stack(cfg);
    let api = service.api;
    api.send(false, &Api::headers("/resolve", 513, ""))
        .refusal("too_large");
    api.send(false, &Api::headers("/resolve", 450, ""))
        .refusal("too_large");

    let mut socket = api.socket(false).expect("one request connection");
    socket
        .write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .expect("health");
    let mut bytes = String::new();
    socket
        .read_to_string(&mut bytes)
        .expect("server closes connection");
    assert!(bytes.starts_with("HTTP/1.1 200") && bytes.contains("Connection: close"));

    let held = [pending(api, false, ""), pending(api, false, "")];
    api.health().refusal("busy");
    assert_eq!(
        api.send(true, "GET /health HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .status,
        200
    );
    let other = [pending(api, true, ""), pending(api, true, "")];

    let busy = api.send(
        true,
        &format!("OPTIONS /resolve HTTP/1.1\r\nHost: localhost\r\nOrigin: {ORIGIN}\r\n\r\n"),
    );
    busy.refusal("busy");
    // The global refusal arrived at time zero with all four leases held.
    service.set_seconds(1);
    assert!(!busy.head.contains("Access-Control-Allow-Origin:"));
    for socket in held.into_iter().chain(other) {
        read_answer(socket).refusal("too_slow");
    }
    assert_eq!(api.health().status, 200);
}

#[test]
fn proxy_pending_is_attributed_after_the_head_and_cors_respects_its_stage() {
    let folder = Folder::new();
    let mut cfg = fixture::config(&folder, folder.available_ports(1));
    cfg.request_wait = Duration::from_millis(450);
    cfg.unfinished = 3;
    cfg.unfinished_per_ip = 2;
    cfg.proxy_header = Some("x-forwarded-for".into());
    cfg.proxies = vec!["127.0.0.1".parse().expect("trusted peer")];
    cfg.origins = vec![ORIGIN.into()];
    let service = InProcess::start(cfg);
    let api = service.api;
    let live = api.create();
    live.created_port();
    let code = live.body["code"].as_str().expect("create");
    let allow = format!("Access-Control-Allow-Origin: {ORIGIN}");
    let from = |ip| format!("X-Forwarded-For: {ip}\r\nOrigin: {ORIGIN}\r\n");
    let first = from("192.0.2.1");
    let second = from("192.0.2.2");
    let body = json!({"rule_set": RULE, "code": code});
    let options = |origin| {
        format!(
            "OPTIONS /resolve HTTP/1.1\r\nHost: localhost\r\nAccess-Control-Request-Method: POST\r\nAccess-Control-Request-Headers: content-type\r\nOrigin: {origin}\r\n\r\n"
        )
    };
    let preflight = api.send(false, &options(ORIGIN));
    assert_eq!(preflight.status, 204);
    assert!(preflight.head.contains(&allow));
    let refused = api.send(false, &options("http://127.0.0.1:9556"));
    refused.refusal("not_understood");
    assert!(!refused.head.contains("Access-Control-Allow-Origin:"));
    let miss = api.post(
        false,
        "/resolve",
        &json!({"rule_set": RULE,"code":"NOT A CODE"}),
        &second,
    );
    miss.refusal("no_such_match");
    assert!(miss.head.contains(&allow));

    let (busy, held) = first_answer((0..3).map(|_| pending(api, false, &first)).collect());
    busy.refusal("busy");
    assert!(busy.head.contains(&allow));
    let answer = api.post(false, "/resolve", &body, &second);
    assert_eq!(answer.body["ticket"], live.body["ticket"]);
    assert!(answer.head.contains(&allow));

    // Stagger the two clients so the first pair can expire independently.
    service.set_millis(200);
    let other = pending(api, false, &second);
    // The second client's connection is queued before the third connects.
    // The service reserves its global slot at accept, before reading its head.
    let busy = api.post(false, "/resolve", &body, &from("192.0.2.3"));
    busy.refusal("busy");
    assert!(!busy.head.contains("Access-Control-Allow-Origin:"));
    let check_late = |socket| {
        let late = read_answer(socket);
        late.refusal("too_slow");
        assert!(late.head.contains(&allow));
    };
    service.set_millis(450);
    held.into_iter().for_each(check_late);

    // Global admission alone does not prove that the second head was read.
    // Fill its per-client quota too. A CORS refusal proves attribution before
    // we advance past the remaining body deadlines.
    let (busy, held) = first_answer(vec![
        other,
        pending(api, false, &second),
        pending(api, false, &second),
    ]);
    busy.refusal("busy");
    assert!(busy.head.contains(&allow));
    service.set_seconds(1);
    held.into_iter().for_each(check_late);
}

mod proxy;
