//! What holds and carries the bodies of a 3D game, as lines and dots over one of its pictures: the
//! joints, how hard things press each other, and the wheels of cars. It is read from what the last
//! step left for the tools, the same as the `resource` tool lists.
use std::f32::consts::{PI, TAU};

use glam::{Mat3, Quat, Vec3};
use serde_json::{Value, json};
use thrum_core::{StableId, profile::Number, sim::PublicationPage};
use thrum_dynamics3d::{Frame, JointEntry, JointKind, Press, Vector3};
use thrum_nav_overlay::OverlayMark;

use super::super::wheels;
use crate::{
    Entity, Num, TestGame, Transform3d,
    frame::{camera3d::View, standing::Showing},
    physics::Resting,
    physics3d::{PhysicsContacts3d, joint_name},
};

/// The most joints that a picture's answer names.
const NAMED: usize = 32;
/// The most contacts that are drawn, the hardest pressed.
const PRESSED: usize = 512;

const WHITE: [f32; 3] = [0.92, 0.92, 0.92];
const YELLOW: [f32; 3] = [1.0, 0.72, 0.02];
const RED: [f32; 3] = [1.0, 0.03, 0.015];
const GREY: [f32; 3] = [0.3, 0.3, 0.32];
const BLUE: [f32; 3] = [0.08, 0.42, 1.0];
const GREEN: [f32; 3] = [0.1, 0.9, 0.2];
/// Half the width of what a line stands for: a hold, and a thing's outline.
const THICK: f32 = 2.6;
const THIN: f32 = 2.0;

fn float(number: Number) -> f32 {
    Num(number).float()
}

fn vector(vector: Vector3) -> Vec3 {
    Vec3::new(float(vector.x), float(vector.y), float(vector.z))
}

/// White with nothing on it, yellow half way and red with all that it can take.
fn strained(share: f32) -> [f32; 3] {
    let share = share.clamp(0.0, 1.0) * 2.0;
    let mix = |from: [f32; 3], to: [f32; 3], share: f32| {
        std::array::from_fn(|at| from[at] + (to[at] - from[at]) * share)
    };
    if share < 1.0 {
        mix(WHITE, YELLOW, share)
    } else {
        mix(YELLOW, RED, share - 1.0)
    }
}

/// Where a body stands in the world and which way it faces.
#[derive(Clone, Copy)]
struct Stands {
    at: Vec3,
    turn: Quat,
}

impl Stands {
    fn new(position: [f32; 3], rotation: crate::Rot3) -> Self {
        let axes = rotation.axes().map(crate::Vec3::f32);
        Self {
            at: position.into(),
            turn: Quat::from_mat3(&Mat3::from_cols_array_2d(&axes)).normalize(),
        }
    }

    fn point(self, own: Vec3) -> Vec3 {
        self.at + self.turn * own
    }
}

/// A body as the step left it and as the picture shows it, which is on its way there.
#[derive(Clone, Copy)]
struct Body {
    left: Stands,
    shown: Stands,
}

impl Body {
    /// Where the picture shows a place that was on the body as the step left it.
    fn carries(self, place: Vec3) -> Vec3 {
        let own = self.left.turn.conjugate() * (place - self.left.at);
        self.shown.point(own)
    }
}

/// One joint of a picture, for the answer that names it.
struct Named {
    at: Vec3,
    strain: f32,
    told: Value,
}

/// What one picture shows of the bodies' holds.
#[derive(Default)]
pub(super) struct Seen {
    pub(super) marks: Vec<OverlayMark>,
    joints: Vec<Named>,
}

impl Seen {
    pub(super) fn of(game: &TestGame, page: &PublicationPage, showing: Showing<'_>) -> Self {
        let mut seen = Self::default();
        let state = &game.authority.state;
        let Some(left) = state.resource::<PhysicsContacts3d>() else {
            return seen;
        };
        let body = |id: StableId| {
            let entity = Entity(id.0);
            let handle = game.runtime.handle(id)?;
            let shown = showing.shown::<Transform3d>(handle, entity)?;
            let left = showing.standing.stands::<Transform3d>(entity)?;
            (!shown.hidden && !state.tree.is_disabled(entity)).then(|| Body {
                left: Stands::new(left.position.f32(), left.rotation),
                shown: Stands::new(shown.pose.position, shown.pose.rotation),
            })
        };
        for entry in left.joints() {
            seen.joint(entry, body);
        }
        let mut presses: Vec<&Press> = left.presses().iter().collect();
        presses.sort_by(|a, b| float(b.load).total_cmp(&float(a.load)));
        for press in presses.into_iter().take(PRESSED) {
            if let Some(body) = body(press.a) {
                let (way, load) = (vector(press.normal), float(press.load));
                seen.press(body.carries(vector(press.point)), way, load);
            }
        }
        for entry in left.cars() {
            let entity = Entity(entry.id.0);
            let Some(body) = body(entry.id) else { continue };
            let Some(hubs) = wheels::hubs(game, page, showing, entity) else {
                continue;
            };
            for (wheel, hub) in entry.car.wheels().iter().zip(hubs) {
                seen.wheel(wheel, &hub, body);
            }
        }
        seen
    }

