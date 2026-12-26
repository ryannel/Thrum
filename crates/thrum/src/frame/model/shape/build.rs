//! The triangles of made shapes. What draws a shape and what stands on it both build it here, each with as
//! many sides as it needs, in numbers that are the same on every machine.
//!
//! Every surface is closed and faces outward: its light needs true normals, its shadow needs to know how
//! thick it is, and a ray that meets it counts the ways in and out.
use crate::{Angle, Num, Vec2, Vec3, num, vec2, vec3};

/// One corner of a face.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Corner {
    pub(crate) at: Vec3,
    /// Out of the surface, one metre long.
    pub(crate) normal: Vec3,
    /// Metres round the shape and along it.
    pub(crate) uv: [Num; 2],
}

/// A closed surface.
#[derive(Clone, Debug, Default)]
pub(crate) struct Built {
    pub(crate) corners: Vec<Corner>,
    pub(crate) triangles: Vec<[u32; 3]>,
}

/// How many sides a full turn of some radius gets.
pub(super) type Sides<'a> = &'a dyn Fn(Num) -> i32;

/// A place in a list whose length fits, as each shape's points and sides are few.
fn index(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(0)
}

/// The sides of a quarter of a turn.
fn quarter(sides: Sides<'_>, radius: Num) -> i32 {
    ((sides(radius) + 3) / 4).max(1)
}

impl Built {
    fn corner(&mut self, at: Vec3, normal: Vec3, uv: [Num; 2]) -> u32 {
        self.corners.push(Corner { at, normal, uv });
        index(self.corners.len() - 1)
    }

    /// A face, unless it has no area.
    fn face(&mut self, [a, b, c]: [u32; 3]) {
        let [p, q, r] = [a, b, c].map(|corner| self.corners[corner as usize].at);
        if p != q && q != r && r != p {
            self.triangles.push([a, b, c]);
        }
    }

    /// Two faces between one row of corners and the next, which lie in the same order. The first row is
    /// the upper one for somebody outside who sees the order run to the left.
    fn between(&mut self, above: u32, under: u32, count: u32) {
        for side in 0..count.saturating_sub(1) {
            self.face([above + side, above + side + 1, under + side]);
            self.face([above + side + 1, under + side + 1, under + side]);
        }
    }

    /// Move every corner, with a turn of its normal that goes with it.
    pub(super) fn bent(mut self, bend: impl Fn(&mut Corner)) -> Self {
        self.corners.iter_mut().for_each(bend);
        self
    }

    /// The lowest and the highest corner of the box around it.
    pub(super) fn reach(&self) -> [Vec3; 2] {
        reach(self.corners.iter().map(|corner| corner.at))
    }
}

/// The lowest and the highest corner of the box around some points.
pub(super) fn reach(points: impl IntoIterator<Item = Vec3>) -> [Vec3; 2] {
    let mut points = points.into_iter();
    let first = points.next().unwrap_or(Vec3::ZERO);
    points.fold([first; 2], |[low, high], at| {
        [
            vec3(low.x.min(at.x), low.y.min(at.y), low.z.min(at.z)),
            vec3(high.x.max(at.x), high.y.max(at.y), high.z.max(at.z)),
        ]
    })
}

/// A point of a line that a shape is turned or drawn along.
#[derive(Clone, Copy, Debug)]
struct Step {
    at: Vec2,
    /// The surface goes on through it without an edge.
    smooth: bool,
}

