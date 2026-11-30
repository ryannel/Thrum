use super::{
    Wind, island_material, placements, prepare_island_map_at, surf_spectrum, surf_water_profile,
};
use crate::{
    SharedMap, SharedReport,
    live_wind::{
        self, ForcingCapture, ForcingRecording, HIGH_LAKE_STATION, PreparedTarget, Route, Run,
        SharedField, Target, WindControls,
    },
};
use std::{
    error::Error,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use thrum_app::sky::{Camera, ContentStatus, Controls, CookedMaterial, MeshPlacement, SkyGame};
use thrum_sea_model::{Forcing, LongWaves, Spectrum};
use thrum_water::{Optics, OverlaySelection, Water};
use thrum_water_model::{Field, Stage};

// Keep the inspection camera in the sky shell's altitude range while retaining
// the island's relative sea, seabed and camera elevations.
const SEA_LEVEL: f32 = 16.0;
const DEEP_SEA_LEVEL: f32 = 26.0;
const LAKE_LEVEL: f32 = 12.0;
const POND_LEVEL: f32 = 10.6;
const HIGH_LAKE_STAGE: f32 = 2.75;
const STEP_SECONDS: f64 = 1.0 / 60.0;
const ADAPTATION_SHARE: f64 = 0.55;
const SURFACE_TRANSMISSION: f64 = 0.96;

/// An island waterline the inspection camera can cross.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiveSite {
    /// The deep part of the sheltered island lake.
    Lake,
    /// The sheltered lake at a stage deep enough for the 5 m view.
    HighLake,
    /// The sheltered pond, viewed through its shallow surface.
    Pond,
    /// The exposed sea over the offshore shelf.
    Sea,
    /// Deep water off the southwest side of the island.
    DeepSea,
    /// The seaward side of the beach's swash.
    Swash,
}

impl DiveSite {
    /// The location name used by the scene query and capture receipts.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Lake => "lake",
            Self::HighLake => "lake-high-stage",
            Self::Pond => "pond",
            Self::Sea => "sea",
            Self::DeepSea => "deep-sea",
            Self::Swash => "swash",
        }
    }

    /// The distance above and below mean water used in the crossing.
    #[must_use]
    pub const fn crossing_depth(self) -> f64 {
        match self {
            Self::Lake | Self::HighLake | Self::Sea | Self::DeepSea => 0.6,
            Self::Swash | Self::Pond => 0.35,
        }
    }
}

fn camera([x, level, z]: [f32; 3], depth: f32, pitch: f32, bearing: f32, fov: f32) -> Camera {
    let y = level - depth;
    let (rise, forward) = pitch.to_radians().sin_cos();
    let (east, south) = bearing.to_radians().sin_cos();
    Camera::look_at(
        [x, y, z],
        [
            x + 10.0 * forward * east,
            y + 10.0 * rise,
            z - 10.0 * forward * south,
        ],
        fov,
    )
}

fn dive_wind(wind: Wind, site: DiveSite, craft: bool) -> Wind {
    if matches!(site, DiveSite::Lake | DiveSite::HighLake) && craft && wind == Wind::Trade {
        // Strong Trade provides breaking crests after the lake's fetch attenuation.
        Wind::Strong
    } else {
        wind
    }
}

fn dive_forcing(wind: Wind, site: DiveSite, craft: bool) -> Forcing {
    if site == DiveSite::Swash {
        wind.surf_forcing()
    } else if site == DiveSite::Lake {
        dive_wind(wind, site, craft).forcing()
    } else {
        Target::Named(wind).forcing(dive_route(site, craft))
    }
}

fn dive_route(site: DiveSite, craft: bool) -> Route {
    if site == DiveSite::HighLake && craft {
        Route::HighLakeCraft
    } else {
        Route::OpenSea
    }
}

fn dive_spectrum(
    wind: Wind,
    site: DiveSite,
    craft: bool,
    forcing: &Forcing,
) -> Result<Spectrum, Box<dyn Error>> {
    if site == DiveSite::Swash {
        return Ok(surf_spectrum(wind, forcing)?);
    }
    Ok(dive_route(site, craft).spectrum(Target::Named(wind), forcing)?)
}

