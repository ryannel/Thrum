//! Forest mist crossing scene for browser WebGPU verification of view-volume Sun visibility.
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use thrum_app::sky::{
    Camera, ContentStatus, Controls, CookedMaterial, Look, MeshPlacement, SkyGame,
};
use thrum_cloud_model::{
    Affinity, Fog, Ground, GroundProfile, GroundState, Parameters, Profile, State, Surface,
    SurfacePoint, Type,
};
use thrum_clouds::{
    GroundConfig, Shade, ShadeConfig, SkyProfile, SunLevel, SunProfile, WeatherProfile,
};
use thrum_render::atmosphere::Aerosol;
use thrum_sea_model::{Cascade, Spectrum};
use thrum_water::Water;
use thrum_water_model::{Bed, Body, BodyKind, Map, Stage};

fn ridge_heights() -> Vec<f64> {
    let mut heights = Vec::with_capacity(129 * 129);
    for j in 0..129 {
        for i in 0..129 {
            let x = f64::from(5 * i - 320);
            let z = f64::from(5 * j - 500);
            let crest = 33. + 4. * (x / 32.).sin() - 25. * (-((x - 76.) / 22.).powi(2)).exp();
            let y = crest * (-((z + 305.) / 69.).powi(2)).exp()
                + 1.1 * (x / 32.).sin()
                + 0.6 * (z / 21.).sin();
            heights.push(y);
        }
    }
    heights
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded terrain coordinates submitted as f32"
)]
pub(crate) fn game(amount: f64) -> Result<SkyGame, String> {
    let heights = ridge_heights();
    let origin = [-320., -500.];
    let nodes = heights
        .iter()
        .map(|&ground| SurfacePoint {
            ground,
            water: (ground < 0.7).then_some(0.7),
        })
        .collect::<Vec<_>>();
    let surface = Surface::new(origin, [129; 2], 5., 3000., &nodes).map_err(|e| e.to_string())?;
    let bed = Bed::new(origin, 5., [129; 2], heights).map_err(|e| format!("{e:?}"))?;
    let map = Map::prepare(
        bed,
        vec![Body {
            kind: BodyKind::Sea,
            name: "inlet".into(),
            level: 0.7,
            stage: Stage {
                min: 0.,
                max: 0.,
                value: 0.,
            },
            fetch: 100.,
            gains: [1.; 4],
        }],
        thrum_water_model::Profile {
            margin_height: 1.,
            swash_ratio: 0.7,
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    let water = Water::new(
        Arc::new(Mutex::new(map)),
        0,
        Spectrum {
            long: Vec::new(),
            cascades: [
                Cascade::new(160., &[]).map_err(|e| e.to_string())?,
                Cascade::new(
                    37.,
                    &[(4, 3, 0.024, 0.8), (-3, 6, 0.016, 1.3), (7, -5, 0.011, 2.4)],
                )
                .map_err(|e| e.to_string())?,
                Cascade::new(
                    9.,
                    &[
                        (5, 2, 0.005, 0.),
                        (3, -7, 0.004, 2.),
                        (-8, 1, 0.003, 0.1),
                        (9, 6, 0.002, 2.5),
                        (-5, 11, 0.001, 1.1),
                    ],
                )
                .map_err(|e| e.to_string())?,
            ],
            tail_slope_variance: 0.,
        },
        thrum_water::Profile {
            caustics: true,
            ..Default::default()
        },
    )
    .map_err(|e| e.to_string())?;

    let mut meshes = vec![MeshPlacement::new("ridge", "soil")];
    for i in 1..900 {
        let x = f64::from((i * 137 + i * i * 19) % 3891) / 10. - 194.;
        let z = -f64::from(450 + (i * 83 + i * i * 7) % 2911) / 10.;
        let (x, z) = (x * 0.72 + 42., z);
        let y = surface.sample([x, z])[0];
        let clear_gap = (x - 76.).abs() < 11.;
        if y < 0.8 || clear_gap {
            continue;
        }
        let size = 2.0 + (i % 31) as f32 * 0.084;
        let tint = 0.19 + (i % 13) as f32 * 0.024;
        meshes.push(
            MeshPlacement::new("pine", "white")
                .at([x as f32, y as f32 - 0.3, z as f32])
                .scale(size)
                .yaw_degrees((i % 360) as f32)
                .material(CookedMaterial {
                    base_colour: [0.05 * tint, 0.105 * tint, 0.056 * tint, 1.],
                    roughness: 0.95,
                    metalness: 0.,
                }),
        );
    }
    for (pos, scale, yaw, tint) in [
        ([73.6_f32, 1.2, -6.5], 1.6_f32, 25.0_f32, 0.25_f32),
        ([79.5, 0.4, -15.0], 2.6, 145.0, 0.22),
    ] {
        meshes.push(
            MeshPlacement::new("pine", "white")
                .at(pos)
                .scale(scale)
                .yaw_degrees(yaw)
                .material(CookedMaterial {
                    base_colour: [0.05 * tint, 0.105 * tint, 0.056 * tint, 1.],
                    roughness: 0.95,
                    metalness: 0.,
                }),
        );
    }

    let fog = Ground::new(
        GroundProfile {
            shore_margin: 4.,
            calm: [2., 8.],
            twilight: [-6., 10.],
            cooling_seconds: 10800.,
            warming_seconds: 3600.,
        },
        vec![Fog {
            liquid_water: 0.000_067,
            droplet_radius: 10e-6,
            depth: 18.,
            softness: 7.,
            depression: 0.,
            pooling: 0.,
            drifting: false,
            affinity: Affinity::Any,
            centre: [20., -140.],
            radius: [450., 450.],
            noise: 0.25,
            noise_scale: 45.,
            radiative: false,
        }],
    )
    .map_err(|e| e.to_string())?;

    let shade = Shade::new(profile())
        .map_err(|e| e.to_string())?
        .with_sky_following_extent(SkyProfile {
            extent: [64, 36],
            step: 15.,
            light_samples: 3,
            refresh_stride: 1,
        })
        .map_err(|e| e.to_string())?
        .with_ground(GroundConfig {
            surface: Arc::new(surface),
            fog: Arc::new(fog),
        });
    let publication = shade.input().publisher();
    let mut state = State::new(
        Parameters {
            coverage: 0.,
            kind: 1.,
            wind: [0.3, 0.1],
            time_scale: 1.,
            tower: None,
        },
        5.,
        0,
    )
    .map_err(|e| e.to_string())?;
    state.set_ground(GroundState::new(vec![amount], 1., 244_000.).map_err(|e| e.to_string())?);

    let mut controls = Controls::new();
    let station = controls
        .slider("ridge.station", "Station", 0.0..=85.)
        .step(0.01)
        .default(73.6)
        .add()
        .map_err(|e| e.to_string())?;
    let depth = controls
        .slider("ridge.depth", "Depth", -4.0..=4.0)
        .step(0.01)
        .default(0.)
        .add()
        .map_err(|e| e.to_string())?;
    let camera = move |x, z| Camera::look_at([x, 4.5, z], [x, 12.5, z - 100.], 36.);
    let path = water
        .sun_path_provider()
        .ok_or_else(|| "missing caustic provider".to_owned())?;
    let sun_optical_depth = shade.provider().map_err(|e| e.to_string())?;
    SkyGame::new(controls, camera(73.6, 0.), move |controls, sky| {
        sky.camera = camera(controls.get(station), controls.get(depth));
        sky.sun_elevation_degrees = 4.2;
        sky.sun_azimuth_degrees = 0.;
    })
    .with_look(Look::reference())
    .with_tick_duration(Duration::from_secs_f64(1.0 / 60.0))
    .map_err(|e| e.to_string())?
    .with_meshes(meshes)
    .map_err(|e| e.to_string())?
    .with_recipe_temporal_sampling()
    .with_sun_path(Some(path))
    .with_contribution(Box::new(water), || ContentStatus::Drawn(1))
    .with_sky_overlay(Some(Aerosol::default()))
    .with_sun_optical_depth(sun_optical_depth)
    .and_fixed_update(move |tick, step| {
        if tick > 0 {
            state.step(tick, step.as_secs_f64()).expect("weather tick");
        }
        publication
            .publish(Arc::new(state.clone()))
            .expect("fixed weather");
    })
    .with_contribution(Box::new(shade), || ContentStatus::Drawn(1))
    .pipe(Ok)
}

trait Pipe: Sized {
    fn pipe<T>(self, f: impl FnOnce(Self) -> T) -> T {
        f(self)
    }
}
impl<T> Pipe for T {}

fn profile() -> ShadeConfig {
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
        types: vec![
            Type {
                base: 1600.0,
                depth: [465.0, 680.0],
                liquid_water: 0.000_350,
                droplet_radius: 10e-6,
                deck: 1.0,
                profile: [0.65, 0.19],
            },
            Type {
                base: 1600.0,
                depth: [1550.0, 2900.0],
                liquid_water: 0.000_335,
                droplet_radius: 11e-6,
                deck: 0.5,
                profile: [0.45, 0.33],
            },
            Type {
                base: 1600.0,
                depth: [1450.0, 3800.0],
                liquid_water: 0.000_320,
                droplet_radius: 12e-6,
                deck: 0.0,
                profile: [0.25, 0.47],
            },
        ],
        volume: thrum_clouds::WeatherVolumeProfile::default(),
        weather: WeatherProfile {
            size: 256,
            texels: vec![20.0, 80.0, 320.0, 1600.0],
            maximum_age: 0.5,
        },
        sun: SunProfile {
            size: 256,
            levels: [
                SunLevel {
                    texel: 80.0,
                    slices: 96,
                    maximum_age: 8.0 / 120.0,
                },
                SunLevel {
                    texel: 320.0,
                    slices: 128,
                    maximum_age: 32.0 / 120.0,
                },
                SunLevel {
                    texel: 1600.0,
                    slices: 128,
                    maximum_age: 128.0 / 120.0,
                },
            ],
            ground_size: 1024,
            lowest_elevation: 2.0_f64.to_radians(),
            border_fraction: 0.1,
        },
    }
}
