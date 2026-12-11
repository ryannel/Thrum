//! Step 5: turn outlines into convex polygons with a height for each corner.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    TILE_CELLS,
    contour::{Contours, Vertex},
    region::BORDER_REGION,
    tile::{MAX_VERTS, NO_NEIGHBOR, PORTAL, Polygon},
};

const NULL: u16 = u16::MAX;

#[derive(Default)]
pub(crate) struct PolyBuilder {
    lookup: BTreeMap<(i32, i32), Vec<u16>>,
    indices: Vec<usize>,
    removable: Vec<bool>,
    triangles: Vec<[usize; 3]>,
    polys: Vec<[u16; MAX_VERTS]>,
    /// Vertex pairs of contour edges that face the padded border.
    border_edges: BTreeSet<(u16, u16)>,
}

/// Vertices are tile-local x and z cells and global vertical cells.
pub(crate) struct PolyMesh {
    pub(crate) vertices: Vec<[i32; 3]>,
    pub(crate) polygons: Vec<Polygon>,
}

impl PolyBuilder {
    pub(crate) fn build(&mut self, contours: &Contours, border: i32, out: &mut PolyMesh) {
        self.lookup.clear();
        self.border_edges.clear();
        out.vertices.clear();
        out.polygons.clear();
        let mut start = 0;
        for (&end, &key) in contours.ends.iter().zip(&contours.keys) {
            let source = &contours.vertices[start..end];
            let contour: Vec<[i32; 3]> = source
                .iter()
                .map(|v: &Vertex| [v.x - border, v.y, v.z - border])
                .collect();
            start = end;
            if let Some(ids) = self.contour(&contour, key, out) {
                for (i, vertex) in source.iter().enumerate() {
                    if vertex.r & BORDER_REGION != 0 {
                        let (a, b) = (ids[i], ids[(i + 1) % ids.len()]);
                        self.border_edges.insert((a.min(b), a.max(b)));
                    }
                }
            }
        }
        adjacency(&mut out.polygons);
        portals(&out.vertices, &mut out.polygons, &self.border_edges);
    }

    fn contour(
        &mut self,
        contour: &[[i32; 3]],
        (area, gate): (u8, u16),
        out: &mut PolyMesh,
    ) -> Option<Vec<u16>> {
        self.triangles.clear();
        if !self.triangulate(contour) {
            return None;
        }
        let ids: Vec<u16> = contour
            .iter()
            .map(|&v| add_vertex(&mut self.lookup, &mut out.vertices, v))
            .collect();
        self.polys.clear();
        for t in &self.triangles {
            let [a, b, c] = t.map(|i| ids[i]);
            if a != b && a != c && b != c {
                let mut poly = [NULL; MAX_VERTS];
                poly[..3].copy_from_slice(&[a, b, c]);
                self.polys.push(poly);
            }
        }
        merge(&mut self.polys, &out.vertices);
        for poly in &self.polys {
            let count = poly.iter().take_while(|&&v| v != NULL).count();
            let mut polygon = Polygon {
                vertices: [0; MAX_VERTS],
                neighbors: [NO_NEIGHBOR; MAX_VERTS],
                count: u8::try_from(count).unwrap_or_else(|_| unreachable!("at most six")),
                area,
                gate: (gate != crate::field::NO_GATE).then_some(gate),
            };
            polygon.vertices[..count].copy_from_slice(&poly[..count]);
            out.polygons.push(polygon);
        }
        Some(ids)
    }

    /// Ear clipping that removes the shortest valid ear first.
    fn triangulate(&mut self, verts: &[[i32; 3]]) -> bool {
        let mut count = verts.len();
        self.indices.clear();
        self.indices.extend(0..count);
        self.removable.clear();
        self.removable.resize(count, false);
        for i in 0..count {
            let i2 = next(next(i, count), count);
            self.removable[next(i, count)] = diagonal(i, i2, verts, &self.indices, false);
        }
        while count > 3 {
            let mut best = None;
            for i in 0..count {
                let i1 = next(i, count);
                if self.removable[i1] {
                    let length = span(verts, self.indices[i], self.indices[next(i1, count)]);
                    if best.is_none_or(|(_, b)| length < b) {
                        best = Some((i, length));
                    }
                }
            }
            if best.is_none() {
                for i in 0..count {
                    let i2 = next(next(i, count), count);
                    if diagonal(i, i2, verts, &self.indices, true) {
                        let length = span(verts, self.indices[i], self.indices[next(i2, count)]);
                        if best.is_none_or(|(_, b)| length < b) {
                            best = Some((i, length));
                        }
                    }
                }
            }
            let Some((i, _)) = best else {
                return false;
            };
            let i1 = next(i, count);
            let i2 = next(i1, count);
            self.triangles
                .push([self.indices[i], self.indices[i1], self.indices[i2]]);
            count -= 1;
            self.indices.remove(i1);
            self.removable.remove(i1);
            let i1 = if i1 >= count { 0 } else { i1 };
            let i = prev(i1, count);
            self.removable[i] = diagonal(prev(i, count), i1, verts, &self.indices, false);
            self.removable[i1] = diagonal(i, next(i1, count), verts, &self.indices, false);
        }
        self.triangles
            .push([self.indices[0], self.indices[1], self.indices[2]]);
        true
    }
}

