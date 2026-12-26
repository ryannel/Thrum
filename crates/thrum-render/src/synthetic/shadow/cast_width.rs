//! Conservative inscribed diameters for the Sun caster size rule.

use glam::DVec3;

use super::super::mesh_arena::MeshVertex;

/// A sampled interior point gives a lower bound: no ball centred there can
/// cross the nearest triangle. Search at registration, independently of the Sun.
///
/// The ball may also be one that a closed mesh holds without being filled by it, as a cup or a room does. Such a thing
/// casts by its outline: its wall is far thinner, and a map that left it out for that would lose the whole shadow.
pub(in crate::synthetic) fn measure(
    vertices: &[MeshVertex],
    indices: &[u32],
    [minimum, maximum]: [[f32; 3]; 2],
) -> f32 {
    let minimum = DVec3::from_array(minimum.map(f64::from));
    let maximum = DVec3::from_array(maximum.map(f64::from));
    let span = maximum - minimum;
    let centre = (minimum + maximum) * 0.5;
    if span.max_element() == 0.0 {
        return 0.0;
    }
    let points: Vec<_> = vertices
        .iter()
        .map(|vertex| DVec3::from_array(vertex.position.map(f64::from)))
        .collect();
    let mut edges = Edges::new(vertices, indices.len());
    let mut triangles = Vec::with_capacity(indices.len() / 3);
    for (&[a, b, c], order) in indices.as_chunks::<3>().0.iter().zip(0_u32..) {
        let triangle = [a, b, c].map(|index| points[index as usize]);
        let [a, b, c] = triangle;
        let normal = (b - a).cross(c - a);
        if normal.length_squared() == 0.0 {
            continue;
        }
        triangles.push((triangle, normal.normalize()));
        edges.add(indices, order);
    }
    let Some(&(first, normal)) = triangles.first() else {
        return 0.0;
    };
    let surface = Surface::new(&triangles);
    let edges = edges.shared(indices, &points);
    let closed = edges.iter().all(|edge| edge.sides.is_multiple_of(2));
    let boundary: Vec<_> = if closed {
        Vec::new()
    } else {
        if points
            .iter()
            .any(|&p| normal.dot(p - first[0]).abs() > 1e-10 * span.max_element())
        {
            return inward(open_diameter(&surface, centre, span));
        }
        // An open flat surface is as wide as the disc it holds.
        edges
            .iter()
            .filter_map(|edge| (!edge.sides.is_multiple_of(2)).then_some(edge.ends))
            .collect()
    };

    let mut best = 0.0_f64;
    // The middle most often holds the largest ball, which then rules out the rest at a glance.
    let middle_first = samples(centre, span)
        .skip(62)
        .chain(samples(centre, span).take(62));
    for sample in middle_first {
        let point = if closed {
            sample
        } else {
            sample - normal * normal.dot(sample - first[0])
        };
        if closed {
            if let Some(radius_squared) = surface.clearance_squared(point, best * best)
                && (!surface.crossings(point).is_multiple_of(2) || surface.surrounds(point))
            {
                best = best.max(radius_squared.sqrt());
            }
        } else if surface.holds(point) {
            let radius_squared = boundary
                .iter()
                .map(|&edge| segment_distance_squared(point, edge))
                .fold(f64::INFINITY, f64::min);
            if radius_squared.is_finite() {
                best = best.max(radius_squared.sqrt());
            }
        }
    }
    inward(2.0 * best)
}

/// Round inward when recording a width in the GPU's precision.
#[expect(
    clippy::cast_possible_truncation,
    reason = "The mesh and GPU width use f32"
)]
fn inward(width: f64) -> f32 {
    ((1.0 - f64::from(f32::EPSILON)) * width) as f32
}

/// One edge of a mesh whose equal corners count as one.
struct Edge {
    ends: [DVec3; 2],
    /// How many triangles share it.
    sides: u32,
}