fn dive_map(
    wind: Wind,
    site: DiveSite,
    craft: bool,
    forcing: &Forcing,
    spectrum: &Spectrum,
    vertical_offset: f32,
) -> Result<thrum_water_model::Map, Box<dyn Error>> {
    let lake_stage = (site == DiveSite::HighLake).then_some(Stage {
        min: if craft {
            0.0
        } else {
            f64::from(HIGH_LAKE_STAGE)
        },
        max: f64::from(HIGH_LAKE_STAGE),
        value: f64::from(HIGH_LAKE_STAGE),
    });
    let mut map = prepare_island_map_at(
        forcing,
        (site == DiveSite::Swash).then_some(true),
        None,
        f64::from(vertical_offset),
        lake_stage,
    )?;
    if let Some(shelter) = dive_route(site, craft)
        .shelter(Target::Named(wind), forcing, spectrum)
        .map_err(|error| format!("{error:?}"))?
    {
        for (body, energies) in (1..).zip(shelter) {
            map.set_wave_gains(body, energies.gains())
                .map_err(|error| format!("{error:?}"))?;
        }
    }
    Ok(map)
}

/// An inspection camera that can cross the selected waterline.
/// # Errors
/// Returns invalid map, spectrum, control or cooked asset declarations.
pub fn build_dive(
    wind: Wind,
    site: DiveSite,
    draw_water: bool,
) -> Result<(SkyGame, SharedReport), Box<dyn Error>> {
    build(wind, site, draw_water, true, true, DiveGeometry::Cooked)
}

/// Run the high-lake controls and craft without the cooked terrain draw.
/// # Errors
/// Returns invalid map, spectrum, or control declarations.
#[doc(hidden)]
pub fn build_dive_controls(wind: Wind) -> Result<(SkyGame, SharedReport), Box<dyn Error>> {
    controls_dive(wind, Run::Live(None))
}

/// Run the high-lake controls with a recorder for their admitted physical edits.
/// # Errors
/// Returns invalid scene preparation or control declarations.
#[doc(hidden)]
pub fn record_dive_controls(
    wind: Wind,
) -> Result<(SkyGame, SharedReport, ForcingCapture), Box<dyn Error>> {
    let capture = ForcingCapture::high_lake();
    let (game, report) = controls_dive(wind, Run::Live(Some(capture.clone())))?;
    Ok((game, report, capture))
}

/// Record the controls with precomputed named targets and tick-scheduled preparation.
/// The delays apply to the first three jobs that actually start.
/// # Errors
/// Returns invalid target or scene preparation.
#[doc(hidden)]
pub fn record_dive_preparation(
    wind: Wind,
    delays: [u64; 3],
) -> Result<(SkyGame, SharedReport, ForcingCapture), Box<dyn Error>> {
    let capture = ForcingCapture::high_lake();
    let (game, report) = controls_dive(wind, Run::Scheduled(capture.clone(), delays))?;
    Ok((game, report, capture))
}

/// Run the same high-lake scene using a recording as its only physical input.
/// # Errors
/// Refuses an invalid recording, an incompatible startup wind or a scene preparation failure.
#[doc(hidden)]
pub fn replay_dive_controls(
    wind: Wind,
    recording: ForcingRecording,
) -> Result<(SkyGame, SharedReport, ForcingCapture), Box<dyn Error>> {
    let capture = ForcingCapture::high_lake();
    let (game, report) = controls_dive(wind, Run::Replay(recording, capture.clone()))?;
    Ok((game, report, capture))
}

fn controls_dive(wind: Wind, run: Run) -> Result<(SkyGame, SharedReport), Box<dyn Error>> {
    build(
        wind,
        DiveSite::HighLake,
        true,
        true,
        false,
        DiveGeometry::CraftOnly(run),
    )
}

/// The unchanged opaque scene used by the paired above-water cost record.
/// # Errors
/// Returns invalid map, spectrum, control or cooked asset declarations.
pub fn build_dive_cost(
    wind: Wind,
    site: DiveSite,
) -> Result<(SkyGame, SharedReport), Box<dyn Error>> {
    build(wind, site, true, false, false, DiveGeometry::Cooked)
}

/// Paired cost arm with the ordinary craft, optics and identical camera route.
/// # Errors
/// Returns invalid scene inputs and unavailable cooked assets.
pub fn build_dive_light_cost(
    wind: Wind,
    site: DiveSite,
    under_light: bool,
) -> Result<(SkyGame, SharedReport), Box<dyn Error>> {
    build(wind, site, true, true, under_light, DiveGeometry::Cooked)
}

