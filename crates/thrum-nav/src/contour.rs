//! Step 4, second half: trace each region's outline and simplify it.

use thrum_core::profile::Number;

use crate::{
    field::{DX, DZ, Field, NONE},
    n,
    region::BORDER_REGION,
};

const REGION_MASK: u32 = 0xffff;
const BORDER_VERTEX: u32 = 0x1_0000;
/// The span beyond the edge has another nav area or nav gate.
const AREA_BORDER: u32 = 0x2_0000;

/// A contour vertex: x and z in field cells, y in global vertical cells, and
/// the region beyond the edge that starts at it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Vertex {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) z: i32,
    pub(crate) r: u32,
}

#[derive(Default)]
pub(crate) struct Contours {
    flags: Vec<u8>,
    raw: Vec<Vertex>,
    /// Simplified vertices, with the index of the raw vertex each came from.
    simple: Vec<(Vertex, usize)>,
    /// Every contour's vertices, one after another.
    pub(crate) vertices: Vec<Vertex>,
    /// End of each contour in `vertices`.
    pub(crate) ends: Vec<usize>,
    /// Each contour's nav area and nav gate, from its region's spans.
    pub(crate) keys: Vec<(u8, u16)>,
}

impl Contours {
    pub(crate) fn build(&mut self, field: &Field, border: i32, max_error: Number) {
        let w = field.width;
        self.vertices.clear();
        self.ends.clear();
        self.keys.clear();
        self.flags.clear();
        self.flags.resize(field.spans.len(), 0);
        for z in 0..w {
            for x in 0..w {
                for i in field.column(x, z) {
                    let span = field.spans[i];
                    if span.region == 0 || span.region & BORDER_REGION != 0 {
                        continue;
                    }
                    let mut same = 0u8;
                    for dir in 0..4 {
                        let con = span.con[dir];
                        if con != NONE && field.spans[con as usize].region == span.region {
                            same |= 1 << dir;
                        }
                    }
                    let flags = same ^ 0xf;
                    self.flags[i] = if flags == 0xf { 0 } else { flags };
                }
            }
        }
        for z in 0..w {
            for x in 0..w {
                for i in field.column(x, z) {
                    if self.flags[i] == 0 {
                        continue;
                    }
                    let key = field.spans[i].key();
                    self.walk(field, x, z, i);
                    self.simplify(max_error, [border, w - border]);
                    self.simple
                        .dedup_by(|b, a| a.0.x == b.0.x && a.0.z == b.0.z);
                    while self.simple.len() > 1 {
                        let (first, last) =
                            (self.simple[0].0, self.simple[self.simple.len() - 1].0);
                        if first.x == last.x && first.z == last.z {
                            self.simple.pop();
                        } else {
                            break;
                        }
                    }
                    if self.simple.len() >= 3 {
                        self.vertices.extend(self.simple.iter().map(|(v, _)| *v));
                        self.ends.push(self.vertices.len());
                        self.keys.push(key);
                    }
                }
            }
        }
    }

    fn walk(&mut self, field: &Field, mut x: i32, mut z: i32, mut i: usize) {
        self.raw.clear();
        let mut dir = 0;
        while self.flags[i] & (1 << dir) == 0 {
            dir += 1;
        }
        let (start, start_dir) = (i, dir);
        for _ in 0..40_000 {
            if self.flags[i] & (1 << dir) != 0 {
                let (y, border) = corner_height(field, i, dir);
                let (mut px, mut pz) = (x, z);
                match dir {
                    0 => pz += 1,
                    1 => {
                        px += 1;
                        pz += 1;
                    }
                    2 => px += 1,
                    _ => {}
                }
                let con = field.spans[i].con[dir];
                let mut r = if con == NONE {
                    0
                } else {
                    let beyond = field.spans[con as usize];
                    let region = beyond.region;
                    if region != 0 && beyond.key() != field.spans[i].key() {
                        region | AREA_BORDER
                    } else {
                        region
                    }
                };
                if border {
                    r |= BORDER_VERTEX;
                }
                self.raw.push(Vertex { x: px, y, z: pz, r });
                self.flags[i] &= !(1 << dir);
                dir = (dir + 1) & 3;
            } else {
                let con = field.spans[i].con[dir];
                if con == NONE {
                    return;
                }
                x += DX[dir];
                z += DZ[dir];
                i = con as usize;
                dir = (dir + 3) & 3;
            }
            if i == start && dir == start_dir {
                break;
            }
        }
    }

