//! What the screen draws beside the world: all of it `Draw3d`, and the two cameras.
#![expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]

use thrum::prelude::*;

use crate::{
    art::{
        effects::{BILLOW, BLAST, DUST, EXHAUST, FLASH, GRIT, SMOKE, SPARKS, STEAM},
        marks::HOLE,
    },
    rules::{Burst, Car, Crate, Rocket, Room, Shot, Track},
};

/// Where a bullet leaves the gun.
const MUZZLE: [f32; 3] = [0.0, 0.03, -0.38];

/// A shot: flash, smoke and light at the muzzle, a tracer, and a hole with dust and sparks.
pub(crate) fn shots(shots: Events<'_, Shot>, mut draw: Draw3d<'_>) {
    for shot in shots.read() {
        let muzzle = Spot3d::on(shot.gun, MUZZLE);
        draw.burst(FLASH, muzzle);
        draw.burst(SMOKE, muzzle);
        draw.light(
            Light3d::point(Color::rgb(1.0, 0.7, 0.4), 9).lumens(2_500),
            Spot3d::on(shot.gun, [0.0, 0.08, -0.6]),
        )
        .lasting(seconds(0.05));
        draw.tracer(muzzle, shot.to).speed(120.0).length(2.5);
        if let Some(wall) = shot.wall {
            draw.burst(DUST, shot.to).toward(wall);
            draw.burst(SPARKS, shot.to).toward(wall);
            draw.decal(HOLE, shot.to, wall).size(0.18).on(shot.hit);
        }
    }
}

/// Two scrapes along the floor, a little before the crate, that go to and fro with it.
pub(crate) fn scrapes(crates: Query<'_, Entity, With<Crate>>, mut draw: Draw3d<'_>) {
    for slid in &crates {
        for (key, side) in [(0, -0.5), (1, 0.5)] {
            draw.trail(Spot3d::on(slid, [side, -0.6, 1.6]))
                .key(key)
                .flat()
                .width(0.2)
                .lasting(seconds(5))
                .color(Color::rgba(0.75, 0.7, 0.6, 0.9));
        }
    }
}

/// A rocket's flame, light and trail, and what is left of it when it bursts.
pub(crate) fn rockets(
    rockets: Query<'_, (Entity, &Pose3d), With<Rocket>>,
    bursts: Events<'_, Burst>,
    mut draw: Draw3d<'_>,
) {
    for (rocket, pose) in &rockets {
        let tail = Spot3d::on(rocket, [0.0, 0.0, 0.5]);
        draw.trail(tail)
            .width(0.1)
            .lasting(seconds(0.9))
            .color(Color::rgb(1.0, 0.75, 0.5));
        draw.emit(EXHAUST, tail).toward(-pose.rotation.forward());
        draw.light(
            Light3d::point(Color::rgb(1.0, 0.6, 0.3), 8).lumens(3_000),
            tail,
        );
    }
    for burst in bursts.read() {
        let place = Spot3d::on(burst.rocket, [0.0; 3]);
        draw.burst(BLAST, place);
        draw.burst(BILLOW, place).drift([1.2, 0.0, 0.3]);
        draw.burst(SPARKS, place).rate(5.0).scale(3.0);
        draw.light(
            Light3d::point(Color::rgb(1.0, 0.65, 0.35), 30).lumens(400_000),
            place,
        )
        .lasting(seconds(0.12));
    }
}

/// Skid marks and grit under a car's rear wheels, and the chimney's steam in the same wind.
pub(crate) fn wheels(cars: Query<'_, Entity, With<Car>>, mut draw: Draw3d<'_>) {
    for car in &cars {
        for (key, side) in [(0, -0.72), (1, 0.72)] {
            let wheel = Spot3d::on(car, [side, -0.1, 1.3]);
            draw.trail(wheel)
                .key(key)
                .flat()
                .width(0.32)
                .lasting(seconds(6))
                .color(Color::rgb(0.05, 0.045, 0.04));
            draw.emit(GRIT, wheel).key(key).toward(Vec3::UP);
        }
    }
    draw.emit(STEAM, [-8.5, 3.85, -6.5]).drift([1.2, 0.0, 0.3]);
}

/// Turn from side to side beside the gun.
pub(crate) fn look_round(frame: Frame, place: Res<'_, Room>, mut camera: Screen<'_, Camera3d>) {
    let sway = if place.still {
        0.0
    } else {
        (frame.in_scene() * 0.7).sin()
    };
    let fov = camera.fov;
    *camera = Camera3d::looking_at(
        [1.4 + 0.5 * sway, 1.75, 4.6],
        [-0.5 + 1.6 * sway, 1.2, -1.0],
    )
    .fov(fov);
}

/// Walk slowly round the track.
pub(crate) fn walk_round(frame: Frame, place: Res<'_, Track>, mut camera: Screen<'_, Camera3d>) {
    let round = if place.still {
        0.0
    } else {
        frame.in_scene() * 0.06
    };
    let (s, c) = (round + 0.2).sin_cos();
    let fov = camera.fov;
    *camera = Camera3d::looking_at([14.5 * s, 4.4, 14.5 * c], [0.0, 1.8, -1.0]).fov(fov);
}
