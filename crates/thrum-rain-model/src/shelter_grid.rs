//! A column names at most two shelters. The height range culls slanted
//! segments cheaply. Retaining the source faces lets a drop touch the top
//! of a thin slab or the side of a wall exactly, even in a boundary cell.
use crate::{Canopy, Profile, RainError, Shelter};

mod blocks;

type Point = [f64; 3];

// A receiver forms its own lower endpoint and cannot shelter itself.
const RECEIVER_END: f64 = 1.0 - 1.0e-10;

/// First intersection of a falling line segment with one prepared shelter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShelterHit {
    /// Index in the preparation slice. A crown contributes its share once.
    pub shelter: usize,
    /// Index of the triangle side struck, for the surface water account.
    pub side: usize,
    /// Fraction along the segment, from the higher end to the lower.
    pub fraction: f64,
    /// World position in metres.
    pub point: Point,
    /// Unit normal facing the incident drop.
    pub normal: Point,
    /// The fraction of incident water transmitted by this shelter.
    pub share: f64,
}

#[derive(Clone, Copy, Debug)]
struct Interval {
    id: usize,
    low: f64,
    high: f64,
    first: usize,
}

const EMPTY: Interval = Interval {
    id: usize::MAX,
    low: f64::INFINITY,
    high: f64::NEG_INFINITY,
    first: usize::MAX,
};

/// One occupied slice of a column, for projected weather consumers. Two
/// adjacent slices with the same id attenuate a given ray only once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShelterSlice {
    /// Index in the original shelter product.
    pub id: usize,
    /// World height bounds after clipping to this column.
    pub height: [f64; 2],
    /// Transmitted fraction.
    pub share: f64,
}

#[derive(Clone, Copy, Debug)]
struct Face {
    a: Point,
    ab: Point,
    ac: Point,
    normal: Point,
    area: f64,
    share: f64,
}

#[derive(Clone, Copy, Debug)]
struct Link {
    face: usize,
    next: usize,
}

/// World-fixed shelter. Direction is an argument to a query, never baked
/// into the topology. All distances and heights are in metres.
#[derive(Clone, Debug)]
pub struct ShelterGrid {
    calm: Canopy,
    origin: [f64; 2],
    size: [usize; 2],
    step: f64,
    edge: f64,
    ceiling: f64,
    floor: f64,
    low: [f64; 2],
    high: [f64; 2],
    partial: bool,
    blocks: blocks::Blocks,
    columns: Vec<[Interval; 2]>,
    faces: Vec<Face>,
    links: Vec<Link>,
}

fn diff(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross([a, b, c]: Point, [x, y, z]: Point) -> Point {
    [b * z - c * y, c * x - a * z, a * y - b * x]
}

impl Face {
    fn hit(self, id: usize, index: usize, start: Point, delta: Point) -> Option<ShelterHit> {
        const TOL: f64 = 1.0e-12;
        let p = cross(delta, self.ac);
        let det = dot(self.ab, p);
        if det == 0.0 {
            return None;
        }
        let offset = diff(start, self.a);
        let u = dot(offset, p) / det;
        let q = cross(offset, self.ab);
        let v = dot(delta, q) / det;
        let t = dot(self.ac, q) / det;
        // A shared triangle edge is inclusive on both sides. The shelter
        // ID resolves ties so a seam never attenuates twice.
        if u < -TOL || v < -TOL || u + v > 1.0 + TOL || !(-TOL..=1.0 + TOL).contains(&t) {
            return None;
        }
        let fraction = t.clamp(0.0, 1.0);
        Some(ShelterHit {
            shelter: id,
            side: 2 * index + usize::from(det < 0.0),
            fraction,
            point: std::array::from_fn(|i| start[i] + fraction * delta[i]),
            normal: self.normal.map(|n| n * det.signum()),
            share: self.share,
        })
    }
}

// Clip once at preparation, including vertical faces. A projected line
// on a grid boundary belongs to its positive-side cell.
fn clip(points: &mut Vec<Point>, scratch: &mut Vec<Point>, axis: usize, bound: f64, sign: f64) {
    scratch.clear();
    let Some(&last) = points.last() else {
        return;
    };
    let mut a = last;
    for &b in &*points {
        let inside = |p: Point| sign * (p[axis] - bound) >= 0.0;
        if inside(a) != inside(b) {
            let t = (bound - a[axis]) / (b[axis] - a[axis]);
            scratch.push(std::array::from_fn(|i| a[i] + t * (b[i] - a[i])));
        }
        if inside(b) {
            scratch.push(b);
        }
        a = b;
    }
    std::mem::swap(points, scratch);
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clipped nonnegative cell indices"
)]
fn span(a: f64, b: f64, n: usize) -> std::ops::Range<usize> {
    let edge = |v: f64| v.clamp(0.0, n as f64) as usize;
    edge(a.min(b).floor())..edge(a.max(b).floor() + 1.0)
}

