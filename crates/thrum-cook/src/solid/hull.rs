//! Convex hulls of points, and the few that a shape with hollows is taken apart into.

use std::collections::BTreeMap;

use glam::DVec3;
use thrum_scenery::Hull;

/// The most corners of a hull. A body that rolls asks about each of them many times a tick.
pub(crate) const CORNERS: usize = 32;
/// The most hulls of one model, which is the most parts that a collider holds.
pub(crate) const HULLS: usize = 8;
/// Judging a place to cut needs no more corners than this.
const JUDGED: usize = 400;

/// A hull while it is worked on: its corners, and triangles that face out.
#[derive(Clone)]
struct Work {
    corners: Vec<DVec3>,
    triangles: Vec<[usize; 3]>,
    /// How far over a face a point has to be for the face to go, which rounding stays below.
    rounding: f64,
}

fn normal(corners: &[DVec3], [a, b, c]: [usize; 3]) -> DVec3 {
    let (a, b, c) = (corners[a], corners[b], corners[c]);
    (b - a).cross(c - a).normalize_or_zero()
}

impl Work {
    /// The hull of at most `most` of the points, taking the one that stands furthest out each time
    /// and stopping when none stands further out than `near`. None for points in one plane.
    fn of(points: &[DVec3], most: usize, near: f64) -> Option<Self> {
        let first = *points.first()?;
        let far = |from: &dyn Fn(DVec3) -> f64| {
            let best = points.iter().copied().map(|point| (from(point), point));
            best.max_by(|a, b| a.0.total_cmp(&b.0))
        };
        // Four corners as far apart as a few looks find them.
        let (_, a) = far(&|point| point.distance_squared(first))?;
        let (along, b) = far(&|point| point.distance_squared(a))?;
        let size = along.sqrt();
        let line = (b - a).normalize_or_zero();
        let (_, c) = far(&|point| (point - a).cross(line).length_squared())?;
        let up = (b - a).cross(c - a).normalize_or_zero();
        let (tall, d) = far(&|point| (point - a).dot(up).abs())?;
        if size <= 0.0 || up == DVec3::ZERO || tall <= size * 1e-5 {
            return None;
        }
        let corners = vec![a, b, c, d];
        let triangles = if (d - a).dot(up) > 0.0 {
            vec![[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]]
        } else {
            vec![[0, 1, 2], [0, 3, 1], [1, 3, 2], [2, 3, 0]]
        };
        let rounding = size * 1e-10;
        let mut hull = Self {
            corners,
            triangles,
            rounding,
        };
        let slack = near.max(size * 1e-7);
        while hull.corners.len() < most {
            let furthest = points
                .iter()
                .map(|&point| (hull.outside(point), point))
                .max_by(|a, b| a.0.total_cmp(&b.0));
            match furthest {
                Some((out, point)) if out > slack => hull.add(point),
                _ => break,
            }
        }
        Some(hull)
    }

    /// How far a point stands out of the hull's faces, or less than nothing for one within.
    fn outside(&self, point: DVec3) -> f64 {
        let faces = self.triangles.iter();
        faces
            .map(|&face| (point - self.corners[face[0]]).dot(normal(&self.corners, face)))
            .fold(f64::NEG_INFINITY, f64::max)
    }

    /// Each face as what it looks along and how far out it lies.
    fn planes(&self) -> Vec<(DVec3, f64)> {
        let faces = self.triangles.iter();
        faces
            .map(|&face| {
                let normal = normal(&self.corners, face);
                (normal, normal.dot(self.corners[face[0]]))
            })
            .collect()
    }

