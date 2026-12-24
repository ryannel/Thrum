//! Which squares of ground a picture draws, and how finely.
//!
//! Patches of 32 by 32 cells double in size at each doubling of distance. In the last part of its
//! ring a patch slides each odd vertex onto its even neighbour, so it already is the coarser patch
//! when that takes over. Ground that has not come yet counts as farther away than it is, by a
//! distance that changes no faster than a metre a metre, so no edge can open. This module and
//! `ground.wgsl` work the same numbers out.
use thrum_land::PageKey;

/// Cells along a side of a patch. Four patches make a page.
pub(crate) const PATCH: i32 = 32;
/// Cells from the eye to the end of the finest ring.
pub(crate) const RING: f32 = 128.0;
/// How far into its ring a patch begins to slide.
pub(crate) const START: f32 = 0.86;
/// Late pages one patch can be told of.
pub(crate) const CONES: usize = 8;

/// Where the picture is seen from, in cells of the land from its first corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Eye {
    pub(crate) at: [f32; 2],
    /// How much nearer things look: one for an ordinary lens, down to a quarter for a long one.
    pub(crate) lens: f32,
}

/// A square of ground that is not there yet at some stride, and the distance it pretends to.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Cone {
    pub(crate) low: [f32; 2],
    pub(crate) high: [f32; 2],
    pub(crate) reach: f32,
    pub(crate) padding: [f32; 3],
}

impl Cone {
    /// The cone of a page that is wholly late, or has sunk by a share of its height.
    pub(crate) fn over(key: PageKey, sunk: f32) -> Self {
        let [x, z] = key.corner().map(whole);
        let side = whole(key.side());
        Self {
            low: [x, z],
            high: [x + side, z + side],
            reach: RING * whole(key.stride()) * (1.0 - sunk),
            padding: [0.0; 3],
        }
    }

    /// Its greatest number over a square.
    fn most(&self, low: [f32; 2], high: [f32; 2]) -> f32 {
        let apart = |axis: usize| {
            (self.low[axis] - high[axis])
                .max(low[axis] - self.high[axis])
                .max(0.0)
        };
        self.reach - apart(0).hypot(apart(1))
    }

    /// Its least number over a square, which is at one of the corners.
    fn least(&self, low: [f32; 2], high: [f32; 2]) -> f32 {
        let apart = |axis: usize, at: f32| (self.low[axis] - at).max(at - self.high[axis]).max(0.0);
        let x = apart(0, low[0]).max(apart(0, high[0]));
        let z = apart(1, low[1]).max(apart(1, high[1]));
        self.reach - x.hypot(z)
    }
}

/// A square of ground to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Patch {
    /// Its first corner, in cells.
    pub(crate) corner: [i32; 2],
    pub(crate) level: u8,
    /// The first of its cones in the selection, and how many there are.
    pub(crate) cones: [u32; 2],
}

impl Patch {
    /// The page it is a quarter of.
    pub(crate) fn page(&self) -> PageKey {
        let side = (2 * PATCH) << self.level;
        PageKey {
            level: self.level,
            x: self.corner[0].div_euclid(side),
            z: self.corner[1].div_euclid(side),
        }
    }
}

/// What a picture draws.
#[derive(Debug, Default)]
pub(crate) struct Selection {
    pub(crate) patches: Vec<Patch>,
    /// The cones that reach each patch, one patch after another.
    pub(crate) cones: Vec<Cone>,
    /// The page of a patch with more cones than it can be told of. It has to count as late itself.
    pub(crate) crowded: Option<PageKey>,
}

fn whole(value: i32) -> f32 {
    #[expect(clippy::cast_precision_loss, reason = "cells are far fewer than 2^24")]
    let value = value as f32;
    value
}

struct Search<'a> {
    cells: [i32; 2],
    eye: Eye,
    out: &'a mut Selection,
}

