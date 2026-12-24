//! After impact a depth-integrated bore runs onto the mapped shore.
//! Solve in world positions along and across the wave transect. The
//! incoming component supplies the clock for storage and retrieval.
mod arrival;
mod face;
mod flow;

use super::{Bed, BreakerRun, BreakerSection, Component, G, PANELS, STEPS, TAU, WaterError};
use flow::{Beach, Water};

const PHASES: usize = STEPS / 2;
const MAX_CELLS: usize = 16_384;
const PERIODS: usize = 10;
const WARMUP: usize = 6;

/// Surveyed continuation of a breaking swell on a beach.
#[derive(Clone, Copy, Debug)]
pub struct RunupProfile {
    /// Metres beyond the end of the wet transect. Finish on dry land.
    pub inland: f64,
    /// Metres to either side. The breaking slope and the inlet to the
    /// shallow strip should agree across this span.
    pub half_width: f64,
    /// Quadratic bed stress divided by density and speed squared.
    pub drag: f64,
}

/// Periodic flow in a shallow strip, with a dry landward boundary.
/// Prepared once from the same bed and incoming wave as the breaker.
#[derive(Clone)]
pub struct Runup {
    start: f64,
    join: f64,
    spacing: [f64; 2],
    size: [usize; 2],
    delays: Vec<f64>,
    values: Vec<[f32; 4]>,
    turns: Vec<f32>,
}

fn error() -> WaterError {
    WaterError::new(
        "surf run-up",
        "expected a resolved breaker, finite survey across the bore, and a dry landward end",
    )
}

impl BreakerSection {
    /// Carry the broken water up and down the measured beach. The wet
    /// transect is the same one accepted by [Self::from_swell]. The
    /// shallow strip starts after impact, before the end of that transect.
    /// When the offshore approach is surveyed across the full width,
    /// depth differences there change the arrival time along the crest.
    ///
    /// # Errors
    /// Rejects missing or late impact, an incomplete or oversized survey,
    /// invalid drag, unstable flow and water reaching the inland boundary.
    pub fn from_beach(
        bed: &Bed,
        level: f64,
        offshore: [f64; 2],
        inshore: [f64; 2],
        wave: Component,
        profile: RunupProfile,
    ) -> Result<Self, WaterError> {
        let mut section = Self::from_swell(bed, level, offshore, inshore, wave)?;
        let run = section.run.as_deref_mut().ok_or_else(error)?;
        let beach = Runup::solve(run, bed, profile)?;
        run.vertical = run.vertical.max(beach.vertical_reach(run, bed));
        run.runup = Some(beach);
        Ok(section)
    }
}

impl BreakerRun {
    /// The optional shallow strip coupled to this swell.
    pub fn runup(&self) -> Option<&Runup> {
        self.runup.as_ref()
    }

    // Lowest, forward-facing crossing is the liquid connected to the bed.
    fn arriving(&self, s: f64, depth: f64) -> Result<Vec<Water>, WaterError> {
        let k = s / self.step;
        let mut line = Vec::with_capacity(STEPS);
        for (row, roller) in self.rows().zip(self.roller()).take(STEPS) {
            let mut height = f64::INFINITY;
            let mut speed = 0.;
            for (i, pair) in row.windows(2).enumerate() {
                let a = i as f64 + pair[0][0] / self.step;
                let b = (i + 1) as f64 + pair[1][0] / self.step;
                if a <= k && k < b {
                    let f = (k - a) / (b - a);
                    let at = |j: usize| pair[0][j] + f * (pair[1][j] - pair[0][j]);
                    if at(1) < height {
                        height = at(1);
                        speed = at(2);
                    }
                }
            }
            let h = depth + height;
            if !h.is_finite() || h <= 0. {
                return Err(error());
            }
            let i = index(k);
            let energy = roller[i][0] + k.fract() * (roller[i + 1][0] - roller[i][0]);
            line.push(Water {
                h,
                flux: [h * speed, 0.],
                churn: h * energy,
            });
        }
        if line.len() != STEPS {
            return Err(error());
        }
        // A periodic, closed beach cannot take a net liquid flux. Return
        // the cycle's excess as a uniform undertow in the incident trace.
        let drift =
            line.iter().map(|w| w.flux[0]).sum::<f64>() / line.iter().map(|w| w.h).sum::<f64>();
        for w in &mut line {
            w.flux[0] -= drift * w.h;
        }
        Ok(line)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "nonnegative coordinates within the prepared grid"
)]
fn index(x: f64) -> usize {
    x as usize
}

