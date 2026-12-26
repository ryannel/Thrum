//! Cross-target conformance and cost runner for `thrum-dynamics3d`.

mod scenes;
mod wp4;
mod wp5;
pub use scenes::{run_scene_costs, run_scene_digests};
pub use wp4::{run_wp4_costs, run_wp4_digests, run_wp4_vectors};
pub use wp5::{run_wp5_costs, run_wp5_digests};

use std::fmt::Write;
use std::hint::black_box;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

use serde_json::{Value, json};
use thrum_core::{
    StableId,
    profile::{Digest, Number as N, StateBytes, StateDecode, StateEncode, StateReader},
};
use thrum_dynamics3d::{
    Body, BodyEntry, BodyShape, BodyStep, CompoundShape, Contacts, PartShape, Settings, ShapePart,
    Turn, UnitTurn, Vector3,
};
use thrum_sim3d::{CompoundIndex, CompoundPlacement, RayMode, Shape, SweepGap, SweepMode};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

const WP3_TICKS: u32 = 600;
const REWIND_ANCHOR_TICK: u32 = 100;
/// Most bytes a saved scene may take.
const WORLD_BYTES: usize = 1 << 18;

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(N::literal(x), N::literal(y), N::literal(z))
}

fn turn(w: f32, x: f32, y: f32, z: f32) -> Turn {
    Turn::new(N::literal(w), N::literal(x), N::literal(y), N::literal(z)).expect("unit turn")
}

fn uturn(w: f32, x: f32, y: f32, z: f32) -> UnitTurn {
    UnitTurn::new(N::literal(w), N::literal(x), N::literal(y), N::literal(z)).expect("unit turn")
}

fn asymmetric_compound() -> CompoundShape {
    CompoundShape::new(&[
        ShapePart {
            id: 30,
            shape: PartShape::Cuboid {
                half_extents: v(0.4, 0.25, 0.6),
            },
            offset: v(0.75, -0.3, 0.45),
            turn: uturn(0.8, 0.2, -0.4, 0.3),
        },
        ShapePart {
            id: 10,
            shape: PartShape::Sphere {
                radius: N::literal(0.35),
            },
            offset: v(-0.6, 0.4, -0.25),
            turn: uturn(0.9, -0.1, 0.3, 0.2),
        },
        ShapePart {
            id: 20,
            shape: PartShape::Capsule {
                half_height: N::literal(0.5),
                radius: N::literal(0.2),
            },
            offset: v(0.15, 0.55, -0.5),
            turn: uturn(0.6, 0.5, 0.4, -0.3),
        },
    ])
    .expect("valid compound")
}

fn write_vec(out: &mut String, p: Vector3) {
    write!(
        out,
        " {:08x} {:08x} {:08x}",
        p.x.to_bits(),
        p.y.to_bits(),
        p.z.to_bits()
    )
    .expect("write vec");
}

fn write_shape(out: &mut String, shape: Shape) {
    match shape {
        Shape::Sphere { center, radius } => {
            out.push_str(" s");
            write_vec(out, center);
            write!(out, " {:08x}", radius.to_bits()).expect("write radius");
        }
        Shape::Capsule { ends, radius } => {
            out.push_str(" k");
            write_vec(out, ends[0]);
            write_vec(out, ends[1]);
            write!(out, " {:08x}", radius.to_bits()).expect("write radius");
        }
        Shape::Cuboid { center, half_edges } => {
            out.push_str(" b");
            write_vec(out, center);
            for edge in half_edges {
                write_vec(out, edge);
            }
        }
        Shape::Hull { center, axes, .. } => {
            out.push_str(" h");
            write_vec(out, center);
            for axis in axes {
                write_vec(out, axis);
            }
        }
        Shape::Triangle { corners } => {
            out.push_str(" t");
            for corner in corners {
                write_vec(out, corner);
            }
        }
    }
}

