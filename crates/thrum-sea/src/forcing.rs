use std::{collections::VecDeque, fmt, sync::Arc, time::Duration};
use thrum_render::extract::SourceTick;
use thrum_sea_model::{SeaError, Spectrum, Transition};

/// A target prepared before it is offered for publication at a fixed tick.
#[derive(Clone, Debug)]
pub struct PreparedForcing {
    spectrum: Arc<Spectrum>,
    band_variances: [f64; 4],
    wind: [f64; 2],
}

impl PreparedForcing {
    /// Prepare a target and its four represented band variances without a device.
    ///
    /// # Errors
    /// Refuses nonfinite or negative powers, invalid wave components, and invalid cascade lengths.
    pub fn new(spectrum: Spectrum) -> Result<Self, ForcingError> {
        let components = std::iter::once(spectrum.long.as_slice()).chain(
            spectrum
                .cascades
                .iter()
                .map(thrum_sea_model::Cascade::components),
        );
        if components.flatten().any(|component| {
            !component.amplitude.is_finite()
                || component.amplitude < 0.0
                || !component.phase.is_finite()
                || !component.frequency().is_finite()
                || component.frequency() == 0.0
        }) || spectrum
            .cascades
            .iter()
            .any(|band| !band.length().is_finite() || band.length() <= 0.0)
            || !spectrum.tail_slope_variance.is_finite()
            || spectrum.tail_slope_variance < 0.0
        {
            return Err(ForcingError::Spectrum(SeaError::InvalidInput));
        }
        let band_variances = spectrum.band_variances();
        if band_variances.iter().any(|value| !value.is_finite()) {
            return Err(ForcingError::Spectrum(SeaError::InvalidInput));
        }
        Ok(Self {
            spectrum: Arc::new(spectrum),
            band_variances,
            wind: [0.0; 2],
        })
    }
    /// Associate the horizontal wind vector in metres per second with the prepared powers.
    /// # Errors
    /// Refuses a nonfinite wind vector.
    pub fn with_wind(mut self, wind: [f64; 2]) -> Result<Self, ForcingError> {
        if !wind.into_iter().all(f64::is_finite) {
            return Err(ForcingError::Spectrum(SeaError::InvalidInput));
        }
        self.wind = wind;
        Ok(self)
    }

    /// Prepared wind vector in world x/z order.
    #[must_use]
    pub fn wind(&self) -> [f64; 2] {
        self.wind
    }

    /// The prepared target with its fixed phase and Fourier identities.
    #[must_use]
    pub fn spectrum(&self) -> &Spectrum {
        &self.spectrum
    }
}

/// One immutable forcing publication. Readers use the selected world time on this response.
#[derive(Debug)]
pub struct ForcingPublication {
    basis: Arc<()>,
    source: SourceTick,
    revision: u64,
    transition: Arc<Transition>,
    start_variances: [f64; 4],
    target_variances: [f64; 4],
    start_wind: [f64; 2],
    target_wind: [f64; 2],
}

impl ForcingPublication {
    pub(super) fn same_field(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.basis, &other.basis)
    }

    /// World epoch, timeline, and tick at which this publication became visible.
    #[must_use]
    pub fn source(&self) -> SourceTick {
        self.source
    }

    /// Accepted forcing revision in publication order.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Phase-preserving start and target powers and their response.
    #[must_use]
    pub fn transition(&self) -> &Transition {
        &self.transition
    }

    /// Represented variances approached by this response.
    #[must_use]
    pub fn target_band_variances(&self) -> [f64; 4] {
        self.target_variances
    }

    /// The wind vector on the same response as the wave powers. Speed and
    /// heading respond separately, so a change of heading does not calm the wind.
    /// # Errors
    /// Refuses a nonfinite world time.
    pub fn wind_at(&self, world_seconds: f64) -> Result<[f64; 2], SeaError> {
        let weight = self.transition.weight_at(world_seconds)?;
        Ok(respond_wind(self.start_wind, self.target_wind, weight))
    }

    /// Represented height variance in the long band and each cascade at this time.
    ///
    /// # Errors
    /// Refuses a nonfinite world time.
    pub fn band_variances_at(&self, world_seconds: f64) -> Result<[f64; 4], SeaError> {
        let weight = self.transition.weight_at(world_seconds)?;
        Ok(std::array::from_fn(|index| {
            self.start_variances[index] * (1.0 - weight) + self.target_variances[index] * weight
        }))
    }
}

