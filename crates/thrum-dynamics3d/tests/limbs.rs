//! Bodies that fall: they hold together, fold no further than a person does, lie still soon, and
//! fall the same again from what was kept of them.
use thrum_core::{
    StableId,
    profile::{Number as N, StateBytes, StateDecode, StateEncode, StateReader},
};
use thrum_dynamics3d::{
    BodyEntry, BodyStep, Contacts, FixedLevel, Joined, JointEntry, JointKind, LevelInput,
    PieceBuilder, Settings, Turn, Vector3,
    limbs::{self, Limb, LimbKind, LimbState, MOST_LIMBS},
};

fn n(x: f32) -> N {
    N::literal(x)
}

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(n(x), n(y), n(z))
}

/// A person of 1.8 m with the arms down, feet on the ground.
fn person() -> Vec<Limb> {
    use LimbKind::*;
    let limb = |kind, above, side: N, from: [f32; 3], to: [f32; 3], radius| Limb {
        kind,
        above,
        from: Vector3::new(side * n(from[0]), n(from[1]), n(from[2])),
        to: Vector3::new(side * n(to[0]), n(to[1]), n(to[2])),
        radius: n(radius),
    };
    let mut limbs = vec![
        limb(Hips, 0, N::ONE, [0.0, 0.92, 0.0], [0.0, 1.02, 0.0], 0.13),
        limb(Belly, 0, N::ONE, [0.0, 1.05, 0.0], [0.0, 1.18, 0.0], 0.12),
        limb(Chest, 1, N::ONE, [0.0, 1.22, 0.0], [0.0, 1.42, 0.0], 0.14),
        limb(Head, 2, N::ONE, [0.0, 1.5, 0.0], [0.0, 1.72, -0.02], 0.09),
    ];
    for side in [-N::ONE, N::ONE] {
        let arm = u8::try_from(limbs.len()).expect("few");
        limbs.push(limb(
            UpperArm,
            2,
            side,
            [0.2, 1.42, 0.0],
            [0.23, 1.14, 0.0],
            0.05,
        ));
        limbs.push(limb(
            Forearm,
            arm,
            side,
            [0.23, 1.14, 0.0],
            [0.24, 0.8, -0.05],
            0.04,
        ));
    }
    for side in [-N::ONE, N::ONE] {
        let leg = u8::try_from(limbs.len()).expect("few");
        limbs.push(limb(
            Thigh,
            0,
            side,
            [0.1, 0.92, 0.0],
            [0.1, 0.5, -0.01],
            0.07,
        ));
        limbs.push(limb(
            Shin,
            leg,
            side,
            [0.1, 0.5, -0.01],
            [0.1, 0.05, 0.0],
            0.05,
        ));
    }
    limbs
}

struct World {
    limbs: Vec<Limb>,
    fallen: Vec<(StableId, [LimbState; MOST_LIMBS], u32)>,
    level: FixedLevel,
    contacts: Contacts,
    step: BodyStep,
    settings: Settings,
    tick: u64,
    bodies: Vec<BodyEntry>,
    joints: Vec<JointEntry>,
}

impl World {
    /// A floor, and a stair of eight steps that comes down to it along -Z from Z 0.
    fn new() -> Self {
        let slab = |at: Vector3, half: Vector3| {
            let half = [
                Vector3::new(half.x, N::ZERO, N::ZERO),
                Vector3::new(N::ZERO, half.y, N::ZERO),
                Vector3::new(N::ZERO, N::ZERO, half.z),
            ];
            PieceBuilder::default()
                .solid_box(0, at, half)
                .expect("a box")
        };
        let mut pieces = vec![slab(v(0.0, -0.5, 0.0), v(60.0, 0.5, 60.0))];
        for step in 0..8 {
            let high = n(0.09) * N::from_i32(step + 1);
            let at = n(0.15) + n(0.3) * N::from_i32(step);
            let half = Vector3::new(n(1.5), high, n(0.15));
            pieces.push(slab(Vector3::new(N::ZERO, high, at), half));
        }
        pieces.push(slab(v(0.0, 0.72, 4.4), v(1.5, 0.72, 2.0)));
        Self {
            limbs: person(),
            fallen: Vec::new(),
            level: FixedLevel::assemble(&pieces),
            contacts: Contacts::new(),
            step: BodyStep::new(),
            settings: Settings::default(),
            tick: 0,
            bodies: Vec::new(),
            joints: Vec::new(),
        }
    }

    fn fall(&mut self, at: Vector3, linear: Vector3) -> usize {
        let id = StableId(self.fallen.len() as u128 + 1);
        let place = (at, Turn::IDENTITY, N::ONE);
        self.fallen
            .push((id, limbs::stood(&self.limbs, place, linear), 0));
        self.fallen.len() - 1
    }

    fn push(&mut self, who: usize, limb: usize, impulse: Vector3) {
        let state = &mut self.fallen[who].1[limb];
        let at = state.position;
        state.strike(&self.limbs[limb], N::ONE, impulse, at);
    }

