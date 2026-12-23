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
#[cfg(target_os = "macos")]
mod native_rig;
#[cfg(target_os = "macos")]
mod ragdoll;

mod fauna;
mod gait;
mod ground;
mod herd;
mod route;
mod views;

use gait::{MIRROR_X, mirror};
use route::{
    Route, TICK_RATE,
    activity::{self, Actor, Rig, SCENARIO_SECONDS},
    tick_at,
};

/// The cooked locomotion set the fixture animals play.
const LOCOMOTION: &str = "roe/locomotion";
/// The cooked locomotion set the two-legged fixture plays.
const WALKER_LOCOMOTION: &str = "walker/locomotion";
/// The entity of the first body of the activity take; the two fixture animals are 1 and 2.
const FIRST_ACTOR: u64 = 3;
/// Seconds a played scenario stands still at the end of the routes before it starts again.
const REST_SECONDS: f32 = 2.0;

#[cfg_attr(
    target_os = "macos",
    expect(clippy::print_stderr, reason = "report the inspection outcome")
)]
fn main() {
    #[cfg(target_os = "macos")]
    if std::env::var_os("THRUM_NATIVE_RIG_PROBE").is_some() {
        if let Err(error) = native_rig::probe() {
            eprintln!("native rig probe: {error}");
            std::process::exit(1);
        }
        return;
    }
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
    let config = thrum_app::Config::new("fauna-clearing", "Roe clearing");
    let build = || {
        let isolate = thrum_app::sky::browser_query_param("isolate").is_some();
        build(isolate)
            .map(|(game, _)| game)
            .map_err(thrum_app::sky::SkyBuildError::Scene)
    };
    #[cfg(target_os = "macos")]
    if let Some(path) = std::env::var_os(thrum_app::sky::REPLAY_VARIABLE) {
        return thrum_app::sky::run_replay(config.name, build, std::path::Path::new(&path));
    }
    thrum_app::sky::run(config, build);
}

type Built = (SkyGame, Arc<Mutex<CookedStats>>);

fn requested_skinning() -> thrum_asset_gpu::SkinningRequest {
    let raw = thrum_app::sky::browser_query_param("skinning")
        .or_else(|| option_env!("THRUM_SKINNING").map(str::to_owned))
        .or_else(|| std::env::var("THRUM_SKINNING").ok());
    raw.as_deref()
        .and_then(thrum_asset_gpu::SkinningRequest::parse)
        .unwrap_or(thrum_asset_gpu::SkinningRequest::Auto)
}

fn build(isolate_skin_draw: bool) -> Result<Built, Box<dyn Error>> {
    let skinning = requested_skinning();
    #[cfg(target_os = "macos")]
    if native_rig::enabled() {
        return native_rig::build(isolate_skin_draw, skinning);
    }
    #[cfg(target_os = "macos")]
    if ragdoll::enabled() {
        return ragdoll::build(isolate_skin_draw, skinning);
    }
    if fauna::enabled() {
        return fauna::build(isolate_skin_draw, skinning);
    }
    if route::gather::enabled() {
        return route::gather::build(isolate_skin_draw, skinning);
    }
    if views::enabled() {
        return views::build(isolate_skin_draw, skinning);
    }
    if herd::enabled() {
        return herd::build(isolate_skin_draw, true, skinning);
    }
    build_on(isolate_skin_draw, true, skinning)
}

