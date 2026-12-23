//! Seeded lanes of roe crossing the clearing. Each lane keeps its spacing.
use super::{
    Arc, Built, Camera, ContentStatus, ControlState, Controls, CookedMaterial, Duration, Error,
    LOCOMOTION, MeshPlacement, Ordering, Pool, PoolPlane, SkinnedPlacement, SkyGame, TICK_RATE,
    coat,
};
use thrum_asset_gpu::{Published, SkinningRequest};

pub(super) fn enabled() -> bool {
    thrum_app::sky::browser_query_param("herd").is_some()
        || option_env!("THRUM_HERD").is_some()
        || std::env::var_os("THRUM_HERD").is_some()
}

fn seed(mut n: u32) -> f32 {
    n = n.wrapping_mul(0x9e37_79b9).wrapping_add(0x7b1d_a629);
    n = (n ^ (n >> 16)).wrapping_mul(0x85eb_ca6b);
    f32::from(u16::try_from(n >> 16).expect("high half")) / 65535.
}

fn animal(i: u16, time: f32) -> Published {
    let lane = i / 50;
    let r = seed(u32::from(lane));
    let offset = seed(u32::from(i) + 501);
    let speed = match lane % 5 {
        1 => 0.,
        2 | 4 => 1.08 + 0.36 * r,
        _ => 0.37 + 0.17 * r,
    };
    let direction = if lane % 3 == 2 { -1. } else { 1. };
    let yaw = if direction < 0. {
        std::f32::consts::PI
    } else {
        0.
    };
    // Keep at least a body length between neighbours. Walking and trotting
    // lanes straddle the two authored speeds (0.44 and 1.27 m/s).
    let row = f32::from(lane);
    let taper = ((row - 19.5) / 19.5).powi(4);
    let x = (f32::from(i % 50) - 24.5) * (2.65 - 0.44 * taper)
        + (offset - 0.5) * 0.65
        + (r - 0.5) * 5.0
        + direction * speed * (time - 5.);
    // Bend neighbouring paths together and align each traveller with its tangent.
    let curve = x * 0.14 + row * 0.18;
    let amplitude = (row * 0.44).min(2.4);
    let z = -5.1 - row * 2.9 + 1.65 * (seed(u32::from(i) + 2100) - 0.5) + amplitude * curve.sin();
    let heading = if speed == 0. {
        offset * 3. - 1.5
    } else {
        -(0.14 * amplitude * curve.cos()).atan()
    };
    Published::at([x, 0., z], yaw + heading)
}

