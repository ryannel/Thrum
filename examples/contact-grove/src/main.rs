//! Boulders and half-buried roots on open soil under a sweeping low Sun, on Mac and WebGPU: a
//! witness for ambient occlusion and material occlusion on cooked surfaces.
//! Run with `./dev scene examples/contact-grove`; see README.md for the arms and proofs.

#[cfg(target_os = "macos")]
mod proof;
#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
mod scene;

#[cfg(target_os = "macos")]
#[expect(
    clippy::print_stderr,
    reason = "report the evidence driver error to its caller"
)]
fn main() {
    if let Some(output) = std::env::var_os("THRUM_GROVE_PROOF") {
        if let Err(error) = proof::run(std::path::Path::new(&output)) {
            eprintln!("contact grove proof: {error}");
            std::process::exit(1);
        }
        return;
    }
    let mut config = thrum_app::Config::new("contact-grove", "Contact grove");
    config.window_size = scene::EXTENT;
    // A window, sky::capture or sky::live_capture run can log its ambient occlusion observation.
    let log = std::env::var_os("THRUM_GROVE_AO_LOG").map(std::path::PathBuf::from);
    let observer = std::sync::Arc::new(std::sync::Mutex::new(None));
    let slot = std::sync::Arc::clone(&observer);
    if let Some(path) = log.clone() {
        let slot = std::sync::Arc::clone(&observer);
        std::thread::spawn(move || proof::log_observations(&path, &slot));
    }
    thrum_app::sky::run(config, move || {
        let game = scene::build(true)?;
        if let Ok(mut slot) = slot.lock() {
            *slot = Some(game.observe_ambient_occlusion());
        }
        Ok(game)
    });
    if let Some(path) = log {
        proof::log_final(&path, &observer);
    }
}

#[cfg(target_arch = "wasm32")]
fn main() {
    let mut config = thrum_app::Config::new("contact-grove", "Contact grove");
    config.window_size = scene::EXTENT;
    thrum_app::sky::run(config, || scene::build(true));
}

#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
fn main() {}
