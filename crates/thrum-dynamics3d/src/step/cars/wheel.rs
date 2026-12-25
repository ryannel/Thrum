//! One wheel: how far its disc drops before it stands on something, and what its spring and its
//! tyre push there.
//!
//! What is near is gathered once a tick, along the car's way. Where the disc stands on it is found
//! again in every sub-step, or a wheel at speed would stand on where a kerb was.
use std::ops::Range;

use thrum_core::profile::Number as N;
use thrum_sim3d::{Shape, SweepGap, Vector3, sweep};

use crate::{
    ContactPartner, Wheel,
    step::solver::{Motion, Rates, Row, Soft},
};

/// Swings a second of a wheel's spring under its share of the car, and how soon they end.
const SPRING: (N, N) = (N::literal(2.0), N::literal(0.6));
/// The same at the end of its travel.
const STOP: (N, N) = (N::literal(12.0), N::ONE);
/// Fastest that the end of its travel pushes a wheel back out, in metres a second.
const PUSH_OUT: N = N::literal(6.0);
/// The most that a spring pushes, as a share of what it carries at rest. A kerb at speed would
/// otherwise throw the car.
const HARDEST: N = N::literal(8.0);
/// The slide at which a tyre grips best, as a share of its speed: to the side and ahead.
const PEAK: (N, N) = (N::literal(0.14), N::literal(0.12));
/// How far from rolling the engine or the brake may turn the wheel of a car that helps its driver,
/// as a share of the slide at which the tyre grips best, and as a share of its slide to the side.
/// More would make no more push, and a wheel that spins or locks holds nothing to the side.
const HELPED: (N, N) = (N::literal(1.05), N::literal(0.7));
/// How hard a tyre may be pressed before it holds no better, as a share of what it carries at rest.
/// A landing presses it ten times as hard, and one with the wheel over would snap the car round.
const PRESSED: N = N::literal(2.5);
/// The least upright that ground can be and carry a wheel, against its suspension.
const STEEP: N = N::literal(0.25);
/// How far out from under its hub a wheel stands on an edge, as a share of its radius.
const REACH: N = N::literal(0.9);

const HALF: N = N::literal(0.5);

/// Something a wheel may stand on.
#[derive(Clone, Copy)]
pub(super) struct Ground {
    pub(super) shape: Shape,
    pub(super) on: ContactPartner,
    /// Its body's rank, or past the last for a level piece, and its centre as the tick starts.
    pub(super) rank: usize,
    pub(super) centre: Vector3,
    /// The share of its grip that a tyre has there.
    pub(super) slick: N,
}

/// Where a wheel's disc first stands as it is let down.
#[derive(Clone, Copy)]
struct Stand {
    drop: N,
    normal: Vector3,
    /// Whether it stands on an edge or a corner, and the normal is that of its own rim.
    edge: bool,
    /// Which of the grounds near it.
    ground: usize,
}

/// A wheel's own axes and the top of its travel.
#[derive(Clone, Copy)]
pub(super) struct Axes {
    pub(super) mount: Vector3,
    pub(super) along: Vector3,
    pub(super) up: Vector3,
    pub(super) across: Vector3,
}

/// How a wheel sits on its car.
#[derive(Clone, Copy)]
pub(super) struct Fitted {
    /// The top of its travel from the car's centre of mass, in the car's axes.
    pub(super) mount: Vector3,
    /// Sine and cosine of how far it is turned to the right.
    pub(super) turned: (N, N),
    pub(super) radius: N,
    pub(super) width: N,
    pub(super) travel: N,
}

/// What the car asks of a wheel in this tick.
#[derive(Clone, Copy)]
pub(super) struct Asked {
    pub(super) fitted: Fitted,
    /// What it carries at rest, in newtons.
    pub(super) carries: N,
    /// How much it resists spinning.
    pub(super) inertia: N,
    pub(super) grip: N,
    pub(super) keeps: N,
    /// What the engine turns it with and the most the brake holds it with, in newton metres.
    pub(super) drive: N,
    pub(super) brake: N,
    /// How far over the road the tyre pushes the car, in metres.
    pub(super) lift: N,
    /// How much the car helps its driver, from 0 to 1.
    pub(super) steady: N,
}

impl Asked {
    /// The least and the most that the engine or the brake may have the wheel turn, in radians a
    /// second, or none if nothing helps. The tyre slides this much to the side already, goes this
    /// fast ahead, and grips best at this many metres a second from rolling.
    fn helped(&self, side: N, along: N, best: N) -> Option<(N, N)> {
        if self.steady <= N::ZERO {
            return None;
        }
        let most = HELPED.0.max(HELPED.1 * side.abs()) * best / self.steady;
        let radius = self.fitted.radius;
        Some(((along - most) / radius, (along + most) / radius))
    }
}

