use crate::{Cascade, Component, GRAVITY, SeaError};
use std::{
    f64::consts::{PI, TAU},
    sync::Arc,
};

const SPLIT: f64 = TAU / 20.0;
const MIN_K: f64 = 1e-5;
const LONG_RADIAL: u32 = 24;
const DIRECTIONS: u32 = 8;

/// A narrow Gaussian swell train in log wavenumber (standard deviation 0.08,
/// support truncated at eight standard deviations, below f64 power resolution).
#[derive(Clone, Copy, Debug)]
pub struct Swell {
    /// Significant height in metres.
    pub significant_height: f64,
    /// Peak wavelength in metres, inside the represented spectrum.
    pub wavelength: f64,
    /// Travel direction in radians.
    pub direction: f64,
}

/// Physical driving inputs, independent of any game's named settings.
#[derive(Clone, Debug)]
pub struct Forcing {
    /// Wind at ten metres, metres per second (nonnegative).
    pub wind_speed: f64,
    /// Wind travel direction in radians.
    pub wind_direction: f64,
    /// Fetch in metres (positive).
    pub fetch: f64,
    /// Superposed swell trains.
    pub swells: Vec<Swell>,
}

impl Forcing {
    /// Height variance in the long band and the three cascade bands, without
    /// allocating Fourier modes. Uses log-k quadrature over the profile's bands.
    /// # Errors
    /// Rejects nonfinite or out-of-range physical forcing.
    pub fn band_variances(&self) -> Result<[f64; 4], SeaError> {
        self.validate()?;
        let edges = [
            MIN_K,
            SPLIT,
            PI * 256.0 / 160.0,
            PI * 256.0 / (37.0 * 1.001_f64.sqrt()),
            PI * 256.0 / (9.0 * 1.003_f64.sqrt()),
        ];
        Ok(std::array::from_fn(|band| {
            integrate(edges[band], edges[band + 1], 12288, |k| self.log_density(k))
        }))
    }

    fn validate(&self) -> Result<(), SeaError> {
        if !self.wind_speed.is_finite()
            || self.wind_speed < 0.0
            || !self.wind_direction.is_finite()
            || !self.fetch.is_finite()
            || self.fetch <= 0.0
            || self.swells.iter().any(|s| {
                !s.significant_height.is_finite()
                    || s.significant_height < 0.0
                    || !s.wavelength.is_finite()
                    || !(0.1..=10000.0).contains(&s.wavelength)
                    || !s.direction.is_finite()
            })
        {
            return Err(SeaError::InvalidInput);
        }
        Ok(())
    }

    /// Omnidirectional variance density per unit log wavenumber.
    /// Fetch-limited JONSWAP, approaching Pierson–Moskowitz at full development.
    /// The frequency-to-log-k Jacobian is omega/2 for deep water.
    pub fn log_density(&self, k: f64) -> f64 {
        let mut density = self.wind_log_density(k);
        for swell in &self.swells {
            let u = (k / (TAU / swell.wavelength)).ln() / 0.08;
            if u.abs() <= 8.0 {
                density += (swell.significant_height / 4.0).powi(2) * (-0.5 * u * u).exp()
                    / (0.08 * TAU.sqrt());
            }
        }
        density
    }

    fn wind_log_density(&self, k: f64) -> f64 {
        let mut density = 0.0;
        if self.wind_speed > 0.0 {
            let dimensionless_fetch = self.fetch * GRAVITY / self.wind_speed.powi(2);
            let omega_pm = 0.877 * GRAVITY / self.wind_speed;
            let omega_peak = (22.0 * GRAVITY / self.wind_speed
                * dimensionless_fetch.powf(-1.0 / 3.0))
            .max(omega_pm);
            let alpha = (0.076 * dimensionless_fetch.powf(-0.22)).max(0.0081);
            let gamma: f64 = if omega_peak > omega_pm { 3.3 } else { 1.0 };
            let omega = (GRAVITY * k).sqrt();
            let sigma: f64 = if omega <= omega_peak { 0.07 } else { 0.09 };
            let peak = (-0.5 * ((omega / omega_peak - 1.0) / sigma).powi(2)).exp();
            density = 0.5 * alpha * GRAVITY.powi(2) / omega.powi(4)
                * (-1.25 * (omega_peak / omega).powi(4)).exp()
                * gamma.powf(peak);
        }
        density
    }

