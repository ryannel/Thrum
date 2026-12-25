//! A camera that chases a car: it keeps its place in the car's own frame and eases only that
//! frame's turn, so that it falls no further behind at any speed.
//!
//! What a driver feels is in three small things on top. The frame turns part of the way from where
//! the car points to where it goes, so a slide shows the car's side. The car moves a little in the
//! picture as its speed changes, against the brakes and out of a bend. And the view widens with the
//! speed.
//!
//! It goes on by the time that the car has moved, not by the time between two pictures. So a pause
//! holds the picture as it is, and a tool that steps the world sees what the driver would.
use std::f32::consts::PI;

use glam::{EulerRot, Quat, Vec3 as Point};

use super::{
    BACK_OUT, CLEARANCE, Camera3d, DEFAULT_EXTENT, Followed, Room, View, finite, shortest,
};

/// How long the frame takes to turn most of the way, unless the rig's damping says.
pub(super) const TURNS: f32 = 0.16;
/// How long it takes to tip most of the way onto a hill.
const TIPS: f32 = 0.3;
/// The steepest hill that it tips onto, in radians.
const STEEPEST: f32 = 0.7;
/// The most of the way from where the car points to where it goes that the frame turns, and the
/// speeds between which it begins to, in metres a second.
const TOWARD: f32 = 0.6;
const MOVES: [f32; 2] = [4.0, 12.0];
/// How long the measured speed takes to settle, and how long the picture remembers the one before.
const MEASURES: f32 = 0.06;
const REMEMBERS: f32 = 0.35;
/// How far the car moves in the picture for a change of a metre a second, in seconds, and the most.
const SURGE: f32 = 0.16;
const FURTHEST: f32 = 0.8;
/// How many degrees wider the view is at a great speed, and the speed that gives most of them.
const WIDER: f32 = 14.0;
const FAST: f32 = 50.0;

/// What a chasing camera keeps from picture to picture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Chase {
    at: Point,
    /// The heading of the frame and how far it is tipped up, in radians.
    yaw: f32,
    tip: f32,
    /// The speed as it is measured, and as it was a moment ago.
    velocity: Point,
    before: Point,
    drawn_in: f32,
}

fn eased(from: f32, to: f32, time: f32, dt: f32) -> f32 {
    to + (from - to) * kept(time, dt)
}

/// How much of a gap is left after `dt`.
fn kept(time: f32, dt: f32) -> f32 {
    if time > 0.0 { (-dt / time).exp() } else { 0.0 }
}

/// The heading that the frame turns to: part of the way from where the car points to where it goes.
fn toward(points: f32, velocity: Point) -> f32 {
    let goes = Point::new(velocity.x, 0.0, velocity.z);
    let [slow, moving] = MOVES;
    let share = ((goes.length() - slow) / (moving - slow)).clamp(0.0, 1.0);
    if share == 0.0 {
        return points;
    }
    let slide = shortest((-goes.x).atan2(-goes.z) - points);
    // One that goes sideways or backward is looked at from behind.
    points + slide * slide.cos().max(0.0) * share * TOWARD
}

impl Chase {
    /// The state after the car has moved on. With none before, it lands where it would come to rest
    /// behind a car that keeps its velocity.
    pub(super) fn go_on(last: Option<Self>, followed: &Followed, turns: f32) -> Self {
        let at = Point::from_array(followed.pose.position);
        let forward = Point::from_array(followed.pose.rotation.forward().f32());
        let level = Point::new(forward.x, 0.0, forward.z);
        // One that stands on its nose keeps the heading it had.
        let points = (level.length() > 0.2).then(|| (-forward.x).atan2(-forward.z));
        let hill = forward.y.clamp(-1.0, 1.0).asin().clamp(-STEEPEST, STEEPEST);
        let (Some(last), Some(dt)) = (last, followed.moved) else {
            let velocity = Point::from_array(followed.velocity);
            return Self {
                at,
                yaw: shortest(toward(points.unwrap_or(0.0), velocity)),
                tip: hill,
                velocity,
                before: velocity,
                drawn_in: 0.0,
            };
        };
        if dt < 1e-6 {
            return Self { at, ..last };
        }
        let measured = (at - last.at) / dt;
        let velocity = measured + (last.velocity - measured) * kept(MEASURES, dt);
        let before = velocity + (last.before - velocity) * kept(REMEMBERS, dt);
        let turn = shortest(toward(points.unwrap_or(last.yaw), velocity) - last.yaw);
        Self {
            at,
            yaw: shortest(last.yaw + turn * (1.0 - kept(turns, dt))),
            tip: eased(last.tip, hill, TIPS, dt),
            velocity,
            before,
            drawn_in: last.drawn_in * kept(BACK_OUT, dt),
        }
    }

    /// The view from its place, nearer where something stands in the way.
    pub(super) fn view(
        &mut self,
        camera: &Camera3d,
        middle: Option<Point>,
        room: Room<'_>,
    ) -> View {
        let aside = finite(camera.yaw, 0.0).to_radians();
        let frame = Quat::from_euler(EulerRot::YXZ, self.yaw + aside, self.tip, 0.0);
        let looks = finite(camera.pitch, 0.0)
            .to_radians()
            .clamp(-PI / 2.1, PI / 2.1);
        let rotation = frame * Quat::from_rotation_x(looks);
        let surge = (self.velocity - self.before) * SURGE;
        let surge = surge.clamp_length_max(FURTHEST);
        let offset = Point::from_array(camera.offset.map(|axis| finite(axis, 0.0)));
        let back = Point::Z * finite(camera.distance, 0.0).max(0.0);
        let up = Point::Y * finite(camera.height, 0.0);
        let speed = self.velocity.length();
        let fov = finite(camera.fov, 50.0) + WIDER * (1.0 - (-speed / FAST).exp());
        let fov = fov.clamp(1.0, 170.0);
        let near = finite(camera.near, 0.1).clamp(0.001, 100.0);
        let [wide, high] = camera.viewport.unwrap_or(DEFAULT_EXTENT);
        let half = (fov.to_radians() * 0.5).tan();
        // No corner of the near plane is further from the eye than this.
        let corner = near * (1.0 + half * half * (1.0 + (wide / high).powi(2))).sqrt();
        let clearance = CLEARANCE.max(corner);

        // Nothing solid is in the middle of the body, so the way to the eye starts there.
        let from = self.at + middle.unwrap_or(Point::Y * clearance);
        let eye = self.at - surge + frame * (up + back) + rotation * offset;
        let way = eye - from;
        let blocked = way.length() * (1.0 - room.clear_way(from, eye, clearance));
        self.drawn_in = self.drawn_in.max(blocked).min(way.length());
        View {
            eye: (eye - way.normalize_or_zero() * self.drawn_in).to_array(),
            rotation,
            fov,
            near,
            bend: camera.bend,
        }
    }
}
