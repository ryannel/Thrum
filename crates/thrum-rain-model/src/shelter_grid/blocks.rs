//! Coarse height bounds for the same clipped columns. In a gust a drop
//! can cross dozens of empty cells before it is low enough to hit a roof.
use super::{slab, span};

// Use a power of two so the coarse and fine slabs share exact boundaries.
const SIDE: usize = 8;

#[derive(Clone, Debug)]
pub(super) struct Blocks {
    width: usize,
    heights: Vec<[f64; 2]>,
}

impl Blocks {
    pub(super) fn new([x, z]: [usize; 2]) -> Self {
        let width = x.div_ceil(SIDE);
        Self {
            width,
            heights: vec![[f64::INFINITY, f64::NEG_INFINITY]; width * z.div_ceil(SIDE)],
        }
    }

    pub(super) fn add(&mut self, x: usize, z: usize, low: f64, high: f64) {
        let cell = &mut self.heights[z / SIDE * self.width + x / SIDE];
        cell[0] = cell[0].min(low);
        cell[1] = cell[1].max(high);
    }

    // Visit potential hits in fine row order to preserve tie breaking
    // on edges shared by two faces. No per-ray scratch allocation.
    pub(super) fn any(
        &self,
        start: [f64; 3],
        delta: [f64; 3],
        size: [usize; 2],
        mut accept: impl FnMut(usize, usize, f64, f64) -> bool,
    ) -> bool {
        let [x, y, z] = start;
        let [dx, dy, dz] = delta;
        let coarse = |a: f64| a / SIDE as f64;
        let rows = span(z, z + dz, size[1]);
        for bz in rows.start / SIDE..rows.end.div_ceil(SIDE) {
            let (lo, hi) = slab(coarse(z), coarse(dz), bz);
            let mut first = size[0];
            let mut last = 0;
            for bx in span(coarse(x + dx * lo), coarse(x + dx * hi), self.width) {
                let [low, high] = self.heights[bz * self.width + bx];
                if low > high {
                    continue;
                }
                let (a, b) = slab(coarse(x), coarse(dx), bx);
                if high < y + (hi.min(b) + 1e-12) * dy || low > y + (lo.max(a) - 1e-12) * dy {
                    continue;
                }
                first = first.min(bx * SIDE);
                last = (bx + 1) * SIDE;
            }
            if first >= last {
                continue;
            }
            for iz in rows.start.max(bz * SIDE)..rows.end.min((bz + 1) * SIDE) {
                let (lo, hi) = slab(z, dz, iz);
                let xs = span(x + dx * lo, x + dx * hi, size[0]);
                for ix in xs.start.max(first)..xs.end.min(last) {
                    let (a, b) = slab(x, dx, ix);
                    if accept(ix, iz, lo.max(a) - 1e-12, hi.min(b) + 1e-12) {
                        return true;
                    }
                }
            }
        }
        false
    }
}
