//! Step 1: rasterise the tile input into columns of solid spans.

use thrum_core::profile::Number;
use thrum_sim3d::Vector3;

use crate::{agent::Grid, input::Primitive, n};

type Point = [Number; 3];

/// A solid span before columns are merged. Heights are global vertical cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct RawSpan {
    pub(crate) column: u32,
    pub(crate) min: i32,
    pub(crate) max: i32,
    pub(crate) walkable: bool,
    /// Nav area of the ground on top, from the layer the primitive is on.
    pub(crate) area: u8,
}

/// What an area box or a nav gate marks, in global cells: walkable spans of
/// columns from `x` and `z` up to but excluding their ends whose floors lie
/// from `y[0]` through `y[1]`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Mark {
    pub(crate) x: [i32; 2],
    pub(crate) z: [i32; 2],
    pub(crate) y: [i32; 2],
    pub(crate) what: Marked,
}

/// What a mark gives the spans it reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Marked {
    Area(u8),
    Gate(u16),
}

/// A box only navigation sees, in global cells: columns from `x` and `z` up
/// to but excluding their ends, floors from `y[0]` through `y[1]`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Removal {
    pub(crate) x: [i32; 2],
    pub(crate) z: [i32; 2],
    pub(crate) y: [i32; 2],
}

#[derive(Default)]
pub(crate) struct Raster {
    cell: Vec<Point>,
    row: Vec<Point>,
    rest: Vec<Point>,
    row_rest: Vec<Point>,
    clipped: Vec<Point>,
    solid: Vec<RawSpan>,
}

/// Global cell of the field's first column, its width and the agent grid.
#[derive(Clone, Copy)]
pub(crate) struct Frame {
    pub(crate) origin: [i32; 2],
    pub(crate) width: i32,
    pub(crate) grid: Grid,
}

impl Frame {
    fn point(&self, p: Vector3) -> Point {
        [p.x / self.grid.cs, p.y / self.grid.ch, p.z / self.grid.cs]
    }
}

impl Raster {
    pub(crate) fn primitive(
        &mut self,
        frame: Frame,
        primitive: &Primitive,
        out: &mut Vec<RawSpan>,
        removals: &mut Vec<Removal>,
        marks: &mut Vec<Mark>,
    ) {
        let cs = frame.grid.cs;
        let ch = frame.grid.ch;
        let cells = |low: Number, high: Number| {
            let first = (low / cs).floor().to_i32();
            [first, (high / cs).ceil().to_i32()]
        };
        match *primitive {
            Primitive::Triangle(corners, area) => self.triangle(frame, corners, area, out),
            Primitive::Cell([a, b, c, d], area) => {
                self.triangle(frame, [a, b, c], area, out);
                self.triangle(frame, [a, c, d], area, out);
            }
            Primitive::Solid {
                center,
                half_edges,
                area,
            } => {
                self.solid(frame, center, half_edges, area, out);
            }
            Primitive::Area(area_box) => marks.push(Mark {
                x: cells(area_box.min.x, area_box.max.x),
                z: cells(area_box.min.z, area_box.max.z),
                y: [
                    (area_box.min.y / ch).floor().to_i32(),
                    (area_box.max.y / ch).ceil().to_i32(),
                ],
                what: Marked::Area(area_box.area),
            }),
            Primitive::Gate { id, min, max } => {
                // The outline marks every cell it reaches by however little,
                // so a box thinner than a cell marks a strip a cell thick.
                let reach = |low: Number, high: Number| {
                    let [first, end] = cells(low, high);
                    [first, end.max(first.saturating_add(1))]
                };
                marks.push(Mark {
                    x: reach(min.x, max.x),
                    z: reach(min.z, max.z),
                    y: [
                        ((min.y - frame.grid.step) / ch).floor().to_i32(),
                        (max.y / ch).ceil().to_i32(),
                    ],
                    what: Marked::Gate(id),
                });
            }
            Primitive::Removed(nav_box) => {
                removals.push(Removal {
                    x: [
                        (nav_box.min.x / cs).floor().to_i32(),
                        (nav_box.max.x / cs).ceil().to_i32(),
                    ],
                    z: [
                        (nav_box.min.z / cs).floor().to_i32(),
                        (nav_box.max.z / cs).ceil().to_i32(),
                    ],
                    y: [
                        (nav_box.min.y / ch).floor().to_i32(),
                        (nav_box.max.y / ch).ceil().to_i32(),
                    ],
                });
            }
        }
    }

