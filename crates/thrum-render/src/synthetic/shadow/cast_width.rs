//! Conservative inscribed diameters for the Sun caster size rule.

use glam::DVec3;

use super::super::mesh_arena::MeshVertex;

/// A sampled interior point gives a lower bound: no ball centred there can
/// cross the nearest triangle. Search at registration, independently of the Sun.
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
            let rim: Vec<_> = edges
                .iter()
                .filter(|edge| edge.net != 0)
                .map(|edge| (edge.ends, f64::from(edge.net)))
                .collect();
            return inward(open_diameter(&surface, &rim, centre, span));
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
                && !surface.crossings(point).0.is_multiple_of(2)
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

/// One edge of a mesh whose equal corners count as one, as its first triangle runs along it.
struct Edge {
    ends: [DVec3; 2],
    /// How many triangles share it.
    sides: u32,
    /// Those that run along it, less those that run back.
    net: i32,
}

/// The sides of a mesh's triangles. Sorted, those of one edge stand together, which costs far less than looking
/// each edge up by its corners' positions.
struct Edges {
    /// Each vertex's place in the order of positions. Vertices in one position share it.
    corners: Vec<u32>,
    /// The two corners, then where in the index list the side starts, then whether it runs from the lower corner.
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
            self.sides
                .push(edge | u128::from(start) << 1 | u128::from(a < b));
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
            let forward = side & 1 == 1;
            if let (Some((edge, along)), Some(shared)) = (last, edges.last_mut())
                && edge == side >> 64
            {
                shared.sides += 1;
                shared.net += if along == forward { 1 } else { -1 };
                continue;
            }
            let start = (side >> 1 & u128::from(u32::MAX)) as u32;
            edges.push(Edge {
                ends: ends(start).map(|at| points[indices[at] as usize]),
                sides: 1,
                net: 1,
            });
            last = Some((side >> 64, forward));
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

    /// How many triangles a ray from `point` meets, and how many more it leaves by their front than enters.
    fn crossings(&self, point: DVec3) -> (u32, i32) {
        let axis = RAY.normalize();
        let (mut met, mut net) = (0, 0);
        for (index, &(centre, radius)) in self.runs.iter().enumerate() {
            let to = centre - point;
            let ahead = to.dot(axis);
            if ahead < -radius
                || to.length_squared() - ahead * ahead
                    > radius * radius + 1e-9 * to.length_squared()
            {
                continue;
            }
            for &triangle in self.run(index) {
                let side = crossing(point, axis, triangle);
                met += side.unsigned_abs();
                net += side;
            }
        }
        (met, net)
    }
}

/// 1 where the ray from `point` along `axis` leaves by the triangle's front, -1 where it enters by it, and 0 where
/// it misses.
fn crossing(point: DVec3, axis: DVec3, ([a, b, c], normal): Triangle) -> i32 {
    let divisor = normal.dot(axis);
    if divisor.abs() <= 1e-10 {
        return 0;
    }
    let ray = normal.dot(a - point) / divisor;
    if ray > 0.0 && inside_triangle(point + ray * axis, [a, b, c], normal) {
        if divisor > 0.0 { 1 } else { -1 }
    } else {
        0
    }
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

/// The width of a curved surface with a gap in it: the largest ball found on its
/// inside, where the surface covers more than half of the directions. That
/// ball counts when the surface covers nine tenths of them, so a crack or an open
/// tube end changes nothing. A surface that wraps around nothing that closely,
/// like a cup or a bent sheet, is as wide as the middle side of its box: it
/// casts by its face, not by its thickness.
fn open_diameter(
    surface: &Surface<'_>,
    rim: &[([DVec3; 2], f64)],
    centre: DVec3,
    span: DVec3,
) -> f64 {
    let (mut best, mut best_cover) = (0.0_f64, 0.0);
    let searched = OPEN_SEARCH / surface.triangles.len().max(1);
    for point in samples(centre, span).take(searched.max(1)) {
        if let Some(radius_squared) = surface.clearance_squared(point, best * best) {
            let cover = coverage(point, surface, rim);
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

/// How much of the sphere around `point` the surface covers, counting each triangle by its facing: one inside a
/// closed surface, and nothing outside it.
///
/// A surface covers what any other with its rim covers, but for whole spheres. So a fan over the rim gives the
/// fraction from a few edges, and a ray counts the whole spheres. Loose cards have more rim than surface, and are
/// added up one by one.
fn coverage(point: DVec3, surface: &Surface<'_>, rim: &[([DVec3; 2], f64)]) -> f64 {
    let sphere = 2.0 * std::f64::consts::TAU;
    let Some(&([apex, _], _)) = rim
        .first()
        .filter(|_| 2 * rim.len() < surface.triangles.len())
    else {
        let mut angle = 0.0;
        for &(triangle, _) in surface.triangles {
            angle += solid_angle(point, triangle);
        }
        return angle.abs() / sphere;
    };
    let axis = RAY.normalize();
    let mut angle = 0.0;
    let mut through = 0.0;
    for &([a, b], times) in rim {
        let normal = (a - apex).cross(b - apex);
        if normal.length_squared() == 0.0 {
            continue;
        }
        angle += times * solid_angle(point, [apex, a, b]);
        through += times * f64::from(crossing(point, axis, ([apex, a, b], normal.normalize())));
    }
    (angle / sphere + f64::from(surface.crossings(point).1) - through).abs()
}

/// The part of the sphere around `point` a triangle covers, less than nothing when it shows its front (van Oosterom
/// and Strackee).
fn solid_angle(point: DVec3, [a, b, c]: [DVec3; 3]) -> f64 {
    let (a, b, c) = (a - point, b - point, c - point);
    let (la, lb, lc) = (a.length(), b.length(), c.length());
    let volume = a.dot(b.cross(c));
    let base = la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb;
    2.0 * volume.atan2(base)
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
