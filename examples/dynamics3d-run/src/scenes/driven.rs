//! A world of cars: sixteen of five kinds, driven with every input over land, kerbs and jumps.

use thrum_core::profile::Number as N;
use thrum_dynamics3d::{
    Axle, Car, CarEntry, FixedLevel, Heightfield, PieceBuilder, Turn, Vector3, Wish,
};

use super::{Scene, World, cuboid, n, sine, weighing};
use crate::v;

/// Eight pairs of cars that set off side by side at 200 km/h.
pub(super) const CARS: Scene = Scene {
    name: "cars",
    level: land,
    materials: &[],
    build,
    act,
    holds,
    saves: [2, 107, 301],
};

/// How far the land goes each way.
const LAND: f32 = 400.0;

/// Rolling land four metres between its points, with a kerb and a ramp across every lane.
fn land() -> FixedLevel {
    let wide = 201;
    let heights = (0..wide * wide)
        .map(|at| {
            let (x, z) = (N::from_i32(at % wide), N::from_i32(at / wide));
            n(0.25) * (sine(x * n(0.031)) + sine(z * n(0.043))) - n(0.25)
        })
        .collect();
    let corner = v(-LAND, 0.0, -LAND);
    let field = Heightfield::new(wide, wide, n(4.0), corner, heights).expect("land");
    let mut builder = PieceBuilder::default();
    let mut pieces = vec![builder.heightfield(0, field).expect("land")];
    for (ahead, high, deep) in [(40.0, 0.1, 0.4), (-60.0, 0.12, 0.3)] {
        let half = [
            v(LAND, 0.0, 0.0),
            v(0.0, high, 0.0),
            v(0.0, 0.0, deep / 2.0),
        ];
        let kerb = builder.solid_box(0, v(0.0, 0.1, ahead), half);
        pieces.push(kerb.expect("a kerb"));
    }
    // Six degrees, for ten metres.
    let (rise, run) = (n(0.104_528_46), n(0.994_521_9));
    let half = [
        v(LAND, 0.0, 0.0),
        Vector3::new(N::ZERO, run, rise) * n(0.5),
        Vector3::new(N::ZERO, rise, -run) * n(5.0),
    ];
    let ramp = builder.solid_box(0, v(0.0, 0.1, -10.0), half);
    pieces.push(ramp.expect("a ramp"));
    FixedLevel::assemble(&pieces)
}

fn build(world: &mut World) {
    for at in 0..16_u8 {
        let mut car = Car::new(n(1.5), n(2.6), n(0.34));
        match at % 5 {
            0 => {}
            1 => car.grip = n(0.8),
            2 => car.driven = Axle::Both,
            3 => car.keeps = n(0.7),
            _ => {
                car.driven = Axle::Front;
                car.steady = n(0.5);
                car.travel = n(0.5);
            }
        }
        car.settle();
        let mass = if at % 7 == 6 { 3000.0 } else { 1200.0 };
        // Two abreast, near enough to touch as they swerve.
        let lane = f32::from(at / 2) * 24.0 - 84.0 + f32::from(at % 2) * 2.6;
        let place = v(lane, 1.4, 100.0);
        world.add(weighing(mass, cuboid(1.7, 0.7, 4.0), place, Turn::IDENTITY));
        let body = world.bodies.last_mut().expect("the car's body");
        body.body.linear = v(0.0, 0.0, -56.0);
        car.roll(n(56.0));
        world.cars.push(CarEntry { id: body.id, car });
    }
}

fn act(tick: u32, world: &mut World) {
    for (at, entry) in (0..).zip(&mut world.cars) {
        let time = tick + at * 10;
        let handbrake = (100..124).contains(&time) || (400..450).contains(&time);
        let brakes = (260..300).contains(&time) || time > 560;
        let along = N::from_i32(i32::try_from(time).expect("a tick")) * n(0.004);
        let steer = sine(along + N::from_i32(i32::try_from(at).expect("a car")) * n(0.3));
        entry.car.wish = Wish {
            gas: if handbrake || brakes { N::ZERO } else { N::ONE },
            brake: if brakes { N::ONE } else { N::ZERO },
            steer: if handbrake { N::ONE } else { steer },
            handbrake,
        };
    }
}

/// None goes through the ground or flies off.
fn holds(world: &World) -> bool {
    world.bodies.iter().all(|car| {
        let at = car.body.position;
        at.y > n(-1.0) && at.y < n(12.0) && car.body.linear.length() < n(90.0)
    })
}
