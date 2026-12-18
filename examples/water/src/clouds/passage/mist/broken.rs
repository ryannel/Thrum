//! A thermal observation at the fixed valley station. The layer and its
//! extinction come from the same headless weather field as the visible sky.
//! The observer may move independently of the station.

use super::{NIGHT_START, Passage, SUNRISE_BEARING};
use thrum_cloud_model::{
    Error, Front, FrontFrame, Ground, GroundRadiation, Parameters, Sounding, State,
};
use thrum_clouds::front_extinction;

#[cfg(test)]
mod tests;

const WINDOW: u32 = 32;
const INTERVAL: f64 = 4.0;
const ALBEDO: f64 = 0.2;

/// A short average of the longwave loss seen by the ground.
/// The Sun has a separate directional measurement with no such average.
pub(in crate::clouds::passage) struct Station {
    source: Front,
    frame: FrontFrame,
    parameters: Parameters,
    air: Sounding,
    control: bool,
    last: Option<u32>,
    losses: [f64; WINDOW as usize],
    reading: Option<GroundRadiation>,
}

impl Station {
    pub(super) fn new(take: Passage) -> Result<Option<Self>, Error> {
        if !take.broken_sky() {
            return Ok(None);
        }
        let forcing = take.forcing();
        let source = take.front()?;
        let initial = State::new(forcing.parameters, 2., 0)?;
        let frame = source.frame(&initial);
        let mut station = Self {
            source,
            frame,
            parameters: forcing.parameters,
            air: forcing.air,
            control: take.control,
            last: None,
            losses: [0.; WINDOW as usize],
            reading: None,
        };
        station.read(take.start.saturating_sub(1) / 4, None)?;
        Ok(Some(station))
    }

    pub(in crate::clouds::passage) fn radiation(&self) -> Option<GroundRadiation> {
        self.reading
    }

    /// Only the initial history assumes steady forcing. During playback
    /// take the actual cloud state committed at each observation.
    fn sample(&mut self, bin: u32, live: Option<&State>) -> Result<GroundRadiation, Error> {
        let age = f64::from(bin) * INTERVAL;
        let epoch;
        let weather = if let Some(state) = live {
            state
        } else {
            epoch = State::new(self.parameters, 2., 0)?.with_steady_history(age)?;
            &epoch
        };
        self.source.sample_into(weather, &mut self.frame);
        let layer = Overhead::new(&self.frame);
        let a = layer.emission(2 * bin)?;
        let b = layer.emission(2 * bin + 1)?;
        let absorbed = layer.heating(sun(age), self.control)?;
        let radiation = GroundRadiation::low_cloud(self.air, layer.base, a.midpoint(b), absorbed)?;
        self.losses[(bin % WINDOW) as usize] = radiation.sky_loss;
        Ok(radiation)
    }

    fn read(&mut self, bin: u32, live: Option<&State>) -> Result<GroundRadiation, Error> {
        if self.last == Some(bin)
            && let Some(flux) = self.reading
        {
            return Ok(flux);
        }
        if self.last.and_then(|n| n.checked_add(1)) != Some(bin) {
            self.losses.fill(0.);
            for k in bin.saturating_sub(WINDOW - 1)..bin {
                self.sample(k, None)?;
            }
        }
        let mut flux = self.sample(bin, live)?;
        flux.sky_loss = self.losses.iter().sum::<f64>() / f64::from(WINDOW.min(bin + 1));
        self.reading = Some(flux);
        self.last = Some(bin);
        Ok(flux)
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "bounded before indexing four-second observations"
    )]
    fn bin(time: f64) -> Result<u32, Error> {
        let q = time / INTERVAL;
        if !(0.0..f64::from(u32::MAX / 2)).contains(&q) {
            return Err(Error::Invalid);
        }
        Ok(q as u32)
    }

    pub(super) fn step(
        &mut self,
        state: &mut State,
        ground: &Ground,
        tick: u64,
        dt: f64,
    ) -> Result<(), Error> {
        let from = state.time();
        self.read(Self::bin(from)?, Some(state))?;
        state.step(tick, dt)?;
        self.advance(state, ground, from)
    }

    pub(super) fn advance(
        &mut self,
        state: &mut State,
        ground: &Ground,
        mut from: f64,
    ) -> Result<(), Error> {
        let end = state.time();
        if !(0.0..=end).contains(&from) {
            return Err(Error::Invalid);
        }
        while from < end {
            let bin = Self::bin(from)?;
            let until = (f64::from(bin + 1) * INTERVAL).min(end);
            let flux = self.read(bin, (state.tick() != 0).then_some(&*state))?;
            state.advance_ground_radiation(ground, until - from, flux)?;
            from = until;
        }
        Ok(())
    }
}

