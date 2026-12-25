//! What stands on a moving floor, and what each piece of a level is made of.
use thrum_core::{
    StableId,
    profile::{
        Number as N, StateBytes, StateDecode, StateEncode, StateReader, Vector, normalize_turn,
        rotate_vector,
    },
};
use thrum_dynamics3d::{
    Body, BodyEntry, BodyShape, BodyState, BodyStep, Contacts, FixedLevel, Frame, Joined, Joint,
    JointEntry, JointId, JointKind, LevelInput, Material, PieceBuilder, Riding, Settings, Turn,
    Vector3,
};

const BALL: usize = 0;
const DECK: usize = 1;

fn n(value: f32) -> N {
    N::literal(value)
}

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(n(x), n(y), n(z))
}

fn whole(number: u32) -> N {
    N::from_i32(i32::try_from(number).expect("a small number"))
}

/// Whether two numbers are no further apart than this.
fn near(a: N, b: f32, apart: f32) -> bool {
    (a - n(b)).abs() < n(apart)
}

struct World {
    step: BodyStep,
    contacts: Contacts,
    settings: Settings,
    bodies: Vec<BodyEntry>,
}

impl World {
    /// Something that rests in the middle of a deck of 20 m by 1 m by 20 m, whose top is at zero.
    fn new(shape: BodyShape, high: f32) -> Self {
        let deck = BodyShape::Cuboid {
            half_extents: v(10.0, 0.5, 10.0),
        };
        let on = Body::solid(shape, N::ONE, v(0.0, high, 0.0), Turn::IDENTITY).expect("a body");
        let deck = Body::kinematic(deck, v(0.0, -0.5, 0.0), Turn::IDENTITY).expect("a deck");
        let mut world = Self {
            step: BodyStep::new(),
            contacts: Contacts::new(),
            settings: Settings::default(),
            bodies: (1..)
                .zip([on, deck])
                .map(|(id, body)| BodyEntry {
                    id: StableId(id),
                    body,
                })
                .collect(),
        };
        world.run(10, |_, _| ());
        world
    }

    fn ball() -> Self {
        Self::new(BodyShape::Sphere { radius: n(0.5) }, 0.5)
    }

    fn run(&mut self, ticks: u32, mut before: impl FnMut(u32, &mut Self)) {
        for tick in 0..ticks {
            before(tick, self);
            self.step
                .step(&self.settings, &mut self.bodies, &mut self.contacts)
                .expect("a step");
        }
    }

    /// How far the first body is from where it stood on the deck, across the deck.
    fn off(&self) -> N {
        let away = self.bodies[BALL].body.position - self.bodies[DECK].body.position;
        Vector3::new(away.x, N::ZERO, away.z).length()
    }
}

/// The speed of a deck that swings four metres to each side in ten seconds: 2.5 m/s at most.
fn swing(tick: u32) -> Vector3 {
    let ahead = Vector {
        x: N::ONE,
        y: N::ZERO,
    };
    let sine = rotate_vector(normalize_turn(whole(tick) / n(600.0)), ahead).y;
    Vector3::new(sine * n(2.513), N::ZERO, N::ZERO)
}

#[test]
fn a_ball_rides_a_deck_that_swings() {
    let mut world = World::ball();
    world.run(600, |tick, world| {
        world.bodies[DECK].body.linear = swing(tick);
    });
    assert!(world.off() < n(0.02), "it slipped {:?} m", world.off());
    assert!(world.bodies[BALL].body.angular.length() < n(0.05));
}

#[test]
fn a_ball_that_rolls_free_keeps_two_sevenths_of_its_decks_speed() {
    let mut world = World::ball();
    world.bodies[BALL].body.riding = Riding::Free;
    world.run(60, |_, world| {
        world.bodies[DECK].body.linear = v(2.1, 0.0, 0.0);
    });
    let ball = &world.bodies[BALL].body;
    assert!(near(ball.linear.x, 0.6, 0.01), "{:?}", ball.linear);
}

