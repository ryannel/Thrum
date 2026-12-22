//! Fauna take for FOREST-ASSETS WP6: the herd delivery's deer and hawk in their glade, each moved
//! only by a committed path, the activity it is asked for and what it watches. No pose is written
//! here: ANIMATION's rig poses every animal from the cooked delivery.
//!
//! The store is the one `examples/v1-game/assets/forest-herd-source/restore.py` cooks.
use super::{
    Arc, Built, Camera, ContentStatus, ControlState, Controls, CookedMaterial, Duration, Error,
    MeshPlacement, Ordering, Pool, PoolPlane, SkinnedPlacement, SkyGame, TICK_RATE,
};
use thrum_asset_gpu::{Ground, GroundHit, Label, Published, SkinningRequest, Support};

mod paths;

use paths::{BUCK, FAWN, HAWK_PERCH, HIND, Path, STOP};

/// Seconds of the take: the paces, the stay at the pool and the hawk's flight each run within it.
const SECONDS: f32 = 64.0;
/// Views of the take.
const SHOTS: u8 = 15;
/// The water stands a little below the turf it meets, so the two never share a depth.
const WATER: f32 = -0.012;

pub(super) fn enabled() -> bool {
    thrum_app::sky::browser_query_param("fauna").is_some()
        || option_env!("THRUM_FAUNA").is_some()
        || std::env::var_os("THRUM_FAUNA").is_some()
}

/// The glade is flat wherever an animal goes.
struct Flat;

impl Ground for Flat {
    fn probe(&self, _x: f32, _z: f32, top: f32) -> Option<GroundHit> {
        (top >= 0.0).then_some(GroundHit {
            height: 0.0,
            normal: [0.0, 1.0, 0.0].into(),
        })
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded take time and shot slider"
)]
pub(super) fn build(measure: bool, skinning: SkinningRequest) -> Result<Built, Box<dyn Error>> {
    let mut controls = Controls::new();
    let shot = controls
        .slider("clearing.shot", "Fauna view", 0.0..=f32::from(SHOTS - 1))
        .default(0.0)
        .step(1.0)
        .add()?;
    let time = controls
        .slider("clearing.sample", "Fixed sample (-1 plays)", -1.0..=SECONDS)
        .default(-1.0)
        .add()?;
    let state = Arc::new(ControlState::default());
    let control = Arc::clone(&state);
    let herd = Arc::new(paths::herd());
    let hawk = Arc::new(paths::hawk());
    let first = camera(0, &herd, &hawk, 0.0);
    let game = SkyGame::new(controls, first, move |c, sky| {
        let view = c.get(shot).round() as u32;
        // A low, warm sun: beside or ahead of the camera, and behind the animals when backlit.
        (sky.sun_elevation_degrees, sky.sun_azimuth_degrees) = light(view);
        sky.exposure_compensation_ev = 0.4;
        control.shot.store(view, Ordering::Relaxed);
        control.time.store(c.get(time).to_bits(), Ordering::Relaxed);
    })
    .with_ground(None)
    .with_tick_duration(Duration::from_secs_f64(1.0 / f64::from(TICK_RATE)))?;
    let period = (SECONDS * TICK_RATE) as u64;
    let clock = move |s: &ControlState, tick: u64, alpha: f32| {
        let fixed = f32::from_bits(s.time.load(Ordering::Relaxed));
        if fixed >= 0.0 {
            super::tick_at(fixed)
        } else {
            (tick % period, alpha)
        }
    };
    let mut skins = Vec::new();
    for (animal, path) in herd.iter().enumerate() {
        let (skin, coat, scale) = match animal {
            BUCK => ("herd/deer/skin", "herd/deer-coat", 1.0),
            HIND => ("herd/hind/skin", "herd/hind-coat", 1.0),
            _ => ("herd/hind/skin", "herd/hind-coat", paths::FAWN_SCALE),
        };
        let (path, state) = (path.clone(), Arc::clone(&state));
        skins.push(
            SkinnedPlacement::new(
                MeshPlacement::new(skin, coat)
                    .material(matte(0.86))
                    .scale(scale),
                "herd/deer/skeleton",
                "herd/deer/clip",
            )
            .moved_by("herd/deer/locomotion", 1 + animal as u64, 0, move |tick| {
                path.at(tick)
            })
            .on_ground(Arc::new(Flat))
            .presented_at(move |time| clock(&state, time.tick, time.alpha)),
        );
    }
    let (path, held) = (Arc::clone(&hawk), Arc::clone(&state));
    skins.push(
        SkinnedPlacement::new(
            MeshPlacement::new("herd/hawk/skin", "herd/hawk-coat").material(matte(0.8)),
            "herd/hawk/skeleton",
            "herd/hawk/clip",
        )
        .moved_by("herd/hawk/locomotion", 4, 0, move |tick| path.at(tick))
        .presented_at(move |time| clock(&held, time.tick, time.alpha)),
    );
    let (game, stats) = game.with_skinned_meshes_request(glade(), skins, measure, skinning)?;
    let game = game.with_endpoint_camera(move |source, alpha| {
        let (tick, alpha) = clock(&state, source.tick, alpha);
        #[expect(clippy::cast_precision_loss, reason = "a short take in ticks")]
        let seconds = (tick as f32 + alpha) / TICK_RATE;
        camera(state.shot.load(Ordering::Relaxed), &herd, &hawk, seconds)
    });
    let pool = Pool::new(PoolPlane {
        level: WATER,
        min: [paths::POOL[0] - 10.4, paths::POOL[1] - 5.4],
        max: [paths::POOL[0] + 10.4, paths::POOL[1] + 5.4],
    });
    Ok((
        game.with_contribution(Box::new(pool), || ContentStatus::Drawn(1)),
        stats,
    ))
}

