//! The scheduling class of the threads a picture waits for.
//!
//! macOS starts a thread at the class compilers run at, and when every core is wanted it
//! lowers such a thread's priority the longer it runs. A costly frame then waits behind a
//! build: 8 ms of work was done 194 ms after it was due at the 95th percentile, against
//! 10 ms at the class macOS gives the main thread. So the render thread, the world thread
//! and the query workers ask for that class while somebody can see the window.

use std::{
    cell::Cell,
    sync::atomic::{AtomicBool, Ordering},
};

use crate::offscreen::thread_policy::{INTERACTIVE, class, set_class};

static ON_SHOW: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// The class this thread had before it was raised.
    static BEFORE: Cell<Option<u32>> = const { Cell::new(None) };
}

/// Have the threads that start in `thrum-core` follow the window too.
pub(super) fn install() {
    thrum_core::sim::before_frame_work(follow);
}

/// Say whether somebody can see the window. Each frame thread follows before its next
/// frame, tick or share of a query.
pub(super) fn on_show(shown: bool) {
    ON_SHOW.store(shown, Ordering::Relaxed);
}

/// Raise or lower the calling thread if the window's choice changed since it last looked.
#[expect(
    clippy::print_stderr,
    reason = "a slower window than the player should have is worth one line in the terminal"
)]
pub(super) fn follow() {
    let wanted = match (ON_SHOW.load(Ordering::Relaxed), BEFORE.get()) {
        (true, None) => {
            // Remembered even when macOS refuses, so a refused thread asks once.
            BEFORE.set(Some(class()));
            INTERACTIVE
        }
        (false, Some(before)) => {
            BEFORE.set(None);
            before
        }
        _ => return,
    };
    if let Err(error) = set_class(wanted) {
        eprintln!("a frame thread kept its scheduling class: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_thread_is_raised_while_the_window_is_on_show() {
        std::thread::spawn(|| {
            let started = class();
            follow();
            assert_eq!(class(), started, "nothing is on show yet");
            on_show(true);
            follow();
            assert_eq!(class(), INTERACTIVE);
            on_show(false);
            assert_eq!(
                class(),
                INTERACTIVE,
                "only the thread itself changes its class"
            );
            follow();
            assert_eq!(class(), started);
        })
        .join()
        .expect("frame thread");
    }
}
