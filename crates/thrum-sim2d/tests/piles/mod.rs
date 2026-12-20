//! WP12.1: stacks stand and piles sleep, capsules and polygons collide, and a fast body
//! does not pass through a wall. Each test names its numbered claim.
//!
//! Each world is a [`Plan`]: its bodies and what a rule does to them at given ticks. The
//! same plans run tick by tick in a [`Scene`] and, for claim (8), through a registered
//! world with rewinds.
mod fast;
mod rewind;
mod shapes;
mod sleep;
mod stacks;

use crate::bodies::{Scene, circle, entry, floor, n, square, v};
use thrum_core::{
    StableId,
    profile::{Number as N, Vector},
};
use thrum_sim2d::bodies::{Body, BodyEntry, BodyShape, ContactEventKind};

/// What a rule does to the bodies before a tick's step.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Action {
    /// An impulse through a body's centre.
    Impulse(u128, Vector),
    /// A body is removed.
    Remove(u128),
    /// A body is added.
    Add(u128, Body),
}

/// A world: its bodies at the start, what a rule does at which tick, and how long it runs.
#[derive(Clone, Debug)]
pub(crate) struct Plan {
    pub(crate) bodies: Vec<BodyEntry>,
    pub(crate) actions: Vec<(u64, Action)>,
    pub(crate) ticks: u64,
}

impl Plan {
    fn new(bodies: Vec<BodyEntry>, ticks: u64) -> Self {
        Self {
            bodies,
            actions: Vec::new(),
            ticks,
        }
    }
    /// The actions at a tick, in the order they were planned.
    pub(crate) fn at(&self, tick: u64) -> impl Iterator<Item = Action> + '_ {
        self.actions
            .iter()
            .filter(move |(when, _)| *when == tick)
            .map(|(_, action)| *action)
    }
}

/// A scene stepped by the plan, one tick at a time.
pub(crate) struct Run {
    pub(crate) plan: Plan,
    pub(crate) scene: Scene,
    pub(crate) tick: u64,
}

impl Run {
    pub(crate) fn new(plan: Plan) -> Self {
        let scene = Scene::new(plan.bodies.clone());
        Self {
            plan,
            scene,
            tick: 0,
        }
    }
    pub(crate) fn tick(&mut self) {
        self.tick += 1;
        let actions: Vec<_> = self.plan.at(self.tick).collect();
        for action in actions {
            apply(&mut self.scene.bodies, action);
        }
        self.scene.tick();
    }
    pub(crate) fn body(&self, id: u128) -> &Body {
        self.scene.body(id)
    }
    pub(crate) fn ids(&self) -> impl Iterator<Item = u128> + '_ {
        self.scene.bodies.iter().map(|entry| entry.id.0)
    }
}

/// Apply a rule's action to a list of bodies.
pub(crate) fn apply(bodies: &mut Vec<BodyEntry>, action: Action) {
    match action {
        Action::Impulse(id, impulse) => bodies
            .iter_mut()
            .find(|entry| entry.id == StableId(id))
            .expect("body present")
            .body
            .apply_impulse(impulse),
        Action::Remove(id) => bodies.retain(|entry| entry.id != StableId(id)),
        Action::Add(id, body) => bodies.push(entry(id, body)),
    }
}

pub(crate) fn i(value: i32) -> N {
    N::from_i32(value)
}
pub(crate) fn at(x: N, y: N) -> Vector {
    Vector { x, y }
}
fn unit_box(x: N, y: N) -> Body {
    Body::dynamic(square(0.5, 0.5), N::ONE).at(at(x, y))
}

/// (1) Ten unit boxes, each set on the one below.
pub(crate) fn stack() -> Plan {
    let mut bodies = vec![floor()];
    for level in 0..10 {
        bodies.push(entry(
            10 + u128::try_from(level).expect("level"),
            unit_box(N::ZERO, n(0.5) + i(level)),
        ));
    }
    Plan::new(bodies, 600)
}

/// (1) A pyramid ten boxes wide, each row set on the one below.
pub(crate) fn pyramid() -> Plan {
    let mut bodies = vec![floor()];
    let mut id = 10;
    for row in 0..10 {
        let width = 10 - row;
        for column in 0..width {
            let x = i(column) - i(width - 1) * n(0.5);
            bodies.push(entry(id, unit_box(x, n(0.5) + i(row))));
            id += 1;
        }
    }
    Plan::new(bodies, 600)
}