    fn directional_density(&self, k: f64, angle: f64) -> f64 {
        // The wind loses directionality toward the short-wave tail. The peak
        // and swell use normalized cosine-power spreading (s=10 and s=25),
        // rather than treating a swell as eight broadly crossing trains.
        let b = 0.95 / (1.0 + k / SPLIT);
        let mut value = self.wind_log_density(k)
            * ((1.0 - b) / TAU + b * spreading(angle - self.wind_direction, 10));
        for swell in &self.swells {
            value += swell_density(*swell, k) * spreading(angle - swell.direction, 25);
        }
        value
    }
}

fn swell_density(swell: Swell, k: f64) -> f64 {
    let u = (k / (TAU / swell.wavelength)).ln() / 0.08;
    if u.abs() > 8.0 {
        return 0.0;
    }
    (swell.significant_height / 4.0).powi(2) * (-0.5 * u * u).exp() / (0.08 * TAU.sqrt())
}

fn spreading(angle: f64, exponent: i32) -> f64 {
    // Integral cos^(2s)(theta/2) dtheta = 2pi * C(2s,s) / 4^s.
    let normalization = match exponent {
        10 => 1_048_576.0 / (TAU * 184_756.0),
        25 => 1_125_899_906_842_624.0 / (TAU * 126_410_606_437_752.0),
        _ => unreachable!("the physical profile uses two fixed spreads"),
    };
    normalization * (angle * 0.5).cos().powi(2 * exponent)
}

fn long_weights(direction: f64, exponent: i32) -> [f64; 8] {
    let mut weights = std::array::from_fn(|i| {
        let angle = TAU * (f64::from(u32::try_from(i).expect("eight directions")) + 0.5)
            / f64::from(DIRECTIONS);
        spreading(angle - direction, exponent)
    });
    let total: f64 = weights.iter().sum();
    for weight in &mut weights {
        *weight /= total;
    }
    weights
}

/// One finite physical profile, with immutable sample identities across forcing changes.
/// Heights represent k in [1e-5, finest Nyquist); the shorter tail is slope variance.
#[derive(Clone, Debug)]
pub struct Spectrum {
    /// At most 192 nonperiodic components, all wavelengths at least 20 m.
    pub long: Vec<Component>,
    /// Three disjoint bands on their own Fourier lattices.
    pub cascades: [Cascade; 3],
    /// Unresolved short-wave slope variance (not height displacement).
    pub tail_slope_variance: f64,
}

impl Spectrum {
    /// A still field with no spectral components or slope tail.
    #[must_use]
    pub fn still() -> Self {
        Self {
            long: Vec::new(),
            cascades: [160.0, 37.0, 9.0]
                .map(|length| Cascade::from_components(length, None, Vec::new())),
            tail_slope_variance: 0.0,
        }
    }