/// The sides of a mesh's triangles. Sorted, those of one edge stand together, which costs far less than looking
/// each edge up by its corners' positions.
struct Edges {
    /// Each vertex's place in the order of positions. Vertices in one position share it.
    corners: Vec<u32>,
    /// The two corners, then where in the index list the side starts.
    sides: Vec<u128>,
}

impl Edges {
    fn new(vertices: &[MeshVertex], sides: usize) -> Self {
        let mut order: Vec<_> = vertices
            .iter()
            .zip(0_u32..)
            .map(|(vertex, index)| {
                // Adding zero makes one zero of the two.
                let [x, y, z] = vertex.position.map(|v| u128::from((v + 0.0).to_bits()));
                x << 96 | y << 64 | z << 32 | u128::from(index)
            })
            .collect();
        order.sort_unstable();
        let mut corners = vec![0; vertices.len()];
        let (mut corner, mut last) = (0, None);
        for entry in order {
            let position = entry >> 32;
            if last.is_some_and(|last| last != position) {
                corner += 1;
            }
            last = Some(position);
            corners[(entry & u128::from(u32::MAX)) as usize] = corner;
        }
        Self {
            corners,
            sides: Vec::with_capacity(sides),
        }
    }

    fn add(&mut self, indices: &[u32], triangle: u32) {
        for side in 0..3 {
            let start = 3 * triangle + side;
            let [a, b] = ends(start).map(|at| self.corners[indices[at] as usize]);
            let edge = u128::from(a.min(b)) << 96 | u128::from(a.max(b)) << 64;
            self.sides.push(edge | u128::from(start));
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "the mask leaves an index's 32 bits"
    )]
    fn shared(mut self, indices: &[u32], points: &[DVec3]) -> Vec<Edge> {
        self.sides.sort_unstable();
        let mut edges: Vec<Edge> = Vec::with_capacity(self.sides.len() / 2);
        let mut last = None;
        for side in self.sides {
            let edge = side >> 64;
            if let Some(shared) = edges.last_mut()
                && last == Some(edge)
            {
                shared.sides += 1;
                continue;
            }
            let start = (side & u128::from(u32::MAX)) as u32;
            edges.push(Edge {
                ends: ends(start).map(|at| points[indices[at] as usize]),
                sides: 1,
            });
            last = Some(edge);
        }
        edges
    }
}

/// Where in the index list a triangle's side that starts at `start` has its two ends.
fn ends(start: u32) -> [usize; 2] {
    let next = if start % 3 == 2 { start - 2 } else { start + 1 };
    [start as usize, next as usize]
}

type Triangle = ([DVec3; 3], DVec3);

/// The direction of the rays that tell inside from outside, along no axis or face of a usual mesh.
const RAY: DVec3 = DVec3::new(1.0, 0.357_406_744, 0.709_811_225);

/// A mesh's triangles in runs, each with a ball around it, so a search looks only at the runs it could end in.
/// A mesh lists its neighbours together, whether it was cooked or generated.
struct Surface<'a> {
    triangles: &'a [Triangle],
    /// Each run's centre and radius.
    runs: Vec<(DVec3, f64)>,
}

impl<'a> Surface<'a> {
    const RUN: usize = 32;

    fn new(triangles: &'a [Triangle]) -> Self {
        let ball = |run: &[Triangle]| {
            let corners = || run.iter().flat_map(|(triangle, _)| triangle);
            let first = run[0].0[0];
            let (mut low, mut high) = (first, first);
            for &corner in corners() {
                low = low.min(corner);
                high = high.max(corner);
            }
            let centre = (low + high) * 0.5;
            let mut radius_squared = 0.0_f64;
            for corner in corners() {
                radius_squared = radius_squared.max(corner.distance_squared(centre));
            }
            // A little over, so rounding never leaves a triangle outside its ball.
            (centre, radius_squared.sqrt() * (1.0 + 1e-9))
        };
        Self {
            triangles,
            runs: triangles.chunks(Self::RUN).map(ball).collect(),
        }
    }