    /// How large the largest hollow is that the hull fills before one of the triangles: the mean of
    /// how deep the triangle lies and how far it looks through the hull. A dent in a wall is not
    /// deep, and the way through a thin gate is wide.
    fn hollow<'t>(&self, soup: impl Iterator<Item = &'t [DVec3; 3]>) -> f64 {
        let planes = self.planes();
        let mut most: f64 = 0.0;
        for &[a, b, c] in soup {
            let out = (b - a).cross(c - a).normalize_or_zero();
            let middle = (a + b + c) / 3.0;
            for point in [middle, (a + b) / 2.0, (b + c) / 2.0, (c + a) / 2.0, a, b, c] {
                let (mut deep, mut far) = (f64::INFINITY, f64::INFINITY);
                for &(normal, away) in &planes {
                    let left = away - normal.dot(point);
                    let along = normal.dot(out);
                    deep = deep.min(left);
                    if along > 1e-6 {
                        far = far.min(left / along);
                    }
                }
                if deep > 0.0 && far.is_finite() {
                    most = most.max(deep * far);
                }
            }
        }
        most.sqrt()
    }

    fn add(&mut self, point: DVec3) {
        let sees = |face: &[usize; 3]| {
            (point - self.corners[face[0]]).dot(normal(&self.corners, *face)) > self.rounding
        };
        let (seen, mut kept): (Vec<_>, Vec<_>) = self.triangles.iter().copied().partition(sees);
        let apex = self.corners.len();
        // Along the rim of what the point sees, each edge belongs to one of the faces that go.
        let edges =
            |face: &[usize; 3]| [[face[0], face[1]], [face[1], face[2]], [face[2], face[0]]];
        let going: std::collections::BTreeSet<_> = seen.iter().flat_map(edges).collect();
        for &[a, b] in &going {
            if !going.contains(&[b, a]) {
                kept.push([a, b, apex]);
            }
        }
        self.corners.push(point);
        self.triangles = kept;
    }

    fn volume(&self) -> f64 {
        let six = self
            .triangles
            .iter()
            .map(|&[a, b, c]| self.corners[a].dot(self.corners[b].cross(self.corners[c])));
        six.sum::<f64>().abs() / 6.0
    }

    /// The hull with faces that lie in one plane made one, and only the corners it uses.
    fn finished(&self) -> Hull {
        let size = {
            let low = self.corners.iter().fold(DVec3::INFINITY, |a, b| a.min(*b));
            let high = self
                .corners
                .iter()
                .fold(DVec3::NEG_INFINITY, |a, b| a.max(*b));
            (high - low).length()
        };
        let normals: Vec<_> = self
            .triangles
            .iter()
            .map(|&face| normal(&self.corners, face))
            .collect();
        let mut taken = vec![false; self.triangles.len()];
        let mut loops = Vec::new();
        for seed in 0..self.triangles.len() {
            if std::mem::replace(&mut taken[seed], true) {
                continue;
            }
            let origin = self.corners[self.triangles[seed][0]];
            let mut face = vec![seed];
            for other in seed + 1..self.triangles.len() {
                let level = self.triangles[other].iter().all(|&corner| {
                    (self.corners[corner] - origin).dot(normals[seed]).abs() < size * 1e-4
                });
                if !taken[other] && level && normals[seed].dot(normals[other]) > 0.999 {
                    taken[other] = true;
                    face.push(other);
                }
            }
            // The edges that only one of its triangles has go round it.
            let mut next = BTreeMap::new();
            let mut all = std::collections::BTreeSet::new();
            for &triangle in &face {
                let [a, b, c] = self.triangles[triangle];
                all.extend([[a, b], [b, c], [c, a]]);
            }
            for &[a, b] in &all {
                if !all.contains(&[b, a]) {
                    next.insert(a, b);
                }
            }
            let Some((&start, _)) = next.first_key_value() else {
                continue;
            };
            let mut round = vec![start];
            let mut at = next[&start];
            while at != start && round.len() <= next.len() {
                round.push(at);
                let Some(&then) = next.get(&at) else { break };
                at = then;
            }
            if round.len() == next.len() {
                loops.push(round);
            } else {
                // They do not make one face with one rim, so each stays its own.
                loops.extend(face.iter().map(|&one| self.triangles[one].to_vec()));
            }
        }
        let mut names = BTreeMap::new();
        for corner in loops.iter().flatten() {
            names.insert(*corner, 0_u8);
        }
        for (index, name) in names.values_mut().enumerate() {
            *name = u8::try_from(index).expect("few corners");
        }
        Hull {
            corners: names
                .keys()
                .map(|&corner| self.corners[corner].as_vec3().to_array())
                .collect(),
            faces: loops
                .iter()
                .map(|round| round.iter().map(|corner| names[corner]).collect())
                .collect(),
        }
    }
}

/// The hull of points, or a thin slab for points in one plane. None for points on one line.
pub(crate) fn around(points: &[DVec3], near: f64) -> Option<Hull> {
    whole(points, near).map(|hull| hull.finished())
}

fn whole(points: &[DVec3], near: f64) -> Option<Work> {
    if let Some(hull) = Work::of(points, CORNERS, near) {
        return Some(hull);
    }
    // A sheet has no inside for a body to be pushed out of, so it is given a little.
    let first = *points.first()?;
    let far = |from: DVec3| {
        let apart = points.iter().map(|point| point.distance_squared(from));
        let (index, _) = apart.enumerate().max_by(|a, b| a.1.total_cmp(&b.1))?;
        Some(points[index])
    };
    let a = far(first)?;
    let b = far(a)?;
    let up = points
        .iter()
        .map(|&c| (b - a).cross(c - a))
        .max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))?
        .normalize_or_zero();
    let thick = up * (a.distance(b) * 0.005).max(0.005);
    let slab: Vec<_> = points
        .iter()
        .flat_map(|&point| [point - thick, point + thick])
        .collect();
    (up != DVec3::ZERO).then(|| Work::of(&slab, CORNERS, near))?
}

