//! What the game's own code is at, and what to say when it fails there.
//!
//! A rule and a frame function run inside [`run`], which knows their name and their tick. Whatever goes
//! wrong in one becomes an [`Error`] that names both, the line of the game that failed and the entity in
//! hand, so that every place that shows an error says the same.
//!
//! Only a game built with `dev` keeps the line and the entity.

use std::{any::Any, fmt};

use crate::{Error, error::Diagnostic, made::Made};
#[cfg(feature = "dev")]
pub(crate) use dev::{Hand, hand, lend, missing, refused};

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
pub(crate) use dev::{beat, tell_hangs};

#[cfg(feature = "dev")]
mod dev;
#[cfg(feature = "dev")]
pub(crate) mod said;
#[cfg(all(test, feature = "dev"))]
mod tests;

/// What kind of the game's own code runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Rule,
    /// It draws a picture and makes no tick.
    Frame,
    /// The function `game` itself.
    #[cfg(feature = "dev")]
    Game,
}

/// The game's own code that runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct At {
    pub(crate) name: &'static str,
    /// The tick a rule makes, or the last one before a picture.
    pub(crate) tick: u64,
    pub(crate) kind: Kind,
}

impl At {
    pub(crate) const fn rule(name: &'static str, tick: u64) -> Self {
        let kind = Kind::Rule;
        Self { name, tick, kind }
    }

    pub(crate) const fn picture(name: &'static str, tick: u64) -> Self {
        let kind = Kind::Frame;
        Self { name, tick, kind }
    }
}

impl fmt::Display for At {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { name, tick, .. } = self;
        match self.kind {
            Kind::Rule => write!(output, "rule {name} at tick {tick}"),
            Kind::Frame => write!(output, "frame function {name} after tick {tick}"),
            #[cfg(feature = "dev")]
            Kind::Game => write!(output, "the game's own `{name}`"),
        }
    }
}

/// A line of the game's source, as a message writes it.
#[derive(Debug)]
pub(crate) struct Written(String);

/// Where a rule or a frame function failed.
#[derive(Debug)]
pub(crate) struct Fault {
    pub(crate) at: At,
    /// The game's own file, line and column.
    pub(crate) line: Option<String>,
    /// The entities it was at, as the tools write them. The one it took last is first.
    pub(crate) hands: Vec<String>,
}

impl fmt::Display for Fault {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.at.fmt(output)?;
        if let Some(line) = &self.line {
            write!(output, ", {line}")?;
        }
        match &*self.hands {
            [] => Ok(()),
            [one] => write!(output, ", with entity {one} in hand"),
            [several @ .., last] => {
                let several = several.join(", ");
                write!(output, ", with entities {several} and {last} in hand")
            }
        }
    }
}

/// Run a rule or a frame function. A panic in it becomes the error that says where.
pub(crate) fn run<O>(at: At, function: impl FnOnce() -> O) -> Result<O, Error> {
    #[cfg(feature = "dev")]
    let _scope = dev::Scope::enter(at);
    caught(function).map_err(|error| error.failed(at))
}

/// Make the game with its own function `game`, which can fail and hang as a rule does.
///
/// ```
/// use thrum::{Game, Scene};
/// let game = || Game::new("Sketch").scene(|_: &mut Scene| {});
/// assert!(thrum::__derive::made(game).is_ok());
/// ```
#[cfg(feature = "dev")]
#[doc(hidden)]
pub fn made(game: impl FnOnce() -> crate::Game) -> Result<crate::Game, Error> {
    let at = At {
        name: thrum_link::pulse::GAME,
        tick: 0,
        kind: Kind::Game,
    };
    run(at, game)
}

/// Run rules again that ran before, so that nobody hears twice what they say.
pub(crate) fn quietly<O>(run: impl FnOnce() -> O) -> O {
    #[cfg(feature = "dev")]
    return said::quietly(run);
    #[cfg(not(feature = "dev"))]
    run()
}

/// Call the game's own code, and turn a panic in it into an error.
pub(crate) fn caught<O>(function: impl FnOnce() -> O) -> Result<O, Error> {
    #[cfg(all(feature = "dev", feature = "play", target_arch = "wasm32"))]
    let ran = dev::page::guard(function);
    #[cfg(not(all(feature = "dev", feature = "play", target_arch = "wasm32")))]
    let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(function));
    ran.map_err(|payload| panicked(payload.as_ref()))
}

fn words(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("something that is no text")
}

