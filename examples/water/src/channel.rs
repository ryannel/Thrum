//! The hand-authored lake outlet, a stand-in for the RIVERS solver's chart.

use std::{
    error::Error,
    sync::{Arc, Mutex},
    time::Duration,
};

use thrum_app::sky::{Camera, ContentStatus, Controls, Display, Look, MeshPlacement, SkyGame};
use thrum_sea_model::{Forcing, Spectrum};
use thrum_water::Water;
use thrum_water_model::{Bed, Body, BodyKind, Chart, End, Map, Stage};

use crate::{
    SharedMap, SharedReport,
    island::{self, Wind},
};

/// The source end across the lake outlet and the mouth across the tidal sill, in world x.
pub const SOURCE: f64 = 210.0;
pub(super) const OUTLET_FETCH: f64 = 100.0;
/// The mouth edge in world x.
pub const MOUTH: f64 = 350.0;
/// The centreline in world z.
pub const CENTRE: f64 = 5.0;
/// The fixed post in the narrows, in world x/z.
pub const POST: [f32; 2] = [257.0, 4.2];
pub(crate) const WIDE_POST: [f32; 2] = [233.0, 4.2];
/// The float is released just inside the source join, in world x/z.
pub const RELEASE: [f64; 2] = [213.5, CENTRE];

/// The outlet's winds follow the reach. The sea swell comes in from offshore.
pub fn forcing(wind: Wind) -> Forcing {
    let mut forcing = wind.forcing();
    // The island shelters the outlet from a long wind sea. The offshore
    // swell remains in the world field and enters through the tidal join.
    forcing.fetch = 17_000.0;
    for swell in &mut forcing.swells {
        swell.direction = -std::f64::consts::FRAC_PI_2;
    }
    forcing
}

fn bed_centre_level(x: f64) -> f64 {
    // Ease the grade before the tidal sill, where a small change in level
    // moves the backwater a long way along the chart.
    let start = 11.75 + (5.30 - 11.75) * ((x - SOURCE) / 70.0).clamp(0.0, 1.0);
    let lower_reach = (1.0 - 5.30) * ((x - 280.0) / 30.0).clamp(0.0, 1.0);
    let approach = (-0.44 - 1.0) * ((x - 310.0) / 38.0).clamp(0.0, 1.0);
    let sill = (-0.80 + 0.44) * ((x - 348.0) / 2.0).clamp(0.0, 1.0);
    start + lower_reach + approach + sill
}

fn outlet(bed: &Bed, running: bool) -> Body {
    let (origin, spacing, [nx, nz]) = bed.lattice();
    let centres = (0..nz).flat_map(|z| {
        (0..nx).map(move |x| {
            // The island lattice is much smaller than u32::MAX.
            let x = f64::from(u32::try_from(x).expect("island lattice"));
            let z = f64::from(u32::try_from(z).expect("island lattice"));
            [origin[0] + x * spacing, origin[1] + z * spacing]
        })
    });
    let mut chart = Chart {
        levels: Vec::new(),
        currents: Vec::new(),
        footprint: Vec::new(),
        ends: [(1, SOURCE, 5.0, false), (0, MOUTH, 12.5, true)]
            .map(|(body, x, width, mouth)| End {
                body,
                segment: [[x, CENTRE - width], [x, CENTRE + width]],
                length: 12.0,
                mouth,
            })
            .to_vec(),
    };
    for [x, z] in centres {
        let narrows = (-((x - 256.0) / 16.0).powi(2)).exp();
        chart.levels.push(bed_centre_level(x));
        chart
            .currents
            .push([f64::from(running) * (0.5 + narrows), 0.0]);
        // Keep the head's flared wet bank inside the chart footprint
        // through the full lake rise before the bed narrows downstream.
        let half_width = if x <= 225.0 {
            7.5
        } else if x < 322.5 {
            5.0
        } else if x < 330.0 {
            7.5
        } else if x < 337.5 {
            10.0
        } else {
            12.5
        };
        chart
            .footprint
            .push((SOURCE..=MOUTH).contains(&x) && (z - CENTRE).abs() <= half_width);
    }
    Body {
        name: "Lake outlet".into(),
        kind: BodyKind::Chart(chart),
        level: 0.0,
        stage: Stage {
            min: 0.0,
            max: 0.0,
            value: 0.0,
        },
        fetch: OUTLET_FETCH,
        gains: [0.0, 0.0, 0.30, 0.72],
    }
}

