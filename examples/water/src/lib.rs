//! Game content and controls for the water example. The engine contains no sea preset.
pub mod channel;
pub mod clouds;
pub mod floating;
pub mod island;
#[doc(hidden)]
pub mod lens_probe;
mod live_wind;
#[cfg(target_arch = "wasm32")]
pub use live_wind::prepare_water_forcing;
pub mod quality;
pub mod river;
pub mod settings;
pub mod shore;
use std::{
    error::Error,
    sync::{Arc, Mutex},
    time::Duration,
};
use thrum_app::sky::{Camera, Controls, CookedMaterial, Display, Look, MeshPlacement, SkyGame};
use thrum_sea_model::{Forcing, Spectrum, Swell};
use thrum_water::{Profile, Water};
use thrum_water_model::{Bed, Body, BodyKind, Map, Stage};

/// The scene's map, shared with its stage control.
pub type SharedMap = Arc<Mutex<Map>>;
/// Preparation-only diagnostics retained after attaching the contribution.
pub type SharedReport = Arc<Mutex<thrum_water::WaterReport>>;

/// Authored inspection focus, on the actual long swell and wind-crest train.
pub const CAMERA_FOCUS: [f32; 2] = [132.0, 32.0];
/// Vertical field of view for the open-sea camera.
pub const CAMERA_FOV_DEGREES: f32 = 75.0;
/// Vertical drop over the camera's 100 m forward look vector (about 18 degrees).
pub const CAMERA_LOOK_DROP: f32 = 32.5;

/// Position the orbiting inspection camera at its height and compass bearing.
pub fn camera_position(height: f32, bearing_degrees: f32) -> [f32; 3] {
    let bearing = bearing_degrees.to_radians();
    let radius = 24.0 + (height - 2.0) * (16.0 / 38.0);
    [
        CAMERA_FOCUS[0] - bearing.sin() * radius,
        height,
        CAMERA_FOCUS[1] + bearing.cos() * radius,
    ]
}

/// The example's exposed trade wind and longer swell.
pub fn forcing() -> Forcing {
    Forcing {
        wind_speed: 8.0,
        wind_direction: 0.0,
        fetch: 100_000.0,
        swells: vec![Swell {
            significant_height: 2.5,
            wavelength: 200.0,
            direction: 0.25,
        }],
    }
}
/// This example's seawater and bounded long-wave deformation settings.
pub fn profile(spectrum: &Spectrum) -> Profile {
    let steepness =
        thrum_sea_model::contraction_bound(&spectrum.long, 1.0).unwrap_or(f64::INFINITY);
    let mut profile = Profile {
        deep_scatter: [0.004, 0.035, 0.065],
        ..Profile::default()
    };
    profile.waves.choppiness = (0.85 / steepness).min(4.0);
    profile
}
pub(crate) fn wind_inspection_profile(spectrum: &Spectrum) -> Profile {
    Profile {
        smallest_force_wavelength_m: Some(0.30),
        ..profile(spectrum)
    }
}

/// The scene's sea declaration. The empty bed is far below any wave.
/// # Errors
/// Returns invalid authored map or spectrum input.
pub fn water() -> Result<(Water, SharedMap), Box<dyn Error>> {
    open_water(&forcing(), false)
}

/// The paired open-sea contribution with scene optics enabled for a capture rebuild.
///
/// # Errors
/// Reports invalid sea forcing or water preparation data.
#[cfg(any(not(target_arch = "wasm32"), feature = "browser-capture"))]
pub fn water_with_scene_optics() -> Result<Water, Box<dyn Error>> {
    open_water(&forcing(), true).map(|(water, _)| water)
}

fn open_water(forcing: &Forcing, optics: bool) -> Result<(Water, SharedMap), Box<dyn Error>> {
    let spectrum = Spectrum::build(forcing)?;
    open_water_with_spectrum(forcing, spectrum, optics, false)
}

