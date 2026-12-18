//! Near-surface weather over a bounded wet/dry footprint.
//!
//! Translate total water and moist enthalpy in both the contact layer
//! and the air it mixes with. Only contact with the actual surface
//! generates heat and vapour. Keep a single shear and overturning phase
//! for coherent rolls across cell boundaries.

use super::{
    CP, Cooling, Error, Fog, G, GroundState, MistSample, MistSurface, Mix, moisture, phase,
};
use crate::Surface;
use std::sync::Arc;

#[cfg(test)]
mod tests;
mod travel;

const EDGE: usize = 16;
const COUNT: usize = EDGE * EDGE;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Cell {
    low: Mix,
    high: Mix,
}

/// Finite-volume surface exchange on the weather clock. Cell centres
/// and their projected wet fractions are in the fixed terrain frame.
/// The transported heat and moisture stay with the weather state.
#[derive(Clone, Debug, PartialEq)]
pub struct MistPatch {
    origin: [f64; 2],
    spacing: [f64; 2],
    wet: [f64; COUNT],
    cells: [Cell; COUNT],
    projected: [[f64; 4]; COUNT],
}

impl MistPatch {
    /// Number of cells on each side.
    pub const SIDE: usize = EDGE;

    /// World XZ centre of the first cell and step in metres on each axis.
    #[must_use]
    pub fn grid(&self) -> ([f64; 2], [f64; 2]) {
        (self.origin, self.spacing)
    }

    /// X-fastest. Capped liquid fraction, clearing fraction and the two
    /// dilution coefficients. The last three are premultiplied by the
    /// first for interpolation next to clear cells.
    pub fn nodes(&self) -> impl ExactSizeIterator<Item = [f64; 4]> + '_ {
        self.projected.iter().copied()
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "bounded cell indices"
    )]
    pub(in crate::ground) fn column(&self, point: [f64; 2]) -> [f64; 4] {
        let coords: [_; 2] = std::array::from_fn(|i| (point[i] - self.origin[i]) / self.spacing[i]);
        let last = (EDGE - 1) as f64;
        let [x, z] = coords.map(|v| v.clamp(0., last));
        let inside = (1. - (coords[0] - x).abs()).max(0.) * (1. - (coords[1] - z).abs()).max(0.);
        let at = |i: usize, j: usize| self.projected[j.min(EDGE - 1) * EDGE + i.min(EDGE - 1)];
        let i = x as usize;
        let j = z as usize;
        let [a, b, c, d] = [at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1)];
        let lerp = |l: f64, r: f64, f: f64| l + (r - l) * f;
        std::array::from_fn(|k| {
            inside
                * lerp(
                    lerp(a[k], b[k], x.fract()),
                    lerp(c[k], d[k], x.fract()),
                    z.fract(),
                )
        })
    }

    fn coverage(surface: &Surface, origin: [f64; 2], spacing: [f64; 2]) -> [f64; COUNT] {
        // Integrate the shore at setup, including partially wet cells.
        std::array::from_fn(|j| {
            let x = (j % EDGE) as f64;
            let z = (j / EDGE) as f64;
            let mut wet = 0.;
            for v in 0..8 {
                for u in 0..8 {
                    let p = [
                        origin[0] + (x + (f64::from(u) - 3.5) / 8.) * spacing[0],
                        origin[1] + (z + (f64::from(v) - 3.5) / 8.) * spacing[1],
                    ];
                    if surface.sample(p)[2] > 0. {
                        wet += 1.;
                    }
                }
            }
            wet / 64.
        })
    }
}