impl Runup {
    // Both interpolants use convex weights. Include every survey knot
    // within a cell diagonal of the strip, even on an oblique transect.
    // The energy-driven relief uses at most half the liquid thickness.
    fn vertical_reach(&self, run: &BreakerRun, bed: &Bed) -> f64 {
        let pad = std::f64::consts::SQRT_2 * bed.spacing;
        let end = self.start + (self.size[0] - 1) as f64 * self.spacing[0];
        let width = 0.5 * (self.size[1] - 1) as f64 * self.spacing[1];
        let [a, b] = run.axis;
        let mut relief = 0.0_f64;
        for (i, &height) in bed.heights().iter().enumerate() {
            let [x, z] = bed.point(i);
            let (dx, dz) = (x - run.origin[0], z - run.origin[1]);
            if (self.start - pad..=end + pad).contains(&(dx * a + dz * b))
                && (dz * a - dx * b).abs() <= width + pad
            {
                relief = relief.max((height - run.level).abs());
            }
        }
        let thickness = self.values.iter().map(|v| v[0].abs()).fold(0., f32::max);
        relief + 1.5 * f64::from(thickness)
    }

    fn solve(run: &BreakerRun, bed: &Bed, profile: RunupProfile) -> Result<Self, WaterError> {
        let RunupProfile {
            inland,
            half_width,
            drag,
        } = profile;
        let guard = G / run.wave.frequency().powi(2);
        let join = 0.25 * guard;
        let dx = bed.spacing / 3.;
        let dz = bed.spacing;
        // Anchor a cell on the wet endpoint. Preserve the bed's original
        // knots for axis-aligned surveys so a change of bottom slope
        // cannot leave a spurious crease on a level free surface.
        let overlap = (3. * join / dx).floor();
        let start = run.step * PANELS as f64 - overlap * dx;
        let across = overlap + (inland / dx).ceil();
        let along = (2. * half_width / dz).ceil();
        if !inland.is_finite()
            || inland <= 0.
            || !half_width.is_finite()
            || half_width <= 0.
            || !(0.0..=1.0).contains(&drag)
            || !start.is_finite()
            || join < 2. * dx
            || run.strike().is_none_or(|hit| hit[1] >= start)
            || !(2.0..=MAX_CELLS as f64).contains(&((1. + across) * (1. + along)))
            || along < 4.
        {
            return Err(error());
        }
        let size = [index(across) + 1, index(along) + 1];
        let spacing = [dx, 2. * half_width / along];
        let [nx, ny] = size;
        let mut floor = Vec::with_capacity(nx * ny);
        let [ax, az] = run.axis;
        for j in 0..ny {
            let z = j as f64 * spacing[1] - half_width;
            for i in 0..nx {
                let s = start + i as f64 * spacing[0];
                let point = [
                    run.origin[0] + s * ax - z * az,
                    run.origin[1] + s * az + z * ax,
                ];
                floor.push(bed.height(point).ok_or_else(error)? - run.level);
            }
        }
        let depth = -floor[(ny / 2) * nx];
        if depth <= 0.
            || floor
                .chunks_exact(nx)
                .any(|line| line[nx - 1] <= 0. || (line[0] + depth).abs() > 0.05 * depth)
        {
            return Err(error());
        }
        let input = run.arriving(start, depth)?;
        let mut flow = Beach::new(size, spacing, drag, floor);
        let mut strip = Self {
            start,
            join,
            spacing,
            size,
            delays: arrival::delays(run, bed, ny, spacing[1]),
            values: Vec::with_capacity(PHASES * nx * ny),
            turns: Vec::with_capacity(PHASES * nx * ny),
        };
        strip.advance(run, &mut flow, &input)?;
        Ok(strip)
    }

    fn advance(
        &mut self,
        run: &BreakerRun,
        flow: &mut Beach,
        input: &[Water],
    ) -> Result<(), WaterError> {
        let [_, ny] = self.size;
        let dt = TAU / (run.wave.frequency() * PHASES as f64);
        let k = run.wave.wave_vector;
        let kt = run.axis[0] * k[1] - run.axis[1] * k[0];
        let mut source = vec![Water::default(); ny];
        for i in 0..(PHASES * PERIODS) {
            if i == PHASES * WARMUP {
                flow.refine();
            }
            let phase = (i % PHASES) as f64 / PHASES as f64;
            for (j, w) in source.iter_mut().enumerate() {
                let z = (j as f64 - 0.5 * (ny - 1) as f64) * self.spacing[1];
                let f = (phase - kt * z / TAU - self.delays[j]).rem_euclid(1.) * STEPS as f64;
                let t = index(f) % STEPS;
                let (a, b) = (input[t], input[(t + 1) % STEPS]);
                let mix = |a: f64, b: f64| a + f.fract() * (b - a);
                *w = Water {
                    h: mix(a.h, b.h),
                    flux: [mix(a.flux[0], b.flux[0]), 0.],
                    churn: mix(a.churn, b.churn),
                };
            }
            flow.advance(dt, &source).ok_or_else(error)?;
            if flow.reaches_edge() {
                return Err(error());
            }
            if i >= PHASES * (PERIODS - 1) {
                flow.store(dt, &mut self.values, &mut self.turns, run.reach());
            }
        }
        Ok(())
    }

