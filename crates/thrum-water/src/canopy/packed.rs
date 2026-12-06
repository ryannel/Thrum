//! CPU admission against the same immutable canopy columns as `canopy.wgsl`.
use glam::{Vec2, Vec3, Vec3Swizzles};

pub(crate) fn exposure(point: Vec3, rows: &[[f32; 4]], field: &[[f32; 4]]) -> f32 {
    let Some(canopy) = Canopy::new(point.y, rows, field) else {
        return 1.0;
    };
    let grid = canopy.grid(point.xz());
    if grid.cmplt(canopy.lower).any() || grid.cmpge(canopy.upper).any() {
        return 1.0;
    }
    canopy.sample(grid)
}

/// Attainable ranges in the three store interpolation segments. Split a
/// discontinuous, unfiltered canopy by its columns, not by their global min
/// and max. This never invents an interpolated reach between two columns.
pub(crate) fn exposure_ranges(
    corners: [Vec2; 2],
    bed: f32,
    sky: f32,
    rows: &[[f32; 4]],
    field: &[[f32; 4]],
) -> [[f32; 2]; 3] {
    let mut ranges = [[f32::INFINITY, f32::NEG_INFINITY]; 3];
    let mut include = |[low, high]: [f32; 2]| {
        for (range, [a, b]) in ranges
            .iter_mut()
            .zip([[0.0_f32, 0.25], [0.25, 0.5], [0.5, 1.0]])
        {
            let low = a.max(sky * low);
            let high = b.min(sky * high);
            if low <= high {
                range[0] = range[0].min(low);
                range[1] = range[1].max(high);
            }
        }
    };
    let Some(canopy) = Canopy::new(bed, rows, field) else {
        include([1.0; 2]);
        return ranges;
    };
    let [lower, upper] = corners.map(|point| canopy.grid(point));
    if lower.cmplt(canopy.lower).any() || upper.cmpgt(canopy.upper).any() {
        include([1.0; 2]);
    }
    let lower = lower.max(canopy.lower);
    let upper = upper.min(canopy.upper);
    if lower.cmpge(upper).any() {
        return ranges;
    }
    if canopy.half == 0.0 {
        for x in partition(lower.x, upper.x, 0.0).zip(partition(lower.x, upper.x, 0.0).skip(1)) {
            for z in partition(lower.y, upper.y, 0.0).zip(partition(lower.y, upper.y, 0.0).skip(1))
            {
                let exposure =
                    canopy.sample(Vec2::new(f32::midpoint(x.0, x.1), f32::midpoint(z.0, z.1)));
                include([exposure; 2]);
            }
        }
    } else {
        // A box filtered piecewise-constant canopy is bilinear between
        // changes at the two moving edges. A bilinear patch attains its
        // extrema at corners. The inside of the clipped rectangle is
        // connected, so every exposure between those extrema is reachable.
        let points = |low, high| {
            [low, high]
                .into_iter()
                .chain(boundaries(low, high, canopy.half))
                .chain(boundaries(low, high, -canopy.half))
        };
        let (mut min, mut max) = (1.0_f32, 0.0_f32);
        for x in points(lower.x, upper.x) {
            for z in points(lower.y, upper.y) {
                let value = canopy.sample(Vec2::new(x, z));
                min = min.min(value);
                max = max.max(value);
            }
        }
        include([min, max]);
    }
    ranges
}

/// Grid boundaries strictly inside the footprint.
#[expect(
    clippy::cast_possible_truncation,
    reason = "packed canopy grid coordinates"
)]
fn boundaries(low: f32, high: f32, phase: f32) -> impl Iterator<Item = f32> {
    let first = (low - phase).floor() as i32;
    let last = (high - phase).ceil() as i32;
    (first.saturating_add(1)..last).map(move |boundary| boundary as f32 + phase)
}

fn partition(low: f32, high: f32, phase: f32) -> impl Iterator<Item = f32> {
    core::iter::once(low)
        .chain(boundaries(low, high, phase))
        .chain(core::iter::once(high))
}

struct Canopy<'a> {
    rows: &'a [[f32; 4]],
    field: &'a [[f32; 4]],
    lower: Vec2,
    upper: Vec2,
    origin: Vec2,
    offset: Vec2,
    spacing: f32,
    half: f32,
    height_at: f32,
    base: usize,
    sparse: bool,
    code: f32,
    vertical: f32,
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "integer addresses are exact packed atlas values; signed cells are checked before addressing"
)]
impl<'a> Canopy<'a> {
    fn new(height_at: f32, rows: &'a [[f32; 4]], field: &'a [[f32; 4]]) -> Option<Self> {
        let [ceiling, width, height, address] = rows[0];
        if width == 0.0 || height == 0.0 || height_at >= ceiling {
            return None;
        }
        let [x, z, spacing, edge] = rows[1];
        let base = address as usize - rows.len();
        let sparse = height < 0.0;
        let [code, origin_x, origin_z, vertical] = if sparse { field[base] } else { [0.0; 4] };
        let offset = Vec2::new(origin_x, origin_z);
        let [left, near, right, far] = rows[6];
        Some(Self {
            rows,
            field,
            lower: Vec2::new(left, near) + offset,
            upper: Vec2::new(right, far) + offset,
            origin: Vec2::new(x, z),
            offset,
            spacing,
            half: 0.5 * edge / spacing,
            height_at,
            base,
            sparse,
            code,
            vertical,
        })
    }