/// A curve through some points, bent as finely as `sides` turns a round. It leaves the ends as they are.
fn curve(points: &[Vec3], sides: Sides<'_>) -> Vec<Vec3> {
    let Some((&first, last)) = points.first().zip(points.len().checked_sub(1)) else {
        return Vec::new();
    };
    let mut out = vec![first];
    for at in 0..last {
        let [a, b] = [points[at], points[at + 1]];
        // Beyond an end the curve goes on as it began.
        let before = if at == 0 { a * 2 - b } else { points[at - 1] };
        let after = if at + 1 == last {
            b * 2 - a
        } else {
            points[at + 2]
        };
        // Each point's own pace, so that a short way beside a long one makes no loop.
        let pace = |from: Vec3, to: Vec3| from.distance(to).sqrt().max(num(1e-4));
        let [d1, d2, d3] = [pace(before, a), pace(a, b), pace(b, after)];
        let lean = |p: Vec3, q: Vec3, r: Vec3, x: Num, y: Num| {
            ((q - p) * (Num::ONE / x) - (r - p) * (Num::ONE / (x + y)) + (r - q) * (Num::ONE / y))
                * d2
        };
        let [m1, m2] = [lean(before, a, b, d1, d2), lean(a, b, after, d2, d3)];
        let count = steps([a, m1, b, m2], sides);
        for step in 1..=count {
            if step == count {
                out.push(b);
                continue;
            }
            let t = Num::from(step) / count;
            let (t2, t3) = (t * t, t * t * t);
            out.push(
                a * (t3 * 2 - t2 * 3 + 1)
                    + m1 * (t3 - t2 * 2 + t)
                    + b * (t2 * 3 - t3 * 2)
                    + m2 * (t3 - t2),
            );
        }
    }
    out
}

/// How many straight pieces one stretch of a curve takes, by its ends and the way it goes at each.
fn steps([a, m1, b, m2]: [Vec3; 4], sides: Sides<'_>) -> i32 {
    // How fast its way turns at its two ends. In one piece it would miss itself by an eighth of that.
    let bend = [(b - a) * 6 - m1 * 4 - m2 * 2, (a - b) * 6 + m1 * 2 + m2 * 4];
    let miss = (bend[0].length() + bend[1].length()) / 16;
    if miss <= num(1e-4) {
        return 1;
    }
    // A round of four times that radius lies as near to its own sides with this share of them.
    let near = (num(0.225) * sides(miss * 4)).ceil().to_i32();
    // No piece turns farther than a side of the plainest round.
    let [from, to] = [m1, m2].map(Vec3::normalized_or_zero);
    let turn = Angle::between(vec2(1, 0), vec2(from.dot(to), from.cross(to).length()));
    let least = (turn.signed_turns().abs() * 8).ceil().to_i32();
    near.max(least).clamp(1, 24)
}

/// A row of corners of something turned: how far out it is, how high, and which way its surface faces.
#[derive(Clone, Copy, Debug)]
struct Ring {
    out: Num,
    up: Num,
    normal: Vec2,
}

fn unit(way: Vec2) -> Vec2 {
    way.normalized_or_zero()
}

/// The side that a line's surface faces, on the left of the way it goes.
fn left(way: Vec2) -> Vec2 {
    unit(vec2(-way.y, way.x))
}

/// The rows of a line that goes round the outside of a shape, with every edge rounded by `round`.
fn rings(line: &[Step], round: Num, closed: bool, sides: Sides<'_>) -> Vec<Ring> {
    let count = line.len();
    let mut out = Vec::new();
    for (place, step) in line.iter().enumerate() {
        let before = (place > 0 || closed).then(|| line[(place + count - 1) % count].at);
        let after = (place + 1 < count || closed).then(|| line[(place + 1) % count].at);
        let mut row = |at: Vec2, normal: Vec2| {
            out.push(Ring {
                out: at.x.max(0),
                up: at.y,
                normal,
            });
        };
        let (Some(before), Some(after)) = (before, after) else {
            let way = before.map_or_else(
                || after.map_or(Vec2::ZERO, |after| after - step.at),
                |before| step.at - before,
            );
            row(step.at, left(way));
            continue;
        };
        let [come, go] = [step.at - before, after - step.at];
        let [first, second] = [left(come), left(go)];
        let turn = first.dot(second);
        if step.smooth || turn > num(0.94) {
            row(step.at, unit(first + second));
            continue;
        }
        // An edge that points out is cut back to a round one that touches both sides.
        let outward = first.x * second.y - first.y * second.x < 0;
        // The way from an edge to where a round one begins is its radius times the tangent of half the turn.
        let half = ((Num::ONE - turn) / (Num::ONE + turn).max(num(1e-3))).sqrt();
        let room = come.length().min(go.length()) * num(0.48);
        let radius = round.min(room / half.max(num(1e-3)));
        if !outward || radius <= num(1e-4) {
            row(step.at, first);
            row(step.at, second);
            continue;
        }
        let middle = step.at - unit(come) * (radius * half) - first * radius;
        let steps = (quarter(sides, radius)).max(2);
        for part in 0..=steps {
            let normal = match part {
                0 => first,
                _ if part == steps => second,
                _ => between_ways(first, second, Num::from(part) / steps),
            };
            row(middle + normal * radius, normal);
        }
    }
    out
}

