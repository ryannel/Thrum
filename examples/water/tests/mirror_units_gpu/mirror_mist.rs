//! A uniform slab with known extinction, shared by both segments.
//! The water hit is 20 m from the eye. The panel is another 20 m
//! beyond the hit, close to the middle of a reflected depth interval.

use crate::support::optics::{Panel, Rig, camera, water_configured};
use std::sync::Arc;
use thrum_cloud_model::{
    Affinity, Fog, Ground, GroundProfile, GroundState, Parameters, Profile, State, Surface,
    SurfacePoint, Type,
};
use thrum_clouds::{GroundConfig, Shade, ShadeConfig, SunLevel, SunProfile, WeatherProfile};
use thrum_render::{
    atmosphere::{Aerosol, AtmosphereFrame},
    contribution::SceneContributions,
    synthetic::FrameLighting,
};

const FOG: Fog = Fog {
    liquid_water: 0.000_12,
    droplet_radius: 10e-6,
    depth: 12.0,
    depression: 0.0,
    softness: 1.0,
    pooling: 0.0,
    drifting: false,
    affinity: Affinity::Any,
    centre: [0.0; 2],
    radius: [100.0; 2],
    noise: 0.0,
    noise_scale: 5.0,
    radiative: false,
};

fn provider(amount: f64) -> Shade {
    // All rays lie below the top taper. The high field stays empty.
    let surface = Surface::new(
        [-80.0; 2],
        [5, 5],
        40.0,
        3000.0,
        &[SurfacePoint {
            ground: -2.0,
            water: Some(0.),
        }; 25],
    )
    .expect("level bed");
    let row = FOG;
    let fog = Ground::new(
        GroundProfile {
            shore_margin: 40.0,
            calm: [2.0, 8.0],
            twilight: [-6.0, 10.0],
            cooling_seconds: 10_800.0,
            warming_seconds: 3600.0,
        },
        vec![row],
    )
    .expect("fog table");
    let ground = GroundConfig {
        surface: Arc::new(surface),
        fog: Arc::new(fog),
    };
    let model: Profile = Profile {
        pitch: 3_000.0,
        puff_fade: 100.0,
        puff_erosion: 0.85,
        period: 1800.0,
        detail_mean: 0.5,
        erosion: 0.0,
    };
    let kind: Type = Type {
        base: 900.0,
        depth: [240.0; 2],
        liquid_water: 0.000_008,
        droplet_radius: 10e-6,
        deck: 1.0,
        profile: [0.1; 2],
    };
    let config = ShadeConfig {
        seed: 52,
        model,
        types: vec![kind; 2],
        volume: thrum_clouds::WeatherVolumeProfile {
            size: 12,
            voxels: vec![50.0, 100.0],
            parts: [2, 1],
            key_interval: 2,
            coarse: Vec::new(),
            coarse_slots: 0,
        },
        weather: WeatherProfile {
            size: 16,
            texels: vec![20.0, 80.0, 320.0, 3200.0],
            maximum_age: 0.5,
        },
        sun: SunProfile {
            size: 16,
            levels: [80.0, 320.0, 1600.0].map(|texel| SunLevel {
                texel,
                slices: 16,
                maximum_age: 0.5,
            }),
            ground_size: 16,
            lowest_elevation: 4.0_f64.to_radians(),
            border_fraction: 0.1,
        },
    };
    let shade = Shade::new(config)
        .expect("weather")
        .with_sky_following_extent(thrum_clouds::SkyProfile {
            extent: [64, 36],
            step: 15.0,
            light_samples: 3,
            refresh_stride: 1,
        })
        .expect("sky")
        .with_ground(ground);
    let mut state = State::new(
        Parameters {
            coverage: 0.0,
            kind: 0.0,
            wind: [0.0; 2],
            time_scale: 1.0,
            tower: None,
        },
        5.0,
        0,
    )
    .expect("fixture state");
    state.set_ground(GroundState::new(vec![amount], 0.0, 100_000.0).expect("fixture ground"));
    shade.input().publish(Arc::new(state)).expect("bank");
    shade
}

