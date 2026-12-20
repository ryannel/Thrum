//! WP104.2: `thrum trace` waits on a replay's progress, never on a fixed time; two traces of one
//! game share its cook store; a store whose holder is gone is taken; and a recording made under
//! other rules is refused with both rule-set identities.
//!
//! The installed command runs against the version guard's Cargo fixture. Its build hands back the
//! CPU test host, and a thread here answers the dev link as the SDK's replay host does: a status,
//! then `trace_prepare` with a report of the tick reached every so often, then `trace_commit`.

/// The stand-in game and the tool command; the tests need the macOS test host.
#[cfg(target_os = "macos")]
mod stand_in {
    use crate::{change_and_see::use_test_host, version_match::Scratch};
    use serde_json::{Value, json};
    use std::{
        fs,
        io::{BufRead as _, BufReader, Write as _},
        net::TcpStream,
        path::Path,
        process::{Child, Command, Output, Stdio},
        thread,
        time::{Duration, Instant},
    };

    /// The silence deadline these tests give the tool.
    pub(super) const SILENCE: Duration = Duration::from_millis(400);

    /// How the stand-in game behaves once asked to prepare a trace.
    #[derive(Clone, Copy)]
    pub(super) enum Replay {
        /// Report a new tick every `every` until `length` has passed, then answer.
        Steady { length: Duration, every: Duration },
        /// Report ticks up to `last` and then fall silent without answering.
        Stalls { last: u64 },
    }

    pub(super) struct Fixture {
        pub(super) game: Scratch,
        pub(super) rules: String,
    }

    impl Fixture {
        pub(super) fn new() -> Self {
            let game = Scratch::new(env!("CARGO_PKG_VERSION"), env!("THRUM_TOOL_REVISION"));
            use_test_host(&game.0);
            fs::write(game.0.join("replay-host"), "").expect("ask the fixture for a replay host");
            let check = tool(&game.0, &["check", "--message-format=json"], None)
                .output()
                .expect("check the fixture's rules");
            assert!(check.status.success(), "{check:?}");
            // A game records the source identity of its rules: the fixture's inline `mod rules {}`.
            let rules = thrum_build_id::rules::fingerprint(
                include_bytes!("../support/portable-profile.toml"),
                &std::collections::BTreeMap::from([("lib.rs".to_owned(), String::new())]),
            )
            .source;
            let fixture = Self { game, rules };
            fixture.record("run.thrum-rec", &fixture.rules.clone());
            fixture
        }

        pub(super) fn path(&self) -> &Path {
            &self.game.0
        }

        /// A recording's header is all the tool reads of it; the stand-in game replays it.
        pub(super) fn record(&self, name: &str, rules: &str) {
            let header = json!({"format":1,"rules":rules,"initial_digest":0,"ticks":[]});
            fs::write(self.path().join(name), format!("THRUM RUN 1\n{header}\n"))
                .expect("write the recording");
        }

        pub(super) fn trace(&self, tick: u64, silence: Option<Duration>) -> Child {
            tool(
                self.path(),
                &[
                    "trace",
                    "run.thrum-rec",
                    "--tick",
                    &tick.to_string(),
                    "--message-format=json",
                ],
                silence,
            )
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start thrum trace")
        }
    }

    pub(super) fn tool(game: &Path, args: &[&str], silence: Option<Duration>) -> Command {
        let bin = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bin");
        let mut command = Command::new(env!("CARGO_BIN_EXE_thrum"));
        command
            .args(args)
            .current_dir(game)
            .env("THRUM_FIXTURE", game)
            .env("THRUM_COUNT_CARGO", "1")
            .env("PATH", &bin)
            .env("RUSTC", bin.join("rustc"));
        if let Some(silence) = silence {
            command.env("THRUM_TRACE_SILENCE_MS", silence.as_millis().to_string());
        }
        command
    }