    /// Construct the fixed 192-component / three 256-square cascade profile.
    /// Quadrature: composite midpoint in log k, 512 subintervals per long cell;
    /// lattice weights are conservatively normalized to that band's integral.
    ///
    /// # Errors
    /// Rejects nonfinite or out-of-range physical inputs.
    pub fn build(forcing: &Forcing) -> Result<Self, SeaError> {
        forcing.validate()?;
        let lengths = [160.0, 37.0 * 1.001_f64.sqrt(), 9.0 * 1.003_f64.sqrt()];
        let edges = [
            SPLIT,
            PI * 256.0 / lengths[0],
            PI * 256.0 / lengths[1],
            PI * 256.0 / lengths[2],
        ];
        let mut long = Vec::with_capacity(192);
        // The eight-direction quadrature cannot integrate a narrow lobe by
        // midpoint alone. Normalize its sampled weights once, so turning a
        // swell never changes its energy or its declared significant height.
        let wind_weights = long_weights(forcing.wind_direction, 10);
        let swell_weights: Vec<_> = forcing
            .swells
            .iter()
            .map(|swell| long_weights(swell.direction, 25))
            .collect();
        let width = (SPLIT / MIN_K).ln() / f64::from(LONG_RADIAL);
        for radial in 0..LONG_RADIAL {
            let low = MIN_K * (f64::from(radial) * width).exp();
            let high = low * width.exp();
            for direction in 0..DIRECTIONS {
                // Irrational offsets avoid harmonics without moving cell ownership.
                let id = radial * DIRECTIONS + direction;
                let angle = TAU * (f64::from(direction) + 0.5) / f64::from(DIRECTIONS);
                let offset = 0.25 + 0.5 * (f64::from(id + 1) * 2.0_f64.sqrt()).fract();
                let k = low * (width * offset).exp();
                let at = usize::try_from(direction).map_err(|_| SeaError::InvalidInput)?;
                let power = integrate(low, high, 512, |v| {
                    let b = 0.95 / (1.0 + v / SPLIT);
                    let wind = forcing.wind_log_density(v)
                        * ((1.0 - b) / f64::from(DIRECTIONS) + b * wind_weights[at]);
                    wind + forcing
                        .swells
                        .iter()
                        .zip(&swell_weights)
                        .map(|(swell, weights)| swell_density(*swell, v) * weights[at])
                        .sum::<f64>()
                });
                long.push(Component {
                    wave_vector: [k * angle.cos(), k * angle.sin()],
                    amplitude: (2.0 * power).sqrt(),
                    phase: phase(id),
                });
            }
        }
        let cascades = std::array::from_fn(|band| {
            let length = lengths[band];
            let step = TAU / length;
            let mut modes = Vec::new();
            for zi in 0..255_u32 {
                for xi in 0..255_u32 {
                    let kx = (f64::from(xi) - 127.0) * step;
                    let kz = (f64::from(zi) - 127.0) * step;
                    let k = kx.hypot(kz);
                    if k >= edges[band] && k < edges[band + 1] {
                        let power =
                            forcing.directional_density(k, kz.atan2(kx)) / k.powi(2) * step.powi(2);
                        modes.push(Component {
                            wave_vector: [kx, kz],
                            amplitude: (2.0 * power).sqrt(),
                            phase: phase([65_536_u32, 131_072, 196_608][band] + zi * 255 + xi),
                        });
                    }
                }
            }
            let target = integrate(edges[band], edges[band + 1], 8192, |k| {
                forcing.log_density(k)
            });
            let actual: f64 = modes.iter().map(|c| c.amplitude.powi(2) * 0.5).sum();
            let scale = if actual > 0.0 {
                (target / actual).sqrt()
            } else {
                0.0
            };
            for mode in &mut modes {
                mode.amplitude *= scale;
            }
            Cascade::from_components(length, Some(TAU / edges[band]), modes)
        });
        // The gravity-only spectrum's slope tail diverges logarithmically. A
        // declared 1 cm cutoff bounds this model; capillarity is outside it.
        let tail_slope_variance = integrate(edges[3], TAU / 0.01, 4096, |k| {
            forcing.log_density(k) * k * k
        });
        Ok(Self {
            long,
            cascades,
            tail_slope_variance,
        })
    }