/// A walled box whose floor's top is at y = 0, `half_width` either side of the middle.
fn walled_box(half_width: i32) -> Vec<BodyEntry> {
    let side = i(half_width) + n(0.5);
    vec![
        floor(),
        entry(2, Body::fixed(square(0.5, 60.0)).at(at(-side, i(60)))),
        entry(3, Body::fixed(square(0.5, 60.0)).at(at(side, i(60)))),
    ]
}

/// The first identity of the poured circles.
pub(crate) const FIRST_POURED: u128 = 100;

/// (2) `count` circles of three sizes poured in rows into a walled box, a row every
/// fifteen ticks, from a height of forty units.
pub(crate) fn pour(count: i32, half_width: i32) -> Plan {
    let per_row = half_width * 2 - 1;
    let mut plan = Plan::new(walled_box(half_width), 0);
    for index in 0..count {
        let row = index / per_row;
        let column = index % per_row;
        let radius = [0.22, 0.25, 0.28][usize::try_from(index % 3).expect("size")];
        let x = i(column) - i(per_row - 1) * n(0.5) + i(row % 2) * n(0.1);
        let body = Body::dynamic(circle(radius), N::ONE)
            .at(at(x, i(40)))
            .moving(v(0.0, -10.0));
        plan.actions.push((
            1 + u64::try_from(row).expect("row") * 15,
            Action::Add(FIRST_POURED + u128::try_from(index).expect("index"), body),
        ));
    }
    plan.ticks = plan.actions.last().expect("a circle").0 + 1_200;
    plan
}

/// A little pyramid of six boxes, three wide, on the floor at `x`, from identity `first`.
fn small_pyramid(bodies: &mut Vec<BodyEntry>, x: i32, first: u128) {
    let mut id = first;
    for row in 0..3 {
        let width = 3 - row;
        for column in 0..width {
            let place = i(x) + i(column) - i(width - 1) * n(0.5);
            bodies.push(entry(id, unit_box(place, n(0.5) + i(row))));
            id += 1;
        }
    }
}

/// The ball dropped on the left pile in [`two_piles`].
pub(crate) const BALL: u128 = 50;

/// (3) Two piles of six boxes on one floor, eight units apart, and a ball dropped on the
/// left one once both sleep.
pub(crate) fn two_piles() -> Plan {
    let mut bodies = vec![floor()];
    small_pyramid(&mut bodies, -6, 10);
    small_pyramid(&mut bodies, 6, 20);
    let mut plan = Plan::new(bodies, 420);
    let ball = Body::dynamic(circle(0.4), N::ONE).at(v(-6.0, 5.0));
    plan.actions.push((180, Action::Add(BALL, ball)));
    plan
}

/// (4) Two stacks of four boxes. Once they sleep, a rule strikes the top box of the left
/// one, and removes the bottom box of the right one.
pub(crate) fn struck_and_removed() -> Plan {
    let mut bodies = vec![floor()];
    for level in 0..4 {
        let y = n(0.5) + i(level);
        let id = u128::try_from(level).expect("level");
        bodies.push(entry(10 + id, unit_box(i(-4), y)));
        bodies.push(entry(20 + id, unit_box(i(4), y)));
    }
    let mut plan = Plan::new(bodies, 360);
    plan.actions.push((150, Action::Impulse(13, v(3.0, 0.0))));
    plan.actions.push((150, Action::Remove(20)));
    plan
}

