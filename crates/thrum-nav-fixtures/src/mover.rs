//! A mover with the nav agent's settings, carried corner to corner by SIM-3D's kinematic move.

use thrum_core::profile::Number;
use thrum_nav::{NavAgent, NavPath};
use thrum_sim3d::{FixedLevel, MoveScene, Shape, Vector3, move_shape};

use crate::levels::{n, ratio, v};

/// Where a carried mover ended and whether it reached every corner.
#[derive(Debug)]
pub struct Carried {
    /// Whether it reached every corner.
    pub arrived: bool,
    /// Where its foot ended.
    pub end: Vector3,
    /// Ticks walked.
    pub ticks: usize,
}

fn body(agent: &NavAgent, foot: Vector3) -> Shape {
    let lift = agent.radius + ratio(1, 64);
    Shape::Capsule {
        ends: [
            foot + v(Number::ZERO, lift, Number::ZERO),
            foot + v(Number::ZERO, agent.height - agent.radius, Number::ZERO),
        ],
        radius: agent.radius,
    }
}

/// Walk at four units a second, thirty ticks a second, to each corner in
/// turn. A corner is reached within a quarter radius across the ground and a
/// step up or down; the last within a tenth of the radius.
///
/// # Panics
/// Panics if a fixture piece or move is refused, which a valid fixture never is.
pub fn carry(level: &FixedLevel, agent: &NavAgent, path: &NavPath) -> Carried {
    let settings = agent.move_settings();
    let scene = MoveScene {
        fixed: Some((level, agent.layers)),
        indexes: &[],
    };
    let stride = n(4) / n(30);
    // Polygons carry no detail heights: start a step up and let the move's
    // ground snap set the foot down.
    let start = path.corners[0] + v(Number::ZERO, agent.step_height, Number::ZERO);
    let mut shape = body(agent, start);
    let mut foot = start;
    let mut ticks = 0;
    let lift = agent.radius + ratio(1, 64);
    for (index, &corner) in path.corners.iter().enumerate().skip(1) {
        let last = index + 1 == path.corners.len();
        let reach = if last {
            agent.radius / n(10)
        } else {
            agent.radius / n(4)
        };
        loop {
            let offset = v(corner.x - foot.x, Number::ZERO, corner.z - foot.z);
            let distance = offset.length();
            if distance <= reach {
                break;
            }
            if ticks > 3_000 {
                return Carried {
                    arrived: false,
                    end: foot,
                    ticks,
                };
            }
            ticks += 1;
            let motion = offset * (stride.min(distance) / distance);
            let velocity = offset * (n(4) / distance);
            let moved = move_shape(shape, motion, velocity, scene, settings).expect("a valid move");
            let delta = moved.end - shape_anchor(shape);
            shape = translate(shape, delta);
            foot = shape_anchor(shape) - v(Number::ZERO, lift, Number::ZERO);
        }
        if (foot.y - corner.y).abs() > agent.step_height {
            return Carried {
                arrived: false,
                end: foot,
                ticks,
            };
        }
    }
    Carried {
        arrived: true,
        end: foot,
        ticks,
    }
}

fn shape_anchor(shape: Shape) -> Vector3 {
    match shape {
        Shape::Capsule { ends, .. } => ends[0],
        _ => unreachable!("the mover is a capsule"),
    }
}

fn translate(shape: Shape, delta: Vector3) -> Shape {
    shape.translated(delta)
}

/// One tick of a walker carried by SIM-3D's kinematic move: up to `stride`
/// across the ground towards `target`, colliding with the layers given,
/// then down to the ground if the move left it off. Returns the new foot.
///
/// # Panics
/// Panics if the move is refused, which a valid fixture never is.
pub fn step_toward(
    level: &FixedLevel,
    agent: &NavAgent,
    layers: u64,
    foot: Vector3,
    target: Vector3,
    stride: Number,
) -> Vector3 {
    let offset = v(target.x - foot.x, Number::ZERO, target.z - foot.z);
    let distance = offset.length();
    if distance <= Number::ZERO {
        return foot;
    }
    let motion = offset * (stride.min(distance) / distance);
    let lift = agent.radius + ratio(1, 64);
    let shape = body(agent, foot);
    let scene = MoveScene {
        fixed: Some((level, layers)),
        indexes: &[],
    };
    let settings = agent.move_settings();
    let moved = move_shape(shape, motion, motion, scene, settings).expect("a valid move");
    let mut end = moved.end;
    if moved.resting.floor.is_none() {
        let fall = v(Number::ZERO, -stride, Number::ZERO);
        end = move_shape(
            shape.translated(end - shape_anchor(shape)),
            fall,
            fall,
            scene,
            settings,
        )
        .expect("a valid fall")
        .end;
    }
    end - v(Number::ZERO, lift, Number::ZERO)
}
