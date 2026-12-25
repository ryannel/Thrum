use super::{Rules, SimError, Simulation, WEATHER};
#[cfg(feature = "proving")]
use crate::clouds::WeatherSequence;
use std::sync::Arc;
use thrum_cloud_model::{DayChange, DayEdit, DayPhase, ForestDay};
use thrum_core::{
    Handle, StableId,
    sim::{
        ComponentKey, ComponentRegistry, ComponentSchemaId, GameRuntime, ReadPermit, WorldTxn,
        WritePermit,
    },
};

/// Transactional weather component owned by the V1 simulation world.
#[derive(Clone, PartialEq)]
pub struct Weather {
    model: WeatherModel,
    demo: Option<crate::clouds::PlacementDemo>,
    fauna: Option<Arc<crate::fauna::FaunaState>>,
    #[cfg(feature = "proving")]
    sequence: Option<(WeatherSequence, thrum_cloud_model::Parameters)>,
}

#[derive(Clone, PartialEq)]
enum WeatherModel {
    Legacy(Arc<thrum_cloud_model::State>, Option<GroundDay>),
    Forest(
        ForestDay,
        Arc<thrum_cloud_model::Ground>,
        Option<Arc<crate::rain::ForestRain>>,
    ),
}

impl Weather {
    pub(crate) fn new(
        state: thrum_cloud_model::State,
        demo: Option<crate::clouds::PlacementDemo>,
    ) -> Self {
        Self {
            model: WeatherModel::Legacy(Arc::new(state), None),
            demo,
            fauna: None,
            #[cfg(feature = "proving")]
            sequence: None,
        }
    }

    pub(crate) fn with_ground(mut self, fog: Arc<thrum_cloud_model::Ground>) -> Self {
        if let WeatherModel::Legacy(_, ground) = &mut self.model {
            *ground = Some(GroundDay {
                fog,
                solar: SolarTime::default(),
                held: false,
            });
        }
        self
    }

    /// Construct a forest day weather component with optional transactional rain.
    ///
    /// # Errors
    /// Rejects a phase outside `[0, 1)`.
    pub fn forest_with_rain(
        state: thrum_cloud_model::State,
        fog: Arc<thrum_cloud_model::Ground>,
        phase: f64,
        rain: Option<crate::rain::ForestRain>,
    ) -> Result<Self, thrum_cloud_model::Error> {
        Ok(Self {
            model: WeatherModel::Forest(ForestDay::new(state, phase)?, fog, rain.map(Arc::new)),
            demo: None,
            fauna: None,
            #[cfg(feature = "proving")]
            sequence: None,
        })
    }

    /// Attach committed-tick wildlife simulation to this forest weather component.
    #[must_use]
    pub fn with_fauna(mut self, fauna: crate::fauna::FaunaState) -> Self {
        self.fauna = Some(Arc::new(fauna));
        self
    }

    /// Committed wildlife state for this endpoint, when enabled.
    #[must_use]
    pub fn fauna(&self) -> Option<&Arc<crate::fauna::FaunaState>> {
        self.fauna.as_ref()
    }

    /// Construct the interactive forest environment proving-ground weather with
    /// transactional rain, starting clear at 16:00.
    ///
    /// # Errors
    /// Returns a cloud-model configuration refusal.
    pub fn forest_environment(
        fog: Arc<thrum_cloud_model::Ground>,
        rain: crate::rain::ForestRain,
    ) -> Result<Self, thrum_cloud_model::Error> {
        let initial = thrum_cloud_model::Parameters {
            coverage: 0.0,
            kind: 0.66,
            wind: [2.0, 0.0],
            time_scale: 1.0,
            tower: None,
        };
        let mut state = thrum_cloud_model::State::new(initial, 0.7, 0)?;
        state.set_ground(thrum_cloud_model::GroundState::new(
            vec![0.0; fog.rows().len()],
            0.0,
            244_000.0,
        )?);
        Self::forest_with_rain(state, fog, 16.0 / 24.0, Some(rain))
    }

