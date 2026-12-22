//! Split outcrops grade into cobbles and pebble bars at the river bends.
use super::{Bed, Mesh, Seed, Site, Vec3, above, base, direction};
use glam::Vec4;

impl Mesh {
    // The coarsest fraction of the gravel stands proud of the bed.
    // Seat it in the drawn triangles, including on the sides of bars.
    pub(super) fn gravel(&mut self, first: usize, width: usize, height: usize) {
        let mut seed = Seed(752);
        for row in 0..height - 1 {
            for col in 0..width - 1 {
                let i = first + row * width + col;
                let at = |j: usize| Vec3::from_array(self.vertices[j].position);
                let a = at(i);
                if above(Site::River, a) > 0.14 || seed.next() > 0.31 {
                    continue;
                }
                let b = at(i + 1);
                let c = at(i + width);
                let d = at(i + width + 1);
                let count = seed.between(2., 9.) as i32;
                for _ in 0..count {
                    let (u, v) = (seed.next(), seed.next());
                    let (dx, dz) = if u > v {
                        (b - a, d - b)
                    } else {
                        (d - c, c - a)
                    };
                    let up = dz.cross(dx).normalize();
                    if up.y < 0.69 {
                        continue;
                    }
                    let r = 0.027 + 0.085 * seed.next().powi(3);
                    let p = a + u * dx + v * dz;
                    self.cobble(&mut seed, p, up, r);
                }
            }
        }
    }

    fn cobble(&mut self, seed: &mut Seed, p: Vec3, up: Vec3, r: f32) {
        let side = seed.radial().cross(up).normalize();
        let long = side.cross(up) * seed.between(0.55, 0.93);
        let h = seed.between(0.34, 0.73);
        let tint = Vec3::new(-0.09, 0.11, 0.12).lerp(Vec3::new(-0.25, 0.18, 0.1), seed.next())
            * seed.between(0.56, 1.53);
        let peak = self.point(p + up * (h * r), up, tint);
        for j in 0..6 {
            let (s, c) = (j as f32 * std::f32::consts::TAU / 6.).sin_cos();
            let ray = side * c + long * s;
            let rim = ray * seed.between(0.73, 1.1);
            let n = (ray + 0.7 * up).normalize();
            let top = self.point(p + r * (0.78 * rim + 0.57 * h * up), n, tint * 0.86);
            self.point(p + r * (rim - 0.36 * up), ray.normalize(), tint * 0.36);
            let next = peak + 1 + 2 * ((j + 1) % 6);
            self.indices.extend([peak, next, top]);
            self.quad(top, next, next + 1, top + 1);
        }
    }

