//! Seeded lanes of roe crossing the clearing. Each lane keeps its spacing.
use super::{
    Arc, Built, Camera, ContentStatus, ControlState, Controls, Duration, Error, LOCOMOTION,
    MeshPlacement, Ordering, Pool, PoolPlane, SkinnedPlacement, SkyGame, TICK_RATE, coat,
};
use thrum_asset_gpu::Published;

pub(super) fn enabled() -> bool {
    option_env!("THRUM_HERD").is_some() || std::env::var_os("THRUM_HERD").is_some()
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
        2 | 4 => 2.1 + 0.6 * r,
        _ => 0.85 + 0.45 * r,
    };
    let direction = if lane % 3 == 2 { -1. } else { 1. };
    let yaw = if direction < 0. {
        std::f32::consts::PI
    } else {
        0.
    };
    let x = (f32::from(i % 50) - 24.5) * 2.65 + offset * 0.5 + direction * speed * (time - 5.);
    let z = -5.0 - f32::from(lane) * 2.9 + 0.9 * seed(u32::from(i) + 2100);
    Published::at(
        [x, 0., z],
        yaw + if speed == 0. { offset * 2. - 1. } else { 0. },
    )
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
        2 => Camera::look_at([12., 1.05, 1.8], [12., 0.05, -2.8], 50.),
        _ => Camera::look_at([0., 53., 78.], [0., 0., -50.], 51.),
    }
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded take time and shot slider"
)]
pub(super) fn build(measure: bool, tiers: bool) -> Result<Built, Box<dyn Error>> {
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
    .with_tick_duration(Duration::from_secs_f64(1. / f64::from(TICK_RATE)))?;
    let clock = |s: &ControlState, t, alpha| {
        let (tick, a) = s.presented(t, alpha);
        (tick % 600, a)
    };
    let skins = (0..2000_u16)
        .map(|i| {
            let state = Arc::clone(&state);
            let placement = SkinnedPlacement::new(coat(0), "roe/skeleton", "roe/clip")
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
    let ground = vec![
        MeshPlacement::new("floor", "soil"),
        MeshPlacement::new("floor", "soil").at([0., 0., -150.]),
    ];
    let (game, stats) = game.with_skinned_meshes(ground, skins, measure)?;
    let follow = Arc::clone(&state);
    let game = game.with_endpoint_camera(move |source, alpha| {
        let (tick, a) = clock(&follow, source.tick, alpha);
        camera(
            follow.shot.load(Ordering::Relaxed),
            (tick as f32 + a) / TICK_RATE,
        )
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
