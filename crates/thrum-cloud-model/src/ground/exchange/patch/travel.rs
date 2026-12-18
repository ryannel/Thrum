//! Conservative translation along a row of cells. Reconstruct the
//! transported quantities, never temperature or liquid after equilibrium.

use super::{COUNT, Cell, EDGE, Mix};

impl Mix {
    fn slope(self, left: Self, right: Self) -> Self {
        // Monotonized central slope. Neither interface value can create
        // a new extremum, including on either side of an arriving front.
        let limit = |l: f64, c: f64, r: f64| {
            let a = c - l;
            let b = r - c;
            if a * b <= 0. {
                0.
            } else {
                (0.5 * (r - l).abs())
                    .min(2. * a.abs().min(b.abs()))
                    .copysign(a)
            }
        };
        Self {
            dry: limit(left.dry, self.dry, right.dry),
            total: limit(left.total, self.total, right.total),
        }
    }

    fn translated(self, upwind: Self, here: Self, there: Self, f: f64) -> Self {
        // The shifted cell covers the last f of the upwind cell and
        // the first 1-f of this cell. Both slope integrals have the
        // same coefficient, with opposite signs.
        let k = 0.5 * f * (1. - f);
        let mean = self.toward(upwind, f);
        Self {
            dry: mean.dry + k * (there.dry - here.dry),
            total: mean.total + k * (there.total - here.total),
        }
    }
}

impl Cell {
    fn slope(self, left: Self, right: Self) -> Self {
        Self {
            low: self.low.slope(left.low, right.low),
            high: self.high.slope(left.high, right.high),
        }
    }

    fn translated(self, upwind: Self, here: Self, there: Self, f: f64) -> Self {
        Self {
            low: self.low.translated(upwind.low, here.low, there.low, f),
            high: self.high.translated(upwind.high, here.high, there.high, f),
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "nonnegative travel in cells, clamped within one sweep"
)]
pub(super) fn translate(field: &mut [Cell; COUNT], cells: [f64; 2], edge: Cell) {
    for (axis, d) in cells.into_iter().enumerate() {
        if d == 0. {
            continue;
        }
        if d.abs() >= EDGE as f64 {
            field.fill(edge);
            return;
        }
        let whole = d.abs() as usize;
        let f = d.abs().fract();
        for line in 0..EDGE {
            let at = |i| {
                let j = if d < 0. { EDGE - 1 - i } else { i };
                if axis == 0 {
                    line * EDGE + j
                } else {
                    j * EDGE + line
                }
            };
            // Carry the shared flux at the left face into the next
            // cell. After the whole-cell shift all reads are in place.
            let mut upwind = edge;
            let mut previous = edge.slope(edge, edge);
            for j in (whole..EDGE).rev() {
                field[at(j)] = field[at(j - whole)];
            }
            for i in 0..whole {
                field[at(i)] = edge;
            }
            for i in whole..EDGE {
                let ix = at(i);
                let here = field[ix];
                let right = field[at((i + 1).min(EDGE - 1))];
                let slope = here.slope(upwind, right);
                field[ix] = here.translated(upwind, slope, previous, f);
                upwind = here;
                previous = slope;
            }
        }
    }
}
