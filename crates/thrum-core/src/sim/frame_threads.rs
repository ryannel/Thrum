//! A hook on the threads the next picture or tick waits for.
//!
//! An operating system lets a thread set only its own urgency, and these threads start
//! here. So the window, which knows whether anybody can see a picture, leaves a function
//! for them to run.

use std::sync::OnceLock;

static HOOK: OnceLock<fn()> = OnceLock::new();

/// Run `hook` on the world thread as it starts each turn, and on a query worker as it
/// starts its share of a query. The first hook a program leaves stays.
pub fn before_frame_work(hook: fn()) {
    let _ = HOOK.set(hook);
}

/// Called by each such thread as it takes up work. A page has no such thread.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn starting() {
    if let Some(hook) = HOOK.get() {
        hook();
    }
}
