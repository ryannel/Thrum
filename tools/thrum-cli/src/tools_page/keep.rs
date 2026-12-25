//! Keep what the person just played. The key in the game and the button on the page ask for the same
//! thing, and each is answered on a thread of its own, since the game goes on being played.

use std::{
    io::{self, Write as _},
    net::TcpStream,
    path::{Path, PathBuf},
    thread,
};

use serde_json::Value;

use super::{Browser, reply};
use crate::fs::Run as _;
use crate::{
    ProcessEnvironment, Result,
    mcp::moment::{self, Moment},
    refusal,
};

/// The game that is played, and where its tools answer.
pub(super) struct Keeper {
    game: PathBuf,
    address: String,
    browser: Browser,
}

impl Keeper {
    pub(super) fn new(game: &Path, address: &str, browser: &Browser) -> Self {
        Self {
            game: game.to_owned(),
            address: address.to_owned(),
            browser: browser.clone(),
        }
    }

    /// The person pressed the key in the game. Its marker goes on their clipboard, ready to paste.
    pub(super) fn by_key(&self) {
        let keeper = Self::new(&self.game, &self.address, &self.browser);
        let work = move || {
            let person = !keeper.browser.unattended;
            let told = match keeper.keep(moment::SECONDS, person) {
                Ok(kept) => format!(
                    "{}. Paste this to your agent{}:\n{}",
                    kept["says"].as_str().unwrap_or_default(),
                    if kept["on_clipboard"] == true {
                        ", or paste what is on your clipboard"
                    } else {
                        ""
                    },
                    kept["marker"].as_str().unwrap_or_default(),
                ),
                Err(why) => format!("nothing was kept: {why}"),
            };
            let _told = writeln!(io::stderr().lock(), "{told}");
        };
        drop(
            thread::Builder::new()
                .name("keep a moment".into())
                .spawn(work),
        );
    }

    /// The person pressed the button on the page, which waits for the marker on `socket`.
    pub(super) fn for_the_page(&self, mut socket: TcpStream, asked: &Value) {
        let keeper = Self::new(&self.game, &self.address, &self.browser);
        let seconds = asked["seconds"].as_u64().unwrap_or(moment::SECONDS);
        let work = move || {
            let answer = keeper
                .keep(seconds, false)
                .unwrap_or_else(|why| refusal::document(why.as_ref()));
            let body = answer.to_string();
            let _sent = reply(&mut socket, "200 OK", "application/json", &body);
        };
        drop(
            thread::Builder::new()
                .name("keep a moment".into())
                .spawn(work),
        );
    }

    fn keep(&self, seconds: u64, copy: bool) -> Result<Value> {
        let environment = ProcessEnvironment::from_vars(self.browser.vars.iter().cloned());
        let moment = Moment {
            seconds,
            label: None,
            pinned: false,
        };
        let copies = |marker: &str| copy && clip(marker);
        moment::keep_from(
            &self.game,
            &environment,
            Some(&self.address),
            &moment,
            copies,
        )
    }
}

/// Put a line on the clipboard. False where there is no way to.
fn clip(line: &str) -> bool {
    if !cfg!(target_os = "macos") {
        return false;
    }
    let mut clip = std::process::Command::new("/usr/bin/pbcopy");
    let Ok(mut clip) = clip.stdin(std::process::Stdio::piped()).start() else {
        return false;
    };
    let wrote = clip
        .stdin
        .take()
        .is_some_and(|mut to| to.write_all(line.as_bytes()).is_ok());
    clip.wait().is_ok_and(|ended| ended.success()) && wrote
}

/// Whether a message of the game asks for this.
pub(super) fn asks(message: &Value) -> bool {
    message["event"] == "keep_moment"
}
