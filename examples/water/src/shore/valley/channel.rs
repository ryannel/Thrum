//! Analytic cross-sections, sampled only while preparing the survey.
use super::Reach;

pub(super) struct Station {
    reach: Reach,
    z: f64,
    pub x: f64,
    pub width: f64,
    pub level: f64,
    depth: f64,
}

fn shelf(z: f64, at: f64, width: f64) -> f64 {
    (-((z - at) / width).powi(2)).exp()
}

impl Station {
    pub(super) fn at(reach: Reach, z: f64) -> Self {
        let (x, width, level, depth) = match reach {
            Reach::Bend => {
                let riffle = shelf(z, 21., 6.2) + shelf(z, -27., 8.5);
                let pool = shelf(z, -5., 12.5);
                let x = 11. * (z * 0.043 - 0.18).sin() + 2.3 * (z * 0.094 + 1.4).sin();
                let width = 7.6 + 1.4 * (z * 0.088).sin() + 1.3 * pool;
                let level =
                    -0.0016 * z - 0.12 * ((z - 21.) / 5.5).tanh() - 0.14 * ((z + 27.) / 7.8).tanh();
                let depth = 1.13 - 0.54 * riffle + 0.84 * pool;
                (x, width, level, depth)
            }
            Reach::Gorge => {
                let x = 6.4 * (0.059 * z + 0.9).sin() - 2.35 * (z * 0.12 - 0.3).sin();
                let width = 5.6 + 1.3 * (0.13 * z).cos() + 0.58 * (0.26 * z).sin();
                let level =
                    -0.006 * z - 0.23 * ((z - 7.5) / 4.2).tanh() - 0.25 * ((z + 36.) / 5.2).tanh();
                let depth = 1.51 + 0.29 * (z * 0.11 + 0.5).sin()
                    - 0.73 * shelf(z, 7.5, 6.4)
                    - 0.58 * shelf(z, -36., 7.5);
                (x, width, level, depth)
            }
        };
        Self {
            reach,
            z,
            x,
            width,
            level,
            depth,
        }
    }

    pub(super) fn bed(&self, x: f64) -> f64 {
        let z = self.z;
        let dx = x - self.x;
        let off = dx.abs() - self.width;
        let g = (0.73 * x - 0.28 * z).sin() * (0.46 * z + 0.4 * x).cos();
        let gravel =
            0.063 * g + 0.035 * (1.68 * x + 2.42 * z).sin() + 0.022 * (z * 4.76 - 0.43 * x).cos();
        let bank = off.max(0.);
        let rise = if off < 0. {
            let bend = (0.071 * z).cos();
            let u = dx / self.width;
            let bar = shelf(z, 13., 5.3) * shelf(u, -0.45, 0.27)
                + shelf(z, -11., 4.7) * shelf(u, 0.32, 0.35);
            -self.depth * (1. - u * u) * (1. + 0.41 * bend * u) + 0.39 * bar
        } else {
            let spur = (z * 0.17 + 0.54 * (x * 0.24).sin()).cos() + 0.26 * g;
            let side = (x * 0.085 - z * 0.023).sin().midpoint(spur);
            let wall = (bank - 3.5 + 1.45 * spur).max(0.);
            let toe = 0.29 * bank + 0.04 * bank.min(2.0) * spur;
            // A dry talus apron leads to blocky outcrops. Never
            // perturb the wetted bed or close the chart's dry margin.
            let rough = ridge(x * 0.34, z * 0.41);
            let crag = ridge(z * 0.83, x * 0.71);
            let seam = 1.6 * rough + 0.6 * crag + 2.6 * ridge(0.13 * x, 0.18 * z);
            let slope = match self.reach {
                Reach::Bend => {
                    wall * (0.16 + 0.0014 * wall) * (1. + 0.7 * side)
                        + (wall * 0.18).min(1.) * seam * 0.56
                }
                Reach::Gorge => {
                    let cut = 1. - (-0.15 * wall).exp();
                    let tower = cut * (18. + 7.5 * side + 2.1 * seam);
                    let strata = tower / 2.95 + 0.21 * (x + z * 0.17) + 0.38 * rough;
                    let p = strata - strata.floor();
                    let t = ((p - 0.18) / 0.42).clamp(0., 1.);
                    let ledge = t * t * (3. - 2. * t) - p;
                    tower + cut * (2.18 * ledge + 0.88 * crag)
                }
            };
            toe + slope.max(0.)
        };
        let ends = ((z.abs() - 104.5) * 2.).clamp(0., 4.);
        self.level + rise + gravel + ends
    }
}

// Ridged, irregular relief at surveyed nodes. The game samples the
// resulting bed, never this generator, while walking or reflecting.
fn ridge(x: f64, z: f64) -> f64 {
    let knot = |a: f64, b: f64| {
        let v = (a * 49.3183 + b * 197.013).sin() * 43167.218;
        v - v.floor() - 0.5
    };
    let i = x.floor();
    let j = z.floor();
    let curve = |t: f64| t * t * (3. - 2. * t);
    let u = curve(x - i);
    let v = curve(z - j);
    let row = |b| (1. - u) * knot(i, b) + u * knot(i + 1., b);
    0.48 - 2.8 * ((1. - v) * row(j) + v * row(j + 1.)).abs()
}