/// Produce the `compound` conformance vectors at the origin and a domain corner.
///
/// # Panics
/// If any fixed conformance vector fails to build or query.
#[must_use]
pub fn run_wp3_vectors() -> String {
    let mut out = String::with_capacity(8192);
    let compound = asymmetric_compound();
    let single = CompoundShape::single(PartShape::Capsule {
        half_height: N::literal(0.4),
        radius: N::literal(0.25),
    })
    .expect("single capsule");

    for (label, base) in [
        ("origin", v(0.0, 0.0, 0.0)),
        ("corner", v(32_760.0, -32_760.0, 32_760.0)),
    ] {
        let mut index = CompoundIndex::new();
        index
            .build(&[
                CompoundPlacement {
                    body_id: StableId(20),
                    origin: base + v(1.5, -1.0, 0.5),
                    turn: uturn(0.7, 0.3, -0.5, 0.4),
                    shape: &compound,
                },
                CompoundPlacement {
                    body_id: StableId(10),
                    origin: base + v(-1.75, 0.75, -1.25),
                    turn: uturn(0.9, -0.2, 0.3, -0.1),
                    shape: &single,
                },
            ])
            .expect("compound index build");

        for (slot, collider) in index.colliders().iter().enumerate() {
            let owner = index.slots()[slot];
            write!(
                out,
                "compound/{label}/place/{slot} {} {}",
                owner.body_id.0, owner.part_id
            )
            .expect("write header");
            write_shape(&mut out, collider.shape);
            out.push('\n');
        }

        // Overlap query
        let mut neighbors = Vec::new();
        let probe = Shape::Sphere {
            center: base + v(1.2, -0.8, 0.3),
            radius: N::literal(1.75),
        };
        index
            .index()
            .overlap(probe, None, &mut neighbors)
            .expect("overlap");
        write!(out, "compound/{label}/overlap {}", neighbors.len()).expect("overlap header");
        for n in &neighbors {
            let owner = index.resolve(n.slot).expect("owner");
            write!(
                out,
                " {} {} {} {:08x}",
                n.slot,
                owner.body_id.0,
                owner.part_id,
                n.distance_squared.to_bits()
            )
            .expect("overlap entry");
        }
        out.push('\n');

        // Nearest query
        index
            .index()
            .nearest(base, N::literal(10.0), 4, None, &mut neighbors)
            .expect("nearest");
        write!(out, "compound/{label}/nearest {}", neighbors.len()).expect("nearest header");
        for n in &neighbors {
            let owner = index.resolve(n.slot).expect("owner");
            write!(
                out,
                " {} {} {} {:08x}",
                n.slot,
                owner.body_id.0,
                owner.part_id,
                n.distance_squared.to_bits()
            )
            .expect("nearest entry");
        }
        out.push('\n');

        // Ray query through the compound
        let mut ray_hits = Vec::new();
        index
            .index()
            .ray(
                base + v(1.5, -1.0, -4.0),
                v(0.0, 0.0, 9.0),
                RayMode::All,
                None,
                &mut ray_hits,
            )
            .expect("ray");
        write!(out, "compound/{label}/ray {}", ray_hits.len()).expect("ray header");
        for h in &ray_hits {
            let owner = index.resolve(h.slot).expect("owner");
            write!(
                out,
                " {} {} {} {:08x}",
                h.slot,
                owner.body_id.0,
                owner.part_id,
                h.hit.fraction.to_bits()
            )
            .expect("ray entry");
            write_vec(&mut out, h.hit.point);
            write_vec(&mut out, h.hit.normal);
        }
        out.push('\n');

        // Sweep query across the compound
        let mut sweep_hits = Vec::new();
        let mover = Shape::Sphere {
            center: base + v(1.5, -1.0, -4.0),
            radius: N::literal(0.3),
        };
        index
            .index()
            .sweep(
                mover,
                v(0.0, 0.0, 9.0),
                SweepGap::Tolerance,
                SweepMode::All,
                None,
                &mut sweep_hits,
            )
            .expect("sweep");
        write!(out, "compound/{label}/sweep {}", sweep_hits.len()).expect("sweep header");
        for h in &sweep_hits {
            let owner = index.resolve(h.slot).expect("owner");
            write!(
                out,
                " {} {} {} {:08x} {:08x}",
                h.slot,
                owner.body_id.0,
                owner.part_id,
                h.hit.fraction.to_bits(),
                h.hit.depth.to_bits()
            )
            .expect("sweep entry");
            write_vec(&mut out, h.hit.point);
            write_vec(&mut out, h.hit.normal);
        }
        out.push('\n');
    }

    out
}

