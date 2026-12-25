//! WP5 conformance: groups that settle, sleep, wake and topple, with the cost of 1,000 bodies
//! awake in piles and asleep.

use std::fmt::Write;
use std::hint::black_box;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

use serde_json::{Value, json};
use thrum_core::{StableId, profile::Number as N};
use thrum_dynamics3d::{
    Body, BodyEntry, BodyShape, BodyStep, ContactEvent, Contacts, FixedLevel, Heightfield,
    LevelInput, Piece, PieceBuilder, Settings, StepStats, Turn, Vector3,
};
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

use crate::{
    asymmetric_compound, decode_world, encode_world, state_digest, turn, v,
    wp4::encode_events_digest,
};

const TICKS: u32 = 600;
const REWIND: u32 = 8;
const PIECE_FLOOR: u64 = 10;
const PIECE_TERRAIN: u64 = 20;
const PIECE_LEDGE: u64 = 30;
/// The ball reaches the sleeping crates, and the ledge goes from under a sleeping crate.
const THROW: u32 = 150;
const DROP_LEDGE: u32 = 260;
const BALL: u128 = 500;

fn n(x: f32) -> N {
    N::literal(x)
}

fn cuboid(half: Vector3, at: Vector3) -> Body {
    let shape = BodyShape::Cuboid { half_extents: half };
    Body::solid(shape, N::ONE, at, Turn::IDENTITY).expect("cuboid")
}

fn metre_crate(x: f32, y: f32, z: f32) -> Body {
    cuboid(v(0.5, 0.5, 0.5), v(x, y, z))
}

fn rough_heightfield(width: i32, corner: Vector3) -> Heightfield {
    let heights = (0..width * width)
        .map(|at| n(0.05) * N::from_i32((at % width + at / width * 2) % 4))
        .collect();
    Heightfield::new(width, width, N::ONE, corner, heights).expect("heightfield")
}

/// A box floor, rough terrain beside it and a ledge above the floor, with their identities.
fn level() -> Vec<(u64, Piece)> {
    let mut builder = PieceBuilder::default();
    let mut slab = |at: Vector3, half: [f32; 3]| {
        let edges = [
            v(half[0], 0.0, 0.0),
            v(0.0, half[1], 0.0),
            v(0.0, 0.0, half[2]),
        ];
        builder.solid_box(0, at, edges).expect("slab")
    };
    let floor = slab(v(0.0, -0.5, 0.0), [20.0, 0.5, 20.0]);
    let ledge = slab(v(-14.0, 2.0, 0.0), [1.0, 0.1, 1.0]);
    let terrain = builder
        .heightfield(0, rough_heightfield(17, v(22.0, 0.0, -8.0)))
        .expect("terrain");
    vec![
        (PIECE_FLOOR, floor),
        (PIECE_TERRAIN, terrain),
        (PIECE_LEDGE, ledge),
    ]
}

fn world() -> Vec<BodyEntry> {
    let mut bodies: Vec<(u128, Body)> = Vec::new();
    for at in 0..10_u8 {
        bodies.push((
            100 + u128::from(at),
            metre_crate(0.0, 0.5 + f32::from(at), 0.2),
        ));
    }
    let mut id = 200;
    for row in 0..10_u8 {
        for column in 0..10 - row {
            let x = (f32::from(column) + f32::from(row) * 0.5) * 1.05 - 4.7;
            bodies.push((id, metre_crate(x, 0.5 + f32::from(row), 8.0)));
            id += 1;
        }
    }
    bodies.push((300, metre_crate(-14.0, 2.6, 0.0)));
    // A pile of every shape on the rough terrain.
    let shapes = [
        BodyShape::Sphere { radius: n(0.4) },
        BodyShape::Capsule {
            half_height: n(0.3),
            radius: n(0.25),
        },
        BodyShape::Compound(asymmetric_compound()),
        BodyShape::Cuboid {
            half_extents: v(0.4, 0.3, 0.5),
        },
    ];
    for at in 0..16_u8 {
        let place = v(
            29.0 + f32::from(at % 2) * 0.6,
            1.2 + f32::from(at) * 0.6,
            f32::from(at % 3) * 0.4 - 0.4,
        );
        let shape = shapes[usize::from(at % 4)].clone();
        let mut body =
            Body::solid(shape, N::ONE, place, turn(0.8, 0.2, -0.4, 0.3)).expect("pile body");
        body.linear_damping = n(0.2);
        body.angular_damping = N::ONE;
        bodies.push((400 + u128::from(at), body));
    }
    let entry = |(id, body)| BodyEntry {
        id: StableId(id),
        body,
    };
    bodies.into_iter().map(entry).collect()
}