    fn run(&self, index: usize) -> &'a [Triangle] {
        let first = index * Self::RUN;
        &self.triangles[first..self.triangles.len().min(first + Self::RUN)]
    }

    /// The squared distance from `point` to the nearest triangle, or `None` when it is no more than `floor`.
    fn clearance_squared(&self, point: DVec3, floor: f64) -> Option<f64> {
        let distances: Vec<_> = self
            .runs
            .iter()
            .map(|&(centre, _)| centre.distance(point))
            .collect();
        // Start where the nearest triangle most likely is, so what follows is mostly out of reach.
        let mut first = 0;
        for (index, distance) in distances.iter().enumerate() {
            if *distance < distances[first] {
                first = index;
            }
        }
        let mut squared = f64::INFINITY;
        let mut reach = f64::INFINITY;
        for index in std::iter::once(first).chain(0..distances.len()) {
            if distances[index] - self.runs[index].1 > reach {
                continue;
            }
            for &(triangle, normal) in self.run(index) {
                squared = squared.min(triangle_distance_squared(point, triangle, normal));
            }
            if squared <= floor {
                return None;
            }
            reach = squared.sqrt() * (1.0 + 1e-9);
        }
        Some(squared)
    }

    /// Whether `point`, in the plane of a flat surface, lies on it.
    fn holds(&self, point: DVec3) -> bool {
        self.runs
            .iter()
            .enumerate()
            .filter(|&(_, &(centre, radius))| centre.distance(point) <= radius)
            .any(|(index, _)| {
                self.run(index)
                    .iter()
                    .any(|&(triangle, normal)| inside_triangle(point, triangle, normal))
            })
    }

    /// How many triangles a ray from `point` meets.
    fn crossings(&self, point: DVec3) -> usize {
        self.along(point, RAY.normalize()).count()
    }

    /// The triangles that a ray from `point` along `axis` meets.
    fn along(&self, point: DVec3, axis: DVec3) -> impl Iterator<Item = &'a Triangle> {
        let near = move |&(_, &(centre, radius)): &(usize, &(DVec3, f64))| {
            let to = centre - point;
            let ahead = to.dot(axis);
            ahead >= -radius
                && to.length_squared() - ahead * ahead
                    <= radius * radius + 1e-9 * to.length_squared()
        };
        let runs = self.runs.iter().enumerate().filter(near);
        runs.flat_map(|(index, _)| self.run(index))
            .filter(move |&&triangle| meets(point, axis, triangle))
    }

    /// Whether most ways out of `point` meet the mesh, counted over a few that are spread evenly.
    fn surrounds(&self, point: DVec3) -> bool {
        const HALF: usize = 12;
        let looks = SURVEY / self.triangles.len().max(1);
        if looks < 2 * HALF {
            return false;
        }
        let ways = (0..2 * HALF).map(|way| {
            // A spiral from one pole of a sphere to the other, along no axis.
            #[expect(clippy::cast_precision_loss, reason = "two dozen ways")]
            let way = way as f64 + 0.5;
            let height = 1.0 - way / HALF as f64;
            let (sin, cos) = (2.399_963_229_728_653 * way).sin_cos();
            let out = (1.0 - height * height).sqrt();
            DVec3::new(out * cos, height, out * sin)
        });
        let [mut met, mut missed] = [0; 2];
        for way in ways {
            if self.along(point, way).next().is_some() {
                met += 1;
            } else {
                missed += 1;
            }
            // Half the ways are the most that one side of a thing takes up.
            if missed >= HALF - 1 {
                return false;
            }
            if met > HALF + 1 {
                return true;
            }
        }
        met > HALF + 1
    }
}

