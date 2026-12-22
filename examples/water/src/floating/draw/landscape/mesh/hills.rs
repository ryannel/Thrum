//! Distant horizon, beyond the playable bed. The strait leaves the sea horizon open.
use super::{Mesh, Site, Vec3, direction};
const WIDTH: u32 = 437;
const DEPTH: u32 = 18;
const STEPS: u32 = 3;
const COLUMNS: u32 = WIDTH * STEPS;

fn ridge(x: f32, z: f32) -> f32 {
    let mut total = 0.0;
    for (freq, amp) in [
        (1.0, 0.34),
        (2.0, 0.23),
        (5.0, 0.18),
        (9.0, 0.1),
        (16.0, 0.09),
        (28.0, 0.06),
    ] {
        let signal = ((x + 0.74 * z) * freq).sin() + 0.63 * ((z - x * 0.49) * freq).cos();
        total += amp * (1.0 - signal.abs() * 0.61);
    }
    total
}

fn peak(site: Site, tier: usize, i: u32, j: u32, trail: bool) -> Vec3 {
    // The survey extends to the corner at (65,115). Keep every
    // horizon vertex off that bed, including the upstream reach.
    let size = if trail {
        [120.0, 660.0, 3260.0][tier]
    } else if matches!(site, Site::Valley(_)) {
        [202., 318., 617.][tier]
    } else {
        [87.0, 212.0, 487.0][tier]
    };
    let theta = std::f32::consts::TAU * i as f32 / WIDTH as f32;
    let dir = direction(theta);
    let far = j as f32 / DEPTH as f32;
    let a = dir * (0.68 + far * 0.54);
    let shelf = if trail && site == Site::Lake {
        // The glacial valley opens toward a low saddle in the east.
        let outlet = dir.dot(Vec3::new(0.8, 0.0, -0.6));
        let bank = ((0.965 - outlet) * 4.7).clamp(0., 1.);
        0.13 + 0.87 * bank * bank * (3.0 - 2.0 * bank)
    } else if trail && site == Site::Sea {
        // Two spurs bracket the strait. Keep a distinct promontory at
        // long range for the aerial perspective and rain comparison.
        let reach = [0.09, 0.27, 0.61][tier];
        1.0 - ((dir.x - reach + 0.21) * 4.6).clamp(0.0, 1.0)
    } else if site.reef() {
        ((-dir.x - 0.13) * 2.1).clamp(0.0, 1.0)
    } else if site.ocean() {
        1.0 - ((dir.x + 0.08) * 4.6).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let k = [0.6, 4.7, 9.3][tier];
    let warp = ridge(a.z * 4.9 - k, a.x * 3.2);
    let crest = ridge(a.x * 6.6 + k + warp * 0.4, a.z * 6.1 + warp * 0.32);
    let y = (crest * 0.67 + warp * 0.57) * [0.165, 0.252, 0.319][tier];
    let summit = 0.52 + 0.21 * warp;
    let spur = ridge(a.z * 31.4 - k, a.x * 36.7 + warp);
    let shoulder = (1.0 - ((far - summit) * 2.1).abs()).max(0.0) * (0.88 + 0.23 * spur);
    let rise = (y * shoulder - 0.035) * shelf;
    a * size + Vec3::Y * (size * rise - 3.0)
}

// A monotone cubic along the contour rounds each turn without adding
// a higher peak between the actual vertices used as weather landmarks.
fn slope(left: f32, right: f32) -> f32 {
    if left * right > 0. {
        2. * left * right / (left + right)
    } else {
        0.
    }
}

// Fill the narrow gullies beside isolated summits with sloping
// shoulders. Work in metres on each ring, leaving the sea open.
fn shoulders(row: &mut [Vec3; WIDTH as usize], step: f32) {
    let rim = *row;
    for (i, p) in row.iter_mut().enumerate() {
        if p.y < 0. {
            continue;
        }
        let tilt = ((p.x * 0.14 + p.z * 0.11) / step).sin();
        let mut h = p.y;
        for j in 1..=4 {
            let d = j as f32;
            let drop = 0.51 + d * 0.15;
            h = h.max(rim[(i + j) % rim.len()].y - step * d * (drop - 0.28 * tilt));
            h = h.max(rim[(i + rim.len() - j) % rim.len()].y - step * d * (drop + 0.28 * tilt));
        }
        p.y += (h - p.y) * 0.72 * (p.y / step).min(1.);
    }
}

fn contours(site: Site, tier: usize, trail: bool) -> Vec<Vec3> {
    let mut grid = Vec::with_capacity((COLUMNS * (DEPTH + 1)) as usize);
    for z in 0..=DEPTH {
        let mut row: [_; WIDTH as usize] =
            std::array::from_fn(|i| peak(site, tier, i as u32, z, trail));
        let spacing = row[0].x * std::f32::consts::TAU / WIDTH as f32;
        shoulders(&mut row, spacing);
        let sample = |i| row[(i % WIDTH) as usize];
        for i in 0..WIDTH {
            let a = sample(i);
            let b = sample(i + 1);
            let dy = b.y - a.y;
            let m = slope(a.y - sample(i + WIDTH - 1).y, dy);
            let n = slope(dy, sample(i + 2).y - b.y);
            grid.push(a);
            for step in 1..STEPS {
                let t = step as f32 / STEPS as f32;
                let mut p = a.lerp(b, t);
                let offset = dy + (1. - t) * ((1. - t) * (m - dy) + t * (dy - n));
                let rock = ridge((p.x - 0.32 * p.y) / spacing, (p.z + 0.17 * p.y) / spacing);
                let relief = (rock - 0.56) * spacing * 0.77;
                p.y = (a.y + t * offset + relief).clamp(a.y.min(b.y), a.y.max(b.y));
                grid.push(p);
            }
        }
    }
    grid
}

impl Mesh {
    // The highest actual vertices on three spurs in the forward sector.
    // The sea opens farther east. The lake has a saddle there instead.
    pub(in super::super) fn landmarks(site: Site) -> [[f32; 3]; 3] {
        let at = |tier: usize, start: u32, end: u32| {
            (start..=end)
                .flat_map(|i| (1..DEPTH).map(move |j| peak(site, tier, i, j, true)))
                .max_by(|a, b| a.y.total_cmp(&b.y))
                .expect("a nonempty horizon sector")
                .to_array()
        };
        if site == Site::Sea {
            [at(1, 340, 349), at(2, 352, 367), at(2, 339, 367)]
        } else {
            [at(0, 357, 382), at(1, 358, 374), at(2, 366, 382)]
        }
    }

    pub(super) fn horizon(&mut self, site: Site) {
        let trail = self.weather_trail;
        // The flat return of a full ring sits above the surveyed reef.
        // At the Point keep only the landward half, from +Z to -Z,
        // with the same neighbours for normals at both ends.
        let closed = !site.reef();
        let (first, last) = if closed {
            (0, COLUMNS - 1)
        } else {
            (COLUMNS.div_ceil(4), 3 * COLUMNS / 4)
        };
        let width = last - first + 1;
        for tier in 0..3 {
            let grid = contours(site, tier, trail);
            let at = |x, z| grid[(z * COLUMNS + x) as usize];
            for j in 0..=DEPTH {
                for i in first..=last {
                    let right = (i + 1) % COLUMNS;
                    let p = at(i, j);
                    let dx = at(right, j) - at((i + COLUMNS - 1) % COLUMNS, j);
                    let dz = at(i, (j + 1).min(DEPTH)) - at(i, j.saturating_sub(1));
                    let n = dx.cross(dz).normalize();
                    // Negative red and green mark a mountain. Negative
                    // blue allows snow above the alpine tree line.
                    // Weather survey spurs stay in warm air.
                    let c = if trail {
                        let rock = ((0.91 - n.y) * 2.5).clamp(0., 1.);
                        Vec3::new(-0.034, -0.058, 0.029)
                            .lerp(Vec3::new(-0.169, -0.157, 0.136), rock)
                    } else {
                        let rock = (0.74 - n.y + 0.014 * p.y).clamp(0.0, 1.0);
                        -Vec3::new(0.035, 0.055, 0.049).lerp(Vec3::new(0.128, 0.14, 0.154), rock)
                    };
                    let q = self.point(p, n, c);
                    if j > 0 && (i < last || closed) {
                        let a = if i < last { q + 1 } else { q + 1 - width };
                        self.quad(q - width, a - width, a, q);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{COLUMNS, DEPTH, Mesh, STEPS, Site, WIDTH, peak, shoulders};
    use crate::clouds::passage::Passage;

    #[test]
    fn the_point_keeps_the_reef_clear_and_the_landward_silhouette_intact() {
        let site = Site::Reef(crate::shore::Reef::default());
        for weather_trail in [false, true] {
            let mut mesh = Mesh {
                weather_trail,
                ..Mesh::default()
            };
            mesh.horizon(site);
            let mut visible = mesh.vertices.iter().filter(|v| v.position[1] > 0.);
            for tier in 0..3 {
                for p in super::contours(site, tier, weather_trail) {
                    if p.y > 0. {
                        assert_eq!(visible.next().unwrap().position, p.to_array());
                    }
                }
            }
            assert!(visible.next().is_none());
            let spans = 3 * COLUMNS / 4 - COLUMNS.div_ceil(4);
            assert_eq!(mesh.indices.len(), (3 * DEPTH * spans * 6) as usize);
            let at = |i: u32| mesh.vertices[i as usize].position;
            for &[a, b, c] in mesh.indices.as_chunks::<3>().0 {
                let points = [at(a), at(b), at(c)];
                assert!(points.iter().all(|p| p[0] <= 0.));
                // No closing triangle across the open ends of the arc.
                let [x, _, z] = points[0];
                assert!(points.iter().all(|p| x * p[0] + z * p[2] > 0.));
            }
        }
    }

    #[test]
    fn the_survey_spurs_stay_below_freezing_height_and_use_the_measured_vertices() {
        for (site, names) in [
            (
                Site::Sea,
                &["squall", "streets", "veil", "closing", "overcast", "clear"][..],
            ),
            (Site::Lake, &["tower", "lifting"][..]),
        ] {
            let mut mesh = Mesh {
                weather_trail: true,
                ..Mesh::default()
            };
            mesh.horizon(site);
            let mut high = 0.0_f32;
            assert_eq!(mesh.vertices.len(), (3 * COLUMNS * (DEPTH + 1)) as usize);
            let (rings, rest) = mesh.vertices.as_chunks::<{ COLUMNS as usize }>();
            assert!(rest.is_empty());
            for (index, ring) in rings.iter().enumerate() {
                let layer = u32::try_from(index).unwrap();
                let z = layer % (DEPTH + 1);
                let tier = layer / (DEPTH + 1);
                let raw: [_; WIDTH as usize] = std::array::from_fn(|i| {
                    peak(site, tier as usize, u32::try_from(i).unwrap(), z, true)
                });
                let mut row = raw;
                let spacing = raw[0].x * std::f32::consts::TAU / WIDTH as f32;
                shoulders(&mut row, spacing);
                let (sections, rest) = ring.as_chunks::<{ STEPS as usize }>();
                assert!(rest.is_empty());
                for (i, section) in sections.iter().enumerate() {
                    let p = row[i];
                    let q = row[(i + 1) % row.len()];
                    assert_eq!(section[0].position, p.to_array());
                    assert!(p.y >= raw[i].y);
                    if raw[i].y <= 0. {
                        assert_eq!(p, raw[i]);
                    }
                    for v in section {
                        assert!((p.y.min(q.y)..=p.y.max(q.y)).contains(&v.position[1]));
                        assert!(v.normal[1] > 0.);
                        let [r, g, b] = v.colour;
                        assert!(r < 0. && g < 0. && b > 0.);
                        high = high.max(v.position[1]);
                    }
                }
            }
            assert!(high > 100.);
            for point in Mesh::landmarks(site) {
                assert!(
                    mesh.vertices
                        .iter()
                        .any(|v| v.position.map(f32::to_bits) == point.map(f32::to_bits))
                );
            }
            for name in names {
                let air = name.parse::<Passage>().unwrap().forcing().air;
                assert!(
                    air.temperature > air.lapse_rate * f64::from(high) * 0.001,
                    "{name}"
                );
            }
            let mut ordinary = Mesh::default();
            ordinary.horizon(site);
            assert!(
                ordinary
                    .vertices
                    .iter()
                    .all(|v| v.colour.iter().all(|&channel| channel < 0.))
            );
            assert_eq!(ordinary.indices, mesh.indices);
        }
    }
}