/// Choose the patches of a land of so many cells, whose coarsest page has the level `top`.
pub(crate) fn select(cells: [i32; 2], top: u8, eye: Eye, late: &[Cone], out: &mut Selection) {
    out.patches.clear();
    out.cones.clear();
    out.crowded = None;
    let mut search = Search { cells, eye, out };
    let side = PATCH << top;
    for corner in [[0, 0], [side, 0], [0, side], [side, side]] {
        search.visit(corner, top, late);
    }
}

impl Search<'_> {
    fn visit(&mut self, corner: [i32; 2], level: u8, late: &[Cone]) {
        if corner[0] >= self.cells[0] || corner[1] >= self.cells[1] {
            return;
        }
        let side = PATCH << level;
        let low = corner.map(whole);
        let high = corner.map(|at| whole(at + side));
        let away = |axis: usize| {
            (low[axis] - self.eye.at[axis])
                .max(self.eye.at[axis] - high[axis])
                .max(0.0)
        };
        let near = self.eye.lens * away(0).hypot(away(1));
        let mut cones: Vec<Cone> = late.to_vec();
        cones.retain(|cone| cone.most(low, high) > near);
        let least = cones
            .iter()
            .fold(near, |least, cone| least.max(cone.least(low, high)));
        if level > 0 && least < RING * whole(1 << (level - 1)) {
            let half = side / 2;
            for [x, z] in [[0, 0], [half, 0], [0, half], [half, half]] {
                self.visit([corner[0] + x, corner[1] + z], level - 1, &cones);
            }
            return;
        }
        // One wholly under another cannot show.
        cones.retain(|cone| cone.most(low, high) >= least);
        let mut patch = Patch {
            corner,
            level,
            cones: [0; 2],
        };
        if cones.len() > CONES {
            self.out.crowded.get_or_insert(patch.page());
            cones.truncate(CONES);
        }
        let count = |len: usize| u32::try_from(len).unwrap_or(0);
        patch.cones = [count(self.out.cones.len()), count(cones.len())];
        self.out.cones.extend(cones);
        self.out.patches.push(patch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How far a vertex of a patch has slid, as the shader works it out.
    fn slid(selection: &Selection, patch: &Patch, top: u8, eye: Eye, at: [f32; 2]) -> f32 {
        if patch.level == top {
            return 0.0;
        }
        let mut distance = eye.lens * (at[0] - eye.at[0]).hypot(at[1] - eye.at[1]);
        let [first, count] = patch.cones.map(|value| value as usize);
        for cone in &selection.cones[first..first + count] {
            distance = distance.max(cone.most(at, at));
        }
        let ring = RING * whole(1 << patch.level);
        ((distance - ring * START) / (ring * (1.0 - START))).clamp(0.0, 1.0)
    }

    /// Every corner of a patch's cells along its edges, as it is drawn.
    fn edge(selection: &Selection, patch: &Patch, top: u8, eye: Eye) -> Vec<[i64; 2]> {
        let stride = 1 << patch.level;
        let mut out = Vec::new();
        for along in 0..=PATCH {
            for grid in [[along, 0], [along, PATCH], [0, along], [PATCH, along]] {
                let place = [0, 1].map(|axis| patch.corner[axis] + grid[axis] * stride);
                let k = slid(selection, patch, top, eye, place.map(whole));
                let odd = grid.map(|at| at & 1);
                let at = [0, 1].map(|axis| {
                    let slides = k * whole(odd[axis] * stride);
                    // A thousandth of a cell is less than any gap to see.
                    #[expect(clippy::cast_possible_truncation, reason = "a few hundred cells")]
                    let near = ((whole(place[axis]) - slides) * 1000.0).round() as i64;
                    near
                });
                out.push(at);
            }
        }
        out
    }

    /// No patch has a vertex between two of its neighbour's: each vertex that one patch draws on an
    /// edge is a vertex of every other patch that has the point on its edge.
    fn closed(cells: i32, top: u8, eye: Eye, late: &[Cone]) -> usize {
        let mut selection = Selection::default();
        select([cells; 2], top, eye, late, &mut selection);
        assert!(selection.crowded.is_none());
        let covered: i64 = selection
            .patches
            .iter()
            .map(|patch| i64::from(PATCH << patch.level).pow(2))
            .sum();
        assert_eq!(covered, i64::from(cells).pow(2), "all of it once");
        let edges: Vec<_> = selection
            .patches
            .iter()
            .map(|patch| edge(&selection, patch, top, eye))
            .collect();
        for (patch, own) in selection.patches.iter().zip(&edges) {
            let [low, high] = [0, PATCH << patch.level]
                .map(|by| patch.corner.map(|at| i64::from(at + by) * 1000));
            for (other, points) in selection.patches.iter().zip(&edges) {
                for point in points {
                    let on = |axis: usize| point[axis] >= low[axis] && point[axis] <= high[axis];
                    if on(0) && on(1) {
                        assert!(
                            own.contains(point),
                            "{point:?} of {other:?} opens an edge of {patch:?}"
                        );
                    }
                }
            }
        }
        selection.patches.len()
    }

    #[test]
    fn no_edge_opens_where_strides_meet() {
        for (step, lens) in (0..12).zip([1.0, 0.5, 0.25].into_iter().cycle()) {
            let at = whole(step) * 71.3 - 30.0;
            let eye = Eye {
                at: [at, 1024.0 - at * 0.7],
                lens,
            };
            let patches = closed(1024, 4, eye, &[]);
            assert!(patches < 1_100, "{patches}");
        }
    }

    #[test]
    fn no_edge_opens_round_ground_that_is_late_or_arriving() {
        let mut seed = 77_u32;
        let mut next = |below: u32| {
            seed = seed.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
            (seed >> 16) % below
        };
        let mut most = 0;
        for _ in 0..12 {
            let mut late: Vec<Cone> = Vec::new();
            for level in 0..3_u8 {
                let across = 16_u32 >> level;
                for _ in 0..(across * across).div_ceil(10) {
                    let place = |value: u32| i32::try_from(value).unwrap();
                    let key = PageKey {
                        level,
                        x: place(next(across)),
                        z: place(next(across)),
                    };
                    let sunk = [0.0, 0.0, 0.3, 0.8][next(4) as usize];
                    late.push(Cone::over(key, sunk));
                }
            }
            let place = |value: u32| f32::from(u16::try_from(value).unwrap()) + 0.4;
            let eye = Eye {
                at: [place(next(1024)), place(next(1024))],
                lens: 1.0,
            };
            closed(1024, 4, eye, &late);
            most = most.max(late.len());
        }
        assert!(most > 20);
    }

    /// The height of the ground at a point as a picture draws it.
    fn drawn(
        selection: &Selection,
        top: u8,
        eye: Eye,
        height: &dyn Fn(i32, i32) -> f32,
        at: [f32; 2],
    ) -> f32 {
        let under = |patch: &&Patch| {
            let side = whole(PATCH << patch.level);
            (0..2).all(|axis| {
                let from = whole(patch.corner[axis]);
                at[axis] >= from && at[axis] < from + side
            })
        };
        let patch = selection.patches.iter().find(under).expect("a patch");
        let stride = 1 << patch.level;
        let corner = |x: i32, z: i32| {
            let grid = [x, z];
            let place = [0, 1].map(|axis| patch.corner[axis] + grid[axis] * stride);
            let k = slid(selection, patch, top, eye, place.map(whole));
            let even = [0, 1].map(|axis| place[axis] - (grid[axis] & 1) * stride);
            let from = height(place[0], place[1]);
            let onto = height(even[0], even[1]);
            let across =
                [0, 1].map(|axis| whole(place[axis]) + (whole(even[axis] - place[axis])) * k);
            [across[0], across[1], from + (onto - from) * k]
        };
        let place = [0, 1].map(|axis| (at[axis] - whole(patch.corner[axis])) / whole(stride));
        #[expect(clippy::cast_possible_truncation, reason = "a patch has 32 cells")]
        let cell = place.map(|at| at.floor() as i32);
        // A vertex slides by no more than a cell, so the triangle over the point is near its own.
        for z in (cell[1] - 1).max(0)..=(cell[1] + 1).min(PATCH - 1) {
            for x in (cell[0] - 1).max(0)..=(cell[0] + 1).min(PATCH - 1) {
                let (first, last) = (corner(x, z), corner(x + 1, z + 1));
                for middle in [corner(x + 1, z), corner(x, z + 1)] {
                    let cross = |a: [f32; 3], b: [f32; 3]| {
                        (b[0] - a[0]) * (at[1] - a[1]) - (b[1] - a[1]) * (at[0] - a[0])
                    };
                    let shares = [
                        cross(middle, last),
                        cross(last, first),
                        cross(first, middle),
                    ];
                    let all: f32 = shares.iter().sum();
                    if all.abs() > 1e-3 && shares.iter().all(|share| share / all >= -1e-4) {
                        let heights = [first[2], middle[2], last[2]];
                        let pairs = heights.iter().zip(shares);
                        return pairs.map(|(height, share)| height * share / all).sum();
                    }
                }
            }
        }
        panic!("no triangle of {patch:?} lies over {at:?}");
    }

    #[test]
    fn ground_hardly_moves_when_its_level_changes() {
        use thrum_land::{Noise, Number};
        let float = |value: Number| f32::from_bits(value.to_bits());
        let number = |value: i32| Number::literal(whole(value));
        let land = Noise::new(44);
        // Crags 140 m high, with humps two or three cells across on them.
        let height = |x: i32, z: i32| {
            let [x, z] = [x, z].map(number);
            70.0 * float(land.ridges(x, z, number(380))) + 6.0 * float(land.hills(x, z, number(70)))
        };
        let mut most = 0.0_f32;
        let mut changes = 0;
        for place in 0..24 {
            let at = [200.3 + whole(place * 26), 340.7 + whole(place * 13 % 90)];
            let mut before: Option<f32> = None;
            // Somebody flies past at 14 m/s, sixty pictures a second, through two rings' ends.
            for picture in 0..200 {
                let away = 108.0 + 160.0 * whole(place % 2) + 0.234 * whole(picture);
                let eye = Eye {
                    at: [at[0], at[1] + away],
                    lens: 1.0,
                };
                let mut selection = Selection::default();
                select([1024; 2], 4, eye, &[], &mut selection);
                let here = drawn(&selection, 4, eye, &height, at);
                if let Some(last) = before {
                    most = most.max((here - last).abs());
                }
                changes += i32::from((here - height_of(&height, at)).abs() > 0.05);
                before = Some(here);
            }
        }
        println!("at most {most} m from one picture to the next");
        assert!(most < 0.1, "{most} m");
        assert!(changes > 100, "the ground did thin: {changes}");
    }

    /// The height of the finest ground at a point.
    fn height_of(height: &dyn Fn(i32, i32) -> f32, at: [f32; 2]) -> f32 {
        #[expect(clippy::cast_possible_truncation, reason = "a few hundred cells")]
        let cell = at.map(|at| at.floor() as i32);
        let [u, v] = [0, 1].map(|axis| at[axis] - whole(cell[axis]));
        let (a, d) = (height(cell[0], cell[1]), height(cell[0] + 1, cell[1] + 1));
        if u > v {
            a * (1.0 - u) + height(cell[0] + 1, cell[1]) * (u - v) + d * v
        } else {
            a * (1.0 - v) + height(cell[0], cell[1] + 1) * (v - u) + d * u
        }
    }
}
