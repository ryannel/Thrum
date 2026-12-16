//! First three nonconstant Neumann eigenfunctions in each angular sector.
//! Preparation confines the integer-order series to 0 <= x < 17.
use super::{BANDS, RADII, norm};

fn j(m: usize, x: f64) -> f64 {
    let half = 0.5 * x;
    let mut term = (1..=m).fold(1., |v, i| v * half / i as f64);
    let mut sum = term;
    for i in 1..=50 {
        term *= -half * half / (i * (m + i)) as f64;
        let next = sum + term;
        if next.to_bits() == sum.to_bits() {
            break;
        }
        sum = next;
    }
    sum
}

fn bessel(m: usize, x: f64) -> [f64; 2] {
    if x == 0. {
        return [f64::from(m == 0), if m == 1 { 0.5 } else { 0. }];
    }
    let value = j(m, x);
    [value, m as f64 * value / x - j(m + 1, x)]
}

fn extremum(m: usize, start: f64) -> f64 {
    let mut lo = start;
    let mut hi = lo + 0.25;
    let sign = bessel(m, lo)[1].is_sign_positive();
    for _ in 0..68 {
        if bessel(m, hi)[1].is_sign_positive() != sign {
            break;
        }
        lo = hi;
        hi += 0.25;
    }
    for _ in 0..44 {
        let middle = f64::midpoint(lo, hi);
        if bessel(m, middle)[1].is_sign_positive() == sign {
            lo = middle;
        } else {
            hi = middle;
        }
    }
    f64::midpoint(lo, hi)
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Radial {
    order: usize,
    pub k: f64,
    pub peak: f64,
    scale: f64,
}

impl Radial {
    pub(super) fn all(radius: f64) -> [Self; BANDS] {
        let mut start = 0.25;
        let mut peak = 0.;
        std::array::from_fn(|i| {
            let m = i / RADII;
            if i % RADII == 0 {
                start = 0.25;
            }
            let x = extremum(m, start);
            start = x + 0.25;
            let at_wall = j(m, x).abs();
            if i % RADII == 0 {
                peak = if m == 0 { 1. } else { at_wall };
            }
            // The radial integral of J_m(x r/R)^2 is
            // R² J_m(x)^2 (1-m²/x²)/2 at a stationary point.
            let scale = norm(m) / (at_wall * (1. - (m as f64 / x).powi(2)).sqrt());
            Self {
                order: m,
                k: x / radius,
                peak: scale * peak,
                scale,
            }
        })
    }

    /// Value, radial derivative and angular derivative amplitude.
    pub(super) fn at(self, r: f64) -> [f64; 3] {
        let [v, d] = bessel(self.order, self.k * r);
        let turn = if r > 0. {
            self.order as f64 * v / r
        } else {
            self.k * d
        };
        [v * self.scale, self.k * d * self.scale, turn * self.scale]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalized_modes_turn_at_the_circular_wall() {
        let modes = Radial::all(1.);
        for (i, k) in [
            (0, 3.831_705_970_208),
            (3, 1.841_183_781_341),
            (4, 5.331_442_773_525),
        ] {
            assert!((modes[i].k - k).abs() < 1e-10);
        }
        for band in modes {
            assert!(band.at(1.)[1].abs() < 1e-7 && band.k < 17.);
            let mut norm = 0.;
            for i in 0..2048 {
                let r = (f64::from(i) + 0.5) / 2048.;
                let value = band.at(r)[0];
                assert!(value.abs() <= band.peak + 1e-8);
                norm += value * value * r / 2048.;
            }
            if band.order == 0 {
                norm *= 2.;
            }
            assert!((norm - 1.).abs() < 1e-5, "{band:?} {norm}");
        }
    }
}
