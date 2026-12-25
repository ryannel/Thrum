//! What a build for making a game keeps while a rule runs: which one, the entity in hand, and where a
//! panic began. None of it is part of the world.

use std::{
    backtrace::{Backtrace, BacktraceStatus},
    cell::{Cell, RefCell},
    panic::{self, Location, PanicHookInfo},
    sync::{
        Mutex, Once, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};

use thrum_link::pulse;

use super::{At, Kind, words};
use crate::{Entity, made};

#[cfg(all(feature = "play", target_arch = "wasm32"))]
pub(super) mod page;
#[cfg(not(target_arch = "wasm32"))]
mod watch;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use watch::{beat, tell_hangs};

impl From<At> for pulse::Kind {
    fn from(at: At) -> Self {
        match at.kind {
            Kind::Rule => Self::Rule,
            Kind::Frame => Self::Frame,
            Kind::Game => Self::Game,
        }
    }
}

/// The most entities a failure names, which are those of the loops it was in.
const HANDS: usize = 3;

thread_local! {
    static AT: Cell<Option<At>> = const { Cell::new(None) };
    /// The number of this call of a rule or a frame function, or zero.
    static CALL: Cell<u64> = const { Cell::new(0) };
    static IN_HAND: Cell<[Option<Entity>; HANDS]> = const { Cell::new([None; HANDS]) };
    /// The entity that a query was asked for last and does not hold, and where it was asked.
    static MISSED: Cell<Option<(Entity, &'static Location<'static>)>> = const { Cell::new(None) };
    /// Whether an error was made in this call, so that a loop which ends early ends because of it.
    static REFUSED: Cell<bool> = const { Cell::new(false) };
    static PANIC: RefCell<Option<Panic>> = const { RefCell::new(None) };
}

/// A panic on a thread that worked for a rule. The rule's own thread is told of it, without its place.
static LENT: Mutex<Option<Panic>> = Mutex::new(None);

/// What a panic said, and where.
struct Panic {
    words: String,
    line: String,
    hands: [Option<Entity>; HANDS],
}

/// The rule or frame function that this thread is in, and the number of this call of it.
pub(super) fn here() -> (Option<At>, u64) {
    (AT.get(), CALL.get())
}

/// Names what runs until it is dropped.
pub(super) struct Scope(Option<At>, u64);

impl Scope {
    pub(super) fn enter(at: At) -> Self {
        static HOOK: Once = Once::new();
        static CALLS: AtomicU64 = AtomicU64::new(1);
        HOOK.call_once(listen);
        IN_HAND.set([None; HANDS]);
        MISSED.set(None);
        REFUSED.set(false);
        #[cfg(not(target_arch = "wasm32"))]
        watch::pulse().begin(at.name, at.tick, at.into());
        let call = CALLS.fetch_add(1, Ordering::Relaxed);
        Self(AT.replace(Some(at)), CALL.replace(call))
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        watch::pulse().end();
        if let (Some(at), call) = here() {
            super::said::ended(at, call);
        }
        CALL.set(self.1);
        AT.set(self.0);
    }
}

/// Hear a panic in a rule, and leave every other one to whoever listened before.
fn listen() {
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        // A page's guard has no other sign that a function of the game was running.
        if AT.get().is_none() {
            before(info);
            return;
        }
        let heard = Panic::of(info);
        // Whoever asked for a backtrace gets the message that carries one as well.
        if Backtrace::capture().status() == BacktraceStatus::Captured {
            before(info);
        }
        if LENDING.get() {
            *LENT.lock().unwrap_or_else(PoisonError::into_inner) = Some(heard);
        } else {
            PANIC.replace(Some(heard));
        }
    }));
}

impl Panic {
    fn of(info: &PanicHookInfo<'_>) -> Self {
        Self {
            words: words(info.payload()).to_owned(),
            line: info.location().map_or_else(String::new, |place| {
                if made::is_the_games(place.file()) {
                    place.to_string()
                } else {
                    format!("in {place}")
                }
            }),
            hands: [None; HANDS],
        }
    }
}