    /// Serve `games` replay hosts one after another, as each trace launches its own.
    pub(super) fn hosts(base: &Path, games: usize, replay: Replay) -> thread::JoinHandle<()> {
        let base = base.to_owned();
        thread::spawn(move || {
            for _ in 0..games {
                serve(&base, replay);
            }
        })
    }

    pub(super) fn serve(base: &Path, replay: Replay) {
        let address = base.join("host-address");
        let start = Instant::now();
        let address = loop {
            if let Ok(value) = fs::read_to_string(&address)
                && value.ends_with('\n')
            {
                fs::remove_file(&address).expect("take the host's address");
                break value;
            }
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "the test host did not start"
            );
            thread::sleep(Duration::from_millis(5));
        };
        let stream = TcpStream::connect(address.trim()).expect("connect the test host");
        let mut game = BufReader::new(stream);
        let mut line = String::new();
        while game.read_line(&mut line).unwrap_or_default() > 0 {
            let message: Value = serde_json::from_str(&line).expect("dev request");
            line.clear();
            let id = message["id"].clone();
            let stream = game.get_mut();
            let send = |stream: &mut TcpStream, value: Value| {
                // The tool closes the link once it is done or has given up.
                let _sent = writeln!(stream, "{value}");
            };
            match message["request"].as_str().expect("request") {
                "status" => send(stream, json!({"id":id,"tick":0,"result":{"paused":true}})),
                "trace_prepare" => {
                    let asked = message["tick"].as_u64().expect("asked tick");
                    match replay {
                        Replay::Steady { length, every } => {
                            let begun = Instant::now();
                            let mut tick = 0;
                            while begun.elapsed() < length {
                                thread::sleep(every);
                                tick += 1;
                                send(
                                    stream,
                                    json!({"id":id,"tick":tick,"progress":{"tick":tick,"asked":asked}}),
                                );
                            }
                            send(
                                stream,
                                json!({"id":id,"tick":asked - 1,"result":{"tick":asked - 1}}),
                            );
                        }
                        Replay::Stalls { last } => {
                            for tick in 1..=last {
                                send(
                                    stream,
                                    json!({"id":id,"tick":tick,"progress":{"tick":tick,"asked":asked}}),
                                );
                            }
                        }
                    }
                }
                "trace_commit" => send(
                    stream,
                    json!({"id":id,"tick":7,"result":{"tick":7,"digest":"00ab"}}),
                ),
                _ => {}
            }
        }
    }

    pub(super) fn finish(mut child: Child) -> (Output, Duration) {
        let begun = Instant::now();
        while child.try_wait().expect("poll thrum trace").is_none() {
            if begun.elapsed() > Duration::from_secs(8) {
                let _killed = child.kill();
                let output = child.wait_with_output().expect("stopped thrum trace");
                panic!(
                    "thrum trace still running after 8 s\n{}\n{}",
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            thread::sleep(Duration::from_millis(20));
        }
        let output = child.wait_with_output().expect("thrum trace ends");
        (output, begun.elapsed())
    }

    pub(super) fn answer(output: &Output) -> Value {
        serde_json::from_slice(&output.stdout).unwrap_or_else(|_| {
            panic!(
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            )
        })
    }
}

#[cfg(target_os = "macos")]
use stand_in::*;
#[cfg(target_os = "macos")]
use std::{
    fs,
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};
#[cfg(target_os = "macos")]
#[test]
fn a_replay_four_times_the_silence_long_succeeds_while_it_commits() {
    let fixture = Fixture::new();
    let host = hosts(
        fixture.path(),
        1,
        Replay::Steady {
            length: SILENCE * 4,
            every: SILENCE / 8,
        },
    );
    let begun = Instant::now();
    let (output, _) = finish(fixture.trace(7, Some(SILENCE)));
    let took = begun.elapsed();
    host.join().expect("the host served the trace");
    assert!(output.status.success(), "{}", answer(&output));
    assert_eq!(answer(&output)["tick"], 7);
    assert!(took >= SILENCE * 4, "the replay ran {took:?}");
}

#[cfg(target_os = "macos")]
#[test]
fn a_replay_that_stops_committing_fails_with_the_tick_reached_and_asked() {
    let fixture = Fixture::new();
    let host = hosts(fixture.path(), 1, Replay::Stalls { last: 41 });
    let (output, _) = finish(fixture.trace(500, Some(SILENCE)));
    host.join().expect("the host served the trace");
    assert!(!output.status.success());
    let refusal = answer(&output);
    let message = refusal["error"].as_str().expect("message");
    assert!(message.contains("reached tick 41"), "{message}");
    assert!(message.contains("tick 500 asked for"), "{message}");
    assert!(message.contains("committed no tick"), "{message}");
}

#[cfg(target_os = "macos")]
#[test]
fn two_traces_started_together_both_succeed_and_the_second_says_it_waited() {
    let fixture = Fixture::new();
    let host = hosts(
        fixture.path(),
        2,
        Replay::Steady {
            length: Duration::from_millis(600),
            every: Duration::from_millis(50),
        },
    );
    let first = fixture.trace(7, None);
    let second = fixture.trace(7, None);
    let (first, _) = finish(first);
    let (second, _) = finish(second);
    host.join().expect("the host served both traces");
    let mut waits = Vec::new();
    for output in [&first, &second] {
        assert!(output.status.success(), "{}", answer(output));
        assert_eq!(answer(output)["tick"], 7);
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        waits.push(
            stderr
                .lines()
                .filter(|line| line.contains("waiting for the cook store"))
                .map(str::to_owned)
                .collect::<Vec<_>>(),
        );
    }
    waits.sort_by_key(Vec::len);
    assert!(waits[0].is_empty(), "{waits:?}");
    assert_eq!(waits[1].len(), 1, "{waits:?}");
    assert!(waits[1][0].contains("which process"), "{waits:?}");
}

#[cfg(target_os = "macos")]
#[test]
fn a_store_whose_holder_is_gone_is_taken_without_waiting() {
    let fixture = Fixture::new();
    // A process that has ended, named as the store's holder.
    let mut gone = Command::new("/usr/bin/true")
        .spawn()
        .expect("a short process");
    let pid = gone.id();
    gone.wait().expect("the process ended");
    let store: PathBuf = fixture.path().join("target/sdk/game/mcp-trace/store");
    fs::create_dir_all(&store).expect("store folder");
    fs::write(store.join("OWNER"), pid.to_string()).expect("name the gone holder");
    fs::write(store.join("LOCK"), "").expect("a lock file no process holds");
    let host = hosts(
        fixture.path(),
        1,
        Replay::Steady {
            length: Duration::ZERO,
            every: Duration::ZERO,
        },
    );
    let (output, _) = finish(fixture.trace(7, None));
    host.join().expect("the host served the trace");
    assert!(output.status.success(), "{}", answer(&output));
    assert!(
        !String::from_utf8_lossy(&output.stderr).contains("waiting for the cook store"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    // The trace took the store and named itself its holder.
    let holder = fs::read_to_string(store.join("OWNER")).expect("new holder");
    assert_ne!(holder, pid.to_string());
}

#[cfg(target_os = "macos")]
#[test]
fn a_recording_under_other_rules_is_refused_with_both_identities() {
    let fixture = Fixture::new();
    fixture.record("run.thrum-rec", "an-earlier-rule-set");
    let (output, _) = finish(fixture.trace(7, None));
    assert!(!output.status.success());
    let refusal = answer(&output);
    assert_eq!(refusal["error_code"], "T0902", "{refusal}");
    let message = refusal["error"].as_str().expect("message");
    for part in [
        "an-earlier-rule-set",
        fixture.rules.as_str(),
        "Record the run again",
        "play_recording in a test",
    ] {
        assert!(message.contains(part), "{part}: {message}");
    }
}
