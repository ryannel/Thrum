//! Bodies made of hulls: they stand on their faces, stack, roll and are kept in a saved world.

use std::sync::Arc;

use thrum_core::{
    StableId,
    profile::{
        Digest, Number as N, StateBytes, StateDecode as _, StateEncode as _, StateReader, Vector,
        rotate_vector,
    },
};
use thrum_dynamics3d::{
    Body, BodyEntry, BodyShape, BodyStep, Contacts, FixedLevel, LevelInput, PieceBuilder, Settings,
    Turn, Vector3,
};
use thrum_sim3d::{
    CompoundShape, ConvexHull, Hulls, MeshPlacement, MeshSource, PartShape, ShapePart, UnitTurn,
};

fn n(x: f32) -> N {
    N::literal(x)
}

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(n(x), n(y), n(z))
}

/// The cosine and the sine of a share of a full turn.
fn round(share: N) -> [N; 2] {
    let x = Vector {
        x: N::ONE,
        y: N::ZERO,
    };
    let Vector { x, y } = rotate_vector(share, x);
    [x, y]
}

/// A drum on its end, or a crate when it has four sides.
fn drum(sides: u8, radius: f32, half: f32) -> &'static ConvexHull {
    drum_of(&mut Hulls::default(), sides, radius, half)
}

fn drum_of(hulls: &mut Hulls, sides: u8, radius: f32, half: f32) -> &'static ConvexHull {
    let mut corners = Vec::new();
    for height in [-n(half), n(half)] {
        for side in 0..sides {
            let share = (N::from_i32(side.into()) + n(0.5)) / N::from_i32(sides.into());
            let [cos, sin] = round(share);
            corners.push(Vector3::new(cos * n(radius), height, -sin * n(radius)));
        }
    }
    let mut faces = vec![
        (0..sides).rev().collect::<Vec<_>>(),
        (sides..2 * sides).collect(),
    ];
    faces.extend((0..sides).map(|side| {
        let next = (side + 1) % sides;
        vec![side, next, next + sides, side + sides]
    }));
    hulls.keep(&corners, &faces).expect("a drum")
}

