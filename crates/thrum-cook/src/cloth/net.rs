//! A net of points for any drawn cloth: vertices far apart, joined where the cloth nearest to each
//! meets the next one's.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use glam::Vec3;
use thrum_asset::animation::{ClothLength, ClothNet, ClothShare};

/// Vertices closer than this are one, as a share of the gap between points.
const WELD: f32 = 1e-4;
/// Two points are one point's width apart when they have a face, so an even net of triangles whose
/// sides are the gap covers this much a point, in squares of the gap.
const COVERS: f32 = 0.87;
/// The rim is picked a little closer than the middle, and the middle closer than the gap: points
/// that are as far apart as they can be leave holes of nearly twice that.
const RIM: f32 = 0.95;
const MIDDLE: f32 = 0.85;
/// Points a drawn vertex follows, and the next one, whose way sets where their pull ends.
const NEAREST: usize = 5;

/// A drawn cloth as one surface: its vertices welded where they lie in one place.
pub(super) struct Surface {
    pub(super) places: Vec<Vec3>,
    /// The welded vertex of each drawn one.
    pub(super) own: Vec<usize>,
    pub(super) faces: Vec<[usize; 3]>,
    /// The ways from each vertex along the cloth.
    ways: Vec<Vec<(usize, f32)>>,
    rim: Vec<bool>,
    /// Which piece each vertex is of. A piece is what hangs together.
    pub(super) pieces: Vec<usize>,
}

/// A length that sorts, for a queue that gives the least first.
#[derive(Clone, Copy, PartialEq)]
struct Way(f32);

impl Eq for Way {}

impl Ord for Way {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

impl PartialOrd for Way {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Where each vertex is nearest to: how far that is along the cloth, and to which.
struct Nearest {
    far: Vec<f32>,
    to: Vec<usize>,
}

fn ordered(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

impl Surface {
    /// The surface of `faces` over the vertices at `places`, for a net whose points are to be
    /// about `gap` apart.
    pub(super) fn new(places: &[Vec3], faces: &[[usize; 3]], gap: f32) -> Self {
        // Weld by cells of a fine grid. A place on a cell's edge may miss its twin a hair away in
        // the next, so each looks in the cells round it.
        let cell = (gap * WELD).max(f32::MIN_POSITIVE);
        let mut cells = BTreeMap::<[i64; 3], Vec<usize>>::new();
        let mut welded = Vec::<Vec3>::new();
        let own = places
            .iter()
            .map(|&at| {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "a cloth is far smaller than 2^63 of its cells"
                )]
                let [x, y, z] = (at / cell).floor().to_array().map(|x| x as i64);
                let near = (-1..=1)
                    .flat_map(|a| (-1..=1).flat_map(move |b| (-1..=1).map(move |c| (a, b, c))))
                    .filter_map(|(a, b, c)| cells.get(&[x + a, y + b, z + c]))
                    .flatten()
                    .copied()
                    .find(|&other| welded[other].distance(at) <= cell);
                near.unwrap_or_else(|| {
                    welded.push(at);
                    cells.entry([x, y, z]).or_default().push(welded.len() - 1);
                    welded.len() - 1
                })
            })
            .collect::<Vec<_>>();
        let faces: Vec<_> = faces
            .iter()
            .map(|face| face.map(|corner| own[corner]))
            .filter(|[a, b, c]| a != b && b != c && a != c)
            .collect();
        let mut across = BTreeMap::<(usize, usize), Vec<usize>>::new();
        for face in &faces {
            for corner in 0..3 {
                let [a, b, c] = [0, 1, 2].map(|next| face[(corner + next) % 3]);
                across.entry(ordered(a, b)).or_default().push(c);
            }
        }
        let mut ways = vec![Vec::new(); welded.len()];
        let mut rim = vec![false; welded.len()];
        let mut join = |a: usize, b: usize| {
            let long = welded[a].distance(welded[b]);
            ways[a].push((b, long));
            ways[b].push((a, long));
        };
        for (&(a, b), beside) in &across {
            join(a, b);
            match beside[..] {
                [_] => (rim[a], rim[b]) = (true, true),
                // Across an edge too, or the way would depend on how the triangles lie.
                [c, d] if c != d => {
                    let middles = (welded[a] + welded[b]) / 2.0 - (welded[c] + welded[d]) / 2.0;
                    if middles.length() < welded[c].distance(welded[d]) {
                        join(c, d);
                    }
                }
                _ => {}
            }
        }
        let mut pieces = vec![usize::MAX; welded.len()];
        for first in 0..welded.len() {
            if pieces[first] != usize::MAX {
                continue;
            }
            pieces[first] = first;
            let mut open = vec![first];
            while let Some(at) = open.pop() {
                for &(next, _) in &ways[at] {
                    if pieces[next] == usize::MAX {
                        pieces[next] = first;
                        open.push(next);
                    }
                }
            }
        }
        Self {
            places: welded,
            own,
            faces,
            ways,
            rim,
            pieces,
        }
    }