/// The sea or lake under an authored opaque cloud-shade patch.
/// # Errors
/// Propagates scene preparation and the optical-depth field's validation errors.
pub fn build_dive_shade(
    wind: Wind,
    site: DiveSite,
) -> Result<(SkyGame, SharedReport), Box<dyn Error>> {
    let (game, report) = build_dive(wind, site, true)?;
    let shade = thrum_render::atmosphere::SunOpticalDepth::new(
        [2, 2],
        &[16.0; 4],
        100.0,
        [-4096.0, -4096.0, 4096.0, 4096.0],
        0.02,
        1,
    )?;
    Ok((game.with_sun_optical_depth(shade), report))
}

enum DiveGeometry {
    Cooked,
    CraftOnly(Run),
}

fn build(
    wind: Wind,
    site: DiveSite,
    draw_water: bool,
    draw_craft: bool,
    under_light: bool,
    geometry: DiveGeometry,
) -> Result<(SkyGame, SharedReport), Box<dyn Error>> {
    let (terrain, run) = match geometry {
        DiveGeometry::Cooked => (true, Run::Live(None)),
        DiveGeometry::CraftOnly(run) => (false, run),
    };
    let station = run.capture();
    let (eye_at_surface, vertical_offset, initial_depth, max_depth) = match site {
        DiveSite::Lake => ([183.0, LAKE_LEVEL, 5.0], 0.0, 1.0, 3.4),
        DiveSite::HighLake => (
            [
                HIGH_LAKE_STATION[0],
                LAKE_LEVEL + HIGH_LAKE_STAGE,
                HIGH_LAKE_STATION[1],
            ],
            0.0,
            1.0,
            5.3,
        ),
        DiveSite::Pond => ([104.0, POND_LEVEL, 93.0], 0.0, -2.0, 0.4),
        DiveSite::Sea => ([-293.0, SEA_LEVEL, 20.0], SEA_LEVEL, 1.0, 10.0),
        DiveSite::DeepSea => ([-300.0, DEEP_SEA_LEVEL, 190.0], DEEP_SEA_LEVEL, 1.0, 20.0),
        DiveSite::Swash => ([-112.0, SEA_LEVEL, 0.0], SEA_LEVEL, 0.1, 0.4),
    };
    let surf = site == DiveSite::Swash;
    let lake = matches!(site, DiveSite::Lake | DiveSite::HighLake);
    let forcing = dive_forcing(wind, site, draw_craft);
    let spectrum = dive_spectrum(wind, site, draw_craft, &forcing)?;
    let map = dive_map(wind, site, draw_craft, &forcing, &spectrum, vertical_offset)?;
    if matches!(site, DiveSite::HighLake | DiveSite::DeepSea) {
        let [x, level, z] = eye_at_surface.map(f64::from);
        let sample = map
            .sample([x, z])
            .ok_or("deep dive inspection has no water body")?;
        let bed = sample
            .bed
            .ok_or("deep dive inspection has no surveyed bed")?;
        if (sample.row.level - level).abs() > 0.001 || level - bed <= f64::from(max_depth) {
            return Err("deep dive inspection camera must clear the surveyed bed".into());
        }
    }
    let map = Arc::new(Mutex::new(map));
    let mut profile = if surf {
        surf_water_profile(&spectrum)
    } else {
        crate::wind_inspection_profile(&spectrum)
    };
    let mut optics = if draw_craft && matches!(site, DiveSite::Sea | DiveSite::DeepSea) {
        // The shelf and offshore station share one clear-sea water type.
        Optics {
            extinction: [0.37, 0.105, 0.054],
            downwelling: [0.22, 0.075, 0.042],
            ..Optics::default()
        }
    } else {
        Optics::default()
    };
    if lake {
        optics = Optics {
            extinction: [0.37, 0.18, 0.25],
            downwelling: [0.24, 0.12, 0.16],
            reflection_reach: 48.0,
            ..Optics::default()
        };
        profile.deep_scatter = [0.017, 0.049, 0.026];
    }
    profile.optics = terrain.then_some(optics);
    profile.underwater = terrain;
    profile.caustics = under_light;
    profile.shafts = under_light;
    if station.is_some() {
        profile.query = Some(thrum_water::query::QueryLimits {
            points: 1,
            max_age: 8,
        });
    }
    let meter_field = if draw_water && under_light {
        let [outer, middle, inner] = &spectrum.cascades;
        Some(Field {
            layers: [
                LongWaves::new(spectrum.long.clone(), profile.waves.choppiness)?,
                LongWaves::new(outer.components().to_vec(), 0.0)?,
                LongWaves::new(middle.components().to_vec(), 0.0)?,
                LongWaves::new(inner.components().to_vec(), 0.0)?,
            ],
        })
    } else {
        None
    };
    let route = dive_route(site, draw_craft);
    let live = (draw_water && route == Route::HighLakeCraft)
        .then(|| {
            let target =
                PreparedTarget::new(route, Target::Named(wind), &forcing, spectrum.clone())?;
            Ok::<_, Box<dyn Error>>((
                wind,
                target,
                Arc::new(Mutex::new(None)),
                OverlaySelection::default(),
            ))
        })
        .transpose()?;
    let mut water = Water::mapped(Arc::clone(&map), spectrum, profile)?;
    if let Some((_, _, field, overlay)) = &live {
        water = water
            .with_live_waves(Arc::clone(field))?
            .with_field_overlay(overlay.clone());
    }
    if live.is_some() || (wind != Wind::Calm && (!lake || draw_craft)) {
        water.enable_foam(dive_wind(wind, site, draw_craft).velocity())?;
    }
    let report = water.report();
    #[cfg(target_arch = "wasm32")]
    let read_live = live.is_some();
    let game = dive_camera_game(
        eye_at_surface,
        initial_depth,
        max_depth,
        &map,
        meter_field,
        optics,
        live.map(|(wind, target, field, overlay)| (wind, target, field, overlay, run)),
    )?;
    #[cfg(target_arch = "wasm32")]
    let game = if read_live {
        live_wind::with_lake_readout(game, Arc::clone(&report))
    } else {
        game
    };
    let [x, level, z] = eye_at_surface;
    let game = if let Some(station) = station {
        station.station(
            game,
            water.query_mailbox().expect("craft station query"),
            [x + 1.7, z],
        )
    } else {
        game
    };
    let game = if terrain {
        let meshes = dive_meshes(&map, site, eye_at_surface, vertical_offset, draw_craft);
        game.with_meshes_and_material(
            meshes,
            Some(("water island", &island_material(vertical_offset))),
        )?
    } else {
        game
    };
    let game = if draw_craft && !surf && site != DiveSite::Pond {
        crate::floating::install_moored_craft(
            game,
            &water,
            [f64::from(x) + 1.7, f64::from(z)],
            f64::from(level),
            std::f64::consts::FRAC_PI_2,
            0.85,
        )
    } else {
        game
    };
    let game = if draw_water {
        game.with_sun_path(water.sun_path_provider())
            .with_contribution(Box::new(water), || ContentStatus::Drawn(1))
    } else {
        game
    };
    Ok((game, report))
}

