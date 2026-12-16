//! Finite-depth incident wave. Fourier collocation in the moving frame,
//! after Rienecker & Fenton. Scaling by depth and gravity keeps the small
//! dense solve independent of units. There is no mean transport through
//! the tank. The imposed free-surface variance is the spectral component's.
use super::{G, Node};
use std::f64::consts::PI;

const HARMONICS: usize = 16;
const SPEED: usize = 2 * HARMONICS;
const CURRENT: usize = SPEED + 1;
const HEAD: usize = SPEED + 2;
const SIZE: usize = HEAD + 1;
type Coefficients = [f64; SIZE];

pub(super) struct Train {
    depth: f64,
    omega: f64,
    coef: Coefficients,
}
#[derive(Default)]
struct Sample {
    y: f64,
    phi: f64,
    u: f64,
    w: f64,
    psi: f64,
}

impl Train {
    pub(super) fn wavenumber(&self) -> f64 {
        self.omega / self.coef[SPEED] / self.depth
    }
    fn sample(&self, theta: f64) -> Sample {
        let p = &self.coef;
        let k = self.omega / p[SPEED];
        let y = (0..HARMONICS)
            .map(|i| p[i] * ((i + 1) as f64 * theta).cos())
            .sum::<f64>();
        let mut result = Sample {
            y,
            psi: (p[CURRENT] - p[SPEED]) * (1.0 + y),
            u: p[CURRENT],
            ..Default::default()
        };
        for i in 0..HARMONICS {
            let j = (i + 1) as f64;
            let wave = j * k;
            let (s, c) = (j * theta).sin_cos();
            // Ratio to cosh(j k h), stable even over very deep water.
            let b = p[i + HARMONICS] / (1.0 + (-2.0 * wave).exp());
            let top = b * (wave * y).exp();
            let bottom = b * (-wave * (2.0 + y)).exp();
            let even = top + bottom;
            let odd = top - bottom;
            result.psi += odd * c;
            result.u += wave * even * c;
            result.w += wave * odd * s;
            result.phi += even * s;
        }
        result
    }
    fn defect(&self, amplitude: f64) -> Coefficients {
        let c = self.coef[SPEED];
        let mut r = [0.; SIZE];
        for j in 0..=HARMONICS {
            let q = self.sample(PI * j as f64 / HARMONICS as f64);
            r[2 * j] = q.psi + c;
            r[2 * j + 1] = q.y + f64::midpoint((q.u - c).powi(2), q.w * q.w) - self.coef[HEAD];
        }
        r[SIZE - 1] = (self.coef[..HARMONICS].iter().map(|x| x * x).sum::<f64>()
            - amplitude * amplitude)
            / (2.0 * amplitude);
        r
    }
    pub(super) fn solve(omega: f64, depth: f64, amplitude: f64, linear_k: f64) -> Option<Self> {
        let mut q = Self {
            depth,
            omega: omega * (depth / G).sqrt(),
            coef: [0.; SIZE],
        };
        let c = q.omega / (depth * linear_k);
        q.coef[SPEED] = c;
        q.coef[HEAD] = 0.5 * c * c;
        let a = amplitude / depth;
        for level in 1..=6 {
            let target = a * f64::from(level) / 6.;
            q.coef[0] += a / 6.;
            q.coef[HARMONICS] += a / (6. * q.omega);
            q.refine(target)?;
        }
        Some(q)
    }
    fn refine(&mut self, target: f64) -> Option<()> {
        for _ in 0..15 {
            let r = self.defect(target);
            if r.iter().all(|e| e.abs() < 2.0e-11) {
                return Some(());
            }
            let mut jac = [[0.; SIZE]; SIZE];
            for (j, b) in self.coef.into_iter().enumerate() {
                let h = 1e-6 * b.abs().max(target);
                self.coef[j] = b + h;
                let plus = self.defect(target);
                self.coef[j] = b - h;
                let minus = self.defect(target);
                self.coef[j] = b;
                for i in 0..SIZE {
                    jac[i][j] = (plus[i] - minus[i]) / (2. * h);
                }
            }
            let step = solve_linear(jac, r)?;
            for (value, change) in self.coef.iter_mut().zip(step) {
                *value -= change;
            }
            if self.coef[SPEED] <= 0. || self.coef.iter().any(|e| !e.is_finite()) {
                return None;
            }
        }
        None
    }
}

fn solve_linear(mut a: [Coefficients; SIZE], mut b: Coefficients) -> Option<Coefficients> {
    for i in 0..SIZE {
        let p = (i..SIZE).max_by(|&j, &k| a[j][i].abs().total_cmp(&a[k][i].abs()))?;
        if a[p][i].abs() < 1.0e-13 {
            return None;
        }
        a.swap(i, p);
        b.swap(i, p);
        b[i] /= a[i][i];
        let pivot = a[i][i];
        for e in &mut a[i][i..] {
            *e /= pivot;
        }
        for j in 0..SIZE {
            if j != i {
                let ratio = a[j][i];
                let pivot = a[i];
                for (value, &entry) in a[j][i..].iter_mut().zip(&pivot[i..]) {
                    *value -= entry * ratio;
                }
                b[j] -= b[i] * ratio;
            }
        }
    }
    Some(b)
}

impl Train {
    // A centred half-wave on either side of the crest, with a symmetric
    // relaxation at the two troughs. Opposite weights a wavelength apart
    // add to exactly one. This preserves the zero mean of every harmonic.
    pub(super) fn initial(&self, n: usize, step: f64, entry: f64) -> Vec<Node> {
        let k = self.wavenumber();
        let scale = (G * self.depth).sqrt();
        let mut nodes = Vec::with_capacity(n + 1);
        let mut phi = 0.;
        let mut last_weight = 0.;
        let mut last_phi = 0.;
        for i in 0..=n {
            let x = i as f64 * step;
            let s = x - entry;
            let r = ((entry - s.abs()) / (2.0 * (entry - PI / k))).clamp(0., 1.);
            let weight = r * r * (3. - 2. * r);
            let q = self.sample(k * s);
            let potential = q.phi * self.depth * scale + self.coef[CURRENT] * s * scale;
            if i > 0 {
                phi += f64::midpoint(last_weight, weight) * (potential - last_phi);
            }
            last_weight = weight;
            last_phi = potential;
            nodes.push(Node::new(x, self.depth * q.y * weight, phi));
        }
        nodes
    }
}
impl Train {
    pub(super) fn before(&self, s: f64, t: f64, entry: f64) -> super::Response {
        let scale = (G * self.depth).sqrt();
        let x = s - scale * self.coef[SPEED] * t;
        let k = self.wavenumber();
        let r = ((entry - x.abs()) / (2.0 * (entry - PI / k))).clamp(0., 1.);
        let weight = r * r * (3. - 2. * r);
        let q = self.sample(k * x);
        [
            0.,
            q.y * self.depth * weight,
            q.u * scale * weight,
            q.w * scale * weight,
        ]
    }
}
