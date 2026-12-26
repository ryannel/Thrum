//! What the game's own code says with [`log!`](crate::log), and where it goes.
//!
//! It is no part of the world. A tool that started the game reads it line by line from its standard
//! output, which keeps what was said before a crash. A page has none and hands it to the tool that
//! opened it. Without a tool it goes to standard error.

use std::{
    cell::RefCell,
    collections::BTreeMap,
    fmt,
    panic::Location,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

#[cfg(feature = "play")]
use thrum_link::said::Quiet;
use thrum_link::said::Said;

use super::dev;
use crate::{Entity, made};

/// How many times one place is heard in one call of a rule. The rest are counted.
const MOST: u32 = 24;

/// Who hears what a thread says.
#[derive(Clone, Default)]
enum Ear {
    #[default]
    Everyone,
    /// The game only repeats what was heard before.
    Nobody,
    /// A trace, which shows it with the tick.
    Kept(Arc<Mutex<Vec<Said>>>),
}

thread_local! {
    static EAR: RefCell<Ear> = const { RefCell::new(Ear::Everyone) };
}

/// Whether any call that runs now said something, so that its end may have something to add.
static SPOKE: AtomicBool = AtomicBool::new(false);

/// One place in one call of a rule: the call, and the file, line and column.
type Place = (u64, &'static str, u32, u32);

/// How often each place spoke in the calls that run now.
static COUNTS: Mutex<BTreeMap<Place, u32>> = Mutex::new(BTreeMap::new());

/// A tool reads the program's standard output.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
static TOLD: AtomicBool = AtomicBool::new(false);
/// A program that draws its game says the same things sixty times a second, and a test does not.
static OFTEN: AtomicBool = AtomicBool::new(false);
#[cfg(feature = "play")]
static SHOWN: std::sync::OnceLock<(crate::dev::Instant, Mutex<Quiet>)> = std::sync::OnceLock::new();
/// What waits for the tool that a page or a phone is linked to.
#[cfg(any(target_arch = "wasm32", target_os = "ios"))]
static WAITING: Mutex<Vec<Said>> = Mutex::new(Vec::new());

/// The most lines that wait for a tool.
#[cfg(any(target_arch = "wasm32", target_os = "ios"))]
const WAITS: usize = 4096;

/// Say something from the game's own code. The macro calls it, and only in a build with `dev`.
///
/// ```
/// thrum::__derive::said(None, format_args!("hello"));
/// ```
#[doc(hidden)]
#[track_caller]
pub fn said(of: Option<Entity>, text: fmt::Arguments<'_>) {
    let place = Location::caller();
    let (at, call) = dev::here();
    let ear = EAR.with_borrow(Ear::clone);
    if matches!(ear, Ear::Nobody) {
        return;
    }
    if call != 0 {
        let key = (call, place.file(), place.line(), place.column());
        let mut counts = COUNTS.lock().unwrap_or_else(PoisonError::into_inner);
        let count = counts.entry(key).or_insert(0);
        *count += 1;
        let over = *count > MOST;
        SPOKE.store(true, Ordering::Release);
        drop(counts);
        if over {
            return;
        }
    }
    let line = made::is_the_games(place.file()).then(|| place.to_string());
    hear(
        &ear,
        Said {
            at: line,
            tick: at.map(|at| at.tick),
            rule: at.map(|at| at.name.to_owned()),
            entity: of.map(|of| of.to_string()),
            text: text.to_string(),
            more: 0,
        },
    );
}

/// Say something about an entity from the engine, once for each line of the game that asks for it.
#[track_caller]
pub(crate) fn once(of: Entity, text: fmt::Arguments<'_>) {
    static TOLD: Mutex<std::collections::BTreeSet<(&str, u32, u32)>> =
        Mutex::new(std::collections::BTreeSet::new());
    let place = Location::caller();
    if EAR.with_borrow(|ear| matches!(ear, Ear::Everyone)) {
        let mut told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
        if !told.insert((place.file(), place.line(), place.column())) {
            return;
        }
    }
    said(Some(of), text);
}

/// A call ended. Say how much of what it said was left out.
pub(super) fn ended(at: super::At, call: u64) {
    if !SPOKE.load(Ordering::Acquire) {
        return;
    }
    let of_call = (call, "", 0, 0)..(call + 1, "", 0, 0);
    let mut counts = COUNTS.lock().unwrap_or_else(PoisonError::into_inner);
    let counted: Vec<_> = counts
        .range(of_call)
        .map(|(at, count)| (*at, *count))
        .collect();
    for (place, _) in &counted {
        counts.remove(place);
    }
    if counts.is_empty() {
        SPOKE.store(false, Ordering::Release);
    }
    drop(counts);
    let ear = EAR.with_borrow(Ear::clone);
    for ((_, file, line, column), count) in counted {
        if count > MOST {
            hear(
                &ear,
                Said {
                    at: Some(format!("{file}:{line}:{column}")),
                    tick: Some(at.tick),
                    rule: Some(at.name.to_owned()),
                    more: count - MOST,
                    ..Said::default()
                },
            );
        }
    }
}

/// Run what only repeats something that was heard before.
pub(crate) fn quietly<O>(run: impl FnOnce() -> O) -> O {
    with_ear(Ear::Nobody, run)
}

/// Run something, and keep what the game says in it from everybody else.
#[cfg(feature = "play")]
pub(crate) fn kept<O>(run: impl FnOnce() -> O) -> (O, Vec<Said>) {
    let kept = Arc::default();
    let ran = with_ear(Ear::Kept(Arc::clone(&kept)), run);
    let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
    (ran, std::mem::take(&mut *kept))
}

fn with_ear<O>(ear: Ear, run: impl FnOnce() -> O) -> O {
    struct Back(Ear);
    impl Drop for Back {
        fn drop(&mut self) {
            EAR.replace(std::mem::take(&mut self.0));
        }
    }
    let _back = Back(EAR.replace(ear));
    run()
}

/// The ear of a rule's own thread, for those that work for it.
#[derive(Clone)]
pub(super) struct Lent(Ear);

impl Lent {
    pub(super) fn here() -> Self {
        Self(EAR.with_borrow(Ear::clone))
    }

    pub(super) fn take(&self) {
        EAR.replace(self.0.clone());
    }
}

/// The program draws its game many times a second, so a terminal hears each place once a second.
#[cfg(feature = "play")]
pub(crate) fn often() {
    OFTEN.store(true, Ordering::Relaxed);
}

fn hear(ear: &Ear, said: Said) {
    match ear {
        Ear::Nobody => {}
        Ear::Kept(kept) => kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(said),
        Ear::Everyone => tell(&said),
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
fn tell(said: &Said) {
    if let Ok(line) = serde_json::to_string(said)
        && !mark(thrum_link::said::MARK, &line)
    {
        show(said);
    }
}

/// Mark what the game says, for the tool that reads this program's output from now on.
#[cfg(all(feature = "play", target_os = "macos"))]
pub(crate) fn to_tool() {
    TOLD.store(true, Ordering::Relaxed);
}

/// Hand a line for the game's maker to the tool. False without one.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
pub(crate) fn notice(line: &str) -> bool {
    serde_json::to_string(line).is_ok_and(|line| mark(thrum_link::said::NOTICE, &line))
}

/// Write a marked line for the tool that reads this program's output, if one does.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
fn mark(mark: &str, line: &str) -> bool {
    use std::io::Write as _;
    let read = TOLD.load(Ordering::Relaxed);
    if read {
        // A tool that went away hears nothing more, and the game goes on.
        let _heard = writeln!(std::io::stdout().lock(), "{mark}{line}");
    }
    read
}

#[cfg(any(target_arch = "wasm32", target_os = "ios"))]
fn tell(said: &Said) {
    show(said);
    let mut waiting = WAITING.lock().unwrap_or_else(PoisonError::into_inner);
    if waiting.len() < WAITS {
        waiting.push(said.clone());
    } else if let Some(last) = waiting.last_mut() {
        last.more += 1;
    }
}

/// What waits for the linked tool.
#[cfg(any(target_arch = "wasm32", target_os = "ios"))]
pub(crate) fn waiting() -> Vec<Said> {
    std::mem::take(&mut *WAITING.lock().unwrap_or_else(PoisonError::into_inner))
}

fn show(said: &Said) {
    if !OFTEN.load(Ordering::Relaxed) {
        crate::notice::say(&said.to_string());
        return;
    }
    #[cfg(feature = "play")]
    {
        let (since, quiet) = SHOWN.get_or_init(|| (crate::dev::Instant::now(), Mutex::default()));
        let mut quiet = quiet.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(line) = quiet.hear(said, since.elapsed()) {
            crate::notice::say(&line);
        }
    }
}