    /// Keep the raw points that stray from each simplified edge by more than
    /// `max_error`. An outer edge whose ends lie on one side of the tile is
    /// kept off that side, so it is never taken for a portal.
    fn simplify(&mut self, max_error: Number, sides: [i32; 2]) {
        let raw = &self.raw;
        let count = raw.len();
        self.simple.clear();
        if count == 0 {
            return;
        }
        if raw.iter().any(|v| v.r & REGION_MASK != 0) {
            for i in 0..count {
                let next = (i + 1) % count;
                let regions = raw[i].r & REGION_MASK != raw[next].r & REGION_MASK;
                let areas = raw[i].r & AREA_BORDER != raw[next].r & AREA_BORDER;
                if regions || areas {
                    self.simple.push((raw[i], i));
                }
            }
        }
        if self.simple.is_empty() {
            let mut low = 0;
            let mut high = 0;
            for (i, v) in raw.iter().enumerate() {
                if (v.x, v.z) < (raw[low].x, raw[low].z) {
                    low = i;
                }
                if (v.x, v.z) > (raw[high].x, raw[high].z) {
                    high = i;
                }
            }
            self.simple.push((raw[low], low));
            self.simple.push((raw[high], high));
        }
        let limit = max_error * max_error;
        let mut i = 0;
        while i < self.simple.len() {
            let next = (i + 1) % self.simple.len();
            let (mut a, ai) = self.simple[i];
            let (mut b, bi) = self.simple[next];
            // Walk each segment in one order so both sides of it agree.
            let (step, mut c, end) = if (b.x, b.z) > (a.x, a.z) {
                (1, (ai + 1) % count, bi)
            } else {
                std::mem::swap(&mut a, &mut b);
                (count - 1, (bi + count - 1) % count, ai)
            };
            let mut worst = Number::ZERO;
            let mut worst_index = None;
            // Only outer edges and edges between nav areas or gates are tessellated.
            if raw[c].r & REGION_MASK == 0 || raw[c].r & AREA_BORDER != 0 {
                while c != end {
                    let d = distance_to_segment(raw[c], a, b);
                    if d > worst {
                        worst = d;
                        worst_index = Some(c);
                    }
                    c = (c + step) % count;
                }
            }
            let on_side = sides
                .iter()
                .any(|&s| (a.x == s && b.x == s) || (a.z == s && b.z == s));
            match worst_index {
                Some(index) if worst > limit || on_side => {
                    self.simple.insert(i + 1, (raw[index], index));
                }
                _ => i += 1,
            }
        }
        for (vertex, index) in &mut self.simple {
            let next = (*index + 1) % count;
            vertex.r = (raw[next].r & REGION_MASK) | (raw[*index].r & BORDER_VERTEX);
        }
    }
}

/// The highest floor around a corner, and whether the corner lies on the
/// padded border's edge between two cells of one region.
fn corner_height(field: &Field, i: usize, dir: usize) -> (i32, bool) {
    let next_dir = (dir + 1) & 3;
    let spans = &field.spans;
    let mut height = spans[i].floor;
    let mut regions = [0u32; 4];
    regions[0] = spans[i].region;
    let a = spans[i].con[dir];
    if a != NONE {
        let a = a as usize;
        height = height.max(spans[a].floor);
        regions[1] = spans[a].region;
        let b = spans[a].con[next_dir];
        if b != NONE {
            height = height.max(spans[b as usize].floor);
            regions[2] = spans[b as usize].region;
        }
    }
    let a = spans[i].con[next_dir];
    if a != NONE {
        let a = a as usize;
        height = height.max(spans[a].floor);
        regions[3] = spans[a].region;
        let b = spans[a].con[dir];
        if b != NONE {
            height = height.max(spans[b as usize].floor);
            regions[2] = spans[b as usize].region;
        }
    }
    let border = (0..4).any(|j| {
        let [a, b, c, d] = [j, (j + 1) & 3, (j + 2) & 3, (j + 3) & 3].map(|k| regions[k]);
        a & b & BORDER_REGION != 0
            && a == b
            && (c | d) & BORDER_REGION == 0
            && a != 0
            && b != 0
            && c != 0
            && d != 0
    });
    (height, border)
}

fn distance_to_segment(p: Vertex, a: Vertex, b: Vertex) -> Number {
    let (px, pz) = (n(p.x), n(p.z));
    let (ax, az) = (n(a.x), n(a.z));
    let (dx, dz) = (n(b.x) - ax, n(b.z) - az);
    let (ex, ez) = (px - ax, pz - az);
    let length = dx * dx + dz * dz;
    let mut t = dx * ex + dz * ez;
    if length > Number::ZERO {
        t = t / length;
    }
    let t = t.clamp(Number::ZERO, Number::ONE);
    let (fx, fz) = (ax + t * dx - px, az + t * dz - pz);
    fx * fx + fz * fz
}
