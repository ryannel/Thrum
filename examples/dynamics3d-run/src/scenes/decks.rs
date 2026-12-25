//! What stands on decks that swing, turn and rise, above a floor of ice between walls of rubber.
use thrum_core::profile::Number as N;
use thrum_dynamics3d::{
    Body, BodyShape, FixedLevel, Material, PieceBuilder, Riding, Turn, Vector3,
};

use super::{Scene, World, cuboid, n, sine};
use crate::v;

/// A round body, a crate and a ball that rolls free on each of three decks, one more ball that a post
/// holds on the way of the first, and pucks on the ice.
pub(super) const DECKS: Scene = Scene {
    name: "decks",
    level: pond,
    materials: &[ICE, RUBBER, RUBBER],
    build,
    act,
    holds,
    saves: [2, 107, 301],
};

const ICE: Material = Material {
    friction: N::literal(0.02),
    restitution: N::ZERO,
};
const RUBBER: Material = Material {
    friction: N::literal(0.9),
    restitution: N::literal(0.8),
};
/// The first of the bodies that stand on the decks, which are the first three.
const LOOSE: usize = 3;

fn pond() -> FixedLevel {
    let mut builder = PieceBuilder::default();
    let mut slab = |at: Vector3, half: Vector3| {
        let edges = [
            Vector3::new(half.x, N::ZERO, N::ZERO),
            Vector3::new(N::ZERO, half.y, N::ZERO),
            Vector3::new(N::ZERO, N::ZERO, half.z),
        ];
        builder.solid_box(0, at, edges).expect("a slab")
    };
    let pieces = [
        slab(v(0.0, -4.5, 0.0), v(40.0, 0.5, 40.0)),
        slab(v(-8.0, -3.0, 0.0), v(0.5, 1.0, 40.0)),
        slab(v(8.0, -3.0, 0.0), v(0.5, 1.0, 40.0)),
    ];
    FixedLevel::assemble(&pieces)
}

fn build(world: &mut World) {
    let still = Turn::IDENTITY;
    let row = |at: usize| n([-14.0, 0.0, 14.0][at]);
    for at in 0..LOOSE {
        let place = Vector3::new(N::ZERO, n(-0.25), row(at));
        world.add(Body::kinematic(cuboid(8.0, 0.5, 8.0), place, still).expect("a deck"));
    }
    let ball = BodyShape::Sphere { radius: n(0.5) };
    let can = BodyShape::Capsule {
        half_height: n(0.4),
        radius: n(0.3),
    };
    for at in 0..LOOSE {
        for (shape, high, across) in [(&ball, 0.5, -1.0), (&can, 0.7, 0.0), (&ball, 0.5, 1.0)] {
            // Each in a lane of its own.
            let place = Vector3::new(n(across), n(high), row(at) + n(across * 1.5 + 1.0));
            let mut body = Body::solid(shape.clone(), N::ONE, place, still).expect("a body");
            if across > 0.0 {
                body.riding = Riding::Free;
            }
            world.add(body);
        }
        let place = Vector3::new(N::ZERO, n(0.4), row(at) - n(2.5));
        let crate_ = Body::solid(cuboid(0.8, 0.8, 0.8), N::ONE, place, still);
        world.add(crate_.expect("a crate"));
    }
    for at in 0..6_u8 {
        let place = v(f32::from(at) * 0.9 - 2.0, -3.7, f32::from(at) * 4.0 - 10.0);
        let mut puck = Body::solid(cuboid(0.6, 0.5, 0.6), N::ONE, place, still).expect("a puck");
        puck.linear = v(6.0 - f32::from(at), 0.0, 1.0);
        world.add(puck);
    }
    let post = cuboid(0.4, 1.0, 0.8);
    world.add(Body::fixed(post, v(3.0, 0.7, -17.4), still).expect("a post"));
    let ball = BodyShape::Sphere { radius: n(0.4) };
    world.add(Body::solid(ball, N::ONE, v(1.0, 0.4, -17.4), still).expect("a ball"));
}

/// One deck swings to the side, one goes round in eight seconds and one goes up and down.
fn act(tick: u32, world: &mut World) {
    let turns = N::from_i32(tick.cast_signed()) / n(480.0);
    world.body(0).linear.x = sine(turns) * n(1.5);
    world.body(1).angular.y = n(std::f32::consts::TAU / 8.0);
    world.body(2).linear.y = sine(turns) * n(1.0);
}

/// What rides is within a step of where it was put, what the post held goes no faster than its deck,
/// and nothing leaves the ice.
fn holds(world: &World) -> bool {
    let deck = &world.bodies[0].body;
    let ball = &world.bodies[LOOSE].body;
    let rides = (ball.position.x - deck.position.x + N::ONE).abs() < n(0.05);
    let held = world.bodies.last().expect("the held ball");
    let slow = held.body.linear.x.abs() < n(1.6);
    rides && slow && world.bodies.iter().all(|it| it.body.position.y > n(-4.0))
}
