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
    Camera, ContentStatus, Controls, CookedMaterial, MeshPlacement, SkinnedPlacement, SkyGame,
};
use thrum_asset_gpu::CookedStats;

#[cfg(target_os = "macos")]
mod inspection;

mod gait;
mod ground;
mod route;

use gait::{MIRROR_X, mirror};
use route::{ROUTE_SECONDS, Route, TICK_RATE, tick_at};

/// The cooked locomotion set both fixture animals play.
const LOCOMOTION: &str = "roe/locomotion";
/// Seconds a played scenario stands still at the end of the routes before it starts again.
const REST_SECONDS: f32 = 2.0;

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

fn build(isolate_skin_draw: bool) -> Result<Built, Box<dyn Error>> {
    build_on(isolate_skin_draw, true)
}

/// The clearing, its animals standing on the published ground when `grounded`; without it they
/// are posed as on flat ground at the committed height, for the cost pair of ANIMATION WP2.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the shot slider admits only finite integers from 0 to 8"
)]
fn build_on(isolate_skin_draw: bool, grounded: bool) -> Result<Built, Box<dyn Error>> {
    let mut controls = Controls::new();
    let side = controls
        .slider("clearing.shot", "View (pace 0-4, ground 5-8)", 0.0..=8.0)
        .default(0.0)
        .step(1.0)
        .add()?;
    let time = controls
        .slider(
            "clearing.sample",
            "Fixed sample (-1 plays)",
            -1.0..=ROUTE_SECONDS,
        )
        .default(-1.0)
        .add()?;
    let state = Arc::new(ControlState::default());
    let control = Arc::clone(&state);
    let game = SkyGame::new(controls, fixed_camera(Shot::Far), move |c, sky| {
        let shot = Shot::from_index(c.get(side).round() as u32);
        // The ground shots take a lower sun, which draws out the course's relief.
        let (elevation, azimuth) = match shot {
            Shot::Silhouette => (7.0, 8.0),
            Shot::GroundSide | Shot::GroundFront | Shot::Feet | Shot::Watch => (24.0, 118.0),
            _ => (41.0, 145.0),
        };
        sky.sun_elevation_degrees = elevation;
        sky.sun_azimuth_degrees = azimuth;
        control.time.store(c.get(time).to_bits(), Ordering::Relaxed);
        control.shot.store(shot.index(), Ordering::Relaxed);
    })
    .with_ground(None)
    .with_tick_duration(Duration::from_secs_f64(1.0 / f64::from(TICK_RATE)))?;
    let routes = Route::pair();
    let ground = ground::shared();
    let mut skins: Vec<SkinnedPlacement> = routes
        .iter()
        .enumerate()
        .map(|(animal, route)| {
            let state = Arc::clone(&state);
            let route = route.clone();
            let placement = SkinnedPlacement::new(coat(animal), "roe/skeleton", "roe/clip")
                .moved_by(LOCOMOTION, animal as u64 + 1, 0, move |tick| route.at(tick));
            let placement = if grounded {
                placement.on_ground(Arc::clone(&ground))
            } else {
                placement
            };
            placement.presented_at(move |time| state.presented(time.tick, time.alpha))
        })
        .collect();
    let witness = Arc::clone(&state);
    skins.push(
        SkinnedPlacement::new(coat(1), "roe/skeleton", "roe/clip").driven_by(move |clock| {
            let shown = Shot::from_index(witness.shot.load(Ordering::Relaxed)) == Shot::Mirror;
            let fixed = f32::from_bits(witness.time.load(Ordering::Relaxed));
            let seconds = if fixed >= 0.0 {
                fixed
            } else {
                (clock.tick as f32 + clock.alpha) * clock.tick_duration.as_secs_f32()
            };
            mirror(seconds, shown)
        }),
    );
    let (game, stats) = game.with_skinned_meshes(landscape(), skins, isolate_skin_draw)?;
    let follow = Arc::clone(&state);
    let game = game.with_endpoint_camera(move |source, alpha| {
        let shot = Shot::from_index(follow.shot.load(Ordering::Relaxed));
        let (tick, alpha) = follow.presented(source.tick, alpha);
        let animals = [&routes[0], &routes[1]].map(|r| r.presented(tick, alpha));
        camera(shot, animals)
    });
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

fn coat(animal: usize) -> MeshPlacement {
    MeshPlacement::new("roe/skin", "coat").material(CookedMaterial {
        base_colour: if animal == 0 {
            [1.0, 1.0, 1.0, 1.0]
        } else {
            [0.81, 0.78, 0.70, 1.0]
        },
        roughness: 0.82,
        metalness: 0.0,
    })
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

impl ControlState {
    /// The published tick and fraction of the routes shown: the fixed sample when one is set,
    /// otherwise the world's own, starting the routes again after each rest.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a short positive scenario length in ticks"
    )]
    fn presented(&self, tick: u64, alpha: f32) -> (u64, f32) {
        let fixed = f32::from_bits(self.time.load(Ordering::Relaxed));
        if fixed >= 0.0 {
            return tick_at(fixed);
        }
        let period = ((ROUTE_SECONDS + REST_SECONDS) * TICK_RATE) as u64;
        (tick % period, alpha)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shot {
    Side,
    Silhouette,
    Mirror,
    Far,
    Above,
    GroundSide,
    GroundFront,
    Feet,
    Watch,
}

impl Shot {
    fn index(self) -> u32 {
        match self {
            Self::Side => 0,
            Self::Silhouette => 1,
            Self::Mirror => 2,
            Self::Far => 3,
            Self::Above => 4,
            Self::GroundSide => 5,
            Self::GroundFront => 6,
            Self::Feet => 7,
            Self::Watch => 8,
        }
    }

    fn from_index(index: u32) -> Self {
        match index {
            1 => Self::Silhouette,
            2 => Self::Mirror,
            3 => Self::Far,
            4 => Self::Above,
            5 => Self::GroundSide,
            6 => Self::GroundFront,
            7 => Self::Feet,
            8 => Self::Watch,
            _ => Self::Side,
        }
    }
}

/// The camera of `shot`, following the animals drawn at `animals`. The flat-floor shots follow
/// their midpoint on the floor; the ground shots follow it over the course: from the side, from
/// ahead looking back along the slope, close on the first animal's feet from the side slope's
/// downhill side, and on the first animal as it watches.
fn camera(shot: Shot, animals: [[f32; 3]; 2]) -> Camera {
    let [a, b] = animals;
    let mid = [
        f32::midpoint(a[0], b[0]),
        f32::midpoint(a[1], b[1]),
        f32::midpoint(a[2], b[2]),
    ];
    let floor = |eye: [f32; 3], target: [f32; 3], fov: f32| {
        Camera::look_at(
            [mid[0] + eye[0], eye[1], mid[2] + eye[2]],
            [mid[0] + target[0], target[1], mid[2] + target[2]],
            fov,
        )
    };
    // A following eye stays at least `clear` above the ground under it, so a crest between it
    // and the animals does not hide their feet.
    let follow = |at: [f32; 3], eye: [f32; 3], target: [f32; 3], fov: f32, clear: f32| {
        let (x, z) = (at[0] + eye[0], at[2] + eye[2]);
        Camera::look_at(
            [x, (at[1] + eye[1]).max(ground::height(x, z) + clear), z],
            [at[0] + target[0], at[1] + target[1], at[2] + target[2]],
            fov,
        )
    };
    match shot {
        Shot::Side => floor([0.0, 1.45, 7.6], [0.0, 0.62, 0.0], 39.0),
        Shot::Silhouette => floor([0.0, 0.42, 7.9], [0.0, 0.8, 0.0], 41.0),
        Shot::Above => floor([0.0, 9.0, 0.9], [0.0, 0.0, 0.0], 42.0),
        Shot::GroundSide => follow(mid, [0.0, 1.5, 7.2], [0.0, 0.55, 0.0], 39.0, 0.6),
        Shot::GroundFront => follow(mid, [4.4, 0.95, 3.0], [-0.2, 0.45, 0.0], 38.0, 1.0),
        Shot::Feet => follow(a, [1.1, 0.38, -2.9], [0.1, 0.22, 0.0], 34.0, 0.3),
        Shot::Watch => follow(a, [2.6, 1.7, 3.4], [0.2, 0.85, 0.0], 40.0, 0.6),
        Shot::Mirror | Shot::Far => fixed_camera(shot),
    }
}

fn fixed_camera(shot: Shot) -> Camera {
    if shot == Shot::Mirror {
        Camera::look_at([MIRROR_X, 4.0, 0.13], [MIRROR_X + 0.15, -3.94, -4.18], 31.0)
    } else {
        Camera::look_at([-0.5, 6.0, 43.0], [0.0, 0.9, 0.0], 24.0)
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
        MeshPlacement::new("course", "soil").material(matte([0.76, 0.83, 0.72, 1.0])),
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