fn add_vertex(
    lookup: &mut BTreeMap<(i32, i32), Vec<u16>>,
    vertices: &mut Vec<[i32; 3]>,
    v: [i32; 3],
) -> u16 {
    let bucket = lookup.entry((v[0], v[2])).or_default();
    if let Some(&found) = bucket
        .iter()
        .find(|&&i| (vertices[i as usize][1] - v[1]).abs() <= 2)
    {
        return found;
    }
    let id = u16::try_from(vertices.len()).unwrap_or(NULL);
    vertices.push(v);
    bucket.push(id);
    id
}

fn next(i: usize, n: usize) -> usize {
    if i + 1 >= n { 0 } else { i + 1 }
}

fn prev(i: usize, n: usize) -> usize {
    if i == 0 { n - 1 } else { i - 1 }
}

fn span(verts: &[[i32; 3]], a: usize, b: usize) -> i64 {
    let dx = i64::from(verts[b][0] - verts[a][0]);
    let dz = i64::from(verts[b][2] - verts[a][2]);
    dx * dx + dz * dz
}

fn area2(a: [i32; 3], b: [i32; 3], c: [i32; 3]) -> i64 {
    i64::from(b[0] - a[0]) * i64::from(c[2] - a[2])
        - i64::from(c[0] - a[0]) * i64::from(b[2] - a[2])
}

fn left(a: [i32; 3], b: [i32; 3], c: [i32; 3]) -> bool {
    area2(a, b, c) < 0
}

fn left_on(a: [i32; 3], b: [i32; 3], c: [i32; 3]) -> bool {
    area2(a, b, c) <= 0
}

fn collinear(a: [i32; 3], b: [i32; 3], c: [i32; 3]) -> bool {
    area2(a, b, c) == 0
}

fn intersect_prop(a: [i32; 3], b: [i32; 3], c: [i32; 3], d: [i32; 3]) -> bool {
    if collinear(a, b, c) || collinear(a, b, d) || collinear(c, d, a) || collinear(c, d, b) {
        return false;
    }
    (left(a, b, c) != left(a, b, d)) && (left(c, d, a) != left(c, d, b))
}

fn between(a: [i32; 3], b: [i32; 3], c: [i32; 3]) -> bool {
    if !collinear(a, b, c) {
        return false;
    }
    let axis = if a[0] == b[0] { 2 } else { 0 };
    (a[axis] <= c[axis] && c[axis] <= b[axis]) || (a[axis] >= c[axis] && c[axis] >= b[axis])
}

fn intersect(a: [i32; 3], b: [i32; 3], c: [i32; 3], d: [i32; 3]) -> bool {
    intersect_prop(a, b, c, d)
        || between(a, b, c)
        || between(a, b, d)
        || between(c, d, a)
        || between(c, d, b)
}

fn same(a: [i32; 3], b: [i32; 3]) -> bool {
    a[0] == b[0] && a[2] == b[2]
}

fn diagonalie(i: usize, j: usize, verts: &[[i32; 3]], indices: &[usize], loose: bool) -> bool {
    let n = indices.len();
    let (d0, d1) = (verts[indices[i]], verts[indices[j]]);
    for k in 0..n {
        let k1 = next(k, n);
        if k == i || k1 == i || k == j || k1 == j {
            continue;
        }
        let (p0, p1) = (verts[indices[k]], verts[indices[k1]]);
        if same(d0, p0) || same(d1, p0) || same(d0, p1) || same(d1, p1) {
            continue;
        }
        let crosses = if loose {
            intersect_prop(d0, d1, p0, p1)
        } else {
            intersect(d0, d1, p0, p1)
        };
        if crosses {
            return false;
        }
    }
    true
}

fn in_cone(i: usize, j: usize, verts: &[[i32; 3]], indices: &[usize], loose: bool) -> bool {
    let n = indices.len();
    let pi = verts[indices[i]];
    let pj = verts[indices[j]];
    let pi1 = verts[indices[next(i, n)]];
    let pin1 = verts[indices[prev(i, n)]];
    let test = if loose { left_on } else { left };
    if left_on(pin1, pi, pi1) {
        return test(pi, pj, pin1) && test(pj, pi, pi1);
    }
    !(left_on(pi, pj, pi1) && left_on(pj, pi, pin1))
}

fn diagonal(i: usize, j: usize, verts: &[[i32; 3]], indices: &[usize], loose: bool) -> bool {
    in_cone(i, j, verts, indices, loose) && diagonalie(i, j, verts, indices, loose)
}