/// Refusal to prepare, commit or restore a forcing publication.
#[derive(Debug)]
pub enum ForcingError {
    /// The tick duration must be positive.
    TickDuration,
    /// Use a newer tick and revision within the current epoch and timeline.
    PublicationOrder,
    /// Restore to a retained tick in the same epoch with a newer timeline.
    Restore,
    /// The spectrum or transition does not fit the prepared physical basis.
    Spectrum(SeaError),
}

impl fmt::Display for ForcingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TickDuration => formatter.write_str("forcing requires a positive tick duration"),
            Self::PublicationOrder => formatter
                .write_str("forcing requires a newer tick and revision on the current timeline"),
            Self::Restore => formatter.write_str(
                "forcing restore requires a retained tick on the same epoch and a newer timeline",
            ),
            Self::Spectrum(error) => write!(formatter, "forcing spectrum: {error}"),
        }
    }
}

impl std::error::Error for ForcingError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Spectrum(error) => Some(error),
            _ => None,
        }
    }
}

/// A world's committed sea forcing. The world writes at fixed endpoints; displays and queries
/// select a publication by their own sample time.
pub struct ForcingField {
    publications: VecDeque<Arc<ForcingPublication>>,
    tick_duration: Duration,
    history_ticks: u64,
}

impl ForcingField {
    /// Seed a world endpoint with equal start and target powers. The caller provides the maximum
    /// age in ticks required by its retained snapshots and body queries.
    ///
    /// # Errors
    /// Refuses a zero tick duration or a nonpositive or nonfinite response time.
    pub fn new(
        source: SourceTick,
        revision: u64,
        initial: PreparedForcing,
        tick_duration: Duration,
        history_ticks: u64,
        response_seconds: f64,
    ) -> Result<Self, ForcingError> {
        if tick_duration.is_zero() {
            return Err(ForcingError::TickDuration);
        }
        let transition = Transition::from_shared(
            Arc::clone(&initial.spectrum),
            initial.spectrum,
            seconds(source.tick, tick_duration),
            response_seconds,
        )
        .map_err(ForcingError::Spectrum)?;
        Ok(Self {
            publications: VecDeque::from([Arc::new(ForcingPublication {
                basis: Arc::new(()),
                source,
                revision,
                transition: Arc::new(transition),
                start_variances: initial.band_variances,
                target_variances: initial.band_variances,
                start_wind: initial.wind,
                target_wind: initial.wind,
            })]),
            tick_duration,
            history_ticks,
        })
    }