impl Fitted {
    pub(super) fn axes(&self, centre: Vector3, motion: &Motion) -> Axes {
        let [right, up, back] = Vector3::AXES.map(|axis| motion.turn.rotate(axis));
        let (sine, cosine) = self.turned;
        let along = right * sine - back * cosine;
        Axes {
            mount: centre + motion.moved + motion.turn.rotate(self.mount),
            along,
            up,
            across: along.cross(up),
        }
    }

    /// The box about all that the wheel may stand on as it goes this far.
    pub(super) fn bounds(&self, axes: &Axes, goes: Vector3, widen: N) -> (Vector3, Vector3) {
        let tall = (self.travel + self.radius) * HALF;
        let middle = axes.mount - axes.up * tall;
        let half = |pick: fn(Vector3) -> N| {
            pick(axes.along).abs() * self.radius
                + pick(axes.up).abs() * tall
                + pick(axes.across).abs() * self.width * HALF
                + widen
        };
        let half = Vector3::new(half(|v| v.x), half(|v| v.y), half(|v| v.z));
        let after = middle + goes;
        let least = |a: Vector3, b: Vector3| Vector3::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z));
        let most = |a: Vector3, b: Vector3| Vector3::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z));
        (least(middle, after) - half, most(middle, after) + half)
    }
}

/// A corner of something near, from the top of the wheel's travel in the wheel's axes: along, up
/// and across.
type Corner = [N; 3];

/// Cut a flat polygon down to the width of the tread.
fn clip(corners: &[Corner], half: N) -> ([Corner; 8], usize) {
    let mut kept = [[N::ZERO; 3]; 8];
    let mut count = corners.len();
    kept[..count].copy_from_slice(corners);
    for sign in [N::ONE, -N::ONE] {
        let from = kept;
        let had = std::mem::take(&mut count);
        let inside = |corner: &Corner| half - sign * corner[2];
        for at in 0..had {
            let (a, b) = (&from[at], &from[(at + 1) % had]);
            let (in_a, in_b) = (inside(a), inside(b));
            if in_a >= N::ZERO {
                kept[count] = *a;
                count += 1;
            }
            if in_a > N::ZERO && in_b < N::ZERO || in_a < N::ZERO && in_b > N::ZERO {
                let share = in_a / (in_a - in_b);
                kept[count] = [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * share);
                count += 1;
            }
        }
    }
    (kept, count)
}

/// How far a disc of this radius is let down before it touches a flat polygon, worked out exactly:
/// the drop, how far along from under the hub it touches, and whether that is on the polygon's
/// face and not on one of its corners.
fn disc_on(corners: &[Corner], radius: N, half: N) -> Option<(N, N, bool)> {
    let (corners, count) = clip(corners, half);
    let reach = radius * REACH;
    let level = N::literal(1.0e-6);
    let mut best: Option<(N, N, bool)> = None;
    for at in 0..count {
        let (mut a, mut b) = (corners[at], corners[(at + 1) % count]);
        if a[0] > b[0] {
            std::mem::swap(&mut a, &mut b);
        }
        let (first, last) = (a[0].max(-reach), b[0].min(reach));
        if first > last {
            continue;
        }
        let run = b[0] - a[0];
        let slope = if run > level {
            (b[1] - a[1]) / run
        } else {
            N::ZERO
        };
        // The disc lies on the edge where its rim has the edge's slope, or else on its nearer end.
        let lies = slope * radius / (N::ONE + slope * slope).sqrt();
        let x = lies.clamp(first, last);
        let y = if run > level {
            a[1] + slope * (x - a[0])
        } else {
            a[1].max(b[1])
        };
        if y > N::ZERO {
            continue;
        }
        let drop = -(y + (radius * radius - x * x).sqrt());
        if best.is_none_or(|(least, ..)| drop < least) {
            best = Some((drop, x, x == lies));
        }
    }
    best
}