    /// Start along the transect, overlap length and both spacings, in metres.
    pub fn grid(&self) -> [f64; 4] {
        [self.start, self.join, self.spacing[0], self.spacing[1]]
    }

    /// Shoreward columns, alongshore rows and phases per incident period.
    pub fn size(&self) -> [usize; 3] {
        [self.size[0], self.size[1], PHASES]
    }

    /// Phase-major rows. Signed liquid thickness at the centre, velocity
    /// along and across the transect and energy release per density and
    /// plan area per second. Samples fall at the end of each interval.
    pub fn samples(&self) -> &[[f32; 4]] {
        &self.values
    }

    /// Signed shoreward offset of the free boundary above each centre,
    /// in metres, with the same phase order as [Self::samples].
    pub fn surface_offsets(&self) -> &[f32] {
        &self.turns
    }

    /// Additional arrival time in incident periods at each alongshore
    /// row. The shallow solution already includes these delays.
    pub fn arrival_delays(&self) -> &[f64] {
        &self.delays
    }

    pub(super) fn delay(&self, side: f64) -> f64 {
        let last = self.delays.len() - 1;
        let row = (side / self.spacing[1] + 0.5 * last as f64).clamp(0., last as f64);
        let i = index(row).min(last - 1);
        self.delays[i] + (row - i as f64) * (self.delays[i + 1] - self.delays[i])
    }

    pub(crate) fn coordinates(&self, run: &BreakerRun, p: [f64; 2]) -> ([f64; 2], f64) {
        let [x, z] = [p[0] - run.origin[0], p[1] - run.origin[1]];
        let [a, b] = run.axis;
        let along = x * a + z * b - self.start;
        let side = z * a - x * b;
        let h = 0.5 * (self.size[1] - 1) as f64;
        let uv = [along / self.spacing[0], side / self.spacing[1] + h];
        let smooth = |v: f64| {
            let v = v.clamp(0., 1.);
            v * v * (3. - 2. * v)
        };
        let end = (self.size[0] - 1) as f64 - uv[0];
        let weight =
            smooth(along / self.join) * smooth(0.5 * end) * smooth(0.5 * (h - (uv[1] - h).abs()));
        (uv, weight)
    }

    pub(crate) fn sample<const VERTICAL: bool>(
        &self,
        run: &BreakerRun,
        uv: [f64; 2],
        time: f64,
        wave: Component,
    ) -> ([f64; 4], f64) {
        let p = std::array::from_fn(|i| run.origin[i] + run.entry * run.axis[i]);
        let phase = (-wave.anchored_phase(p, time) / TAU).rem_euclid(1.);
        let at = phase * PHASES as f64;
        let [nx, ny] = self.size;
        let [x, y] = uv;
        let j = index(x).min(nx - 2) + index(y).min(ny - 2) * nx;
        let read = |k: usize| {
            let row = |i: usize| {
                let get = |q: usize| {
                    let ix = (i % PHASES) * nx * ny + j + q;
                    f64::from(if k == 4 {
                        self.turns[ix]
                    } else {
                        self.values[ix][k]
                    })
                };
                let line = |v: usize| get(v) + x.fract() * (get(v + 1) - get(v));
                line(0) + y.fract() * (line(nx) - line(0))
            };
            let t = index(at);
            let a = row(t + PHASES - 1);
            a + at.fract() * (row(t) - a)
        };
        let turn = read(4);
        if !VERTICAL {
            return ([0.; 4], turn);
        }
        let mut value: [f64; 4] = std::array::from_fn(read);
        let station = x * self.spacing[0];
        let l = (y - 0.5 * (ny - 1) as f64) * self.spacing[1];
        value[0] += super::agitation::runup(value[0], value[3], station, l, phase, wave);
        (value, turn)
    }
}
