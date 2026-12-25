//! A game whose own code failed. A session goes on: the game stays at the last tick that worked, says
//! what went wrong, and tries again when its maker does.

use serde_json::{Map, Value, json};

use super::super::TestGame;
use crate::{Error, Result};

/// What went wrong, for whoever asks.
#[derive(Debug)]
pub(crate) struct Stopped {
    /// The fields of [`told`].
    pub(crate) told: Map<String, Value>,
    /// Whether the game waits. A tool that steps it, resumes it or takes it back tries again.
    waits: bool,
    /// Whether the maker has been told.
    said: bool,
}

/// An error in the words and the fields that every answer about it has.
pub(crate) fn told(error: &Error) -> Map<String, Value> {
    let mut told = Map::new();
    told.insert("error".to_owned(), error.to_string().into());
    told.insert("error_code".to_owned(), error.code().into());
    if let Some(fault) = error.fault() {
        let kind = if fault.at.draws {
            "frame_function"
        } else {
            "rule"
        };
        let mut place = Map::new();
        place.insert(kind.to_owned(), fault.at.name.into());
        place.insert("tick".to_owned(), fault.at.tick.into());
        if let Some(line) = &fault.line {
            place.insert("at".to_owned(), line.clone().into());
        }
        if !fault.hands.is_empty() {
            place.insert("entities".to_owned(), json!(fault.hands));
        }
        told.insert("fault".to_owned(), place.into());
    }
    told
}

/// The answer to a request that failed.
pub(crate) fn refusal(id: u64, tick: u64, error: &Error) -> Value {
    let mut answer = told(error);
    answer.insert("id".to_owned(), id.into());
    answer.insert("tick".to_owned(), tick.into());
    Value::Object(answer)
}

impl Stopped {
    /// What stopped the program before this one, which its tool has told already.
    #[cfg(all(feature = "play", target_os = "macos"))]
    pub(crate) fn before(why: Value) -> Box<Self> {
        let told = match why {
            Value::Object(told) => told,
            _ => Map::new(),
        };
        Box::new(Self {
            told,
            waits: true,
            said: true,
        })
    }

    pub(crate) fn by(error: &Error) -> Box<Self> {
        Box::new(Self {
            told: told(error),
            waits: true,
            said: false,
        })
    }
}

impl TestGame {
    /// Whether the game waits at a failure of its own code.
    pub(in crate::game) fn is_stopped(&self) -> bool {
        let stopped = self.screen.stopped.as_ref();
        stopped.is_some_and(|stopped| stopped.waits)
    }

    /// Stay at the last tick that worked, because of this error.
    pub(in crate::game) fn stop_at(&mut self, error: &Error) {
        self.screen.stopped = Some(Stopped::by(error));
        self.say_stopped();
    }

    /// Tell the maker and every tool, once.
    pub(in crate::game) fn say_stopped(&mut self) {
        let tick = self.runtime.tick();
        let Some(stopped) = self.screen.stopped.as_mut().filter(|now| !now.said) else {
            return;
        };
        stopped.said = true;
        let message = stopped.told["error"].as_str().unwrap_or_default();
        crate::notice::say(&format!(
            "{message}\nThe game waits after tick {tick}. Save a correction, and it goes on from there."
        ));
        let event = json!({"event": "fault", "tick": tick, "result": stopped.told});
        if let Some(link) = &mut self.dev_link {
            link.send(&event);
        }
    }

    /// Run again what failed, as a tool that steps the game or a changed file asks.
    pub(in crate::game) fn try_again(&mut self) {
        if let Some(stopped) = &mut self.screen.stopped {
            stopped.waits = false;
            for function in self.frames.iter_mut().flatten() {
                function.failed = false;
            }
        }
    }

    /// Do what a tool asks of the game's time, which tries again what failed.
    pub(super) fn again<T>(&mut self, act: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.try_again();
        act(self).inspect_err(|error| {
            if error.fault().is_some() {
                self.screen.stopped = Some(Stopped::by(error));
            }
        })
    }

    /// A tick of the game's rules worked, so what failed before is over.
    pub(in crate::game) fn worked(&mut self) {
        if self.screen.stopped.is_some() && !self.authority.state.paused() {
            self.screen.stopped = None;
        }
    }
}