/// Triangles of a shape by their corners.
pub(crate) type Soup = Vec<[DVec3; 3]>;

/// A part of a shape, with the hull around it.
struct Portion {
    soup: Soup,
    hull: Work,
    /// How large the largest hollow is that the hull fills.
    hollow: f64,
}

impl Portion {
    fn of(soup: Soup, near: f64) -> Option<Self> {
        let points: Vec<_> = soup.iter().flatten().copied().collect();
        let hull = whole(&points, near)?;
        let hollow = hull.hollow(soup.iter());
        Some(Self { soup, hull, hollow })
    }

    /// Cut it in two where the hulls of the two parts hold least, and least of it round a hollow.
    fn cut(&self, near: f64, size: f64) -> Option<[Self; 2]> {
        const PLACES: i32 = 9;
        let points = || self.hull.corners.iter();
        let low = points().fold(DVec3::INFINITY, |a, b| a.min(*b));
        let high = points().fold(DVec3::NEG_INFINITY, |a, b| a.max(*b));
        let mut places = Vec::new();
        for axis in 0..3 {
            let long = high[axis] - low[axis];
            for step in 1..=PLACES {
                places.push((
                    axis,
                    low[axis] + long * f64::from(step) / f64::from(PLACES + 1),
                ));
            }
            // Edges of the shape are where its hollows begin.
            let mut edges: Vec<_> = self.soup.iter().flatten().map(|at| at[axis]).collect();
            edges.sort_by(f64::total_cmp);
            edges.dedup_by(|a, b| (*a - *b).abs() < long * 0.01);
            let step = edges.len() / 24 + 1;
            let inside = |at: &f64| *at > low[axis] + long * 0.01 && *at < high[axis] - long * 0.01;
            places.extend(
                edges
                    .into_iter()
                    .step_by(step)
                    .filter(inside)
                    .map(|at| (axis, at)),
            );
        }
        let mut best: Option<(f64, [Soup; 2])> = None;
        for (axis, at) in places {
            let halves = parted(&self.soup, axis, at);
            let mut holds = 0.0;
            for half in &halves {
                let step = half.len() * 3 / JUDGED + 1;
                let corners: Vec<_> = half.iter().flatten().copied().step_by(step).collect();
                if let Some(hull) = Work::of(&corners, 16, near) {
                    let hollow = hull.hollow(half.iter().step_by(step));
                    holds += hull.volume() * (1.0 + (hollow / size).min(1.0));
                }
            }
            if halves.iter().all(|half| !half.is_empty())
                && best.as_ref().is_none_or(|(least, _)| holds < *least)
            {
                best = Some((holds, halves));
            }
        }
        let (_, [one, other]) = best?;
        Some([Self::of(one, near)?, Self::of(other, near)?])
    }
}

/// The triangles below and above a height of one axis, cut where they cross it. One that lies at the
/// height is the end of what is behind it.
fn parted(soup: &[[DVec3; 3]], axis: usize, at: f64) -> [Soup; 2] {
    let mut halves = [Vec::new(), Vec::new()];
    for triangle in soup {
        if triangle
            .iter()
            .all(|corner| (corner[axis] - at).abs() < 1e-9)
        {
            let [a, b, c] = *triangle;
            halves[usize::from((b - a).cross(c - a)[axis] < 0.0)].push(*triangle);
            continue;
        }
        for (side, half) in halves.iter_mut().enumerate() {
            let depth = |point: DVec3| {
                let over = point[axis] - at;
                if side == 0 { -over } else { over }
            };
            let mut kept: Vec<DVec3> = Vec::with_capacity(4);
            for corner in 0..3 {
                let (a, b) = (triangle[corner], triangle[(corner + 1) % 3]);
                let (from, to) = (depth(a), depth(b));
                if from >= 0.0 {
                    kept.push(a);
                }
                if (from > 0.0 && to < 0.0) || (from < 0.0 && to > 0.0) {
                    kept.push(a + (b - a) * (from / (from - to)));
                }
            }
            for corner in 2..kept.len() {
                let cut = [kept[0], kept[corner - 1], kept[corner]];
                if (cut[1] - cut[0]).cross(cut[2] - cut[0]).length_squared() > 0.0 {
                    half.push(cut);
                }
            }
        }
    }
    halves
}