fn camera(shot: u32, t: f32) -> Camera {
    match shot {
        1 => {
            let p = animal(25, t).position;
            let a = (t * std::f32::consts::TAU / 10.).cos() * 0.5 + 0.5;
            Camera::look_at(
                [p.x, 1.15 + 30. * a, p.z + 2.7 + 84. * a],
                [p.x, 0.65, p.z - 35. * a],
                45.,
            )
        }
        2 => Camera::look_at([12., 1.35, 1.2], [12., 0., -1.5], 21.),
        _ => Camera::look_at([0., 87., 42.], [0., 0., -44.], 49.),
    }
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded take time and shot slider"
)]
pub(super) fn build(
    measure: bool,
    tiers: bool,
    skinning: SkinningRequest,
) -> Result<Built, Box<dyn Error>> {
    let mut controls = Controls::new();
    let shot = controls
        .slider("clearing.shot", "Herd (wide, travel, mirror)", 0.0..=2.0)
        .default(0.)
        .step(1.)
        .add()?;
    let time = controls
        .slider("clearing.sample", "Fixed sample (-1 plays)", -1.0..=10.)
        .default(-1.)
        .add()?;
    let state = Arc::new(ControlState::default());
    let control = Arc::clone(&state);
    let game = SkyGame::new(controls, camera(0, 0.), move |c, sky| {
        sky.sun_elevation_degrees = 32.;
        sky.sun_azimuth_degrees = 130.;
        control
            .shot
            .store(c.get(shot).round() as u32, Ordering::Relaxed);
        control.time.store(c.get(time).to_bits(), Ordering::Relaxed);
    })
    .with_ground(None)
    .with_land_colour(crate::LAND)
    .with_tick_duration(Duration::from_secs_f64(1. / f64::from(TICK_RATE)))?;
    let clock = |s: &ControlState, t, alpha| {
        let (tick, a) = s.presented(t, alpha);
        if tick == 600 && f32::from_bits(s.time.load(Ordering::Relaxed)) >= 0. {
            (tick, a)
        } else {
            (tick % 600, a)
        }
    };
    let skins = (0..2000_u16)
        .map(|i| {
            let state = Arc::clone(&state);
            let placement =
                SkinnedPlacement::new(coat(usize::from(i % 3 == 1)), "roe/skeleton", "roe/clip")
                    .moved_by(LOCOMOTION, u64::from(i) + 1, 0, move |tick| {
                        animal(i, tick as f32 / TICK_RATE)
                    })
                    .presented_at(move |time| clock(&state, time.tick, time.alpha));
            if tiers {
                placement.with_view_tiers()
            } else {
                placement
            }
        })
        .collect();
    let ground = clearing();
    let (game, stats) = game.with_skinned_meshes_request(ground, skins, measure, skinning)?;
    let follow = Arc::clone(&state);
    let probe_reach = std::env::var_os("THRUM_HERD_REACH").is_some();
    let game = game.with_endpoint_camera(move |source, alpha| {
        let (tick, a) = clock(&follow, source.tick, alpha);
        let t = (tick as f32 + a) / TICK_RATE;
        let shot = follow.shot.load(Ordering::Relaxed);
        if probe_reach && shot == 2 {
            // Look along the bank with the two frusta above and below it.
            // Casters between them can reach the reflected receivers alone.
            let height = 3. + t;
            Camera::look_at([12., height, 1.2], [12., height, -20.], 16.)
        } else {
            camera(shot, t)
        }
    });
    let mirror = Pool::new(PoolPlane {
        level: 0.,
        min: [8.9, -3.1],
        max: [15.1, -0.8],
    })
    .shown_when(move || state.shot.load(Ordering::Relaxed) == 2);
    Ok((
        game.with_contribution(Box::new(mirror), || ContentStatus::Drawn(1)),
        stats,
    ))
}

fn clearing() -> Vec<MeshPlacement> {
    let matte = |base_colour| CookedMaterial {
        base_colour,
        roughness: 0.98,
        metalness: 0.,
    };
    let grass = matte([0.6, 0.82, 0.52, 1.]);
    let mut ground = vec![
        MeshPlacement::new("floor", "soil").material(grass),
        MeshPlacement::new("floor", "soil")
            .at([0., 0., -150.])
            .material(grass),
        // The large, slightly lower meadow fills the horizon and the second tile's cutout.
        MeshPlacement::new("floor", "soil")
            .scale(24.)
            .yaw_degrees(180.)
            .at([0., -0.09, 0.])
            .material(grass),
    ];
    // Leave the entire swept area of all lanes open.
    for index in 0..192_u16 {
        let i = u32::from(index);
        let side = if index % 2 == 0 { 1. } else { -1. };
        let (x, z) = if index < 96 {
            (
                side * (78. + seed(i + 4000) * 30.),
                -137. + seed(i + 4200) * 160.,
            )
        } else {
            (seed(i + 4400) * 180. - 90., -128. - seed(i + 4600) * 24.)
        };
        let tint = seed(i + 4800);
        ground.push(
            MeshPlacement::new("pine", "white")
                .scale(1.25 + seed(i + 5000) * 3.1)
                .yaw_degrees(seed(i + 5200) * 360.)
                .at([x, -0.09, z])
                .material(matte([
                    0.045 + tint * 0.045,
                    0.095 + tint * 0.06,
                    0.052 + tint * 0.025,
                    1.,
                ])),
        );
    }
    for i in 0..80_u32 {
        let x = 8.7 + seed(i + 5600) * 6.6;
        let z = if i % 2 == 0 {
            -0.77 + seed(i + 5800) * 0.63
        } else {
            -3.13 - seed(i + 6000) * 0.72
        };
        ground.push(
            MeshPlacement::new("tuft", "white")
                .scale(0.17 + seed(i + 6200) * 0.32)
                .yaw_degrees(seed(i + 6400) * 360.)
                .at([x, 0., z])
                .material(matte([0.18, 0.24, 0.065, 1.])),
        );
    }
    ground
}