    fn area(&self) -> f32 {
        let face = |face: &[usize; 3]| {
            let [a, b, c] = face.map(|corner| self.places[corner]);
            (b - a).cross(c - a).length() / 2.0
        };
        self.faces.iter().map(face).sum()
    }

    /// How far apart points have to be for a net to have at most `most`.
    pub(super) fn gap(&self, wanted: f32, most: usize) -> f32 {
        #[expect(clippy::cast_precision_loss, reason = "a net has few points")]
        let least = (self.area() / (COVERS * MIDDLE * MIDDLE * most as f32)).sqrt();
        wanted.max(least)
    }

    /// Shorten the ways in `known` by those from `from`.
    fn spread(&self, from: &[usize], known: &mut Nearest) {
        let mut open = BinaryHeap::new();
        for &at in from {
            (known.far[at], known.to[at]) = (0.0, at);
            open.push(Reverse((Way(0.0), at)));
        }
        while let Some(Reverse((Way(far), at))) = open.pop() {
            if far > known.far[at] {
                continue;
            }
            for &(next, long) in &self.ways[at] {
                let far = far + long;
                if far < known.far[next] {
                    (known.far[next], known.to[next]) = (far, known.to[at]);
                    open.push(Reverse((Way(far), next)));
                }
            }
        }
    }

    fn from(&self, from: &[usize]) -> Nearest {
        let count = self.places.len();
        let mut known = Nearest {
            far: vec![f32::INFINITY; count],
            to: vec![0; count],
        };
        self.spread(from, &mut known);
        known
    }

    /// Pick vertices until none is further than `gap` from one along the cloth, the rim first and
    /// each the furthest from those picked: `picked` goes on from a coarser net's.
    pub(super) fn pick(&self, gap: f32, picked: &mut Vec<usize>) {
        let mut known = self.from(picked);
        for (rim, gap) in [(true, gap * RIM), (false, gap * MIDDLE)] {
            loop {
                let open = (0..self.places.len()).filter(|&at| self.rim[at] || !rim);
                let furthest = open.max_by(|&a, &b| {
                    // The first of several, so that the order of the file decides.
                    known.far[a].total_cmp(&known.far[b]).then(b.cmp(&a))
                });
                let Some(at) = furthest.filter(|&at| known.far[at] >= gap) else {
                    break;
                };
                picked.push(at);
                self.spread(&[at], &mut known);
            }
        }
    }