fn dive_camera_game(
    eye_at_surface: [f32; 3],
    initial_depth: f32,
    max_depth: f32,
    map: &Arc<Mutex<thrum_water_model::Map>>,
    meter_field: Option<Field>,
    optics: Optics,
    live: Option<(Wind, PreparedTarget, SharedField, OverlaySelection, Run)>,
) -> Result<SkyGame, Box<dyn Error>> {
    let mut controls = Controls::new();
    let depth = controls
        .slider("camera.depth", "Depth (m)", -2.0..=max_depth)
        .step(0.01)
        .default(initial_depth)
        .add()?;
    let pitch = controls
        .slider("camera.pitch", "Pitch (degrees)", -80.0..=89.99)
        .default(45.0)
        .add()?;
    let bearing = controls
        .slider("camera.bearing", "Camera bearing", 0.0..=360.0)
        .default(90.0)
        .add()?;
    let fov = controls
        .slider("camera.fov", "Camera field of view", 42.0..=105.0)
        .default(105.0)
        .add()?;
    let setback = controls
        .slider(
            "camera.setback",
            "Distance back from dive station (m)",
            -70.0..=24.0,
        )
        .default(0.0)
        .add()?;
    let lateral = controls
        .slider(
            "camera.lateral",
            "Distance right of dive station (m)",
            -12.0..=12.0,
        )
        .default(0.0)
        .add()?;
    let surface_follow = controls
        .slider("camera.surface_follow", "Follow local surface", 0.0..=1.0)
        .default(0.0)
        .add()?;
    let sun = controls
        .slider("sun.elevation", "Sun elevation", -18.0..=80.0)
        .default(60.0)
        .add()?;
    let solar_time = crate::settings::solar_time(&mut controls)?;
    let live = live
        .map(|(wind, initial, field, overlay, run)| {
            let wind_controls =
                WindControls::declare(&mut controls, wind, Route::HighLakeCraft, overlay)?;
            let tide = controls
                .slider("sea.stage", "Tide (m)", -0.5..=0.5)
                .step(0.01)
                .default(0.0)
                .add()?;
            let lake = controls
                .slider("lake.stage", "Lake stage (m)", 0.0..=HIGH_LAKE_STAGE)
                .step(0.01)
                .default(HIGH_LAKE_STAGE)
                .add()?;
            Ok::<_, Box<dyn Error>>((wind, initial, field, wind_controls, tide, lake, run))
        })
        .transpose()?;
    let step = Duration::from_secs_f64(STEP_SECONDS);
    let initial_camera = camera(eye_at_surface, initial_depth, 45.0, 90.0, 105.0);
    let presentation_camera = Arc::new(Mutex::new((initial_camera, 0.0)));
    let edited_camera = Arc::clone(&presentation_camera);
    let game = SkyGame::new(controls, initial_camera, move |controls, sky| {
        let heading = controls.get(bearing);
        let (east, south) = heading.to_radians().sin_cos();
        let distance = controls.get(setback);
        let slide = controls.get(lateral);
        let [x, y, z] = eye_at_surface;
        sky.camera = camera(
            [
                x - east * distance + south * slide,
                y,
                z + south * distance + east * slide,
            ],
            controls.get(depth),
            controls.get(pitch),
            heading,
            controls.get(fov),
        );
        *edited_camera.lock().expect("dive camera") = (sky.camera, controls.get(surface_follow));
        sky.sun_elevation_degrees = controls.get(sun);
        sky.sun_azimuth_degrees = 228.0;
        solar_time(controls, sky);
        sky.temporal_inputs = true;
    })
    .with_ground(None)
    .with_temporal_sampling(cfg!(target_arch = "wasm32"))
    .with_tick_duration(step)?;
    let game = if let Some((wind, initial, field, controls, tide, lake, run)) = live {
        let game = live_wind::install_run(
            game,
            controls,
            (tide, Some(lake)),
            wind,
            initial,
            SharedField::clone(&field),
            SharedMap::clone(map),
            run,
        )?;
        return Ok(with_live_camera(
            game,
            field,
            presentation_camera,
            optics,
            step,
            eye_at_surface[1],
        ));
    } else {
        game
    };
    if let Some(field) = meter_field {
        let wave_tick = Arc::new(AtomicU64::new(1));
        let field = Arc::new(field);
        let camera_field = Arc::clone(&field);
        let camera_map = Arc::clone(map);
        let camera_tick = Arc::clone(&wave_tick);
        let map = Arc::clone(map);
        let downwelling = optics.downwelling.map(f64::from);
        Ok(game
            .with_presentation_camera(move |alpha| {
                let (pose, follow) = *presentation_camera.lock().expect("dive camera");
                if follow == 0.0 {
                    return pose;
                }
                let time = display_time(camera_tick.load(Ordering::Relaxed), alpha, step);
                follow_surface(pose, follow, &camera_map, &camera_field, time)
            })
            .with_meter_medium(move |camera, source, alpha| {
                let [x, y, z] = camera.position.map(f64::from);
                let time = display_time(source.tick, alpha, step);
                let Some(surface) = map
                    .lock()
                    .ok()
                    .and_then(|map| map.surface(&field, [x, z], time).ok())
                    .filter(|surface| surface.wet)
                else {
                    return [1.0; 3];
                };
                thrum_water_model::meter_light_factor(
                    surface.sample.height - y,
                    downwelling,
                    SURFACE_TRANSMISSION,
                )
                .map(adapt_transmission)
            })
            .and_fixed_update(move |tick, _| wave_tick.store(tick, Ordering::Relaxed)))
    } else {
        Ok(game)
    }
}