/// What the script does before `tick`.
fn apply_script(tick: u32, bodies: &mut Vec<BodyEntry>) {
    if tick == THROW {
        let shape = BodyShape::Sphere { radius: n(0.35) };
        let mut body = Body::solid(shape, n(6.0), v(-6.0, 6.3, 0.3), Turn::IDENTITY).expect("ball");
        body.linear = v(18.0, 1.0, 0.0);
        body.angular_damping = N::ONE;
        bodies.push(BodyEntry {
            id: StableId(BALL),
            body,
        });
    }
}

/// The whole level, and the level without its ledge.
struct Levels([(Vec<u64>, FixedLevel); 2]);

impl Levels {
    fn new() -> Self {
        let pieces = level();
        Self([pieces.len(), pieces.len() - 1].map(|count| {
            let (ids, pieces): (Vec<_>, Vec<_>) = pieces[..count].iter().cloned().unzip();
            (ids, FixedLevel::assemble(&pieces))
        }))
    }

    fn at(&self, tick: u32) -> LevelInput<'_> {
        let (ids, level) = &self.0[usize::from(tick >= DROP_LEDGE)];
        LevelInput {
            level,
            layers: 1,
            friction: n(0.6),
            restitution: N::ZERO,
            piece_ids: Some(ids),
            materials: None,
        }
    }
}

struct Run<'a> {
    levels: &'a Levels,
    settings: Settings,
    step: BodyStep,
    bodies: Vec<BodyEntry>,
    contacts: Contacts,
}

impl<'a> Run<'a> {
    fn new(levels: &'a Levels, bodies: Vec<BodyEntry>, contacts: Contacts) -> Self {
        Self {
            levels,
            settings: Settings {
                report_threshold: n(2.0),
                ..Settings::default()
            },
            step: BodyStep::new(),
            bodies,
            contacts,
        }
    }

    /// Advance one tick and return the digests of the world and of its events.
    fn tick(&mut self, tick: u32) -> (u64, u64) {
        apply_script(tick, &mut self.bodies);
        let mut events: Vec<ContactEvent> = Vec::new();
        self.step
            .step_with_level(
                u64::from(tick),
                &self.settings,
                &mut self.bodies,
                Some(self.levels.at(tick)),
                &mut self.contacts,
                &mut events,
            )
            .expect("wp5 step");
        (
            state_digest(&self.bodies, &self.contacts),
            encode_events_digest(&events),
        )
    }

    fn sleeps(&self, ids: std::ops::Range<u128>) -> bool {
        self.bodies
            .iter()
            .filter(|entry| ids.contains(&entry.id.0))
            .all(|entry| entry.body.is_asleep())
    }
}

/// Run the 600-tick scene straight, rewound and restored from saves in contact, asleep and in
/// mid-topple, and emit one digest row a tick.
///
/// # Panics
/// If a step fails, a rewind or restore parts from the straight run, or the scene misses a case.
#[must_use]
pub fn run_wp5_digests() -> String {
    let levels = Levels::new();
    let mut run = Run::new(&levels, world(), Contacts::new());
    let mut digests = Vec::new();
    let mut saves = Vec::new();
    let (mut slept, mut woke, mut quiet_stack_ticks, mut most_asleep) = (0, 0, 0, 0);
    for tick in 1..=TICKS {
        if [4, 40, 120, THROW + 20, THROW + 45, DROP_LEDGE + 5].contains(&(tick - 1)) {
            saves.push((tick, encode_world(&run.bodies, &run.contacts)));
        }
        digests.push(run.tick(tick));
        let stats: StepStats = run.step.stats();
        slept += stats.slept;
        woke += stats.woke;
        most_asleep = most_asleep.max(stats.asleep);
        quiet_stack_ticks += u32::from(run.sleeps(100..110));
        if tick == THROW - 1 {
            assert!(run.sleeps(100..301), "the stacks sleep before the throw");
        }
        if tick == DROP_LEDGE - 1 {
            assert!(run.sleeps(200..301), "the throw leaves the pyramid asleep");
        }
        if tick == DROP_LEDGE {
            assert!(!run.sleeps(300..301), "the crate on the ledge wakes");
            assert!(run.sleeps(200..300), "nothing else does");
        }
    }

    for (from, save) in &saves {
        let (bodies, contacts) = decode_world(save);
        let mut again = Run::new(&levels, bodies, contacts);
        for tick in *from..=TICKS {
            let want = digests[(tick - 1) as usize];
            assert_eq!(again.tick(tick), want, "wp5 from {from}: tick {tick}");
        }
    }
    // A rewind on the step that has already run on, over the blow.
    let (tick, save) = &saves[3];
    let (bodies, contacts) = decode_world(save);
    (run.bodies, run.contacts) = (bodies, contacts);
    for tick in *tick..tick + REWIND {
        let want = digests[(tick - 1) as usize];
        assert_eq!(run.tick(tick), want, "wp5 rewind: tick {tick}");
    }

    let mut out = String::with_capacity(32 * 1024);
    for (at, (world, events)) in digests.iter().enumerate() {
        writeln!(out, "wp5 {} {world:016x} {events:016x}", at + 1).expect("write wp5 digest");
    }
    writeln!(
        out,
        "wp5_witness slept={slept} woke={woke} most_asleep={most_asleep} \
         quiet_stack_ticks={quiet_stack_ticks} restores={}",
        saves.len()
    )
    .expect("write wp5 witness");
    out
}