/// A way that is some share of the turn from one way to another.
fn between_ways(from: Vec2, to: Vec2, share: Num) -> Vec2 {
    let turn = Angle::between(from, to).signed_turns();
    Angle::turns(turn * share).rotate(from)
}

/// What something turned is like seen from above: a round, or a box whose upright edges are round.
#[derive(Clone, Copy)]
struct Plan {
    /// Half the width and depth of what is left of a box when its narrower half is taken off each side.
    core: Vec2,
    /// The radius of the upright edges at the outside, and how far out the outside is.
    edge: Num,
    outside: Num,
    /// Sides of a quarter of its round.
    quarter: i32,
}

/// Turn rows of corners, from the top down, about the upright axis.
fn turned(rows: &[Ring], plan: Plan, closed: bool) -> Built {
    let mut built = Built::default();
    let widest = rows.iter().fold(Num::ZERO, |most, row| most.max(row.out));
    // Each quarter of a box has corners of its own at both its ends, and those of a round are one.
    let own = i32::from(plan.core != Vec2::ZERO || plan.edge != plan.outside);
    let around = 4 * (plan.quarter + own);
    let per_row = around.unsigned_abs() + 1;
    let mut along = Num::ZERO;
    let mut last: Option<Vec2> = None;
    let mut ring = |row: &Ring| {
        let at = vec2(row.out, row.up);
        along += last.map_or(Num::ZERO, |last| last.distance(at));
        last = Some(at);
        let radius = (plan.edge - (plan.outside - row.out))
            .max(0)
            .min(plan.edge.min(row.out));
        let first = index(built.corners.len());
        for corner in 0..per_row {
            let place = i32::try_from(corner).unwrap_or(0) % around;
            let (side, part) = (place / (plan.quarter + own), place % (plan.quarter + own));
            let turn = side * plan.quarter + part;
            let way =
                Angle::turns(Num::from(turn % (4 * plan.quarter)) / (4 * plan.quarter)).direction();
            // The ways along the axes are exact, so that flat sides are flat.
            let way = if part % plan.quarter == 0 {
                [vec2(1, 0), vec2(0, 1), vec2(-1, 0), vec2(0, -1)]
                    [usize::try_from((side + part / plan.quarter) % 4).unwrap_or(0)]
            } else {
                way
            };
            let x = if matches!(side, 0 | 3) {
                Num::ONE
            } else {
                -Num::ONE
            };
            let z = if side < 2 { Num::ONE } else { -Num::ONE };
            let from = row.out - radius;
            let at = vec3(
                x * (plan.core.x + from) + way.x * radius,
                row.up,
                z * (plan.core.y + from) + way.y * radius,
            );
            let normal = vec3(way.x * row.normal.x, row.normal.y, way.y * row.normal.x);
            let share = if corner + 1 == per_row {
                Num::ONE
            } else {
                Num::from(turn) / (4 * plan.quarter)
            };
            built.corner(at, normal, [share * widest * TURN, along]);
        }
        first
    };
    let firsts: Vec<u32> = rows.iter().map(&mut ring).collect();
    let mut pairs: Vec<_> = firsts.windows(2).map(|pair| [pair[0], pair[1]]).collect();
    if closed && let (Some(&first), Some(&last)) = (firsts.first(), firsts.last()) {
        pairs.push([last, first]);
    }
    for [above, under] in pairs {
        built.between(above, under, per_row);
    }
    built
}

/// A whole turn in radians.
const TURN: Num = num(std::f32::consts::TAU);

/// Something turned on a lathe, or a box: its outline from the foot to the top, at half its height about
/// zero, and hollow from the top when its `wall` is some metres thick.
pub(super) struct Turned<'a> {
    pub(super) outline: &'a [Vec2],
    /// Half its width and depth less the distance its outline is out, for a box.
    pub(super) core: Vec2,
    pub(super) boxed: bool,
    pub(super) round: Num,
    pub(super) wall: Num,
    pub(super) smooth: bool,
}