    /// Replace a prepared basis's amplitudes in long-band then cascade order.
    /// The worker sends powers over the wire without repeating static phase identities.
    ///
    /// # Errors
    /// Refuses invalid amplitudes, tail slope variance, or a mismatched component count.
    pub fn with_amplitudes(
        &self,
        amplitudes: &[f64],
        tail_slope_variance: f64,
    ) -> Result<Self, SeaError> {
        let count = self.long.len()
            + self
                .cascades
                .iter()
                .map(|band| band.components().len())
                .sum::<usize>();
        if amplitudes.len() != count
            || !tail_slope_variance.is_finite()
            || tail_slope_variance < 0.0
            || amplitudes
                .iter()
                .any(|value| !value.is_finite() || *value < 0.0)
        {
            return Err(SeaError::InvalidInput);
        }
        let mut target = self.clone();
        let waves = target
            .long
            .iter_mut()
            .chain(target.cascades.iter_mut().flat_map(Cascade::components_mut));
        for (wave, &amplitude) in waves.zip(amplitudes) {
            wave.amplitude = amplitude;
        }
        target.tail_slope_variance = tail_slope_variance;
        Ok(target)
    }

    /// Height variance in the analytic long band and each of the three cascades.
    #[must_use]
    pub fn band_variances(&self) -> [f64; 4] {
        [
            self.long.iter().map(|c| 0.5 * c.amplitude.powi(2)).sum(),
            self.cascades[0].variance(),
            self.cascades[1].variance(),
            self.cascades[2].variance(),
        ]
    }

    fn same_basis(&self, other: &Self) -> bool {
        same_components(&self.long, &other.long)
            && self.cascades.iter().zip(&other.cascades).all(|(a, b)| {
                a.length().to_bits() == b.length().to_bits()
                    && a.longest_wavelength().map(f64::to_bits)
                        == b.longest_wavelength().map(f64::to_bits)
                    && same_components(a.components(), b.components())
            })
    }

    /// Total represented height variance, metres squared.
    pub fn variance(&self) -> f64 {
        let [long, outer, middle, inner] = self.band_variances();
        long + (outer + middle + inner)
    }

    /// Significant height, four times the height standard deviation.
    pub fn significant_height(&self) -> f64 {
        4.0 * self.variance().sqrt()
    }
}