/// Let a wheel's disc down on everything near it, and find what it stands on.
fn stand(fitted: &Fitted, axes: &Axes, near: &[Ground], motions: &[Motion]) -> Option<Stand> {
    let mut best: Option<Stand> = None;
    let mut keep = |stand: Stand| {
        if stand.drop <= fitted.travel && best.is_none_or(|best| stand.drop < best.drop) {
            best = Some(stand);
        }
    };
    for (at, ground) in near.iter().enumerate() {
        let motion = &motions[ground.rank];
        if motion.stands {
            stand_on(fitted, axes, at, &ground.shape, &mut keep);
        } else {
            // What moves is looked at in the place where the tick found it.
            let back = |way: Vector3| motion.start_turn.rotate(motion.turn.unrotate(way));
            let forth = |way: Vector3| motion.turn.rotate(motion.start_turn.unrotate(way));
            let axes = Axes {
                mount: ground.centre + back(axes.mount - ground.centre - motion.moved),
                along: back(axes.along),
                up: back(axes.up),
                across: back(axes.across),
            };
            stand_on(fitted, &axes, at, &ground.shape, &mut |stand: Stand| {
                keep(Stand {
                    normal: forth(stand.normal),
                    ..stand
                });
            });
        }
    }
    best
}

fn stand_on(
    fitted: &Fitted,
    axes: &Axes,
    ground: usize,
    shape: &Shape,
    keep: &mut dyn FnMut(Stand),
) {
    let radius = fitted.radius;
    let mut face = |corners: &[Vector3], normal: Vector3| {
        if normal.dot(axes.up) < STEEP {
            return;
        }
        let mut seen = [[N::ZERO; 3]; 4];
        for (seen, &corner) in seen.iter_mut().zip(corners) {
            let from = corner - axes.mount;
            *seen = [axes.along, axes.up, axes.across].map(|axis| from.dot(axis));
        }
        if let Some((drop, x, flat)) = disc_on(&seen[..corners.len()], radius, fitted.width * HALF)
        {
            let up = (radius * radius - x * x).sqrt();
            let normal = if flat {
                normal
            } else {
                (axes.up * up - axes.along * x) / radius
            };
            keep(Stand {
                drop,
                normal,
                edge: !flat,
                ground,
            });
        }
    };
    match *shape {
        Shape::Triangle { corners } => {
            let [a, b, c] = corners;
            let normal = (b - a).cross(c - a);
            let size = normal.length();
            if size > N::ZERO {
                let normal = normal / size;
                let faces = normal.dot(axes.up) >= N::ZERO;
                face(&corners, if faces { normal } else { -normal });
            }
        }
        Shape::Cuboid { center, half_edges } => {
            for axis in 0..3 {
                let [out, u, v] = [0, 1, 2].map(|i| half_edges[(axis + i) % 3]);
                let size = out.length();
                if size == N::ZERO {
                    continue;
                }
                for out in [out, -out] {
                    let middle = center + out;
                    let corners = [
                        middle + u + v,
                        middle - u + v,
                        middle - u - v,
                        middle + u - v,
                    ];
                    face(&corners, out / size);
                }
            }
        }
        // A ball as wide as the wheel is near enough on what is round itself, and on another body.
        Shape::Sphere { .. } | Shape::Capsule { .. } | Shape::Hull { .. } => {
            let ball = Shape::Sphere {
                center: axes.mount,
                radius,
            };
            let down = axes.up * -fitted.travel;
            if let Ok(Some(hit)) = sweep(ball, down, *shape, SweepGap::Tolerance)
                && hit.normal.dot(axes.up) >= STEEP
            {
                keep(Stand {
                    drop: fitted.travel * hit.fraction,
                    normal: hit.normal,
                    edge: false,
                    ground,
                });
            }
        }
    }
}

/// How stiff each wheel's spring and the end of its travel are.
#[derive(Clone, Copy)]
pub(super) struct Springs {
    spring: Soft,
    stop: Soft,
}

impl Springs {
    pub(super) fn new(rates: &Rates) -> Self {
        Self {
            spring: Soft::new(SPRING.0, SPRING.1, rates.h),
            stop: Soft::new(STOP.0, STOP.1, rates.h),
        }
    }
}

/// One wheel at work.
pub(super) struct Turning {
    /// Rank of the car's body, and its centre of mass as the tick starts.
    pub(super) rank: usize,
    pub(super) centre: Vector3,
    pub(super) asked: Asked,
    /// What it may stand on, by its place among all that was gathered.
    pub(super) near: Range<usize>,
}

/// A brake that turns a wheel by no more than this toward standing still.
fn slowed(spin: N, by: N) -> N {
    if spin > by {
        spin - by
    } else if spin < -by {
        spin + by
    } else {
        N::ZERO
    }
}