impl Turned<'_> {
    pub(super) fn build(&self, sides: Sides<'_>) -> Built {
        let outer = self.outer(sides);
        let Some((&foot, &top)) = outer.first().zip(outer.last()) else {
            return Built::default();
        };
        let corner = |at: Vec2| Step { at, smooth: false };
        let mut line = Vec::new();
        if self.wall > 0 {
            let inner = inside(&outer, self.wall);
            line.push(corner(vec2(0, foot.at.y + self.wall)));
            line.extend(inner);
        } else {
            line.push(corner(vec2(0, top.at.y)));
        }
        line.extend(outer.iter().rev());
        line.push(corner(vec2(0, foot.at.y)));
        line.dedup_by(|next, step| next.at == step.at);
        let widest = outer
            .iter()
            .fold(Num::ZERO, |most, step| most.max(step.at.x));
        // The way goes up inside and down outside, with the surface on its left.
        let rows = rings(&line, self.round, false, sides);
        let edge = if self.boxed {
            self.round.min(widest)
        } else {
            widest
        };
        let plan = Plan {
            core: self.core,
            edge: if self.boxed && self.round <= num(1e-4) {
                Num::ZERO
            } else {
                edge
            },
            outside: if self.boxed { widest } else { Num::ZERO },
            quarter: if self.boxed && self.round <= num(1e-4) {
                1
            } else if self.boxed {
                quarter(sides, edge).max(2)
            } else {
                quarter(sides, widest).max(2)
            },
        };
        if self.boxed {
            turned(&rows, plan, false)
        } else {
            // Of a round thing the whole of it is one round edge.
            let whole = Plan {
                edge: widest,
                outside: widest,
                ..plan
            };
            turned(&rows, whole, false)
        }
    }

    /// The outline, bent where it is to be smooth.
    fn outer(&self, sides: Sides<'_>) -> Vec<Step> {
        if !self.smooth || self.outline.len() < 3 {
            return self
                .outline
                .iter()
                .map(|&at| Step { at, smooth: false })
                .collect();
        }
        let points: Vec<_> = self.outline.iter().map(|at| vec3(at.x, at.y, 0)).collect();
        let bent = curve(&points, sides);
        let last = bent.len() - 1;
        let smooth = |place: usize| place != 0 && place != last;
        let steps = bent.iter().enumerate();
        steps
            .map(|(place, at)| Step {
                at: vec2(at.x.max(0), at.y),
                smooth: smooth(place),
            })
            .collect()
    }
}

/// The inner side of a wall, from its floor to its rim.
fn inside(outer: &[Step], wall: Num) -> Vec<Step> {
    let last = outer.len() - 1;
    let floor = outer[0].at.y + wall;
    let mut inner: Vec<Step> = Vec::new();
    for (place, step) in outer.iter().enumerate() {
        // An outline goes up, so its inside is on its left.
        let ways = [
            (place > 0).then(|| step.at - outer[place - 1].at),
            (place < last).then(|| outer[place + 1].at - step.at),
        ];
        let [a, b] =
            [ways[0].or(ways[1]), ways[1].or(ways[0])].map(|way| left(way.unwrap_or(vec2(0, 1))));
        let by = wall / (Num::ONE + a.dot(b)).max(num(0.35));
        let mut at = step.at + (a + b) * by;
        if place == last {
            // The rim is level.
            at = vec2(step.at.x - wall / (-a.x).max(num(0.35)), step.at.y);
        }
        at.x = at.x.max(0);
        inner.push(Step { at, ..*step });
    }
    // Whatever would be under the floor gives way to where the wall meets it.
    let above = inner
        .iter()
        .position(|step| step.at.y > floor)
        .unwrap_or(last);
    let meets = if above > 0 {
        let [low, high] = [inner[above - 1].at, inner[above].at];
        let rise = (high.y - low.y).max(num(1e-5));
        low.x + (high.x - low.x) * ((floor - low.y) / rise).clamp(0, 1)
    } else {
        inner[0].at.x
    };
    let mut line = vec![Step {
        at: vec2(meets, floor),
        smooth: false,
    }];
    line.extend(inner.drain(above..));
    line
}