impl GroundState {
    /// Resolve an existing surface exchange on the terrain footprint.
    /// Call again when the wet area changes. The same lattice retains
    /// the moving air. Remapping onto a different lattice is refused.
    /// Use `Affinity::Any` to let moisture cross the shoreline.
    ///
    /// # Errors
    /// Requires a live surface exchange and a finite surface span in
    /// 0.1..=200000 m per axis.
    pub fn resolve_surface_air(&mut self, row: usize, surface: &Surface) -> Result<(), Error> {
        if self.exchange(row).is_none() {
            return Err(Error::Invalid);
        }
        let layer = self
            .exchanges
            .iter_mut()
            .find(|p| p.index == row)
            .ok_or(Error::Invalid)?;
        let (corner, size, pitch) = surface.grid();
        let extent = size.map(|n| (n - 1) as f64 * pitch);
        if extent.iter().any(|d| !(0.1..=200_000.).contains(d)) {
            return Err(Error::Invalid);
        }
        let spacing = extent.map(|x| x / EDGE as f64);
        let origin = std::array::from_fn(|i| corner[i] + 0.5 * spacing[i]);
        if let Some(old) = &mut layer.patch {
            if old.grid() != (origin, spacing) {
                return Err(Error::Invalid);
            }
            Arc::make_mut(old).wet = MistPatch::coverage(surface, origin, spacing);
        } else {
            let wet = MistPatch::coverage(surface, origin, spacing);
            let parcel = layer.sample;
            let r = layer.envelope[0] * layer.envelope[1];
            layer.patch = Some(Arc::new(MistPatch {
                origin,
                spacing,
                wet,
                cells: [Cell {
                    low: layer.parcel,
                    high: layer.incoming,
                }; COUNT],
                projected: [parcel.project(r); COUNT],
            }));
        }
        Ok(())
    }

    /// Spatial supply for this row. Absent for a regional parcel.
    #[must_use]
    pub fn mist_patch(&self, row: usize) -> Option<&MistPatch> {
        self.exchange(row)?.patch.as_deref()
    }
}

impl MistSample {
    fn project(self, supply: f64) -> [f64; 4] {
        let [a, b] = self.dilution_curve;
        [
            supply,
            self.clearing_fraction * supply,
            a * supply,
            b * supply,
        ]
    }
}

struct Transfer {
    source: Option<Mix>,
    deficit: f64,
    wind: f64,
    depth: f64,
    incoming: Mix,
}

impl Transfer {
    // At a shoreline exchange over the fraction that touches this
    // surface. Resolved boundary flux replaces the regional U / fetch.
    fn local(&self, parent: Mix, wet: f64) -> (Mix, f64, f64) {
        let surface = self.source.unwrap_or(parent);
        let fraction = if self.source.is_some() { wet } else { 1. - wet };
        let free =
            G * self.depth * (surface.dry - parent.dry).max(0.) / (parent.dry + moisture::KELVIN);
        let contact = fraction * 0.0013 * (self.wind * self.wind + 0.3 * 0.3 + free).sqrt();
        let convection = (free * contact).cbrt();
        let eddy = convection.hypot(0.14 * self.wind.hypot(0.3));
        (surface, contact, 0.12 * eddy / self.depth + 1. / 1800.)
    }

