//! Notices a rule that never comes back.
//!
//! A program that a tool started tells the tool, through a file, and the tool does the rest. Any other,
//! such as a test, has a thread that looks at what the rules are at. It says so when one takes long, and
//! ends the program when nothing else will. When a rule ends the program, as one that fills its stack
//! does, the program's last words name that rule.

use std::{
    cell::Cell,
    io::Write as _,
    path::Path,
    sync::{Mutex, Once, OnceLock, PoisonError},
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
/// How long a program may be at one thing after its tool has gone.
#[cfg(unix)]
const ALONE: Duration = Duration::from_secs(1);

thread_local! {
    static PULSE: Cell<Option<&'static Pulse>> = const { Cell::new(None) };
}

/// The threads that a rule has run on, and nobody else looks at.
static WATCHED: Mutex<Vec<&'static Pulse>> = Mutex::new(Vec::new());

/// Who hears of a rule that hangs, and then ends the program or lets it be.
static HEARS: OnceLock<fn(String)> = OnceLock::new();

/// Tell this about a rule that hangs, instead of the program's maker. Whoever hears it ends the program.
pub(crate) fn tell_hangs(hears: fn(String)) {
    let _first = HEARS.set(hears);
}

/// What this thread is at.
pub(super) fn pulse() -> &'static Pulse {
    PULSE.get().unwrap_or_else(watched)
}

/// Keep what this thread is at in this file, where the tool that started the program reads it. One
/// that cannot be written leaves the program to watch itself.
pub(crate) fn beat(file: &Path) {
    let Ok(pulse) = Pulse::in_file(file) else {
        return;
    };
    PULSE.set(Some(pulse));
    #[cfg(unix)]
    {
        let alone = std::thread::Builder::new().name("thrum-alone".into());
        let tool = std::os::unix::process::parent_id();
        let _started = alone.spawn(move || end_alone(pulse, tool));
    }
}

/// End the program when it is at one thing after its tool has gone, because nobody else will.
#[cfg(unix)]
fn end_alone(pulse: &Pulse, tool: u32) {
    let mut at = None;
    loop {
        std::thread::sleep(ALONE);
        let now = pulse.busy().map(|busy| busy.turn);
        if now.is_some() && now == at && std::os::unix::process::parent_id() != tool {
            std::process::exit(1);
        }
        at = now;
    }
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
        #[cfg(unix)]
        last_words::listen();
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
            let told = || busy.hangs(LOOK * *looks);
            match (*looks, HEARS.get()) {
                (TOLD, Some(hears)) => hears(told()),
                (TOLD, None) => write(&told()),
                (ENDS, None) => end(&busy),
                _ => {}
            }
        }
    }
}

/// Write to standard error as it is, because a test keeps for itself what its threads print.
fn write(line: &str) {
    let _heard = writeln!(std::io::stderr().lock(), "{line}");
}

fn end(busy: &Busy) -> ! {
    write(&format!(
        "{}\nThe program ends here, because nothing else can end that rule.",
        busy.hangs(LOOK * ENDS)
    ));
    std::process::exit(101)
}

/// What a program says when it ends itself.
#[cfg(unix)]
#[expect(
    unsafe_code,
    reason = "a program whose stack is full runs nothing but the handler of a signal"
)]
mod last_words {
    use super::PULSE;

    /// The signal of a program that ends itself, which the standard library raises when a stack is full.
    const ABORT: i32 = 6;
    const BY_ITSELF: usize = 0;
    const ERRORS: i32 = 2;

    unsafe extern "C" {
        fn signal(number: i32, handler: usize) -> usize;
        fn write(file: i32, bytes: *const std::ffi::c_void, length: usize) -> isize;
    }

    pub(super) fn listen() {
        // SAFETY: The handler is a function of the kind that `signal` takes, and lives as long as the
        // program. It allocates nothing and takes no lock.
        unsafe { signal(ABORT, aborts as *const () as usize) };
    }

    extern "C" fn aborts(_signal: i32) {
        // SAFETY: Both functions may be called in a handler. The first gives the signal its own meaning
        // back, so that the program ends as it would have.
        unsafe { signal(ABORT, BY_ITSELF) };
        let Some(pulse) = PULSE.get() else {
            return;
        };
        pulse.last_words(&mut |words| {
            // SAFETY: The bytes are there for as long as the call.
            unsafe { write(ERRORS, words.as_ptr().cast(), words.len()) };
        });
    }
}
