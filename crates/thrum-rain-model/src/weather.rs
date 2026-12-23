//! Coarse physical rain cells. The source supplies rates held over one world
//! interval. Every consumer, including the drop schedule, reads that page.
use crate::{Precipitation, PrecipitationSample, RainError, RainSource};
use std::collections::VecDeque;
use std::sync::Arc;

/// Cell-centred rectangular world domain. The origin is the lower x/z corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RainRegion {
    /// World x/z in metres.
    pub origin: [f64; 2],
    /// Tile side, metres.
    pub spacing: f64,
    /// Number of tiles along x and z.
    pub size: [usize; 2],
}

impl RainRegion {
    /// Count of cells, checked against the preparation budget.
    /// # Errors
    /// Invalid, empty or over-budget grid.
    pub fn count(self) -> Result<usize, RainError> {
        if self.size.contains(&0)
            || self.spacing <= 0.0
            || !self.spacing.is_finite()
            || !self.origin.iter().all(|v| v.is_finite())
        {
            return Err(RainError::Ground("invalid spatial rain region"));
        }
        let count = self.size[0]
            .checked_mul(self.size[1])
            .ok_or(RainError::Ground("rain region overflow"))?;
        let limit = crate::Profile::default().max_cells;
        if count > limit {
            return Err(RainError::OverLimit {
                what: "spatial rain tiles",
                count,
                limit,
            });
        }
        Ok(count)
    }

    /// World x/z at a cell centre in row order.
    pub fn centre(self, index: usize) -> [f64; 2] {
        let c = [index % self.size[0], index / self.size[0]];
        std::array::from_fn(|k| self.origin[k] + (c[k] as f64 + 0.5) * self.spacing)
    }

    /// Cell containing a world point, with half-open positive edges.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "inside the finite nonnegative cell range"
    )]
    pub fn index(self, point: [f64; 2]) -> Option<usize> {
        let mut cell = [0; 2];
        for i in 0..2 {
            let at = (point[i] - self.origin[i]) / self.spacing;
            if !(0.0..self.size[i] as f64).contains(&at) {
                return None;
            }
            cell[i] = at as usize;
        }
        Some(cell[1] * self.size[0] + cell[0])
    }
}

/// Committed precipitation sampled at the receiver datum. Midpoint
/// quadrature gives the cell mean for the coarse spatial front.
#[derive(Clone, Debug, PartialEq)]
pub struct RainField {
    region: RainRegion,
    cells: Arc<[Precipitation]>,
    tick: u64,
    drift: [f64; 2],
    peak: f64,
}

impl RainField {
    /// Sample front or authored rain once per weather tile. A compact fall
    /// window uses the shear of the dominant shaft intersecting that region.
    /// # Errors
    /// Missing, stale, unsupported or out-of-domain weather and invalid regions.
    pub fn sample(
        region: RainRegion,
        source: RainSource<'_>,
        tick: u64,
        height: f64,
    ) -> Result<Self, RainError> {
        let count = region.count()?;
        let mut cells = Vec::with_capacity(count);
        for id in 0..count {
            let [x, z] = region.centre(id);
            let sample = match source.sample([x, height, z], tick) {
                PrecipitationSample::Valid(s) => s,
                PrecipitationSample::Unavailable => {
                    return Err(RainError::Input("weather unavailable"));
                }
                PrecipitationSample::Stale => return Err(RainError::Input("weather tick stale")),
                PrecipitationSample::Outside => {
                    return Err(RainError::Input("outside weather domain"));
                }
                PrecipitationSample::Unsupported => {
                    return Err(RainError::Input("unsupported weather source"));
                }
            };
            cells.push(sample);
        }
        Self::from_cells(region, tick, cells)
    }