#[test]
fn a_ball_goes_round_with_a_turntable() {
    let mut world = World::ball();
    world.bodies[BALL].body.position = v(3.0, 0.5, 0.0);
    world.run(10, |_, _| ());
    // Up to a turn in eight seconds, over two.
    world.run(480, |tick, world| {
        let share = (whole(tick) / n(120.0)).min(N::ONE);
        world.bodies[DECK].body.angular.y = share * n(std::f32::consts::TAU / 8.0);
    });
    let [ball, deck] = [BALL, DECK].map(|at| &world.bodies[at].body);
    let on_deck = deck.turn.unrotate(ball.position - deck.position);
    let off = (on_deck - v(3.0, 1.0, 0.0)).length();
    assert!(
        off < n(0.1),
        "it went {off:?} m from where it stood on the table"
    );
}

/// The way of a rolling ball on a deck, as somebody on the deck sees it.
fn rolls(deck: impl Fn(u32) -> Vector3, damping: f32) -> Vector3 {
    let mut world = World::ball();
    let ball = &mut world.bodies[BALL].body;
    (ball.linear, ball.angular) = (v(0.0, 0.0, 2.0), v(4.0, 0.0, 0.0));
    ball.linear_damping = n(damping);
    world.run(120, |tick, world| {
        world.bodies[DECK].body.linear = deck(tick);
    });
    world.bodies[BALL].body.position - world.bodies[DECK].body.position
}

#[test]
fn a_ball_rolls_on_a_moving_deck_as_on_one_that_stands() {
    for damping in [0.0, 0.8] {
        let still = rolls(|_| Vector3::ZERO, damping);
        let moving = rolls(swing, damping);
        let apart = (moving - still).length();
        assert!(
            apart < n(0.03),
            "{apart:?} m apart: {moving:?} for {still:?}"
        );
    }
}

#[test]
fn a_deck_with_no_grip_slides_away_under_a_ball() {
    let mut world = World::ball();
    world.bodies[DECK].body.friction = N::ZERO;
    world.run(60, |_, world| {
        world.bodies[DECK].body.linear = v(2.0, 0.0, 0.0);
    });
    assert!(near(world.bodies[BALL].body.position.x, 0.0, 0.001));
    assert!(near(world.off(), 2.0, 0.01));
}

#[test]
fn what_stands_on_a_deck_says_how_fast_it_goes_and_a_jump_keeps_that_speed() {
    let cube = BodyShape::Cuboid {
        half_extents: v(0.5, 0.5, 0.5),
    };
    for mut world in [World::ball(), World::new(cube, 0.5)] {
        assert_eq!(world.bodies[BALL].body.rides, Vector3::ZERO);
        world.run(30, |_, world| {
            world.bodies[DECK].body.linear = v(1.5, 0.0, 0.0);
        });
        assert_eq!(world.bodies[BALL].body.rides, v(1.5, 0.0, 0.0));
        world.bodies[BALL].body.linear.y = n(4.0);
        world.run(10, |_, _| ());
        let jumped = &world.bodies[BALL].body;
        assert_eq!(jumped.rides, Vector3::ZERO);
        assert!(near(jumped.linear.x, 1.5, 0.03), "{jumped:?}");
    }
}

#[test]
fn a_deck_that_starts_at_once_takes_a_ball_as_it_takes_a_crate() {
    let cube = BodyShape::Cuboid {
        half_extents: v(0.5, 0.5, 0.5),
    };
    // To and fro at 1.5 m/s, turning about at once. Each time a crate slides v²/2µg, and a turn is
    // twice the speed.
    let slides = [World::ball(), World::new(cube, 0.5)].map(|mut world| {
        world.run(60, |_, world| world.bodies[DECK].body.linear.x = n(1.5));
        let start = world.off();
        world.run(120, |_, world| world.bodies[DECK].body.linear.x = n(-1.5));
        assert!(
            world.bodies[BALL].body.angular.length() < n(0.05),
            "it rolls"
        );
        (start, world.off())
    });
    for (start, end) in slides {
        assert!(near(start, 0.19, 0.03), "{start:?} m as the deck starts");
        assert!(
            near(end, 3.0 * 0.19, 0.06),
            "{end:?} m after it turns about"
        );
    }
}

