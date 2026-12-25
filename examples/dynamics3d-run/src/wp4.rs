//! WP4 conformance vectors (`manifold`), 600-tick mixed-scene world/event digests,
//! and active-contact step-cost baselines for `thrum-dynamics3d`.

use std::fmt::Write;
use std::hint::black_box;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

use serde_json::{Value, json};
use thrum_core::{
    StableId,
    profile::{Digest, Number as N, StateEncode},
};
use thrum_dynamics3d::{
    Body, BodyEntry, BodyShape, BodyStep, CompoundShape, ContactEvent, ContactEventKind,
    ContactPartner, ContactTarget, Contacts, FixedLevel, Heightfield, LevelInput, MeshPlacement,
    MeshSource, PartShape, PieceBuilder, Settings, ShapePart, Turn, UnitTurn, Vector3,
    contact_manifold,
};
use thrum_sim3d::Shape;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

use crate::{asymmetric_compound, decode_world, encode_world, state_digest, turn, v, write_vec};

const WP4_TICKS: u32 = 600;
const WP4_REWIND_ANCHOR: u32 = 120;

const PIECE_FLOOR: u64 = 1;
const PIECE_SLOPE: u64 = 2;
const PIECE_TERRAIN: u64 = 3;

fn n(x: f32) -> N {
    N::literal(x)
}

/// Produce the `manifold` conformance vectors across all 9 unordered shape pairs
/// in both argument orders at the origin and at a corner of the query domain.
///
/// # Panics
/// If any fixed manifold vector fails.
#[must_use]
pub fn run_wp4_vectors() -> String {
    let mut out = String::with_capacity(16 * 1024);
    let margin = n(0.05);
    let bases = [
        ("origin", v(0.0, 0.0, 0.0)),
        ("corner", v(32_740.0, -32_740.0, 32_740.0)),
    ];

    for (label, base) in bases {
        let sphere_a = Shape::Sphere {
            center: base + v(0.0, 0.5, 0.0),
            radius: n(0.5),
        };
        let sphere_b = Shape::Sphere {
            center: base + v(0.0, -0.49, 0.0),
            radius: n(0.5),
        };
        let cap_a = Shape::Capsule {
            ends: [base + v(-0.4, 0.25, 0.0), base + v(0.4, 0.25, 0.0)],
            radius: n(0.25),
        };
        let cap_b = Shape::Capsule {
            ends: [base + v(0.0, -0.25, -0.4), base + v(0.0, -0.25, 0.4)],
            radius: n(0.25),
        };
        let box_a = Shape::Cuboid {
            center: base + v(0.0, 0.5, 0.0),
            half_edges: [v(0.5, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 0.5)],
        };
        let box_b = Shape::Cuboid {
            center: base + v(0.0, -0.5, 0.0),
            half_edges: [v(2.0, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 2.0)],
        };
        let tri = Shape::Triangle {
            corners: [
                base + v(-4.0, 0.0, -4.0),
                base + v(-4.0, 0.0, 4.0),
                base + v(6.0, 0.0, 0.0),
            ],
        };

        let pairs = [
            ("sphere-sphere", sphere_a, sphere_b),
            ("sphere-capsule", sphere_a, cap_b),
            ("sphere-cuboid", sphere_a, box_b),
            ("sphere-triangle", sphere_a, tri),
            ("capsule-capsule", cap_a, cap_b),
            ("capsule-cuboid", cap_a, box_b),
            ("capsule-triangle", cap_a, tri),
            ("cuboid-cuboid", box_a, box_b),
            ("cuboid-triangle", box_a, tri),
        ];

        for (name, a, b) in pairs {
            for (ord, first, second) in [("ab", a, b), ("ba", b, a)] {
                let m = contact_manifold(first, second, margin).expect("manifold vector");
                write!(out, "manifold/{label}/{name}/{ord} {}", m.count).expect("hdr");
                write_vec(&mut out, m.normal);
                for pt in m.points() {
                    write_vec(&mut out, pt.point);
                    write!(out, " {:08x} {:08x}", pt.separation.to_bits(), pt.feature).expect("pt");
                }
                out.push('\n');
            }
        }
    }
    out
}