/// Sun elevation and azimuth of a view.
fn light(view: u32) -> (f32, f32) {
    match view {
        // Backlit: the camera looks south, into a sun low behind the animals.
        2 | 7 | 11 => (15.0, 172.0),
        // The drinkers face north, so their near flank takes a western sun.
        6 | 8 => (19.0, 232.0),
        _ => (19.0, 142.0),
    }
}

/// The paces from the side, three-quarters on, backlit, and close on the feet, then the small hind
/// from the side and close; at the pool, the drinkers from the side and backlit across the water,
/// and close on their feet and muzzles; the bedding hind from the side, backlit and close; and the
/// hawk on its perch, in the air and landing.
fn camera(view: u32, herd: &[Path; 3], hawk: &Path, seconds: f32) -> Camera {
    let near = |animal: usize, eye: [f32; 3], target: [f32; 3], fov: f32| {
        let at = herd[animal].eased(seconds);
        Camera::look_at(
            [at[0] + eye[0], eye[1], at[2] + eye[2]],
            [at[0] + target[0], target[1], at[2] + target[2]],
            fov,
        )
    };
    let stood = |animal: usize, eye: [f32; 3], target: [f32; 3], fov: f32| {
        let at = STOP[animal];
        Camera::look_at(
            [at[0] + eye[0], eye[1], at[1] + eye[2]],
            [at[0] + target[0], target[1], at[1] + target[2]],
            fov,
        )
    };
    let bedded = |animal: usize, eye: [f32; 3], target: [f32; 3], fov: f32| {
        let at = herd[animal].bed();
        Camera::look_at(
            [at[0] + eye[0], eye[1], at[2] + eye[2]],
            [at[0] + target[0], target[1], at[2] + target[2]],
            fov,
        )
    };
    let bird = |eye: [f32; 3], target: [f32; 3], fov: f32| {
        let at = hawk.eased(seconds);
        Camera::look_at(
            [at[0] + eye[0], at[1] + eye[1], at[2] + eye[2]],
            [at[0] + target[0], at[1] + target[1], at[2] + target[2]],
            fov,
        )
    };
    match view {
        0 => near(HIND, [0.6, 1.25, 6.6], [0.6, 0.72, 0.0], 38.0),
        1 => near(BUCK, [3.0, 1.25, 2.3], [0.1, 0.78, 0.0], 46.0),
        2 => near(HIND, [0.9, 0.95, -6.8], [0.5, 0.80, 0.0], 36.0),
        3 => near(BUCK, [0.4, 0.40, 2.7], [0.1, 0.36, 0.0], 40.0),
        4 => near(FAWN, [0.3, 0.75, 3.3], [0.1, 0.42, 0.0], 38.0),
        5 => near(FAWN, [1.9, 0.38, 1.7], [0.0, 0.28, 0.0], 38.0),
        6 => stood(BUCK, [-4.6, 1.15, 0.4], [0.3, 0.62, -0.25], 38.0),
        7 => stood(HIND, [1.7, 0.95, -6.2], [0.0, 0.60, 0.0], 36.0),
        8 => stood(BUCK, [-1.9, 0.45, -0.35], [0.0, 0.26, -0.5], 40.0),
        9 => bedded(HIND, [0.2, 1.2, 5.0], [0.0, 0.52, 0.0], 38.0),
        10 => bedded(FAWN, [2.0, 0.75, 2.1], [0.0, 0.32, 0.0], 38.0),
        11 => bedded(BUCK, [2.2, 0.85, -3.6], [0.0, 0.45, 0.0], 40.0),
        12 => Camera::look_at(
            [
                HAWK_PERCH[0] + 0.95,
                HAWK_PERCH[1] + 0.45,
                HAWK_PERCH[2] + 1.15,
            ],
            [HAWK_PERCH[0] + 0.02, HAWK_PERCH[1] + 0.20, HAWK_PERCH[2]],
            38.0,
        ),
        13 => bird([0.9, 0.35, 2.6], [0.05, 0.22, 0.0], 38.0),
        _ => {
            let to = paths::HAWK_LANDING;
            Camera::look_at(
                [to[0] + 1.35, to[1] + 0.45, to[2] + 1.65],
                [to[0] - 0.12, to[1] + 0.20, to[2]],
                42.0,
            )
        }
    }
}