/// Something that stands still beside the deck, between its middle and its far end.
fn post(id: u128, x: f32) -> BodyEntry {
    let shape = BodyShape::Cuboid {
        half_extents: v(0.5, 0.5, 5.0),
    };
    let body = Body::fixed(shape, v(x, 0.8, 0.0), Turn::IDENTITY).expect("a post");
    BodyEntry {
        id: StableId(id),
        body,
    }
}

/// The speed of a deck that a rule moves by `5 - cos * 5` over eight seconds: 3.93 m/s at most.
fn ferry(tick: u32) -> Vector3 {
    let ahead = Vector {
        x: N::ONE,
        y: N::ZERO,
    };
    let sine = rotate_vector(normalize_turn(whole(tick) / n(480.0)), ahead).y;
    Vector3::new(sine * n(3.927), N::ZERO, N::ZERO)
}

#[test]
fn a_wall_on_a_ferrys_way_holds_a_ball_as_it_holds_a_crate() {
    let cube = BodyShape::Cuboid {
        half_extents: v(0.5, 0.5, 0.5),
    };
    let ends = [World::ball(), World::new(cube, 0.5)].map(|mut world| {
        world.bodies.push(post(3, 6.0));
        let mut fastest = N::ZERO;
        world.run(480, |tick, world| {
            world.bodies[DECK].body.linear = ferry(tick);
            fastest = fastest.max(world.bodies[BALL].body.linear.length());
        });
        assert!(fastest < n(4.0), "{fastest:?} m/s on a deck of 3.93 m/s");
        let end = &world.bodies[BALL].body;
        assert!(end.linear.length() < n(0.1), "it goes on: {end:?}");
        end.position.x
    });
    // The wall takes both five metres of the way there, and the deck takes them all the way back.
    assert!(ends.iter().all(|&end| near(end, -5.0, 0.15)), "{ends:?}");
}

#[test]
fn a_deck_that_slows_under_a_held_ball_leaves_it_there() {
    let slows = |tick: u32| {
        let left = (whole(180.min(tick)) - n(120.0)).max(N::ZERO) / n(60.0);
        n(2.0) * (N::ONE - left)
    };
    // One ball at a wall, and three in a row, which the wall holds by the first.
    for behind in 0..3_u8 {
        let mut world = World::ball();
        world.bodies.push(post(3, 1.0));
        for at in 1..=behind {
            let mut body = world.bodies[BALL].body.clone();
            body.position.x = N::from_i32(-i32::from(at));
            let id = StableId(10 + u128::from(at));
            world.bodies.push(BodyEntry { id, body });
        }
        world.run(300, |tick, world| {
            world.bodies[DECK].body.linear.x = slows(tick);
        });
        for entry in world.bodies.iter().filter(|e| e.id.0 == 1 || e.id.0 > 3) {
            let place = if entry.id.0 == 1 {
                0.0
            } else {
                10.0 - f32::from(u8::try_from(entry.id.0).expect("a small id"))
            };
            let (at, speed) = (entry.body.position.x, entry.body.linear.length());
            assert!(near(at, place, 0.2), "{behind}: {at:?} for {place}");
            assert!(speed < n(0.1), "{behind}: {speed:?} m/s");
        }
    }
}

#[test]
fn a_rope_holds_a_ball_on_a_deck_as_a_wall_does() {
    let mut world = World::ball();
    let tied = [v(-1.0, 0.5, 0.0), Vector3::ZERO].map(|at| Frame {
        at,
        turn: Turn::IDENTITY,
    });
    let rope = JointKind::Tether { length: n(1.0) };
    let joint = Joint::new(rope, None, StableId(1), tied);
    let mut joints = [JointEntry {
        id: JointId {
            owner: StableId(1),
            slot: 0,
        },
        joint,
    }];
    for tick in 0..300_u32 {
        let slows = (whole(180.min(tick)) - n(120.0)).max(N::ZERO) / n(60.0);
        world.bodies[DECK].body.linear.x = n(2.0) * (N::ONE - slows);
        world
            .step
            .step_joined(
                u64::from(tick),
                &world.settings,
                Joined {
                    bodies: &mut world.bodies,
                    joints: &mut joints,
                    cars: &mut [],
                },
                None,
                &mut world.contacts,
                &mut Vec::new(),
            )
            .expect("a step");
    }
    let ball = &world.bodies[BALL].body;
    assert!(near(ball.position.x, 0.0, 0.1), "{ball:?}");
    assert!(ball.linear.length() < n(0.1), "{ball:?}");
}