fn build_wp4_level() -> FixedLevel {
    let mut pb = PieceBuilder::default();

    // Piece 0 (PIECE_FLOOR): horizontal box floor on x in [-10, 10], z in [-10, 10], top at y = 0.
    let floor = pb
        .solid_box(
            0,
            v(0.0, -0.5, 0.0),
            [v(10.0, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 10.0)],
        )
        .expect("floor");

    // Piece 1 (PIECE_SLOPE): 3-4-5 slope mesh on x in [12, 22], z in [-4, 4].
    let t_x = v(0.8, -0.6, 0.0);
    let t_z = v(0.0, 0.0, 1.0);
    let origin_slope = v(15.0, 4.0, 0.0);
    let c0 = origin_slope + t_x * n(-2.0) + t_z * n(-4.0);
    let c1 = origin_slope + t_x * n(-2.0) + t_z * n(4.0);
    let c2 = origin_slope + t_x * n(8.0) + t_z * n(4.0);
    let c3 = origin_slope + t_x * n(8.0) + t_z * n(-4.0);
    let slope_src =
        MeshSource::new(vec![c0, c1, c2, c3], vec![[0, 1, 2], [0, 2, 3]]).expect("slope");
    let slope = pb
        .mesh(0, &slope_src, MeshPlacement::IDENTITY)
        .expect("slope piece");

    // Piece 2 (PIECE_TERRAIN): 8x8 bowled heightfield centered at (-18, 0, 0).
    let mut heights = Vec::with_capacity(81);
    for gz in 0..9 {
        for gx in 0..9 {
            let x = (gx as f32) - 4.0;
            let z = (gz as f32) - 4.0;
            heights.push(n(0.08 * (x * x + z * z)));
        }
    }
    let hf = Heightfield::new(9, 9, n(1.0), v(-22.0, 0.0, -4.0), heights).expect("hf");
    let terrain = pb.heightfield(0, hf).expect("terrain piece");

    FixedLevel::assemble(&[floor, slope, terrain])
}

fn build_wp4_fixture() -> Vec<BodyEntry> {
    // 1. Bouncing sphere on floor box (id 10).
    let mut sphere = Body::solid(
        BodyShape::Sphere { radius: n(0.4) },
        n(1.0),
        v(-4.0, 2.5, -2.0),
        Turn::IDENTITY,
    )
    .expect("sphere");
    sphere.restitution = n(0.5);
    sphere.friction = n(0.4);

    // 2. Capsule resting/rolling on floor box (id 20).
    let mut capsule = Body::solid(
        BodyShape::Capsule {
            half_height: n(0.4),
            radius: n(0.25),
        },
        n(1.0),
        v(-1.0, 0.5, -2.0),
        turn(0.707_106_77, 0.707_106_77, 0.0, 0.0),
    )
    .expect("capsule");
    capsule.linear = v(1.5, 0.0, 0.0);
    capsule.friction = n(0.4);

    // 3. Cuboid pushed by a kinematic cuboid on floor box (id 30) and kinematic pusher (id 40).
    let mut pushed_box = Body::solid(
        BodyShape::Cuboid {
            half_extents: v(0.4, 0.4, 0.4),
        },
        n(1.0),
        v(1.2, 0.4, 2.0),
        Turn::IDENTITY,
    )
    .expect("pushed box");
    pushed_box.friction = n(0.2);

    let mut kin_pusher = Body::kinematic(
        BodyShape::Cuboid {
            half_extents: v(0.5, 0.5, 0.5),
        },
        v(-0.5, 0.5, 2.0),
        Turn::IDENTITY,
    )
    .expect("kin pusher");
    kin_pusher.linear = v(1.2, 0.0, 0.0);

    // 4. Compound body crossing a static compound sensor on floor box (id 50 & sensor id 60).
    let comp = CompoundShape::new(&[
        ShapePart {
            id: 1,
            shape: PartShape::Cuboid {
                half_extents: v(0.3, 0.3, 0.3),
            },
            offset: v(-0.35, 0.0, 0.0),
            turn: UnitTurn::IDENTITY,
        },
        ShapePart {
            id: 2,
            shape: PartShape::Sphere { radius: n(0.3) },
            offset: v(0.35, 0.0, 0.0),
            turn: UnitTurn::IDENTITY,
        },
    ])
    .expect("comp");
    let mut comp_body = Body::solid(
        BodyShape::Compound(comp.clone()),
        n(1.0),
        v(-3.0, 0.32, 0.0),
        Turn::IDENTITY,
    )
    .expect("comp body");
    comp_body.linear = v(4.5, 0.0, 0.0);
    comp_body.friction = n(0.05);

    let sensor = Body::fixed(BodyShape::Compound(comp), v(0.0, 0.3, 0.0), Turn::IDENTITY)
        .expect("sensor")
        .with_sensor();

    // 5. Cuboid sliding on the 3-4-5 slope mesh (id 70).
    let slope_turn = turn(0.948_683_3, 0.0, 0.0, -0.316_227_76);
    let mut slope_box = Body::solid(
        BodyShape::Cuboid {
            half_extents: v(0.4, 0.4, 0.4),
        },
        n(1.0),
        v(15.0, 4.0, 0.0) + v(0.6, 0.8, 0.0) * n(0.45),
        slope_turn,
    )
    .expect("slope box");
    slope_box.friction = n(0.25);

    // 6. Sphere rolling into the bowled heightfield terrain (id 80).
    let mut terrain_sphere = Body::solid(
        BodyShape::Sphere { radius: n(0.35) },
        n(1.0),
        v(-15.5, 0.08 * 2.5 * 2.5 + 0.45, 0.2),
        Turn::IDENTITY,
    )
    .expect("terrain sphere")
    .with_damping(N::ONE, N::ONE)
    .expect("damping");
    terrain_sphere.friction = n(0.25);

    vec![
        BodyEntry {
            id: StableId(10),
            body: sphere,
        },
        BodyEntry {
            id: StableId(20),
            body: capsule,
        },
        BodyEntry {
            id: StableId(30),
            body: pushed_box,
        },
        BodyEntry {
            id: StableId(40),
            body: kin_pusher,
        },
        BodyEntry {
            id: StableId(50),
            body: comp_body,
        },
        BodyEntry {
            id: StableId(60),
            body: sensor,
        },
        BodyEntry {
            id: StableId(70),
            body: slope_box,
        },
        BodyEntry {
            id: StableId(80),
            body: terrain_sphere,
        },
    ]
}