/// A ring lying flat, by the radius to the middle of its bar and that of the bar.
pub(super) fn ring(radius: Num, bar: Num, sides: Sides<'_>) -> Built {
    let count = sides(bar).max(6);
    // From the top outward, so that the surface is on the left of the way.
    let rows: Vec<_> = (0..count)
        .map(|side| {
            let way = Angle::turns(Num::ratio(1, 4) - Num::from(side) / count).direction();
            Ring {
                out: radius + way.x * bar,
                up: way.y * bar,
                normal: way,
            }
        })
        .collect();
    let widest = radius + bar;
    let plan = Plan {
        core: Vec2::ZERO,
        edge: widest,
        outside: widest,
        quarter: quarter(sides, widest).max(3),
    };
    turned(&rows, plan, true)
}

/// What is drawn along a path.
pub(super) enum Section {
    /// A round bar, by its radius.
    Round(Num),
    /// A strip, by its width and thickness.
    Flat(Num, Num),
}

/// Something drawn along a path, bent at its corners, or a curve through them.
pub(super) fn drawn(points: &[Vec3], section: &Section, smooth: bool, sides: Sides<'_>) -> Built {
    let path = path(points, section, smooth, sides);
    let mut built = Built::default();
    let last = path.len().saturating_sub(1);
    if last == 0 {
        return built;
    }
    let way = |place: usize| {
        let come = path[place] - path[place.saturating_sub(1)];
        let go = path[(place + 1).min(last)] - path[place];
        (come.normalized_or_zero() + go.normalized_or_zero()).normalized_or_zero()
    };
    // Across the path and level with the ground at first, and from there on turned as little as may be.
    let start = way(0);
    let mut across = Vec3::UP.cross(start).normalized_or_zero();
    if across == Vec3::ZERO {
        across = vec3(1, 0, 0);
    }
    let around: Vec<(Vec2, Vec2)> = match *section {
        Section::Round(radius) => {
            let count = sides(radius).max(6);
            (0..=count)
                .map(|side| {
                    let way = Angle::turns(Num::from(side % count) / count).direction();
                    (way * radius, way)
                })
                .collect()
        }
        Section::Flat(wide, thick) => {
            let [w, t] = [wide / 2, thick / 2];
            let corners = [vec2(w, -t), vec2(w, t), vec2(-w, t), vec2(-w, -t)];
            let normals = [vec2(1, 0), vec2(0, 1), vec2(-1, 0), vec2(0, -1)];
            (0..4)
                .flat_map(|side| {
                    let next = (side + 1) % 4;
                    [
                        (corners[side], normals[side]),
                        (corners[next], normals[side]),
                    ]
                })
                .collect()
        }
    };
    let count = index(around.len());
    let mut metres = Num::ZERO;
    let mut ends = [None, None];
    for place in 0..=last {
        let ahead = way(place);
        across = (across - ahead * across.dot(ahead)).normalized_or_zero();
        let up = ahead.cross(across);
        if place > 0 {
            metres += path[place].distance(path[place - 1]);
        }
        let mut round = Num::ZERO;
        let first = index(built.corners.len());
        for (side, &(at, normal)) in around.iter().enumerate() {
            if side > 0 {
                round += at.distance(around[side - 1].0);
            }
            built.corner(
                path[place] + across * at.x + up * at.y,
                across * normal.x + up * normal.y,
                [round, metres],
            );
        }
        if place > 0 {
            built.between(first - count, first, count);
        }
        if place == 0 || place == last {
            ends[usize::from(place == last)] = Some((path[place], ahead, across, up));
        }
    }
    for (end, frame) in ends.into_iter().enumerate() {
        let Some((at, ahead, across, up)) = frame else {
            continue;
        };
        let normal = if end == 0 { -ahead } else { ahead };
        let middle = built.corner(at, normal, [Num::ZERO; 2]);
        let first = index(built.corners.len());
        for &(place, _) in &around {
            built.corner(
                at + across * place.x + up * place.y,
                normal,
                [place.x, place.y],
            );
        }
        for side in 0..count - 1 {
            let [a, b] = [first + side, first + side + 1];
            built.face(if end == 0 {
                [middle, b, a]
            } else {
                [middle, a, b]
            });
        }
    }
    built
}

