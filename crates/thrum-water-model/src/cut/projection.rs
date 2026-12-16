//! Trim a single column's lattice with a bound on the displacement at
//! each node. A triangle cannot cover a point outside the box enclosing
//! the three possible landing intervals. Keep the enclosing rectangle of
//! all surviving cells so coarse corners, ordering and Newton refinement
//! still use the original lattice.
use super::{Bounds, Column, CutConfig, Sheet, WaterError, cut_cells};

pub(crate) fn cut_projected(
    sheet: &impl Sheet,
    point: [f64; 2],
    config: CutConfig,
    overall: f64,
    landing: impl Fn([f64; 2]) -> ([f64; 2], f64),
) -> Result<Column, WaterError> {
    let fine = Bounds::for_reach(point, config, overall)?;
    let width = fine.hi[0] - fine.lo[0] + 1;
    let height = fine.hi[1] - fine.lo[1] + 1;
    if width.saturating_mul(height) > 16_384 {
        // Do not turn a large, sparse coarse search into a dense one.
        return cut_cells(sheet, point, config, fine);
    }
    let mut above = vec![0_u8; usize::try_from(width).expect("positive column width")];
    let mut active = Bounds {
        lo: fine.hi,
        hi: fine.lo,
    };
    for z in fine.lo[1]..=fine.hi[1] {
        let pz = f64::from(z) * config.cell;
        let mut left = 0_u8;
        for (x, top) in (fine.lo[0]..=fine.hi[0]).zip(&mut above) {
            let px = f64::from(x) * config.cell;
            // Combine the four half-space tests over the cell. The
            // solved wave can translate a vertex a long way in just one
            // direction. Only the residual sea needs a symmetric bound.
            let ([x0, z0], radius) = landing([px, pz]);
            let pad =
                radius + 1.0e-8 + 1.0e-12 * (radius + px.abs() + pz.abs() + overall + config.cell);
            let mask = u8::from(x0 - pad <= point[0])
                | (u8::from(x0 + pad >= point[0]) << 1)
                | (u8::from(z0 - pad <= point[1]) << 2)
                | (u8::from(z0 + pad >= point[1]) << 3);
            let current = mask | *top;
            *top = mask;
            if x > fine.lo[0] && z > fine.lo[1] && (current | left) == 15 {
                active.lo[0] = active.lo[0].min(x - 1);
                active.lo[1] = active.lo[1].min(z - 1);
                active.hi[0] = active.hi[0].max(x);
                active.hi[1] = active.hi[1].max(z);
            }
            left = current;
        }
    }
    if active.lo[0] >= active.hi[0] {
        active = fine;
    }
    cut_cells(sheet, point, config, active)
}