    fn grid(&self, point: Vec2) -> Vec2 {
        (point - self.origin) / self.spacing
    }

    fn sample(&self, grid: Vec2) -> f32 {
        let (rows, field) = (self.rows, self.field);
        let [_, width, height, _] = rows[0];
        let (height_at, base, sparse, code, vertical) = (
            self.height_at,
            self.base,
            self.sparse,
            self.code,
            self.vertical,
        );
        let cell = grid.floor();
        let home = [
            cell.x as i32 - self.offset.x as i32,
            cell.y as i32 - self.offset.y as i32,
        ];
        let size = [width as i32, height.abs() as i32];
        let half = self.half;
        let column = |[x, z]: [i32; 2]| {
            if x < 0 || z < 0 || x >= size[0] || z >= size[1] {
                return 1.0;
            }
            let [a, b, c, d] = if sparse {
                let mask = code.abs() as u32;
                let stride = if code < 0.0 { 1 } else { 2 };
                let x = x as u32;
                let z = z as u32;
                let mut slot = (x.wrapping_mul(0x8da6_b343) ^ z.wrapping_mul(0xd816_3841)) & mask;
                let mut result = [0.0, 1.0, 0.0, 1.0];
                for _ in 0..=mask {
                    let i = base + 1 + stride * slot as usize;
                    let entry = field[i];
                    if entry[0] == 0.0 {
                        break;
                    }
                    if entry[0] as u32 == x + 1 && entry[1] as u32 == z {
                        result = if stride == 1 {
                            [entry[2], entry[3], 0.0, 1.0]
                        } else {
                            field[i + 1]
                        };
                        break;
                    }
                    slot = (slot + 1) & mask;
                }
                result
            } else {
                field[base + (z * size[0] + x) as usize]
            };
            let through = |roof: f32, share: f32| {
                if vertical == 0.0 {
                    return if height_at < roof { share } else { 1.0 };
                }
                let t = (0.5 + (height_at - roof) / (2.0 * vertical)).clamp(0.0, 1.0);
                (1.0 - share).mul_add(t * t * (3.0 - 2.0 * t), share)
            };
            through(a, b) * through(c, d)
        };
        if half == 0.0 {
            return column(home);
        }
        let local = grid - cell;
        let lower = local - half;
        let upper = local + half;
        let first = lower.floor();
        let last = upper.floor();
        let mut sum = 0.0;
        for z in first.y as i32..=last.y as i32 {
            for x in first.x as i32..=last.x as i32 {
                let offset_f = Vec2::new(x as f32, z as f32);
                let overlap = ((offset_f + 1.0).min(upper) - offset_f.max(lower)).max(Vec2::ZERO);
                if overlap.x * overlap.y > 0.0 {
                    sum += overlap.x * overlap.y * column([home[0] + x, home[1] + z]);
                }
            }
        }
        (sum / (4.0 * half * half)).min(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_edge_reaches_are_continuous_but_unfiltered_columns_do_not_mix() {
        let mut rows = [[0.0; 4]; 7];
        rows[0] = [10.0, 4.0, 5.0, 7.0];
        rows[1] = [0.0, 0.0, 1.0, 1.0];
        rows[6] = [0.0, 0.0, 4.0, 5.0];
        let field: [[f32; 4]; 20] =
            std::array::from_fn(|i| [4.0, if i % 4 < 2 { 0.0 } else { 1.0 }, 4.0, 1.0]);
        let rect = [Vec2::new(1.25, 1.0), Vec2::new(2.1, 2.0)];
        let blended = exposure_ranges(rect, 0.0, 1.0, &rows, &field);
        // A 1 m box crossing the x = 2 edge is open by x - 1.5 metres.
        for (observed, expected) in blended
            .into_iter()
            .zip([[0.0, 0.25], [0.25, 0.5], [0.5, 0.6]])
        {
            assert!((observed[0] - expected[0]).abs() < 1e-6);
            assert!((observed[1] - expected[1]).abs() < 1e-6);
        }
        rows[1][3] = 0.0;
        let sharp = exposure_ranges(rect, 0.0, 1.0, &rows, &field);
        assert!(
            sharp[1][0] > sharp[1][1],
            "the column edge has no half reach"
        );
        assert!(sharp[0][1].abs() < 1e-6 && (sharp[2][0] - 1.0).abs() < 1e-6);
    }
}
