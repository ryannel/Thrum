use std::{
    io::{BufRead as _, BufReader, Write as _},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

use serde_json::Value;
use thrum_cli::dev_link::{Client, Listener};

use super::sdk_programs::sdk_program;

pub(super) struct Game {
    child: Child,
    commands: ChildStdin,
    oracle: BufReader<ChildStdout>,
    pub(super) wire: Option<Client>,
    next_id: u64,
    pub(super) events: Vec<Value>,
}

impl Game {
    /// Start the game with the dev link compiled in, or as it is sent to players.
    pub(super) fn start(dev: bool, path: Option<&Path>) -> Self {
        let listener = Listener::bind().expect("tool bind on loopback");
        let binary = sdk_program(if dev {
            "THRUM_SDK_DEV"
        } else {
            "THRUM_SDK_PLAIN"
        });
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
    sdk_program("THRUM_SDK_PLAYTEST")
}

/// The windowless program that searches the cellar for what is wrong with it.
pub(super) fn explore() -> PathBuf {
    sdk_program("THRUM_SDK_EXPLORE")
}