    fn stone(&mut self, bed: &Bed, seed: &mut Seed, p: Vec3, r: f32) {
        let first = self.vertices.len();
        let wide = seed.between(0.58, 1.33);
        let rise = seed.between(0.45, 0.96);
        let mut colour =
            Vec3::new(0.116, 0.11, 0.101).lerp(Vec3::new(0.105, 0.117, 0.124), seed.next());
        colour *= seed.between(0.42, 1.93);
        colour.x = -colour.x;
        let offset = seed.angle();
        let tip = seed.radial() * (r * 0.17) + Vec3::Y * (r * rise);
        // Keep the placement stream independent of the number of segments.
        // Each control stores a local offset and a multiplier for the tint.
        let small = r < 0.11;
        let sides = if small { 5 } else { 8 };
        let mut rings = [[Vec4::ZERO; 8]; 3];
        for (layer, ring) in rings.iter_mut().enumerate().take(if small { 1 } else { 3 }) {
            let (y, radius) = [(0.97, 0.76), (0.32, 1.19), (-0.62, 0.87)][layer];
            for (j, point) in ring[..sides].iter_mut().enumerate() {
                let angle = offset
                    + std::f32::consts::TAU * (j as f32 + seed.between(-0.15, 0.15)) / sides as f32;
                let mut v = direction(angle) * (r * radius * seed.between(0.77, 1.23));
                v.z *= wide;
                v.y = (y + seed.between(-0.17, 0.13)) * r * rise;
                *point = v.extend((0.66 + 0.38 * y) * seed.between(0.86, 1.12));
            }
        }
        if small {
            rings[1] = rings[0].map(|v| v * Vec4::new(1.86, 0.35, 1.86, 0.76));
            rings[2] = rings[0].map(|v| v * Vec4::new(1.58, -0.5, 1.58, 0.49));
        }
        // Spend extra segments where the shoulders and their shadows
        // span the largest arcs. Small chips keep two rows.
        let (count, rows) = if small {
            (6, 2)
        } else if r < 0.16 {
            (10, 3)
        } else if r < 0.30 {
            (14, 4)
        } else if r < 0.48 {
            (18, 5)
        } else {
            (24, 8)
        };
        // Vary the exposed bedding plane. Round the edge of a sheared cap
        // over a small fraction of the stone's height.
        let slope = direction(offset) * (0.32 * rise);
        let height = (0.74 + 0.15 * (offset * 3.0).sin()) * r * rise;
        let seam = direction(offset + 1.8);
        let worn = |v: Vec3| {
            let d = v.y - (height + v.dot(slope));
            let loss = 0.45 * (d + (d * d + (0.08 * r * rise).powi(2)).sqrt());
            let cut = v.dot(seam) - 0.73 * r + 0.22 * v.y;
            v - Vec3::Y * loss - seam * (0.32 * (cut + (cut * cut + (0.16 * r).powi(2)).sqrt()))
        };
        let crown = p + worn(tip);
        let peak = self.point(crown, (Vec3::Y - slope).normalize(), colour * 1.08);
        // A periodic quadratic spline around the stone and two quadratic
        // arcs with a shared tangent down each side. Each arc ends at the
        // midpoint between neighbouring controls, except at the tip and foot.
        for j in 0..count {
            let k = j * sides / count;
            let t = (j * sides % count) as f32 / count as f32;
            let [shoulder, rim, foot] = rings.each_ref().map(|ring| {
                let a = ring[(k + sides - 1) % sides];
                let b = ring[k];
                let c = ring[(k + 1) % sides];
                b + 0.5 * ((a - b) * (1.0 - t).powi(2) + (c - b) * t.powi(2))
            });
            let middle = (shoulder + rim) * 0.5;
            let next = peak + 1 + (((j + 1) % count) * rows) as u32;
            for i in 0..rows {
                let t = (2 * (i + 1)) as f32 / rows as f32;
                let (a, b, c, u) = if t <= 1.0 {
                    (tip.extend(1.14), shoulder, middle, t)
                } else {
                    (middle, rim, foot, t - 1.0)
                };
                let v = a.lerp(b, u).lerp(b.lerp(c, u), u);
                let mut pos = p + worn(v.truncate());
                // Only stretch the final skirt. A low side on a steep bank
                // should not pull the exposed crown downhill.
                if i + 1 == rows
                    && let Some(q) = base(bed, pos.x, pos.z)
                {
                    pos.y = pos.y.min(q.y - 0.13 * r);
                }
                let here = self.point(pos, Vec3::Y, colour * v.w);
                let there = next + i as u32;
                if i == 0 {
                    self.indices.extend([peak, there, here]);
                } else {
                    self.quad(here - 1, there - 1, there, here);
                }
            }
        }
        let skin = &mut self.vertices[first + 1..];
        for j in 0..count {
            for i in 0..rows {
                let at = |col: usize, row: usize| Vec3::from_array(skin[col * rows + row].position);
                let across = at((j + 1) % count, i) - at((j + count - 1) % count, i);
                let above = if i == 0 { crown } else { at(j, i - 1) };
                let down = at(j, (i + 1).min(rows - 1)) - above;
                skin[j * rows + i].normal = across.cross(down).normalize_or(Vec3::Y).to_array();
            }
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
            let burial = if site == Site::River && h < 0.2 {
                0.24 * r
            } else {
                0.
            };
            self.stone(bed, &mut seed, p - burial * Vec3::Y, r);
            for _ in 0..6 {
                let q = p + seed.radial() * (r * seed.between(0.81, 2.1));
                if let Some(foot) = base(bed, q.x, q.z) {
                    let size = r * seed.between(0.115, 0.43);
                    if size > 0.021 {
                        self.stone(bed, &mut seed, foot - Vec3::Y * (0.14 * size), size);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::Clearance;
    use super::{Mesh, Seed, Site, Vec3, base};
    use std::collections::BTreeMap;

    #[test]
    fn shore_stones_share_their_clearance_and_worn_contours() {
        let bed = crate::shore::bed::terrain(Site::River).unwrap();
        let mut seed = Seed(67);
        for (x, z) in [(8.3, -1.3), (-0.98, 2.65)] {
            let origin = base(&bed, x, z).unwrap();
            for r in [0.07, 0.13, 0.18, 0.34, 0.59, 1.1] {
                let mut mesh = Mesh::default();
                mesh.stone(&bed, &mut seed, origin, r);
                let clearance = Clearance(mesh.cover);
                let at = |i: u32| Vec3::from_array(mesh.vertices[i as usize].position);
                let mut edges = BTreeMap::new();
                let (faces, tail) = mesh.indices.as_chunks::<3>();
                assert_eq!(tail.len(), 0);
                for &[i, j, k] in faces {
                    let face = (at(j) - at(i)).cross(at(k) - at(i));
                    let normal = [i, j, k]
                        .map(|index| Vec3::from_array(mesh.vertices[index as usize].normal));
                    assert!(normal.iter().all(|n| n.is_normalized()));
                    assert!(face.dot(normal.iter().sum()) > 0.0);
                    for (a, b) in [(i, j), (j, k), (k, i)] {
                        *edges.entry((a.min(b), a.max(b))).or_insert(0_u8) += 1;
                    }
                }
                // The only open edges belong to the buried skirt. Check the
                // middle as well as both ends where the bed slopes away.
                let mut opening = 0;
                for ((i, j), uses) in edges {
                    let (a, b) = (at(i), at(j));
                    if uses == 1 {
                        opening += 1;
                        for p in [a, a.midpoint(b), b] {
                            assert!(p.y < base(&bed, p.x, p.z).unwrap().y);
                        }
                    } else {
                        assert_eq!(uses, 2);
                    }
                }
                assert!(
                    opening
                        >= if r >= 0.48 {
                            20
                        } else if r >= 0.16 {
                            12
                        } else {
                            5
                        }
                );
                for v in &mesh.vertices {
                    let [x, y, z] = v.position;
                    assert!(clearance.eye(x, z, y) >= y + 0.2);
                }
            }
        }
    }
}