/// The points that something is drawn through.
fn path(points: &[Vec3], section: &Section, smooth: bool, sides: Sides<'_>) -> Vec<Vec3> {
    let mut points = points.to_vec();
    points.dedup();
    if smooth {
        return curve(&points, sides);
    }
    let bend = match *section {
        Section::Round(radius) => radius * 3,
        Section::Flat(_, thick) => thick * 2,
    };
    let mut out = Vec::new();
    for (place, &at) in points.iter().enumerate() {
        let ends = place == 0 || place + 1 == points.len();
        let [come, go] = if ends {
            [Vec3::ZERO; 2]
        } else {
            [at - points[place - 1], points[place + 1] - at]
        };
        let [first, second] = [come.normalized_or_zero(), go.normalized_or_zero()];
        let turn = first.dot(second);
        if ends || turn > num(0.999) {
            out.push(at);
            continue;
        }
        let half = ((Num::ONE - turn) / (Num::ONE + turn).max(num(1e-3))).sqrt();
        let room = come.length().min(go.length()) * num(0.48);
        let cut = (bend * half).min(room);
        let [from, to] = [at - first * cut, at + second * cut];
        // A round bend that touches both ways, as points on a circle in their plane.
        let radius = cut / half.max(num(1e-3));
        let inward = (second - first).normalized_or_zero();
        let middle = at + inward * (cut * cut + radius * radius).sqrt();
        let whole = Angle::between(
            vec2(1, 0),
            vec2(turn, (Num::ONE - turn * turn).max(0).sqrt()),
        );
        let steps = (whole.signed_turns().abs() * sides(radius))
            .ceil()
            .to_i32()
            .max(2);
        out.push(from);
        let [a, b] = [from - middle, first * radius];
        for step in 1..steps {
            let way = Angle::turns(whole.signed_turns() * Num::from(step) / steps).direction();
            out.push(middle + a * way.x + b * way.y);
        }
        out.push(to);
    }
    out
}

/// A flat figure and how deep it goes: the outline, and the pieces it is cut into, each of which bulges
/// everywhere. Both run round it to the left.
pub(super) struct Cut {
    outline: Vec<(Vec2, bool)>,
    pieces: Vec<Vec<Vec2>>,
    deep: Num,
    /// Where the figure's own axes point.
    axes: [Vec3; 3],
}

impl Cut {
    pub(super) fn build(&self) -> Built {
        let mut built = Built::default();
        let [a, b, c] = self.axes;
        let place = |at: Vec2, deep: Num| a * at.x + b * at.y + c * deep;
        for (deep, normal) in [(self.deep / 2, c), (-self.deep / 2, -c)] {
            for piece in &self.pieces {
                let first = index(built.corners.len());
                for &at in piece {
                    built.corner(place(at, deep), normal, [at.x, at.y]);
                }
                for corner in 1..index(piece.len()) - 1 {
                    let [p, q] = [first + corner, first + corner + 1];
                    built.face(if normal == c {
                        [first, p, q]
                    } else {
                        [first, q, p]
                    });
                }
            }
        }
        let count = self.outline.len();
        let side = |from: usize| {
            let way = self.outline[(from + 1) % count].0 - self.outline[from % count].0;
            // The figure is on the left, so out is on the right.
            -left(way)
        };
        let mut metres = Num::ZERO;
        for from in 0..count {
            let own = side(from);
            let to = (from + 1) % count;
            let [(p, p_smooth), (q, q_smooth)] = [self.outline[from], self.outline[to]];
            let normals = [
                if p_smooth {
                    unit(own + side(from + count - 1))
                } else {
                    own
                },
                if q_smooth { unit(own + side(to)) } else { own },
            ];
            let long = p.distance(q);
            let [n, m] = normals.map(|way| a * way.x + b * way.y);
            let corners = [
                (p, n, self.deep / 2, metres),
                (p, n, -self.deep / 2, metres),
                (q, m, -self.deep / 2, metres + long),
                (q, m, self.deep / 2, metres + long),
            ]
            .map(|(at, normal, deep, along)| built.corner(place(at, deep), normal, [along, deep]));
            metres += long;
            built.face([corners[0], corners[1], corners[2]]);
            built.face([corners[0], corners[2], corners[3]]);
        }
        built
    }
}

