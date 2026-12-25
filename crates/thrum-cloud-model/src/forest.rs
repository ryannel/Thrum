//! Renderer-free authority for the forest's authored weather and solar day.
use std::sync::Arc;

use crate::{Error, Ground, Parameters, State};

/// World seconds per ordinary forest day.
pub const FOREST_DAY_SECONDS: f64 = 300.0;
const SOLAR_SECONDS_PER_DAY: f64 = 86_400.0;

/// One accepted rate preset for the forest's solar day and cloud evolution.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DayRate {
    /// An ordinary five-minute day.
    #[default]
    Ordinary,
    /// Twelve times faster, for a readable dusk transition.
    TimeLapse,
    /// Sixty times faster, without speeding up physical wind.
    Fastest,
}

impl DayRate {
    fn factor(self) -> f64 {
        match self {
            Self::Ordinary => 1.0,
            Self::TimeLapse => 12.0,
            Self::Fastest => 60.0,
        }
    }
}

/// A change to apply on one named world tick, in admission order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DayEdit {
    /// The new world endpoint that first reflects this edit.
    pub tick: u64,
    /// The requested change.
    pub change: DayChange,
}

/// One of the five public weather selections for the forest proving ground.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WeatherSelection {
    /// Clear sky and dry ground, no low mist or fog bank.
    #[default]
    Clear,
    /// Ground-hugging radiative valley mist pooling in hollows.
    LowMist,
    /// Advected fog bank obscuring sightlines through the bank.
    Fog,
    /// Closed overcast cloud deck with no rain.
    Overcast,
    /// Closed overcast storm deck with active vertical precipitation.
    Rain,
}

impl WeatherSelection {
    /// Whether this selection enables vertical precipitation.
    pub fn raining(self) -> bool {
        self == Self::Rain
    }

    /// Lowercase name reported in committed pages and diagnostics.
    pub fn name(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::LowMist => "low-mist",
            Self::Fog => "fog",
            Self::Overcast => "overcast",
            Self::Rain => "rain",
        }
    }
}

/// Authored environment controls. Renderer and wall clocks never write them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DayChange {
    /// Jump to the given normalized hour without integrating the skipped time.
    Jump(f64),
    /// Hold or release the Sun independently of an F1 pause.
    Hold(bool),
    /// Select the day rate from the current phase.
    Rate(DayRate),
    /// Cloud coverage, type and world wind targets. The rate preset owns time scale.
    Sky(Parameters),
    /// Select clear ground or radiatively cooled low mist.
    LowMist(bool),
    /// Select one of the five public weather presets.
    Weather(WeatherSelection),
}

/// Solar endpoints, including persistent markers for consumers that miss a draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DayPhase {
    start: f64,
    advance: f64,
    control_epoch: u64,
    cut_epoch: u64,
    held: bool,
    rate: DayRate,
    weather: WeatherSelection,
}

impl DayPhase {
    /// Sample along the forward arc, including through midnight.
    pub fn sample(self, alpha: f64) -> f64 {
        self.advance
            .mul_add(alpha.clamp(0.0, 1.0), self.start)
            .rem_euclid(1.0)
    }

    /// The committed revision of the accepted controls.
    pub fn control_epoch(self) -> u64 {
        self.control_epoch
    }

    /// Revision of the last light discontinuity, unchanged across ordinary midnight.
    pub fn cut_epoch(self) -> u64 {
        self.cut_epoch
    }

    /// Whether the Sun is held while world ticks continue.
    pub fn held(self) -> bool {
        self.held
    }

    /// The accepted rate preset, which takes effect again on release.
    pub fn rate(self) -> DayRate {
        self.rate
    }

    /// Whether the selected weather calls for radiative low mist.
    pub fn low_mist(self) -> bool {
        self.weather == WeatherSelection::LowMist
    }

    /// The accepted public weather selection.
    pub fn weather(self) -> WeatherSelection {
        self.weather
    }
}

/// The one cloud state and solar control record to install in a transactional world.
#[derive(Clone, Debug, PartialEq)]
pub struct ForestDay {
    clouds: Arc<State>,
    phase: DayPhase,
}

impl ForestDay {
    /// Take ownership of the cloud state at its current world endpoint.
    /// # Errors
    /// Rejects a phase outside the normalized day.
    pub fn new(mut clouds: State, phase: f64) -> Result<Self, Error> {
        if !crate::unit(phase) {
            return Err(Error::Invalid);
        }
        clouds.enable_world_transport();
        clouds.ground_mut().enable_authored_mist();
        Ok(Self {
            clouds: Arc::new(clouds),
            phase: DayPhase {
                start: phase.rem_euclid(1.0),
                advance: 0.0,
                control_epoch: 0,
                cut_epoch: 0,
                held: false,
                rate: DayRate::Ordinary,
                weather: WeatherSelection::Clear,
            },
        })
    }