    #[cfg(feature = "proving")]
    pub(crate) fn forest(
        state: thrum_cloud_model::State,
        fog: Arc<thrum_cloud_model::Ground>,
        phase: f64,
    ) -> Result<Self, thrum_cloud_model::Error> {
        Self::forest_with_rain(state, fog, phase, None)
    }

    pub(super) fn clouds(&self) -> &Arc<thrum_cloud_model::State> {
        match &self.model {
            WeatherModel::Forest(day, _, _) => day.clouds(),
            WeatherModel::Legacy(state, _) => state,
        }
    }

    pub(crate) fn forest_phase(&self) -> Option<DayPhase> {
        match &self.model {
            WeatherModel::Forest(day, _, _) => Some(day.phase()),
            WeatherModel::Legacy(..) => None,
        }
    }

    pub(crate) fn forest_rain(&self) -> Option<&crate::rain::ForestRain> {
        match &self.model {
            WeatherModel::Forest(_, _, rain) => rain.as_deref(),
            WeatherModel::Legacy(..) => None,
        }
    }

    pub(crate) fn solar(&self) -> Option<SolarTime> {
        match &self.model {
            WeatherModel::Legacy(_, ground) => ground.as_ref().map(|ground| ground.solar),
            WeatherModel::Forest(..) => None,
        }
    }

    #[cfg(feature = "proving")]
    pub(crate) fn with_sequence(
        mut self,
        sequence: WeatherSequence,
        initial: thrum_cloud_model::Parameters,
    ) -> Self {
        if sequence != WeatherSequence::Held {
            self.sequence = Some((sequence, initial));
        }
        self
    }
}

#[derive(Clone, PartialEq)]
struct GroundDay {
    fog: Arc<thrum_cloud_model::Ground>,
    solar: SolarTime,
    held: bool,
}

/// The endpoints of one committed solar tick, independent of advection.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct SolarTime {
    previous: f64,
    advance: f64,
}

impl Default for SolarTime {
    fn default() -> Self {
        Self {
            previous: 0.5,
            advance: 0.0,
        }
    }
}

impl SolarTime {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the normalized solar phase fits the Sun sampler"
    )]
    pub(crate) fn sample(self, alpha: f32) -> f32 {
        self.at(f64::from(alpha)) as f32
    }

    fn at(self, alpha: f64) -> f64 {
        self.advance.mul_add(alpha, self.previous).rem_euclid(1.0)
    }
}

pub(super) fn register(registry: &mut ComponentRegistry) -> Result<ComponentKey, SimError> {
    let key = registry
        .register_with_snapshot::<Weather>(ComponentSchemaId(6), Clone::clone, |_| {
            size_of::<thrum_cloud_model::State>() + size_of::<Weather>() + size_of::<usize>()
        })
        .map_err(|_| SimError::InvalidConfig)?;
    registry
        .select_publication::<Weather>(false)
        .map_err(|_| SimError::InvalidConfig)?;
    Ok(key)
}

pub(super) struct Permits {
    pub(super) handle: Option<Handle>,
    read: ReadPermit<Weather>,
    write: WritePermit<Weather>,
    last_step_us: std::sync::atomic::AtomicU64,
    pending_fauna: std::sync::Mutex<Option<crate::fauna::FaunaState>>,
}

#[cfg(not(target_arch = "wasm32"))]
fn now_us() -> f64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
        * 1_000_000.0
}

#[cfg(target_arch = "wasm32")]
fn now_us() -> f64 {
    web_sys::window()
        .and_then(|window| window.performance())
        .map_or(0.0, |perf| perf.now() * 1_000.0)
}

impl Permits {
    pub(super) fn new(runtime: &GameRuntime<Rules>) -> Result<Self, SimError> {
        Ok(Self {
            handle: None,
            read: runtime.read_permit(WEATHER).map_err(super::map_runtime)?,
            write: runtime.write_permit(WEATHER).map_err(super::map_runtime)?,
            last_step_us: std::sync::atomic::AtomicU64::new(0),
            pending_fauna: std::sync::Mutex::new(None),
        })
    }

