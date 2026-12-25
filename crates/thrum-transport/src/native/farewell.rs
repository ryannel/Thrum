//! A process that ends still tells its peers. The Mac's Quit command and `std::process::exit` run no destructor,
//! so each network thread registers here, and C's exit asks them all to finish and waits a moment for it.

use std::{
    sync::{Condvar, Mutex, Once, PoisonError},
    time::Duration,
};

/// The longest a process waits at its end. A close leaves within a millisecond; the rest is for a peer whose
/// next packet shows that it missed it.
const LONGEST: Duration = Duration::from_millis(300);
static THREADS: Mutex<Vec<Finish>> = Mutex::new(Vec::new());
static FEWER: Condvar = Condvar::new();

type Finish = (u64, Box<dyn Fn() + Send>);

/// Held by a network thread while it runs.
pub(super) struct Registered(u64);

/// Name what makes this thread close its links and return.
pub(super) fn register(finish: impl Fn() + Send + 'static) -> Registered {
    static WAIT: Once = Once::new();
    WAIT.call_once(wait_at_exit);
    let mut threads = THREADS.lock().unwrap_or_else(PoisonError::into_inner);
    let id = threads.last().map_or(0, |(last, _)| last + 1);
    threads.push((id, Box::new(finish)));
    Registered(id)
}

impl Drop for Registered {
    fn drop(&mut self) {
        THREADS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|(id, _)| *id != self.0);
        FEWER.notify_all();
    }
}

#[expect(
    unsafe_code,
    reason = "C's exit is the one hook every way of quitting runs"
)]
fn wait_at_exit() {
    unsafe extern "C" {
        fn atexit(callback: extern "C" fn()) -> i32;
    }
    // SAFETY: `finish_all` is a plain function with C's calling convention that unwinds nowhere: a poisoned lock
    // is taken as it is. If C has no room for it, peers find out at their idle timeout.
    let _refused = unsafe { atexit(finish_all) };
}

extern "C" fn finish_all() {
    let threads = THREADS.lock().unwrap_or_else(PoisonError::into_inner);
    for (_, finish) in threads.iter() {
        finish();
    }
    drop(FEWER.wait_timeout_while(threads, LONGEST, |threads| !threads.is_empty()));
}