    /// Prepare directly from committed cell means. No display knobs participate.
    /// # Errors
    /// Refuses a mismatched domain, negative flux, nonfinite data or nonfalling drops.
    pub fn from_cells(
        region: RainRegion,
        tick: u64,
        cells: Vec<Precipitation>,
    ) -> Result<Self, RainError> {
        if region.count()? != cells.len() {
            return Err(RainError::Input("wrong number of precipitation cells"));
        }
        let mut peak = -1.0;
        let mut drift = [0.0; 2];
        for &s in &cells {
            if !s.flux.is_finite()
                || s.flux < 0.0
                || !s.velocity.iter().all(|v| v.is_finite())
                || s.velocity[1] >= 0.0
            {
                return Err(RainError::Input("invalid precipitation cell"));
            }
            if s.flux > peak {
                peak = s.flux;
                drift = [s.velocity[0], s.velocity[2]];
            }
        }
        Ok(Self {
            region,
            tick,
            drift,
            peak,
            cells: cells.into(),
        })
    }

    /// Start of the source interval.
    pub fn tick(&self) -> u64 {
        self.tick
    }
    /// Cell geometry shared by all consumers.
    pub fn region(&self) -> RainRegion {
        self.region
    }
    /// Coarse incident rain over the domain, before shelter.
    pub fn cells(&self) -> &[Precipitation] {
        &self.cells
    }
    /// Upper bound used by the periodic bands before local attenuation.
    pub fn peak(&self) -> f64 {
        self.peak
    }

    /// Horizontal velocity of the dominant shaft used to integrate drop paths.
    pub fn drift_velocity(&self) -> [f64; 2] {
        self.drift
    }
    /// The cell mean at a world x/z location. Outside remains distinct from dry.
    pub fn at(&self, point: [f64; 2]) -> Option<Precipitation> {
        self.region.index(point).map(|i| self.cells[i])
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Knot {
    field: RainField,
    // At the start of the interval. Consecutive identical velocities share
    // one ray segment, irrespective of how often the game publishes.
    origin: [f64; 2],
    run_start: u64,
}

/// Committed rate and wind on a fixed world clock. Stores two seconds
/// plus one predecessor and interpolates integrated wind, never velocity.
#[derive(Clone, Debug, PartialEq)]
pub struct DropHistory {
    dt: f64,
    capacity: usize,
    knots: VecDeque<Knot>,
}

impl DropHistory {
    pub(crate) fn pages(&self) -> impl ExactSizeIterator<Item = &RainField> {
        self.knots.iter().map(|k| &k.field)
    }
    /// Number of intervals a receiver must retain alongside this history.
    pub fn capacity(&self) -> usize {
        self.capacity
    }
    pub(crate) fn first_drift(&self) -> Option<[f64; 2]> {
        self.knots.front().map(|k| k.origin)
    }
    pub(crate) fn set_start(&mut self, origin: [f64; 2]) {
        self.knots
            .front_mut()
            .expect("first retained rain page")
            .origin = origin;
    }
    /// Empty history for a world step in seconds.
    /// # Errors
    /// Nonpositive or nonfinite steps and more than 4096 samples per two seconds.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "checked finite bounded count"
    )]
    pub fn new(dt: f64) -> Result<Self, RainError> {
        if !dt.is_finite() || dt <= 0.0 || 2.0 / dt > 4096.0 {
            return Err(RainError::Input("unsupported rain history step"));
        }
        Ok(Self {
            dt,
            capacity: (2.0 / dt).ceil() as usize + 1,
            knots: VecDeque::new(),
        })
    }

    /// Append the next interval once. Repeating the last immutable page is a no-op.
    /// # Errors
    /// Refuses skipped and conflicting intervals and geometry changes.
    pub fn commit(&mut self, field: RainField) -> Result<(), RainError> {
        let mut origin = [0.0; 2];
        let mut run_start = field.tick;
        if let Some(last) = self.knots.back() {
            if last.field == field {
                return Ok(());
            }
            if last.field.tick.checked_add(1) != Some(field.tick)
                || last.field.region != field.region
            {
                return Err(RainError::State("incompatible rain history predecessor"));
            }
            origin = std::array::from_fn(|i| last.origin[i] + last.field.drift[i] * self.dt);
            if same_velocity(last.field.drift, field.drift) {
                run_start = last.run_start;
            }
        }
        if self.knots.len() == self.capacity {
            self.knots.pop_front();
        }
        self.knots.push_back(Knot {
            field,
            origin,
            run_start,
        });
        Ok(())
    }