    fn step(&mut self) {
        let Self {
            limbs,
            bodies,
            joints,
            ..
        } = self;
        bodies.clear();
        joints.clear();
        for (id, states, age) in &mut self.fallen {
            let seconds = N::from_i32(i32::try_from(*age).expect("short")) / N::from_i32(60);
            let left = (n(0.5) - seconds) / n(0.4);
            let tone = left.max(N::ZERO).min(N::ONE);
            let made = (N::ONE, tone, self.settings.tick);
            let states = &states[..limbs.len()];
            limbs::give(*id, limbs, states, made, (bodies, joints)).expect("limbs");
            *age += 1;
        }
        bodies.sort_by_key(|entry| entry.id);
        self.tick += 1;
        let level = LevelInput {
            level: &self.level,
            layers: u64::MAX,
            friction: n(0.8),
            restitution: N::ZERO,
            piece_ids: None,
            materials: None,
        };
        let world = Joined {
            bodies,
            joints,
            cars: &mut [],
        };
        self.step
            .step_joined(
                self.tick,
                &self.settings,
                world,
                Some(level),
                &mut self.contacts,
                &mut Vec::new(),
            )
            .expect("a step");
        for (at, (id, states, _)) in self.fallen.iter_mut().enumerate() {
            let own: Vec<BodyEntry> = bodies
                .iter()
                .filter(|entry| limbs::limb_owner(entry.id) == *id)
                .cloned()
                .collect();
            let from = at * (limbs.len() - 1);
            limbs::take(*id, &mut states[..limbs.len()], &own, &joints[from..]);
        }
    }

    fn still(&self) -> bool {
        self.fallen
            .iter()
            .all(|(_, states, _)| states[..self.limbs.len()].iter().all(LimbState::is_asleep))
    }

    /// How far the furthest joint of anybody is from together, in metres.
    fn gap(&self) -> N {
        let mut widest = N::ZERO;
        for JointEntry { joint, .. } in &self.joints {
            let point = |id: StableId, at: Vector3| {
                let body = self.bodies.iter().find(|entry| entry.id == id);
                let body = &body.expect("a limb").body;
                body.position + body.turn.rotate(at)
            };
            let [on, own] = joint.frames.map(|frame| frame.at);
            let apart = point(joint.a.expect("a limb above"), on) - point(joint.b, own);
            widest = widest.max(apart.length());
        }
        widest
    }

    /// Go on until everybody lies still.
    fn settle(&mut self) {
        while !self.still() {
            assert!(self.tick < 360, "still falling after {} ticks", self.tick);
            self.step();
            assert!(self.gap() < n(0.02), "tick {}: {:?}", self.tick, self.gap());
        }
    }
}

#[test]
fn whichever_way_somebody_falls_the_limbs_hold_together_and_lie_still() {
    for push in [
        v(0.0, 0.0, 0.0),
        v(0.0, 0.0, -60.0),
        v(0.0, 0.0, 90.0),
        v(80.0, 0.0, 0.0),
    ] {
        let mut world = World::new();
        world.fall(v(0.0, 0.0, -10.0), Vector3::ZERO);
        world.push(0, 2, push);
        world.settle();
        let states = &world.fallen[0].1;
        for (at, limb) in world.limbs.iter().enumerate() {
            let height = states[at].position.y;
            assert!(
                height > n(0.0) && height < n(0.6),
                "{:?} at {height:?}",
                limb.kind
            );
        }
        // No knee and no elbow bends back.
        for JointEntry { joint, .. } in &world.joints {
            if joint.kind == JointKind::Hinge {
                let bent = joint.reading().place;
                assert!(bent > n(-0.15) && bent < n(2.6), "{bent:?}");
            }
        }
    }
}

#[test]
fn somebody_pushed_at_the_top_of_a_stair_goes_down_it() {
    let mut world = World::new();
    world.fall(v(0.0, 1.44, 2.5), v(0.0, 0.0, -1.5));
    world.push(0, 2, v(0.0, 0.0, -80.0));
    world.settle();
    let hips = world.fallen[0].1[0].position;
    assert!(hips.y < n(1.2) && hips.z < n(1.3), "{hips:?}");
}

fn kept(state: &impl StateEncode) -> Vec<u8> {
    let mut bytes = StateBytes::new(1 << 20);
    bytes.record(|digest| state.encode(digest));
    bytes.into_bytes().expect("a save")
}

fn read<T: StateDecode>(bytes: &[u8]) -> T {
    let mut reader = StateReader::new(bytes, bytes.len()).expect("few bytes");
    T::decode(&mut reader).expect("what was kept")
}

#[test]
fn a_fall_goes_on_the_same_from_the_bytes_that_were_kept_of_it() {
    let bytes = |world: &World| {
        let states = world.fallen[0].1.iter().map(kept);
        states.collect::<Vec<_>>()
    };
    let mut world = World::new();
    world.fall(v(0.0, 0.0, -10.0), v(0.0, 0.0, -1.4));
    world.push(0, 2, v(20.0, 0.0, -60.0));
    for _ in 0..30 {
        world.step();
    }
    let mut again = World::new();
    again.fall(Vector3::ZERO, Vector3::ZERO);
    (again.tick, again.fallen[0].2) = (world.tick, world.fallen[0].2);
    for (own, was) in again.fallen[0].1.iter_mut().zip(bytes(&world)) {
        *own = read(&was);
    }
    again.contacts = read(&kept(&world.contacts));
    for _ in 0..90 {
        world.step();
        again.step();
        assert_eq!(bytes(&world), bytes(&again), "tick {}", world.tick);
    }
}

#[test]
fn a_limb_names_whom_it_is_of() {
    let owner = StableId(77);
    assert_eq!(limbs::limb_number(owner), None);
    assert_eq!(limbs::limb_owner(owner), owner);
    for limb in [0, 1, MOST_LIMBS - 1] {
        let id = limbs::limb_id(owner, limb);
        assert_eq!(
            (limbs::limb_owner(id), limbs::limb_number(id)),
            (owner, Some(limb))
        );
    }
}
