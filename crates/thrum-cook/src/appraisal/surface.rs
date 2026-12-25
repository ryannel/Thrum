//! What a model's triangles are together: shells that are closed, open or inside out, gaps between
//! them, and normals that break where the surface goes on.

use std::collections::{BTreeMap, HashMap};

use glam::Vec3;

use crate::mesh::Primitive;

/// Corners nearer than this share of the model's size are one point.
const WELD: f32 = 1e-5;
/// Edges that lie side by side within this share of the size, and are not joined, are a crack.
const CRACK: f32 = 1e-3;
/// A crack narrower than this share of the size is less than a pixel of a picture that the model
/// fills.
const SEEN: f32 = 2e-4;
/// An opening shorter than this share of the size round its rim is left alone.
const LEAST_RIM: f32 = 0.02;
/// The least that a shell holds, against its area to the power of 3/2. A sheet holds nothing.
const HOLDS: f32 = 0.004;
/// The square of a sheet's rim is at least this many times its area: a square's is 16, and that of a
/// bowl 6.
const SHEET_RIM: f32 = 8.0;
/// How far two normals are turned from each other where the light shows a line, as a cosine: 9
/// degrees.
const BREAK: f32 = 0.988;
/// An edge that is folded further than this is meant to be seen, as a cosine: 35 degrees.
const FOLD: f32 = 0.82;

/// One piece of surface whose triangles share edges.
#[derive(Clone, Debug)]
pub(super) struct Shell {
    /// Its triangles, by their place in [`Surface::triangles`].
    pub(super) triangles: Vec<u32>,
    pub(super) area: f32,
    volume: f32,
    /// The sum of its triangles' areas along their normals: nothing for a closed shell.
    out: Vec3,
    pub(super) low: Vec3,
    pub(super) high: Vec3,
    pub(super) openings: Vec<Opening>,
}

impl Shell {
    /// How much it holds for its area: negative when its triangles face inwards.
    fn held(&self) -> f32 {
        self.volume / self.area.powf(1.5).max(f32::MIN_POSITIVE)
    }

    pub(super) fn is_sheet(&self) -> bool {
        let rims = self.openings.iter().map(|opening| opening.rim);
        let rim = rims.fold(0.0, f32::max);
        rim > 0.0 && (self.held().abs() < HOLDS || rim * rim > SHEET_RIM * self.area)
    }

    pub(super) fn inside_out(&self) -> bool {
        self.held() < -HOLDS && !self.is_sheet()
    }

    pub(super) fn middle(&self) -> Vec3 {
        (self.low + self.high) * 0.5
    }
}

/// A rim that no triangle goes on from.
#[derive(Clone, Debug)]
pub(super) struct Opening {
    pub(super) rim: f32,
    pub(super) middle: Vec3,
    /// Its highest point.
    pub(super) top: f32,
    /// A few points of it.
    points: Vec<Vec3>,
    /// The share of its rim that another rim lies beside, and how far off that is on the mean.
    pub(super) beside: f32,
    pub(super) gap: f32,
}

/// One triangle in the scene, facing out as the file winds it.
pub(super) struct Triangle {
    pub(super) corners: [Vec3; 3],
    normals: [Vec3; 3],
    /// Its points once equal places are one.
    points: [u32; 3],
    pub(super) uvs: [[f32; 2]; 3],
    /// The primitive it is in.
    pub(super) part: u32,
    /// Twice its area along its normal.
    pub(super) out: Vec3,
}

impl Triangle {
    pub(super) fn area(&self) -> f32 {
        self.out.length() * 0.5
    }

    pub(super) fn middle(&self) -> Vec3 {
        (self.corners[0] + self.corners[1] + self.corners[2]) / 3.0
    }

    /// How large it is on its texture, whose side is one.
    pub(super) fn uv_area(&self) -> f32 {
        let [a, b, c] = self.uvs;
        ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() * 0.5
    }
}

/// Something found along edges or on triangles: how much of it, and where most of it is.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Spread {
    pub(super) amount: f32,
    pub(super) at: Option<Vec3>,
}

pub(super) struct Surface {
    pub(super) triangles: Vec<Triangle>,
    pub(super) shells: Vec<Shell>,
    pub(super) low: Vec3,
    pub(super) high: Vec3,
    /// The length along which the normals of a smooth surface break.
    pub(super) broken: Spread,
    /// The share of the area whose normals point to its back.
    pub(super) turned: Spread,
}

impl Surface {
    pub(super) fn size(&self) -> Vec3 {
        self.high - self.low
    }

