use crate::{Map, MapSample, Profile, Row, WaterError};
use thrum_sea_model::{Forcing, LongWaves, Sample};

/// Local wind energy and exposed wind-plus-swell energy for the four ambient bands.
#[derive(Clone, Copy, Debug)]
pub struct ShelterEnergies {
    local: [f64; 4],
    exposed: [f64; 4],
}

impl ShelterEnergies {
    /// Prepare the two physical endpoints of the gain calculation for a fetch.
    /// # Errors
    /// Refuses invalid forcing or fetch through the sea spectrum's validation.
    pub fn prepare(forcing: &Forcing, fetch: f64) -> Result<Self, WaterError> {
        let exposed = forcing
            .band_variances()
            .map_err(|_| WaterError::new("waves", "invalid forcing"))?;
        let local = Forcing {
            fetch,
            swells: Vec::new(),
            ..forcing.clone()
        }
        .band_variances()
        .map_err(|_| WaterError::new("waves", "invalid fetch"))?;
        Ok(Self { local, exposed })
    }

    /// Blend both energies using the sea publication's target power weight in `0..=1`.
    #[must_use]
    pub fn blend(self, target: Self, weight: f64) -> Self {
        let blend = |start: [f64; 4], end: [f64; 4]| {
            std::array::from_fn(|i| start[i] * (1.0 - weight) + end[i] * weight)
        };
        Self {
            local: blend(self.local, target.local),
            exposed: blend(self.exposed, target.exposed),
        }
    }

    /// Local and exposed variances, respectively, in ambient band order.
    #[must_use]
    pub const fn variances(self) -> [[f64; 4]; 2] {
        [self.local, self.exposed]
    }

    /// Reconstruct the two energy arrays prepared off the simulation thread.
    /// # Errors
    /// Refuses negative or nonfinite energy.
    pub fn from_variances([local, exposed]: [[f64; 4]; 2]) -> Result<Self, WaterError> {
        if local
            .into_iter()
            .chain(exposed)
            .any(|power| !power.is_finite() || power < 0.0)
        {
            return Err(WaterError::new("waves", "invalid shelter energy"));
        }
        Ok(Self { local, exposed })
    }

    /// Apply an authored unit-gain endpoint by sharing the band's exposed power.
    /// Returns false for a band outside the physical profile.
    pub fn use_exposed_band(&mut self, band: usize) -> bool {
        let Some(local) = self.local.get_mut(band) else {
            return false;
        };
        *local = self.exposed[band];
        true
    }

    /// Convert the energy ratios to amplitude gains, with zero gain in a zero-power band.
    #[must_use]
    pub fn gains(self) -> [f64; 4] {
        std::array::from_fn(|i| {
            if self.exposed[i] > 0.0 {
                (self.local[i] / self.exposed[i]).sqrt().min(1.0)
            } else {
                0.0
            }
        })
    }
}

/// Fetch-limited gains relative to the world's exposed spectrum.
/// Swell contributes only to the denominator, so shelter never creates swell energy.
/// Use `[1; 4]` for the exposed sea itself.
/// # Errors
/// Refuses invalid forcing or fetch through the sea spectrum's validation.
pub fn shelter(forcing: &Forcing, fetch: f64) -> Result<[f64; 4], WaterError> {
    Ok(ShelterEnergies::prepare(forcing, fetch)?.gains())
}

/// The shared wave field's four CPU evaluators; caller owns physical time.
pub struct Field {
    /// Long waves followed by three short-wave bands.
    pub layers: [LongWaves; 4],
}

impl Field {
    /// Layer variances from the actual component powers this tick.
    pub fn variances(&self) -> [f64; 4] {
        self.layers.each_ref().map(|l| {
            l.components()
                .iter()
                .map(|c| 0.5 * c.amplitude.powi(2))
                .sum()
        })
    }
}

/// Depth-limited amplitude gains and the lost variance used by foam births.
#[derive(Clone, Copy, Debug)]
pub struct Limited {
    /// Final gains, zero outside wave support.
    pub gains: [f64; 4],
    /// Removed height variance by layer, square metres.
    pub lost_power: [f64; 4],
    /// Derived at this row, never cached per body.
    pub swash_depth: f64,
}

/// Saturated significant-height cap, applied to each layer alone: together they may pass it.
/// Variances and row gains are nonnegative physical inputs from the wave field.
pub fn limit(row: Row, depth: f64, variances: [f64; 4], profile: Profile) -> Limited {
    let variance: f64 = (0..4).map(|i| variances[i] * row.gains[i].powi(2)).sum();
    let swash_depth = (profile.swash_ratio * 4.0 * variance.sqrt()).min(profile.margin_height);
    let cap = 0.6 * (depth + swash_depth).max(0.0);
    let gains = std::array::from_fn(|i| {
        let hs = 4.0 * variances[i].sqrt();
        if hs > 0.0 {
            row.gains[i].min(cap / hs)
        } else {
            row.gains[i]
        }
    });
    Limited {
        gains,
        lost_power: std::array::from_fn(|i| {
            variances[i] * (row.gains[i].powi(2) - gains[i].powi(2))
        }),
        swash_depth,
    }
}

