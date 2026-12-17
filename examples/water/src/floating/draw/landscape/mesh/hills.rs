//! Distant horizon, beyond the playable bed. The strait leaves the sea horizon open.
use super::{Mesh, Site, Vec3, direction};
const WIDTH: u32 = 437;
const DEPTH: u32 = 18;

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
        for tier in 0..3 {
            let s = self.vertices.len() as u32;
            let grid: Vec<_> = (0..=DEPTH)
                .flat_map(|z| (0..WIDTH).map(move |x| peak(site, tier, x, z, trail)))
                .collect();
            let at = |x, z| grid[(z * WIDTH + x) as usize];
            for j in 0..=DEPTH {
                for i in 0..WIDTH {
                    let right = (i + 1) % WIDTH;
                    let p = at(i, j);
                    let dx = at(right, j) - at((i + WIDTH - 1) % WIDTH, j);
                    let dz = at(i, (j + 1).min(DEPTH)) - at(i, j.saturating_sub(1));
                    let n = dx.cross(dz).normalize();
                    // The marine and lake weather surveys run in warm
                    // air down to the shore. Mark their spurs with both
                    // signs so the distance shader keeps snow off them.
                    let c = if trail {
                        let rock = ((0.91 - n.y) * 2.5).clamp(0., 1.);
                        Vec3::new(-0.034, -0.058, 0.029)
                            .lerp(Vec3::new(-0.169, -0.157, 0.136), rock)
                    } else {
                        let rock = (0.74 - n.y + 0.014 * p.y).clamp(0.0, 1.0);
                        let snow = ((p.y - 76.0) * 0.073).clamp(0.0, 1.0) * n.y.powi(2);
                        Vec3::new(0.035, 0.055, 0.049)
                            .lerp(Vec3::new(0.128, 0.14, 0.154), rock)
                            .lerp(Vec3::new(0.74, 0.79, 0.83), snow)
                    };
                    let q = self.point(p, n, c);
                    if j > 0 {
                        let a = s + j * WIDTH + right;
                        self.quad(q - WIDTH, a - WIDTH, a, q);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DEPTH, Mesh, Site, WIDTH, peak};
    use crate::clouds::passage::Passage;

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
            for (index, v) in mesh.vertices.iter().enumerate() {
                let i = u32::try_from(index).unwrap();
                let layer = i / WIDTH;
                let x = i % WIDTH;
                let z = layer % (DEPTH + 1);
                let tier = layer / (DEPTH + 1);
                let p = peak(site, tier as usize, x, z, true);
                assert_eq!(v.position, p.to_array());
                let [r, g, b] = v.colour;
                assert!(r < 0. && g < 0. && b > 0.);
                high = high.max(p.y);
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
                    .all(|v| v.colour.iter().all(|&channel| channel > 0.))
            );
            assert_eq!(ordinary.indices, mesh.indices);
        }
    }
}