#[test]
fn balls_meet_on_a_moving_deck_as_on_one_that_stands() {
    // A ball rolls into the one in the middle against the deck's way, and that one then into a rail
    // that goes with the deck and back off it.
    let went = |speed: f32| {
        let mut world = World::ball();
        let ball = world.bodies[BALL].body.clone();
        for (id, x) in [(3, 2.0), (4, -3.0)] {
            let mut body = ball.clone();
            body.position.x = n(x);
            if id == 4 {
                let rail = BodyShape::Cuboid {
                    half_extents: v(0.5, 0.5, 5.0),
                };
                body = Body::kinematic(rail, v(x, 0.8, 0.0), Turn::IDENTITY).expect("a rail");
            }
            body.restitution = n(0.8);
            let id = StableId(id);
            world.bodies.push(BodyEntry { id, body });
        }
        world.bodies[BALL].body.restitution = n(0.8);
        world.run(60, |tick, world| {
            let speed = n(speed) * (whole(tick) / n(40.0)).min(N::ONE);
            world.bodies[DECK].body.linear.x = speed;
            world.bodies[3].body.linear.x = speed;
        });
        let struck = &mut world.bodies[2].body;
        struck.linear.x = struck.linear.x - n(3.0);
        struck.angular.z = n(6.0);
        world.run(120, |_, _| ());
        let deck = world.bodies[DECK].body.position.x;
        world.bodies[BALL].body.position.x - deck
    };
    let (still, moving) = (went(0.0), went(1.5));
    assert!(near(still, -1.58, 0.1), "{still:?}");
    assert!((still - moving).abs() < n(0.01), "{moving:?} for {still:?}");
}

#[test]
fn a_ball_that_drops_on_a_moving_deck_stays_and_one_that_rolls_on_goes_on() {
    let mut world = World::ball();
    world.bodies[BALL].body.position = v(0.0, 1.0, 0.0);
    let moving = |_: u32, world: &mut World| world.bodies[DECK].body.linear.x = n(1.0);
    world.run(180, moving);
    assert!(
        world.off() < n(0.6),
        "it fell on the deck and went {:?} m back",
        world.off()
    );
    let mut world = World::ball();
    let ball = &mut world.bodies[BALL].body;
    ball.position = v(0.0, 0.55, 4.0);
    (ball.linear, ball.angular) = (v(0.0, 0.0, -2.0), v(-4.0, 0.0, 0.0));
    world.run(180, moving);
    let ball = &world.bodies[BALL].body;
    assert!(near(ball.linear.x, 1.0, 0.05), "{:?}", ball.linear);
    assert!(near(ball.linear.z, -2.0, 0.1), "{:?}", ball.linear);
}

#[test]
fn a_lift_that_drops_faster_than_a_fall_leaves_its_ball_in_the_air() {
    let mut world = World::ball();
    world.run(20, |tick, world| {
        world.bodies[DECK].body.linear.y = n(-0.5) * N::from_i32(tick.cast_signed());
    });
    let fallen = n(0.5) - world.bodies[BALL].body.position.y;
    assert!(
        near(fallen, 0.5, 0.1),
        "it fell {fallen:?} m in a third of a second"
    );
}

#[test]
fn a_body_is_written_as_before_until_a_floor_moves_it() {
    let bytes = |state: &BodyState| {
        let mut bytes = StateBytes::new(1_024);
        bytes.record(|digest| state.encode(digest));
        bytes.into_bytes().expect("bytes")
    };
    let mut world = World::ball();
    world.run(30, |_, world| {
        world.bodies[DECK].body.linear = v(1.5, 0.0, 0.0);
    });
    let mut ball = world.bodies[BALL].body.state();
    ball.riding = Riding::Free;
    let mut plain = ball;
    (plain.riding, plain.rides) = (Riding::Rides, Vector3::ZERO);
    let mut deck = world.bodies[DECK].body.state();
    deck.went = Some([v(1.0, 2.0, 3.0), v(0.0, 1.0, 0.0)]);
    for (state, longer) in [(ball, 12), (deck, 24)] {
        let written = bytes(&state);
        let mut reader = StateReader::new(&written, 1_024).expect("a reader");
        assert_eq!(BodyState::decode(&mut reader).expect("a body"), state);
        if longer == 12 {
            assert_eq!(written.len(), bytes(&plain).len() + longer);
        }
    }
}