pub(crate) fn encode_events_digest(events: &[ContactEvent]) -> u64 {
    let mut digest = Digest::default();
    u32::try_from(events.len())
        .expect("event count fits")
        .encode(&mut digest);
    for ev in events {
        ev.id.encode(&mut digest);
        let kind: u8 = match ev.kind {
            ContactEventKind::Begin => 0,
            ContactEventKind::Pressed => 1,
            ContactEventKind::End => 2,
        };
        kind.encode(&mut digest);
        ev.sensor.encode(&mut digest);
        ev.a.0.encode(&mut digest);
        match ev.partner {
            ContactPartner::Body(b) => {
                0_u8.encode(&mut digest);
                b.0.encode(&mut digest);
            }
            ContactPartner::LevelPiece(p) => {
                1_u8.encode(&mut digest);
                p.encode(&mut digest);
            }
        }
        ev.point.x.encode(&mut digest);
        ev.point.y.encode(&mut digest);
        ev.point.z.encode(&mut digest);
        ev.normal.x.encode(&mut digest);
        ev.normal.y.encode(&mut digest);
        ev.normal.z.encode(&mut digest);
        ev.speed.encode(&mut digest);
        ev.impulse.encode(&mut digest);
    }
    digest.finish()
}

/// Run WP4's 600-tick mixed scene across straight, 8-tick rewind, and mid-contact
/// fresh-instance restore runs, emitting per-tick world and event digests and witness counts.
///
/// # Panics
/// If any step fails, any required witness count is zero, or rewind/restore diverges.
#[must_use]
pub fn run_wp4_digests() -> String {
    let level = build_wp4_level();
    let piece_ids = [PIECE_FLOOR, PIECE_SLOPE, PIECE_TERRAIN];
    let lv = LevelInput {
        level: &level,
        layers: 1,
        friction: n(0.35),
        restitution: n(0.1),
        piece_ids: Some(&piece_ids),
        materials: None,
    };
    let settings = Settings {
        report_threshold: n(0.25),
        ..Settings::default()
    };

    let mut bodies = build_wp4_fixture();
    let mut contacts = Contacts::new();
    let mut step = BodyStep::new();

    let mut straight_world = Vec::with_capacity(WP4_TICKS as usize);
    let mut straight_events = Vec::with_capacity(WP4_TICKS as usize);
    let mut rewind_snapshot: Option<Vec<u8>> = None;
    let mut touch_snapshot: Option<(u32, Vec<u8>)> = None;

    let mut box_contacts: u64 = 0;
    let mut capsule_contacts: u64 = 0;
    let mut slope_contacts: u64 = 0;
    let mut terrain_contacts: u64 = 0;
    let mut sensor_begins: u64 = 0;
    let mut sensor_ends: u64 = 0;
    let mut pressed_events: u64 = 0;

    for tick in 1..=WP4_TICKS {
        let mut evs = Vec::new();
        step.step_with_level(
            u64::from(tick),
            &settings,
            &mut bodies,
            Some(lv),
            &mut contacts,
            &mut evs,
        )
        .expect("wp4 straight step");

        for entry in contacts.entries() {
            if !entry.touching() {
                continue;
            }
            if entry.key.a == StableId(20) {
                capsule_contacts += 1;
            }
            match entry.key.target {
                ContactTarget::LevelPrimitive { piece, .. } => {
                    if piece == PIECE_FLOOR {
                        box_contacts += 1;
                    } else if piece == PIECE_SLOPE {
                        slope_contacts += 1;
                    } else if piece == PIECE_TERRAIN {
                        terrain_contacts += 1;
                    }
                }
                ContactTarget::BodyPart { b, .. } => {
                    if entry.key.a == StableId(30) || b == StableId(30) {
                        box_contacts += 1;
                    }
                }
            }
        }
        for ev in &evs {
            if ev.sensor {
                match ev.kind {
                    ContactEventKind::Begin => sensor_begins += 1,
                    ContactEventKind::End => sensor_ends += 1,
                    ContactEventKind::Pressed => {}
                }
            } else if ev.kind == ContactEventKind::Pressed {
                pressed_events += 1;
            }
        }

        let wd = state_digest(&bodies, &contacts);
        let ed = encode_events_digest(&evs);
        straight_world.push(wd);
        straight_events.push(ed);

        if tick == WP4_REWIND_ANCHOR {
            rewind_snapshot = Some(encode_world(&bodies, &contacts));
        }
        if touch_snapshot.is_none()
            && !contacts.sensors().is_empty()
            && contacts
                .entries()
                .iter()
                .any(|e| e.touching() && e.kept().iter().any(|p| p.normal_impulse > N::ZERO))
        {
            touch_snapshot = Some((tick, encode_world(&bodies, &contacts)));
        }
    }

    let rewind_bytes = rewind_snapshot.expect("wp4 rewind anchor");
    let (touch_tick, touch_bytes) =
        touch_snapshot.expect("wp4 touching tick with cached impulse and active sensor");

    // 8-tick rewind verification (from WP4_REWIND_ANCHOR + 8 back to WP4_REWIND_ANCHOR).
    let mut changed_rewinds: u64 = 0;
    if straight_world[(WP4_REWIND_ANCHOR - 1) as usize]
        != straight_world[(WP4_REWIND_ANCHOR + 7) as usize]
    {
        changed_rewinds += 1;
    }
    let (mut rew_bodies, mut rew_contacts) = decode_world(&rewind_bytes);
    for tick in (WP4_REWIND_ANCHOR + 1)..=WP4_TICKS {
        let mut evs = Vec::new();
        step.step_with_level(
            u64::from(tick),
            &settings,
            &mut rew_bodies,
            Some(lv),
            &mut rew_contacts,
            &mut evs,
        )
        .expect("wp4 rewind step");
        assert_eq!(
            state_digest(&rew_bodies, &rew_contacts),
            straight_world[(tick - 1) as usize],
            "wp4 rewind world mismatch at tick {tick}"
        );
        assert_eq!(
            encode_events_digest(&evs),
            straight_events[(tick - 1) as usize],
            "wp4 rewind event mismatch at tick {tick}"
        );
    }

    // Mid-contact fresh-instance restore verification.
    let (mut res_bodies, mut res_contacts) = decode_world(&touch_bytes);
    let mut fresh_step = BodyStep::new();
    assert_eq!(
        state_digest(&res_bodies, &res_contacts),
        straight_world[(touch_tick - 1) as usize],
        "wp4 restore boundary mismatch at tick {touch_tick}"
    );
    for tick in (touch_tick + 1)..=WP4_TICKS {
        let mut evs = Vec::new();
        fresh_step
            .step_with_level(
                u64::from(tick),
                &settings,
                &mut res_bodies,
                Some(lv),
                &mut res_contacts,
                &mut evs,
            )
            .expect("wp4 restore step");
        assert_eq!(
            state_digest(&res_bodies, &res_contacts),
            straight_world[(tick - 1) as usize],
            "wp4 restore world mismatch at tick {tick}"
        );
        assert_eq!(
            encode_events_digest(&evs),
            straight_events[(tick - 1) as usize],
            "wp4 restore event mismatch at tick {tick}"
        );
    }

    assert!(box_contacts > 0, "box_contacts must be positive");
    assert!(capsule_contacts > 0, "capsule_contacts must be positive");
    assert!(slope_contacts > 0, "slope_contacts must be positive");
    assert!(terrain_contacts > 0, "terrain_contacts must be positive");
    assert!(sensor_begins > 0, "sensor_begins must be positive");
    assert!(sensor_ends > 0, "sensor_ends must be positive");
    assert!(pressed_events > 0, "pressed_events must be positive");
    assert!(changed_rewinds > 0, "changed_rewinds must be positive");

    let mut out = String::with_capacity(32 * 1024);
    for idx in 0..(WP4_TICKS as usize) {
        writeln!(
            out,
            "wp4 {} {:016x} {:016x}",
            idx + 1,
            straight_world[idx],
            straight_events[idx]
        )
        .expect("write wp4 digest");
    }
    writeln!(
        out,
        "wp4_witness box_contacts={box_contacts} capsule_contacts={capsule_contacts} \
         slope_contacts={slope_contacts} terrain_contacts={terrain_contacts} \
         sensor_begins={sensor_begins} sensor_ends={sensor_ends} \
         pressed_events={pressed_events} changed_rewinds={changed_rewinds} \
         rewind_anchor={WP4_REWIND_ANCHOR} touch_tick={touch_tick} \
         straight_600={:016x}",
        straight_world[(WP4_TICKS - 1) as usize]
    )
    .expect("write wp4 witness");
    out
}