fn build_wp3_fixture() -> Vec<BodyEntry> {
    let mut compound_dyn = Body::solid(
        BodyShape::Compound(asymmetric_compound()),
        N::literal(1.5),
        v(-20.0, 15.0, 0.0),
        turn(0.7, 0.3, -0.5, 0.4),
    )
    .expect("compound dyn")
    .with_damping(N::literal(0.4), N::literal(0.6))
    .expect("damping");
    compound_dyn.linear = v(1.2, 0.5, -0.8);
    compound_dyn.angular = v(0.8, -1.2, 0.4);

    let mut capsule_dyn = Body::solid(
        BodyShape::Capsule {
            half_height: N::literal(0.45),
            radius: N::literal(0.2),
        },
        N::literal(2.0),
        v(25.0, 10.0, -5.0),
        turn(0.9, 0.2, 0.3, -0.2),
    )
    .expect("capsule dyn")
    .with_damping(N::literal(0.2), N::literal(0.3))
    .expect("damping");
    capsule_dyn.gravity_scale = N::literal(0.5);

    let mut kin = Body::kinematic(
        BodyShape::Cuboid {
            half_extents: v(0.6, 0.4, 0.5),
        },
        v(-45.0, 0.0, 10.0),
        Turn::IDENTITY,
    )
    .expect("kinematic");
    kin.linear = v(0.5, 0.25, -0.25);
    kin.angular = v(0.0, 0.75, 0.0);

    let static_box = Body::fixed(
        BodyShape::Cuboid {
            half_extents: v(1.0, 0.5, 1.0),
        },
        v(50.0, -5.0, 15.0),
        turn(0.8, 0.0, 0.6, 0.0),
    )
    .expect("static");

    let mut sphere_a = Body::solid(
        BodyShape::Sphere {
            radius: N::literal(0.5),
        },
        N::ONE,
        v(-1.5, 0.0, 0.0),
        Turn::IDENTITY,
    )
    .expect("sphere a");
    sphere_a.linear = v(2.0, 0.0, 0.0);
    sphere_a.gravity_scale = N::ZERO;
    sphere_a.restitution = N::ZERO;
    sphere_a.friction = N::ZERO;

    let mut sphere_b = Body::solid(
        BodyShape::Sphere {
            radius: N::literal(0.5),
        },
        N::ONE,
        v(1.5, 0.0, 0.0),
        Turn::IDENTITY,
    )
    .expect("sphere b");
    sphere_b.linear = v(-1.0, 0.0, 0.0);
    sphere_b.gravity_scale = N::ZERO;
    sphere_b.restitution = N::ZERO;
    sphere_b.friction = N::ZERO;

    vec![
        BodyEntry {
            id: StableId(10),
            body: compound_dyn,
        },
        BodyEntry {
            id: StableId(20),
            body: capsule_dyn,
        },
        BodyEntry {
            id: StableId(30),
            body: kin,
        },
        BodyEntry {
            id: StableId(40),
            body: static_box,
        },
        BodyEntry {
            id: StableId(50),
            body: sphere_a,
        },
        BodyEntry {
            id: StableId(60),
            body: sphere_b,
        },
    ]
}

fn apply_fixture_inputs(tick: u32, bodies: &mut [BodyEntry]) {
    if tick.is_multiple_of(5)
        && let Some(entry) = bodies.iter_mut().find(|e| e.id == StableId(10))
    {
        entry.body.apply_force(v(1.0, 2.0, -0.5));
        entry.body.apply_torque(v(0.2, -0.3, 0.1));
    }
}

fn write_world(bodies: &[BodyEntry], contacts: &Contacts, digest: &mut Digest<'_>) {
    let mut sorted: Vec<&BodyEntry> = bodies.iter().collect();
    sorted.sort_unstable_by_key(|e| e.id);
    u32::try_from(sorted.len())
        .expect("body count fits")
        .encode(digest);
    for entry in &sorted {
        entry.id.0.encode(digest);
        entry.body.encode(digest);
    }
    contacts.encode(digest);
}

fn state_digest(bodies: &[BodyEntry], contacts: &Contacts) -> u64 {
    let mut digest = Digest::default();
    write_world(bodies, contacts, &mut digest);
    digest.finish()
}

fn encode_world(bodies: &[BodyEntry], contacts: &Contacts) -> Vec<u8> {
    let mut bytes = StateBytes::new(WORLD_BYTES);
    bytes.record(|digest| write_world(bodies, contacts, digest));
    bytes.into_bytes().expect("world fits")
}

fn decode_world(bytes: &[u8]) -> (Vec<BodyEntry>, Contacts) {
    read_world(&mut StateReader::new(bytes, WORLD_BYTES).expect("reader"))
}

fn read_world(reader: &mut StateReader<'_>) -> (Vec<BodyEntry>, Contacts) {
    let count = usize::try_from(u32::decode(reader).expect("count")).expect("usize");
    let mut bodies = Vec::with_capacity(count);
    for _ in 0..count {
        let id = StableId(u128::decode(reader).expect("id"));
        let body = Body::decode(reader).expect("body");
        bodies.push(BodyEntry { id, body });
    }
    let contacts = Contacts::decode(reader).expect("contacts");
    (bodies, contacts)
}

