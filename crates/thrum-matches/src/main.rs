//! Standalone HTTP match service.

use std::{net::TcpListener, time::Instant};

#[cfg(unix)]
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(unix)]
static STOP: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
extern "C" fn request_stop(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

#[cfg(unix)]
#[expect(
    unsafe_code,
    reason = "Unix signals have no safe standard-library installation API"
)]
fn install_stop_handlers() -> std::io::Result<()> {
    // SAFETY: this is a C ABI handler with process lifetime. It does only a
    // lock-free atomic store, and the OS passes the signal number as a c_int.
    let term = unsafe {
        libc::signal(
            libc::SIGTERM,
            request_stop as *const () as libc::sighandler_t,
        )
    };
    // SAFETY: same handler and lifetime as SIGTERM above.
    let interrupt = unsafe {
        libc::signal(
            libc::SIGINT,
            request_stop as *const () as libc::sighandler_t,
        )
    };
    if term == libc::SIG_ERR || interrupt == libc::SIG_ERR {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(unix)]
fn should_stop() -> bool {
    STOP.load(Ordering::Relaxed)
}

#[cfg(not(unix))]
fn should_stop() -> bool {
    false
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut config = thrum_matches::Config::from_env()?;
    config.host_args = std::env::args_os().skip(1).collect();
    #[cfg(unix)]
    install_stop_handlers()?;
    let listener = TcpListener::bind(config.listen)?;
    let start = Instant::now();
    thrum_matches::serve(listener, config, should_stop, move || start.elapsed())?;
    Ok(())
}
