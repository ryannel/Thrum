//! Run the clearing through `./dev scene examples/clearing` on Mac or Chrome.

use std::{
    error::Error,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use mirror_scene::{Pool, PoolPlane};
use thrum_app::sky::{
    AnimationSample, Camera, ContentStatus, Controls, CookedMaterial, MeshPlacement,
    SkinnedPlacement, SkyGame,
};
use thrum_asset_gpu::CookedStats;

#[cfg(target_os = "macos")]
mod inspection;

const MIRROR_X: f32 = 12.0;
const CYCLE: f32 = 1.2;
const IDLE_START: f32 = 1.25;
const IDLE_CYCLE: f32 = 1.1;
const SPEED: f32 = 0.35 / (0.66 * CYCLE);

#[cfg_attr(
    target_os = "macos",
    expect(clippy::print_stderr, reason = "report the inspection outcome")
)]
fn main() {
    #[cfg(target_os = "macos")]
    if let Some(path) = std::env::var_os("THRUM_CLEARING_COST") {
        if let Err(error) = inspection::cost::run(std::path::Path::new(&path)) {
            eprintln!("clearing cost: {error}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(target_os = "macos")]
    if let Some(path) = std::env::var_os("THRUM_CLEARING_INSPECT") {
        if let Err(error) = inspection::run(std::path::Path::new(&path)) {
            eprintln!("clearing inspection: {error}");
            std::process::exit(1);
        }
        return;
    }
    thrum_app::sky::run(
        thrum_app::Config::new("fauna-clearing", "Roe clearing"),
        || {
            build(false)
                .map(|(game, _)| game)
                .map_err(thrum_app::sky::SkyBuildError::Scene)
        },
    );
}

type Built = (SkyGame, Arc<Mutex<CookedStats>>);

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the shot slider admits only finite integers from 0 to 3"
)]
fn build(isolate_skin_draw: bool) -> Result<Built, Box<dyn Error>> {
    let mut controls = Controls::new();
    let side = controls
        .slider(
            "clearing.shot",
            "View (side, silhouette, mirror, far)",
            0.0..=3.0,
        )
        .default(0.0)
        .step(1.0)
        .add()?;
    let time = controls
        .slider("clearing.sample", "Fixed sample (-1 plays)", -1.0..=20.0)
        .default(-1.0)
        .add()?;
    let state = Arc::new(ControlState::default());
    let control = Arc::clone(&state);
    let game = SkyGame::new(controls, camera(Shot::Side), move |c, sky| {
        let shot = Shot::from_index(c.get(side).round() as u32);
        sky.camera = camera(shot);
        sky.sun_elevation_degrees = if shot == Shot::Silhouette { 7.0 } else { 41.0 };
        sky.sun_azimuth_degrees = if shot == Shot::Silhouette { 8.0 } else { 145.0 };
        control.time.store(c.get(time).to_bits(), Ordering::Relaxed);
        control.shot.store(shot.index(), Ordering::Relaxed);
    })
    .with_ground(None)
    .with_tick_duration(Duration::from_secs_f64(1.0 / 60.0))?;
    let skins = [0, 1]
        .into_iter()
        .map(|animal| {
            let geometry = MeshPlacement::new("roe/skin", "coat").material(CookedMaterial {
                base_colour: if animal == 0 {
                    [1.0, 1.0, 1.0, 1.0]
                } else {
                    [0.81, 0.78, 0.70, 1.0]
                },
                roughness: 0.82,
                metalness: 0.0,
            });
            let state = Arc::clone(&state);
            SkinnedPlacement::new(geometry, "roe/skeleton", "roe/clip").driven_by(move |clock| {
                let shot = Shot::from_index(state.shot.load(Ordering::Relaxed));
                let fixed = f32::from_bits(state.time.load(Ordering::Relaxed));
                let seconds = if fixed >= 0.0 {
                    fixed
                } else {
                    (clock.tick as f32 + clock.alpha) * clock.tick_duration.as_secs_f32()
                };
                gait(seconds, animal, shot == Shot::Mirror)
            })
        })
        .collect();
    let (game, stats) = game.with_skinned_meshes(landscape(), skins, isolate_skin_draw)?;
    let pool = Pool::new(PoolPlane {
        level: 0.0,
        min: [MIRROR_X - 3.1, -3.1],
        max: [MIRROR_X + 3.1, -0.8],
    })
    .shown_when(move || Shot::from_index(state.shot.load(Ordering::Relaxed)) == Shot::Mirror);
    Ok((
        game.with_contribution(Box::new(pool), || ContentStatus::Drawn(1)),
        stats,
    ))
}

struct ControlState {
    time: AtomicU32,
    shot: AtomicU32,
}

impl Default for ControlState {
    fn default() -> Self {
        Self {
            time: AtomicU32::new((-1.0_f32).to_bits()),
            shot: AtomicU32::new(0),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shot {
    Side,
    Silhouette,
    Mirror,
    Far,
}

impl Shot {
    fn index(self) -> u32 {
        match self {
            Self::Side => 0,
            Self::Silhouette => 1,
            Self::Mirror => 2,
            Self::Far => 3,
        }
    }

    fn from_index(index: u32) -> Self {
        match index {
            1 => Self::Silhouette,
            2 => Self::Mirror,
            3 => Self::Far,
            _ => Self::Side,
        }
    }
}

fn camera(shot: Shot) -> Camera {
    match shot {
        Shot::Mirror => {
            Camera::look_at([MIRROR_X, 4.0, 0.13], [MIRROR_X + 0.15, -3.94, -4.18], 31.0)
        }
        Shot::Silhouette => Camera::look_at([-0.78, 0.42, 7.98], [-0.73, 0.81, 0.9], 41.0),
        Shot::Far => Camera::look_at([-0.5, 6.0, 43.0], [0.0, 0.9, 0.0], 24.0),
        Shot::Side => Camera::look_at([-0.68, 1.52, 7.2], [-0.62, 0.79, 0.25], 39.0),
    }
}

fn gait(seconds: f32, animal: u32, mirror: bool) -> AnimationSample {
    if mirror {
        return AnimationSample {
            clip_seconds: seconds.rem_euclid(CYCLE),
            blend: 1.0,
            translation: [MIRROR_X - 0.08, 3.0, -4.18],
            active: animal == 1,
            casts_shadows: false,
        };
    }
    let elapsed = seconds.max(0.0);
    let walk = (elapsed - 0.72).clamp(0.0, 10.4);
    let start = (walk * 4.0).clamp(0.0, 1.0);
    let end = ((10.4 - walk) * 4.0).clamp(0.0, 1.0);
    let (initial_x, z, offset) = if animal == 0 {
        (-3.70, 0.23, 0.0)
    } else {
        (-1.70, 0.80, 0.43)
    };
    let walking = walk > 0.0 && walk < 10.4;
    let idle = if walk == 0.0 {
        (0.72 - elapsed) * 5.0
    } else {
        (elapsed - 11.12) * 5.0
    };
    AnimationSample {
        clip_seconds: if walking {
            (offset + walk).rem_euclid(CYCLE)
        } else {
            IDLE_START + (elapsed + offset).rem_euclid(IDLE_CYCLE)
        },
        blend: if walking {
            start * end
        } else {
            idle.clamp(0.0, 1.0)
        },
        translation: [initial_x + walk * SPEED, 0.0, z],
        ..AnimationSample::default()
    }
}

fn landscape() -> Vec<MeshPlacement> {
    let matte = |base_colour| CookedMaterial {
        base_colour,
        roughness: 0.98,
        metalness: 0.0,
    };
    let mut scene = vec![
        MeshPlacement::new("floor", "soil").material(matte([0.76, 0.83, 0.72, 1.0])),
        MeshPlacement::new("bank", "white")
            .at([MIRROR_X, 0.0, 0.0])
            .material(matte([0.26, 0.22, 0.154, 1.0])),
    ];
    for (i, (x, z, size)) in [
        (-7.0, -7.0, 1.5),
        (-5.4, -9.6, 1.4),
        (-2.2, -11.2, 1.8),
        (0.2, -12.4, 1.4),
        (2.6, -10.0, 1.75),
        (5.4, -8.7, 1.4),
        (7.2, -6.8, 1.5),
        (-9.0, -13.1, 2.4),
        (-6.5, -17.2, 2.2),
        (-3.7, -18.0, 2.05),
        (-0.75, -19.2, 2.2),
        (2.2, -18.9, 2.15),
        (4.4, -16.3, 1.65),
        (8.2, -15.0, 2.3),
        (-7.3, -1.7, 1.45),
        (9.4, -7.2, 1.7),
    ]
    .into_iter()
    .enumerate()
    {
        let albedo = [
            [0.055, 0.091, 0.047, 1.0],
            [0.076, 0.106, 0.041, 1.0],
            [0.061, 0.111, 0.074, 1.0],
        ][i % 3];
        scene.push(
            MeshPlacement::new("pine", "white")
                .scale(size)
                .yaw_degrees(i as f32 * 37.0)
                .at([x, 0.0, z])
                .material(matte(albedo)),
        );
    }
    for (i, (x, z, size)) in [
        (-4.2, 1.3, 0.32),
        (-3.7, 2.4, 0.63),
        (-2.9, 2.65, 0.54),
        (-2.45, 2.35, 0.44),
        (-1.9, 2.45, 0.23),
        (0.25, 2.9, 0.44),
        (1.9, 2.8, 0.51),
        (2.31, 2.3, 0.42),
        (2.65, 0.7, 0.42),
        (-2.2, -0.85, 0.37),
        (-2.74, -1.3, 0.83),
        (1.4, -1.5, 0.52),
        (2.75, -1.0, 0.6),
        (0.2, -0.92, 0.4),
        (-3.32, -0.6, 0.34),
        (11.4, -1.1, 0.29),
    ]
    .into_iter()
    .enumerate()
    {
        scene.push(
            MeshPlacement::new("tuft", "white")
                .scale(size)
                .yaw_degrees(i as f32 * 71.0)
                .at([x, 0.0, z])
                .material(matte([0.13, 0.17, 0.048, 1.0])),
        );
    }
    scene
}
