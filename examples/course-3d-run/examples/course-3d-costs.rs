//! What the course costs in a release build: a whole tick, each question a walker asks, and the
//! heap allocations of both.
//!
//! `cargo run --release -p course-3d-run --example course-3d-costs`

use std::{hint::black_box, io::Write, time::Instant};

use course_3d::rehearsal;
use serde_json::{Value, json};
use thrum::{TestGame, prelude::*};
use thrum_test_support::{CountingAllocator, allocations};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

const GROUND: Layer = Layer::new("ground");
const WALKERS: Layer = Layer::new("walkers");
/// Ticks for the crowd to land and spread out before anything is timed.
const SETTLE: u32 = 180;
const TICKS: u32 = 120;
const REPEATS: usize = 9;

fn milliseconds(work: impl FnOnce()) -> f64 {
    let start = Instant::now();
    work();
    start.elapsed().as_secs_f64() * 1_000.0
}

/// The least, the middle and the most of some timings.
fn spread(mut times: Vec<f64>) -> Value {
    times.sort_by(f64::total_cmp);
    let round = |ms: f64| (ms * 1_000.0).round() / 1_000.0;
    json!({"least_ms": round(times[0]), "median_ms": round(times[times.len() / 2]),
           "most_ms": round(times[times.len() - 1])})
}

/// Time one question asked once for every walker, then count what a warmed round allocates.
fn asked(mut round: impl FnMut()) -> Value {
    let times = (0..REPEATS).map(|_| milliseconds(&mut round)).collect();
    let ((), counted) = allocations::count(&mut round);
    let mut row = spread(times);
    row["allocations"] = counted.count.into();
    row
}

fn questions(game: &mut TestGame) -> Result<Value> {
    game.run(
        |space: Space3d<'_>,
         level: Level3d<'_>,
         walkers: Query<'_, (Entity, &Transform3d, &Collider3d)>| {
            let walkers: Vec<_> = walkers
                .iter()
                .filter(|(_, at, _)| at.position.y > -1)
                .map(|(me, at, shape)| (me, at.position, *shape))
                .collect();
            let step = vec3(0.05, -0.05, 0.03);
            let each = |ask: &dyn Fn(Entity, Vec3, &Collider3d)| {
                asked(|| {
                    for (me, at, shape) in &walkers {
                        ask(*me, *at, shape);
                    }
                })
            };
            json!({
                "level_move_shape": each(&|_, at, shape| {
                    black_box(level.move_shape(at, shape, step).on(GROUND).position);
                }),
                "space_move_shape": each(&|me, at, shape| {
                    let moving = space.move_shape(at, shape, step).except(me);
                    black_box(moving.on((GROUND, WALKERS)).position);
                }),
                "within_2_m": each(&|me, at, _| {
                    black_box(space.within(at, 2).on(WALKERS).except(me).count());
                }),
                "nearest": each(&|me, at, _| {
                    black_box(space.nearest(at).on(WALKERS).except(me).first());
                }),
                "touching": each(&|me, _, _| {
                    black_box(space.touching(me).on(WALKERS).any());
                }),
                "ray_12_m": each(&|_, at, _| {
                    let eye = at + Vec3::UP;
                    black_box(space.ray(eye, eye + vec3(9, 0, 8)).on(GROUND).first_hit());
                }),
                "swept_motion": each(&|me, _, _| {
                    black_box(space.motion_of(me).sweep().on(GROUND).first_hit());
                }),
                "ground_height": each(&|_, at, _| {
                    black_box(level.ground_height(at.x, at.z));
                }),
            })
        },
    )
}

fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut out = std::io::stdout().lock();
    for walkers in [100, 1_000] {
        let mut game = rehearsal::start(walkers)?;
        for tick in 1..=SETTLE {
            rehearsal::step(&mut game, tick, false)?;
        }
        let mut times = Vec::new();
        let mut counted = 0;
        for tick in SETTLE + 1..=SETTLE + TICKS {
            let (stepped, made) = allocations::count(|| {
                let start = Instant::now();
                rehearsal::step(&mut game, tick, false)?;
                Result::Ok(start.elapsed().as_secs_f64() * 1_000.0)
            });
            times.push(stepped?);
            counted = made.count;
        }
        let mut row = json!({"walkers": walkers, "tick": spread(times),
                             "allocations_in_the_last_tick": counted});
        row["asked_once_by_every_walker"] = questions(&mut game)?;
        writeln!(out, "{}", serde_json::to_string_pretty(&row)?)?;
    }
    Ok(())
}