fn panicked(payload: &(dyn Any + Send)) -> Error {
    let words = words(payload);
    #[cfg(feature = "dev")]
    let line = dev::line_of(words);
    #[cfg(not(feature = "dev"))]
    let line = None;
    #[cfg_attr(
        not(feature = "dev"),
        expect(unused_mut, reason = "only dev knows what it looked for")
    )]
    let mut cause = format!("panicked: {words}");
    #[cfg(all(feature = "dev", feature = "play", target_arch = "wasm32"))]
    if words == HUNG {
        return Error::refused(thrum_link::pulse::HANGS, "", words, thrum_link::pulse::LOOP);
    } else if words == STACK {
        return Error::refused("T0307", "", words, thrum_link::pulse::DEEP);
    }
    #[cfg(feature = "dev")]
    if words.contains(NOTHING)
        && let Some(entity) = line.as_deref().and_then(dev::missed)
    {
        cause.push_str(
            &format_args!(" (the query it asked last does not hold entity {entity})").to_string(),
        );
    }
    let mut error = Error::refused("T0307", "", cause, remedy(words));
    if let Error::Refused(diagnostic) = &mut error {
        *diagnostic.made = Made::default();
        diagnostic.line = line.map(|line| Box::new(Written(line)));
    }
    error
}

/// What ended a rule that no panic did, which only a page finds out by itself.
#[cfg(all(feature = "dev", feature = "play", target_arch = "wasm32"))]
const HUNG: &str = "it did not come back for 5 s, so it was stopped";
#[cfg(all(feature = "dev", feature = "play", target_arch = "wasm32"))]
const STACK: &str = "it overflowed its stack";

/// What the standard library says of an `unwrap` or an `expect` of nothing.
const NOTHING: &str = "on a `None` value";

/// The way on from a panic, by what the standard library says of it.
fn remedy(words: &str) -> &'static str {
    let has = |part: &str| words.contains(part);
    if has("index out of bounds") || has("out of range for slice") {
        "Take it with `.get(..)`, which gives an Option, or correct what the index is made from."
    } else if has(NOTHING) {
        "What this line expects is not there. Say what then happens, with `let Some(..) = .. else` or `if let`."
    } else if has("on an `Err` value") {
        "Pass the error on with `?`, from a function that returns `Result`, or say what then happens."
    } else if has("attempt to divide by zero") || has("remainder with a divisor of zero") {
        "Ask whether the divisor is zero first, or use `checked_div` or `checked_rem`."
    } else if has("with overflow") {
        "The result does not fit its type. `saturating_`, `wrapping_` and `checked_` operations say what then happens."
    } else if has("already borrowed") || has("already mutably borrowed") {
        "Let go of the first borrow before the second begins."
    } else if has("assertion ") {
        "A check of the game's own failed. Correct what it checks, or the check."
    } else {
        "Correct that line. The tick was not kept, so it can run again."
    }
}

impl Error {
    /// The same error, of the rule or the frame function that it ended.
    pub(crate) fn failed(self, at: At) -> Self {
        let mut diagnostic = match self {
            Self::Refused(known) if known.fault.is_some() => return Self::Refused(known),
            Self::Refused(diagnostic) => diagnostic,
            Self::Invalid {
                object,
                cause,
                made,
            } => Diagnostic {
                code: "T0401",
                object,
                cause,
                remedy: "Correct the value and retry.".into(),
                made,
                line: None,
                fault: None,
            },
        };
        #[cfg(feature = "dev")]
        let hands = dev::hands();
        #[cfg(not(feature = "dev"))]
        let hands = Vec::new();
        // A rule that is named already says nothing by naming itself again.
        if let Some(rest) = diagnostic.object.strip_prefix(at.name)
            && let Some(rest) = rest.strip_prefix(", ").or(rest.is_empty().then_some(""))
        {
            diagnostic.object = rest.to_owned();
        }
        diagnostic.fault = Some(Box::new(Fault {
            at,
            line: match diagnostic.line.take() {
                Some(line) => Some(line.0),
                None => diagnostic.made.written(),
            },
            hands,
        }));
        Self::Refused(diagnostic)
    }

    /// The rule or the frame function that this ended, if it did.
    #[cfg(feature = "dev")]
    pub(crate) fn fault(&self) -> Option<&Fault> {
        match self {
            Self::Refused(diagnostic) => diagnostic.fault.as_deref(),
            Self::Invalid { .. } => None,
        }
    }
}
