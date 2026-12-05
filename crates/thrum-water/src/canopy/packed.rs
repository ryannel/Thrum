//! CPU admission against the same immutable canopy columns as `canopy.wgsl`.
use glam::{Vec2, Vec3};

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "integer addresses are exact packed atlas values; signed cells are checked before addressing"
)]
pub(crate) fn exposure(point: Vec3, rows: &[[f32; 4]], field: &[[f32; 4]]) -> f32 {
    let [ceiling, width, height, address] = rows[0];
    if width == 0.0 || height == 0.0 || point.y >= ceiling {
        return 1.0;
    }
    let [x, z, spacing, edge] = rows[1];
    let base = address as usize - rows.len();
    let sparse = height < 0.0;
    let [code, origin_x, origin_z, vertical] = if sparse { field[base] } else { [0.0; 4] };
    let grid = (Vec2::new(point.x, point.z) - Vec2::new(x, z)) / spacing;
    let local = grid - Vec2::new(origin_x, origin_z);
    let [left, near, right, far] = rows[6];
    if local.x < left || local.y < near || local.x >= right || local.y >= far {
        return 1.0;
    }
    let cell = grid.floor();
    let home = [
        cell.x as i32 - origin_x as i32,
        cell.y as i32 - origin_z as i32,
    ];
    let size = [width as i32, height.abs() as i32];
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
                return if point.y < roof { share } else { 1.0 };
            }
            let t = (0.5 + (point.y - roof) / (2.0 * vertical)).clamp(0.0, 1.0);
            (1.0 - share).mul_add(t * t * (3.0 - 2.0 * t), share)
        };
        through(a, b) * through(c, d)
    };
    let half = 0.5 * edge / spacing;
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