/// The clearing, its animals standing on the published ground when `grounded`; without it they
/// are posed as on flat ground at the committed height, for the cost pair of ANIMATION WP2.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the shot slider admits only finite integers from 0 to 20"
)]
fn build_on(
    isolate_skin_draw: bool,
    grounded: bool,
    skinning: thrum_asset_gpu::SkinningRequest,
) -> Result<Built, Box<dyn Error>> {
    let mut controls = Controls::new();
    let side = controls
        .slider(
            "clearing.shot",
            "View (activity 9-18, follow 19-20)",
            0.0..=20.0,
        )
        .default(0.0)
        .step(1.0)
        .add()?;
    let time = controls
        .slider(
            "clearing.sample",
            "Fixed sample (-1 plays)",
            -1.0..=SCENARIO_SECONDS,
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
    .with_land_colour(LAND)
    .with_tick_duration(Duration::from_secs_f64(1.0 / f64::from(TICK_RATE)))?;
    let routes = Route::pair();
    let actors = activity::actors();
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
    for (actor, entity) in actors.iter().zip(FIRST_ACTOR..) {
        let state = Arc::clone(&state);
        let route = actor.route.clone();
        let (placement, locomotion) = match actor.rig {
            Rig::Roe => (
                SkinnedPlacement::new(
                    coat(actor.coat).scale(actor.scale),
                    "roe/skeleton",
                    "roe/clip",
                ),
                LOCOMOTION,
            ),
            Rig::Walker => (
                SkinnedPlacement::new(clothes(), "walker/skeleton", "walker/clip"),
                WALKER_LOCOMOTION,
            ),
        };
        skins.push(
            placement
                .moved_by(locomotion, entity, 0, move |tick| route.at(tick))
                .on_ground(Arc::clone(&ground))
                .presented_at(move |time| state.presented(time.tick, time.alpha)),
        );
    }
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
    let (game, stats) =
        game.with_skinned_meshes_request(landscape(), skins, isolate_skin_draw, skinning)?;
    let follow = Arc::clone(&state);
    let game = game.with_endpoint_camera(move |source, alpha| {
        let shot = Shot::from_index(follow.shot.load(Ordering::Relaxed));
        let (tick, alpha) = follow.presented(source.tick, alpha);
        let animals = [&routes[0], &routes[1]].map(|r| r.presented(tick, alpha));
        let actors = actors
            .each_ref()
            .map(|a: &Actor| a.route.presented(tick, alpha));
        let seconds = (f32::from(u16::try_from(tick).expect("short scenario")) + alpha) / TICK_RATE;
        camera(shot, animals, actors, seconds - activity::ACTIVITY_START)
    });
    let pool = Pool::new(PoolPlane {
        level: 0.0,
        min: [MIRROR_X - 3.1, -3.1],
        max: [MIRROR_X + 3.1, -0.8],
    })
    .shown_when(move || Shot::from_index(state.shot.load(Ordering::Relaxed)).shows_pool());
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

/// The two-legged fixture's clothes: its mesh's palette in the coat texture, as cooked.
fn clothes() -> MeshPlacement {
    dressed("walker/skin")
}

fn human_clothes() -> MeshPlacement {
    dressed("human/skin")
}

fn dressed(skin: &str) -> MeshPlacement {
    MeshPlacement::new(skin, "coat").material(CookedMaterial {
        base_colour: [1.0, 1.0, 1.0, 1.0],
        roughness: 0.78,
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
        let start = match Shot::from_index(self.shot.load(Ordering::Relaxed)) {
            Shot::Tail | Shot::Bank => activity::ACTIVITY_START,
            _ => 0.0,
        };
        let period = ((SCENARIO_SECONDS - start + REST_SECONDS) * TICK_RATE) as u64;
        ((start * TICK_RATE) as u64 + tick % period, alpha)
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
    DrinkSide,
    DrinkFront,
    DrinkFeet,
    RestSide,
    RestFeet,
    PairSide,
    PairFeet,
    WalkerSide,
    WalkerFront,
    WalkerFeet,
    Tail,
    Bank,
}

/// Shots in index order.
const SHOTS: [Shot; 21] = [
    Shot::Side,
    Shot::Silhouette,
    Shot::Mirror,
    Shot::Far,
    Shot::Above,
    Shot::GroundSide,
    Shot::GroundFront,
    Shot::Feet,
    Shot::Watch,
    Shot::DrinkSide,
    Shot::DrinkFront,
    Shot::DrinkFeet,
    Shot::RestSide,
    Shot::RestFeet,
    Shot::PairSide,
    Shot::PairFeet,
    Shot::WalkerSide,
    Shot::WalkerFront,
    Shot::WalkerFeet,
    Shot::Tail,
    Shot::Bank,
];

impl Shot {
    #[expect(clippy::cast_possible_truncation, reason = "21 shots")]
    fn index(self) -> u32 {
        SHOTS.iter().position(|&s| s == self).unwrap_or(0) as u32
    }

    fn from_index(index: u32) -> Self {
        SHOTS.get(index as usize).copied().unwrap_or(Self::Side)
    }

    /// The pool is drawn for the reflection witness and behind the activity take.
    fn shows_pool(self) -> bool {
        self == Self::Mirror || self.index() >= Self::DrinkSide.index()
    }
}

/// The camera of `shot`, following the animals drawn at `animals`. The flat-floor shots follow
/// their midpoint on the floor; the ground shots follow it over the course: from the side, from
/// ahead looking back along the slope, close on the first animal's feet from the side slope's
/// downhill side, and on the first animal as it watches. The activity shots follow the body each
/// watches, drawn at `actors`: the drinker from the west, the drinker and the lier from across the
/// pool, close on the drinker's feet, the lier from the east and close on its feet, the small roe
/// and the full-size one from the side and close on their feet, and the walker from the side, from
/// ahead and close on its feet.
fn camera(shot: Shot, animals: [[f32; 3]; 2], actors: [[f32; 3]; 5], seconds: f32) -> Camera {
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
    let ease = |start: f32, end: f32| {
        let t = ((seconds - start) / (end - start)).clamp(0.0_f32, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    match shot {
        Shot::Tail => {
            // Catch up, duck beside the walker, move around while they stop, then fall back.
            let near = ease(0., 6.) - ease(19., 25.);
            let side = ease(4., 15.) - ease(19., 27.);
            let crouch = ease(4., 7.) - ease(11., 14.) + ease(16., 19.) - ease(22., 25.);
            // Come alongside, with the moving herd and the pool as ground references.
            let angle = 1.86 + 0.97 * side - 0.65 * ease(21., 27.);
            let distance = 3.4 - 0.85 * near;
            follow(
                actors[activity::WALKER],
                [
                    -angle.cos() * distance,
                    1.55 - 0.7 * crouch,
                    angle.sin() * distance,
                ],
                [0.08, 0.94 - 0.18 * crouch, 0.0],
                55.0,
                0.65,
            )
        }
        Shot::Bank => {
            // Stay on the far bank. Crouch at the edge, then follow the second animal's rise.
            let drinker = actors[activity::DRINKER];
            let lier = actors[activity::LIER];
            let near = ease(0., 11.) - ease(21., 27.);
            let watch = 0.45 - 0.15 * ease(6., 11.) + 0.26 * ease(14., 18.) - 0.28 * ease(21., 26.);
            let x = 11.6 + 2.15 * ease(0., 11.) + 1.45 * ease(13., 23.);
            let z = -6.1 + 1.94 * near;
            Camera::look_at(
                [x, ground::height(x, z) + 1.58 - 0.87 * near, z],
                [
                    drinker[0] + (lier[0] - drinker[0]) * watch,
                    0.63 - 0.22 * near + 0.30 * (ease(15., 18.) - ease(19., 22.)),
                    drinker[2] + (lier[2] - drinker[2]) * watch,
                ],
                51.,
            )
        }
        Shot::Side => floor([0.0, 1.45, 7.6], [0.0, 0.62, 0.0], 39.0),
        Shot::Silhouette => floor([0.0, 0.42, 7.9], [0.0, 0.8, 0.0], 41.0),
        Shot::Above => floor([0.0, 9.0, 0.9], [0.0, 0.0, 0.0], 42.0),
        Shot::GroundSide => follow(mid, [0.0, 1.5, 7.2], [0.0, 0.55, 0.0], 39.0, 0.6),
        Shot::GroundFront => follow(mid, [4.4, 0.95, 3.0], [-0.2, 0.45, 0.0], 38.0, 1.0),
        Shot::Feet => follow(a, [1.1, 0.38, -2.9], [0.1, 0.22, 0.0], 34.0, 0.3),
        Shot::Watch => follow(a, [2.6, 1.7, 3.4], [0.2, 0.85, 0.0], 40.0, 0.6),
        Shot::DrinkSide => follow(
            actors[activity::DRINKER],
            [-4.6, 1.25, 1.2],
            [0.0, 0.5, -0.1],
            38.0,
            0.6,
        ),
        Shot::DrinkFront => {
            let (d, l) = (actors[activity::DRINKER], actors[activity::LIER]);
            let mid = [f32::midpoint(d[0], l[0]), 0.0, f32::midpoint(d[2], l[2])];
            follow(mid, [0.2, 1.5, -3.9], [0.0, 0.45, 0.6], 44.0, 1.0)
        }
        Shot::DrinkFeet => follow(
            actors[activity::DRINKER],
            [-1.9, 0.42, 0.9],
            [0.0, 0.22, -0.25],
            36.0,
            0.3,
        ),
        Shot::RestSide => follow(
            actors[activity::LIER],
            [4.7, 1.1, 0.9],
            [0.0, 0.4, 0.0],
            38.0,
            0.6,
        ),
        Shot::RestFeet => follow(
            actors[activity::LIER],
            [2.7, 0.75, -1.0],
            [0.0, 0.25, 0.0],
            40.0,
            0.3,
        ),
        Shot::PairSide | Shot::PairFeet => {
            let (s, f) = (actors[activity::SMALL], actors[activity::BESIDE]);
            let mid = [f32::midpoint(s[0], f[0]), 0.0, f32::midpoint(s[2], f[2])];
            if shot == Shot::PairSide {
                follow(mid, [0.0, 1.2, 5.6], [0.0, 0.45, 0.0], 38.0, 0.6)
            } else {
                follow(mid, [0.6, 0.45, 3.4], [0.0, 0.2, 0.0], 36.0, 0.3)
            }
        }
        Shot::WalkerSide => follow(
            actors[activity::WALKER],
            [0.0, 1.25, 4.6],
            [0.0, 0.8, 0.0],
            38.0,
            0.6,
        ),
        Shot::WalkerFront => follow(
            actors[activity::WALKER],
            [3.6, 1.0, 1.5],
            [0.0, 0.7, 0.0],
            38.0,
            0.6,
        ),
        Shot::WalkerFeet => follow(
            actors[activity::WALKER],
            [0.4, 0.5, 2.3],
            [0.0, 0.3, 0.0],
            36.0,
            0.3,
        ),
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

/// The soil texture's mean colour under the floor's tint, for the land beyond the floor.
const LAND: [f32; 3] = [0.13, 0.13, 0.05];

fn landscape() -> Vec<MeshPlacement> {
    let matte = |base_colour| CookedMaterial {
        base_colour,
        roughness: 0.98,
        metalness: 0.0,
    };
    let mut scene = vec![
        MeshPlacement::new("floor", "soil").material(matte([0.76, 0.83, 0.72, 1.0])),
        MeshPlacement::new("course", "soil").material(matte([0.76, 0.83, 0.72, 1.0])),
        MeshPlacement::new("shore", "soil").material(matte([0.76, 0.83, 0.72, 1.0])),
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
