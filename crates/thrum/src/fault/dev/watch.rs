//! Notices a rule that never comes back.
//!
//! A program that a tool started tells the tool, through a file, and the tool does the rest. Any other,
//! such as a test, has a thread that looks at what the rules are at. It says so when one takes long, and
//! ends the program when nothing else will.

use std::{
    cell::Cell,
    sync::{Mutex, Once, PoisonError},
    time::Duration,
};

use thrum_link::pulse::{Busy, Pulse};

/// How often the thread looks. It counts its looks and reads no clock, so that a program which was
/// stopped for a while, by a debugger or a busy computer, is not blamed for the time.
const LOOK: Duration = Duration::from_millis(250);
/// The looks after which a rule is named.
const TOLD: u32 = 6;
/// The looks after which the program ends.
const ENDS: u32 = 240;

thread_local! {
    static PULSE: Cell<Option<&'static Pulse>> = const { Cell::new(None) };
}

/// The threads that a rule has run on, and nobody else looks at.
static WATCHED: Mutex<Vec<&'static Pulse>> = Mutex::new(Vec::new());

/// What this thread is at.
pub(super) fn pulse() -> &'static Pulse {
    PULSE.get().unwrap_or_else(watched)
}

/// Keep what this thread is at where its tool can read it.
#[cfg(all(feature = "play", target_os = "macos"))]
pub(crate) fn beat(pulse: &'static Pulse) {
    PULSE.set(Some(pulse));
}

#[cold]
fn watched() -> &'static Pulse {
    static WATCH: Once = Once::new();
    let pulse: &'static Pulse = Box::leak(Box::default());
    PULSE.set(Some(pulse));
    WATCHED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(pulse);
    WATCH.call_once(|| {
        // A program that may start no thread is as well off as it was.
        let _started = std::thread::Builder::new()
            .name("thrum-watch".into())
            .spawn(watch);
    });
    pulse
}

fn watch() {
    let mut seen: Vec<(u64, u32)> = Vec::new();
    loop {
        std::thread::sleep(LOOK);
        let pulses = WATCHED.lock().unwrap_or_else(PoisonError::into_inner);
        seen.resize(pulses.len(), (0, 0));
        for (pulse, (turn, looks)) in pulses.iter().zip(&mut seen) {
            let Some(busy) = pulse.busy() else {
                *looks = 0;
                continue;
            };
            *looks = if busy.turn == *turn { *looks + 1 } else { 0 };
            *turn = busy.turn;
            match *looks {
                TOLD => crate::notice::say(&busy.hangs(LOOK * TOLD)),
                ENDS => end(&busy),
                _ => {}
            }
        }
    }
}

fn end(busy: &Busy) -> ! {
    crate::notice::say(&format!(
        "{}\nThe program ends here, because nothing else can end that rule.",
        busy.hangs(LOOK * ENDS)
    ));
    std::process::exit(101)
}