fn with_live_camera(
    game: SkyGame,
    field: SharedField,
    camera: Arc<Mutex<(Camera, f32)>>,
    optics: Optics,
    step: Duration,
    initial_level: f32,
) -> SkyGame {
    let camera_field = SharedField::clone(&field);
    let downwelling = optics.downwelling.map(f64::from);
    game.with_endpoint_camera(move |source, alpha| {
        let (mut pose, follow) = *camera.lock().expect("dive camera");
        let eye = glam::Vec3::from_array(pose.position);
        let forward = (glam::Vec3::from_array(pose.target) - eye).normalize();
        let [x, _, z] = (eye + forward * 0.1).to_array().map(f64::from);
        let surface = camera_field
            .lock()
            .expect("dive field")
            .as_ref()
            .and_then(|field| {
                field.analytic_surface(
                    source,
                    alpha,
                    display_time(source.tick, alpha, step),
                    [x, z],
                )
            });
        if let Some((level, surface)) = surface {
            let offset = (surface.sample.height - level)
                .mul_add(f64::from(follow), level - f64::from(initial_level));
            let offset = camera_height(offset);
            pose.position[1] += offset;
            pose.target[1] += offset;
        }
        pose
    })
    .with_meter_medium(move |pose, source, alpha| {
        let [x, y, z] = pose.position.map(f64::from);
        let surface = field
            .lock()
            .expect("dive field")
            .as_ref()
            .and_then(|field| {
                field.analytic_surface(
                    source,
                    alpha,
                    display_time(source.tick, alpha, step),
                    [x, z],
                )
            });
        let Some((_, surface)) = surface.filter(|(_, surface)| surface.wet) else {
            return [1.0; 3];
        };
        thrum_water_model::meter_light_factor(
            surface.sample.height - y,
            downwelling,
            SURFACE_TRANSMISSION,
        )
        .map(adapt_transmission)
    })
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "camera positions use GPU metres"
)]
fn camera_height(height: f64) -> f32 {
    height as f32
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "presentation camera coordinates use f32 metres"
)]
fn follow_surface(
    mut pose: Camera,
    follow: f32,
    map: &Mutex<thrum_water_model::Map>,
    field: &Field,
    time: f64,
) -> Camera {
    let eye = glam::Vec3::from_array(pose.position);
    let forward = (glam::Vec3::from_array(pose.target) - eye).normalize();
    // The centre of the lens cut is on the sky camera's 10 cm near plane.
    let [x, _, z] = (eye + forward * 0.1).to_array().map(f64::from);
    let height = map.lock().ok().and_then(|map| {
        let level = map.sample([x, z])?.row.level;
        let surface = map.surface(field, [x, z], time).ok()?;
        surface.wet.then_some(surface.sample.height - level)
    });
    if let Some(height) = height {
        let offset = height as f32 * follow;
        pose.position[1] += offset;
        pose.target[1] += offset;
    }
    pose
}

