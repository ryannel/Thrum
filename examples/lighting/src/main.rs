//! Run the lighting example with `./dev scene examples/lighting`.

#[cfg(target_os = "macos")]
mod inspection;

#[cfg_attr(
    target_os = "macos",
    expect(
        clippy::print_stderr,
        reason = "report inspection errors to its caller"
    )
)]
fn main() {
    #[cfg(target_os = "macos")]
    if let Some(path) = std::env::var_os("THRUM_LIGHTING_INSPECT") {
        if let Err(error) = inspection::run(std::path::Path::new(&path)) {
            eprintln!("lighting inspection: {error}");
            std::process::exit(1);
        }
        return;
    }
    thrum_app::sky::run(
        thrum_app::Config::new("lighting-scene", "Lighting courtyard"),
        || lighting_scene::build().map_err(thrum_app::sky::SkyBuildError::Scene),
    );
}
