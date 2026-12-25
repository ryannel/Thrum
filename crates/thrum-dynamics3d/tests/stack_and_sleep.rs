//! Resting groups: stacks that stand awake, sleep whole, cost nothing asleep, wake for a reason
//! and replay to the same bits from any saved tick.
use thrum_core::{
    StableId,
    profile::{Digest, Number as N, StateBytes, StateDecode, StateEncode, StateReader},
};
use thrum_dynamics3d::{
    Body, BodyEntry, BodyShape, BodyStep, ContactEvent, ContactEventKind, ContactPartner, Contacts,
    FixedLevel, Heightfield, LevelInput, PieceBuilder, Settings, StepError, StepStats, Turn,
    Vector3,
};
use thrum_sim3d::RayMode;

const FLOOR: u64 = 7;

fn n(x: f32) -> N {
    N::literal(x)
}

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(n(x), n(y), n(z))
}

fn block(half: Vector3, at: Vector3) -> Body {
    Body::solid(
        BodyShape::Cuboid { half_extents: half },
        N::ONE,
        at,
        Turn::IDENTITY,
    )
    .expect("block")
}

fn metre_crate(at: Vector3) -> Body {
    block(v(0.5, 0.5, 0.5), at)
}

fn whole(value: u8) -> N {
    N::from_i32(i32::from(value))
}

fn stack(count: u8, x: f32) -> Vec<Body> {
    (0..count)
        .map(|at| metre_crate(Vector3::new(n(x), n(0.5) + whole(at), n(0.2))))
        .collect()
}

fn pyramid(wide: u8) -> Vec<Body> {
    (0..wide)
        .flat_map(|row| (0..wide - row).map(move |column| (row, column)))
        .map(|(row, column)| {
            let along = whole(column) + whole(row) * n(0.5);
            let x = along * n(1.05) - n(4.7);
            metre_crate(Vector3::new(x, n(0.5) + whole(row), n(0.2)))
        })
        .collect()
}

/// A plank on two trestles with three loads on it.
fn plank() -> Vec<Body> {
    let mut bodies = vec![
        block(v(0.2, 0.4, 0.5), v(-1.5, 0.4, 0.0)),
        block(v(0.2, 0.4, 0.5), v(1.5, 0.4, 0.0)),
        block(v(2.2, 0.08, 0.4), v(0.0, 0.88, 0.0)),
    ];
    bodies.extend([-1.6, 0.1, 1.4].map(|x| block(v(0.3, 0.3, 0.3), v(x, 1.26, 0.0))));
    bodies
}

fn slab(builder: &mut PieceBuilder, middle: f32, half: f32) -> thrum_dynamics3d::Piece {
    builder
        .solid_box(
            0,
            v(middle, -0.5, 0.0),
            [v(half, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 30.0)],
        )
        .expect("slab")
}

fn box_floor() -> FixedLevel {
    FixedLevel::assemble(&[slab(&mut PieceBuilder::default(), 0.0, 30.0)])
}

fn heightfield_floor() -> FixedLevel {
    let field = Heightfield::new(33, 33, N::ONE, v(-16.0, 0.0, -16.0), vec![N::ZERO; 33 * 33])
        .expect("field");
    let piece = PieceBuilder::default()
        .heightfield(0, field)
        .expect("piece");
    FixedLevel::assemble(&[piece])
}

fn over<'a>(level: &'a FixedLevel, piece_ids: &'a [u64]) -> LevelInput<'a> {
    LevelInput {
        level,
        layers: 1,
        friction: n(0.6),
        restitution: N::ZERO,
        piece_ids: Some(piece_ids),
        materials: None,
    }
}

fn unnamed(level: &FixedLevel) -> LevelInput<'_> {
    LevelInput {
        piece_ids: None,
        materials: None,
        ..over(level, &[])
    }
}

/// Settings under which nothing ever sleeps.
fn sleepless() -> Settings {
    Settings {
        sleep_delay: n(1_000.0),
        ..Settings::default()
    }
}