fn cost_ground(rough: bool) -> FixedLevel {
    let mut builder = PieceBuilder::default();
    let piece = if rough {
        builder.heightfield(0, rough_heightfield(121, v(-60.0, 0.0, -60.0)))
    } else {
        builder.solid_box(
            0,
            v(0.0, -0.5, 0.0),
            [v(60.0, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 60.0)],
        )
    };
    FixedLevel::assemble(&[piece.expect("cost ground")])
}

/// A hundred piles of ten boxes, balls and capsules, dropped loosely above the ground.
fn cost_world() -> Vec<BodyEntry> {
    let place = |at: i32, share: i32, of: i32| {
        N::from_i32(at) * n(5.0) - n(22.5)
            + (N::from_i32(share % of) / N::from_i32(of) - n(0.5)) * n(0.5)
    };
    (0..1000_i32)
        .map(|at| {
            let (pile, height) = (at / 10, at % 10);
            let position = Vector3::new(
                place(pile % 10, at * 37, 11),
                n(0.8) + N::from_i32(height),
                place(pile / 10, at * 53, 13),
            );
            let shape = match at % 4 {
                0 => BodyShape::Sphere { radius: n(0.4) },
                1 => BodyShape::Capsule {
                    half_height: n(0.3),
                    radius: n(0.25),
                },
                _ => BodyShape::Cuboid {
                    half_extents: v(0.4, 0.35, 0.45),
                },
            };
            let mut body =
                Body::solid(shape, N::ONE, position, turn(0.8, 0.2, -0.4, 0.3)).expect("body");
            if at % 4 < 2 {
                // Balls and capsules would roll for a long time on the flat.
                body.linear_damping = n(0.2);
                body.angular_damping = N::ONE;
            }
            BodyEntry {
                id: StableId(u128::from(at.unsigned_abs()) + 1),
                body,
            }
        })
        .collect()
}

/// Time 1,000 bodies in settled piles, held awake or left to sleep.
///
/// The fastest tick is what the work costs. The median also shows what else the machine ran.
fn measure(rough: bool, sleeps: bool) -> Value {
    let level = cost_ground(rough);
    let input = LevelInput {
        level: &level,
        layers: 1,
        friction: n(0.6),
        restitution: N::ZERO,
        piece_ids: None,
        materials: None,
    };
    let mut settings = Settings::default();
    if !sleeps {
        settings.sleep_delay = n(1.0e6);
    }
    let (mut bodies, mut contacts) = (cost_world(), Contacts::new());
    let (mut step, mut events) = (BodyStep::new(), Vec::new());
    let mut advance = |tick: u64| {
        events.clear();
        step.step_with_level(
            tick,
            &settings,
            &mut bodies,
            Some(input),
            &mut contacts,
            &mut events,
        )
        .expect("cost step");
        black_box(&bodies);
        step.stats()
    };
    let settle = 900;
    for tick in 0..settle {
        advance(tick);
    }
    let timed = if sleeps { 400 } else { 60 };
    let mut times = Vec::new();
    let mut stats = StepStats::default();
    for tick in settle..settle + timed {
        let start = Instant::now();
        stats = advance(tick);
        times.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_by(f64::total_cmp);
    json!({
        "scenario": format!(
            "{}_{}",
            if sleeps { "asleep" } else { "awake" },
            if rough { "terrain" } else { "box" }
        ),
        "bodies": bodies.len(),
        "awake": stats.awake,
        "asleep": stats.asleep,
        "candidate_pairs": stats.pairs,
        "active_constraints": stats.active_constraints,
        "solved_points": stats.solved,
        "substeps": settings.substeps,
        "timed_ticks": timed,
        "fastest_ms": times[0],
        "median_ms": times[times.len() / 2],
    })
}

/// The cost of a tick with 1,000 bodies in piles, awake and asleep, on a box and on terrain.
///
/// # Panics
/// If a step or the JSON serialization fails.
#[must_use]
pub fn run_wp5_costs() -> String {
    let rows = [(false, false), (false, true), (true, false), (true, true)]
        .map(|(rough, sleeps)| measure(rough, sleeps));
    serde_json::to_string(&rows).expect("serialize wp5 cost rows")
}