/// Two floors side by side, one half of the world each, and what each is made of.
fn floors(materials: [Material; 2], mut body: Body, ticks: u32) -> Vec<BodyState> {
    let half = |x: f32| {
        let edges = [v(100.0, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 100.0)];
        PieceBuilder::default().solid_box(0, v(x, -0.5, 0.0), edges)
    };
    let pieces = [half(-100.0), half(100.0)].map(|piece| piece.expect("a floor"));
    let level = FixedLevel::assemble(&pieces);
    let settings = Settings::default();
    let (mut step, mut contacts) = (BodyStep::new(), Contacts::new());
    body.position.x = n(50.0)
        * if body.position.x < N::ZERO {
            -N::ONE
        } else {
            N::ONE
        };
    let mut bodies = [BodyEntry {
        id: StableId(1),
        body,
    }];
    (0..ticks)
        .map(|tick| {
            let level = LevelInput {
                level: &level,
                layers: 1,
                friction: n(0.6),
                restitution: N::ZERO,
                piece_ids: None,
                materials: Some(&materials),
            };
            step.step_with_level(
                u64::from(tick),
                &settings,
                &mut bodies,
                Some(level),
                &mut contacts,
                &mut Vec::new(),
            )
            .expect("a step");
            bodies[0].body.state()
        })
        .collect()
}

const STONE: Material = Material {
    friction: N::literal(0.6),
    restitution: N::ZERO,
};

#[test]
fn a_crate_slides_as_far_as_the_ice_under_it_lets_it() {
    let ice = Material {
        friction: n(0.02),
        ..STONE
    };
    let cube = BodyShape::Cuboid {
        half_extents: v(0.5, 0.25, 0.5),
    };
    let slid = |side: f32| {
        let mut sled =
            Body::solid(cube.clone(), N::ONE, v(side, 0.25, 0.0), Turn::IDENTITY).expect("a crate");
        sled.linear = v(0.0, 0.0, 3.0);
        let went = floors([STONE, ice], sled, 420);
        went.last().expect("a tick").position.z
    };
    // How far it goes is v² / 2µg, where µ is the root of the two frictions' product.
    let far = |friction: N| n(9.0) / (n(2.0) * (n(0.6) * friction).sqrt() * n(9.81));
    let (stone, ice) = (slid(-1.0), slid(1.0));
    assert!(
        (stone - far(n(0.6))).abs() < n(0.05),
        "{stone:?} m on stone"
    );
    assert!(
        (ice - far(n(0.02))).abs() < n(0.1),
        "{ice:?} m on ice for {:?}",
        far(n(0.02))
    );
}

#[test]
fn a_ball_bounces_as_the_bouncier_of_the_two_says() {
    let rubber = Material {
        restitution: n(0.8),
        ..STONE
    };
    let rises = |side: f32, own: f32| {
        let ball = BodyShape::Sphere { radius: n(0.5) };
        let mut ball =
            Body::solid(ball, N::ONE, v(side, 2.5, 0.0), Turn::IDENTITY).expect("a ball");
        ball.restitution = n(own);
        let went = floors([STONE, rubber], ball, 150);
        let hit = went.iter().position(|state| state.linear.y > N::ZERO);
        let after = &went[hit.unwrap_or(went.len() - 1)..];
        after
            .iter()
            .map(|state| state.position.y - n(0.5))
            .fold(N::ZERO, N::max)
    };
    // From two metres: the square of the bounce is the share of the height.
    for (side, own, bounce) in [
        (-1.0, 0.0, 0.0),
        (1.0, 0.0, 0.8),
        (1.0, 0.3, 0.8),
        (-1.0, 0.5, 0.5),
    ] {
        let (high, want) = (rises(side, own), 2.0 * bounce * bounce);
        assert!(near(high, want, 0.08), "{high:?} m for {want} m");
    }
}