struct Overhead<'a> {
    field: &'a FrontFrame,
    base: f64,
    depth: f64,
}

impl<'a> Overhead<'a> {
    fn new(field: &'a FrontFrame) -> Self {
        let (base, depth) = field.mixed_layer().map_or((0., 0.), |layer| {
            let [a, b] = layer.limits();
            (a + layer.origin()[1], b - a)
        });
        Self { field, base, depth }
    }

    fn path(&self, dir: [f64; 3], n: u32) -> Result<f64, Error> {
        if self.depth == 0. {
            return Ok(0.);
        }
        let start = self.base / dir[1];
        let step = self.depth / (f64::from(n) * dir[1]);
        let mut tau = 0.;
        for i in 0..n {
            let at = start + (f64::from(i) + 0.5) * step;
            tau += front_extinction(self.field, dir.map(|v| v * at))? * step;
        }
        Ok(tau)
    }

    fn emission(&self, index: u32) -> Result<f64, Error> {
        // A low-discrepancy sequence on a disc gives directions weighted
        // by the cosine of incidence. The liquid cloud model uses 10 μm droplets
        // with about 150 m²/kg visible extinction. For these cloud drops
        // take 75 m²/kg grey absorption per slant metre of water path.
        let step = f64::from(index) + 0.5;
        let u = (step * 0.754_877_666_246_692_7).fract();
        let azimuth = (step * 0.569_840_290_998_053_2).fract() * std::f64::consts::TAU;
        let (s, c) = azimuth.sin_cos();
        let ray = [u.sqrt() * c, (1. - u).sqrt(), u.sqrt() * s];
        Ok(-(-0.5 * self.path(ray, 12)?).exp_m1())
    }

    fn heating(&self, dir: [f64; 3], control: bool) -> Result<f64, Error> {
        let mu = dir[1];
        if mu <= 0. {
            return Ok(0.);
        }
        // Haurwitz clear-sky horizontal irradiance, W/m². The control
        // isolates the change in shortwave input at the surface.
        let clear = (1. - ALBEDO) * 1098. * mu * (-0.059 / mu).exp();
        let t = if control {
            1.
        } else {
            transmission(self.path(dir, 64)?, mu)
        };
        Ok(clear * t)
    }
}

// Liquid slab in the front light model, evaluated at the lower boundary.
fn transmission(slant: f64, mu: f64) -> f64 {
    let g = 0.955 * 0.90 + 0.045 * (-0.20);
    let loss = -(-(1. - g * g) * slant).exp_m1();
    (1. - (0.5 - 0.75 * mu) * loss) / (1. + 0.75 * (1. - g) * mu * slant)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "use the same f32 angles as the outdoor light"
)]
fn sun(age: f64) -> [f64; 3] {
    let (elevation, bearing) = crate::settings::solar_angles(NIGHT_START + (age / 3600.) as f32);
    let (s, c) = elevation.to_radians().sin_cos();
    let (x, z) = (SUNRISE_BEARING + 90. + bearing)
        .rem_euclid(360.)
        .to_radians()
        .sin_cos();
    [c * x, s, -c * z].map(f64::from)
}
