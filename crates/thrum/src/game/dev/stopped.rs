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
        let busy = thrum_link::pulse::Busy {
            turn: 0,
            name: fault.at.name.to_owned(),
            tick: fault.at.tick,
            kind: fault.at.into(),
        };
        let mut place = busy.fault();
        if let Some(line) = &fault.line {
            place["at"] = line.clone().into();
        }
        if !fault.hands.is_empty() {
            place["entities"] = json!(fault.hands);
        }
        told.insert("fault".to_owned(), place);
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
    pub(crate) fn before(why: Value) -> Self {
        let told = match why {
            Value::Object(told) => told,
            _ => Map::new(),
        };
        Self {
            told,
            waits: true,
            said: true,
        }
    }

    pub(crate) fn by(error: &Error) -> Self {
        Self {
            told: told(error),
            waits: true,
            said: false,
        }
    }
}

impl TestGame {
    /// Whether the game waits at a failure of its own code.
    pub(in crate::game) fn is_stopped(&self) -> bool {
        self.stopped().is_some()
    }

    /// The failure that the game waits at. One that was tried again and has not come back is over.
    pub(super) fn stopped(&self) -> Option<&Stopped> {
        let stopped = self.screen.stopped.as_deref();
        stopped.filter(|stopped| stopped.waits)
    }

    /// Stay at the last tick that worked, because of this error.
    pub(in crate::game) fn stop_at(&mut self, error: &Error) {
        self.screen.stopped = Some(Box::new(Stopped::by(error)));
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
            if let Some(left_out) = &mut self.screen.left_out {
                left_out.clear();
            }
        }
    }

    /// Do what a tool asks of the game's time, which tries again what failed.
    pub(super) fn again<T>(&mut self, act: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.try_again();
        act(self).inspect_err(|error| {
            if error.fault().is_some() {
                self.screen.stopped = Some(Box::new(Stopped::by(error)));
            }
        })
    }

    /// A tick of the game's rules worked, so what failed before is over. A tool may have stepped it.
    pub(in crate::game) fn worked(&mut self) {
        self.screen.stopped = None;
    }
}

#[cfg(test)]
mod tests {
    use crate::{Error, Game, Res, Resource, Result, Scene, Tick, seconds};

    #[test]
    fn a_failure_that_is_over_is_told_no_more_although_a_tool_stepped_past_it() -> Result {
        #[expect(
            clippy::needless_pass_by_value,
            reason = "a rule takes its parameters by value"
        )]
        fn sink(tick: Tick, left: Res<'_, Left>) -> Result {
            if tick.in_scene() > seconds(0.05) && left.0 > 0 {
                return Err(Error::invalid("hero", "sank"));
            }
            Ok(())
        }
        #[derive(Resource)]
        struct Left(u32);
        let mut game = Game::new("Marsh")
            .scene(|scene: &mut Scene| {
                scene.resource(Left(1));
                scene.rules(sink);
            })
            .test()?;
        game.dev_pause()?;
        assert!(game.again(|game| game.dev_step(9)).is_err());
        let told = game.dev_status_value();
        assert_eq!(told["stopped"]["fault"]["tick"], 5, "{told}");
        // It is tried again, and fails again.
        assert!(game.again(|game| game.dev_step(1)).is_err());
        assert!(game.is_stopped());
        game.set_resource(Left(0))?;
        game.again(|game| game.dev_step(1))?;
        assert!(game.dev_status_value().get("stopped").is_none());
        assert!(game.authority.state.paused());
        Ok(())
    }
}
