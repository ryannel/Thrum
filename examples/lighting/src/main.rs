//! Run the lighting example with `./dev scene examples/lighting`.

#[cfg(target_os = "macos")]
mod bloom_inspect;
#[cfg(target_os = "macos")]
mod gloss_inspect;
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
    if let Some(path) = std::env::var_os("THRUM_BLOOM_INSPECT") {
        let result = std::env::var("THRUM_BLOOM_RECONSTRUCTION")
            .map_or(Ok(bloom_inspect::Reconstruction::None), |name| name.parse())
            .map_err(Into::into)
            .and_then(|on| bloom_inspect::run_inspect(std::path::Path::new(&path), on));
        if let Err(error) = result {
            eprintln!("bloom inspection: {error}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(target_os = "macos")]
    if let Some(path) = std::env::var_os("THRUM_BLOOM_COST") {
        if let Err(error) = bloom_inspect::run_cost(std::path::Path::new(&path)) {
            eprintln!("bloom cost: {error}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(target_os = "macos")]
    if let Some(path) = std::env::var_os("THRUM_LIGHTING_INSPECT") {
        if let Err(error) = inspection::run(std::path::Path::new(&path)) {
            eprintln!("lighting inspection: {error}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(target_os = "macos")]
    if let Some(path) = std::env::var_os("THRUM_GLOSS_INSPECT") {
        let sky = std::env::var("THRUM_GLOSS_SKY").ok();
        if let Err(error) = gloss_inspect::run(std::path::Path::new(&path), sky.as_deref()) {
            eprintln!("gloss inspection: {error}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(target_os = "macos")]
    if let Some(path) = std::env::var_os("THRUM_LIGHTING_INSPECT_WP3") {
        if let Err(error) = inspection::run_wp3(std::path::Path::new(&path)) {
            eprintln!("lighting WP3 inspection: {error}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(target_os = "macos")]
    if let Some(path) = std::env::var_os("THRUM_LIGHTING_COST_WP3") {
        if let Err(error) = inspection::run_wp3_cost(std::path::Path::new(&path)) {
            eprintln!("lighting WP3 cost: {error}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(target_os = "macos")]
    if let Some(path) = std::env::var_os("THRUM_LIGHTING_INSPECT_WP4") {
        if let Err(error) = inspection::run_wp4(std::path::Path::new(&path)) {
            eprintln!("lighting WP4 inspection: {error}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(target_os = "macos")]
    if let Some(path) = std::env::var_os("THRUM_LIGHTING_COST_WP4") {
        if let Err(error) = inspection::run_wp4_cost(std::path::Path::new(&path)) {
            eprintln!("lighting WP4 cost: {error}");
            std::process::exit(1);
        }
        return;
    }
    let config = thrum_app::Config::new("lighting-scene", "Lighting courtyard");
    let build = || {
        #[cfg(target_arch = "wasm32")]
        let value = thrum_app::sky::browser_query_param("gi");
        #[cfg(not(target_arch = "wasm32"))]
        let value = std::env::var("THRUM_LIGHTING_GI").ok();
        let mode = match value.as_deref() {
            Some("off") => lighting_scene::Indirect::Off,
            Some("screen") | None => lighting_scene::Indirect::Screen,
            Some("probes") => lighting_scene::Indirect::Probes,
            _ => {
                return Err(thrum_app::sky::SkyBuildError::Scene(
                    "expected off, screen or probes".into(),
                ));
            }
        };
        #[cfg(target_arch = "wasm32")]
        let trans = thrum_app::sky::browser_query_param("transmission");
        #[cfg(not(target_arch = "wasm32"))]
        let trans = std::env::var("THRUM_LIGHTING_TRANSMISSION").ok();
        let transmission = match trans.as_deref() {
            Some("off") => false,
            Some("on") | None => true,
            _ => {
                return Err(thrum_app::sky::SkyBuildError::Scene(
                    "expected transmission off or on".into(),
                ));
            }
        };
        #[cfg(target_arch = "wasm32")]
        let bloom_val = thrum_app::sky::browser_query_param("bloom");
        #[cfg(not(target_arch = "wasm32"))]
        let bloom_val = std::env::var("THRUM_LIGHTING_BLOOM").ok();
        let bloom = matches!(bloom_val.as_deref(), Some("1" | "on" | "true"));
        #[cfg(target_arch = "wasm32")]
        let refl = thrum_app::sky::browser_query_param("reflections");
        #[cfg(not(target_arch = "wasm32"))]
        let refl = std::env::var("THRUM_LIGHTING_REFLECTIONS").ok();
        let reflections = match refl.as_deref() {
            Some("off") | None => thrum_app::sky::ReflectionsRequest::Off,
            Some("screen") => thrum_app::sky::ReflectionsRequest::Screen,
            _ => {
                return Err(thrum_app::sky::SkyBuildError::Scene(
                    "expected reflections off or screen".into(),
                ));
            }
        };
        #[cfg(target_arch = "wasm32")]
        let journey = thrum_app::sky::browser_query_param("journey");
        #[cfg(not(target_arch = "wasm32"))]
        let journey = std::env::var("THRUM_LIGHTING_JOURNEY").ok();
        if matches!(journey.as_deref(), Some("gloss" | "gloss-cloud")) {
            return lighting_scene::gloss::build(journey.as_deref() == Some("gloss-cloud"))
                .map_err(thrum_app::sky::SkyBuildError::Scene);
        }
        lighting_scene::build_journey(
            lighting_scene::SceneOptions {
                indirect: mode,
                transmission,
                stand: false,
                reflections,
            },
            bloom,
            journey.as_deref(),
        )
        .map_err(thrum_app::sky::SkyBuildError::Scene)
    };
    #[cfg(target_os = "macos")]
    if let Some(path) = std::env::var_os(thrum_app::sky::REPLAY_VARIABLE) {
        return thrum_app::sky::run_replay(config.name, build, std::path::Path::new(&path));
    }
    thrum_app::sky::run(config, build);
}