/// Make the example map using the same cut ground triangles submitted by the game.
/// # Errors
/// Returns invalid chart, terrain or forcing.
pub fn map(forcing: &Forcing, running: bool) -> Result<Map, Box<dyn Error>> {
    let bed = island::terrain_bed(include_bytes!("../assets/meshes/channel-island.bin"))?;
    let mut bodies = island::bodies(forcing, 0.5);
    bodies.push(outlet(&bed, running));
    let profile = thrum_water_model::Profile {
        margin_height: 1.25,
        ..island::map_profile(false)
    };
    let mut map = Map::prepare(bed, bodies, profile).map_err(|e| format!("{e:?}"))?;
    map.set_forcing(forcing).map_err(|e| format!("{e:?}"))?;
    Ok(map)
}

/// Inspection views of the outlet and the lake that feeds it.
pub const VIEWS: [Camera; 10] = [
    Camera::look_at([205.0, 14.2, 10.5], [215.0, 11.6, 4.5], 61.0),
    Camera::look_at([233.0, 11.7, 13.0], [233.0, 9.4, 3.0], 61.0),
    Camera::look_at([252.0, 10.2, 9.0], [265.0, 6.9, 4.8], 60.0),
    Camera::look_at([342.5, 2.25, 18.0], [352.0, -0.1, 5.0], 61.0),
    Camera::look_at([280.0, 45.5, 24.0], [280.0, 5.5, 5.0], 96.0),
    Camera::look_at([257.0, 9.5, 13.0], [257.0, 7.2, 3.0], 61.0),
    Camera::look_at([171.0, 14.0, 34.0], [187.0, 11.2, 12.0], 64.0),
    Camera::look_at([171.0, 52.0, 34.0], [187.0, 11.2, 12.0], 64.0),
    Camera::look_at([183.0, 14.0, 5.0], [198.0, 11.2, 27.0], 64.0),
    Camera::look_at([183.0, 52.0, 5.0], [198.0, 11.2, 27.0], 64.0),
];

/// The same island with breakers, the lake mirror and the two outlet joins.
pub const CONNECTED_VIEWS: [Camera; 4] = [
    // At 40 m above the southwest hill, look along the outlet to keep
    // the lake, its far ridge and the mouth in the same view.
    Camera::look_at([52.0, 57.42, 62.0], [235.0, 10.0, 4.0], 38.0),
    VIEWS[0],
    // From 2 m above the tide, look across the mouth and back up the cut.
    Camera::look_at([357.0, 2.45, 20.0], [338.0, 0.1, 5.0], 69.0),
    island::CAMERAS[0],
];

/// The authored channel and its live float, with diagnostics for submitted foam.
pub struct Scene {
    /// The game on the shared sky shell.
    pub game: SkyGame,
    /// Water preparation report.
    pub report: SharedReport,
    /// The same map used by the game and its stage controls.
    pub map: SharedMap,
    /// Last submitted foam endpoints.
    pub foam: thrum_water::foam::Tap,
    /// Mailbox used by the float and the target proof.
    pub query: thrum_water::query::QueryMailbox,
    /// Snapshot of the simulated float.
    pub float: Box<dyn Fn() -> crate::floating::Body>,
}

/// Build the channel on the normal window and WebGPU routes. Paired proofs use the same scene
/// with the water contribution omitted.
/// # Errors
/// Returns invalid authored water, mesh, camera or controls.
/// # Panics
/// The scene's callbacks panic if the shared map lock has been poisoned.
pub fn build(wind: Wind, draw_water: bool, running: bool) -> Result<Scene, Box<dyn Error>> {
    build_scene(wind, draw_water, running, false)
}

/// Prepare the outlet, beach surf and scenery mirror together for closeout.
/// # Errors
/// Returns invalid authored water, mesh, camera or controls.
/// # Panics
/// The scene's callbacks panic if the shared map lock has been poisoned.
pub fn build_connected(wind: Wind, draw_water: bool) -> Result<Scene, Box<dyn Error>> {
    build_scene(wind, draw_water, true, true)
}