fn made_of(parts: &[(&'static ConvexHull, Vector3)]) -> BodyShape {
    let parts: Vec<_> = (0..)
        .zip(parts)
        .map(|(id, &(hull, offset))| ShapePart {
            id,
            shape: PartShape::Hull {
                hull,
                size: v(1.0, 1.0, 1.0),
            },
            offset,
            turn: UnitTurn::IDENTITY,
        })
        .collect();
    BodyShape::Compound(CompoundShape::new(&parts).expect("parts"))
}

fn body(shape: BodyShape, at: Vector3, turn: Turn) -> Body {
    Body::solid(shape, n(500.0), at, turn).expect("a body")
}

struct World {
    tick: u64,
    bodies: Vec<BodyEntry>,
    contacts: Contacts,
    level: FixedLevel,
    step: BodyStep,
}

impl World {
    /// Bodies over a floor of two triangles, tipped by a share of a full turn about z.
    fn new(bodies: Vec<Body>, tipped: f32) -> Self {
        let [cos, sin] = round(n(tipped));
        let at = |x: f32, z: f32| Vector3::new(n(x) * cos, -n(x) * sin, n(z));
        let corners = [
            at(-40.0, 40.0),
            at(40.0, 40.0),
            at(40.0, -40.0),
            at(-40.0, -40.0),
        ];
        let source = MeshSource::new(corners.to_vec(), vec![[0, 1, 2], [0, 2, 3]]);
        let floor = PieceBuilder::default()
            .mesh(
                0,
                &source.expect("a mesh"),
                MeshPlacement {
                    origin: Vector3::ZERO,
                    axes: [v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0), v(0.0, 0.0, 1.0)],
                },
            )
            .expect("a floor");
        Self {
            tick: 0,
            bodies: (1..)
                .zip(bodies)
                .map(|(id, body)| BodyEntry {
                    id: StableId(id),
                    body,
                })
                .collect(),
            contacts: Contacts::new(),
            level: FixedLevel::assemble(&[floor]),
            step: BodyStep::default(),
        }
    }

    fn run(&mut self, ticks: u32) -> usize {
        let level = LevelInput {
            level: &self.level,
            layers: 1,
            friction: n(0.6),
            restitution: N::ZERO,
            piece_ids: None,
            materials: None,
        };
        for _ in 0..ticks {
            let settings = Settings::default();
            let bodies = &mut self.bodies;
            self.step
                .step_with_level(
                    self.tick,
                    &settings,
                    bodies,
                    Some(level),
                    &mut self.contacts,
                    &mut Vec::new(),
                )
                .expect("a step");
            self.tick += 1;
        }
        self.step.stats().awake
    }

    fn at(&self, body: usize) -> [N; 3] {
        let at = self.bodies[body].body.position;
        [at.x, at.y, at.z]
    }
}

#[test]
fn a_tower_of_drums_stands_and_sleeps() {
    let hull = drum(12, 0.4, 0.45);
    let height = |drum: u8| n(0.45) + n(0.9) * N::from_i32(drum.into());
    let tower = (0..5_u8).map(|at| {
        body(
            made_of(&[(hull, Vector3::ZERO)]),
            Vector3::new(N::ZERO, height(at), N::ZERO),
            Turn::IDENTITY,
        )
    });
    let mut world = World::new(tower.collect(), 0.0);
    assert_eq!(world.run(150), 0, "still awake");
    for drum in 0..5_u8 {
        let [x, y, z] = world.at(drum.into());
        assert!((y - height(drum)).abs() < n(0.03), "drum {drum} at {y:?}");
        let aside = x.abs().max(z.abs());
        assert!(aside < n(0.03), "drum {drum} is {aside:?} aside");
    }
}

#[test]
fn a_drum_rolls_down_a_slope_that_a_crate_stands_on() {
    // The drum lies across the slope, which falls towards +x.
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let lying = Turn::new(n(half), n(half), N::ZERO, N::ZERO).expect("a turn");
    let drum = made_of(&[(drum(16, 0.4, 0.5), Vector3::ZERO)]);
    let crate_of_wood = made_of(&[(self::drum(4, 0.5, 0.35), Vector3::ZERO)]);
    let bodies = vec![
        body(drum, v(0.0, 0.42, 0.0), lying),
        body(crate_of_wood, v(0.0, 0.37, 3.0), Turn::IDENTITY),
    ];
    let mut world = World::new(bodies, 0.038_888_89);
    world.run(180);
    let ([rolled, height, aside], [stood, ..]) = (world.at(0), world.at(1));
    assert!(rolled > n(3.0), "the drum is at {rolled:?}");
    assert!(stood < n(0.3), "the crate is at {stood:?}");
    assert!(aside.abs() < n(0.5), "{aside:?}");
    let [cos, sin] = round(n(0.038_888_89));
    let over = height + rolled * sin / cos;
    assert!((over - n(0.41)).abs() < n(0.04), "{over:?} over the slope");
}

#[test]
fn a_table_of_five_hulls_stands_on_its_legs_and_holds_a_drum() {
    let top = drum(4, 0.9, 0.05);
    let leg = drum(4, 0.07, 0.35);
    let mut parts = vec![(top, v(0.0, 0.75, 0.0))];
    parts.extend(
        [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)].map(|(x, z)| (leg, v(x, 0.35, z))),
    );
    let bodies = vec![
        body(made_of(&parts), v(0.0, 0.01, 0.0), Turn::IDENTITY),
        body(
            made_of(&[(drum(10, 0.2, 0.2), Vector3::ZERO)]),
            v(0.3, 1.05, 0.2),
            Turn::IDENTITY,
        ),
    ];
    let mut world = World::new(bodies, 0.0);
    assert_eq!(world.run(200), 0, "still awake");
    assert!(world.at(0)[1].abs() < n(0.02), "{:?}", world.at(0));
    let [x, y, _] = world.at(1);
    assert!(
        (y - N::ONE).abs() < n(0.03) && (x - n(0.3)).abs() < n(0.03),
        "{:?}",
        world.at(1)
    );
}

#[test]
fn a_saved_world_brings_its_hulls_back() {
    let mut hulls = Hulls::default();
    let hull = drum_of(&mut hulls, 9, 0.3, 0.2);
    let own = body(
        made_of(&[(hull, v(0.0, 0.1, 0.0))]),
        v(0.0, 1.0, 0.0),
        Turn::IDENTITY,
    );
    let written = |body: &Body| {
        let mut bytes = StateBytes::new(4_096);
        bytes.record(|digest: &mut Digest<'_>| body.encode(digest));
        bytes.into_bytes().expect("within the limit")
    };
    let bytes = written(&own);
    let read = |hulls: Hulls| {
        let mut reader = StateReader::new(&bytes, 4_096).expect("a reader");
        reader.give(Arc::new(hulls));
        Body::decode(&mut reader)
    };
    assert_eq!(written(&read(hulls).expect("the same body")), bytes);
    // A program that does not know the model refuses the world instead of guessing.
    assert!(read(Hulls::default()).is_err());
}