    fn exchange(&self, grid: &mut MistPatch, dt: f64, cooling: Cooling) {
        let turnover = -(-dt / 1800.).exp_m1();
        for (c, &wet) in grid.cells.iter_mut().zip(&grid.wet) {
            c.high = c.high.toward(self.incoming, turnover);
            let (source, contact, mixing) = self.local(c.high, wet);
            let heat = contact / (0.25 * self.depth);
            let rate = heat + mixing;
            let target = c.high.toward(source, heat / rate);
            c.low = c.low.toward(target, -(-dt * rate).exp_m1());
            if self.deficit > 0. {
                c.low.dry -= self.deficit * cooling.transfer(dt, heat, rate);
            }
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "bounded number of half-cell crossings"
    )]
    fn move_air(&self, grid: &mut MistPatch, seconds: f64, flow: [f64; 2], cooling: Cooling) {
        let edge = Cell {
            low: self.incoming,
            high: self.incoming,
        };
        let transit = |i: usize| (EDGE as f64 * grid.spacing[i]) / flow[i].abs();
        let residence = transit(0).min(transit(1));
        // Beyond one transit no original air remains. Trace the
        // supplied air through the final transit, including the actual
        // cooling on entry. Typical ticks require just two sweeps.
        let span = seconds.min(residence);
        if seconds >= residence {
            grid.cells.fill(edge);
        }
        let steps = (span / residence * (2. * EDGE as f64))
            .ceil()
            .clamp(1., 2. * EDGE as f64) as u32;
        let dt = span / f64::from(steps);
        let displacement = std::array::from_fn(|i| (flow[i] * dt) / grid.spacing[i]);
        let initial = |time: f64| {
            cooling.target + (cooling.initial - cooling.target) * (-time / cooling.response).exp()
        };
        let start = seconds - span;
        let local = |t| Cooling {
            initial: initial(start + t),
            ..cooling
        };
        self.exchange(grid, dt * 0.5, local(0.));
        for n in 0..steps {
            travel::translate(&mut grid.cells, displacement, edge);
            let duration = if n + 1 == steps { 0.5 * dt } else { dt };
            self.exchange(grid, duration, local((f64::from(n) + 0.5) * dt));
        }
    }
}

impl super::Exchange {
    pub(super) fn advance_patch(
        &mut self,
        row: Fog,
        seconds: f64,
        flow: [f64; 2],
        cooling: Cooling,
        end: f64,
    ) {
        let grid = Arc::make_mut(self.patch.as_mut().expect("resolved air"));
        let (source, deficit) = match self.surface {
            MistSurface::Water(t) => (Some(Mix::new(t, t)), 0.),
            MistSurface::Ground(d) => (None, d),
        };
        let forcing = Transfer {
            source,
            deficit,
            wind: flow[0].hypot(flow[1]).min(200.),
            depth: row.depth,
            incoming: self.incoming,
        };
        forcing.move_air(grid, seconds, flow, cooling);
        let weight = 1. / COUNT as f64;
        let mut sample = self.sample;
        sample.temperature = 0.;
        sample.vapour = 0.;
        sample.liquid_water = 0.;
        sample.sensible_flux = 0.;
        let mut total = [0.; 4];
        let mut peak = 0_f64;
        let mut mean = Mix { dry: 0., total: 0. };
        for (i, c) in grid.cells.iter().enumerate() {
            let station = phase::resolve(c.low, c.high);
            let (source, contact, _) = forcing.local(c.high, grid.wet[i]);
            let density = moisture::dry_density(station.temperature, station.vapour);
            let surface = source.dry - deficit * end;
            mean.dry += weight * c.low.dry;
            mean.total += weight * c.low.total;
            sample.temperature += weight * station.temperature;
            sample.vapour += weight * station.vapour;
            sample.liquid_water += weight * station.liquid_water;
            sample.sensible_flux +=
                weight * CP * density * contact * (surface - station.temperature);
            let r = (station.liquid_water / row.liquid_water).min(1.);
            peak = peak.max(r);
            let node = station.project(r);
            grid.projected[i] = node;
            for (dst, v) in total.iter_mut().zip(node) {
                *dst += v;
            }
        }
        let [r, clear, a, b] = total;
        sample.clearing_fraction = if r > 0. { clear / r } else { 1. };
        sample.dilution_curve = if r > 0. { [a / r, b / r] } else { [0.; 2] };
        let speed = |s: MistSample| {
            let density = moisture::dry_density(s.temperature, s.vapour);
            let theta = s.temperature + moisture::KELVIN;
            (row.depth * G * s.sensible_flux.max(0.) / (density * CP * theta)).cbrt()
        };
        self.parcel = mean;
        self.turn(
            row,
            seconds,
            flow,
            sample,
            [speed(self.sample), speed(sample)],
            peak,
        );
    }
}