/// Where the panic with these words began.
pub(super) fn line_of(words: &str) -> Option<String> {
    let own = PANIC.take();
    let said = |panic: &mut Panic| panic.words == words;
    let heard = own.or_else(|| {
        let mut lent = LENT.lock().unwrap_or_else(PoisonError::into_inner);
        lent.take_if(said)
    })?;
    if heard.words != words {
        return None;
    }
    if heard.hands[0].is_some() {
        IN_HAND.set(heard.hands);
    }
    Some(heard.line).filter(|line| !line.is_empty())
}

/// The entities of the loops that a failure was in, as the tools write them.
pub(super) fn hands() -> Vec<String> {
    let hands = IN_HAND.replace([None; HANDS]);
    hands
        .into_iter()
        .flatten()
        .map(|hand| hand.to_string())
        .collect()
}

/// The entity that this line of the game asked a query for, which does not hold it. What another line
/// asked has nothing to do with a failure here.
pub(super) fn missed(line: &str) -> Option<Entity> {
    let (entity, asked) = MISSED.take()?;
    let asked = format!("{}:{}:", asked.file(), asked.line());
    line.starts_with(&asked).then_some(entity)
}

/// An error was made. A loop that ends now ends because of it.
pub(crate) fn refused() {
    REFUSED.set(true);
}

/// A query does not hold this entity.
#[cold]
#[track_caller]
pub(crate) fn missing(entity: Entity) {
    MISSED.set(Some((entity, Location::caller())));
}

/// The entity that a loop over a query is at.
///
/// It is noted when the loop is left by a panic or by an error, so that a loop which runs to its end
/// pays for nothing. A page has no such moment, because a panic stops it where it is, and there every
/// step is noted.
#[derive(Default)]
pub(crate) struct Hand(Option<Entity>);

pub(crate) const fn hand() -> Hand {
    Hand(None)
}

impl Hand {
    #[inline]
    pub(crate) fn hold(&mut self, entity: Option<Entity>) {
        self.0 = entity;
        #[cfg(target_arch = "wasm32")]
        IN_HAND.set([entity, None, None]);
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Hand {
    #[inline]
    fn drop(&mut self) {
        if let Some(entity) = self.0 {
            left(entity);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn left(entity: Entity) {
    if !(REFUSED.get() || std::thread::panicking()) {
        return;
    }
    let mut hands = IN_HAND.get();
    if hands.contains(&Some(entity)) {
        return;
    }
    if let Some(free) = hands.iter_mut().find(|hand| hand.is_none()) {
        *free = Some(entity);
        IN_HAND.set(hands);
    }
}

thread_local! {
    /// Whether this thread works for a rule of another.
    static LENDING: Cell<bool> = const { Cell::new(false) };
}

/// What a rule tells the threads that work for it.
pub(crate) struct Lent(Option<At>, u64, super::said::Lent);

/// Tell the threads that work for this rule what they are part of.
pub(crate) fn lend() -> Lent {
    let (at, call) = here();
    Lent(at, call, super::said::Lent::here())
}

impl Lent {
    /// Work on one entity for the rule, on whichever thread this is.
    #[inline]
    pub(crate) fn on(&self, entity: Entity, run: impl FnOnce()) {
        struct Holds(Entity);
        impl Drop for Holds {
            fn drop(&mut self) {
                if std::thread::panicking() {
                    left_working(self.0);
                }
            }
        }
        if CALL.get() != self.1 {
            self.take();
        }
        let _holds = Holds(entity);
        run();
    }

    /// A thread that works for rules is told of each one once. What it did last is over by then.
    #[cold]
    fn take(&self) {
        LENDING.set(true);
        AT.set(self.0);
        CALL.set(self.1);
        self.2.take();
    }
}

#[cold]
fn left_working(entity: Entity) {
    if !LENDING.get() {
        #[cfg(not(target_arch = "wasm32"))]
        left(entity);
        return;
    }
    let mut lent = LENT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(lent) = lent.as_mut() {
        lent.hands[0] = Some(entity);
    }
}