fn dive_meshes(
    map: &Arc<Mutex<thrum_water_model::Map>>,
    site: DiveSite,
    eye_at_surface: [f32; 3],
    vertical_offset: f32,
    draw_craft: bool,
) -> Vec<MeshPlacement> {
    let mut meshes = placements(
        map,
        matches!(site, DiveSite::Lake | DiveSite::HighLake),
        vertical_offset,
    );
    let [x, level, z] = eye_at_surface;
    if !matches!(site, DiveSite::Swash | DiveSite::Pond) {
        // Keep the top of the sunk float in the shallow rungs, with the
        // curved sides reaching into the softer light below.
        meshes.push(
            MeshPlacement::new("meshes/sunk-float", "textures/white")
                .at([x + 0.65, level - 1.03, z + 3.4])
                .scale(1.65),
        );
    }
    if site == DiveSite::DeepSea {
        let map = map.lock().expect("dive map");
        for (forward, across, scale) in [(5.0, 0.8, 1.4), (10.5, -3.1, 2.2), (18.0, 3.0, 2.9)] {
            let world = [x + forward, z + across];
            if let Some(bed) = map
                .sample(world.map(f64::from))
                .and_then(|column| column.bed)
            {
                meshes.push(
                    MeshPlacement::new("meshes/rock", "textures/white")
                        .at([world[0], bed_for_placement(bed), world[1]])
                        .scale(scale)
                        .on_ground(),
                );
            }
        }
    }
    if site == DiveSite::Sea && !draw_craft {
        meshes.push(
            MeshPlacement::new("meshes/float", "textures/white")
                .at([x + 2.5, level, z + 0.7])
                .scale(1.8)
                .material(CookedMaterial {
                    base_colour: [0.76, 0.48, 0.13, 1.0],
                    roughness: 0.68,
                    metalness: 0.0,
                }),
        );
    }
    meshes
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "cooked placements use f32 world positions"
)]
fn bed_for_placement(height: f64) -> f32 {
    height as f32
}

#[expect(
    clippy::cast_precision_loss,
    reason = "the display clock converts ticks to interpolated seconds"
)]
fn display_time(tick: u64, alpha: f32, step: Duration) -> f64 {
    (tick as f64 - 1.0 + f64::from(alpha)) * step.as_secs_f64()
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "the camera request carries rounded f32 transmissions"
)]
fn adapt_transmission(factor: f64) -> f32 {
    factor.powf(ADAPTATION_SHARE) as f32
}

#[cfg(test)]
mod tests;
