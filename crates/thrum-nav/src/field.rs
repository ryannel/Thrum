//! Steps 2 and 3: walkable open spans, their joins, and the pull back from edges.

use crate::{
    agent::Grid,
    raster::{Mark, Marked, RawSpan, Removal},
};

pub(crate) const NONE: u32 = u32::MAX;
/// A span that is no gate's ground.
pub(crate) const NO_GATE: u16 = u16::MAX;

/// Column offsets of the four directions: -x, +z, +x, -z.
pub(crate) const DX: [i32; 4] = [-1, 0, 1, 0];
pub(crate) const DZ: [i32; 4] = [0, 1, 0, -1];

/// The open space above one walkable solid span.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Span {
    pub(crate) floor: i32,
    pub(crate) ceiling: i32,
    /// Index of the joined span in each direction, or `NONE`.
    pub(crate) con: [u32; 4],
    /// Region, or zero once the span is pulled back from an edge.
    pub(crate) region: u32,
    pub(crate) open: bool,
    /// Nav area of the ground.
    pub(crate) area: u8,
    /// Nav gate whose ground this is, or `NO_GATE`.
    pub(crate) gate: u16,
}

impl Span {
    /// What a polygon over the span carries: its nav area and its nav gate.
    /// Regions never join spans whose keys differ.
    pub(crate) fn key(&self) -> (u8, u16) {
        (self.area, self.gate)
    }
}

/// Walkable open spans of a tile's padded bounds, column by column.
#[derive(Default)]
pub(crate) struct Field {
    pub(crate) width: i32,
    /// First span and span count of each column, x varying fastest.
    pub(crate) cells: Vec<[u32; 2]>,
    pub(crate) spans: Vec<Span>,
    solids: Vec<RawSpan>,
    /// The raw spans, column by column, and where each column ends.
    ordered: Vec<RawSpan>,
    ends: Vec<u32>,
    dist: Vec<u16>,
}

impl Field {
    pub(crate) fn column(&self, x: i32, z: i32) -> std::ops::Range<usize> {
        let [first, count] = self.cells[index(z * self.width + x)];
        let first = first as usize;
        first..first + count as usize
    }

    /// Merge raw spans into solid columns and keep the open space above each
    /// walkable solid span that fits the body.
    pub(crate) fn build(
        &mut self,
        grid: &Grid,
        origin: [i32; 2],
        raw: &[RawSpan],
        removals: &[Removal],
    ) {
        let w = grid.width;
        self.width = w;
        self.order(raw);
        self.merge(grid.climb);
        self.cells.clear();
        self.cells.resize(index(w * w), [0, 0]);
        self.spans.clear();
        let mut solid = 0;
        for column in 0..w * w {
            let first = self.spans.len();
            let (x, z) = (column % w + origin[0], column / w + origin[1]);
            while solid < self.solids.len() && self.solids[solid].column == column.cast_unsigned() {
                let span = self.solids[solid];
                let ceiling = self
                    .solids
                    .get(solid + 1)
                    .filter(|next| next.column == span.column)
                    .map_or(i32::MAX, |next| next.min);
                let removed = removals.iter().any(|r| {
                    (r.x[0]..r.x[1]).contains(&x)
                        && (r.z[0]..r.z[1]).contains(&z)
                        && (r.y[0]..=r.y[1]).contains(&span.max)
                });
                if span.walkable
                    && !removed
                    && i64::from(ceiling) - i64::from(span.max) >= i64::from(grid.height)
                {
                    self.spans.push(Span {
                        floor: span.max,
                        ceiling,
                        con: [NONE; 4],
                        region: 0,
                        open: true,
                        area: span.area,
                        gate: NO_GATE,
                    });
                }
                solid += 1;
            }
            self.cells[index(column)] = [count(first), count(self.spans.len() - first)];
        }
        self.connect(grid);
    }

    /// Put the raw spans in order. A finely modelled wall has a great many and a
    /// column has few, so each is put with its column and only those are compared.
    fn order(&mut self, raw: &[RawSpan]) {
        self.ends.clear();
        self.ends.resize(index(self.width * self.width) + 1, 0);
        for span in raw {
            self.ends[span.column as usize + 1] += 1;
        }
        let mut end = 0;
        for many in &mut self.ends {
            end += *many;
            *many = end;
        }
        self.ordered.clear();
        self.ordered.extend_from_slice(raw);
        for span in raw {
            // Where the column before ends is where this one has filled up to.
            let next = &mut self.ends[span.column as usize];
            self.ordered[*next as usize] = *span;
            *next += 1;
        }
        let mut start = 0;
        for &end in &self.ends[..self.ends.len() - 1] {
            self.ordered[start..end as usize].sort_unstable();
            start = end as usize;
        }
    }