/// Run WP3's 600-tick multi-body fixture across straight, 8-tick rewind, and mid-contact
/// fresh-instance restore runs, emitting one canonical digest row per tick.
///
/// # Panics
/// If any step fails or if rewind/restore diverges from the straight run.
#[must_use]
pub fn run_wp3_digests() -> String {
    let settings = Settings::default();
    let mut bodies = build_wp3_fixture();
    let mut contacts = Contacts::new();
    let mut step = BodyStep::new();

    let mut straight = Vec::with_capacity(WP3_TICKS as usize);
    let mut rewind_snapshot: Option<Vec<u8>> = None;
    let mut touch_snapshot: Option<(u32, Vec<u8>)> = None;

    for tick in 1..=WP3_TICKS {
        apply_fixture_inputs(tick, &mut bodies);
        step.step(&settings, &mut bodies, &mut contacts)
            .expect("straight step");
        straight.push(state_digest(&bodies, &contacts));
        if tick == REWIND_ANCHOR_TICK {
            rewind_snapshot = Some(encode_world(&bodies, &contacts));
        }
        if touch_snapshot.is_none()
            && contacts
                .pairs()
                .iter()
                .any(|p| p.touching() && p.kept().iter().any(|pt| pt.normal_impulse > N::ZERO))
        {
            touch_snapshot = Some((tick, encode_world(&bodies, &contacts)));
        }
    }

    let rewind_bytes = rewind_snapshot.expect("rewind anchor");
    let (touch_tick, touch_bytes) = touch_snapshot.expect("touching tick with cached impulse");

    // 8-tick rewind verification (step straight 101..=108 already done, now rewind to 100).
    let (mut rew_bodies, mut rew_contacts) = decode_world(&rewind_bytes);
    for tick in (REWIND_ANCHOR_TICK + 1)..=WP3_TICKS {
        apply_fixture_inputs(tick, &mut rew_bodies);
        step.step(&settings, &mut rew_bodies, &mut rew_contacts)
            .expect("rewind step");
        let got = state_digest(&rew_bodies, &rew_contacts);
        assert_eq!(
            got,
            straight[(tick - 1) as usize],
            "wp3 rewind mismatch at tick {tick}"
        );
    }

    // Mid-contact fresh-instance restore verification.
    let (mut res_bodies, mut res_contacts) = decode_world(&touch_bytes);
    let mut fresh_step = BodyStep::new();
    assert_eq!(
        state_digest(&res_bodies, &res_contacts),
        straight[(touch_tick - 1) as usize],
        "wp3 restore boundary mismatch at tick {touch_tick}"
    );
    for tick in (touch_tick + 1)..=WP3_TICKS {
        apply_fixture_inputs(tick, &mut res_bodies);
        fresh_step
            .step(&settings, &mut res_bodies, &mut res_contacts)
            .expect("restore step");
        let got = state_digest(&res_bodies, &res_contacts);
        assert_eq!(
            got,
            straight[(tick - 1) as usize],
            "wp3 restore mismatch at tick {tick}"
        );
    }

    let mut out = String::with_capacity(24 * 1024);
    for (idx, digest) in straight.iter().enumerate() {
        writeln!(out, "wp3 {} {digest:016x}", idx + 1).expect("write digest");
    }
    writeln!(
        out,
        "wp3_witness rewind_anchor={REWIND_ANCHOR_TICK} touch_tick={touch_tick} straight_600={:016x}",
        straight[(WP3_TICKS - 1) as usize]
    )
    .expect("write witness");
    out
}

fn build_cost_world(count: usize) -> Vec<BodyEntry> {
    let compound = BodyShape::Compound(asymmetric_compound());
    let sphere = BodyShape::Sphere {
        radius: N::literal(0.4),
    };
    let capsule = BodyShape::Capsule {
        half_height: N::literal(0.4),
        radius: N::literal(0.2),
    };
    let cuboid = BodyShape::Cuboid {
        half_extents: v(0.4, 0.3, 0.5),
    };

    let mut bodies = Vec::with_capacity(count);
    let spacing = N::from_i32(6);
    for i in 0..count {
        let col = i32::try_from(i % 25).expect("col");
        let row = i32::try_from((i / 25) % 25).expect("row");
        let layer = i32::try_from(i / 625).expect("layer");
        let pos = Vector3::new(
            N::from_i32(col - 12) * spacing,
            N::from_i32(layer) * spacing + N::from_i32(20),
            N::from_i32(row - 12) * spacing,
        );
        let shape = match i % 4 {
            0 => compound.clone(),
            1 => sphere.clone(),
            2 => capsule.clone(),
            _ => cuboid.clone(),
        };
        let mut body = Body::solid(shape, N::literal(1.5), pos, turn(0.8, 0.2, -0.4, 0.3))
            .expect("cost body")
            .with_damping(N::literal(0.5), N::literal(0.5))
            .expect("damping");
        body.linear = v(0.5, 0.0, -0.25);
        body.angular = v(0.2, -0.3, 0.1);
        bodies.push(BodyEntry {
            id: StableId(u128::try_from(i + 1).expect("id")),
            body,
        });
    }
    bodies
}