fn build_wp4_cost_level() -> FixedLevel {
    let mut pb = PieceBuilder::default();
    // The bodies stand in rows along z, so three strips across x give each surface its share:
    // a box floor in the middle, a shallow mesh slope to one side and rolling terrain to the
    // other. No surface lies under another.
    let floor = pb
        .solid_box(
            0,
            v(0.0, -0.5, 0.0),
            [v(3.5, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 40.0)],
        )
        .expect("cost floor");
    let mut corners = Vec::new();
    let mut triangles = Vec::new();
    for row in 0..=40_u32 {
        let z = (row as f32) * 2.0 - 40.0;
        corners.extend([v(3.5, 0.0, z), v(40.0, 3.65, z)]);
        if row < 40 {
            let at = row * 2;
            triangles.extend([[at, at + 2, at + 3], [at, at + 3, at + 1]]);
        }
    }
    let slope_src = MeshSource::new(corners, triangles).expect("cost slope");
    let slope = pb
        .mesh(0, &slope_src, MeshPlacement::IDENTITY)
        .expect("cost slope piece");
    let heights = (0..81 * 38)
        .map(|at| n(0.05 * ((at % 38 + at / 38 * 2) % 4) as f32))
        .collect();
    let hf = Heightfield::new(38, 81, N::ONE, v(-40.5, 0.0, -40.0), heights).expect("hf");
    let terrain = pb.heightfield(0, hf).expect("cost terrain");
    FixedLevel::assemble(&[floor, slope, terrain])
}