/// Complete query answer. A named margin can be dry now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Surface {
    /// Owning body, including dry shore margins.
    pub body: Option<usize>,
    /// Surface height, slope, material velocity and Eulerian height rate.
    pub sample: Sample,
    /// Still depth, negative on the margin and infinite off the bed.
    pub depth: f64,
    /// Bulk x/z current.
    pub current: [f64; 2],
    /// Surface stands above ground at this time.
    pub wet: bool,
}

impl Map {
    /// The wet surface's height for a camera sampling its incident light.
    ///
    /// # Errors
    /// Rejects nonfinite inputs or a nonconvergent wave field.
    pub fn wet_height(
        &self,
        field: &Field,
        point: [f64; 2],
        time: f64,
    ) -> Result<Option<f64>, WaterError> {
        if !time.is_finite() || point.iter().any(|v| !v.is_finite()) {
            return Err(WaterError::new("surface", "nonfinite point or time"));
        }
        let Some(map) = self.sample(point) else {
            return Ok(None);
        };
        if self.surf.is_some() || self.flow.is_some() || self.rain.is_some() {
            let surface = self.surface_on_row(field, point, time, map)?;
            return Ok(surface.wet.then_some(surface.sample.height));
        }
        let (limited, _) = self.limited(field, point, map);
        let mut height = map.row.level;
        for (layer, gain) in field.layers.iter().zip(limited.gains) {
            height += layer
                .height(point, time, gain)
                .map_err(|_| WaterError::new("surface", "invalid or nonconvergent waves"))?;
        }
        Ok(map.bed.is_none_or(|bed| height > bed).then_some(height))
    }

    /// Evaluate the map and the wave field at a physical point and time.
    /// # Errors
    /// Rejects nonfinite input or a nonconvergent sea evaluator.
    pub fn surface(
        &self,
        field: &Field,
        point: [f64; 2],
        time: f64,
    ) -> Result<Surface, WaterError> {
        if !time.is_finite() || point.iter().any(|v| !v.is_finite()) {
            return Err(WaterError::new("surface", "nonfinite point or time"));
        }
        self.sample(point).map_or(Ok(Surface::default()), |map| {
            self.surface_on_row(field, point, time, map)
        })
    }

    /// Evaluate a supplied map row; the same path serves both sides of chart ends.
    /// # Errors
    /// Propagates invalid time, point or nonconvergent waves.
    pub fn surface_on_row(
        &self,
        field: &Field,
        point: [f64; 2],
        time: f64,
        map: MapSample,
    ) -> Result<Surface, WaterError> {
        if let Some(surf) = &self.surf
            && map.bed.is_some()
        {
            let mut out = surf.surface(self, field, point, time, map)?;
            self.add_rain(field, point, time, map, &mut out.sample);
            return Ok(out);
        }
        self.plain_surface_on_row(field, point, time, map)
    }

    pub(crate) fn plain_surface_on_row(
        &self,
        field: &Field,
        point: [f64; 2],
        time: f64,
        map: MapSample,
    ) -> Result<Surface, WaterError> {
        let (limited, flow) = self.limited(field, point, map);
        let gains = limited.gains;
        let mut sample = Sample {
            height: map.row.level,
            slope: self.level_slope(map.body, point),
            velocity: [map.row.current[0], 0.0, map.row.current[1]],
            ..Sample::default()
        };
        for (i, layer) in field.layers.iter().enumerate() {
            let wave = layer
                .scaled(gains[i])
                .and_then(|l| l.evaluate(point, time))
                .map_err(|_| WaterError::new("surface", "invalid or nonconvergent waves"))?;
            sample.height += wave.height;
            sample.height_dt += wave.height_dt;
            for (a, b) in sample.slope.iter_mut().zip(wave.slope) {
                *a += b;
            }
            for (a, b) in sample.velocity.iter_mut().zip(wave.velocity) {
                *a += b;
            }
        }
        self.add_flow(flow, point, time, &mut sample);
        self.add_rain(field, point, time, map, &mut sample);
        Ok(Surface {
            body: Some(map.body),
            sample,
            depth: map.depth,
            current: map.row.current,
            wet: map.bed.is_none_or(|bed| sample.height > bed),
        })
    }
}