    fn line(&mut self, ends: [Vec3; 2], colour: [f32; 3], half_px: f32) {
        self.marks.push(OverlayMark::Line {
            ends: ends.map(|end| end.to_array()),
            colour: [colour[0], colour[1], colour[2], 1.0],
            half_px,
        });
    }

    fn dot(&mut self, at: Vec3, colour: [f32; 3], half_px: f32) {
        self.marks.push(OverlayMark::Dot {
            at: at.to_array(),
            colour: [colour[0], colour[1], colour[2], 1.0],
            half_px,
        });
    }

    /// An arc about a middle, from one angle to another, where `round` says where an angle is.
    fn arc(&mut self, [from, to]: [f32; 2], colour: [f32; 3], round: impl Fn(f32) -> Vec3) {
        const STEP: f32 = PI / 24.0;
        let steps = ((to - from).abs() / STEP).ceil().clamp(1.0, 96.0);
        let mut last = round(from);
        let mut step = 1.0;
        while step <= steps {
            let next = round(from + (to - from) * step / steps);
            self.line([last, next], colour, THIN);
            last = next;
            step += 1.0;
        }
    }

    fn joint(&mut self, entry: &JointEntry, body: impl Fn(StableId) -> Option<Body>) {
        let joint = &entry.joint;
        let Some(held) = body(joint.b) else { return };
        let to = match joint.a {
            Some(a) => match body(a) {
                Some(body) => Some(body.shown),
                None => return,
            },
            None => None,
        };
        let frame = |stands: Option<Stands>, frame: &Frame| {
            let axes = Vector3::AXES.map(|axis| vector(frame.turn.rotate(axis)));
            let at = vector(frame.at);
            stands.map_or((at, axes), |stands| {
                (stands.point(at), axes.map(|axis| stands.turn * axis))
            })
        };
        let [(end, axes), (at, own)] = [
            frame(to, &joint.frames[0]),
            frame(Some(held.shown), &joint.frames[1]),
        ];
        if joint.is_broken() {
            self.dot(at, GREY, 5.0);
            return;
        }
        let reading = joint.reading();
        let share = |load: Number, most: Option<Number>| {
            most.map_or(0.0, |most| float(load) / float(most).max(1.0e-3))
        };
        let strain =
            share(reading.load, joint.breaks_at).max(share(reading.torque, joint.breaks_at_torque));
        let gives = joint
            .motor
            .filter(|motor| motor.aim.is_some())
            .map(|motor| share(reading.drive.abs(), Some(motor.most)));
        let colour = strained(strain);
        let centre = held.shown.at;
        self.line([at, centre], colour, THICK);
        if let Some(to) = to {
            self.line([end, to.at], colour, THICK);
        }
        let stops = joint.stops.map(|stops| stops.map(float));
        let place = float(reading.place);
        let needle = gives.map_or(colour, strained);
        let size = ((centre - at).length() * 0.5).clamp(0.2, 1.2);
        match joint.kind {
            JointKind::Hinge => {
                let axis = axes[0];
                self.line([at - axis * size * 0.6, at + axis * size * 0.6], BLUE, THIN);
                // The arc stands about where the body is, as a door's is about the door.
                let out = (centre - at).reject_from(axis).try_normalize();
                let out = out.unwrap_or(own[1]);
                let round =
                    |angle: f32| at + Quat::from_axis_angle(axis, angle - place) * out * size;
                if let Some([low, high]) = stops {
                    self.arc([low, high], BLUE, round);
                    self.line([at, round(low)], BLUE, THIN);
                    self.line([at, round(high)], BLUE, THIN);
                }
                if gives.is_some() {
                    self.line(
                        [at, round(place) + (round(place) - at) * 0.15],
                        needle,
                        THICK + 0.6,
                    );
                }
            }
            JointKind::Slide => {
                let axis = axes[0];
                let [low, high] = stops.unwrap_or([place - size, place + size]);
                let along = |metres: f32| end + axis * metres;
                self.line([along(low), along(high)], BLUE, THIN);
                if stops.is_some() {
                    for stop in [low, high] {
                        let across = axes[1] * 0.12;
                        self.line([along(stop) - across, along(stop) + across], BLUE, THIN);
                    }
                }
                if gives.is_some() {
                    self.line([end, along(place)], needle, THICK + 0.6);
                }
            }
            JointKind::Ball => {
                if let Some(lean) = joint.lean.map(float) {
                    let rim = |angle: f32| {
                        let across = axes[1] * angle.cos() + axes[2] * angle.sin();
                        end + (axes[0] * lean.cos() + across * lean.sin()) * size
                    };
                    self.arc([0.0, TAU], BLUE, rim);
                }
            }
            JointKind::Tether { length } => {
                let taut = place > float(length) - 0.01;
                self.line([end, at], if taut { colour } else { GREY }, THICK);
                self.dot(end, colour, 5.0);
            }
            JointKind::Weld => {}
        }
        if !matches!(joint.kind, JointKind::Tether { .. } | JointKind::Slide)
            && end.distance(at) > 0.02
        {
            // Its two points should be one, and something pulls them apart.
            self.line([end, at], RED, THICK + 0.6);
        }
        self.dot(at, colour, 7.0);
        let id = |id: StableId| Resting::id(Entity(id.0));
        let mut told = json!({
            "joint": joint_name(entry.id.slot),
            "entity": id(entry.id.owner),
            "to": joint.a.map_or_else(|| "world".into(), id),
            "load": float(reading.load),
            "torque": float(reading.torque),
        });
        if joint.breaks_at.is_some() || joint.breaks_at_torque.is_some() {
            told["of_what_breaks_it"] = json!(strain);
        }
        if let Some(gives) = gives {
            told["motor_gives"] = json!(gives);
        }
        self.joints.push(Named {
            at,
            strain: strain.max(gives.unwrap_or(0.0)),
            told,
        });
    }

