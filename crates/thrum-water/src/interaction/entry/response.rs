//! Fixed-tick force estimate for the short waves emitted at entry.
//! Integrate the prescribed source history at a point in unbounded deep
//! water. No evolving surface or dependency on the presentation cadence.
use super::{DENSITY, Impulse};
use crate::interaction::{CELL_METRES, GRAVITY, NEAR};
use glam::DVec2;
use std::{collections::VecDeque, f64::consts::TAU, sync::LazyLock};

const SUPPORT: usize = 24;
const RESOLUTION: usize = 8;
const SIDE: usize = SUPPORT * RESOLUTION + 1;
const CAPACITY: usize = 192;

// For wave number k, q = k sigma and u = sqrt(q), reduce the angular
// integral of exp(i k.x) to J0(q r) and integrate in u. Both r and t
// are dimensionless. The scale and sign are applied once at emission.
static KERNEL: LazyLock<Vec<[f64; SIDE]>> = LazyLock::new(|| {
    const RADIAL: u32 = 64;
    const ANGULAR: u32 = 48;
    let mut table = vec![[0.; SIDE]; SIDE];
    let du = 6_f64.sqrt() / f64::from(RADIAL);
    for i in 0..RADIAL {
        let u = (f64::from(i) + 0.5) * du;
        let q = u * u;
        let weight = 2. * q * q * (-0.5 * q * q).exp() * du / f64::from(ANGULAR);
        let mut bessel = [0.; SIDE];
        for j in 0..ANGULAR {
            let theta = TAU * (f64::from(j) + 0.5) / (4. * f64::from(ANGULAR));
            let step = DVec2::from_angle(q * theta.cos() / RESOLUTION as f64);
            let mut phase = DVec2::X;
            for x in &mut bessel {
                *x += phase.x;
                phase = phase.rotate(step);
            }
        }
        let step = DVec2::from_angle(u / RESOLUTION as f64);
        let mut phase = DVec2::X;
        for row in &mut table {
            let a = weight * phase.y;
            for (sum, v) in row.iter_mut().zip(&bessel) {
                *sum += a * v;
            }
            phase = phase.rotate(step);
        }
    }
    table
});

fn edge(x: f64) -> f64 {
    (5. * (1. - x / SUPPORT as f64)).clamp(0., 1.)
}

fn sample(r: f64, t: f64) -> f64 {
    if !(0.0..SUPPORT as f64).contains(&r) || !(0.0..SUPPORT as f64).contains(&t) {
        return 0.;
    }
    let x = r * RESOLUTION as f64;
    let y = t * RESOLUTION as f64;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "take the lower grid index inside the half-open, nonnegative support"
    )]
    let (i, j) = (x as usize, y as usize);
    let at = |row: &[f64; SIDE]| row[i] + x.fract() * (row[i + 1] - row[i]);
    let a = at(&KERNEL[j]);
    (a + y.fract() * (at(&KERNEL[j + 1]) - a)) * edge(r) * edge(t)
}

struct Pair {
    centre: DVec2,
    offset: DVec2,
    inverse_width: f64,
    frequency: f64,
    time: f64,
    scale: f64,
}

impl Pair {
    fn height(&self, point: DVec2) -> f64 {
        let x = (point - self.centre) * self.inverse_width;
        if x.length_squared() >= ((SUPPORT + 1) * (SUPPORT + 1)) as f64 {
            return 0.;
        }
        let a = sample((x - self.offset).length(), self.time);
        let b = sample((x + self.offset).length(), self.time);
        self.scale * (a - b)
    }
}

pub(super) struct History(VecDeque<Pair>);

impl History {
    pub(super) fn new() -> Self {
        LazyLock::force(&KERNEL);
        Self(VecDeque::with_capacity(CAPACITY))
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    pub(super) fn advance(&mut self, dt: f64, current: [f64; 2]) {
        let shift = DVec2::from_array(current) * dt;
        self.0.retain_mut(|p| {
            p.time += dt * p.frequency;
            p.centre += shift;
            p.scale *= 0.997;
            p.time < SUPPORT as f64
        });
    }

    pub(super) fn emit(&mut self, impulse: Impulse, direction: DVec2, dt: f64) {
        // Match the near grid's tent variance. The pair spans two source
        // radii even after filtering. The solver splits a kick equally
        // before and after the step, so use its time centroid here.
        let width = (impulse.radius.powi(2) + f64::from(CELL_METRES[NEAR]).powi(2) / 6.).sqrt();
        let frequency = (f64::from(GRAVITY) / width).sqrt();
        let mass = TAU * f64::from(DENSITY) * width.powi(3);
        if self.0.len() == CAPACITY {
            self.0.pop_front();
        }
        self.0.push_back(Pair {
            centre: DVec2::from_array(impulse.place),
            offset: direction * (impulse.radius / width),
            inverse_width: 1. / width,
            frequency,
            time: 0.5 * dt * frequency,
            scale: -0.997 * impulse.vertical / (mass * frequency),
        });
    }

    pub(super) fn height(&self, point: [f64; 2]) -> f64 {
        let point = DVec2::from_array(point);
        self.0.iter().map(|p| p.height(point)).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_rate_is_the_radial_gaussian_moment() {
        // At the origin, dF/dt at zero is integral q² exp(-q²/2) dq.
        let dt = 1. / RESOLUTION as f64;
        let exact = TAU.sqrt() * 0.5;
        assert!((sample(0., dt) / dt - exact).abs() < 0.006);
        assert_eq!(sample(0., 0.), 0.);
        assert_eq!(sample(0., SUPPORT as f64), 0.);
        assert_eq!(sample(SUPPORT as f64, 0.5), 0.);
    }

    #[test]
    fn a_pair_travels_with_the_water_and_does_not_change_volume() {
        let mut h = History::new();
        let impulse = Impulse {
            id: 1,
            tick: 1,
            place: [0.; 2],
            radius: 0.25,
            vertical: 1.,
        };
        let dt = 1. / 60.;
        h.emit(impulse, DVec2::X, dt);
        assert!(h.height([0.25, 0.]) < 0.);
        for _ in 0..15 {
            h.advance(dt, [2., 0.]);
        }
        for i in 0..48 {
            let d = 0.125 * f64::from(i);
            assert!((h.height([0.5 - d, 0.]) + h.height([0.5 + d, 0.])).abs() < 1e-14);
        }
        assert!(h.height([0.75, 0.]) < -1e-5);
        h.advance(5., [0.; 2]);
        assert!(h.0.is_empty());
    }
}