    pub(super) fn read(parts: &[Primitive]) -> Self {
        let places = || {
            parts.iter().flat_map(|part| {
                let place = |&index: &u32| Vec3::from(part.vertices[index as usize].position);
                part.indices.iter().map(place)
            })
        };
        let low = places().fold(Vec3::INFINITY, Vec3::min);
        let high = places().fold(Vec3::NEG_INFINITY, Vec3::max);
        let size = (high - low).max_element().max(f32::MIN_POSITIVE);
        let mut known = HashMap::<[i64; 3], u32>::new();
        let mut point = |at: Vec3| {
            let key = ((at - low) / (size * WELD)).round().to_array();
            let next = u32::try_from(known.len()).unwrap_or(u32::MAX);
            *known.entry(key.map(whole)).or_insert(next)
        };
        let mut triangles = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            for corners in part.indices.as_chunks::<3>().0 {
                let vertices = corners.map(|corner| part.vertices[corner as usize]);
                let corners = vertices.map(|vertex| Vec3::from(vertex.position));
                let points = corners.map(&mut point);
                if points[0] == points[1] || points[1] == points[2] || points[2] == points[0] {
                    continue;
                }
                triangles.push(Triangle {
                    corners,
                    normals: vertices.map(|vertex| Vec3::from(vertex.normal)),
                    points,
                    uvs: vertices.map(|vertex| vertex.material_uv),
                    part: u32::try_from(index).unwrap_or(u32::MAX),
                    out: (corners[1] - corners[0]).cross(corners[2] - corners[0]),
                });
            }
        }
        let mut surface = Self {
            triangles,
            shells: Vec::new(),
            low,
            high,
            broken: Spread::default(),
            turned: Spread::default(),
        };
        let edges = surface.edges();
        surface.shells = surface.shells_of(&edges, known.len(), size);
        surface.broken = surface.broken_normals(&edges);
        surface.turned = surface.turned_normals();
        surface
    }

    /// Every edge with the triangles at it, each by its place and the corner that it starts from.
    fn edges(&self) -> HashMap<[u32; 2], Vec<(u32, u8)>> {
        let mut edges = HashMap::<[u32; 2], Vec<(u32, u8)>>::with_capacity(self.triangles.len());
        for (index, triangle) in self.triangles.iter().enumerate() {
            for corner in 0..3_u8 {
                let from = triangle.points[usize::from(corner)];
                let to = triangle.points[(usize::from(corner) + 1) % 3];
                let index = u32::try_from(index).unwrap_or(u32::MAX);
                let edge = edges.entry([from.min(to), from.max(to)]).or_default();
                edge.push((index, corner));
            }
        }
        edges
    }

    fn end(&self, (triangle, corner): (u32, u8), end: usize) -> Vec3 {
        self.triangles[triangle as usize].corners[(usize::from(corner) + end) % 3]
    }

    fn shells_of(
        &self,
        edges: &HashMap<[u32; 2], Vec<(u32, u8)>>,
        points: usize,
        size: f32,
    ) -> Vec<Shell> {
        let mut joined = Joined::new(points);
        for [from, to] in edges.keys() {
            joined.join(*from, *to);
        }
        let mut shells = BTreeMap::<u32, Shell>::new();
        for (index, triangle) in self.triangles.iter().enumerate() {
            let shell = shells
                .entry(joined.first(triangle.points[0]))
                .or_insert_with(|| Shell {
                    triangles: Vec::new(),
                    area: 0.0,
                    volume: 0.0,
                    out: Vec3::ZERO,
                    low: Vec3::INFINITY,
                    high: Vec3::NEG_INFINITY,
                    openings: Vec::new(),
                });
            shell
                .triangles
                .push(u32::try_from(index).unwrap_or(u32::MAX));
            shell.area += triangle.area();
            shell.out += triangle.out * 0.5;
            for corner in triangle.corners {
                shell.low = shell.low.min(corner);
                shell.high = shell.high.max(corner);
            }
        }
        for shell in shells.values_mut() {
            let middle = shell.middle();
            for index in &shell.triangles {
                let triangle = &self.triangles[*index as usize];
                shell.volume += (triangle.corners[0] - middle).dot(triangle.out) / 6.0;
            }
        }
        // An edge at one triangle is a rim.
        let mut rims: Vec<[u32; 2]> = edges
            .iter()
            .filter(|(_, at)| at.len() == 1)
            .map(|(edge, _)| *edge)
            .collect();
        rims.sort_unstable();
        let mut round = Joined::new(points);
        for [from, to] in &rims {
            round.join(*from, *to);
        }
        let mut openings = Rims::new();
        for edge in &rims {
            let at = edges[edge][0];
            let (from, to, third) = (self.end(at, 0), self.end(at, 1), self.end(at, 2));
            let opening = openings.entry(round.first(edge[0])).or_default();
            opening.0.push(Rim {
                ends: [from, to],
                inward: (third - from)
                    .reject_from((to - from).normalize_or(Vec3::Y))
                    .normalize_or_zero(),
                out: self.triangles[at.0 as usize].out.normalize_or_zero(),
            });
            opening.1 = edge[0];
        }
        let near = beside(&openings, size * CRACK);
        for (rim, (edges, point)) in &openings {
            let length: f32 = edges.iter().map(Rim::length).sum();
            if length < size * LEAST_RIM {
                continue;
            }
            let ends = || edges.iter().flat_map(|edge| edge.ends);
            let top = ends().map(|end| end.y).fold(f32::NEG_INFINITY, f32::max);
            let step = edges.len().div_ceil(8);
            let shell = shells.get_mut(&joined.first(*point));
            let (along, gap) = near.get(rim).copied().unwrap_or_default();
            // Such a crack is as good as closed.
            if along > 0.5 * length && gap < size * SEEN {
                continue;
            }
            if let Some(shell) = shell {
                shell.openings.push(Opening {
                    rim: length,
                    middle: ends().sum::<Vec3>() / (edges.len() * 2) as f32,
                    top,
                    points: edges
                        .iter()
                        .step_by(step)
                        .map(|edge| edge.ends[0])
                        .collect(),
                    beside: along / length,
                    gap,
                });
            }
        }
        shells.into_values().collect()
    }

    /// Where the normals of two triangles differ along the edge they share, though it is hardly
    /// folded. A model that is flat on purpose does so everywhere, and is left alone.
    fn broken_normals(&self, edges: &HashMap<[u32; 2], Vec<(u32, u8)>>) -> Spread {
        let (mut bent, mut broken, mut most) = (0.0_f32, 0.0_f32, (0.0_f32, None));
        let mut sorted: Vec<_> = edges.iter().filter(|(_, at)| at.len() == 2).collect();
        sorted.sort_unstable_by_key(|(edge, _)| **edge);
        for (_, at) in sorted {
            let [one, other] = [at[0], at[1]];
            let out =
                |(index, _): (u32, u8)| self.triangles[index as usize].out.normalize_or_zero();
            let fold = out(one).dot(out(other));
            // A flat edge shows no light of its own.
            if fold > 0.9999 || fold < FOLD {
                continue;
            }
            let normal = |(index, corner): (u32, u8), end: usize| {
                self.triangles[index as usize].normals[(usize::from(corner) + end) % 3]
            };
            let length = self.end(one, 0).distance(self.end(one, 1));
            bent += length;
            // The other triangle goes along the edge the other way.
            let (a, b) = (
                normal(one, 0).dot(normal(other, 1)),
                normal(one, 1).dot(normal(other, 0)),
            );
            if a < BREAK && b < BREAK {
                broken += length;
                if length > most.0 {
                    most = (length, Some(self.end(one, 0).midpoint(self.end(one, 1))));
                }
            }
        }
        if broken > 0.25 * bent {
            return Spread::default();
        }
        Spread {
            amount: broken,
            at: most.1,
        }
    }

    fn turned_normals(&self) -> Spread {
        let (mut whole, mut turned, mut most) = (0.0_f32, 0.0_f32, (0.0_f32, None));
        for triangle in &self.triangles {
            let normal = triangle.normals[0] + triangle.normals[1] + triangle.normals[2];
            let area = triangle.area();
            whole += area;
            if normal.dot(triangle.out) < -0.2 * normal.length() * triangle.out.length() {
                turned += area;
                if area > most.0 {
                    most = (area, Some(triangle.middle()));
                }
            }
        }
        Spread {
            amount: turned / whole.max(f32::MIN_POSITIVE),
            at: most.1,
        }
    }

    /// Whether `at` is inside a shell other than `own` that faces out.
    pub(super) fn is_inside(&self, at: Vec3, own: usize) -> bool {
        // Off the axes, so that a ray does not run along the faces of a box.
        let way = Vec3::new(0.137, 0.951, 0.277);
        self.shells.iter().enumerate().any(|(index, shell)| {
            if index == own || shell.held() < HOLDS {
                return false;
            }
            if at.cmplt(shell.low).any() || at.cmpgt(shell.high).any() {
                return false;
            }
            let crossings: i32 = shell
                .triangles
                .iter()
                .map(|index| crosses(&self.triangles[*index as usize], at, way))
                .sum();
            crossings > 0
        })
    }

    /// Whether a sheet has another on its back, as a leaf of two sides does.
    pub(super) fn is_backed(&self, own: usize) -> bool {
        let sheet = &self.shells[own];
        let size = (sheet.high - sheet.low).max_element();
        self.shells.iter().enumerate().any(|(index, other)| {
            index != own
                && other.out.dot(sheet.out) < -0.5 * other.out.length() * sheet.out.length()
                && other.low.distance(sheet.low) < size * 0.1
                && other.high.distance(sheet.high) < size * 0.1
        })
    }

    /// Whether the rim of an opening is out of sight inside another shell, as a wrist is in its
    /// sleeve.
    pub(super) fn is_hidden(&self, opening: &Opening, own: usize) -> bool {
        let inside = |at: &&Vec3| self.is_inside(**at, own);
        opening.points.iter().filter(inside).count() * 4 >= opening.points.len() * 3
    }
}