// Fraction of a segment inside a grid slab it is known to cross.
fn slab(at: f64, delta: f64, i: usize) -> (f64, f64) {
    if delta == 0.0 {
        return (0.0, 1.0);
    }
    let t = |edge: f64| ((edge - at) / delta).clamp(0.0, 1.0);
    let (a, b) = (t(i as f64), t(i as f64 + 1.0));
    (a.min(b), a.max(b))
}

impl ShelterGrid {
    /// Prepare a bounded grid from the same world data as [Canopy].
    /// # Errors
    /// Invalid geometry, a third shelter in a column or a grid over the cell limit.
    pub fn prepare(
        origin: [f64; 2],
        size: [usize; 2],
        shelters: &[Shelter],
        profile: &Profile,
    ) -> Result<Self, RainError> {
        let count = size[0]
            .checked_mul(size[1])
            .ok_or(RainError::Ground("shelter grid overflow"))?;
        if count > profile.max_cells {
            return Err(RainError::OverLimit {
                what: "shelter columns",
                count,
                limit: profile.max_cells,
            });
        }
        let calm = Canopy::prepare(origin, size, shelters, profile)?;
        let mut grid = Self {
            calm,
            origin,
            size,
            step: profile.canopy_cell,
            edge: profile.edge_width,
            ceiling: f64::NEG_INFINITY,
            floor: f64::INFINITY,
            low: [f64::INFINITY; 2],
            high: [f64::NEG_INFINITY; 2],
            partial: shelters.iter().any(|s| s.share > 0.0 && s.share < 1.0),
            blocks: blocks::Blocks::new(size),
            columns: vec![[EMPTY; 2]; count],
            faces: Vec::new(),
            links: Vec::new(),
        };
        for (id, shelter) in shelters.iter().enumerate() {
            for &triangle in &shelter.triangles {
                grid.add(id, shelter, triangle)?;
            }
        }
        Ok(grid)
    }

    fn add(&mut self, id: usize, shelter: &Shelter, tri: [Point; 3]) -> Result<(), RainError> {
        let [a, b, c] = tri;
        let ab = diff(b, a);
        let ac = diff(c, a);
        let n = cross(ab, ac);
        let length = dot(n, n).sqrt();
        if length == 0.0 {
            return Ok(());
        }
        let face = self.faces.len();
        self.faces.push(Face {
            a,
            ab,
            ac,
            normal: n.map(|v| v / length),
            area: 0.5 * length,
            share: shelter.share,
        });
        let bounds = |k: usize| {
            let xyz = tri.map(|p| (p[2 * k] - self.origin[k]) / self.step);
            span(
                xyz[0].min(xyz[1]).min(xyz[2]),
                xyz[0].max(xyz[1]).max(xyz[2]),
                self.size[k],
            )
        };
        let xs = bounds(0);
        let mut poly = Vec::with_capacity(8);
        let mut scratch = Vec::with_capacity(8);
        for z in bounds(1) {
            for x in xs.clone() {
                let corner = [
                    self.origin[0] + x as f64 * self.step,
                    self.origin[1] + z as f64 * self.step,
                ];
                poly.clear();
                poly.extend(tri);
                for (i, start) in corner.into_iter().enumerate() {
                    clip(&mut poly, &mut scratch, 2 * i, start, 1.0);
                    clip(&mut poly, &mut scratch, 2 * i, start + self.step, -1.0);
                }
                if poly.is_empty() {
                    continue;
                }
                let column = &mut self.columns[z * self.size[0] + x];
                let Some(layer) = column.iter_mut().find(|l| l.id == id || l.id == EMPTY.id) else {
                    return Err(RainError::Shelter {
                        name: shelter.name.clone(),
                        place: corner,
                        reason: "a third shelter crosses this column",
                    });
                };
                layer.id = id;
                for p in &poly {
                    layer.low = layer.low.min(p[1]);
                    layer.high = layer.high.max(p[1]);
                }
                self.ceiling = self.ceiling.max(layer.high);
                self.floor = self.floor.min(layer.low);
                self.blocks.add(x, z, layer.low, layer.high);
                for (i, start) in corner.into_iter().enumerate() {
                    self.low[i] = self.low[i].min(start);
                    self.high[i] = self.high[i].max(start + self.step);
                }
                self.links.push(Link {
                    face,
                    next: layer.first,
                });
                layer.first = self.links.len() - 1;
            }
        }
        Ok(())
    }

