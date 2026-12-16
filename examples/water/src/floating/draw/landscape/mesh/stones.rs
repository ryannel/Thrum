//! Split outcrops grade into cobbles and pebble bars at the river bends.
use super::{Bed, Mesh, Seed, Site, Vec3, above, base, direction};

impl Mesh {
    fn stone(&mut self, bed: &Bed, seed: &mut Seed, p: Vec3, r: f32) {
        let first = self.vertices.len();
        let wide = seed.between(0.58, 1.33);
        let rise = seed.between(0.45, 0.96);
        let mut colour =
            Vec3::new(0.116, 0.11, 0.101).lerp(Vec3::new(0.105, 0.117, 0.124), seed.next());
        colour *= seed.between(0.42, 1.93);
        colour.x = -colour.x;
        let offset = seed.angle();
        let k = if r < 0.11 { 5u32 } else { 8 };
        let peak = p + Vec3::Y * (r * rise) + seed.radial() * (r * 0.17);
        let tip = self.point(peak, Vec3::Y, colour * 1.14);
        let levels = if r < 0.11 { 1 } else { 3 };
        let mut prev = 0;
        for layer in 0..levels {
            let (y, scale, up) = match (levels, layer) {
                (1, _) => (0.0, 1.0, 0.33),
                (_, 0) => (0.81, 0.67, 0.8),
                (_, 1) => (0.26, 1.0, 0.18),
                _ => (-0.64, 0.84, -0.46),
            };
            let start = self.vertices.len() as u32;
            for j in 0..k {
                let unit = direction(
                    offset
                        + std::f32::consts::TAU * (j as f32 + seed.between(-0.19, 0.19)) / k as f32,
                );
                let mut v = unit * (r * scale * seed.between(0.79, 1.20));
                v.z *= wide;
                v.y = (y + seed.between(-0.21, 0.17)) * r * rise;
                // Extend the buried skirt down the slope. A rigid
                // horizontal base can otherwise hang in front of a cliff.
                if layer + 1 == levels
                    && let Some(q) = base(bed, p.x + v.x, p.z + v.z)
                {
                    v.y = v.y.min(q.y - p.y - 0.13 * r);
                }
                let axis = Vec3::new(unit.x, up * 2.15, unit.z / wide).normalize();
                self.point(
                    p + v,
                    axis,
                    colour * (0.66 + 0.38 * y) * seed.between(0.86, 1.12),
                );
                let next = (j + 1) % k;
                if layer == 0 {
                    self.indices.extend([tip, start + next, start + j]);
                } else {
                    self.quad(prev + j, prev + next, start + next, start + j);
                }
            }
            prev = start;
        }
        let mut min = p;
        let mut max = p;
        for vertex in &self.vertices[first..] {
            let v = Vec3::from_array(vertex.position);
            min = min.min(v);
            max = max.max(v);
        }
        self.cover.push(super::super::Obstacle { min, max });
    }

    pub(super) fn stones(&mut self, site: Site, bed: &Bed) {
        let mut seed = Seed(67);
        for _ in 0..525 {
            let z = if matches!(site, Site::Valley(_)) {
                seed.between(-78., 61.)
            } else {
                seed.between(-35., 23.)
            };
            let edge = site.bank(f64::from(z)) as f32;
            let bank = if site.river() && seed.next() < 0.56 {
                edge + 2.0 * site.radius(f64::from(z)) as f32
            } else {
                edge
            };
            let x = bank + seed.between(-5.4, 5.4);
            let Some(p) = base(bed, x, z) else {
                continue;
            };
            let h = above(site, p);
            let remote = site.ocean() && z < -15.0;
            let bar = 0.5 + (z * 0.63 + 0.42 * x).sin() * 0.22 + 0.21 * (x * 0.95 - 0.61 * z).cos();
            if h < -0.74 || (!remote && (bar < 0.32 || (site.ocean() && seed.next() < 0.79))) {
                continue;
            }
            let outcrop = if remote {
                1.94
            } else if h > 0.63 {
                1.22
            } else {
                0.53
            };
            let r = 0.058 + outcrop * seed.next().powi(3);
            // Keep the eye-height path passable on the near bank.
            if (x - edge).abs() < 0.96
                && (matches!(site, Site::Valley(_)) || z.abs() < 17.0)
                && r > 0.31
            {
                continue;
            }
            self.stone(bed, &mut seed, p, r);
            for _ in 0..6 {
                let q = p + seed.radial() * (r * seed.between(0.81, 2.1));
                if let Some(foot) = base(bed, q.x, q.z) {
                    let size = r * seed.between(0.115, 0.43);
                    if size > 0.021 {
                        self.stone(bed, &mut seed, foot, size);
                    }
                }
            }
        }
    }
}