fn vertex_count(poly: &[u16; MAX_VERTS]) -> usize {
    poly.iter().take_while(|&&v| v != NULL).count()
}

fn uleft(a: [i32; 3], b: [i32; 3], c: [i32; 3]) -> bool {
    area2(a, b, c) < 0
}

/// The squared length of the shared edge if the two merge into a convex polygon.
fn merge_value(
    a: &[u16; MAX_VERTS],
    b: &[u16; MAX_VERTS],
    verts: &[[i32; 3]],
) -> Option<(i64, usize, usize)> {
    let (na, nb) = (vertex_count(a), vertex_count(b));
    if na + nb - 2 > MAX_VERTS {
        return None;
    }
    let edge = |p: &[u16; MAX_VERTS], count: usize, i: usize| {
        let (x, y) = (p[i], p[(i + 1) % count]);
        (x.min(y), x.max(y))
    };
    let (ea, eb) = (0..na).find_map(|i| {
        let e = edge(a, na, i);
        (0..nb).find(|&j| edge(b, nb, j) == e).map(|j| (i, j))
    })?;
    let v = |i: u16| verts[i as usize];
    if !uleft(v(a[(ea + na - 1) % na]), v(a[ea]), v(b[(eb + 2) % nb])) {
        return None;
    }
    if !uleft(v(b[(eb + nb - 1) % nb]), v(b[eb]), v(a[(ea + 2) % na])) {
        return None;
    }
    let (p, q) = (v(a[ea]), v(a[(ea + 1) % na]));
    let (dx, dz) = (i64::from(p[0] - q[0]), i64::from(p[2] - q[2]));
    Some((dx * dx + dz * dz, ea, eb))
}

fn merge(polys: &mut Vec<[u16; MAX_VERTS]>, verts: &[[i32; 3]]) {
    loop {
        let mut best: Option<(i64, usize, usize, usize, usize)> = None;
        for j in 0..polys.len() {
            for k in j + 1..polys.len() {
                if let Some((value, ea, eb)) = merge_value(&polys[j], &polys[k], verts)
                    && best.is_none_or(|b| value > b.0)
                {
                    best = Some((value, j, k, ea, eb));
                }
            }
        }
        let Some((_, pa, pb, ea, eb)) = best else {
            return;
        };
        let (a, b) = (polys[pa], polys[pb]);
        let (na, nb) = (vertex_count(&a), vertex_count(&b));
        let mut merged = [NULL; MAX_VERTS];
        let mut count = 0;
        for i in 0..na - 1 {
            merged[count] = a[(ea + 1 + i) % na];
            count += 1;
        }
        for i in 0..nb - 1 {
            merged[count] = b[(eb + 1 + i) % nb];
            count += 1;
        }
        polys[pa] = merged;
        polys.swap_remove(pb);
    }
}

fn adjacency(polygons: &mut [Polygon]) {
    let mut edges: BTreeMap<(u16, u16), Vec<(usize, usize)>> = BTreeMap::new();
    for (p, polygon) in polygons.iter().enumerate() {
        let count = usize::from(polygon.count);
        for e in 0..count {
            let (a, b) = (polygon.vertices[e], polygon.vertices[(e + 1) % count]);
            edges.entry((a.min(b), a.max(b))).or_default().push((p, e));
        }
    }
    for owners in edges.values() {
        if let [(p, e), (q, f)] = owners[..] {
            polygons[p].neighbors[e] = u16::try_from(q).unwrap_or(NO_NEIGHBOR);
            polygons[q].neighbors[f] = u16::try_from(p).unwrap_or(NO_NEIGHBOR);
        }
    }
}

/// Mark outer edges that face the padded border along a side of the tile's
/// square as portals.
fn portals(vertices: &[[i32; 3]], polygons: &mut [Polygon], border_edges: &BTreeSet<(u16, u16)>) {
    for polygon in polygons {
        let count = usize::from(polygon.count);
        for e in 0..count {
            let (ia, ib) = (polygon.vertices[e], polygon.vertices[(e + 1) % count]);
            if polygon.neighbors[e] != NO_NEIGHBOR
                || !border_edges.contains(&(ia.min(ib), ia.max(ib)))
            {
                continue;
            }
            let a = vertices[polygon.vertices[e] as usize];
            let b = vertices[polygon.vertices[(e + 1) % count] as usize];
            let side = if a[0] == 0 && b[0] == 0 {
                Some(0)
            } else if a[2] == TILE_CELLS && b[2] == TILE_CELLS {
                Some(1)
            } else if a[0] == TILE_CELLS && b[0] == TILE_CELLS {
                Some(2)
            } else if a[2] == 0 && b[2] == 0 {
                Some(3)
            } else {
                None
            };
            if let Some(side) = side {
                polygon.neighbors[e] = PORTAL | side;
            }
        }
    }
}
