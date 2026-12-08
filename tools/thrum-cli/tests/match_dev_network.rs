use std::{
    collections::VecDeque,
    io::{BufRead as _, BufReader, Read as _, Write as _},
    net::{Ipv4Addr, TcpListener},
    path::Path,
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use serde_json::{Value, json};

use crate::match_rehearsal::rehearsal;

#[test]
fn real_loopback_conditioner_raises_rtt_and_preserves_digests() {
    rehearsal(
        "game::multiplayer::tests::dev_network::real_loopback_conditioner_raises_rtt_preserves_digests_and_reports_metrics",
        "loopback_conditioner_verified",
    );
}

#[test]
fn conditioner_feature_is_absent_when_dev_is_off() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root");
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let without_dev = Command::new(&cargo)
        .args([
            "tree",
            "--locked",
            "--offline",
            "-p",
            "thrum-engine",
            "--no-default-features",
            "--features",
            "multiplayer",
            "-f",
            "{p} [{f}]",
        ])
        .current_dir(root)
        .output()
        .expect("cargo tree without dev");
    assert!(
        without_dev.status.success(),
        "{}",
        String::from_utf8_lossy(&without_dev.stderr)
    );
    let tree_off = String::from_utf8_lossy(&without_dev.stdout);
    let transport_off: Vec<&str> = tree_off
        .lines()
        .filter(|line| line.contains("thrum-transport "))
        .collect();
    assert!(
        !transport_off.is_empty(),
        "expected thrum-transport in tree:\n{tree_off}"
    );
    assert!(
        transport_off
            .iter()
            .all(|line| !line.contains("conditioner")),
        "conditioner must be absent when dev is off:\n{transport_off:?}"
    );

    let with_dev = Command::new(&cargo)
        .args([
            "tree",
            "--locked",
            "--offline",
            "-p",
            "thrum-engine",
            "--no-default-features",
            "--features",
            "multiplayer,dev",
            "-f",
            "{p} [{f}]",
        ])
        .current_dir(root)
        .output()
        .expect("cargo tree with dev");
    assert!(
        with_dev.status.success(),
        "{}",
        String::from_utf8_lossy(&with_dev.stderr)
    );
    let tree_on = String::from_utf8_lossy(&with_dev.stdout);
    let transport_on: Vec<&str> = tree_on
        .lines()
        .filter(|line| line.contains("thrum-transport "))
        .collect();
    assert!(
        transport_on.iter().any(|line| line.contains("conditioner")),
        "conditioner must be enabled when dev+multiplayer are on:\n{transport_on:?}"
    );
}