fn to_bytes(encode: impl FnOnce(&mut Digest<'_>)) -> Vec<u8> {
    let mut bytes = StateBytes::new(1 << 20);
    bytes.record(encode);
    bytes.into_bytes().expect("within the limit")
}

#[derive(Clone)]
struct World {
    tick: u64,
    bodies: Vec<BodyEntry>,
    contacts: Contacts,
    events: Vec<ContactEvent>,
}

impl World {
    /// The bodies take the identities 1, 2 and so on.
    fn new(bodies: Vec<Body>) -> Self {
        let bodies = bodies
            .into_iter()
            .zip(1..)
            .map(|(body, id)| BodyEntry {
                id: StableId(id),
                body,
            })
            .collect();
        Self {
            tick: 0,
            bodies,
            contacts: Contacts::new(),
            events: Vec::new(),
        }
    }

    fn body(&mut self, id: u128) -> &mut Body {
        let entry = self.bodies.iter_mut().find(|entry| entry.id.0 == id);
        &mut entry.expect("body").body
    }

    fn step(
        &mut self,
        run: &mut BodyStep,
        settings: &Settings,
        level: LevelInput<'_>,
    ) -> StepStats {
        self.events.clear();
        run.step_with_level(
            self.tick,
            settings,
            &mut self.bodies,
            Some(level),
            &mut self.contacts,
            &mut self.events,
        )
        .expect("step");
        self.tick += 1;
        run.stats()
    }

    /// Step until everything sleeps.
    fn fall_asleep(&mut self, run: &mut BodyStep, level: LevelInput<'_>) {
        let start = self.tick;
        while self.step(run, &Settings::default(), level).awake > 0 {
            assert!(self.tick - start < 240, "still awake after four seconds");
        }
    }

    fn asleep(&self) -> Vec<u128> {
        let mut ids: Vec<_> = self
            .bodies
            .iter()
            .filter(|entry| entry.body.is_asleep())
            .map(|entry| entry.id.0)
            .collect();
        ids.sort_unstable();
        ids
    }

    /// The world state a game would save, with the bodies in identity order.
    fn save(&self) -> Vec<u8> {
        let mut entries: Vec<_> = self.bodies.iter().collect();
        entries.sort_by_key(|entry| entry.id);
        to_bytes(|digest| {
            for entry in entries {
                entry.id.0.encode(digest);
                entry.body.encode(digest);
            }
            self.contacts.encode(digest);
        })
    }

    fn restore(&self, bytes: &[u8]) -> Self {
        let mut reader = StateReader::new(bytes, 1 << 20).expect("reader");
        let bodies = (0..self.bodies.len())
            .map(|_| BodyEntry {
                id: StableId(u128::decode(&mut reader).expect("id")),
                body: Body::decode(&mut reader).expect("body"),
            })
            .collect();
        let contacts = Contacts::decode(&mut reader).expect("contacts");
        Self {
            tick: self.tick,
            bodies,
            contacts,
            events: Vec::new(),
        }
    }
}

fn structures() -> [(&'static str, Vec<Body>); 3] {
    [
        ("ten crates", stack(10, 0.0)),
        ("pyramid", pyramid(10)),
        ("plank", plank()),
    ]
}

#[test]
fn stacks_stand_for_ten_seconds_without_sleeping() {
    let ids = [FLOOR];
    for (floor, level) in [("box", box_floor()), ("heightfield", heightfield_floor())] {
        for (name, bodies) in structures() {
            let mut world = World::new(bodies);
            let start = world.bodies.clone();
            let mut run = BodyStep::new();
            for tick in 0..600 {
                let stats = world.step(&mut run, &sleepless(), over(&level, &ids));
                assert_eq!(stats.asleep, 0);
                if tick < 540 {
                    continue;
                }
                assert!(stats.deepest <= n(0.006), "{floor}/{name}: {stats:?}");
                for (now, then) in world.bodies.iter().zip(&start) {
                    let shift = (now.body.position - then.body.position).length();
                    let speed = now.body.linear.length();
                    assert!(
                        shift <= n(0.02) && speed <= n(0.03),
                        "{floor}/{name}, body {:?}: shifted {shift:?}, at {speed:?}",
                        now.id
                    );
                }
            }
        }
    }
}

/// A stack's sway must die away. Starting each tick from the last one's impulses can feed it.
#[test]
fn a_nudged_stack_stops_swaying() {
    let (level, ids) = (box_floor(), [FLOOR]);
    let mut world = World::new(stack(10, 0.0));
    let mut run = BodyStep::new();
    for tick in 0..600 {
        if tick == 60 {
            world.body(10).linear = v(0.2, 0.0, 0.1);
        }
        world.step(&mut run, &sleepless(), over(&level, &ids));
        if tick >= 540 {
            let speed = world.body(10).linear.length();
            assert!(speed <= n(0.02), "tick {tick}: top crate at {speed:?}");
        }
    }
}

#[test]
fn a_settled_group_sleeps_whole_and_then_costs_no_solving() {
    let ids = [FLOOR];
    for (floor, level) in [("box", box_floor()), ("heightfield", heightfield_floor())] {
        for (name, bodies) in structures() {
            let count = bodies.len();
            let mut world = World::new(bodies);
            let mut run = BodyStep::new();
            let slept = loop {
                let stats = world.step(&mut run, &Settings::default(), over(&level, &ids));
                assert_eq!((stats.awake, stats.asleep), (count, 0), "{floor}/{name}");
                if stats.slept > 0 {
                    break stats.slept;
                }
                assert!(world.tick < 120, "{floor}/{name}: never slept");
            };
            assert_eq!(slept, count, "{floor}/{name}: slept in parts");
            assert!(world.tick >= 30, "{floor}/{name}: slept before the delay");
            let kept = world.contacts.clone();
            assert!(kept.touching() >= count, "{floor}/{name}");
            let saved = world.save();
            for _ in 0..8 {
                let stats = world.step(&mut run, &Settings::default(), over(&level, &ids));
                let quiet = StepStats {
                    asleep: count,
                    indexed_parts: count,
                    ..StepStats::default()
                };
                assert_eq!(stats, quiet, "{floor}/{name}");
                assert_eq!(world.events, []);
            }
            assert!(world.save() == saved, "{floor}/{name}: a sleeper changed");
            let mut seen = Vec::new();
            let above = world.bodies[count - 1].body.position + v(0.0, 3.0, 0.0);
            run.index()
                .ray(above, v(0.0, -10.0, 0.0), RayMode::First, None, &mut seen)
                .expect("ray");
            assert_eq!(seen.len(), 1, "{floor}/{name}: a ray misses the sleepers");
        }
    }
}

/// These three lodge on points of the rough ground and rock between them by under a millimetre,
/// at more than the sleep speed at times. They get nowhere, so they rest.
#[test]
fn a_crate_that_rocks_in_place_sleeps() {
    let heights = (0..121 * 121)
        .map(|at| n(0.05) * N::from_i32((at % 121 + at / 121 * 2) % 4))
        .collect();
    let field = Heightfield::new(121, 121, N::ONE, v(-60.0, 0.0, -60.0), heights).expect("field");
    let rough = PieceBuilder::default()
        .heightfield(0, field)
        .expect("piece");
    let level = FixedLevel::assemble(&[rough]);
    let bodies = [17, 182, 296].map(|at| {
        let along = |cell: i32| N::from_i32(cell) * n(2.5) - n(24.0);
        let x = along(at % 20) + N::from_i32(at * 37 % 11) * n(0.09);
        let z = along(at / 20) + N::from_i32(at * 53 % 13) * n(0.07);
        let q = N::from_i32(at * 29 % 17) / n(17.0) - n(0.5);
        let turn = Turn::new(N::ONE, q * n(0.3), q, q * q).expect("turn");
        let shape = BodyShape::Cuboid {
            half_extents: v(0.4, 0.35, 0.45),
        };
        Body::solid(shape, N::ONE, Vector3::new(x, n(0.8), z), turn).expect("crate")
    });
    let mut world = World::new(bodies.to_vec());
    world.fall_asleep(&mut BodyStep::new(), over(&level, &[FLOOR]));
}

#[test]
fn a_strike_wakes_only_the_group_it_reaches() {
    let ids = [FLOOR];
    let level = box_floor();
    let mut bodies = stack(3, -3.0);
    bodies.extend(stack(3, 3.0));
    // The second floor is a static body under both stacks, which joins them no more than a
    // level piece does.
    let raised = Body::fixed(
        BodyShape::Cuboid {
            half_extents: v(10.0, 0.5, 5.0),
        },
        v(0.0, 0.5, 0.0),
        Turn::IDENTITY,
    )
    .expect("floor");
    for on_body in [false, true] {
        let mut bodies = bodies.clone();
        if on_body {
            for body in &mut bodies {
                body.position.y = body.position.y + N::ONE;
            }
            bodies.push(raised.clone());
        }
        let mut world = World::new(bodies);
        let mut run = BodyStep::new();
        world.fall_asleep(&mut run, over(&level, &ids));
        assert_eq!(world.asleep(), [1, 2, 3, 4, 5, 6]);

        let height = if on_body { 2.5 } else { 1.5 };
        let mut ball = Body::solid(
            BodyShape::Sphere { radius: n(0.2) },
            n(20.0),
            v(-6.0, height, 0.2),
            Turn::IDENTITY,
        )
        .expect("ball");
        ball.linear = v(12.0, 0.0, 0.0);
        world.bodies.push(BodyEntry {
            id: StableId(20),
            body: ball,
        });
        let (thrown, mut woke) = (world.tick, None);
        for _ in 0..30 {
            let stats = world.step(&mut run, &Settings::default(), over(&level, &ids));
            assert!(world.asleep().ends_with(&[4, 5, 6]), "the far stack woke");
            if woke.is_none() && stats.woke > 0 {
                assert_eq!((stats.woke, stats.awake), (3, 4));
                woke = Some(world.tick - thrown);
            }
        }
        let woke = woke.expect("the ball wakes the stack");
        assert!((10..20).contains(&woke), "woke at {woke}");
        assert!(
            world.body(2).position.x > n(-2.99),
            "the struck crate moved"
        );
    }
}

#[test]
fn a_rule_that_changes_a_sleeper_wakes_its_group() {
    type Rule = fn(&mut Body);
    let wakers: [(&str, Rule); 10] = [
        ("velocity", |body| body.linear.x = n(0.5)),
        ("spin", |body| body.angular.y = n(0.5)),
        ("force", |body| body.apply_force(v(1.0, 0.0, 0.0))),
        ("torque", |body| body.apply_torque(v(0.0, 1.0, 0.0))),
        ("impulse", |body| body.apply_impulse(v(1.0, 0.0, 0.0))),
        ("place", |body| body.position.y = body.position.y + n(0.1)),
        ("friction", |body| body.friction = n(0.1)),
        ("damping", |body| body.linear_damping = n(0.1)),
        ("gravity", |body| body.gravity_scale = n(0.5)),
        ("call", |body| body.wake()),
    ];
    let (level, ids) = (box_floor(), [FLOOR]);
    let mut bodies = stack(3, 0.0);
    bodies.push(metre_crate(v(5.0, 0.5, 0.0)));
    let mut resting = World::new(bodies);
    resting.fall_asleep(&mut BodyStep::new(), over(&level, &ids));

    for (name, rule) in wakers {
        let mut world = resting.clone();
        rule(world.body(2));
        let stats = world.step(
            &mut BodyStep::new(),
            &Settings::default(),
            over(&level, &ids),
        );
        assert_eq!((stats.awake, stats.asleep), (3, 1), "{name}");
        let ends = world
            .events
            .iter()
            .any(|event| event.kind != ContactEventKind::Pressed);
        assert!(name == "place" || !ends, "{name}: {:?}", world.events);
    }

    let rules: [(&str, Rule); 4] = [
        ("reading", |body| assert!(body.is_asleep())),
        ("no force", |body| body.apply_force(Vector3::ZERO)),
        ("no impulse", |body| body.apply_impulse(Vector3::ZERO)),
        ("same value", |body| body.friction = body.friction * N::ONE),
    ];
    for (name, rule) in rules {
        let mut world = resting.clone();
        rule(world.body(2));
        let stats = world.step(
            &mut BodyStep::new(),
            &Settings::default(),
            over(&level, &ids),
        );
        assert_eq!((stats.woke, stats.asleep), (0, 4), "{name}");
    }
}

#[test]
fn moving_changing_or_removing_a_support_wakes_what_rests_on_it() {
    let (level, ids) = (box_floor(), [FLOOR]);
    let shape = BodyShape::Cuboid {
        half_extents: v(1.0, 0.5, 1.0),
    };
    let fixed = Body::fixed(shape.clone(), v(0.0, 0.5, 0.0), Turn::IDENTITY).expect("fixed");
    let lift = Body::kinematic(shape, v(0.0, 0.5, 0.0), Turn::IDENTITY).expect("lift");
    for (name, support) in [("static", fixed), ("kinematic", lift)] {
        let mut world = World::new(vec![
            support,
            metre_crate(v(0.0, 1.5, 0.0)),
            metre_crate(v(5.0, 0.5, 0.0)),
        ]);
        world.fall_asleep(&mut BodyStep::new(), over(&level, &ids));
        assert_eq!(world.asleep(), [2, 3], "{name}");
        let after = |change: fn(&mut World)| {
            let mut world = world.clone();
            change(&mut world);
            let stats = world.step(
                &mut BodyStep::new(),
                &Settings::default(),
                over(&level, &ids),
            );
            assert_eq!((stats.woke, stats.asleep), (1, 1), "{name}");
            world
        };
        after(|world| world.body(1).position.x = n(0.25));
        after(|world| world.body(1).friction = n(0.1));
        let mut gone = after(|world| drop(world.bodies.remove(0)));
        let ended = |event: &ContactEvent| {
            event.kind == ContactEventKind::End
                && event.partner == ContactPartner::Body(StableId(2))
        };
        assert!(gone.events.iter().any(ended), "{name}: {:?}", gone.events);
        let mut run = BodyStep::new();
        for _ in 0..60 {
            gone.step(&mut run, &Settings::default(), over(&level, &ids));
        }
        assert!(gone.body(2).position.y < n(0.51), "{name}: the crate fell");
    }
}

/// A door or bridge kept as two bodies that take turns under one identity. The step has seen
/// both, and only what it last left there counts.
#[test]
fn another_body_under_a_supports_identity_wakes_what_rests_on_it() {
    let (level, ids) = (box_floor(), [FLOOR]);
    let slab = |half: Vector3, y: f32| {
        Body::fixed(
            BodyShape::Cuboid { half_extents: half },
            v(0.0, y, 0.0),
            Turn::IDENTITY,
        )
        .expect("slab")
    };
    let half = v(1.0, 0.5, 1.0);
    let raised = |support: Body| {
        let mut world = World::new(vec![
            support,
            metre_crate(v(0.0, 3.5, 0.0)),
            metre_crate(v(5.0, 0.5, 0.0)),
        ]);
        world.fall_asleep(&mut BodyStep::new(), over(&level, &ids));
        world
    };
    let up = raised(slab(half, 2.5));
    // Each was left at rest by a step of its own world, under the same identity.
    let lowered = raised(slab(half, 1.5)).body(1).clone();
    let thinner = raised(slab(v(1.0, 0.3, 1.0), 2.5)).body(1).clone();
    for (name, other, want) in [("lower", lowered, 2.5), ("thinner", thinner, 3.3)] {
        let mut world = up.clone();
        *world.body(1) = other;
        let mut run = BodyStep::new();
        let stats = world.step(&mut run, &Settings::default(), over(&level, &ids));
        assert_eq!((stats.woke, stats.asleep), (1, 1), "{name}");
        for _ in 0..60 {
            world.step(&mut run, &Settings::default(), over(&level, &ids));
        }
        let height = world.body(2).position.y;
        assert!((height - n(want)).abs() < n(0.01), "{name}: at {height:?}");
    }

    let mut same = up.clone();
    *same.body(1) = raised(slab(half, 2.5)).body(1).clone();
    let stats = same.step(
        &mut BodyStep::new(),
        &Settings::default(),
        over(&level, &ids),
    );
    assert_eq!(stats.asleep, 2, "the same slab again changes nothing");
}

#[test]
fn a_sleeper_put_back_in_the_world_wakes() {
    let (level, ids) = (box_floor(), [FLOOR]);
    let settings = Settings::default();
    let mut bodies = vec![
        Body::fixed(
            BodyShape::Cuboid {
                half_extents: v(1.0, 0.5, 1.0),
            },
            v(0.0, 0.5, 0.0),
            Turn::IDENTITY,
        )
        .expect("block"),
        metre_crate(v(0.0, 1.5, 0.0)),
        metre_crate(v(5.0, 0.5, 0.0)),
    ];
    // One that rests on nothing, so that its going ends no contact.
    bodies.push(metre_crate(v(-5.0, 4.0, 0.0)));
    bodies[3].gravity_scale = N::ZERO;
    let mut world = World::new(bodies);
    let mut run = BodyStep::new();
    world.fall_asleep(&mut run, over(&level, &ids));
    assert_eq!(world.asleep(), [2, 3, 4]);

    let floating = world.bodies.remove(3);
    let kept = world.bodies.remove(1);
    world.step(&mut run, &settings, over(&level, &ids));
    world.bodies.remove(0);
    world.step(&mut run, &settings, over(&level, &ids));
    world.bodies.extend([kept, floating]);
    let stats = world.step(&mut run, &settings, over(&level, &ids));
    assert_eq!((stats.woke, stats.asleep), (2, 1));
    for _ in 0..60 {
        world.step(&mut run, &settings, over(&level, &ids));
    }
    let height = world.body(2).position.y;
    assert!(height < n(0.51), "the crate fell, to {height:?}");
}

/// Without identities the step cannot tell which piece went, so it wakes everything.
#[test]
fn a_change_in_the_number_of_unnamed_pieces_wakes_every_sleeper() {
    let mut builder = PieceBuilder::default();
    let pieces = [-10.0, 0.0, 10.0].map(|x| slab(&mut builder, x, 4.0));
    let all = FixedLevel::assemble(&pieces);
    let mut world = World::new(vec![
        metre_crate(v(-10.0, 0.5, 0.0)),
        metre_crate(v(10.0, 0.5, 0.0)),
    ]);
    let mut run = BodyStep::new();
    world.fall_asleep(&mut run, unnamed(&all));
    let stats = world.step(&mut run, &Settings::default(), unnamed(&all));
    assert_eq!((stats.woke, stats.asleep), (0, 2));

    let fewer = FixedLevel::assemble(&pieces[1..]);
    let stats = world.step(&mut run, &Settings::default(), unnamed(&fewer));
    assert_eq!((stats.woke, stats.awake), (2, 2));
    for _ in 0..60 {
        world.step(&mut run, &Settings::default(), unnamed(&fewer));
    }
    assert!(world.body(1).position.y < n(-1.0), "the first crate fell");
    let height = world.body(2).position.y;
    assert!(height > n(0.49), "the other stands, at {height:?}");
}

#[test]
fn a_moving_lift_keeps_its_load_awake_until_it_stops() {
    let (level, ids) = (box_floor(), [FLOOR]);
    let lift = Body::kinematic(
        BodyShape::Cuboid {
            half_extents: v(1.0, 0.1, 1.0),
        },
        v(0.0, 0.1, 0.0),
        Turn::IDENTITY,
    )
    .expect("lift");
    let mut world = World::new(vec![lift, metre_crate(v(0.0, 0.7, 0.0))]);
    let mut run = BodyStep::new();
    // Slower than the speed at which a body on still ground would sleep.
    for _ in 0..90 {
        world.body(1).linear = v(0.0, 0.02, 0.0);
        let stats = world.step(&mut run, &Settings::default(), over(&level, &ids));
        assert_eq!(stats.awake, 1);
    }
    world.body(1).linear = Vector3::ZERO;
    world.fall_asleep(&mut run, over(&level, &ids));
    world.body(1).linear = v(0.0, 0.5, 0.0);
    let stats = world.step(&mut run, &Settings::default(), over(&level, &ids));
    assert_eq!((stats.woke, stats.awake), (1, 1));
}

#[test]
fn level_changes_wake_what_they_reach() {
    let mut builder = PieceBuilder::default();
    let (left, right) = (slab(&mut builder, -5.0, 4.0), slab(&mut builder, 5.0, 4.0));
    let both = FixedLevel::assemble(&[left.clone(), right.clone()]);
    let mut world = World::new(vec![
        metre_crate(v(-5.0, 0.5, 0.0)),
        metre_crate(v(5.0, 0.5, 0.0)),
    ]);
    world.fall_asleep(&mut BodyStep::new(), over(&both, &[10, 20]));
    let step = |level: LevelInput<'_>, settings: &Settings| {
        let mut world = world.clone();
        let stats = world.step(&mut BodyStep::new(), settings, level);
        (world, stats)
    };
    let still = Settings::default();

    let reordered = FixedLevel::assemble(&[right.clone(), left.clone()]);
    assert_eq!(step(over(&reordered, &[20, 10]), &still).1.asleep, 2);

    let only_right = FixedLevel::assemble(std::slice::from_ref(&right));
    let (after, stats) = step(over(&only_right, &[20]), &still);
    assert_eq!((stats.woke, after.asleep()), (1, vec![2]));
    let ends: Vec<_> = after
        .events
        .iter()
        .map(|event| (event.a, event.partner, event.kind))
        .collect();
    let gone = ContactPartner::LevelPiece(10);
    assert_eq!(ends, [(StableId(1), gone, ContactEventKind::End)]);

    // The left piece under a new identity is a changed piece.
    assert_eq!(step(over(&both, &[11, 20]), &still).0.asleep(), [2]);
    let wall = builder
        .solid_box(
            0,
            v(6.0, 0.5, 0.0),
            [v(0.5, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 0.5)],
        )
        .expect("wall");
    let walled = FixedLevel::assemble(&[left, right, wall]);
    assert_eq!(step(over(&walled, &[10, 20, 30]), &still).0.asleep(), [1]);

    let icy = LevelInput {
        friction: n(0.1),
        ..over(&both, &[10, 20])
    };
    assert_eq!(step(icy, &still).1.woke, 2);
    let sideways = Settings {
        gravity: v(1.0, -9.8, 0.0),
        ..still
    };
    assert_eq!(step(over(&both, &[10, 20]), &sideways).1.woke, 2);
}

#[test]
fn sensors_neither_wake_nor_join_sleepers() {
    let (level, ids) = (box_floor(), [FLOOR]);
    let mut zone = Body::kinematic(
        BodyShape::Cuboid {
            half_extents: v(4.0, 0.4, 1.0),
        },
        v(0.0, 6.0, 0.0),
        Turn::IDENTITY,
    )
    .expect("zone")
    .with_sensor();
    zone.linear = v(0.0, -3.0, 0.0);
    let mut world = World::new(vec![
        zone,
        metre_crate(v(-2.0, 0.5, 0.0)),
        metre_crate(v(2.0, 0.5, 0.0)),
    ]);
    let mut run = BodyStep::new();
    let mut begins = 0;
    for _ in 0..150 {
        let stats = world.step(&mut run, &Settings::default(), over(&level, &ids));
        assert_eq!(stats.woke, 0);
        begins += world.events.iter().filter(|event| event.sensor).count();
    }
    assert_eq!(
        (world.asleep(), begins),
        (vec![2, 3], 4),
        "two enter, two leave"
    );

    // Under the zone's reach, one crate wakes and the other does not.
    world.body(1).position = v(0.0, 0.5, 0.0);
    world.body(1).linear = Vector3::ZERO;
    world.step(&mut run, &Settings::default(), over(&level, &ids));
    assert_eq!(world.contacts.sensors().len(), 2);
    world.body(2).apply_impulse(v(0.0, 0.0, 1.0));
    world.step(&mut run, &Settings::default(), over(&level, &ids));
    assert_eq!(world.asleep(), [3]);
    assert_eq!(
        world.contacts.sensors().len(),
        2,
        "a sleeper stays in the zone"
    );
}

/// A stack settles, sleeps, is struck, topples and comes to rest, with one crate removed.
fn play(world: &mut World, run: &mut BodyStep, level: LevelInput<'_>) {
    match world.tick {
        70 => {
            let mut ball = Body::solid(
                BodyShape::Sphere { radius: n(0.3) },
                n(4.0),
                v(-3.0, 4.2, 0.1),
                Turn::IDENTITY,
            )
            .expect("ball");
            ball.linear = v(15.0, 0.0, 0.0);
            ball.angular_damping = N::ONE;
            world.bodies.push(BodyEntry {
                id: StableId(40),
                body: ball,
            });
        }
        150 => world.bodies.retain(|entry| entry.id.0 != 1),
        _ => {}
    }
    world.step(run, &Settings::default(), level);
}

#[test]
fn any_saved_tick_and_any_body_order_replay_to_the_same_bits() {
    let (level, ids) = (heightfield_floor(), [FLOOR]);
    let input = over(&level, &ids);
    let start = World::new(stack(6, 0.0));
    let mut world = start.clone();
    let mut run = BodyStep::new();
    let mut saves = vec![(world.clone(), world.save())];
    let mut asleep = Vec::new();
    for _ in 0..300 {
        play(&mut world, &mut run, input);
        saves.push((world.clone(), world.save()));
        asleep.push(run.stats().asleep);
    }
    assert_eq!(asleep[69], 6, "asleep before the blow");
    assert!(
        asleep[90] == 0 && world.contacts.touching() > 0,
        "struck awake"
    );

    // Mid-landing, asleep, the tick before the blow lands, mid-topple, and after the removal.
    for from in [3, 20, 69, 76, 84, 110, 151, 220] {
        let (then, bytes) = &saves[from];
        let mut again = then.restore(bytes);
        assert!(
            again.save() == *bytes,
            "tick {from}: a restore changed the world"
        );
        let mut fresh = BodyStep::new();
        for (tick, (_, want)) in saves.iter().enumerate().skip(from + 1).take(100) {
            play(&mut again, &mut fresh, input);
            assert!(again.save() == *want, "from {from}: differs at tick {tick}");
        }
    }

    let mut reversed = start;
    reversed.bodies.reverse();
    let mut fresh = BodyStep::new();
    for (tick, (_, want)) in saves.iter().enumerate().skip(1) {
        play(&mut reversed, &mut fresh, input);
        assert!(reversed.save() == *want, "reversed: differs at tick {tick}");
    }
}

#[test]
fn one_fast_body_widens_only_its_own_search() {
    let (level, ids) = (box_floor(), [FLOOR]);
    let grid = || {
        (0..100_u8).map(|at| {
            let along = |cell: u8| whole(cell) * n(2.0) - n(9.0);
            metre_crate(Vector3::new(along(at % 10), n(0.5), along(at / 10)))
        })
    };
    let pairs = |bodies: Vec<Body>| {
        let mut world = World::new(bodies);
        world
            .step(&mut BodyStep::new(), &sleepless(), over(&level, &ids))
            .pairs
    };
    let calm = pairs(grid().collect());
    let mut bullet = Body::solid(
        BodyShape::Sphere { radius: n(0.1) },
        N::ONE,
        v(0.0, 25.0, 0.0),
        Turn::IDENTITY,
    )
    .expect("bullet");
    bullet.linear = v(900.0, 0.0, 0.0);
    let with_bullet = pairs(grid().chain([bullet]).collect());
    assert_eq!(calm, 100, "one floor pair a crate");
    assert_eq!(with_bullet, calm, "the bullet is far above the crates");
}

#[test]
fn bad_settings_piece_identities_and_saved_sleep_are_refused() {
    let good = Settings::default();
    let bad = [
        Settings {
            sleep_speed: n(-0.1),
            ..good
        },
        Settings {
            sleep_delay: n(-0.1),
            ..good
        },
        Settings {
            sleep_delay: N::ZERO / N::ZERO,
            ..good
        },
    ];
    for settings in bad {
        let refused = BodyStep::new().step(&settings, &mut [], &mut Contacts::new());
        assert_eq!(refused, Err(StepError::Settings));
    }

    let mut world = World::new(vec![metre_crate(v(0.0, 0.5, 0.0))]);
    let mut builder = PieceBuilder::default();
    let halves = [-15.0, 15.0].map(|x| slab(&mut builder, x, 15.0));
    let repeated = BodyStep::new().step_with_level(
        0,
        &Settings::default(),
        &mut world.bodies,
        Some(over(&FixedLevel::assemble(&halves), &[FLOOR, FLOOR])),
        &mut Contacts::new(),
        &mut Vec::new(),
    );
    assert_eq!(repeated, Err(StepError::Settings), "one identity twice");

    let (level, ids) = (box_floor(), [FLOOR]);
    world.fall_asleep(&mut BodyStep::new(), over(&level, &ids));
    let good = to_bytes(|digest| world.bodies[0].body.encode(digest));
    let decodes =
        |bytes: &[u8]| Body::decode(&mut StateReader::new(bytes, 1 << 16).expect("reader")).is_ok();
    assert!(decodes(&good));
    // Last comes whether it has been still, after its force and torque. Its marks, six bits of a
    // byte, go before those.
    let still = good.len() - 1;
    let marks = still - 2 * 3 * size_of::<f32>() - 1;
    assert_eq!(good[marks], 4, "asleep, and nothing else");
    for (at, value) in [(marks, 64), (still, 1)] {
        let mut broken = good.clone();
        broken[at] = value;
        assert!(!decodes(&broken), "byte {at} as {value}");
    }
}