fn build_scene(
    wind: Wind,
    draw_water: bool,
    running: bool,
    connected: bool,
) -> Result<Scene, Box<dyn Error>> {
    let forcing = forcing(wind);
    let spectrum = Spectrum::build(&forcing)?;
    let mut prepared_map = map(&forcing, running)?;
    if connected {
        prepared_map
            .enable_surf(thrum_water_model::SurfProfile {
                section: island::island_breaker_section()?,
                ..Default::default()
            })
            .map_err(|error| format!("{}: {}", error.name, error.reason))?;
        prepared_map
            .set_wave_gains(1, [0.0; 4])
            .map_err(|error| format!("{}: {}", error.name, error.reason))?;
    }
    let map = Arc::new(Mutex::new(prepared_map));
    let mut profile = crate::wind_inspection_profile(&spectrum);
    profile.optics = Some(thrum_water::Optics::default());
    profile.scene_mirror = connected;
    profile.query = Some(thrum_water::query::QueryLimits {
        points: 24,
        max_age: 8,
    });
    let fallback = crate::floating::fallback(&spectrum, profile.waves.choppiness)?;
    let (z, x) = forcing.wind_direction.sin_cos();
    let wind = glam::DVec2::new(x, z) * forcing.wind_speed;
    let mut water = Water::mapped(Arc::clone(&map), spectrum, profile)?
        .with_quality(crate::quality::launch())
        .with_caustic_projection(crate::quality::projection())
        .with_crest_wind(wind.as_vec2().to_array());
    let hulls = water.enable_foam(wind.as_vec2().to_array())?;
    let report = water.report();
    let foam = water.tap_foam();
    let query = water.query_mailbox().expect("channel query");
    let mut controls = Controls::new();
    let selection = thrum_water::OverlaySelection::default();
    water = water.with_field_overlay(selection.clone());
    let overlay = crate::live_wind::OverlayControl::new(&mut controls, selection)?;
    let views: &[Camera] = if connected { &CONNECTED_VIEWS } else { &VIEWS };
    let default_view = if connected { 0.0 } else { 2.0 };
    let camera = controls
        .slider(
            "camera.channel",
            "Channel and lake view",
            0.0..=if connected { 3.0 } else { 9.0 },
        )
        .step(1.0)
        .default(default_view)
        .add()?;
    let vertical = controls
        .slider("camera.vertical_offset", "Camera offset (m)", -8.0..=8.0)
        .default(0.0)
        .add()?;
    let down = controls
        .slider("camera.nadir", "Look down", 0.0..=1.0)
        .step(1.0)
        .default(0.0)
        .add()?;
    let walk = controls
        .slider("camera.channel_walk", "Shore walk progress", 0.0..=1.0)
        .default(0.0)
        .add()?;
    let pan = connected
        .then(|| {
            controls
                .slider(
                    "camera.channel_pan",
                    "Inspection pan (degrees)",
                    -20.0..=20.0,
                )
                .step(0.1)
                .default(0.0)
                .add()
        })
        .transpose()?;
    let lake = controls
        .slider("lake.stage", "Lake stage (m)", 0.0..=1.0)
        .step(0.01)
        .add()?;
    let tide = controls
        .slider("sea.stage", "Tide (m)", -0.5..=0.5)
        .step(0.01)
        .default(if connected { 0.45 } else { 0.0 })
        .add()?;
    let sun = controls
        .slider("sun.elevation", "Sun elevation", -25.0..=80.0)
        .default(if connected { 6.0 } else { 48.0 })
        .display(Display::plain(1, "°"))
        .add()?;
    let solar_time = crate::settings::solar_time(&mut controls)?;
    let stage_map = Arc::clone(&map);
    let pending_stages = Arc::new(Mutex::new(None));
    let requested_stages = Arc::clone(&pending_stages);
    let game = SkyGame::new(
        controls,
        views[if connected { 0 } else { 2 }],
        move |c, sky| {
            overlay.apply(c);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "bounded camera selector"
            )]
            let index = c.get(camera).round() as usize;
            sky.camera = views[index];
            let progress = c.get(walk);
            let travel = if index >= 6 {
                [7.0, 0.0, -5.0]
            } else {
                [8.0, -0.45, 0.0]
            };
            for ((eye, aim), distance) in sky
                .camera
                .position
                .iter_mut()
                .zip(&mut sky.camera.target)
                .zip(travel)
            {
                let offset = progress * distance;
                *eye += offset;
                *aim += offset;
            }
            let offset = c.get(vertical);
            sky.camera.position[1] += offset;
            sky.camera.target[1] += offset;
            if c.get(down) > 0.5 {
                let [x, y, z] = sky.camera.position;
                sky.camera.target = [x + 0.0002, y - 1.0, z];
            }
            if let Some(pan) = pan {
                let [x, _, z] = sky.camera.position;
                let [tx, _, tz] = sky.camera.target;
                let (sin, cos) = c.get(pan).to_radians().sin_cos();
                sky.camera.target[0] = (tx - x).mul_add(cos, -(tz - z) * sin) + x;
                sky.camera.target[2] = (tz - z).mul_add(cos, (tx - x) * sin) + z;
            }
            sky.sun_elevation_degrees = c.get(sun);
            sky.sun_azimuth_degrees = 165.0;
            solar_time(c, sky);
            sky.exposure_compensation_ev = 0.3;
            sky.temporal_inputs = true;
        },
    )
    .with_look(Look::reference())
    .with_scene_controls(&["sea.stage", "lake.stage"], move |edit, _| {
        let tide = edit.number(tide).expect("registered tide");
        let lake = edit.number(lake).expect("registered lake stage");
        *requested_stages.lock().expect("channel stage request") = Some([tide, lake]);
    })?
    .with_fixed_update_endpoint(move |_, _| {
        if let Some([tide, lake]) = pending_stages.lock().expect("channel stage request").take() {
            let mut map = stage_map.lock().expect("channel map");
            map.set_stage(1, f64::from(lake))
                .expect("bounded lake stage");
            map.set_stage(0, f64::from(tide)).expect("bounded tide");
        }
    })
    .with_ground(None)
    .with_temporal_sampling(cfg!(target_arch = "wasm32"))
    .with_tick_duration(Duration::from_nanos(16_666_667))?;
    let meshes = channel_placements(&map.lock().expect("channel map"));
    let (game, lease) = game.with_meshes_and_texture_lease(
        meshes,
        Some(("water island", &island::island_material(0.0))),
        if connected {
            &["textures/foam-rank"]
        } else {
            &[]
        },
    )?;
    if connected {
        water.lend_foam_pattern(lease);
    }
    let (game, float) = crate::floating::install_channel_float(
        game,
        Arc::clone(&map),
        &water,
        fallback,
        hulls,
        wind,
    );
    let game = if draw_water {
        game.with_contribution(Box::new(water), || ContentStatus::Drawn(1))
    } else {
        game
    };
    Ok(Scene {
        game,
        report,
        map,
        foam,
        query,
        float,
    })
}

