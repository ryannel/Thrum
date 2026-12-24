//! Deterministic two-dimensional potential flow along a surveyed transect.
//! The incident component supplies amplitude, frequency and alongshore phase.
//! Prepare once per fixed forcing and bed. The surface and support query
//! interpolate the same position and velocity samples.
mod agitation;
mod bore;
mod cycle;
mod impact;
mod mesh;
mod potential;
mod runup;
pub use runup::{Runup, RunupProfile};
mod step;
mod train;
use super::BreakerSection;
use crate::{Bed, GRAVITY as G, WaterError};
use impact::Contact;
use mesh::Node;
use std::f64::consts::TAU;
use thrum_sea_model::Component;

type Response = [f64; 4];
const PANELS: usize = 384;
const STEPS: usize = 256;

/// An immutable response of a uniform reef to one incoming swell.
#[derive(Clone)]
pub struct BreakerRun {
    origin: [f64; 2],
    axis: [f64; 2],
    wave: Component,
    level: f64,
    step: f64,
    entry: f64,
    values: Vec<Response>,
    vent: Vec<[f64; 4]>,
    roller: Vec<[f64; 4]>,
    impact: Option<(f64, Contact)>,
    reach: f64,
    vertical: f64,
    runup: Option<Runup>,
}

impl BreakerSection {
    /// Solve along the wet line from offshore to inshore, in world metres.
    /// Use where bed sections are equivalent along the crest. The incoming
    /// component must be present in the field. Oblique incidence delays the
    /// neighbouring sections by the incident phase difference.
    ///
    /// # Errors
    /// Rejects invalid forcing, dry or undersampled sections, a packet that
    /// cannot fit on the receiving bed and unstable free-boundary solutions.
    pub fn from_swell(
        bed: &Bed,
        level: f64,
        offshore: [f64; 2],
        inshore: [f64; 2],
        wave: Component,
    ) -> Result<Self, WaterError> {
        let error = || {
            WaterError::new(
                "surf packet",
                "expected a wet transect with a resolved incoming swell",
            )
        };
        let delta = [inshore[0] - offshore[0], inshore[1] - offshore[1]];
        let length = delta[0].hypot(delta[1]);
        let omega = wave.frequency();
        let k = wave.wave_vector[0].hypot(wave.wave_vector[1]);
        if !level.is_finite()
            || !(1.0..=2000.0).contains(&length)
            || !wave.amplitude.is_finite()
            || wave.amplitude <= 0.0
            || !wave.phase.is_finite()
            || !(20.0..=640.0).contains(&(TAU / k))
        {
            return Err(error());
        }
        let axis = delta.map(|v| v / length);
        if wave.wave_vector[0] * axis[0] + wave.wave_vector[1] * axis[1] <= 0.0 {
            return Err(error());
        }
        let step = length / PANELS as f64;
        let floors = (0..PANELS)
            .map(|i| {
                let p = std::array::from_fn(|j| offshore[j] + axis[j] * step * (i as f64 + 0.5));
                bed.height(p)
                    .map(|h| h - level)
                    .filter(|v| *v <= -step)
                    .ok_or_else(error)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut run = step::integrate(&floors, step, omega, wave.amplitude, STEPS)?;
        // The numerical tank continues past the survey to absorb
        // reflected waves. An impact is observable only when both of
        // its liquid branches lie in the unblended part of the sheet.
        let guard = G / (omega * omega);
        if run.impact.is_some_and(|(_, contact)| {
            contact.stations[0] < run.entry + guard || contact.stations[1] > length - 0.5 * guard
        }) {
            run.impact = None;
            run.vent.fill([0.0; 4]);
        }
        if run.impact.is_none() {
            run.roller = Vec::new();
        }
        let reach = run.values.iter().map(|q| q[0].abs()).fold(0.0, f64::max);
        // Bilinear reconstruction is convex. The largest possible
        // four-mode sum is sqrt(8) times its rms by Cauchy-Schwarz.
        let profile = run.values.iter().map(|q| q[1].abs()).fold(0., f64::max);
        let k = run.roller.iter().map(|q| q[0]).fold(0., f64::max);
        let vertical = profile + 8.0_f64.sqrt() * 2. * k / (3. * G);
        let mut section = Self::first();
        section.run = Some(Box::new(BreakerRun {
            origin: offshore,
            axis,
            wave,
            level,
            step,
            entry: run.entry,
            values: run.values,
            vent: run.vent,
            roller: run.roller,
            impact: run.impact,
            reach,
            vertical,
            runup: None,
        }));
        Ok(section)
    }
    /// Prepared incident response, if this section uses a measured transect.
    #[must_use]
    pub fn breaker(&self) -> Option<&BreakerRun> {
        self.run.as_deref()
    }
}
impl BreakerRun {
    /// Offshore position and unit cross-shore axis, in x/z order.
    pub fn transect(&self) -> ([f64; 2], [f64; 2]) {
        (self.origin, self.axis)
    }
    /// Incident component and fixed datum in metres.
    pub fn incident(&self) -> (Component, f64) {
        (self.wave, self.level)
    }
    /// Along-axis position of the initial crest and node spacing, in metres.
    pub fn grid(&self) -> (f64, f64) {
        (self.entry, self.step)
    }
    /// Conservative horizontal displacement in metres for the whole run.
    pub fn reach(&self) -> f64 {
        self.reach
    }
    /// Bound on absolute surface elevation about the datum, in metres.
    /// Includes the transverse response of the broken water.
    pub fn vertical_reach(&self) -> f64 {
        if self.impact.is_some() && self.runup.is_none() {
            self.vertical + 0.125 * self.wave.amplitude
        } else {
            self.vertical
        }
    }
    /// Interval averages of cavity discharge. Each row gives the air
    /// volume per second and metre of crest (m²/s), centre and standard
    /// deviation in fixed transect metres, and mean closure speed (m/s).
    /// The last row repeats the first, as in the motion table.
    pub fn venting(&self) -> impl ExactSizeIterator<Item = [f64; 4]> + '_ {
        self.vent.iter().copied()
    }
    /// Depth-averaged unresolved kinetic energy (m²/s²) and decay
    /// power per density and plan area (m³/s³), then the first moments
    /// of that energy in release position (m) and age (s). Fixed
    /// horizontal nodes in phase order, empty without a resolved impact.
    pub fn roller(&self) -> impl ExactSizeIterator<Item = &[[f64; 4]]> {
        self.roller
            .as_chunks::<{ PANELS + 1 }>()
            .0
            .iter()
            .map(<[_; PANELS + 1]>::as_slice)
    }
    /// Each time row spans the transect in material order. Entries are
    /// horizontal displacement and elevation (m), horizontal and vertical
    /// particle speed (m/s). The final row closes one period.
    pub fn rows(&self) -> impl ExactSizeIterator<Item = &[[f64; 4]]> {
        self.values
            .as_chunks::<{ PANELS + 1 }>()
            .0
            .iter()
            .map(<[_; PANELS + 1]>::as_slice)
    }
    /// First contact within the unblended section. Time in seconds,
    /// distance in metres along the transect, elevation,
    /// jet speed, relative fall speed and horizontal extent of the hollow.
    pub fn strike(&self) -> Option<[f64; 6]> {
        self.impact.map(|(t, c)| [t, c.x, c.y, c.u, c.drop, c.span])
    }
    pub(crate) fn matches(&self, wave: Component) -> bool {
        let d = [
            wave.wave_vector[0] - self.wave.wave_vector[0],
            wave.wave_vector[1] - self.wave.wave_vector[1],
        ];
        d[0] * d[0] + d[1] * d[1] < 1.0e-12
            && (wave.amplitude - self.wave.amplitude).abs() < 0.00001
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "bounded, nonnegative sample coordinates"
    )]
    pub(crate) fn sample<const VERTICAL: bool>(
        &self,
        point: [f64; 2],
        time: f64,
        wave: Component,
    ) -> ([f64; 4], f64) {
        let s =
            (point[0] - self.origin[0]) * self.axis[0] + (point[1] - self.origin[1]) * self.axis[1];
        let station = std::array::from_fn(|j| point[j] + self.axis[j] * (self.entry - s));
        let l =
            (point[1] - self.origin[1]) * self.axis[0] - (point[0] - self.origin[0]) * self.axis[1];
        let delay = self.runup.as_ref().map_or(0., |b| b.delay(l));
        let phase = (-wave.anchored_phase(station, time) / TAU - delay).rem_euclid(1.0);
        let span = self.step * PANELS as f64;
        // Match to the adjoining spectral sea and the next pulse in the
        // overlap of the two domains. Never wrap the last cell into the first.
        let guard = (self.wave.frequency().recip() * G.sqrt()).powi(2);
        let fade = |x: f64| {
            let a = x.clamp(0.0, 1.0);
            a * a * (3.0 - 2.0 * a)
        };
        let weight = fade((s - self.entry) / guard) * fade((span - s) / (0.5 * guard));
        if weight == 0.0 {
            return ([0.0; 4], 0.0);
        }
        let x = s / self.step;
        let t = phase * STEPS as f64;
        let j = (x as usize).min(PANELS - 1);
        let m = (t as usize).min(STEPS - 1);
        let a = x - j as f64;
        let b = t - m as f64;
        let mut sample = std::array::from_fn(|k| {
            let read = |row: usize| {
                let i = row * (PANELS + 1) + j;
                self.values[i][k] * (1.0 - a) + self.values[i + 1][k] * a
            };
            (1.0 - b) * read(m) + b * read(m + 1)
        });
        if VERTICAL && !self.roller.is_empty() {
            if self.runup.is_none()
                && let Some((_, hit)) = self.impact
            {
                let clear = sample[1] - hit.y.max(0.);
                let [rise, lift] = agitation::crest(l, phase, clear, sample[2], self.wave);
                sample[1] += rise;
                sample[3] += lift;
            }
            let [rise, lift] = self.agitation(s + sample[0], l, m, b);
            sample[1] += rise;
            sample[3] += lift;
        }
        (sample, weight)
    }
}

#[cfg(test)]
mod tests;