/// A block with a round-headed way through it, `side` metres of it left beside the way and over it.
pub(super) fn arch(size: Vec3, side: Num, sides: Sides<'_>) -> Cut {
    let [w, h] = [size.x / 2, size.y];
    let half = (w - side).max(num(1e-3));
    let head = half.min((h - side).max(num(1e-3)));
    let spring = h - side - head;
    let steps = (quarter(sides, half) * 2).max(4);
    // From the left of the way to its right.
    let round: Vec<Vec2> = (0..=steps)
        .map(|step| {
            if step == steps {
                return vec2(half, spring);
            }
            let way = Angle::turns(Num::ratio(1, 2) - Num::from(step) / (steps * 2)).direction();
            let up = if step == 0 { Num::ZERO } else { way.y * head };
            vec2(if step == 0 { -half } else { way.x * half }, spring + up)
        })
        .collect();
    let mut outline = vec![(vec2(-w, 0), false), (vec2(-half, 0), false)];
    if spring > 0 {
        outline.push((round[0], true));
    }
    outline.extend(round[1..round.len() - 1].iter().map(|&at| (at, true)));
    if spring > 0 {
        outline.push((vec2(half, spring), true));
    }
    outline.extend([
        (vec2(half, 0), false),
        (vec2(w, 0), false),
        (vec2(w, spring), false),
        (vec2(w, h), false),
    ]);
    outline.extend(round.iter().rev().map(|at| (vec2(at.x, h), false)));
    outline.extend([(vec2(-w, h), false), (vec2(-w, spring), false)]);
    outline.dedup_by(|next, step| next.0 == step.0);
    if outline.last().map(|last| last.0) == Some(outline[0].0) {
        outline.pop();
    }
    let mut pieces = vec![
        vec![
            vec2(-w, spring),
            vec2(-half, spring),
            vec2(-half, h),
            vec2(-w, h),
        ],
        vec![
            vec2(half, spring),
            vec2(w, spring),
            vec2(w, h),
            vec2(half, h),
        ],
    ];
    if spring > 0 {
        pieces.push(vec![
            vec2(-w, 0),
            vec2(-half, 0),
            vec2(-half, spring),
            vec2(-w, spring),
        ]);
        pieces.push(vec![
            vec2(half, 0),
            vec2(w, 0),
            vec2(w, spring),
            vec2(half, spring),
        ]);
    }
    pieces.extend(round.windows(2).map(|pair| {
        let [a, b] = [pair[0], pair[1]];
        vec![a, b, vec2(b.x, h), vec2(a.x, h)]
    }));
    Cut {
        outline,
        pieces,
        deep: size.z,
        axes: [vec3(1, 0, 0), Vec3::UP, vec3(0, 0, 1)],
    }
}

/// Steps that climb toward ahead, solid down to the ground.
pub(super) fn stairs(size: Vec3, steps: i32) -> Cut {
    let [deep, high] = [size.z / steps, size.y / steps];
    let front = -size.z / 2;
    let at = |step: i32, up: i32| vec2(front + deep * step, high * up);
    let mut outline = vec![at(0, 0)];
    outline.extend((1..=steps).map(|step| at(step, 0)));
    outline.push(at(steps, steps));
    for step in (1..=steps).rev() {
        outline.push(at(step - 1, step));
        if step > 1 {
            outline.push(at(step - 1, step - 1));
        }
    }
    let pieces = (0..steps).map(|step| {
        let mut piece = vec![at(step, 0), at(step + 1, 0)];
        if step + 1 < steps {
            piece.push(at(step + 1, step + 1));
        } else {
            piece.push(at(steps, steps));
        }
        piece.push(at(step, step + 1));
        if step > 0 {
            piece.push(at(step, step));
        }
        piece
    });
    Cut {
        pieces: pieces.collect(),
        outline: outline.into_iter().map(|at| (at, false)).collect(),
        deep: size.x,
        axes: [vec3(0, 0, -1), Vec3::UP, vec3(1, 0, 0)],
    }
}
