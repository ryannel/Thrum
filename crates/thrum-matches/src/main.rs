//! Standalone HTTP match service.

use std::{
    net::TcpListener,
    time::{Duration, Instant},
};
use thrum_matches::Config;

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

fn settings() -> std::io::Result<Config> {
    let mut settings = Config::default();
    macro_rules! read {
        ($field:ident, $name:literal) => {
            if let Some(value) = env(concat!("THRUM_MATCH_", $name))? {
                settings.$field = value
                    .parse()
                    .map_err(|_| std::io::Error::other(concat!("invalid THRUM_MATCH_", $name)))?;
            }
        };
        (duration $field:ident, $name:literal, $unit:ident) => {
            if let Some(value) = env(concat!("THRUM_MATCH_", $name))? {
                settings.$field =
                    Duration::$unit(value.parse().map_err(|_| {
                        std::io::Error::other(concat!("invalid THRUM_MATCH_", $name))
                    })?);
            }
        };
    }
    if let Some(value) = env("THRUM_MATCH_GOOGLE_CLOUD")? {
        settings.google_cloud = Some(serde_json::from_str(&value).map_err(std::io::Error::other)?);
    }
    read!(listen, "LISTEN");
    read!(bind_ip, "BIND_IP");
    read!(public_ip, "PUBLIC_IP");
    read!(host, "HOST");
    read!(matches, "MAX_MATCHES");
    read!(creates_per_minute, "CREATES_PER_MINUTE");
    read!(misses_per_minute, "MISSES_PER_MINUTE");
    read!(request_bytes, "REQUEST_BYTES");
    read!(unfinished, "UNFINISHED");
    read!(unfinished_per_ip, "UNFINISHED_PER_IP");
    read!(host_logs, "HOST_LOGS");
    read!(request_logs, "REQUEST_LOGS");
    read!(duration request_wait, "REQUEST_MS", from_millis);
    read!(duration report_wait, "REPORT_MS", from_millis);
    read!(duration stop_wait, "STOP_MS", from_millis);
    read!(duration empty, "EMPTY_SECONDS", from_secs);
    read!(duration longest, "LONGEST_SECONDS", from_secs);
    if let Some(value) = env("THRUM_MATCH_PORTS")? {
        let error = || std::io::Error::other("THRUM_MATCH_PORTS must be FIRST-LAST");
        let (low, high) = value.split_once('-').ok_or_else(error)?;
        settings.ports = low.parse().map_err(|_| error())?..=high.parse().map_err(|_| error())?;
    }
    if let Some(value) = env("THRUM_MATCH_ORIGINS")? {
        settings.origins = value.split(',').map(str::trim).map(str::to_owned).collect();
    }
    if let Some(value) = env("THRUM_MATCH_PROXIES")? {
        settings.proxies = value
            .split(',')
            .map(|addr| addr.trim().parse())
            .collect::<Result<_, _>>()
            .map_err(std::io::Error::other)?;
    }
    settings.proxy_header = env("THRUM_MATCH_PROXY_HEADER")?.map(|name| name.to_ascii_lowercase());
    settings.validate().map_err(std::io::Error::other)?;
    Ok(settings)
}

fn env(name: &'static str) -> std::io::Result<Option<String>> {
    match std::env::var(name) {
        Ok(value) => Ok(Some(value)),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(std::env::VarError::NotUnicode(_)) => Err(std::io::Error::other(name)),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut config = settings()?;
    config.host_args = std::env::args_os().skip(1).collect();
    #[cfg(unix)]
    install_stop_handlers()?;
    let listener = TcpListener::bind(config.listen)?;
    let start = Instant::now();
    thrum_matches::serve(listener, config, should_stop, move || start.elapsed())?;
    Ok(())
}