#[cfg(target_os = "macos")]
#[expect(clippy::too_many_lines, reason = "end-to-end MCP network tool test")]
#[test]
fn mcp_network_tool_sets_and_reads_conditions_and_figures() {
    // 1. Locate the prebuilt dev+multiplayer SDK fixture executable.
    let fixture_exe = std::env::var_os("THRUM_SDK_MATCH_DEV_FIXTURE").unwrap_or_else(|| {
        let output = Command::new("python3")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/build_sdk_match_dev_fixture.py"))
            .output()
            .expect("build SDK match dev fixture");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout)
            .expect("utf8 path")
            .trim()
            .into()
    });

    // 2. Start a minimal loopback bridge: game dev link <-> HTTP /poll for `thrum mcp`.
    let dev_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let dev_addr = dev_listener.local_addr().unwrap();
    let http_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let http_addr = http_listener.local_addr().unwrap();
    http_listener.set_nonblocking(true).unwrap();

    let stop = Arc::new(AtomicBool::new(false));
    let to_game = Arc::new(Mutex::new(VecDeque::<String>::new()));
    let from_game = Arc::new(Mutex::new(VecDeque::<Value>::new()));

    let stop_game = Arc::clone(&stop);
    let to_game_worker = Arc::clone(&to_game);
    let from_game_worker = Arc::clone(&from_game);
    let game_thread = thread::spawn(move || {
        dev_listener.set_nonblocking(true).unwrap();
        let stream = loop {
            if stop_game.load(Ordering::Relaxed) {
                return;
            }
            match dev_listener.accept() {
                Ok((stream, _)) => break stream,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(5));
                }
                Err(_) => return,
            }
        };
        stream.set_nodelay(true).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_millis(10)))
            .unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut writer = stream;
        let mut line = String::new();
        while !stop_game.load(Ordering::Relaxed) {
            let pending: Vec<String> = to_game_worker.lock().unwrap().drain(..).collect();
            for msg in pending {
                if writeln!(writer, "{msg}").is_err() {
                    return;
                }
            }
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => return,
                Ok(_) => {
                    if let Ok(val) = serde_json::from_str::<Value>(&line) {
                        from_game_worker.lock().unwrap().push_back(val);
                    }
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(_) => return,
            }
        }
    });

    let stop_http = Arc::clone(&stop);
    let to_game_http = Arc::clone(&to_game);
    let from_game_http = Arc::clone(&from_game);
    let http_thread = thread::spawn(move || {
        while !stop_http.load(Ordering::Relaxed) {
            let Ok((mut socket, _)) = http_listener.accept() else {
                thread::sleep(Duration::from_millis(5));
                continue;
            };
            drop(socket.set_nonblocking(false));
            drop(socket.set_read_timeout(Some(Duration::from_secs(1))));
            let mut reader = BufReader::new(&mut socket);
            let mut header = String::new();
            let mut length = 0usize;
            while reader.read_line(&mut header).is_ok_and(|n| n > 0) {
                if header == "\r\n" {
                    break;
                }
                if let Some((k, v)) = header.split_once(':')
                    && k.eq_ignore_ascii_case("content-length")
                {
                    length = v.trim().parse().unwrap_or(0);
                }
                header.clear();
            }
            let mut body = vec![0u8; length];
            if reader.read_exact(&mut body).is_err() {
                continue;
            }
            if let Ok(poll) = serde_json::from_slice::<Value>(&body)
                && let Some(reqs) = poll["requests"].as_array()
            {
                let mut out = to_game_http.lock().unwrap();
                for req in reqs {
                    out.push_back(req.to_string());
                }
            }
            let events: Vec<Value> = from_game_http.lock().unwrap().drain(..).collect();
            let reply_body = json!({"ready": true, "events": events}).to_string();
            drop(write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply_body}",
                reply_body.len()
            ));
        }
    });

    // 3. Spawn the real loopback match fixture connected to our bridge.
    let fixture = Command::new(fixture_exe)
        .args([
            "--exact",
            "game::multiplayer::tests::dev_network::real_loopback_match_for_mcp_network_tool",
            "--nocapture",
        ])
        .env("THRUM_WP31_DEV_ADDR", dev_addr.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn loopback match fixture");

    // 4. Spawn `thrum mcp` and exercise `tools/list`, `start(attach)`, and `network(get/set)`.
    let mut mcp = Command::new(env!("CARGO_BIN_EXE_thrum"))
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn thrum mcp");
    let mut mcp_in = mcp.stdin.take().unwrap();
    let mut mcp_out = BufReader::new(mcp.stdout.take().unwrap());

    let mut rpc = |id: u64, method: &str, params: Value| -> Value {
        let req = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        writeln!(mcp_in, "{req}").unwrap();
        mcp_in.flush().unwrap();
        let mut line = String::new();
        assert_ne!(mcp_out.read_line(&mut line).unwrap(), 0, "thrum mcp closed");
        serde_json::from_str(&line).unwrap()
    };

    let init = rpc(1, "initialize", json!({"protocolVersion": "2025-11-25"}));
    assert!(init["error"].is_null(), "{init}");

    let tools = rpc(2, "tools/list", json!({}));
    let tool_names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(
        tool_names.contains(&"network"),
        "expected network tool in MCP tools/list: {tool_names:?}"
    );

    let attached = rpc(
        3,
        "tools/call",
        json!({
            "name": "start",
            "arguments": {"target": "attach", "tools_url": format!("http://{http_addr}")}
        }),
    );
    assert_eq!(attached["result"]["isError"], false, "{attached}");

    // Wait briefly for loopback handshake to settle, then read baseline.
    thread::sleep(Duration::from_millis(350));
    let before = rpc(
        4,
        "tools/call",
        json!({"name": "network", "arguments": {"operation": "get"}}),
    );
    assert_eq!(before["result"]["isError"], false, "{before}");
    let baseline_rtt = before["result"]["structuredContent"]["result"]["metrics"]["rtt_ms"]
        .as_f64()
        .unwrap();

    // Set delay=60ms, jitter=10ms, loss=2% via MCP network tool.
    let applied = rpc(
        5,
        "tools/call",
        json!({
            "name": "network",
            "arguments": {"operation": "set", "delay_ms": 60, "jitter_ms": 10, "loss_ppm": 20_000}
        }),
    );
    assert_eq!(applied["result"]["isError"], false, "{applied}");

    thread::sleep(Duration::from_millis(650));
    let after = rpc(
        6,
        "tools/call",
        json!({"name": "network", "arguments": {"operation": "get"}}),
    );
    assert_eq!(after["result"]["isError"], false, "{after}");
    let content = &after["result"]["structuredContent"]["result"];
    assert_eq!(content["conditions"]["delay_ms"], 60, "{after}");
    assert_eq!(content["conditions"]["jitter_ms"], 10, "{after}");
    assert_eq!(content["conditions"]["loss_ppm"], 20_000, "{after}");
    let rtt_after = content["metrics"]["rtt_ms"].as_f64().unwrap();
    let delta = rtt_after - baseline_rtt;
    assert!(
        (80.0..=190.0).contains(&delta),
        "expected MCP network RTT to rise by ~120ms (before={baseline_rtt:.1}, after={rtt_after:.1}, delta={delta:.1}): {after}"
    );
    assert!(
        content["metrics"]["loss_rate"].as_f64().is_some(),
        "{after}"
    );
    assert!(
        content["metrics"]["ticks_ahead"].as_u64().is_some(),
        "{after}"
    );
    assert!(
        content["metrics"]["corrections"].as_u64().is_some(),
        "{after}"
    );

    drop(rpc(
        7,
        "tools/call",
        json!({"name": "stop", "arguments": {}}),
    ));
    drop(mcp_in);
    let mcp_status = mcp.wait().unwrap();
    assert!(mcp_status.success(), "thrum mcp exited with {mcp_status}");

    stop.store(true, Ordering::Relaxed);
    drop(game_thread.join());
    drop(http_thread.join());

    let fixture_out = fixture.wait_with_output().unwrap();
    assert!(
        fixture_out.status.success(),
        "loopback match fixture failed:\n{}\n{}",
        String::from_utf8_lossy(&fixture_out.stdout),
        String::from_utf8_lossy(&fixture_out.stderr)
    );
}