impl Turning {
    /// Find what the wheel stands on, and push there for a sub-step.
    pub(super) fn solve(
        &self,
        wheel: &mut Wheel,
        near: &[Ground],
        motions: &mut [Motion],
        springs: &Springs,
        rates: &Rates,
    ) {
        let (asked, h) = (&self.asked, rates.h);
        let axes = asked.fitted.axes(self.centre, &motions[self.rank]);
        let near = &near[self.near.clone()];
        let found = stand(&asked.fitted, &axes, near, motions);
        let brake = asked.brake * h;
        let Some(found) = found else {
            let drive = asked.drive * (N::ONE - asked.steady);
            let spin = wheel.spin + drive * h / asked.inertia;
            *wheel = Wheel {
                drop: asked.fitted.travel,
                spin: slowed(spin, brake / asked.inertia),
                rolled: wheel.rolled,
                load: wheel.load,
                ..Wheel::default()
            };
            return;
        };
        let ground = &near[found.ground];
        let normal = found.normal;
        let point = axes.mount - axes.up * found.drop - normal * asked.fitted.radius;
        wheel.on = Some(ground.on);
        wheel.point = point;
        wheel.normal = normal;
        wheel.drop = found.drop.max(N::ZERO);

        let ranks = (ground.rank, self.rank);
        let lies = if motions[ground.rank].stands {
            Vector3::ZERO
        } else {
            point - ground.centre - motions[ground.rank].moved
        };
        let anchors = [lies, point - self.centre - motions[self.rank].moved];
        self.press(
            wheel,
            &axes,
            &found,
            motions,
            (ranks, anchors),
            (springs, rates),
        );
        self.grip(wheel, &axes, motions, (ranks, anchors), (h, ground.slick));
    }

    /// Push the car off the ground: its spring, and the end of its travel.
    fn press(
        &self,
        wheel: &mut Wheel,
        axes: &Axes,
        found: &Stand,
        motions: &mut [Motion],
        (ranks, anchors): ((usize, usize), [Vector3; 2]),
        (springs, rates): (&Springs, &Rates),
    ) {
        let (asked, normal, drop) = (&self.asked, wheel.normal, found.drop);
        let sides = [&motions[ranks.0], &motions[ranks.1]];
        let row = Row::new(sides, anchors, normal);
        // A wheel at the top of its travel that meets a kerb would take all of the car's speed in
        // through the kerb's edge, and throw it on its nose. There the car is only lifted.
        let end = if found.edge {
            Row::new(sides, anchors, axes.up)
        } else {
            row
        };
        row.push(motions, ranks, wheel.press);
        end.push(motions, ranks, wheel.stop);
        let upright = axes.up.dot(normal).max(STEEP);
        // At rest the spring carries its share of the car half way down.
        let rest = asked.carries * rates.h;
        let squeezed = (asked.fitted.travel * HALF - drop) * upright;
        let soft = springs.spring;
        let wants = row.speed(motions, ranks) - soft.bias_rate * squeezed;
        let change =
            -(row.mass() * soft.mass_scale * wants) - soft.impulse_scale * (wheel.press - rest);
        let press = (wheel.press + change).clamp(N::ZERO, rest * HARDEST);
        row.push(motions, ranks, press - wheel.press);
        wheel.press = press;

        // Past the top of its travel the wheel is part of the car.
        let stop = if drop < N::ZERO {
            let soft = springs.stop;
            let out = (soft.bias_rate * drop * axes.up.dot(end.axis())).max(-PUSH_OUT);
            let wants = end.speed(motions, ranks) + out;
            let change = -(end.mass() * soft.mass_scale * wants) - soft.impulse_scale * wheel.stop;
            (wheel.stop + change).max(N::ZERO)
        } else {
            N::ZERO
        };
        end.push(motions, ranks, stop - wheel.stop);
        wheel.stop = stop;
    }