fn open_water_with_spectrum(
    forcing: &Forcing,
    spectrum: Spectrum,
    optics: bool,
    whitewater: bool,
) -> Result<(Water, SharedMap), Box<dyn Error>> {
    let map = Map::prepare(
        Bed::new([-1.0; 2], 2.0, [2, 2], vec![-1000.0; 4]).map_err(|e| format!("{e:?}"))?,
        vec![Body {
            name: "Trade sea".into(),
            kind: BodyKind::Sea,
            level: 0.0,
            stage: Stage {
                min: -2.0,
                max: 4.0,
                value: 0.0,
            },
            fetch: forcing.fetch,
            gains: [1.0; 4],
        }],
        thrum_water_model::Profile {
            margin_height: 2.0,
            swash_ratio: 0.7,
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    let map = Arc::new(Mutex::new(map));
    let mut profile = if whitewater {
        wind_inspection_profile(&spectrum)
    } else {
        profile(&spectrum)
    };
    profile.optics = optics.then(thrum_water::Optics::default);
    let water = if whitewater {
        let mut water = Water::mapped(Arc::clone(&map), spectrum, profile)?
            .with_quality(quality::launch())
            .with_caustic_projection(quality::projection());
        water.enable_foam([0.0; 2])?;
        water
    } else {
        Water::new(Arc::clone(&map), 0, spectrum, profile)?
            .with_quality(quality::launch())
            .with_caustic_projection(quality::projection())
    };
    Ok((water, map))
}
/// Build the running scene with a 60 Hz world and Sun controls.
/// # Errors
/// Returns invalid controls, water declarations or clock settings.
pub fn build() -> Result<SkyGame, Box<dyn Error>> {
    build_with_report(false).map(|(game, _)| game)
}
/// Build the same scene with a preparation report for cost diagnostics.
/// # Errors
/// Returns the same authored-data failures as `build`.
/// # Panics
/// Panics if the scene's map lock is poisoned or its bounded stage control is rejected.
pub fn build_with_report(draw_float: bool) -> Result<(SkyGame, SharedReport), Box<dyn Error>> {
    build_paired(draw_float, true)
}
/// Build one arm of the paired scene: only the water contribution differs.
/// # Errors
/// Returns the same authored-data failures as `build`.
/// # Panics
/// Panics if the scene's map lock is poisoned or its bounded stage control is rejected.
pub fn build_paired(
    draw_float: bool,
    draw_water: bool,
) -> Result<(SkyGame, SharedReport), Box<dyn Error>> {
    build_open_sea(draw_float, draw_water, None, None)
}

/// Run the open-sea optics route in a selected wind.
/// # Errors
/// Propagates the scene and camera configuration errors.
pub fn build_optics_sea(
    wind: island::Wind,
    draw_float: bool,
    draw_water: bool,
) -> Result<(SkyGame, SharedReport), Box<dyn Error>> {
    build_open_sea(draw_float, draw_water, Some(wind), None)
}

/// Open sea with a labelled, authored cloud-shade edge across the calibration float.
/// # Errors
/// Propagates scene creation and the optical-depth provider's validation errors.
pub fn build_optics_shade(
    wind: island::Wind,
    draw_float: bool,
    draw_water: bool,
) -> Result<(SkyGame, SharedReport), Box<dyn Error>> {
    let (game, report) = build_optics_sea(wind, draw_float, draw_water)?;
    let field = thrum_render::atmosphere::SunOpticalDepth::new(
        [2, 128],
        &(0..128)
            .flat_map(|y| {
                let shade = if y < 64 { std::f32::consts::LN_2 } else { 0.0 };
                [shade; 2]
            })
            .collect::<Vec<_>>(),
        63.0,
        [-1000.0, -96.0, 1000.0, 160.0],
        0.02,
        1,
    )?;
    Ok((game.with_sun_optical_depth(field), report))
}

fn sea_pitch(
    controls: &mut Controls,
    clouds: Option<clouds::Selection>,
    drop: f32,
) -> Result<thrum_app::sky::Slider, Box<dyn Error>> {
    let limits = match clouds {
        Some(sky) if sky.front() => -55.0..=85.0,
        Some(_) => -55.0..=0.0,
        None => -89.99..=0.0,
    };
    Ok(controls
        .slider("camera.pitch", "Camera pitch", limits)
        .default(-drop.atan2(100.0).to_degrees())
        .display(Display::plain(1, "°"))
        .add()?)
}

pub(crate) fn build_open_sea(
    draw_float: bool,
    draw_water: bool,
    wind: Option<island::Wind>,
    clouds: Option<clouds::Selection>,
) -> Result<(SkyGame, SharedReport), Box<dyn Error>> {
    let mut controls = Controls::new();
    let front = clouds.is_some_and(clouds::Selection::front);
    let sun = controls
        .slider("sun.elevation", "Sun elevation", -25.0..=80.0)
        .default(clouds.map_or(60.0, clouds::Selection::sun))
        .display(Display::plain(1, "°"))
        .add()?;
    let azimuth = controls
        .slider("sun.azimuth", "Sun azimuth", 0.0..=360.0)
        .default(if front { 58.0 } else { 90.0 })
        .add()?;
    let solar_time = settings::solar_time(&mut controls)?;
    let height = controls
        .slider("camera.height", "Camera height", 1.0..=40.0)
        .default(clouds.map_or(2.0, clouds::Selection::height))
        .add()?;
    let bearing = controls
        .slider("camera.bearing", "Camera bearing", 0.0..=360.0)
        .default(if front { 0.0 } else { 90.0 })
        .add()?;
    let (initial_drop, fov) = match (clouds, wind) {
        (Some(_), _) if front => (-12.0, 72.0),
        (Some(selection), _) => (if selection.low_sun { 12.0 } else { 23.0 }, 100.0),
        (None, Some(_)) => (65.0, CAMERA_FOV_DEGREES),
        (None, None) => (CAMERA_LOOK_DROP, CAMERA_FOV_DEGREES),
    };
    let pitch = wind
        .map(|_| sea_pitch(&mut controls, clouds, initial_drop))
        .transpose()?;
    let vertical_offset = wind
        .filter(|_| clouds.is_none())
        .map(|_| {
            controls
                .slider(
                    "camera.vertical_offset",
                    "Camera vertical offset",
                    -8.0..=12.0,
                )
                .display(Display::plain(3, "m"))
                .default(0.0)
                .add()
        })
        .transpose()?;
    let stage = controls
        .slider("sea.stage", "Sea stage", -2.0..=4.0)
        .default(0.0)
        .add()?;
    let (water, map, live) = if let Some(wind) = wind.filter(|_| draw_water && clouds.is_none()) {
        let forcing = wind.forcing();
        let spectrum = Spectrum::build(&forcing)?;
        let initial = live_wind::PreparedTarget::new(
            live_wind::Route::OpenSea,
            live_wind::Target::Named(wind),
            &forcing,
            spectrum.clone(),
        )?;
        let (water, map) = open_water_with_spectrum(&forcing, spectrum, true, true)?;
        let overlay = thrum_water::OverlaySelection::default();
        let controls = live_wind::WindControls::declare(
            &mut controls,
            wind,
            live_wind::Route::OpenSea,
            overlay.clone(),
        )?;
        let field = Arc::new(Mutex::new(None));
        let water = water
            .with_live_waves(Arc::clone(&field))?
            .with_field_overlay(overlay);
        (water, map, Some((controls, wind, initial, field)))
    } else {
        let (water, map) = match wind {
            Some(wind) => open_water(&wind.forcing(), true)?,
            None => water()?,
        };
        (water, map, None)
    };
    let stage_map = live.is_none().then(|| Arc::clone(&map));
    let offset =
        glam::Vec3::from_array(clouds.map_or([0.0; 3], clouds::Selection::open_sea_offset));
    let sea_camera_position = move |height, bearing| {
        let eye = camera_position(height, bearing);
        if clouds.is_some() {
            (glam::Vec3::from_array(eye) + offset).to_array()
        } else {
            eye
        }
    };
    let fleet = [
        ([CAMERA_FOCUS[0] - 12.0, -0.4, CAMERA_FOCUS[1]], 3.0),
        ([CAMERA_FOCUS[0] - 11.0, -0.5, CAMERA_FOCUS[1] - 2.6], 0.70),
        ([CAMERA_FOCUS[0] - 9.0, -2.0, CAMERA_FOCUS[1] + 2.2], 1.05),
    ]
    .map(|(centre, scale)| {
        if clouds.is_some() {
            ((glam::Vec3::from_array(centre) + offset).to_array(), scale)
        } else {
            (centre, scale)
        }
    });
    let floats = &fleet[..if wind.is_some() { 3 } else { 1 }];
    if draw_float && wind.is_some() {
        let bounds: Vec<_> = floats
            .iter()
            .map(|&(centre, scale)| {
                let p = glam::Vec3::from_array(centre);
                let r = scale * 0.5;
                thrum_water::BodyBounds::new((p - r).to_array(), (p + r).to_array())
                    .expect("float bounds")
            })
            .collect();
        water.optics_bodies().publish(&bounds);
    }
    let report = water.report();
    let game = SkyGame::new(
        controls,
        Camera::look_at(
            sea_camera_position(2.0, 90.0),
            [
                sea_camera_position(2.0, 90.0)[0] + 100.0,
                2.0 - initial_drop,
                sea_camera_position(2.0, 90.0)[2],
            ],
            fov,
        ),
        move |c, sky| {
            sky.exposure_compensation_ev = 0.7;
            sky.temporal_inputs = true;
            sky.sun_elevation_degrees = c.get(sun);
            sky.sun_azimuth_degrees = c.get(azimuth);
            solar_time(c, sky);
            let angle = c.get(bearing).to_radians();
            let h = c.get(height);
            let mut eye = sea_camera_position(h, c.get(bearing));
            let lift = vertical_offset.map_or(0.0, |offset| c.get(offset));
            eye[1] += lift;
            let look_drop = pitch.map_or(CAMERA_LOOK_DROP, |pitch| {
                -100.0 * c.get(pitch).to_radians().tan()
            });
            sky.camera = Camera::look_at(
                eye,
                [
                    eye[0] + angle.sin() * 100.0,
                    h + lift - look_drop,
                    eye[2] - angle.cos() * 100.0,
                ],
                fov,
            );
            if let Some(map) = &stage_map {
                map.lock()
                    .expect("scene map")
                    .set_stage(0, f64::from(c.get(stage)))
                    .expect("bounded stage control");
            }
        },
    )
    .with_look(Look::reference())
    .with_ground(None)
    .with_temporal_sampling(cfg!(target_arch = "wasm32"))
    .with_tick_duration(Duration::from_secs_f64(1.0 / 60.0))?;
    let game = if let Some((controls, wind, initial, field)) = live {
        live_wind::install(game, controls, (stage, None), wind, initial, field, map)?
    } else {
        game
    };
    let game = if wind.is_some() {
        game.with_nightglow()
    } else {
        game
    };
    let game = if draw_water {
        game.with_contribution(Box::new(water), || thrum_app::sky::ContentStatus::Drawn(1))
    } else {
        game
    };
    if draw_float {
        Ok((
            game.with_meshes(
                floats
                    .iter()
                    .map(|&(centre, scale)| {
                        MeshPlacement::new("meshes/float", "textures/white")
                            .at(centre)
                            .scale(scale)
                            .material(CookedMaterial {
                                base_colour: [0.18, 0.18, 0.18, 1.0],
                                roughness: 0.8,
                                metalness: 0.0,
                            })
                    })
                    .collect(),
            )?,
            report,
        ))
    } else {
        Ok((game, report))
    }
}