    /// World seconds per tick.
    pub fn step(&self) -> f64 {
        self.dt
    }
    /// Latest committed interval.
    pub fn latest(&self) -> Option<&RainField> {
        Some(&self.knots.back()?.field)
    }
    /// Earliest retained time in world seconds.
    pub fn start(&self) -> Option<f64> {
        Some(self.knots.front()?.field.tick as f64 * self.dt)
    }
    /// End of the last retained interval in world seconds.
    pub fn end(&self) -> Option<f64> {
        Some((self.knots.back()?.field.tick as f64 + 1.0) * self.dt)
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "nonnegative time checked against the retained interval"
    )]
    fn knot(&self, t: f64) -> Option<&Knot> {
        if !t.is_finite() || t < self.start()? || t >= self.end()? {
            return None;
        }
        let index = (t / self.dt).floor() as u64;
        let first = self.knots.front()?.field.tick;
        let i = usize::try_from(index.saturating_sub(first)).ok()?;
        // k*dt can round below k when divided back by dt. Compare to the
        // published boundaries to assign the exact instant to the new tick.
        let i = i.min(self.knots.len() - 1);
        let tick = self.knots[i].field.tick;
        if t < tick as f64 * self.dt {
            self.knots.get(i.checked_sub(1)?)
        } else if t >= (tick as f64 + 1.0) * self.dt {
            self.knots.get(i + 1)
        } else {
            self.knots.get(i)
        }
    }

    /// Precipitation in the committed interval at a world position.
    pub fn sample(&self, t: f64, point: [f64; 2]) -> Option<Precipitation> {
        self.knot(t)?.field.at(point)
    }
    /// Retained interval at the crossing time, oldest first. At a boundary
    /// the new interval owns the exact instant.
    pub fn page_index(&self, t: f64) -> Option<usize> {
        let tick = self.knot(t)?.field.tick;
        usize::try_from(tick - self.knots.front()?.field.tick).ok()
    }

    /// Horizontal displacement integrated to a world time. For a visible
    /// streak still in flight, extend only its last known velocity when
    /// previewing the landing. Past locations never use predicted wind.
    pub fn drift(&self, t: f64) -> Option<[f64; 2]> {
        if !t.is_finite() || t < self.start()? {
            return None;
        }
        let knot = if t >= self.end()? {
            self.knots.back()?
        } else {
            self.knot(t)?
        };
        let dt = t - knot.field.tick as f64 * self.dt;
        Some(std::array::from_fn(|i| {
            knot.origin[i] + dt * knot.field.drift[i]
        }))
    }

    // A step at the upper endpoint belongs to the next segment, even
    // on a tick exactly representable in f64.
    fn before(&self, end: f64) -> Option<&Knot> {
        if end > self.end()? {
            self.knots.back()
        } else {
            self.knot(end.next_down())
        }
    }

    pub(crate) fn incoming(&self, end: f64) -> Option<[f64; 2]> {
        let first = self.start()?;
        if !end.is_finite() || end < first {
            return None;
        }
        Some(self.before(end.max(first.next_up()))?.field.drift)
    }

    pub(crate) fn fall_at(&self, release: f64) -> Option<f64> {
        let page = if release >= self.end()? {
            self.latest()?
        } else {
            &self.knot(release)?.field
        };
        Some(-page.cells()[0].velocity[1])
    }

    /// Time of the previous bend.
    pub(crate) fn previous_change(&self, end: f64) -> Option<f64> {
        let knot = self.before(end)?;
        Some((knot.run_start as f64 * self.dt).max(self.start()?))
    }
}

fn same_velocity(a: [f64; 2], b: [f64; 2]) -> bool {
    a.map(f64::to_bits) == b.map(f64::to_bits)
}