/// One when a ray goes out through a triangle, minus one when it goes in, and zero when it misses.
fn crosses(triangle: &Triangle, from: Vec3, way: Vec3) -> i32 {
    let [a, b, c] = triangle.corners;
    let facing = triangle.out.dot(way);
    if facing.abs() < 1e-20 {
        return 0;
    }
    let along = (a - from).dot(triangle.out) / facing;
    if along <= 0.0 {
        return 0;
    }
    let at = from + way * along;
    let side = |p: Vec3, q: Vec3| (q - p).cross(at - p).dot(triangle.out);
    let (one, two, three) = (side(a, b), side(b, c), side(c, a));
    if one >= 0.0 && two >= 0.0 && three >= 0.0 {
        if facing > 0.0 { 1 } else { -1 }
    } else {
        0
    }
}

/// One edge that a single triangle is at.
struct Rim {
    ends: [Vec3; 2],
    /// From the edge into its triangle.
    inward: Vec3,
    out: Vec3,
}

impl Rim {
    fn length(&self) -> f32 {
        self.ends[0].distance(self.ends[1])
    }

    fn middle(&self) -> Vec3 {
        self.ends[0].midpoint(self.ends[1])
    }

    /// Whether the surface goes on from this edge at `other`, over a gap: straight on or round a
    /// corner, and not as a layer over this one or as its back. It says
    /// how wide the gap is.
    fn goes_on_at(&self, other: &Self, reach: f32) -> Option<f32> {
        let off = |from: usize, to: usize| {
            let one = self.ends[0].distance(other.ends[from]);
            one.max(self.ends[1].distance(other.ends[to]))
        };
        let gap = off(0, 1).min(off(1, 0));
        let on = self.out.dot(other.out) > -0.3 && self.inward.dot(other.inward) < 0.3;
        (gap < reach && on).then_some(gap)
    }
}