    /// Commit prepared powers from the previous response as reached at this fixed tick.
    ///
    /// # Errors
    /// Refuses out-of-order or obsolete edits, a changed basis, and an invalid response time.
    pub fn commit(
        &mut self,
        source: SourceTick,
        revision: u64,
        target: PreparedForcing,
        response_seconds: f64,
    ) -> Result<Arc<ForcingPublication>, ForcingError> {
        let previous = self.latest();
        let last = previous.source;
        if source.epoch != last.epoch
            || source.timeline != last.timeline
            || source.tick <= last.tick
            || revision <= previous.revision
        {
            return Err(ForcingError::PublicationOrder);
        }
        let time = seconds(source.tick, self.tick_duration);
        let start = previous
            .transition
            .at(time)
            .map_err(ForcingError::Spectrum)?;
        let transition =
            Transition::from_shared(Arc::new(start), target.spectrum, time, response_seconds)
                .map_err(ForcingError::Spectrum)?;
        let publication = Arc::new(ForcingPublication {
            basis: Arc::clone(&previous.basis),
            source,
            revision,
            transition: Arc::new(transition),
            start_variances: previous
                .band_variances_at(time)
                .map_err(ForcingError::Spectrum)?,
            target_variances: target.band_variances,
            start_wind: previous.wind_at(time).map_err(ForcingError::Spectrum)?,
            target_wind: target.wind,
        });
        self.publications.push_back(Arc::clone(&publication));
        let earliest = source.tick.saturating_sub(self.history_ticks);
        while self
            .publications
            .get(1)
            .is_some_and(|next| next.source.tick <= earliest)
        {
            self.publications.pop_front();
        }
        Ok(publication)
    }

    /// Latest fixed-tick publication.
    ///
    /// # Panics
    /// The field invariant retains a publication from construction onward.
    #[must_use]
    pub fn latest(&self) -> &Arc<ForcingPublication> {
        self.publications
            .back()
            .expect("the field retains its current publication")
    }

    /// Select the response effective for a timed read on this epoch and timeline.
    /// Fractional times before the first tick of a new world select tick zero.
    #[must_use]
    pub fn at(
        &self,
        epoch: u128,
        timeline: u64,
        world_seconds: f64,
    ) -> Option<&Arc<ForcingPublication>> {
        if !world_seconds.is_finite()
            || self.latest().source.epoch != epoch
            || self.latest().source.timeline != timeline
        {
            return None;
        }
        self.publications
            .iter()
            .rev()
            .find(|entry| world_seconds.max(0.0) >= seconds(entry.source.tick, self.tick_duration))
    }

    /// Rebind the response active at the restore tick to the new timeline, keeping its power and phase.
    ///
    /// # Errors
    /// Refuses an unavailable restore tick, a different epoch or an older timeline.
    pub fn restore(&mut self, source: SourceTick) -> Result<(), ForcingError> {
        let last = self.latest().source;
        if source.epoch != last.epoch || source.timeline <= last.timeline {
            return Err(ForcingError::Restore);
        }
        let old = self
            .at(
                source.epoch,
                last.timeline,
                seconds(source.tick, self.tick_duration),
            )
            .ok_or(ForcingError::Restore)?;
        let restored = Arc::new(ForcingPublication {
            basis: Arc::clone(&old.basis),
            source,
            revision: old.revision,
            transition: Arc::clone(&old.transition),
            start_variances: old.start_variances,
            target_variances: old.target_variances,
            start_wind: old.start_wind,
            target_wind: old.target_wind,
        });
        self.publications.clear();
        self.publications.push_back(restored);
        Ok(())
    }
}

fn seconds(tick: u64, step: Duration) -> f64 {
    tick as f64 * step.as_secs_f64()
}

fn respond_wind(start: [f64; 2], target: [f64; 2], weight: f64) -> [f64; 2] {
    if weight == 0.0 || start == target {
        return start;
    }
    if weight == 1.0 {
        return target;
    }
    let start_speed = start[0].hypot(start[1]);
    let target_speed = target[0].hypot(target[1]);
    // Calm has no heading. For a calm endpoint only the speed responds.
    if start_speed == 0.0 {
        return target.map(|axis| axis * weight);
    }
    if target_speed == 0.0 {
        return start.map(|axis| axis * (1.0 - weight));
    }
    use std::f64::consts::{PI, TAU};
    let heading = start[1].atan2(start[0]);
    let turn = (target[1].atan2(target[0]) - heading + PI).rem_euclid(TAU) - PI;
    let (z, x) = weight.mul_add(turn, heading).sin_cos();
    let speed = weight.mul_add(target_speed - start_speed, start_speed);
    [speed * x, speed * z]
}

#[cfg(test)]
mod tests;