fn matte(roughness: f32) -> CookedMaterial {
    CookedMaterial {
        base_colour: [1.0; 4],
        roughness,
        metalness: 0.0,
    }
}

/// A repeatable scatter in 0 to 1.
fn scatter(a: i32, b: i32, salt: u32) -> f32 {
    let mut h = (a.cast_unsigned())
        .wrapping_mul(0x8da6_b343)
        .wrapping_add(b.cast_unsigned().wrapping_mul(0xd816_3841))
        .wrapping_add(salt.wrapping_mul(0xcb1a_b31f));
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    f32::from(((h ^ (h >> 15)) & 0xffff) as u16) / 65_535.0
}

/// The glade's height at a place on its open ground, which rises only beyond the animals.
fn rise(x: f32, z: f32) -> f32 {
    let smooth = |u: f32| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    let beside = if z > -12.0 { z.abs() - 13.0 } else { -12.0 - z };
    let away = (x.abs() - 44.0).max(0.0).hypot(beside.max(0.0));
    let roll = 0.5 + 0.5 * (x * 0.071 + 1.3 * (z * 0.043).sin()).sin() * (z * 0.083).cos();
    smooth(away / 34.0) * (3.0 + 5.0 * roll) + smooth(away / 9.0) * 0.35 * roll
}

#[expect(clippy::cast_precision_loss, reason = "a small grid")]
fn glade() -> Vec<MeshPlacement> {
    let mut scene = vec![
        MeshPlacement::new("glade/glade", "glade/glade-ground").material(matte(0.98)),
        MeshPlacement::new("glade/snag", "glade/glade-wood")
            .at(HAWK_PERCH)
            .material(matte(0.95)),
        MeshPlacement::new("glade/snag", "glade/glade-wood")
            .at(paths::HAWK_LANDING)
            .material(matte(0.95)),
    ];
    // Turf where the animals go, tall grass round it, and none in the water.
    for i in -30..24 {
        for j in -9..9 {
            let (x, z) = (i as f32 * 1.75 + 0.4, j as f32 * 1.75);
            let (x, z) = (x + scatter(i, j, 1) * 0.6, z + scatter(i, j, 2) * 0.6);
            if paths::inside_pool(x, z) > -1.05 {
                continue;
            }
            let open = (-8.0..8.5).contains(&z);
            let place = |name| {
                MeshPlacement::new(name, "glade/glade-grass")
                    .yaw_degrees(scatter(i, j, 3) * 360.0)
                    .at([x, rise(x, z), z])
                    .material(matte(0.9))
            };
            // The tall grass hides the ground it stands on, so no turf is drawn beneath it.
            if (-9.5..10.0).contains(&z) {
                scene.push(place("glade/turf").scale(1.0 + 0.4 * scatter(i, j, 4)));
            }
            if !open || scatter(i, j, 5) > 0.97 {
                scene.push(place("glade/sward").scale(0.65 + 0.6 * scatter(i, j, 6)));
            }
        }
    }
    // A wood all round, thickest behind.
    for i in -12..17 {
        for j in -7..14 {
            let (x, z) = (i as f32 * 6.5, j as f32 * 6.0);
            let (x, z) = (x + scatter(i, j, 7) * 5.0, z + scatter(i, j, 8) * 5.0);
            // None on the sunny side, where it would shade the glade.
            if (-17.0..58.0).contains(&z) && (-52.0..80.0).contains(&x) {
                continue;
            }
            let young = scatter(i, j, 9) < 0.35;
            scene.push(
                MeshPlacement::new(
                    if young {
                        "glade/spruce_young"
                    } else {
                        "glade/spruce"
                    },
                    "glade/glade-needles",
                )
                .scale(0.75 + 0.6 * scatter(i, j, 10))
                .yaw_degrees(scatter(i, j, 11) * 360.0)
                .at([x, rise(x, z) - 0.1, z])
                .material(matte(0.95)),
            );
        }
    }
    scene
}