fn channel_placements(map: &Map) -> Vec<MeshPlacement> {
    let mut meshes = vec![MeshPlacement::new(
        "meshes/channel-island",
        "textures/white",
    )];
    for ([x, z], y) in [(POST, 6.25), (WIDE_POST, 8.52)] {
        meshes.push(
            MeshPlacement::new("meshes/pine-bark", "textures/white")
                .at([x, y, z])
                .scale(0.32)
                .material(thrum_app::sky::CookedMaterial {
                    base_colour: [0.18, 0.084, 0.039, 1.0],
                    roughness: 0.94,
                    metalness: 0.0,
                }),
        );
    }
    let trees = [
        [208.0, 18.0, 1.0],
        [218.0, 19.0, 0.75],
        [223.0, 16.0, 0.64],
        [244.0, -5.0, 0.9],
        [251.0, -4.0, 0.64],
        [260.0, -5.0, 0.86],
        [272.0, 18.0, 0.95],
        [283.0, -6.0, 0.73],
    ];
    for [x, z, scale] in trees {
        let ground = map
            .bed()
            .height([f64::from(x), f64::from(z)])
            .expect("channel bank");
        #[expect(
            clippy::cast_possible_truncation,
            reason = "authored tree placements use GPU metres"
        )]
        let at = [x, ground as f32, z];
        for (mesh, colour) in [
            ("meshes/pine-bark", [0.17, 0.088, 0.048, 1.0]),
            ("meshes/pine-needles", [0.049, 0.103, 0.035, 1.0]),
        ] {
            meshes.push(
                MeshPlacement::new(mesh, "textures/white")
                    .at(at)
                    .scale(scale)
                    .material(thrum_app::sky::CookedMaterial {
                        base_colour: colour,
                        roughness: 0.9,
                        metalness: 0.0,
                    }),
            );
        }
    }
    meshes
}

#[cfg(test)]
mod tests {
    #[test]
    fn chart_connects_the_authored_island() {
        let map = super::map(&super::Wind::Trade.forcing(), true).expect("channel map");
        assert_eq!(map.sample(super::RELEASE).expect("outlet").body, 3);
    }
}
