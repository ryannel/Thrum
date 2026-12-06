//! Two cooked tiles of weathered rock under the same sky on Mac and WebGPU.
//! Run with `./dev scene examples/cooked-cliff`; see README.md for the placement controls.

#[cfg(target_os = "macos")]
mod proof;
#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
mod scene;

#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
#[cfg_attr(
    target_os = "macos",
    expect(
        clippy::print_stderr,
        reason = "report the evidence driver error to its caller"
    )
)]
fn main() {
    #[cfg(target_os = "macos")]
    if let Some(output) = std::env::var_os("THRUM_CLIFF_PROOF") {
        if let Err(error) = proof::run(std::path::Path::new(&output)) {
            eprintln!("cooked cliff proof: {error}");
            std::process::exit(1);
        }
        return;
    }
    let mut config = thrum_app::Config::new("cooked-cliff", "Cooked cliff");
    config.window_size = scene::EXTENT;
    thrum_app::sky::run(config, scene::build);
}

#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
fn main() {}