    /// The net over the `picked` vertices, of which those are `held`, for `drawn` vertices.
    pub(super) fn net(&self, picked: &[usize], held: &[bool]) -> ClothNet {
        let known = self.from(picked);
        let index: BTreeMap<usize, u32> = picked.iter().copied().zip(0..).collect();
        let mut seen = BTreeSet::new();
        let mut faces = Vec::new();
        for face in &self.faces {
            let points = face.map(|corner| index[&known.to[corner]]);
            let [a, b, c] = points;
            let mut sorted = points;
            sorted.sort_unstable();
            if a != b && b != c && a != c && seen.insert(sorted) {
                faces.push(points);
            }
        }
        let mut across = BTreeMap::<(u32, u32), Vec<u32>>::new();
        for face in &faces {
            for corner in 0..3 {
                let [a, b, c] = [0, 1, 2].map(|next| face[(corner + next) % 3]);
                across.entry((a.min(b), a.max(b))).or_default().push(c);
            }
        }
        let place = |point: u32| self.places[picked[point as usize]];
        let length = |a: u32, b: u32| {
            let free = !held[a as usize] || !held[b as usize];
            let rest = place(a).distance(place(b));
            (free && rest > 0.0).then_some(ClothLength {
                points: [a, b],
                rest,
            })
        };
        let bend = |beside: &Vec<u32>| match beside[..] {
            [a, b] if a != b => length(a, b),
            _ => None,
        };
        ClothNet {
            points: picked.len(),
            threads: across.keys().filter_map(|&(a, b)| length(a, b)).collect(),
            bends: across.values().filter_map(bend).collect(),
            leashes: self.leashes(picked, held, &index),
            faces,
            shares: self.shares(&index),
        }
    }

    fn leashes(
        &self,
        picked: &[usize],
        held: &[bool],
        index: &BTreeMap<usize, u32>,
    ) -> Vec<ClothLength> {
        let holds: Vec<_> = picked
            .iter()
            .zip(held)
            .filter_map(|(&at, &held)| held.then_some(at))
            .collect();
        let known = self.from(&holds);
        picked
            .iter()
            .zip(0..)
            .filter(|&(&at, _)| known.far[at] > 0.0 && known.far[at].is_finite())
            .map(|(&at, point)| ClothLength {
                points: [point, index[&known.to[at]]],
                rest: known.far[at],
            })
            .collect()
    }

    /// Which points each drawn vertex follows: the four nearest along the cloth.
    fn shares(&self, index: &BTreeMap<usize, u32>) -> Vec<ClothShare> {
        // Every way from every point at once, each vertex keeping the first few that reach it.
        let mut near = vec![Vec::<(u32, f32)>::new(); self.places.len()];
        let starts = index
            .iter()
            .map(|(&at, &point)| Reverse((Way(0.0), point, at)));
        let mut open: BinaryHeap<_> = starts.collect();
        while let Some(Reverse((Way(far), point, at))) = open.pop() {
            let here = &mut near[at];
            if here.len() == NEAREST || here.iter().any(|&(known, _)| known == point) {
                continue;
            }
            here.push((point, far));
            for &(next, long) in &self.ways[at] {
                open.push(Reverse((Way(far + long), point, next)));
            }
        }
        self.own.iter().map(|&at| share(&near[at])).collect()
    }
}

/// The shares of a vertex whose nearest points are so far off, the nearest first.
fn share(near: &[(u32, f32)]) -> ClothShare {
    // Where the pull of the points ends: at the fifth, or past the last of a small piece.
    let end = match near.last() {
        Some(&(_, far)) if near.len() == NEAREST => far,
        Some(&(_, far)) => far * 1.5,
        None => 0.0,
    };
    let near = &near[..near.len().min(NEAREST - 1)];
    let pull = |far: f32| {
        if end > 0.0 {
            (1.0 - far / end).max(0.0).powi(2)
        } else {
            1.0
        }
    };
    let whole: f32 = near.iter().map(|&(_, far)| pull(far)).sum();
    let mut share = ClothShare::default();
    let mut left = u16::MAX;
    for (slot, &(point, far)) in near.iter().enumerate() {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a share of one, of 65,535"
        )]
        let weight = ((pull(far) / whole.max(f32::MIN_POSITIVE)) * f32::from(u16::MAX)) as u16;
        share.points[slot] = u16::try_from(point).unwrap_or(0);
        share.weights[slot] = weight.min(left);
        left -= share.weights[slot];
    }
    share.weights[0] += left;
    share
}