fn measure_cost(scenario: &str, count: usize, timed_ticks: u32) -> Value {
    let settings = Settings::default();
    let mut bodies = build_cost_world(count);
    let mut contacts = Contacts::new();
    let mut step = BodyStep::new();

    // Warm up scratch buffers before starting the timer.
    for _ in 0..10 {
        for entry in &mut bodies {
            entry.body.apply_force(v(0.5, 1.0, -0.25));
        }
        step.step(&settings, &mut bodies, &mut contacts)
            .expect("warmup step");
    }

    let start = Instant::now();
    for _ in 0..timed_ticks {
        for entry in &mut bodies {
            entry.body.apply_force(v(0.5, 1.0, -0.25));
        }
        step.step(&settings, &mut bodies, &mut contacts)
            .expect("timed step");
        black_box(&bodies);
    }
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    let stats = step.stats();

    json!({
        "scenario": scenario,
        "bodies": count,
        "awake": stats.awake,
        "indexed_parts": stats.indexed_parts,
        "candidate_pairs": stats.pairs,
        "solved_points": stats.solved,
        "substeps": settings.substeps,
        "timed_ticks": timed_ticks,
        "tick_ms": elapsed_ms / f64::from(timed_ticks),
    })
}

/// Measure warmed step-loop costs for WP3: empty, 100 and 1,000 mixed awake bodies.
///
/// # Panics
/// If JSON serialization fails.
#[must_use]
pub fn run_wp3_costs() -> String {
    let rows = vec![
        measure_cost("empty", 0, 100),
        measure_cost("mixed_100", 100, 60),
        measure_cost("mixed_1000", 1000, 20),
    ];
    serde_json::to_string(&rows).expect("serialize cost rows")
}

/// Wasm export for `wp3-vectors` (JSON-encoded string for `sim2d_browser.mjs`).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
#[must_use]
pub fn wp3_vectors() -> String {
    serde_json::to_string(&run_wp3_vectors()).expect("encode vectors")
}

/// Wasm export for `wp3-digests` (JSON-encoded string for `sim2d_browser.mjs`).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
#[must_use]
pub fn wp3_digests() -> String {
    serde_json::to_string(&run_wp3_digests()).expect("encode digests")
}

/// Wasm export for `wp3-costs` (JSON array string for `sim2d_browser.mjs`).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
#[must_use]
pub fn wp3_costs() -> String {
    run_wp3_costs()
}

/// Wasm export for `wp4-vectors` (JSON-encoded string for `sim2d_browser.mjs`).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
#[must_use]
pub fn wp4_vectors() -> String {
    serde_json::to_string(&run_wp4_vectors()).expect("encode wp4 vectors")
}

/// Wasm export for `wp4-digests` (JSON-encoded string for `sim2d_browser.mjs`).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
#[must_use]
pub fn wp4_digests() -> String {
    serde_json::to_string(&run_wp4_digests()).expect("encode wp4 digests")
}

/// Wasm export for `wp4-costs` (JSON array string for `sim2d_browser.mjs`).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
#[must_use]
pub fn wp4_costs() -> String {
    run_wp4_costs()
}

/// Wasm export for `wp5-digests` (JSON-encoded string for `sim2d_browser.mjs`).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
#[must_use]
pub fn wp5_digests() -> String {
    serde_json::to_string(&run_wp5_digests()).expect("encode wp5 digests")
}

/// Wasm export for `wp5-costs` (JSON array string for `sim2d_browser.mjs`).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
#[must_use]
pub fn wp5_costs() -> String {
    run_wp5_costs()
}

/// Wasm export for `digests <scene>` (JSON-encoded string for `sim2d_browser.mjs`).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
#[must_use]
pub fn scene_digests(name: &str) -> String {
    serde_json::to_string(&run_scene_digests(name)).expect("encode scene digests")
}

/// Wasm export for `costs <scene>` (JSON array string for `sim2d_browser.mjs`).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
#[must_use]
pub fn scene_costs(name: &str) -> String {
    run_scene_costs(name)
}
