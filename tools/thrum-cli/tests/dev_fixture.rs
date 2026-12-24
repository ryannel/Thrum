use std::{
    io::{BufRead as _, BufReader, Write as _},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

use serde_json::Value;
use thrum_cli::dev_link::{Client, Listener};

pub(super) struct Game {
    child: Child,
    commands: ChildStdin,
    oracle: BufReader<ChildStdout>,
    pub(super) wire: Option<Client>,
    next_id: u64,
    pub(super) events: Vec<Value>,
}

impl Game {
    pub(super) fn start(dev: bool, path: Option<&Path>) -> Self {
        Self::with_sdk_features(dev, false, path)
    }

    pub(super) fn with_sdk_features(dev: bool, defaults: bool, path: Option<&Path>) -> Self {
        let listener = Listener::bind().expect("tool bind on loopback");
        let binary = build(dev, defaults);
        let mut command = Command::new(binary);
        if let Some(path) = path {
            command.arg(path);
        }
        listener
            .attach(&mut command)
            .expect("give the game this listener's address");
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("drive the game");
        let commands = child.stdin.take().expect("fixture control input");
        let mut oracle = BufReader::new(child.stdout.take().expect("fixture control output"));
        let mut line = String::new();
        oracle.read_line(&mut line).expect("fixture ready");
        let ready: Value = serde_json::from_str(&line).expect("fixture readiness record");
        assert_eq!(ready["attached"], dev);
        let wire = if dev {
            Some(listener.accept().expect("accept the attached dev game"))
        } else {
            let unexpected = listener
                .try_accept()
                .expect("check the listener after startup");
            assert!(unexpected.is_none(), "a game without dev must not connect");
            None
        };
        Self {
            child,
            commands,
            oracle,
            wire,
            next_id: 0,
            events: Vec::new(),
        }
    }

    pub(super) fn oracle(&mut self, command: &str) -> Value {
        writeln!(&mut self.commands, "{command}").expect("ask the fixture oracle");
        let mut line = String::new();
        self.oracle
            .read_line(&mut line)
            .expect("fixture oracle reply");
        serde_json::from_str(&line).expect("fixture report")
    }

    pub(super) fn request(&mut self, request: Value) -> Value {
        let reply = self.exchange(request);
        assert!(reply.get("error").is_none(), "{reply}");
        reply
    }

    pub(super) fn exchange(&mut self, mut request: Value) -> Value {
        self.next_id += 1;
        request["id"] = self.next_id.into();
        let wire = self.wire.as_mut().expect("dev connection");
        wire.send(&request).expect("write the request");
        loop {
            let frame = wire
                .receive()
                .expect("read a wire reply")
                .expect("game still running");
            if frame.get("event").is_none() {
                assert_eq!(frame["id"], self.next_id, "{frame}");
                return frame;
            }
            self.events.push(frame);
        }
    }

    pub(super) fn drain_events(&mut self) -> Vec<Value> {
        self.request(serde_json::json!({"request": "status"}));
        std::mem::take(&mut self.events)
    }

    pub(super) fn settings_path(&self) -> PathBuf {
        root()
            .join("tmp")
            .join("wp28-fixture-settings")
            .join(format!("{}-{}.json", std::process::id(), self.child.id()))
    }
}

impl Drop for Game {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("checkout")
}

/// The windowless program that plays the playtest fixture's trials.
pub(super) fn playtest() -> PathBuf {
    built("dev", "sdk-fixture-playtest")
}

fn build(dev: bool, defaults: bool) -> PathBuf {
    let mode = if dev {
        "dev"
    } else if defaults {
        "default"
    } else {
        "plain"
    };
    let binary = if dev {
        "sdk-fixture-dev-link-enabled"
    } else {
        "sdk-fixture-dev-link"
    };
    built(mode, binary)
}

/// A fixture as the setup script built it, or built now when a case runs on its own.
fn built(mode: &str, binary: &str) -> PathBuf {
    let executable = format!("{binary}{}", std::env::consts::EXE_SUFFIX);
    if let Some(directory) = std::env::var_os("THRUM_SDK_DEV_FIXTURES") {
        return PathBuf::from(directory)
            .join(mode)
            .join("debug")
            .join(executable);
    }
    let root = root();
    let directory = root.join("target/wp28-fixture").join(mode);
    let build = std::env::var_os("CARGO_BUILD_BUILD_DIR")
        .map_or_else(|| root.join("target"), PathBuf::from);
    let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cargo
        .current_dir(root)
        .env("CARGO_BUILD_BUILD_DIR", build)
        .args([
            "build",
            "--locked",
            "--offline",
            "--profile",
            "test",
            "-p",
            env!("THRUM_SDK_PACKAGE"),
            "--bin",
            binary,
        ])
        .arg("--target-dir")
        .arg(&directory);
    if mode != "default" {
        cargo.arg("--no-default-features");
    }
    if mode == "dev" {
        cargo.args(["--features", "dev"]);
    }
    let output = cargo.output().expect("build the feature-isolated fixture");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    directory.join("debug").join(executable)
}