    #[cfg(feature = "proving")]
    pub(super) fn last_step_us(&self) -> f64 {
        f64::from_bits(self.last_step_us.load(std::sync::atomic::Ordering::Relaxed))
    }

    pub(super) fn step(
        &self,
        world: &mut WorldTxn<'_>,
        tick: u64,
        dt: f64,
        commands: &[super::Command],
    ) -> Result<(), SimError> {
        let start = now_us();
        let result = self.step_inner(world, tick, dt, commands);
        let elapsed = (now_us() - start).max(0.0);
        self.last_step_us
            .store(elapsed.to_bits(), std::sync::atomic::Ordering::Relaxed);
        result
    }

    fn step_inner(
        &self,
        world: &mut WorldTxn<'_>,
        tick: u64,
        dt: f64,
        commands: &[super::Command],
    ) -> Result<(), SimError> {
        let handle = self.handle.ok_or(SimError::InvalidConfig)?;
        let mut value = world
            .with(&self.read, handle, Clone::clone)
            .map_err(|_| SimError::InvalidHandle)?;
        if let WeatherModel::Forest(day, ground, rain) = &mut value.model {
            let mut edits = Vec::new();
            for command in commands {
                match *command {
                    super::Command::EditForestDay(edit) => edits.push(edit),
                    super::Command::SetWeather(target) => {
                        edits.push(DayEdit {
                            tick,
                            change: DayChange::Sky(target),
                        });
                    }
                    super::Command::SetGroundWeather(target) => {
                        edits.push(DayEdit {
                            tick,
                            change: DayChange::LowMist(target.amounts[0] > 0.0),
                        });
                    }
                    super::Command::SetWeatherSolarTime { phase, held } => {
                        edits.push(DayEdit {
                            tick,
                            change: DayChange::Jump(f64::from(phase)),
                        });
                        edits.push(DayEdit {
                            tick,
                            change: DayChange::Hold(held),
                        });
                    }
                    _ => {}
                }
            }
            day.step(tick, dt, &edits, Some(ground.as_ref()), |phase| {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "matches the renderer's normalized Sun phase"
                )]
                let phase = phase as f32;
                let sun = crate::clouds::ground::sun(phase, tick, 1.0);
                f64::from(sun.toward_sun[1].asin().to_degrees())
            })
            .map_err(|_| SimError::InvalidConfig)?;
            if let Some(rain) = rain {
                let phase = day.phase();
                Arc::make_mut(rain)
                    .step_interval(tick, dt, phase.control_epoch(), phase.weather().raining())
                    .map_err(|_| SimError::InvalidConfig)?;
            }
            if value.fauna.is_none()
                && let Ok(mut pending) = self.pending_fauna.lock()
                && let Some(fauna) = pending.take()
            {
                value.fauna = Some(Arc::new(fauna));
            }
            if let Some(fauna) = &mut value.fauna {
                let fauna = Arc::make_mut(fauna);
                for command in commands {
                    if let super::Command::EditFauna(edit) = *command {
                        fauna.apply_edit(edit);
                    }
                }
                let rain_flux = rain.as_ref().map_or(0.0, |r| r.page().record.flux);
                fauna.step(tick, dt, day.phase(), rain_flux);
            }
            return world
                .put(&self.write, handle, value)
                .map(|_| ())
                .map_err(|_| SimError::InvalidHandle);
        }
        let WeatherModel::Legacy(state, ground_day) = &mut value.model else {
            unreachable!()
        };
        let state = Arc::make_mut(state);
        let mut solar_edit = None;
        for command in commands {
            match *command {
                super::Command::SetWeather(target) => {
                    state
                        .set_target(target)
                        .map_err(|_| SimError::InvalidConfig)?;
                    #[cfg(feature = "proving")]
                    {
                        value.sequence = None;
                    }
                }
                super::Command::SetGroundWeather(target) => {
                    if ground_day.is_none() {
                        return Err(SimError::InvalidConfig);
                    }
                    target
                        .apply(state.ground_mut())
                        .map_err(|_| SimError::InvalidConfig)?;
                }
                super::Command::SetWeatherSolarTime { phase, held } => {
                    solar_edit = Some((phase, held));
                }
                super::Command::EditForestDay(_) => return Err(SimError::InvalidConfig),
                _ => {}
            }
        }
        #[cfg(feature = "proving")]
        if let Some((sequence, initial)) = value.sequence {
            let seconds = tick as f64 * dt;
            if sequence == WeatherSequence::MistSweep {
                let t = (1.0 - (seconds / 60.0 - 1.0).abs()).clamp(0.0, 1.0);
                let amount = t * t * (3.0 - 2.0 * t);
                state
                    .ground_mut()
                    .set_targets(&[amount, 0.0], 0.0, 244_000.0)
                    .map_err(|_| SimError::InvalidConfig)?;
            }
            state
                .set_target(sequence.target(initial, seconds))
                .map_err(|_| SimError::InvalidConfig)?;
        }
        if let Some(demo) = value.demo {
            demo.step(state).map_err(|_| SimError::InvalidConfig)?;
        }
        state.step(tick, dt).map_err(|_| SimError::NonFinite)?;
        if let Some(ground) = ground_day {
            // At 1× the valley's authored day lasts five minutes. The cooling
            // model consumes hours of solar time while wind consumes game seconds.
            let radiative = state.ground().radiative_day();
            let rate = if radiative {
                state.parameters().time_scale
            } else {
                1.0
            };
            let advance = dt * rate / crate::clouds::ground::SOLAR_DAY_SECONDS;
            if let Some((_, held)) = solar_edit {
                ground.held = held;
            }
            ground.solar = SolarTime {
                previous: solar_edit
                    .map_or_else(|| ground.solar.at(1.0), |(phase, _)| f64::from(phase)),
                advance: if ground.held || solar_edit.is_some() {
                    0.0
                } else {
                    advance
                },
            };
            if radiative {
                let sun = crate::clouds::ground::sun(ground.solar.sample(1.0), tick, 1.0);
                state
                    .advance_ground_cooling(
                        &ground.fog,
                        advance * 86_400.0,
                        f64::from(sun.toward_sun[1].asin().to_degrees()),
                    )
                    .map_err(|_| SimError::InvalidConfig)?;
            }
        }
        world
            .put(&self.write, handle, value)
            .map_err(|_| SimError::InvalidHandle)?;
        Ok(())
    }
}