    /// Maximum height of an occupied column, or negative infinity for open sky.
    pub fn ceiling(&self) -> f64 {
        self.ceiling
    }

    /// The vertical product, for consumers of the original profile.
    pub fn canopy(&self) -> &Canopy {
        &self.calm
    }

    /// Column slices in the same x-fastest order as the prepared canopy.
    pub fn slices(&self) -> impl ExactSizeIterator<Item = [Option<ShelterSlice>; 2]> + '_ {
        self.columns.iter().map(|column| {
            column.map(|layer| {
                (layer.id != EMPTY.id).then(|| ShelterSlice {
                    id: layer.id,
                    height: [layer.low, layer.high],
                    share: self.faces[self.links[layer.first].face].share,
                })
            })
        })
    }

    /// Follow a segment downwards. Keep the highest hit for each shelter
    /// even when the path spans multiple columns or the roof has thickness.
    pub fn crossings(&self, start: Point, end: Point, hits: &mut Vec<ShelterHit>) {
        hits.clear();
        self.any_crossing(start, end, |hit| {
            if let Some(old) = hits.iter_mut().find(|h| h.shelter == hit.shelter) {
                if hit.fraction < old.fraction {
                    *old = hit;
                }
            } else {
                hits.push(hit);
            }
            false
        });
        hits.sort_unstable_by(|a, b| {
            a.fraction
                .total_cmp(&b.fraction)
                .then(a.shelter.cmp(&b.shelter))
        });
    }

    // Full contact queries need the first face of each shelter. A
    // visibility query can stop at any opaque face above its receiver.
    fn any_crossing(
        &self,
        start: Point,
        end: Point,
        mut accept: impl FnMut(ShelterHit) -> bool,
    ) -> bool {
        if end[1] > self.ceiling
            || start[1] < self.floor
            || start[1] < end[1]
            || self.misses(start, end, 0.0)
        {
            return false;
        }
        let delta = diff(end, start);
        let local = |p: Point, k: usize| (p[2 * k] - self.origin[k]) / self.step;
        let [x, z] = [local(start, 0), local(start, 1)];
        let [dx, dz] = [delta[0] / self.step, delta[2] / self.step];
        self.blocks.any(
            [x, start[1], z],
            [dx, delta[1], dz],
            self.size,
            |ix, iz, enter, exit| {
                // A face can extend far outside its prepared columns. Only
                // the segment inside this column can contribute a hit.
                let top = start[1] + enter * delta[1];
                let bottom = start[1] + exit * delta[1];
                for layer in self.columns[iz * self.size[0] + ix] {
                    if layer.high < bottom || layer.low > top {
                        continue;
                    }
                    let mut link = layer.first;
                    while let Some(entry) = self.links.get(link) {
                        if let Some(hit) =
                            self.faces[entry.face].hit(layer.id, entry.face, start, delta)
                            && (enter..=exit).contains(&hit.fraction)
                            && accept(hit)
                        {
                            return true;
                        }
                        link = entry.next;
                    }
                }
                false
            },
        )
    }

    /// Fraction of rain which reaches a point with the given falling velocity.
    /// Calm weather uses the original column integration bit for bit. Under
    /// wind, integrate four subcolumns over the same square soft edge.
    pub fn exposure(&self, point: Point, velocity: Point) -> f64 {
        if velocity[0] == 0.0 && velocity[2] == 0.0 {
            return self.calm.exposure(point);
        }
        if point[1] >= self.ceiling {
            return 1.0;
        }
        let mut hits = Vec::new();
        let mut ray = |x: f64, z: f64| {
            let end = [point[0] + x, point[1], point[2] + z];
            self.upwind(end, velocity, &mut hits);
            hits.iter().map(|h| h.share).product::<f64>()
        };
        let d = 0.25 * self.edge;
        if d == 0.0 {
            return ray(0.0, 0.0);
        }
        0.25 * (ray(-d, -d) + ray(-d, d) + ray(d, -d) + ray(d, d))
    }

    pub(crate) fn edge_width(&self) -> f64 {
        self.edge
    }

    pub(crate) fn has_partial(&self) -> bool {
        self.partial
    }

    // A lake can occupy most of the domain. Reject an entire bundle of
    // edge rays outside the occupied columns before walking individual cells.
    pub(crate) fn misses(&self, a: Point, b: Point, pad: f64) -> bool {
        (0..2).any(|k| {
            let i = k * 2;
            a[i].max(b[i]) + pad < self.low[k] || a[i].min(b[i]) - pad > self.high[k]
        })
    }

    pub(crate) fn open(&self, p: Point, v: Point, pad: f64) -> bool {
        if p[1] >= self.ceiling {
            return true;
        }
        let t = (self.ceiling - p[1]) / v[1];
        self.misses(p, [p[0] + t * v[0], self.ceiling, p[2] + t * v[2]], pad)
    }

    /// Number of individual front and back faces with a water store.
    pub fn sides(&self) -> usize {
        2 * self.faces.len()
    }

    /// Origin, spacing and dimensions of the static interval grid.
    pub fn lattice(&self) -> ([f64; 2], f64, [usize; 2]) {
        (self.origin, self.step, self.size)
    }

    /// Original non-degenerate triangles touching a column, in its two
    /// intervals. The side indices of a face are twice its index and the
    /// following index. Out-of-domain columns have no faces.
    pub fn column_faces(&self, column: usize) -> impl Iterator<Item = usize> + '_ {
        self.columns
            .get(column)
            .into_iter()
            .flatten()
            .flat_map(move |layer| {
                let mut cursor = layer.first;
                std::iter::from_fn(move || {
                    let link = self.links.get(cursor)?;
                    cursor = link.next;
                    Some(link.face)
                })
            })
    }

    /// World triangle owning a pair of coating stores.
    pub fn triangle(&self, face: usize) -> Option<[Point; 3]> {
        let face = self.faces.get(face)?;
        let vertex = |d: Point| std::array::from_fn(|i| face.a[i] + d[i]);
        Some([face.a, vertex(face.ab), vertex(face.ac)])
    }

    /// Outward normal and true square metres of a prepared side.
    pub fn side(&self, index: usize) -> Option<(Point, f64)> {
        let face = self.faces.get(index / 2)?;
        let sign = if index.is_multiple_of(2) { 1.0 } else { -1.0 };
        Some((face.normal.map(|n| n * sign), face.area))
    }

    fn upwind_start(&self, point: Point, velocity: Point) -> Option<Point> {
        if point[1] >= self.ceiling || velocity[1] >= 0.0 {
            return None;
        }
        let dt = (self.ceiling - point[1]) / velocity[1];
        Some([
            point[0] + dt * velocity[0],
            self.ceiling,
            point[2] + dt * velocity[2],
        ])
    }

    pub(crate) fn attenuate(
        &self,
        mut flux: f64,
        point: Point,
        velocity: Point,
        hits: &mut Vec<ShelterHit>,
    ) -> f64 {
        if self.has_partial() {
            self.upwind(point, velocity, hits);
            for hit in hits {
                flux *= hit.share;
            }
        } else if let Some(start) = self.upwind_start(point, velocity)
            && self.any_crossing(start, point, |h| h.share == 0. && h.fraction < RECEIVER_END)
        {
            return 0.;
        }
        flux
    }

    pub(crate) fn upwind(&self, point: Point, velocity: Point, hits: &mut Vec<ShelterHit>) {
        let Some(start) = self.upwind_start(point, velocity) else {
            hits.clear();
            return;
        };
        self.crossings(start, point, hits);
        hits.retain(|hit| hit.fraction < RECEIVER_END);
    }
}