    /// Overlapping or touching spans of a column become one. It is walkable
    /// when a walkable member's top is within a step of the merged top.
    fn merge(&mut self, climb: i32) {
        let raw = &self.ordered;
        self.solids.clear();
        let mut start = 0;
        while start < raw.len() {
            let column = raw[start].column;
            let mut end = start + 1;
            let mut max = raw[start].max;
            while end < raw.len() && raw[end].column == column && raw[end].min <= max {
                max = max.max(raw[end].max);
                end += 1;
            }
            let members = &raw[start..end];
            // The ground on top takes the area of the highest walkable
            // member within a step of the top, the larger area on a tie.
            let top = members
                .iter()
                .filter(|s| s.walkable && s.max >= max.saturating_sub(climb))
                .max_by_key(|s| (s.max, s.area));
            self.solids.push(RawSpan {
                column,
                min: raw[start].min,
                max,
                walkable: top.is_some(),
                area: top.map_or(0, |s| s.area),
            });
            start = end;
        }
    }

    /// Join neighbours whose floors differ by no more than the step when the
    /// lower ceiling is the body's height above the lower floor, lifted by the
    /// whole step height unless the floors are level.
    fn connect(&mut self, grid: &Grid) {
        let w = self.width;
        for z in 0..w {
            for x in 0..w {
                for i in self.column(x, z) {
                    let span = self.spans[i];
                    for dir in 0..4 {
                        let (nx, nz) = (x + DX[dir], z + DZ[dir]);
                        if !(0..w).contains(&nx) || !(0..w).contains(&nz) {
                            continue;
                        }
                        let found = self.column(nx, nz).find(|&j| {
                            let other = self.spans[j];
                            let lower = span.floor.min(other.floor);
                            let lift = if span.floor == other.floor {
                                0
                            } else {
                                grid.lift
                            };
                            (span.floor - other.floor).abs() <= grid.climb
                                && i64::from(span.ceiling.min(other.ceiling))
                                    - (i64::from(lower) + i64::from(lift))
                                    >= i64::from(grid.height)
                        });
                        self.spans[i].con[dir] = found.map_or(NONE, count);
                    }
                }
            }
        }
    }

    /// Give the spans each area box and nav gate reaches its area or its
    /// gate, area boxes first and each in the tile input's order. A gate's
    /// ground keeps the area it has without the gate.
    pub(crate) fn mark(&mut self, origin: [i32; 2], marks: &[Mark]) {
        let w = self.width;
        let ordered = marks
            .iter()
            .filter(|m| matches!(m.what, Marked::Area(_)))
            .chain(marks.iter().filter(|m| matches!(m.what, Marked::Gate(_))));
        for mark in ordered {
            let x0 = (mark.x[0] - origin[0]).max(0);
            let x1 = (mark.x[1] - origin[0]).min(w);
            let z0 = (mark.z[0] - origin[1]).max(0);
            let z1 = (mark.z[1] - origin[1]).min(w);
            for z in z0..z1 {
                for x in x0..x1 {
                    for i in self.column(x, z) {
                        let span = &mut self.spans[i];
                        if !(mark.y[0]..=mark.y[1]).contains(&span.floor) {
                            continue;
                        }
                        match mark.what {
                            Marked::Area(area) => span.area = area,
                            Marked::Gate(gate) => span.gate = gate,
                        }
                    }
                }
            }
        }
    }

    /// Pull the walkable area back by the radius with a chamfer distance
    /// field: two for a side step and three for a diagonal one.
    pub(crate) fn erode(&mut self, radius: i32) {
        let w = self.width;
        self.dist.clear();
        self.dist.extend(self.spans.iter().map(|span| {
            if span.con.contains(&NONE) {
                0
            } else {
                u16::MAX
            }
        }));
        let step = |dist: &mut [u16], i: usize, j: usize, cost: u16| {
            let next = dist[j].saturating_add(cost);
            if next < dist[i] {
                dist[i] = next;
            }
        };
        let forward = [(0, 3, 2), (3, 2, 2)];
        let backward = [(2, 1, 2), (1, 0, 2)];
        for z in 0..w {
            for x in 0..w {
                for i in self.column(x, z) {
                    self.relax(i, forward, &mut |d, a, b, c| step(d, a, b, c));
                }
            }
        }
        for z in (0..w).rev() {
            for x in (0..w).rev() {
                for i in self.column(x, z) {
                    self.relax(i, backward, &mut |d, a, b, c| step(d, a, b, c));
                }
            }
        }
        let threshold = u16::try_from(radius * 2).unwrap_or(u16::MAX);
        for (span, dist) in self.spans.iter_mut().zip(&self.dist) {
            if *dist < threshold {
                span.open = false;
            }
        }
    }

    fn relax(
        &mut self,
        i: usize,
        pairs: [(usize, usize, u16); 2],
        step: &mut impl FnMut(&mut [u16], usize, usize, u16),
    ) {
        for (dir, diagonal, cost) in pairs {
            let con = self.spans[i].con[dir];
            if con == NONE {
                continue;
            }
            let a = con as usize;
            step(&mut self.dist, i, a, cost);
            let next = self.spans[a].con[diagonal];
            if next != NONE {
                step(&mut self.dist, i, next as usize, cost + 1);
            }
        }
    }
}

pub(crate) fn index(value: i32) -> usize {
    usize::try_from(value).unwrap_or_else(|_| unreachable!("a nonnegative index"))
}

pub(crate) fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or_else(|_| unreachable!("a span count within u32"))
}
