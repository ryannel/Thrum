//! Water example on the engine's normal window and controls.
#[cfg(not(target_arch = "wasm32"))]
use thrum_app::arguments::{self, Argument};
use water_scene::settings::Settings;
#[cfg(target_arch = "wasm32")]
mod ridge_crossing;
#[cfg(target_arch = "wasm32")]
mod under_light_probe;
fn main() {
    // The spectrum worker imports the same wasm without creating a page.
    #[cfg(target_arch = "wasm32")]
    if !js_sys::Reflect::has(
        &js_sys::global(),
        &wasm_bindgen::JsValue::from_str("document"),
    )
    .unwrap_or(false)
    {
        return;
    }

    #[cfg(not(target_arch = "wasm32"))]
    if prepare_rivers() {
        return;
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(amount) = page_query()
        .trim_start_matches('?')
        .split('&')
        .find_map(|part| part.strip_prefix("ridge-crossing="))
        .and_then(|value| value.parse::<f64>().ok())
    {
        thrum_app::sky::run(
            thrum_app::Config::new("water-scene", "Thrum forest mist crossing"),
            move || {
                ridge_crossing::game(amount)
                    .map_err(|error| thrum_app::sky::SkyBuildError::Scene(error.into()))
            },
        );
        return;
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(probe) = page_query()
        .trim_start_matches('?')
        .split('&')
        .find_map(|part| part.strip_prefix("under-light-probe="))
        .and_then(under_light_probe::Probe::named)
    {
        thrum_app::sky::run(
            thrum_app::Config::new("water-scene", "Thrum underwater Sun check"),
            move || probe.game().map_err(thrum_app::sky::SkyBuildError::Scene),
        );
        return;
    }
    #[cfg(target_arch = "wasm32")]
    if let Some((name, underwater, dry)) = lens_probe() {
        thrum_app::sky::run(
            thrum_app::Config::new("water-scene", "Thrum water lens check"),
            move || {
                let fixture = water_scene::lens_probe::Case::new(
                    name,
                    water_scene::lens_probe::BROWSER_DATUM,
                );
                water_scene::lens_probe::browser_game(&fixture, underwater, dry)
                    .map_err(thrum_app::sky::SkyBuildError::Scene)
            },
        );
        return;
    }
    launch(settings());
}

fn launch(settings: Settings) {
    water_scene::quality::set_launch(quality());
    #[cfg(not(target_arch = "wasm32"))]
    water_scene::quality::set_projection(std::env::var("THRUM_WATER_PROJECTION").ok().as_deref());
    #[cfg(target_arch = "wasm32")]
    water_scene::quality::set_projection(
        water_scene::settings::projection(&page_query()).as_deref(),
    );
    #[cfg(all(target_arch = "wasm32", feature = "browser-capture"))]
    if matches!(settings, Settings::OpenSea)
        && page_query()
            .trim_start_matches('?')
            .split('&')
            .any(|part| part == "history=transitions")
    {
        thrum_app::sky::stage_capture_replacement(Box::new(
            water_scene::water_with_scene_optics().expect("open sea with scene optics"),
        ));
    }
    let weather = weather();
    let passage = passage();
    let clouds_enabled = clouds_enabled();
    let draw_float = draw_float(settings);
    run_water(
        #[cfg(target_arch = "wasm32")]
        thrum_app::Config::new("water-scene", "Thrum water"),
        #[cfg(not(target_arch = "wasm32"))]
        thrum_app::Config {
            arguments: Some(ARGUMENTS),
            ..thrum_app::Config::new("water-scene", "Thrum water")
        },
        move || {
            if let Some(take) = passage {
                if weather.is_some() || !matches!(settings, Settings::OpenSea) {
                    return Err(thrum_app::sky::SkyBuildError::Scene(
                        "a weather passage selects its own site and cloud source".into(),
                    ));
                }
                return take
                    .build(clouds_enabled)
                    .map(|scene| {
                        #[cfg(all(target_arch = "wasm32", feature = "browser-capture"))]
                        {
                            let query = page_query();
                            let has = |value| query.split(['?', '&']).any(|s| s == value);
                            if has("measure=weather") {
                                expose_weather(scene.weather, scene.report);
                            } else if has("observe=boat") {
                                observe_boat(scene.weather.expect("storm"), scene.report);
                            } else if has("observe=weather") {
                                observe_front(scene.weather);
                            }
                        }
                        presentation(scene.game)
                    })
                    .map_err(thrum_app::sky::SkyBuildError::Scene);
            }
            if let Some(selection) = weather
                && !matches!(settings, Settings::Walk { .. })
            {
                return selection
                    .build(draw_float, clouds_enabled)
                    .map(|scene| presentation(scene.game))
                    .map_err(thrum_app::sky::SkyBuildError::Scene);
            }
            #[cfg(not(target_arch = "wasm32"))]
            let directory = water_scene::river::store_directory(
                std::env::var_os("THRUM_WATER_RIVER_STORE").map(std::path::PathBuf::from),
                std::env::var_os(thrum_app::sky::STORE_VARIABLE)
                    .as_deref()
                    .map(std::path::Path::new),
            );
            #[cfg(not(target_arch = "wasm32"))]
            let directory = Some(directory.as_path());
            #[cfg(target_arch = "wasm32")]
            let directory = None;
            let built = match settings {
                Settings::Walk { site, temporal } => water_scene::shore::build(
                    site,
                    temporal,
                    directory,
                    weather.filter(|_| clouds_enabled),
                )
                .map(|(game, _)| game),
                Settings::Dock { boat } => {
                    water_scene::floating::dock::build(boat).map(|(game, _)| game)
                }
                Settings::Island { wind, foam } => {
                    water_scene::island::build_foam(wind, true, foam).map(|(game, _, _, _)| game)
                }
                Settings::Mirror(wind) => {
                    water_scene::island::build_mirror(wind).map(|(game, _, _, _)| game)
                }
                Settings::Dive(wind, site) => {
                    water_scene::island::build_dive(wind, site, true).map(|(game, _)| game)
                }
                Settings::DiveShade(wind, site) => {
                    water_scene::island::build_dive_shade(wind, site).map(|(game, _)| game)
                }
                Settings::SlantedShelter => {
                    water_scene::island::build_slanted_shelter(true).map(|scene| {
                        #[cfg(all(target_arch = "wasm32", feature = "browser-capture"))]
                        if page_query()
                            .split(['?', '&'])
                            .any(|s| s == "observe=weather")
                        {
                            observe_bank(&scene);
                        }
                        scene.game
                    })
                }
                Settings::RainYard(wind) => {
                    water_scene::island::build_rain_all(wind, true).map(|(game, _, _, _)| game)
                }
                Settings::RainYardScreen(wind) => {
                    water_scene::island::build_rain_ground(wind, true, true)
                        .map(|(game, _, _, _)| game)
                }
                Settings::WetShore(wind) => {
                    water_scene::island::build_wet_shore(wind, true).map(|(game, _, _, _)| game)
                }
                Settings::River(wind) | Settings::Fall(wind) => {
                    let build = if matches!(settings, Settings::Fall(_)) {
                        water_scene::river::build_fall
                    } else {
                        water_scene::river::build
                    };
                    build(wind, true, directory).map(|scene| scene.game)
                }
                Settings::Channel(wind) => {
                    water_scene::channel::build(wind, true, true).map(|scene| scene.game)
                }
                Settings::Surf(wind) => {
                    water_scene::island::build_surf(wind, true).map(|(game, _, _, _)| game)
                }
                Settings::Floating(floating) => match floating.wake {
                    Some(wake) => water_scene::floating::build_wake(
                        floating.wind,
                        floating.lake,
                        floating.speed,
                        floating.heading,
                        wake.demo(draw_float),
                    )
                    .map(|scene| scene.game),
                    None => water_scene::floating::build(
                        floating.wind,
                        floating.lake,
                        floating.speed,
                        floating.heading,
                        floating.chase,
                    )
                    .map(|scene| scene.game),
                },
                Settings::OpticsSea(wind) => {
                    water_scene::build_optics_sea(wind, draw_float, true).map(|(game, _)| game)
                }
                Settings::OpticsShade(wind) => {
                    water_scene::build_optics_shade(wind, draw_float, true).map(|(game, _)| game)
                }
                Settings::OpenSea => {
                    water_scene::build_with_report(draw_float).map(|(game, _)| game)
                }
            };
            built
                .map(presentation)
                .map_err(thrum_app::sky::SkyBuildError::Scene)
        },
    );
}

fn run_water(
    config: thrum_app::Config,
    game: impl FnOnce() -> Result<thrum_app::sky::SkyGame, thrum_app::sky::SkyBuildError> + 'static,
) {
    #[cfg(target_os = "macos")]
    if let Some(path) = std::env::var_os(thrum_app::sky::REPLAY_VARIABLE) {
        return thrum_app::sky::run_replay(config.name, game, std::path::Path::new(&path));
    }
    #[cfg(target_os = "macos")]
    if let Some(output) = std::env::var_os("THRUM_WATER_CADENCE") {
        assert!(
            std::env::var_os("THRUM_CAPTURE_PNG").is_none(),
            "cadence is capture-off"
        );
        let qualification = thrum_app::WindowQualification {
            output: output.into(),
            control: "craft.speed",
            control_column: "speed_mps",
            // Observe 20 s of the held 12 m/s route, with time either side for matching.
            boundaries: [0.25, 1.0, 21.0, 22.0],
            refresh_measurement: Some(std::time::Duration::from_secs(20)),
            sample: None,
            accepted: f64::from,
            capture: false,
            gpu_timestamps: false,
            replace_surface: false,
        };
        let mut config = config;
        config.mac_frame_rate = Some(thrum_app::MacFrameRate::Full);
        thrum_app::run_with_qualification(config, qualification, game);
        return;
    }
    thrum_app::sky::run(config, game);
}

#[cfg(all(target_arch = "wasm32", feature = "browser-capture"))]
fn append_front(data: &js_sys::Array, frame: thrum_clouds::FrontReport) {
    data.push(&frame.extent[0].into());
    data.push(&frame.extent[1].into());
    data.push(&frame.quality.into());
    data.push(&frame.rain.into());
    data.push(&frame.streaks.into());
    data.push(
        &u32::try_from(frame.upload_bytes)
            .expect("bounded uploads")
            .into(),
    );
    data.push(
        &u32::try_from(frame.parcels)
            .expect("bounded parcels")
            .into(),
    );
}

// Only the fixed verification route reads these receipts. Normal play
// and the motion capture have no inspection callback.
#[cfg(all(target_arch = "wasm32", feature = "browser-capture"))]
fn observe_boat(weather: thrum_clouds::WeatherInput, report: water_scene::SharedReport) {
    let read = wasm_bindgen::closure::Closure::<dyn Fn() -> js_sys::Array>::new(move || {
        let data = js_sys::Array::new();
        append_front(&data, weather.front_report().expect("submitted front"));
        let report = report.lock().expect("water report");
        let rain = report.rain_impacts.expect("moving rain");
        let [fine, coarse] = report.rain_drops.expect("rain bands");
        for n in [
            rain.streaks,
            rain.splashes,
            rain.rings,
            fine,
            coarse,
            rain.moving_streaks,
            rain.moving_splashes,
            rain.intercepted,
        ] {
            data.push(&u32::try_from(n).expect("prepared rain budget").into());
        }
        data
    });
    js_sys::Reflect::set(
        &js_sys::global(),
        &"waterBoatFrame".into(),
        &read.into_js_value(),
    )
    .expect("launch readout");
}

#[cfg(all(target_arch = "wasm32", feature = "browser-capture"))]
fn observe_bank(scene: &water_scene::island::Storm) {
    let report = scene.report.clone();
    let tiles = scene.tiles.clone();
    let weather = scene.weather.clone();
    let read = wasm_bindgen::closure::Closure::<dyn Fn() -> js_sys::Array>::new(move || {
        let data = js_sys::Array::new();
        append_front(&data, weather.front_report().expect("submitted front"));
        let report = report.lock().expect("water report");
        let events = report.rain_impacts.expect("rain events");
        let [fine, coarse] = report.rain_drops.expect("rain bands");
        for n in [events.streaks, events.splashes, events.rings, fine, coarse] {
            data.push(&u32::try_from(n).expect("prepared rain budget").into());
        }
        let field = tiles.lock().expect("rain tiles");
        let receipt = field.receipt();
        for mass in [
            receipt.incident,
            receipt.roofs,
            receipt.walls,
            receipt.puddles,
            receipt.external_reservoir,
            receipt.balance_error(),
        ] {
            data.push(&mass.into());
        }
        data
    });
    js_sys::Reflect::set(
        &js_sys::global(),
        &"waterBankFrame".into(),
        &read.into_js_value(),
    )
    .expect("lake shower readout");
}

// The fixed-clock driver has one submission in flight. It reads this
// receipt after each image and before advancing to the next tick.
// Ordinary play and the cadence benchmark never install this callback.
#[cfg(all(target_arch = "wasm32", feature = "browser-capture"))]
fn observe_front(input: Option<thrum_clouds::WeatherInput>) {
    let read = wasm_bindgen::closure::Closure::<dyn Fn() -> js_sys::Array>::new(move || {
        let data = js_sys::Array::new();
        if let Some(weather) = &input {
            let frame = weather.front_report().expect("submitted front");
            append_front(&data, frame);
            if let Some(peak) = frame.ground_peak {
                data.push(&peak.into());
                data.push(
                    &u32::try_from(frame.air_wakes)
                        .expect("bounded air history")
                        .into(),
                );
            }
        }
        data
    });
    js_sys::Reflect::set(
        &js_sys::global(),
        &"waterWeatherFrame".into(),
        &read.into_js_value(),
    )
    .expect("weather frame readout");
}

// In the capture build, read the contribution's own immutable report
// once after the run. No WebGPU encoder hooks or per-frame JS calls.
#[cfg(all(target_arch = "wasm32", feature = "browser-capture"))]
fn expose_weather(input: Option<thrum_clouds::WeatherInput>, report: water_scene::SharedReport) {
    let read = wasm_bindgen::closure::Closure::once_into_js(move || {
        let data = js_sys::Array::new();
        if let Some(weather) = input {
            let frame = weather.front_report().expect("submitted front");
            let resources = js_sys::Array::new();
            for (name, bytes) in weather.resource_bytes() {
                let row = js_sys::Array::new();
                row.push(&name.into());
                row.push(
                    &u32::try_from(bytes)
                        .expect("single front allocation fits u32")
                        .into(),
                );
                resources.push(&row);
            }
            data.push(&resources);
            append_front(&data, frame);
        }
        let reply = js_sys::Array::new();
        reply.push(&data);
        if let Some(q) = report.lock().expect("water report").quality.as_ref() {
            reply.push(&q.asked.to_string().into());
            reply.push(&q.runs.to_string().into());
        }
        reply
    });
    js_sys::Reflect::set(&js_sys::global(), &"waterWeatherReport".into(), &read)
        .expect("weather readout");
}

fn passage() -> Option<water_scene::clouds::passage::Passage> {
    use water_scene::clouds::passage::{Passage, VARIABLE};
    #[cfg(not(target_arch = "wasm32"))]
    let name = std::env::var(VARIABLE).ok();
    #[cfg(target_arch = "wasm32")]
    let name = page_query()
        .trim_start_matches('?')
        .split('&')
        .find_map(|part| part.strip_prefix("passage=").map(str::to_owned));
    name.map(|value| {
        value
            .parse::<Passage>()
            .unwrap_or_else(|e| panic!("{VARIABLE} {e}"))
    })
}

fn presentation(game: thrum_app::sky::SkyGame) -> thrum_app::sky::SkyGame {
    #[cfg(target_os = "macos")]
    if std::env::var("THRUM_WATER_PRESENTATION").as_deref() == Ok("recipe") {
        return game.with_apple_quality_governor();
    }
    game
}

#[cfg(not(target_arch = "wasm32"))]
fn draw_float(_settings: Settings) -> bool {
    std::env::var_os(thrum_app::sky::STORE_VARIABLE).is_some()
}

#[cfg(target_arch = "wasm32")]
fn draw_float(settings: Settings) -> bool {
    !(cfg!(feature = "browser-capture")
        && matches!(settings, Settings::OpticsSea(_))
        && page_query()
            .trim_start_matches('?')
            .split('&')
            .any(|parameter| parameter == "body-markers=off"))
}

/// What solves a river ahead of time, in place of opening the scene.
#[cfg(not(target_arch = "wasm32"))]
const ARGUMENTS: &[Argument] = &[
    Argument {
        name: "--prepare-rivers",
        value: "<folder>",
        says: "Solve both island rivers into this folder and print their keys. Opens no window.",
    },
    Argument {
        name: "--prepare-fall-river",
        value: "<folder>",
        says: "Solve the waterfall's river into this folder and print its key. Opens no window.",
    },
    Argument {
        name: "--prepare-alder",
        value: "<folder>",
        says: "Solve the Alder valley's river into this folder and print its key. Opens no window.",
    },
];

/// Solve the river that the program was started for, if it was. The scene's own runner refuses
/// what is no argument of this program.
#[cfg(not(target_arch = "wasm32"))]
fn prepare_rivers() -> bool {
    let given = std::env::args_os().skip(1);
    let read = arguments::read("water-scene", ARGUMENTS, &[], given);
    let Some((name, folder)) = read.ok().and_then(|given| given.into_iter().next()) else {
        return false;
    };
    let folder = std::path::Path::new(&folder);
    prepare_river_files(match name {
        "--prepare-rivers" => water_scene::river::prepare_files(folder).map(Vec::from),
        "--prepare-fall-river" => {
            water_scene::river::prepare_fall_file(folder).map(|key| vec![key])
        }
        _ => water_scene::river::prepare_alder_file(folder).map(|key| vec![key]),
    });
    true
}

#[cfg(not(target_arch = "wasm32"))]
#[expect(
    clippy::print_stderr,
    clippy::print_stdout,
    reason = "native packaging commands return key lines and errors"
)]
fn prepare_river_files(files: Result<Vec<String>, Box<dyn std::error::Error>>) {
    match files {
        Ok(keys) => {
            for key in keys {
                println!("{key}");
            }
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn settings() -> Settings {
    Settings::from_variables(|name| std::env::var(name).ok())
}

#[cfg(target_arch = "wasm32")]
fn settings() -> Settings {
    Settings::from_query(&page_query())
}

#[cfg(not(target_arch = "wasm32"))]
fn quality() -> thrum_water::quality::Selection {
    water_scene::settings::quality_from_variables(|name| std::env::var(name).ok())
        .expect("THRUM_WATER_QUALITY names a preset or setting=level pairs")
}

#[cfg(target_arch = "wasm32")]
fn quality() -> thrum_water::quality::Selection {
    water_scene::settings::quality_from_query(&page_query())
        .expect("quality= names a preset or setting=level pairs")
}

#[cfg(not(target_arch = "wasm32"))]
fn weather() -> Option<water_scene::clouds::Selection> {
    water_scene::clouds::Selection::from_variables(|name| std::env::var(name).ok())
}

#[cfg(target_arch = "wasm32")]
fn weather() -> Option<water_scene::clouds::Selection> {
    water_scene::clouds::Selection::from_query(&page_query())
}

#[cfg(not(target_arch = "wasm32"))]
fn clouds_enabled() -> bool {
    std::env::var_os("THRUM_WATER_CLOUD_CONTROL").is_none()
}

#[cfg(target_arch = "wasm32")]
fn clouds_enabled() -> bool {
    !page_query()
        .trim_start_matches('?')
        .split('&')
        .any(|parameter| parameter == "cloud-control=off")
}

#[cfg(target_arch = "wasm32")]
fn page_query() -> String {
    js_sys::Reflect::get(&js_sys::global(), &"location".into())
        .and_then(|location| js_sys::Reflect::get(&location, &"search".into()))
        .ok()
        .and_then(|search| search.as_string())
        .unwrap_or_default()
}

#[cfg(target_arch = "wasm32")]
fn lens_probe() -> Option<(&'static str, bool, bool)> {
    let query = page_query();
    let params = |key| {
        query
            .trim_start_matches('?')
            .split('&')
            .filter_map(|part| part.split_once('='))
            .find_map(|(name, value)| (name == key).then_some(value))
    };
    let name = params("lens")?;
    let name = water_scene::lens_probe::NAMES
        .into_iter()
        .chain([
            "sea",
            "short-trough",
            "mapped-trough",
            "trade-admission",
            "carried-crest",
            "carried-gain",
            "carried-weight",
            "trough-wet",
            "impact",
        ])
        .find(|&known| name == known)?;
    match params("arm")? {
        "baseline" => Some((name, false, false)),
        "split" => Some((name, true, false)),
        "dry-baseline" if name == "mapped-trough" => Some((name, false, true)),
        "dry"
            if matches!(
                name,
                "sea" | "short-trough" | "mapped-trough" | "trade-admission"
            ) =>
        {
            Some((name, true, true))
        }
        _ => None,
    }
}