    /// The published cloud-height wind in horizontal world metres per second.
    pub fn cloud_height_wind(&self) -> [f64; 2] {
        self.clouds.parameters().wind
    }

    /// Lease the committed cloud endpoint to any of its consumers.
    pub fn clouds(&self) -> &Arc<State> {
        &self.clouds
    }

    /// Solar endpoints and accepted controls in the same tick as the clouds.
    pub fn phase(&self) -> DayPhase {
        self.phase
    }

    /// Prepare and commit exactly one world tick. The supplied elevation sampler
    /// evaluates the same true Sun that the renderer uses, from normalized phase.
    /// # Errors
    /// Invalid or off-tick edits, a nonconsecutive tick or invalid arithmetic leave
    /// the entire endpoint unchanged. Low mist and fog require an authored ground model.
    pub fn step(
        &mut self,
        tick: u64,
        dt: f64,
        edits: &[DayEdit],
        ground: Option<&Ground>,
        sun_elevation: impl FnOnce(f64) -> f64,
    ) -> Result<(), Error> {
        let mut phase = DayPhase {
            start: self.phase.sample(1.0),
            advance: 0.0,
            ..self.phase
        };
        let mut jump = false;
        let mut sky = None;
        let mut weather_edit = None;
        for edit in edits {
            if edit.tick != tick {
                return Err(Error::Tick);
            }
            phase.control_epoch = phase.control_epoch.checked_add(1).ok_or(Error::Invalid)?;
            match edit.change {
                DayChange::Jump(value) if crate::unit(value) => {
                    phase.start = value.rem_euclid(1.0);
                    phase.cut_epoch = phase.control_epoch;
                    jump = true;
                }
                DayChange::Hold(held) => phase.held = held,
                DayChange::Rate(rate) => phase.rate = rate,
                DayChange::Sky(value) if value.valid() => sky = Some(value),
                DayChange::LowMist(mist) if ground.is_some() => {
                    phase.weather = if mist {
                        WeatherSelection::LowMist
                    } else {
                        WeatherSelection::Clear
                    };
                }
                DayChange::Weather(selection)
                    if ground.is_some()
                        || !matches!(
                            selection,
                            WeatherSelection::LowMist | WeatherSelection::Fog
                        ) =>
                {
                    phase.weather = selection;
                    weather_edit = Some(selection);
                }
                DayChange::Jump(_)
                | DayChange::Sky(_)
                | DayChange::LowMist(_)
                | DayChange::Weather(_) => {
                    return Err(Error::Invalid);
                }
            }
        }
        let scale = if phase.held { 1.0 } else { phase.rate.factor() };
        if !phase.held && !jump {
            phase.advance = dt * scale / FOREST_DAY_SECONDS;
        }

        let mut clouds = (*self.clouds).clone();
        let effective_sky = sky.or_else(|| {
            weather_edit.map(|selection| {
                let (coverage, kind) = match selection {
                    WeatherSelection::Clear => (0.0, 0.66),
                    WeatherSelection::LowMist | WeatherSelection::Fog => (0.25, 0.66),
                    WeatherSelection::Overcast | WeatherSelection::Rain => (1.0, 0.0),
                };
                Parameters {
                    coverage,
                    kind,
                    wind: clouds.parameters().wind,
                    time_scale: 1.0,
                    tower: None,
                }
            })
        });
        if let Some(target) = effective_sky {
            clouds.set_target(target)?;
        }
        if (phase.weather != self.phase.weather || weather_edit.is_some())
            && let Some(ground) = ground
        {
            // Radiative rows outline the valley hollows; non-radiative rows
            // hold the advected fog bank that obscures landmarks along the sightline.
            let (radiative, bank, moisture, range, spectral_slope) = match phase.weather {
                WeatherSelection::Clear => (0.0, 0.0, 0.0, 244_000.0, 0.0),
                WeatherSelection::LowMist => (0.8, 0.0, 1.0, 45_000.0, 1.2),
                WeatherSelection::Fog => (0.0, 1.0, 0.9, 35_000.0, 0.0),
                WeatherSelection::Overcast => (0.0, 0.0, 0.25, 80_000.0, 0.4),
                WeatherSelection::Rain => (0.0, 0.0, 0.7, 35_000.0, 0.2),
            };
            let amounts: Vec<f64> = ground
                .rows()
                .iter()
                .map(|row| if row.radiative { radiative } else { bank })
                .collect();
            clouds.ground_mut().set_targets(&amounts, moisture, range)?;
            clouds.ground_mut().set_angstrom_target(spectral_slope)?;
        }
        clouds.step_forest(tick, dt, scale)?;
        if let Some(ground) = ground.filter(|_| clouds.ground().radiative_day()) {
            clouds.advance_ground_cooling(
                ground,
                phase.advance * SOLAR_SECONDS_PER_DAY,
                sun_elevation(phase.sample(1.0)),
            )?;
        }
        self.clouds = Arc::new(clouds);
        self.phase = phase;
        Ok(())
    }
}