fn build_wp4_cost_world(count: usize) -> Vec<BodyEntry> {
    let compound = BodyShape::Compound(asymmetric_compound());
    let sphere = BodyShape::Sphere { radius: n(0.35) };
    let capsule = BodyShape::Capsule {
        half_height: n(0.3),
        radius: n(0.2),
    };
    let cuboid = BodyShape::Cuboid {
        half_extents: v(0.35, 0.35, 0.35),
    };

    let mut bodies = Vec::with_capacity(count + 4);
    let cols = if count <= 100 { 10 } else { 32 };
    let spacing = n(2.2);
    for i in 0..count {
        let col = i32::try_from(i % cols).expect("col");
        let row = i32::try_from(i / cols).expect("row");
        let x = N::from_i32(col - i32::try_from(cols / 2).expect("half")) * spacing;
        let z = N::from_i32(row - i32::try_from(cols / 2).expect("half")) * spacing;
        // Start each body just above the surface under it.
        let ground = if x > n(3.5) {
            (x - n(3.5)) * n(0.1)
        } else if x < n(-3.5) {
            n(0.15)
        } else {
            N::ZERO
        };
        let (shape, y) = match i % 4 {
            0 => (compound.clone(), n(0.95)),
            1 => (sphere.clone(), n(0.36)),
            2 => (capsule.clone(), n(0.51)),
            _ => (cuboid.clone(), n(0.36)),
        };
        let mut body = Body::solid(
            shape,
            n(1.0),
            Vector3::new(x, y + ground, z),
            Turn::IDENTITY,
        )
        .expect("cost body");
        body.friction = n(0.4);
        body.restitution = N::ZERO;
        bodies.push(BodyEntry {
            id: StableId(u128::try_from(i + 1).expect("id")),
            body,
        });
    }
    // Add 4 static sensors scattered across the active floor.
    for s in 0..4_usize {
        let offset_x = N::from_i32((i32::try_from(s).expect("s") - 2) * 5);
        let sensor = Body::fixed(
            BodyShape::Cuboid {
                half_extents: v(2.0, 1.0, 2.0),
            },
            Vector3::new(offset_x, n(0.5), N::ZERO),
            Turn::IDENTITY,
        )
        .expect("sensor")
        .with_sensor();
        bodies.push(BodyEntry {
            id: StableId(u128::try_from(count + 1 + s).expect("sensor id")),
            body: sensor,
        });
    }
    bodies
}