    /// Push the car along the ground: one tyre, whose grip ahead and to the side is one.
    fn grip(
        &self,
        wheel: &mut Wheel,
        axes: &Axes,
        motions: &mut [Motion],
        (ranks, anchors): ((usize, usize), [Vector3; 2]),
        (h, slick): (N, N),
    ) {
        let (asked, normal) = (&self.asked, wheel.normal);
        let brake = asked.brake * h;
        let load = wheel.press + wheel.stop;
        wheel.load = wheel.load + load;
        let anchors = [anchors[0], anchors[1] + normal * asked.lift];
        let ahead = axes.along - normal * axes.along.dot(normal);
        let size = ahead.length();
        let drive = asked.drive * h;
        if load <= N::ZERO || size <= N::ZERO {
            (wheel.side, wheel.along, wheel.slip) = (N::ZERO, N::ZERO, N::ZERO);
            wheel.spin = slowed(wheel.spin + drive / asked.inertia, brake / asked.inertia);
            return;
        }
        let ahead = ahead / size;
        let sides = [&motions[ranks.0], &motions[ranks.1]];
        let side_row = Row::new(sides, anchors, ahead.cross(normal));
        let ahead_row = Row::new(sides, anchors, ahead);
        let speeds = |motions: &[Motion]| {
            let side = side_row.speed(motions, ranks);
            (side, ahead_row.speed(motions, ranks))
        };

        let (side, along) = speeds(motions);
        let speed = (side * side + along * along).sqrt();
        let of = speed + N::ONE;
        let helped = asked.helped(side / (of * PEAK.0), along, of * PEAK.1);
        let slides = (
            side / (of * PEAK.0),
            (along - wheel.spin * asked.fitted.radius) / (of * PEAK.1),
        );
        wheel.slip = (slides.0 * slides.0 + slides.1 * slides.1).sqrt();
        let past = (wheel.slip - N::ONE).max(N::ZERO);
        let holds = asked.keeps + (N::ONE - asked.keeps) / (N::ONE + past * past);
        let most = asked.grip * slick * holds * load.min(asked.carries * h * PRESSED);
        let within = |side: N, along: N| {
            let square = side * side + along * along;
            if square > most * most {
                let share = most / square.sqrt();
                (side * share, along * share)
            } else {
                (side, along)
            }
        };
        if most <= N::ZERO {
            (wheel.side, wheel.along) = (N::ZERO, N::ZERO);
            wheel.spin = slowed(wheel.spin + drive / asked.inertia, brake / asked.inertia);
            return;
        }
        // The tyre gives: its push reaches the most it has when its slide reaches the best.
        let gives = (speed * PEAK.0 / most, speed * PEAK.1 / most);

        // What it pushed last comes first, so that four wheels share what holds a car on a hill.
        let was = (wheel.side, wheel.along);
        side_row.push(motions, ranks, was.0);
        ahead_row.push(motions, ranks, was.1);
        let (radius, turns) = (asked.fitted.radius, N::ONE / asked.inertia);
        wheel.spin = wheel.spin - was.1 * radius * turns;
        let (side, along) = speeds(motions);
        let give = |mass: N, soft: N| mass / (N::ONE + soft * mass);
        let pushed_side = was.0 - (side + gives.0 * was.0) * give(side_row.mass(), gives.0);

        // What the tyre pushes, and what has to turn the wheel, for it to turn this fast.
        let held = |wheel: &Wheel, spin: N| {
            let along =
                was.1 - (along - spin * radius + gives.1 * was.1) * give(ahead_row.mass(), gives.1);
            let held = within(pushed_side, along);
            let needs = (held.1 - was.1) * radius - (wheel.spin - spin) * asked.inertia;
            (held, needs)
        };
        // The engine turns it no further from rolling than the help lets it.
        let drive = match helped {
            Some((_, most)) if drive > N::ZERO => held(wheel, most).1.clamp(N::ZERO, drive),
            Some((least, _)) if drive < N::ZERO => held(wheel, least).1.clamp(drive, N::ZERO),
            _ => drive,
        };
        wheel.spin = wheel.spin + drive * turns;
        // Held by its brake the wheel is part of the car, or turns as slowly as the help lets it. If
        // that takes more than the brake has, it turns with the brake at its most.
        let slowest = match helped {
            Some((least, _)) if along > N::ZERO => least.max(N::ZERO),
            Some((_, most)) => most.min(N::ZERO),
            None => N::ZERO,
        };
        let (held, needs) = held(wheel, slowest);
        // A brake slows a wheel and never turns it faster.
        let (least, most) = (
            if slowest < N::ZERO { N::ZERO } else { -brake },
            if slowest > N::ZERO { N::ZERO } else { brake },
        );
        let now = if needs >= least && needs <= most {
            wheel.spin = slowest;
            held
        } else {
            let spin = wheel.spin + needs.clamp(least, most) * turns;
            let slides = along - spin * radius + gives.1 * was.1;
            let soft = gives.1 + radius * radius * turns;
            let now = within(pushed_side, was.1 - slides * give(ahead_row.mass(), soft));
            wheel.spin = spin - (now.1 - was.1) * radius * turns;
            now
        };
        side_row.push(motions, ranks, now.0 - was.0);
        ahead_row.push(motions, ranks, now.1 - was.1);
        (wheel.side, wheel.along) = now;
    }
}