fn phase(id: u32) -> f64 {
    // A linear phase in lattice indices only translates a coherent wave packet.
    // SplitMix64's avalanche makes neighboring modes independent, while retaining
    // exactly the same phase identities across forcing transitions and recipes.
    let mut bits = u64::from(id).wrapping_add(0x9e37_79b9_7f4a_7c15);
    bits = (bits ^ (bits >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    bits = (bits ^ (bits >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    bits ^= bits >> 31;
    TAU * ((bits >> 11) as f64) * (1.0 / 9_007_199_254_740_992.0)
}

fn integrate(low: f64, high: f64, count: u32, f: impl Fn(f64) -> f64) -> f64 {
    let step = (high / low).ln() / f64::from(count);
    (0..count)
        .map(|i| f(low * ((f64::from(i) + 0.5) * step).exp()) * step)
        .sum()
}

fn same_components(a: &[Component], b: &[Component]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a.wave_vector.map(f64::to_bits) == b.wave_vector.map(f64::to_bits)
                && a.phase.to_bits() == b.phase.to_bits()
        })
}

fn blend_components(
    value: &mut [Component],
    start: &[Component],
    target: &[Component],
    weight: f64,
) {
    for ((out, start), target) in value.iter_mut().zip(start).zip(target) {
        let power = start.amplitude.powi(2) * (1.0 - weight) + target.amplitude.powi(2) * weight;
        out.amplitude = power.sqrt();
    }
}

/// Phase-preserving power response `P(t)=target+(start-target)*exp(-t/tau)`.
/// Retargeting snapshots the current powers, so repeated changes are continuous.
#[derive(Debug)]
pub struct Transition {
    start: Arc<Spectrum>,
    target: Arc<Spectrum>,
    start_time: f64,
    response_seconds: f64,
}

impl Transition {
    /// Begin a response between two spectra with identical vector/phase identities.
    /// # Errors
    /// Rejects incompatible profiles, nonfinite time, or nonpositive response time.
    pub fn new(
        start: Spectrum,
        target: Spectrum,
        time: f64,
        response_seconds: f64,
    ) -> Result<Self, SeaError> {
        Self::from_shared(Arc::new(start), Arc::new(target), time, response_seconds)
    }

    /// Begin a response using prepared spectra whose allocations can be shared by readers.
    /// # Errors
    /// Rejects incompatible profiles, nonfinite time, or nonpositive response time.
    pub fn from_shared(
        start: Arc<Spectrum>,
        target: Arc<Spectrum>,
        time: f64,
        response_seconds: f64,
    ) -> Result<Self, SeaError> {
        if !time.is_finite()
            || !response_seconds.is_finite()
            || response_seconds <= 0.0
            || (!Arc::ptr_eq(&start, &target) && !start.same_basis(&target))
        {
            return Err(SeaError::InvalidInput);
        }
        Ok(Self {
            start,
            target,
            start_time: time,
            response_seconds,
        })
    }

    /// Powers reached when this response began.
    #[must_use]
    pub fn start(&self) -> &Spectrum {
        &self.start
    }

    /// Powers approached by this response.
    #[must_use]
    pub fn target(&self) -> &Spectrum {
        &self.target
    }

    /// Positive time constant of the exponential power response, in world seconds.
    #[must_use]
    pub fn response_seconds(&self) -> f64 {
        self.response_seconds
    }

    /// World time at which the start powers were sampled.
    #[must_use]
    pub fn effective_time(&self) -> f64 {
        self.start_time
    }

    /// Fraction of target power at an absolute world time.
    /// # Errors
    /// Rejects a nonfinite time.
    pub fn weight_at(&self, time: f64) -> Result<f64, SeaError> {
        if !time.is_finite() {
            return Err(SeaError::InvalidInput);
        }
        Ok(-(-((time - self.start_time).max(0.0)) / self.response_seconds).exp_m1())
    }

    /// Sample just the analytic components at the requested world time.
    /// # Errors
    /// Rejects a nonfinite time.
    pub fn long_at(&self, time: f64) -> Result<Vec<Component>, SeaError> {
        let weight = self.weight_at(time)?;
        let mut long = self.start.long.clone();
        blend_components(&mut long, &self.start.long, &self.target.long, weight);
        Ok(long)
    }

    /// Snapshot powers at an absolute time. Before the start, returns the start.
    /// # Errors
    /// Rejects a nonfinite time.
    pub fn at(&self, time: f64) -> Result<Spectrum, SeaError> {
        let weight = self.weight_at(time)?;
        let mut value = self.start.as_ref().clone();
        self.blend_into(&mut value, weight);
        Ok(value)
    }

    /// Blend into an existing spectrum without allocating or cloning a spectrum.
    /// The output must have the same component identities as this transition.
    /// # Errors
    /// Rejects nonfinite time or a different output profile, leaving the output unchanged.
    pub fn at_into(&self, time: f64, value: &mut Spectrum) -> Result<(), SeaError> {
        let weight = self.weight_at(time)?;
        if !value.same_basis(&self.start) {
            return Err(SeaError::InvalidInput);
        }
        self.blend_into(value, weight);
        Ok(())
    }

    fn blend_into(&self, value: &mut Spectrum, weight: f64) {
        blend_components(&mut value.long, &self.start.long, &self.target.long, weight);
        for ((out, a), b) in value
            .cascades
            .iter_mut()
            .zip(&self.start.cascades)
            .zip(&self.target.cascades)
        {
            blend_components(out.components_mut(), a.components(), b.components(), weight);
        }
        value.tail_slope_variance = self.start.tail_slope_variance * (1.0 - weight)
            + self.target.tail_slope_variance * weight;
    }
}