    /// An arrow that a push of ten times as many newtons makes twelve centimetres longer.
    fn push(&mut self, from: Vec3, way: Vec3, newtons: f32) {
        let length = 0.12 * (1.0 + (newtons / 10.0).max(1.0).log10());
        let tip = from + way * length;
        self.line([from, tip], GREEN, THIN);
        let (side, _) = way.any_orthonormal_pair();
        for side in [side, -side] {
            self.line([tip, tip - (way - side * 0.7) * length * 0.25], GREEN, THIN);
        }
    }

    /// One place where two things press each other: the push on the upper one.
    fn press(&mut self, at: Vec3, way: Vec3, load: f32) {
        self.push(at, if way.y > 1.0e-3 { way } else { -way }, load);
    }

    fn wheel(&mut self, wheel: &thrum_dynamics3d::Wheel, hub: &wheels::Hub, body: Body) {
        let axes = hub
            .pose
            .rotation
            .axes()
            .map(|axis| Vec3::from_array(axis.f32()));
        let middle = Vec3::from_array(hub.pose.position);
        let stands = wheel.on.is_some();
        // It holds best at a slip of one, and slides past it.
        let colour = if stands {
            strained(float(wheel.slip) * 0.5)
        } else {
            GREY
        };
        self.arc([0.0, TAU], colour, |angle| {
            middle + (axes[1] * angle.cos() + axes[2] * angle.sin()) * hub.radius
        });
        if stands {
            let way = body.shown.turn * (body.left.turn.conjugate() * vector(wheel.normal));
            self.push(body.carries(vector(wheel.point)), way, float(wheel.load));
        }
    }

    /// The joints in sight, the nearest to its limit first, each with the pixel it is at.
    pub(super) fn named(&self, view: View, extent: [u32; 2]) -> Value {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a picture is no wider than 2^24"
        )]
        let extent = extent.map(|axis| axis as f32);
        let mut near: Vec<(&Named, [f32; 2])> = self
            .joints
            .iter()
            .filter_map(|named| {
                let at = view.pixel(named.at.to_array(), extent)?;
                let inside = (0..2).all(|axis| (0.0..extent[axis]).contains(&at[axis]));
                inside.then_some((named, at))
            })
            .collect();
        near.sort_by(|a, b| b.0.strain.total_cmp(&a.0.strain));
        let listed = near.iter().take(NAMED).map(|(named, at)| {
            let mut told = named.told.clone();
            told["pixel"] = json!(at.map(f32::round));
            told
        });
        json!({"joints": self.joints.len(), "in_sight": listed.collect::<Vec<_>>()})
    }
}

#[cfg(test)]
mod tests;
