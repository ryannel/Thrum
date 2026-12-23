//! Views take for ANIMATION WP4: several near and mid animals, each drawn at once in the main
//! view, reflected in the pool and casting a shadow in both.
use super::{
    Arc, Built, Camera, ContentStatus, ControlState, Controls, CookedMaterial, Duration, Error,
    LOCOMOTION, MeshPlacement, Ordering, Pool, PoolPlane, SkinnedPlacement, SkyGame, TICK_RATE,
    coat,
};
use thrum_asset_gpu::{Published, SkinningRequest};

/// Near and mid animals in the views take (4 near + 4 mid).
pub(super) const VIEWS_ANIMALS: usize = 8;

/// Length of the views take loop in seconds.
pub(super) const VIEWS_SECONDS: f32 = 10.0;

pub(super) fn enabled() -> bool {
    thrum_app::sky::browser_query_param("views").is_some()
        || option_env!("THRUM_VIEWS").is_some()
        || std::env::var_os("THRUM_VIEWS").is_some()
}

fn animal(index: usize, time: f32) -> Published {
    // Front row (0..4): near tier (~11 m from camera).
    // Back row (4..8): mid tier (~45 m from camera, outside near cascade).
    const LAYOUT: [(f32, f32, f32, f32); VIEWS_ANIMALS] = [
        (-3.2, -2.5, 0.52, 1.0),
        (-1.1, -3.0, 1.18, -1.0),
        (1.1, -2.6, 0.48, 1.0),
        (3.2, -3.1, 1.24, -1.0),
        (-7.5, -36.0, 0.55, 1.0),
        (-2.5, -36.8, 1.22, -1.0),
        (2.5, -36.3, 0.46, 1.0),
        (7.5, -37.1, 1.15, -1.0),
    ];
    let (base_x, base_z, speed, dir) = LAYOUT[index];
    // Gentle sinusoidal sweep back and forth across the shore behind the pool so every animal
    // stays in the main frustum, the pool reflection, and both views' Sun shadow cascades.
    let omega = speed / 1.4;
    let phase = time * omega + index as f32 * 0.7;
    let x = base_x + dir * 1.4 * phase.sin();
    let vx = dir * 1.4 * omega * phase.cos();
    let z = base_z + 0.25 * (phase * 0.5).cos();
    let vz = -0.125 * omega * (phase * 0.5).sin();
    let yaw = (-vz).atan2(vx);
    Published::at([x, 0.0, z], yaw)
}

fn camera() -> Camera {
    Camera::look_at([0.0, 2.6, 7.6], [0.0, -0.35, -10.0], 42.0)
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded take time and shot slider"
)]
pub(super) fn build(measure: bool, skinning: SkinningRequest) -> Result<Built, Box<dyn Error>> {
    let mut controls = Controls::new();
    let shot = controls
        .slider("clearing.shot", "Views take", 0.0..=1.0)
        .default(0.0)
        .step(1.0)
        .add()?;
    let time = controls
        .slider(
            "clearing.sample",
            "Fixed sample (-1 plays)",
            -1.0..=VIEWS_SECONDS,
        )
        .default(-1.0)
        .add()?;
    let state = Arc::new(ControlState::default());
    let control = Arc::clone(&state);
    let game = SkyGame::new(controls, camera(), move |c, sky| {
        sky.sun_elevation_degrees = 32.0;
        sky.sun_azimuth_degrees = 140.0;
        control
            .shot
            .store(c.get(shot).round() as u32, Ordering::Relaxed);
        control.time.store(c.get(time).to_bits(), Ordering::Relaxed);
    })
    .with_ground(None)
    .with_land_colour(crate::LAND)
    .with_tick_duration(Duration::from_secs_f64(1.0 / f64::from(TICK_RATE)))?;
    let period = (VIEWS_SECONDS * TICK_RATE) as u64;
    let clock = move |s: &ControlState, t: u64, alpha: f32| {
        let (tick, a) = s.presented(t, alpha);
        if tick == period && f32::from_bits(s.time.load(Ordering::Relaxed)) >= 0.0 {
            (tick, a)
        } else {
            (tick % period, a)
        }
    };
    let skins = (0..VIEWS_ANIMALS)
        .map(|i| {
            let state = Arc::clone(&state);
            SkinnedPlacement::new(coat(i % 2), "roe/skeleton", "roe/clip")
                .moved_by(LOCOMOTION, 100 + i as u64, 0, move |tick| {
                    animal(i, tick as f32 / TICK_RATE)
                })
                .presented_at(move |time| clock(&state, time.tick, time.alpha))
                .with_view_tiers()
        })
        .collect();
    let (game, stats) = game.with_skinned_meshes_request(backdrop(), skins, measure, skinning)?;
    let game = game.with_endpoint_camera(|_, _| camera());
    // Raised slightly above the flat y = 0 floor mesh so the water plane never z-fights with it
    // while reflecting every near and mid animal standing behind z = -2.2.
    let pool = Pool::new(PoolPlane {
        level: 0.025,
        min: [-14.0, -2.0],
        max: [14.0, 5.5],
    });
    Ok((
        game.with_contribution(Box::new(pool), || ContentStatus::Drawn(1)),
        stats,
    ))
}

fn backdrop() -> Vec<MeshPlacement> {
    let matte = |base_colour| CookedMaterial {
        base_colour,
        roughness: 0.98,
        metalness: 0.0,
    };
    let grass = matte([0.64, 0.80, 0.56, 1.0]);
    let mut scene = vec![
        MeshPlacement::new("floor", "soil").material(grass),
        MeshPlacement::new("floor", "soil")
            .scale(6.0)
            .at([0.0, -0.05, -20.0])
            .material(grass),
    ];
    for (i, (x, z, size)) in [
        (-18.0, -45.0, 2.4),
        (-10.0, -47.0, 2.6),
        (-2.0, -48.5, 2.3),
        (5.0, -47.5, 2.5),
        (12.0, -46.5, 2.4),
        (19.0, -44.5, 2.2),
    ]
    .into_iter()
    .enumerate()
    {
        scene.push(
            MeshPlacement::new("pine", "white")
                .scale(size)
                .yaw_degrees(i as f32 * 47.0)
                .at([x, 0.0, z])
                .material(matte([0.06, 0.10, 0.05, 1.0])),
        );
    }
    scene
}