impl Simulation {
    /// Seed the singleton weather entity into a clouded simulation.
    ///
    /// # Errors
    /// Returns [`SimError::InvalidConfig`] when weather is absent or missing.
    pub fn seed_weather(&mut self, state: Option<Weather>) -> Result<(), SimError> {
        if let Some(permits) = &mut self.rules.weather {
            let initial = state.ok_or(SimError::InvalidConfig)?;
            let handle = self
                .runtime
                .seed(StableId(u128::MAX), |writer| {
                    writer.add(super::Position([0.0; 3]))?;
                    writer.add(super::Health(1))?;
                    writer.add(initial)?;
                    Ok(())
                })
                .map_err(super::map_runtime)?;
            permits.handle = Some(handle);
        }
        Ok(())
    }
    /// Attach committed-tick wildlife state to a seeded forest weather simulation.
    ///
    /// # Errors
    /// Returns [`SimError::InvalidConfig`] when weather is absent.
    pub fn attach_fauna(&mut self, fauna: crate::fauna::FaunaState) -> Result<(), SimError> {
        let permits = self.rules.weather.as_ref().ok_or(SimError::InvalidConfig)?;
        *permits
            .pending_fauna
            .lock()
            .map_err(|_| SimError::InvalidConfig)? = Some(fauna);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
