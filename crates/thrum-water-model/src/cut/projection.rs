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
    reach: impl Fn([f64; 2]) -> f64,
) -> Result<Column, WaterError> {
    let fine = Bounds::for_reach(point, config, overall)?;
    let width = fine.hi[0] - fine.lo[0] + 1;
    let height = fine.hi[1] - fine.lo[1] + 1;
    if width.saturating_mul(height) > 16_384 {
        // Do not turn a large, sparse coarse search into a dense one.
        return cut_cells(sheet, point, config, fine);
    }
    let mut above = vec![0.0; usize::try_from(width).expect("positive column width")];
    let mut active = Bounds {
        lo: fine.hi,
        hi: fine.lo,
    };
    for z in fine.lo[1]..=fine.hi[1] {
        let pz = f64::from(z) * config.cell;
        let mut left: f64 = 0.0;
        for (x, top) in (fine.lo[0]..=fine.hi[0]).zip(&mut above) {
            let px = f64::from(x) * config.cell;
            let radius = reach([px, pz]);
            let current = radius.max(*top);
            *top = radius;
            if x > fine.lo[0] && z > fine.lo[1] {
                let r = current.max(left);
                // Include the landing-box epsilon and roundoff in both
                // the vector bound and the grid-to-world transformation.
                let pad = r + 1.0e-8 + 1.0e-12 * (r + px.abs() + pz.abs() + config.cell);
                if point[0] >= px - config.cell - pad
                    && point[0] <= px + pad
                    && point[1] >= pz - config.cell - pad
                    && point[1] <= pz + pad
                {
                    active.lo[0] = active.lo[0].min(x - 1);
                    active.lo[1] = active.lo[1].min(z - 1);
                    active.hi[0] = active.hi[0].max(x);
                    active.hi[1] = active.hi[1].max(z);
                }
            }
            left = current;
        }
    }
    if active.lo[0] >= active.hi[0] {
        active = fine;
    }
    cut_cells(sheet, point, config, active)
}