/// The cell of a grid along one axis, from a number that is rounded already.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a float that is out of range ends at the last cell"
)]
fn whole(axis: f32) -> i64 {
    axis as i64
}

/// Every rim by the first of its points, with one of them.
type Rims = BTreeMap<u32, (Vec<Rim>, u32)>;

/// How much of each rim lies within `reach` of an edge that the surface goes on from, and how wide
/// the gap is on the mean.
fn beside(openings: &Rims, reach: f32) -> BTreeMap<u32, (f32, f32)> {
    let cell = |at: Vec3| (at / reach).floor().to_array().map(whole);
    let mut grid = HashMap::<[i64; 3], Vec<&Rim>>::new();
    for edge in openings.values().flat_map(|(edges, _)| edges) {
        grid.entry(cell(edge.middle())).or_default().push(edge);
    }
    let around = |at: [i64; 3]| {
        (0..27).map(move |place| {
            [
                at[0] + place % 3 - 1,
                at[1] + place / 3 % 3 - 1,
                at[2] + place / 9 - 1,
            ]
        })
    };
    let mut near = BTreeMap::new();
    for (rim, (edges, _)) in openings {
        let gap = |edge: &Rim| {
            around(cell(edge.middle()))
                .filter_map(|cell| grid.get(&cell))
                .flatten()
                .filter_map(|other| edge.goes_on_at(other, reach))
                .min_by(f32::total_cmp)
        };
        let (mut along, mut wide) = (0.0_f32, 0.0_f32);
        for edge in edges {
            if let Some(gap) = gap(edge) {
                along += edge.length();
                wide += gap * edge.length();
            }
        }
        near.insert(*rim, (along, wide / along.max(f32::MIN_POSITIVE)));
    }
    near
}

/// Points that are joined, by the first of them.
struct Joined(Vec<u32>);

impl Joined {
    fn new(points: usize) -> Self {
        Self((0..u32::try_from(points).unwrap_or(u32::MAX)).collect())
    }

    fn first(&mut self, point: u32) -> u32 {
        let mut here = point;
        while self.0[here as usize] != here {
            let above = self.0[here as usize];
            self.0[here as usize] = self.0[above as usize];
            here = above;
        }
        here
    }

    fn join(&mut self, one: u32, other: u32) {
        let (one, other) = (self.first(one), self.first(other));
        self.0[one.max(other) as usize] = one.min(other);
    }
}