/// The four shapes, as (name, shape, distance from the centre to the bottom when flat).
pub(crate) fn movers() -> [(&'static str, BodyShape, N); 4] {
    [
        ("circle", circle(0.5), n(0.5)),
        ("box", square(0.5, 0.5), n(0.5)),
        (
            "capsule",
            BodyShape::Capsule {
                half_length: n(0.5),
                radius: n(0.25),
            },
            n(0.25),
        ),
        ("polygon", octagon(0.5), n(0.5) * n(COS)),
    ]
}

const COS: f32 = 0.923_879_5;
const SIN: f32 = 0.382_683_43;

/// A regular octagon of eight points about the centre, with a flat bottom and top.
pub(crate) fn octagon(radius: f32) -> BodyShape {
    let (c, s) = (n(COS) * n(radius), n(SIN) * n(radius));
    BodyShape::polygon(&[
        at(s, -c),
        at(c, -s),
        at(c, s),
        at(s, c),
        at(-s, c),
        at(-c, s),
        at(-c, -s),
        at(-s, -c),
    ])
    .expect("a convex octagon")
}

/// Static floors of the four shapes, each with its top at (`x`, 0).
pub(crate) fn floors(x: N) -> [(&'static str, Body); 4] {
    [
        ("circle", Body::fixed(circle(20.0)).at(at(x, i(-20)))),
        ("box", Body::fixed(square(20.0, 0.5)).at(at(x, n(-0.5)))),
        (
            "capsule",
            Body::fixed(BodyShape::Capsule {
                half_length: n(20.0),
                radius: n(0.5),
            })
            .at(at(x, n(-0.5))),
        ),
        (
            "polygon",
            Body::fixed(octagon(10.0)).at(at(x, -(i(10) * n(COS)))),
        ),
    ]
}

/// (5) One shape on one floor: the mover set `drop` above the floor's top, with a bounce,
/// a friction and a sideways speed. The floor is identity 1 and the mover 2.
pub(crate) fn pair(floor: Body, shape: BodyShape, bottom: N, drop: N, mover: Material) -> Plan {
    let body = Body::dynamic(shape, N::ONE)
        .at(at(floor.position.x, bottom + drop))
        .bounce(mover.bounce)
        .with_friction(mover.friction)
        .moving(at(mover.sideways, N::ZERO));
    Plan::new(vec![entry(1, floor), entry(2, body)], 240)
}

/// A mover's bounce, friction and sideways speed.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Material {
    pub(crate) bounce: N,
    pub(crate) friction: N,
    pub(crate) sideways: N,
}

/// (5) Every shape on every floor in one world, each pair sixty units from the next.
pub(crate) fn shapes(drop: N, mover: Material) -> Plan {
    let mut bodies = Vec::new();
    let mut id = 1;
    let mut x = 0;
    for (_, floor) in floors(N::ZERO) {
        for (_, shape, bottom) in movers() {
            let mut floor = floor;
            floor.position.x = i(x);
            let plan = pair(floor, shape, bottom, drop, mover);
            for planned in plan.bodies {
                bodies.push(entry(id, planned.body));
                id += 1;
            }
            x += 60;
        }
    }
    Plan::new(bodies, 240)
}

/// (6) A ball, a box and a capsule at 500 units a second toward static walls 0.1 thick.
/// `offset` moves where each starts, so the wall falls at another point of the tick.
pub(crate) fn fast(offset: N) -> Plan {
    let mut bodies = Vec::new();
    let projectiles = [
        circle(0.1),
        square(0.1, 0.1),
        BodyShape::Capsule {
            half_length: n(0.15),
            radius: n(0.1),
        },
    ];
    for (lane, shape) in (0..).zip(projectiles) {
        let y = i(10 * lane);
        let wall = 1 + 2 * u128::try_from(lane).expect("three");
        bodies.push(entry(
            wall,
            Body::fixed(square(0.05, 2.0)).at(at(N::ZERO, y)),
        ));
        bodies.push(entry(
            wall + 1,
            weightless(
                Body::dynamic(shape, N::ONE)
                    .at(at(i(-5) - offset, y))
                    .moving(v(500.0, 0.0)),
            ),
        ));
    }
    Plan::new(bodies, 60)
}

fn weightless(mut body: Body) -> Body {
    body.gravity_scale = N::ZERO;
    body
}

/// The largest distance any of `ids` has moved from where `plan` set it.
pub(crate) fn largest_shift(run: &Run, ids: impl Iterator<Item = u128>) -> N {
    let mut largest = N::ZERO;
    for id in ids {
        let start = run
            .plan
            .bodies
            .iter()
            .find(|entry| entry.id == StableId(id))
            .expect("planned body")
            .body
            .position;
        let now = run.body(id).position;
        let dx = now.x - start.x;
        let dy = now.y - start.y;
        largest = largest.max((dx * dx + dy * dy).sqrt());
    }
    largest
}

/// Whether a tick's events include a pair beginning to touch with `id` in it.
pub(crate) fn began(run: &Run, id: u128) -> bool {
    run.scene
        .events
        .iter()
        .any(|event| event.kind == ContactEventKind::Begin && (event.a.0 == id || event.b.0 == id))
}
