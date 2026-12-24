//! A load on the powered deck. At release, an off-centre impulse knocks it clear.
//! The eight-second visit ends in free flight, before a box contact would be needed.
use std::sync::{Arc, Mutex};
use thrum_core::{StableId, profile::Number};
use thrum_dynamics3d::{Body, BodyEntry, BodyShape, BodyStep, Contacts, Settings, Turn, Vector3};

use super::{MeshPlacement, SkyGame, paint};

const DECK: f32 = 19.8;
const RELEASE: u64 = 332;
const LAST: u64 = 480;
const HALF: f32 = 0.6;

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(Number::literal(x), Number::literal(y), Number::literal(z))
}

struct Load {
    bodies: [BodyEntry; 1],
    contacts: Contacts,
    step: BodyStep,
}

impl Load {
    fn new() -> Self {
        let mut body = Body::solid(
            BodyShape::Cuboid {
                half_extents: v(HALF, HALF, HALF),
            },
            Number::literal(6.0),
            v(-3.1, DECK + HALF, -0.9),
            Turn::IDENTITY,
        )
        .expect("valid cargo dimensions");
        body.linear = v(0.66, 0., 0.);
        body.gravity_scale = Number::ZERO;
        Self {
            bodies: [BodyEntry {
                id: StableId(1),
                body,
            }],
            contacts: Contacts::new(),
            step: BodyStep::new(),
        }
    }

    fn advance(&mut self, tick: u64) -> Pose {
        if tick == RELEASE {
            let body = &mut self.bodies[0].body;
            body.gravity_scale = Number::ONE;
            let (mass, under) = (body.mass(), body.position + v(0., -0.55, HALF));
            body.apply_impulse_at(v(0.44, 4.6, -3.3) * mass, under);
        }
        if tick != 0 {
            self.step
                .step(&Settings::default(), &mut self.bodies, &mut self.contacts)
                .expect("one load in free space");
        }
        Pose::of(&self.bodies[0].body)
    }
}

/// Adjacent committed poses for presentation, shared by the sun and the forward view.
#[derive(Clone, Copy)]
pub(super) struct Pose {
    pub(super) base: [f32; 4],
    pub(super) turn: [f32; 4],
}

impl Pose {
    fn of(body: &Body) -> Self {
        let Vector3 { x, y, z } = body.position;
        let q = body.turn;
        let float = |n: Number| f32::from_bits(n.to_bits());
        Self {
            base: [float(x), float(y), float(z), 2. * HALF],
            turn: [q.x, q.y, q.z, q.w].map(float),
        }
    }

    pub(super) fn upright([x, y, z]: [f32; 3]) -> Self {
        Self {
            base: [x, y, z, 0.],
            turn: [0., 0., 0., 1.],
        }
    }

    /// At least as far as any corner of the box moved from where it was, in metres.
    pub(super) fn moved(&self, was: &Self) -> f32 {
        let apart = |a: [f32; 4], b: [f32; 4], sign: f32| {
            let by = a.iter().zip(b).map(|(a, b)| (a - sign * b).powi(2));
            by.sum::<f32>().sqrt()
        };
        let [ax, ay, az, side] = self.base;
        let [bx, by, bz, _] = was.base;
        let turned = apart(self.turn, was.turn, 1.0).min(apart(self.turn, was.turn, -1.0));
        apart([ax, ay, az, 0.0], [bx, by, bz, 0.0], 1.0) + turned * side * 3_f32.sqrt()
    }

    fn blend(self, next: Self, alpha: f32) -> Self {
        let mix = |a: [f32; 4], b: [f32; 4]| std::array::from_fn(|i| a[i] + alpha * (b[i] - a[i]));
        let turn = mix(self.turn, next.turn);
        let length = turn.iter().map(|x| x * x).sum::<f32>().sqrt();
        Self {
            base: mix(self.base, next.base),
            turn: turn.map(|x| x / length),
        }
    }
}

pub(super) struct Motion(Arc<Mutex<[Pose; 2]>>);

impl Motion {
    pub(super) fn attach(game: SkyGame) -> (SkyGame, Self) {
        let mut load = Load::new();
        let initial = load.advance(0);
        let poses = Arc::new(Mutex::new([initial; 2]));
        let write = Arc::clone(&poses);
        let game = game.with_fixed_update(move |tick, _| {
            let tick = tick % (LAST + 1);
            if tick == 0 {
                load = Load::new();
            }
            let now = load.advance(tick);
            let mut pair = write.lock().expect("cargo publication");
            *pair = [if tick == 0 { now } else { pair[1] }, now];
        });
        (game, Self(poses))
    }

    pub(super) fn sample(&self, phase: f32) -> Pose {
        let [a, b] = *self.0.lock().expect("cargo presentation");
        a.blend(b, phase)
    }
}

pub(super) fn deck() -> Vec<MeshPlacement> {
    let stone = paint([0.54, 0.52, 0.5], 0.85);
    let wood = paint([0.44, 0.26, 0.10], 0.72);
    let iron = paint([0.14, 0.21, 0.24], 0.55);
    let place = |mesh: &str, at, material| {
        MeshPlacement::new(format!("meshes/{mesh}"), "textures/white")
            .material(material)
            .at(at)
    };
    let mut list = vec![
        place("ground", [0., 0., 0.], stone),
        place("roof", [0., DECK - 0.2, 2.8], iron),
    ];
    for x in [-2.9, 2.9] {
        list.push(place("post", [x, 0., 0.2], iron).scale((DECK - 0.2) / 2.1));
        for z in [1.1, 2.32] {
            list.push(place("crate", [x, DECK, z], wood).scale(1.5));
        }
    }
    for x in [-2.2, -1., 0.2, 1.4, 2.6, 3.8, 5.] {
        for z in [-11.6, -6.4] {
            list.push(place("crate", [x, 0., z], wood).scale(1.5));
        }
    }
    list
}

#[test]
fn load_turns_at_release_and_stays_above_the_yard() {
    let mut load = Load::new();
    let mut previous = load.advance(0);
    for tick in 1..=LAST {
        let pose = load.advance(tick);
        if tick < RELEASE {
            assert_eq!(pose.base[1], DECK + HALF);
            assert_eq!(pose.turn, previous.turn);
        } else if tick == RELEASE {
            assert_ne!(pose.turn, previous.turn);
            assert!(pose.base[1] > previous.base[1] && pose.base[2] < previous.base[2]);
        }
        let sample = previous.blend(pose, 0.5);
        assert!((sample.turn.iter().map(|q| q * q).sum::<f32>() - 1.).abs() < 1e-5);
        assert!(pose.base[1] > HALF * 3_f32.sqrt());
        previous = pose;
    }
    assert!(previous.base[1] < 2. && previous.base[2] < -8.5);
}