    /// A box is solid: each column it reaches gets one span from its lowest
    /// to its highest point there.
    fn solid(
        &mut self,
        frame: Frame,
        center: Vector3,
        half_edges: [Vector3; 3],
        area: u8,
        out: &mut Vec<RawSpan>,
    ) {
        // Faces as corner bits: -a, +a, -b, +b, -c, +c.
        const FACES: [[usize; 4]; 6] = [
            [0, 2, 6, 4],
            [1, 5, 7, 3],
            [0, 4, 5, 1],
            [2, 3, 7, 6],
            [0, 1, 3, 2],
            [4, 6, 7, 5],
        ];
        let [a, b, c] = half_edges;
        let corner = |i: usize| {
            let sign = |bit: usize, v: Vector3| if i & bit == 0 { v * n(-1) } else { v };
            center + sign(1, a) + sign(2, b) + sign(4, c)
        };
        let mut solid = std::mem::take(&mut self.solid);
        solid.clear();
        for face in FACES {
            let [p, q, r, s] = face.map(corner);
            self.triangle(frame, [p, q, r], area, &mut solid);
            self.triangle(frame, [p, r, s], area, &mut solid);
        }
        solid.sort_unstable();
        let climb = frame.grid.climb;
        let mut start = 0;
        while start < solid.len() {
            let column = solid[start].column;
            let end = start
                + solid[start..]
                    .iter()
                    .take_while(|span| span.column == column)
                    .count();
            let members = &solid[start..end];
            let min = members.iter().map(|s| s.min).min().unwrap_or_default();
            let max = members.iter().map(|s| s.max).max().unwrap_or_default();
            let walkable = members
                .iter()
                .any(|s| s.walkable && s.max >= max.saturating_sub(climb));
            out.push(RawSpan {
                column,
                min,
                max,
                walkable,
                area,
            });
            start = end;
        }
        self.solid = solid;
    }

    /// Rasterise one triangle, clipping it to each column's square.
    pub(crate) fn triangle(
        &mut self,
        frame: Frame,
        corners: [Vector3; 3],
        area: u8,
        out: &mut Vec<RawSpan>,
    ) {
        let walkable = walkable(corners, frame.grid.slope);
        let [ox, oz] = frame.origin;
        let w = frame.width;
        self.clipped.clear();
        self.clipped.extend(corners.map(|c| frame.point(c)));
        let (min_z, max_z) = extent(&self.clipped, 2);
        let (min_x, max_x) = extent(&self.clipped, 0);
        if max_z < n(oz) || min_z > n(oz + w) || max_x < n(ox) || min_x > n(ox + w) {
            return;
        }
        let z0 = min_z.floor().to_i32().clamp(oz - 1, oz + w - 1);
        let z1 = max_z.floor().to_i32().clamp(oz, oz + w - 1);
        let mut rest = std::mem::take(&mut self.clipped);
        for z in z0..=z1 {
            divide(&rest, n(z + 1), 2, &mut self.row, &mut self.rest);
            std::mem::swap(&mut rest, &mut self.rest);
            if self.row.len() < 3 || z < oz {
                continue;
            }
            let (row_min, row_max) = extent(&self.row, 0);
            if row_max < n(ox) || row_min > n(ox + w) {
                continue;
            }
            let x0 = row_min.floor().to_i32().clamp(ox - 1, ox + w - 1);
            let x1 = row_max.floor().to_i32().clamp(ox, ox + w - 1);
            let mut row = std::mem::take(&mut self.row);
            for x in x0..=x1 {
                divide(&row, n(x + 1), 0, &mut self.cell, &mut self.row_rest);
                std::mem::swap(&mut row, &mut self.row_rest);
                if self.cell.len() < 3 || x < ox {
                    continue;
                }
                let (low, high) = extent(&self.cell, 1);
                let min = low.floor().to_i32();
                let max = high.ceil().to_i32().max(min.saturating_add(1));
                out.push(RawSpan {
                    column: column(x - ox, z - oz, w),
                    min,
                    max,
                    walkable,
                    area,
                });
            }
            self.row = row;
        }
        self.clipped = rest;
    }
}

fn column(x: i32, z: i32, width: i32) -> u32 {
    u32::try_from(z * width + x).unwrap_or_else(|_| unreachable!("a column inside the field"))
}

fn extent(points: &[Point], axis: usize) -> (Number, Number) {
    points
        .iter()
        .fold((points[0][axis], points[0][axis]), |(low, high), p| {
            (low.min(p[axis]), high.max(p[axis]))
        })
}

/// A two-sided triangle is walkable when its normal is within the slope limit
/// of up or of down.
fn walkable([a, b, c]: [Vector3; 3], slope: Number) -> bool {
    let normal = (b - a).cross(c - a);
    let length = normal.dot(normal).sqrt();
    length > Number::ZERO && normal.y.abs() >= slope * length
}

/// Split a polygon at `at` along one axis. Points on the line go to both sides.
fn divide(
    input: &[Point],
    at: Number,
    axis: usize,
    below: &mut Vec<Point>,
    above: &mut Vec<Point>,
) {
    below.clear();
    above.clear();
    let count = input.len();
    for i in 0..count {
        let j = (i + count - 1) % count;
        let dj = at - input[j][axis];
        let di = at - input[i][axis];
        if (dj >= Number::ZERO) != (di >= Number::ZERO) {
            let s = dj / (dj - di);
            let p = [0, 1, 2].map(|k| input[j][k] + (input[i][k] - input[j][k]) * s);
            below.push(p);
            above.push(p);
        }
        if di >= Number::ZERO {
            below.push(input[i]);
            if di != Number::ZERO {
                continue;
            }
        }
        above.push(input[i]);
    }
}