/// The parts of a shape that share no corner. Two boxes that touch are two parts, and what lies
/// between them is no hollow.
fn pieces(soup: Soup) -> Vec<Soup> {
    /// Leaves and grass are too many to look at one by one.
    const MOST: usize = 64;
    fn whose(of: &mut [usize], mut at: usize) -> usize {
        while of[at] != at {
            of[at] = of[of[at]];
            at = of[at];
        }
        at
    }
    let mut names = std::collections::HashMap::new();
    let mut of = Vec::new();
    let mut faces = Vec::with_capacity(soup.len());
    for triangle in &soup {
        let corners = triangle.map(|corner| {
            // Adding nothing makes one number of the two that are zero.
            let near = corner.to_array().map(|at| (at * 1e5).round() + 0.0);
            let place = near.map(f64::to_bits);
            *names.entry(place).or_insert_with(|| {
                of.push(of.len());
                of.len() - 1
            })
        });
        let [a, b, c] = corners.map(|corner| whose(&mut of, corner));
        of[b] = a;
        let c = whose(&mut of, c);
        let a = whose(&mut of, a);
        of[c] = a;
        faces.push(a);
    }
    let mut parts = BTreeMap::<usize, Soup>::new();
    for (triangle, face) in soup.iter().zip(faces) {
        parts
            .entry(whose(&mut of, face))
            .or_default()
            .push(*triangle);
    }
    if parts.len() > MOST {
        return vec![soup];
    }
    parts.into_values().collect()
}

/// The hulls of a shape: one if it has next to no hollow, and otherwise a few that leave its
/// hollows open, with how large the largest is that they still fill.
pub(crate) fn apart(soup: Soup, near: f64) -> (Vec<Hull>, f64) {
    let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    for corner in soup.iter().flatten() {
        (low, high) = (low.min(*corner), high.max(*corner));
    }
    let size = (high - low).length();
    // A dent this shallow is not seen to be filled when the thing lies or rolls.
    let shallow = size * 0.03;
    let mut done = Vec::new();
    let pieces = pieces(soup);
    let mut open: Vec<_> = pieces
        .into_iter()
        .filter_map(|soup| Portion::of(soup, near))
        .collect();
    let most = HULLS.max(open.len());
    while done.len() + open.len() < most {
        let deepest = open
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.hollow.total_cmp(&b.1.hollow))
            .map(|(index, portion)| (index, portion.hollow));
        let Some((index, hollow)) = deepest else {
            break;
        };
        if hollow <= shallow {
            break;
        }
        let portion = open.swap_remove(index);
        match portion.cut(near, size) {
            Some(halves) => open.extend(halves),
            None => done.push(portion),
        }
    }
    done.extend(open);
    let parts = done
        .into_iter()
        .map(|part| (part.hull, part.hollow))
        .collect();
    let parts = joined(parts, near);
    let deep = parts.iter().map(|part| part.1).fold(0.0, f64::max);
    (parts.iter().map(|part| part.0.finished()).collect(), deep)
}

/// Join hulls that one hull holds as well, and the ones that fill least where there are too many.
fn joined(mut parts: Vec<(Work, f64)>, near: f64) -> Vec<(Work, f64)> {
    /// The share of a hull that joining two may fill without a need.
    const FILLED: f64 = 0.02;
    let join = |(one, _): &(Work, f64), (other, _): &(Work, f64)| {
        let corners: Vec<_> = one.corners.iter().chain(&other.corners).copied().collect();
        let hull = Work::of(&corners, CORNERS, near)?;
        let whole = hull.volume();
        let filled = (whole - one.volume() - other.volume()).max(0.0);
        Some((filled / whole.max(f64::MIN_POSITIVE), filled, hull))
    };
    let mut pairs = BTreeMap::new();
    for a in 0..parts.len() {
        for b in a + 1..parts.len() {
            pairs.insert((a, b), join(&parts[a], &parts[b]));
        }
    }
    let mut left: std::collections::BTreeSet<_> = (0..parts.len()).collect();
    while left.len() > 1 {
        let many = left.len() > HULLS;
        // What fills least of itself while nothing has to go, and least of all when something has.
        let cost = |&(share, filled, _): &(f64, f64, Work)| if many { filled } else { share };
        let best = pairs
            .iter()
            .filter_map(|(pair, join)| Some((*pair, join.as_ref()?)))
            .min_by(|a, b| cost(a.1).total_cmp(&cost(b.1)));
        let Some(((a, b), &(share, filled, ref hull))) = best else {
            break;
        };
        if !many && share > FILLED {
            break;
        }
        let hollow = parts[a].1.max(parts[b].1).max(filled.cbrt());
        parts[a] = (hull.clone(), hollow);
        left.remove(&b);
        pairs.retain(|(one, other), _| ![one, other].iter().any(|own| [a, b].contains(own)));
        for &other in left.iter().filter(|&&other| other != a) {
            let pair = (a.min(other), a.max(other));
            pairs.insert(pair, join(&parts[a], &parts[other]));
        }
    }
    let kept = parts.into_iter().enumerate();
    kept.filter(|(index, _)| left.contains(index))
        .map(|(_, part)| part)
        .collect()
}
