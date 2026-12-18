//! Pillars and rocks around a mirror basin under a low Sun, on Mac and WebGPU.
//! Run with `./dev scene examples/cooked-basin`; see README.md for the arms and proofs.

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
    if let Some(output) = std::env::var_os("THRUM_BASIN_PROOF") {
        if let Err(error) = proof::run(std::path::Path::new(&output)) {
            eprintln!("cooked basin proof: {error}");
            std::process::exit(1);
        }
        return;
    }
    let mut config = thrum_app::Config::new("cooked-basin", "Cooked basin");
    config.window_size = scene::EXTENT;
    thrum_app::sky::run(config, || scene::build(true).map(|(game, _)| game));
}

#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
fn main() {}
