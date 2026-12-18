use crate::art;
use thrum::prelude::*;

#[derive(Content)]
pub(crate) struct Channel {
    drag: i32,
    steering_speed: i32,
    walls: Tilemap,
    lights: i32,
}
ids! { pub const INLET: Id<Channel> = "inlet"; }

#[derive(Actions)]
pub(crate) struct Pilot {
    #[bind(Key::Space)]
    cast_off: Button,
    #[bind(Keys::A_D, Keys::LEFT_RIGHT)]
    wheel: Axis,
}

#[derive(Resource, Default)]
pub(crate) struct Helm {
    pub(crate) phase: i32,
    pub(crate) drift: i32,
    distance: i32,
    checked: i32,
    pub(crate) offset: i32,
}

pub(crate) fn launch() -> impl Spawn {
    (Transform2d::at(num(-6.3), -7), Sprite::new(art::ship::SHIP))
}

pub(crate) fn harbour(
    mut objects: Entities<'_>,
    chart: Content<'_, Channel>,
    mut level: LevelMut2d<'_>,
) {
    level.load(&chart.get(INLET).walls);
    let quay = Color::rgb(0.07, 0.18, 0.27);
    let steel = Color::rgb(0.13, 0.32, 0.40);
    let lane = Color::rgb(0.05, 0.19, 0.26);
    for side in [-1, 1] {
        let signal = if side < 0 {
            Color::rgb(1.0, 0.28, 0.12)
        } else {
            Color::rgb(0.21, 0.94, 0.62)
        };
        objects.spawn((
            Transform2d::at(num(5.75) * side, num(5.0)),
            Shape2d::rect(8, 5).color(quay),
        ));
        objects.spawn((
            Transform2d::at(num(1.85) * side, num(5.0)),
            Shape2d::rect(0.20, 5).color(steel),
        ));
        objects.spawn((
            Transform2d::at(num(5.75) * side, num(2.6)),
            Shape2d::rect(8, 0.20).color(steel),
        ));
        for i in 0..5 {
            objects.spawn((
                Transform2d::at(num(2.6) * side, 3 + i),
                Shape2d::rect(1, 0.12).color(steel),
            ));
        }
        for i in 0..chart.get(INLET).lights {
            objects.spawn((
                Transform2d::at(num(1.95) * side, num(2.95) + Num::from(i) * num(0.75)),
                Shape2d::circle(0.17).color(signal),
            ));
        }
        for berth in 0..3 {
            let x = Num::from(4 + 2 * berth) * side;
            objects.spawn((
                Transform2d::at(x, num(5.3)),
                Shape2d::rect(1.70, 3.8).color(Color::rgb(0.045, 0.12, 0.19)),
            ));
            for line in 0..5 {
                objects.spawn((
                    Transform2d::at(x, num(4.0) + Num::from(line) * num(0.64)),
                    Shape2d::rect(1.3, 0.08).color(quay),
                ));
            }
            objects.spawn((
                Transform2d::at(x, num(2.93)),
                Shape2d::rect(0.35, 0.11).color(Color::rgb(0.98, 0.65, 0.2)),
            ));
        }
        for i in 0..6 {
            objects.spawn((
                Transform2d::at(num(1.75) * side, num(1.4) - Num::from(i) * num(1.5)),
                Shape2d::rect(0.08, 0.55).color(lane),
            ));
        }
        for i in 0..15 {
            let x = Num::from(4 + i * 7 % 11) * side;
            let y = Num::from(-6 + i * 11 % 8);
            objects.spawn((
                Transform2d::at(x, y),
                Shape2d::rect(0.50, 0.055).color(lane),
            ));
        }
    }
    objects.spawn((
        Transform2d::at(0, num(5.25)),
        Shape2d::rect(3.50, 0.16).color(Color::rgb(0.97, 0.75, 0.23)),
    ));
    objects.spawn((
        Transform2d::at(0, num(5.75)),
        Shape2d::triangle(0.55).color(Color::rgb(0.97, 0.75, 0.23)),
    ));
}

fn thrust(velocity: i32, axis: i32, steering_speed: i32) -> i32 {
    // Cancel existing drift without accelerating in the other direction on this tick.
    axis * if velocity * axis < 0 {
        velocity.abs().min(10)
    } else {
        // A held wheel adds speed gradually. It cannot erase an incoming current.
        let spare = steering_speed.clamp(0, 40) - velocity.abs();
        spare.clamp(0, 4)
    }
}

pub(crate) fn pilot(
    at: &mut Transform2d,
    pilot: &Pilot,
    chart: Content<'_, Channel>,
    mut helm: ResMut<'_, Helm>,
) {
    if pilot.cast_off.pressed {
        *helm = Helm {
            phase: 1,
            drift: 30,
            ..Helm::default()
        };
        at.teleport(vec2(num(-6.3), -7));
    }
    if helm.phase != 1 {
        return;
    }
    helm.distance += 1;
    // The automatic entry gives the pilot one second to reach the approach.
    if helm.distance > 20 {
        let axis = pilot.wheel.round().to_i32();
        let v = helm.drift;
        let channel = chart.get(INLET);
        helm.drift = if axis == 0 {
            v.signum() * (v.abs() - channel.drag).max(0)
        } else {
            (v + thrust(v, axis, channel.steering_speed)).clamp(-40, 40)
        };
        if helm.drift <= 0 && helm.checked == 0 {
            helm.checked = helm.distance - 20;
        }
    }
    at.position.x += Num::from(helm.drift) / 100;
    at.position.y += num(0.25);
    helm.offset = (at.position.x * 100).round().to_i32();
    // Cross the gate after 16 steering ticks and secure the ship after 24.
    if helm.distance >= 36 && helm.offset.abs() > 75 {
        helm.phase = 3;
    } else if helm.distance == 44 {
        helm.phase = if helm.drift.abs() <= 3 { 2 } else { 3 };
    }
}