/// Whether the ray from `point` along `axis` meets a triangle.
fn meets(point: DVec3, axis: DVec3, ([a, b, c], normal): Triangle) -> bool {
    let divisor = normal.dot(axis);
    if divisor.abs() <= 1e-10 {
        return false;
    }
    let ray = normal.dot(a - point) / divisor;
    ray > 0.0 && inside_triangle(point + ray * axis, [a, b, c], normal)
}

fn samples(centre: DVec3, span: DVec3) -> impl Iterator<Item = DVec3> {
    (0..125_u8).map(move |sample| {
        let step = |stride| f64::from(sample / stride % 5) - 2.0;
        centre + span * DVec3::new(step(25), step(5), step(1)) * 0.18
    })
}

/// How many triangles an open mesh's search may visit before it settles for
/// what it has. Terrain and scans are open too, and have millions.
const OPEN_SEARCH: usize = 4_000_000;

/// How many triangles the search round one point may visit at the worst. A larger mesh is as wide as what fills it.
const SURVEY: usize = 4_000_000;

/// The width of a curved surface with a gap in it: the largest ball found on its
/// inside, where the surface covers more than half of the directions. That
/// ball counts when the surface covers nine tenths of them, so a crack or an open
/// tube end changes nothing. A surface that wraps around nothing that closely,
/// like a cup or a bent sheet, is as wide as the middle side of its box: it
/// casts by its face, not by its thickness.
fn open_diameter(surface: &Surface<'_>, centre: DVec3, span: DVec3) -> f64 {
    let (mut best, mut best_cover) = (0.0_f64, 0.0);
    let searched = OPEN_SEARCH / surface.triangles.len().max(1);
    for point in samples(centre, span).take(searched.max(1)) {
        if let Some(radius_squared) = surface.clearance_squared(point, best * best) {
            let cover = coverage(point, surface.triangles);
            if cover > 0.5 {
                (best, best_cover) = (radius_squared.sqrt(), cover);
            }
        }
    }
    if best_cover > 0.9 {
        2.0 * best
    } else {
        let mut sides = span.to_array();
        sides.sort_unstable_by(f64::total_cmp);
        sides[1]
    }
}

/// How much of the sphere around `point` the triangles cover, counting each by its facing (van Oosterom and
/// Strackee's solid angle): one inside a closed surface, and nothing outside it.
///
/// Every triangle is added up. A fan over the open edges would cover the same but for whole spheres, from far fewer
/// triangles. But a sample often lies in the plane of an opening, where rounding decides which side of the fan it is
/// on, and the count of whole spheres is then wrong.
fn coverage(point: DVec3, triangles: &[Triangle]) -> f64 {
    let mut angle = 0.0;
    for &(triangle, _) in triangles {
        let [a, b, c] = triangle.map(|corner| corner - point);
        let (la, lb, lc) = (a.length(), b.length(), c.length());
        let volume = a.dot(b.cross(c));
        let base = la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb;
        angle += 2.0 * volume.atan2(base);
    }
    angle.abs() / (2.0 * std::f64::consts::TAU)
}

fn inside_triangle(p: DVec3, [a, b, c]: [DVec3; 3], n: DVec3) -> bool {
    let left = |a: DVec3, b: DVec3| (b - a).cross(p - a).dot(n) >= 0.0;
    left(a, b) && left(b, c) && left(c, a)
}

fn segment_distance_squared(p: DVec3, [a, b]: [DVec3; 2]) -> f64 {
    let d = b - a;
    let fraction = ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0);
    p.distance_squared(a + d * fraction)
}

fn triangle_distance_squared(p: DVec3, [a, b, c]: [DVec3; 3], n: DVec3) -> f64 {
    let depth = n.dot(p - a);
    if inside_triangle(p - depth * n, [a, b, c], n) {
        depth * depth
    } else {
        segment_distance_squared(p, [a, b])
            .min(segment_distance_squared(p, [b, c]))
            .min(segment_distance_squared(p, [c, a]))
    }
}