fn read(
    gpu: &thrum_test_support::Gpu,
    amount: f64,
    scale: f32,
    roof: Option<f32>,
    double: bool,
) -> f64 {
    const SIZE: [u32; 2] = [160, 90];
    let view = camera([0., 1.6, 0.], [0., 0., 20.], 0.25, 1. / 2048.)
        .with_storage_scale_probe(Some(scale))
        .expect("exposure");
    // The open sky and the camera stretch are symmetric about X.
    let panels = [false, true].map(|radiant| Panel {
        centre: [if radiant { 2.8 } else { -2.8 }, 1.6, 40.1],
        half_size: [1.0, 1.0, 0.1],
        radiant: radiant && roof.is_none(),
    });
    let mut scene_panels = panels.to_vec();
    if let Some(x) = roof {
        // Both panels absorb the same light. Neither the camera stretch,
        // the water hit nor either panel is under the roof. Only one
        // reflected ray traverses its shadow, between z = 22 and 38.
        scene_panels.push(Panel {
            centre: [x, 8., 30.],
            half_size: [1.65, 0.1, 8.],
            radiant: false,
        });
    }
    let shade = provider(amount);
    let air = AtmosphereFrame::new([0., 1., 0.], 80_000., [1.; 3], 1.6, 1)
        .expect("overhead Sun")
        .with_aerosol(Aerosol::new(super::AEROSOL, 0.).expect("aerosol"))
        .with_view_volume_medium(1);
    let air = if double {
        air.with_double_view_volume_slices()
    } else {
        air
    };
    let mut rig = Rig::with_scene(
        crate::support::device(&gpu.fresh_adapter()),
        &view,
        FrameLighting::Atmosphere(air),
        &scene_panels,
        Some(shade.provider().expect("Sun path")),
        SIZE,
        |scene| {
            scene.sky_overlay = true;
            if roof.is_some() {
                scene.sun_shadows = true;
            }
        },
    );
    let water = water_configured(
        None,
        thrum_water::Profile {
            omit_waves: true,
            scene_mirror: true,
            optics: Some(thrum_water::Optics::default()),
            ..thrum_water::Profile::default()
        },
    );
    let clear = thrum_cloud_model::Front::stratified(
        52,
        thrum_cloud_model::Sounding {
            temperature: 10.,
            dew_point: 2.,
            lapse_rate: 6.,
            cap: 10_000.,
            shear: [0.; 2],
        },
    )
    .expect("clear aloft");
    let effects = SceneContributions::new(vec![
        Box::new(shade.into_front(clear).expect("front")),
        Box::new(water),
    ]);
    rig.host
        .set_scene_contribution(Box::new(effects))
        .expect("water under mist");
    let (storage, pixels) = rig.scene_colour();
    assert_eq!(storage.to_bits(), scale.to_bits());
    let projection = glam::Mat4::from_cols_array_2d(&view.view_proj_columns());
    let [a, b] = panels.map(|p| {
        let point = glam::Vec3::new(p.centre[0] * 0.5, 0., 20.);
        let ndc = projection.project_point3(point);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "inside the fixture"
        )]
        let x = (ndc.x.midpoint(1.) * SIZE[0] as f32).floor() as usize;
        pixels[(SIZE[0] * (SIZE[1] / 2)) as usize + x][1]
    });
    f64::from((b - a) / scale)
}

#[expect(
    clippy::print_stderr,
    reason = "record absolute contrast at each exposure"
)]
pub(super) fn extinction(scale: f32) {
    let Some(gpu) = &thrum_test_support::gpu("mist over a mirror", Some(wgpu::Backend::Metal))
    else {
        return;
    };
    let segment = 20.0_f64.hypot(1.6).hypot(1.4);
    let t = (-FOG.extinction() * segment).exp();
    let dry = read(gpu, 0., scale, None, false);
    let wet = read(gpu, 1., scale, None, false);
    assert!(dry > 0.);
    let measured = wet / dry;
    eprintln!(
        "mist expected {}, observed {measured}, dry {dry} wet {wet} exposure {scale}",
        t * t
    );
    assert!(
        (measured - t * t).abs() < 0.01,
        "expected {} through camera and mirror, got {measured}",
        t * t
    );
    assert!(
        measured < t - 0.1 && measured > t * t * t + 0.05,
        "single or repeated stretch at {measured}"
    );
}

/// Check the direct source separately from that extinction using
/// the same panels, sight lines and storage scale.
#[expect(
    clippy::print_stderr,
    reason = "record absolute contrast at each exposure"
)]
pub(super) fn roof_shadow(scale: f32, double: bool) {
    let Some(gpu) = &thrum_test_support::gpu("roof shadow in mist", Some(wgpu::Backend::Metal))
    else {
        return;
    };
    let measure = |amount, x| read(gpu, amount, scale, Some(x), double);
    let clear = measure(0., -2.1);
    let left = measure(1., -2.1);
    let right = measure(1., 2.1);
    eprintln!(
        "off-camera roof, double {double}, dry {clear}, mist left {left}, mist right {right}"
    );
    // Resolve both signs above the dry residual and the quantization
    // of a half at the fixture's working luminance.
    let margin = 2. * clear.abs().max(4.);
    assert!(left > margin && right < -margin);
    assert!((left + right).abs() < margin);
}