fn measure_wp4_cost(scenario: &str, count: usize, timed_ticks: u32) -> Value {
    let level = build_wp4_cost_level();
    let lv = LevelInput {
        level: &level,
        layers: 1,
        friction: n(0.4),
        restitution: N::ZERO,
        piece_ids: None,
        materials: None,
    };
    let settings = Settings {
        report_threshold: n(0.05),
        ..Settings::default()
    };
    let mut bodies = build_wp4_cost_world(count);
    let mut contacts = Contacts::new();
    let mut step = BodyStep::new();
    let mut events = Vec::new();

    // Warm up contacts onto the floor and warm scratch buffers before timing.
    for tick in 0..15_u64 {
        events.clear();
        step.step_with_level(
            tick,
            &settings,
            &mut bodies,
            Some(lv),
            &mut contacts,
            &mut events,
        )
        .expect("warmup");
    }

    let start = Instant::now();
    for tick in 0..u64::from(timed_ticks) {
        events.clear();
        step.step_with_level(
            15 + tick,
            &settings,
            &mut bodies,
            Some(lv),
            &mut contacts,
            &mut events,
        )
        .expect("timed");
        black_box(&bodies);
    }
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    let stats = step.stats();

    json!({
        "scenario": scenario,
        "bodies": count,
        "awake": stats.awake,
        "candidate_pairs": stats.pairs,
        "manifold_tests": stats.manifold_tests,
        "active_constraints": stats.active_constraints,
        "solved_points": stats.solved,
        "events_emitted": stats.events,
        "substeps": settings.substeps,
        "timed_ticks": timed_ticks,
        "tick_ms": elapsed_ms / f64::from(timed_ticks),
    })
}

/// Measure warmed step-loop active-contact costs for WP4 at 100 and 1,000 awake mixed bodies.
///
/// # Panics
/// If JSON serialization fails.
#[must_use]
pub fn run_wp4_costs() -> String {
    let rows = vec![
        measure_wp4_cost("active_100", 100, 20),
        measure_wp4_cost("active_1000", 1000, 5),
    ];
    serde_json::to_string(&rows).expect("serialize wp4 cost rows")
}
