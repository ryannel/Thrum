//! Seven metal spheres under the open sky, from glossy to fully rough. Each reads one
//! level of the sky's reflection, and the last reads the roughest level alone.
use super::{Camera, Controls, CookedMaterial, Look, MeshPlacement, SkyGame, camera, paint};
use std::{error::Error, sync::Arc, time::Duration};
use thrum_app::sky::ContentStatus;
use thrum_cloud_model::{Parameters, Profile, State, Type};
use thrum_clouds::{
    Shade, ShadeConfig, SkyProfile, SunLevel, SunProfile, WeatherProfile, WeatherVolumeProfile,
};

const LEVELS: u8 = 7;
const GLOSSIEST: f32 = 0.045;

/// The row from the front, with the Sun's side of the sky behind the camera.
fn front() -> Camera {
    camera([0.0, 1.1, 4.8], 0.0, 2.0)
}

fn placements() -> Vec<MeshPlacement> {
    let stone = paint([0.30, 0.29, 0.28], 0.92);
    let place = |mesh: &str| MeshPlacement::new(format!("meshes/{mesh}"), "textures/white");
    let mut list = vec![place("ground").material(stone)];
    for level in 0..LEVELS {
        let step = f32::from(level) / f32::from(LEVELS - 1);
        let x = -3.45 + 6.9 * step;
        list.push(place("plinth").at([x, 0.0, 0.0]).material(stone));
        list.push(
            place("metal-sphere")
                .scale(1.15)
                .at([x, 0.45, 0.0])
                .material(CookedMaterial {
                    base_colour: [0.95, 0.94, 0.92, 1.0],
                    roughness: GLOSSIEST + (1.0 - GLOSSIEST) * step,
                    metalness: 1.0,
                }),
        );
    }
    list
}

/// Build the row under a clear sky or under broken cloud.
///
/// # Errors
/// Returns invalid control, scene, cloud or cooked placement data.
pub fn build(clouds: bool) -> Result<SkyGame, Box<dyn Error>> {
    let mut controls = Controls::new();
    let x = controls
        .slider("camera.x", "Eye east", -20.0..=20.0)
        .default(0.0)
        .add()?;
    let y = controls
        .slider("camera.y", "Eye height", 0.3..=30.0)
        .default(1.1)
        .add()?;
    let z = controls
        .slider("camera.z", "Eye south", -20.0..=40.0)
        .default(4.8)
        .add()?;
    let yaw = controls
        .slider("camera.yaw", "Turn right", -180.0..=180.0)
        .default(0.0)
        .add()?;
    let pitch = controls
        .slider("camera.pitch", "Look down", -60.0..=89.0)
        .default(2.0)
        .add()?;
    let elevation = controls
        .slider("sun.elevation", "Sun elevation", -18.0..=89.0)
        .default(-2.0)
        .add()?;
    let azimuth = controls
        .slider("sun.azimuth", "Sun azimuth", 0.0..=360.0)
        .default(180.0)
        .add()?;
    let game = SkyGame::new(controls, front(), move |c, sky| {
        sky.camera = camera([c.get(x), c.get(y), c.get(z)], c.get(yaw), c.get(pitch));
        sky.sun_elevation_degrees = c.get(elevation);
        sky.sun_azimuth_degrees = c.get(azimuth);
        sky.temporal_inputs = true;
    })
    .with_look(Look::reference())
    .with_ground(None)
    .with_tick_duration(Duration::from_secs_f64(1.0 / 60.0))?
    .with_recipe_temporal_sampling()
    .with_meshes(placements())?;
    if clouds { broken_cloud(game) } else { Ok(game) }
}

fn broken_cloud(game: SkyGame) -> Result<SkyGame, Box<dyn Error>> {
    let shade = Shade::new(config())?.with_sky_following_extent(SkyProfile {
        extent: [64, 36],
        step: 15.0,
        light_samples: 3,
        refresh_stride: 1,
    })?;
    let provider = shade.provider()?;
    let publication = shade.input().publisher();
    let mut state = State::new(
        Parameters {
            coverage: 0.5,
            kind: 1.0,
            wind: [10.0, 1.0],
            time_scale: 1.0,
            tower: None,
        },
        5.0,
        0,
    )?;
    Ok(game
        .with_sky_overlay(None)
        .with_sun_optical_depth(provider)
        .and_fixed_update(move |tick, step| {
            if tick != 0 {
                state
                    .step(tick, step.as_secs_f64())
                    .expect("fixed weather tick");
            }
            publication
                .publish(Arc::new(state.clone()))
                .expect("weather publication");
        })
        .with_contribution(Box::new(shade), || ContentStatus::Drawn(1)))
}

fn config() -> ShadeConfig {
    let level = |texel, slices, ticks: f64| SunLevel {
        texel,
        slices,
        maximum_age: ticks / 120.0,
    };
    ShadeConfig {
        seed: 39,
        model: Profile {
            pitch: 4600.0,
            puff_fade: 300.0,
            puff_erosion: 0.85,
            period: 1800.0,
            detail_mean: 0.5,
            erosion: 0.61,
        },
        types: [
            ([465.0, 680.0], 0.000_350, 10e-6, 1.0, [0.65, 0.19]),
            ([1550.0, 2900.0], 0.000_335, 11e-6, 0.5, [0.45, 0.33]),
            ([1450.0, 3800.0], 0.000_320, 12e-6, 0.0, [0.25, 0.47]),
        ]
        .into_iter()
        .map(
            |(depth, liquid_water, droplet_radius, deck, profile)| Type {
                base: 1600.0,
                depth,
                liquid_water,
                droplet_radius,
                deck,
                profile,
            },
        )
        .collect(),
        volume: WeatherVolumeProfile::default(),
        weather: WeatherProfile {
            size: 256,
            texels: vec![20.0, 80.0, 320.0, 1600.0],
            maximum_age: 0.5,
        },
        sun: SunProfile {
            size: 256,
            levels: [
                level(80.0, 96, 8.0),
                level(320.0, 128, 32.0),
                level(1600.0, 128, 128.0),
            ],
            ground_size: 1024,
            lowest_elevation: 2.0_f64.to_radians(),
            border_fraction: 0.1,
        },
    }
}
