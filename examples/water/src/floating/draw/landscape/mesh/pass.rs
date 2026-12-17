//! A nonuniform grid around the pass. Submetre ground at the trail
//! and a twelve kilometre view through the same depth and shadow path.
use super::{Mesh, Vec3};
use crate::clouds::passage::pass;

const SIDE: usize = 397;
const MID: usize = SIDE / 2;

fn coordinate(i: usize) -> f32 {
    let r = (i as f32 - MID as f32) / MID as f32;
    r * (46.0 + 1090.0 * r * r + 10900.0 * r.powi(4))
}

impl Mesh {
    pub(super) fn massif(&mut self) {
        let coord: [_; SIDE] = std::array::from_fn(coordinate);
        let grid: Vec<_> = (0..SIDE * SIDE)
            .map(|i| {
                let x = pass::TRAIL[0] + coord[i % SIDE];
                let z = pass::TRAIL[1] + coord[i / SIDE];
                Vec3::new(x, pass::elevation(x, z), z)
            })
            .collect();
        for (i, p) in grid.iter().enumerate() {
            let x = i % SIDE;
            let z = i / SIDE;
            let dx = grid[i + usize::from(x + 1 < SIDE)] - grid[i - usize::from(x > 0)];
            let dz =
                grid[i + SIDE * usize::from(z + 1 < SIDE)] - grid[i - SIDE * usize::from(z > 0)];
            let n = dz.cross(dx).normalize();
            let scree = (1.3 * (1.0 - n.y) + 0.0016 * (p.y - 1740.0)).clamp(0.0, 1.0);
            let slope = (n.y + 0.12 * n.z - 0.44).clamp(0.0, 0.5) * 2.0;
            let snow = ((p.y - 2140.0 + 124.0 * n.x) / 190.0).clamp(0., 1.) * slope;
            let colour = Vec3::new(0.107, 0.119, 0.049)
                .lerp(Vec3::new(0.125, 0.115, 0.109), scree)
                .lerp(Vec3::new(0.81, 0.88, 0.94), snow);
            let q = self.point(*p, n, colour * Vec3::new(1.0, -1.0, 1.0));
            if x > 0 && z > 0 {
                let left = q - SIDE as u32;
                self.quad(left - 1, q - 1, q, left);
            }
        }
    }
}
