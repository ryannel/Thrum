use super::{Event, Passage, Scene, Selection};
use crate::shore::Site;
use std::time::Duration;
use std::{error::Error, sync::Arc};
use thrum_app::sky::ContentStatus;
use thrum_cloud_model::{
    Affinity, AirMotion, Error as WeatherError, Fog, Ground, GroundProfile, State,
};
use thrum_clouds::{GroundConfig, Shade};
use thrum_render::{atmosphere::Aerosol, extract::SourceTick};

mod broken;
use broken::Station;

const NIGHT_START: f32 = 17.5;
const SUNRISE_BEARING: f32 = 64.;

// The playable scene and headless survey step the very same launch
// and walker paths. Their contact with the air precedes publication.
pub(super) struct Motion {
    lake: Arc<std::sync::Mutex<thrum_water_model::Map>>,
    launch: Option<crate::floating::Launch>,
    turn: Option<crate::shore::turn::Turn>,
    meter: Option<Station>,
}

impl Motion {
    fn new(shore: &mut crate::shore::WeatherShore, take: Passage) -> Result<Self, WeatherError> {
        Ok(Self {
            lake: Arc::clone(&shore.survey.map),
            launch: shore.launch.take(),
            turn: shore.local_wind.take(),
            meter: Station::new(take)?,
        })
    }

    fn wind(&mut self, endpoint: SourceTick, step: Duration) -> Option<([f64; 2], f64)> {
        self.turn
            .as_mut()
            .map(|turn| turn.at(endpoint, step, &self.lake.lock().expect("wind over lake")))
    }

    fn sweep(&mut self, take: Passage, tick: u64, dt: f64) -> [Option<AirMotion>; 2] {
        if let Some(boat) = &mut self.launch {
            return boat.step(tick, dt, &self.lake.lock().expect("launch"));
        }
        let walker = take.walking().then(|| {
            crate::shore::weather_walker(take, tick, &self.lake.lock().expect("lake trail"))
        });
        [walker, None]
    }

    fn model(&self, take: Passage) -> Result<GroundConfig, Box<dyn Error>> {
        let map = self.lake.lock().map_err(|_| "shore map")?;
        Ok(GroundConfig {
            surface: Arc::new(super::super::surface(&map)?),
            fog: Arc::new(take.mist_ground()?),
        })
    }
}

/// Extra data needed by the independent weather survey.
pub(super) struct Local {
    motion: Motion,
    pub(super) config: GroundConfig,
    pub(super) field: thrum_cloud_model::Field,
}

impl Local {
    pub(super) fn new(take: Passage) -> Result<Self, Box<dyn Error>> {
        let mut shore = crate::shore::weather_walk(Site::Lake, take)?;
        let mut motion = Motion::new(&mut shore, take)?;
        motion.wind(
            SourceTick {
                epoch: 0,
                timeline: 0,
                tick: 0,
            },
            Duration::from_nanos(16_666_667),
        );
        motion.sweep(take, 0, 0.);
        let config = motion.model(take)?;
        let (sky, _) = Selection::walk_quality();
        let field = thrum_cloud_model::Field::new(take.seed, sky.model, sky.types)?;
        Ok(Self {
            motion,
            config,
            field,
        })
    }

    pub(super) fn lookout(&self) -> Option<impl Fn(f32) -> [f32; 3] + use<>> {
        self.motion
            .launch
            .as_ref()
            .map(crate::floating::Launch::lookout)
    }

    pub(super) fn radiation(&self) -> Option<thrum_cloud_model::GroundRadiation> {
        self.motion.meter.as_ref()?.radiation()
    }

    pub(super) fn step(
        &mut self,
        take: Passage,
        state: &mut State,
        tick: u64,
        dt: f64,
    ) -> Result<(), WeatherError> {
        if self.motion.turn.is_some() {
            let step = Duration::try_from_secs_f64(dt).map_err(|_| WeatherError::Invalid)?;
            if step != Duration::from_nanos(16_666_667) {
                return Err(WeatherError::Invalid);
            }
            let wind = self.motion.wind(
                SourceTick {
                    epoch: 0,
                    timeline: 0,
                    tick,
                },
                step,
            );
            take.update_wind(state, &self.config.fog, wind, dt)?;
        }
        let body = self.motion.sweep(take, tick, dt);
        take.advance_mist(
            state,
            &self.config.fog,
            tick,
            dt,
            body.into_iter().flatten(),
            self.motion.meter.as_mut(),
        )
    }
}

impl Passage {
    pub(super) fn surface_forcing(self, forcing: &mut super::Forcing) {
        use super::{IceFeed, Sounding, WindChange};
        match self.event {
            Event::Hollow { broken } => {
                forcing.parameters.coverage = 0.;
                forcing.parameters.wind = [-0.62, 0.27];
                forcing.air.temperature = 8.;
                forcing.air.dew_point = if self.damp { 7.96 } else { 7.35 };
                // With broken cloud isolate only the change in shortwave heat.
                let deficit = if !broken && self.control { 0. } else { 6. };
                forcing.surface = Some((thrum_cloud_model::MistSurface::Ground(deficit), 1600.));
            }
            Event::Crossing { .. } | Event::Drift | Event::Mist => {
                forcing.parameters.coverage = 0.0;
                forcing.parameters.wind = [-0.38, 1.05];
                forcing.air.temperature = 3.;
                forcing.air.dew_point = 2.88;
                let water = if self.control && self.event == Event::Mist {
                    forcing.air.temperature
                } else {
                    21.
                };
                forcing.surface = Some((
                    thrum_cloud_model::MistSurface::Water(water),
                    crate::shore::bed::LAKE_FETCH,
                ));
                if self.event == Event::Drift {
                    // A change across the lake. Only the arriving air
                    // in the paired control retains the old moisture.
                    forcing.parameters.coverage = 0.67;
                    forcing.change = Some(WindChange {
                        tick: 600,
                        response: 4.,
                        wind: [3.8, 0.26],
                        inflow: if self.control {
                            forcing.air
                        } else {
                            Sounding {
                                temperature: 7.5,
                                dew_point: 0.25,
                                ..forcing.air
                            }
                        },
                    });
                    forcing.ice = Some(IceFeed {
                        centre: [8500., -21000.],
                        radius: 38000.,
                        depth: 1420.,
                        water_path: 21.,
                        shear: [9., 4.],
                        buoyancy: 0.,
                    });
                }
            }
            _ => unreachable!("no contact layer"),
        }
        // A moving deck above the inlet leaves the surface wind and
        // interaction waves intact. The valley alone has a thermal station.
        if self.broken_sky() || matches!(self.event, Event::Crossing { broken: true }) {
            forcing.parameters.coverage = 0.72;
            forcing.middle = Some(super::ElevatedLayer {
                altitude: 820.,
                depth: 1200.,
                deficit: 1.55,
                buoyancy: 0.0026,
                wind: [3.8, 1.3],
            });
        }
    }

    fn broken_sky(self) -> bool {
        matches!(self.event, Event::Hollow { broken: true })
    }

    pub(crate) fn local_mist(self) -> bool {
        matches!(
            self.event,
            Event::Crossing { .. } | Event::Drift | Event::Mist | Event::Hollow { .. }
        )
    }

    pub(crate) fn inlet(self) -> bool {
        matches!(
            self.event,
            Event::Crossing { .. } | Event::Drift | Event::Mist
        )
    }

    pub(super) fn mist_view(self) -> (f32, f32, f32, f32, f32) {
        if self.inlet() {
            let (bearing, pitch) = match (self.across(), self.event) {
                (_, Event::Crossing { .. }) if self.paired_launches() => (-24., -8.),
                (_, Event::Crossing { .. }) if self.following() => (154.00, -9.00),
                (true, Event::Crossing { .. }) => (137., -3.),
                (true, Event::Drift) => (-3., -4.),
                _ => (19., -3.),
            };
            (bearing, pitch, 16., 88., 6.5)
        } else if self.across() {
            (21., -5., 8., SUNRISE_BEARING, NIGHT_START)
        } else {
            (53., 1., 8., SUNRISE_BEARING, NIGHT_START)
        }
    }

    pub(super) fn mist_ground(self) -> Result<Ground, WeatherError> {
        let water = self.inlet();
        let row = Fog {
            liquid_water: if water { 0.00060 } else { 0.00036 },
            droplet_radius: if water { 5.5e-6 } else { 8.5e-6 },
            depth: if water { 4.3 } else { 8.4 },
            softness: if water { 0.82 } else { 1.8 },
            depression: if water { 0. } else { 0.18 },
            pooling: if water { 0. } else { 0.95 },
            drifting: false,
            affinity: if water && self.event != Event::Drift {
                Affinity::Water
            } else {
                Affinity::Any
            },
            centre: [0.; 2],
            radius: [50.; 2],
            noise: if water { 1. } else { 0.86 },
            noise_scale: if water { 4.1 } else { 12. },
            radiative: true,
        };
        Ground::new(
            GroundProfile {
                shore_margin: 2.4,
                calm: [1., 5.],
                twilight: [-5., 8.],
                cooling_seconds: 5400.,
                warming_seconds: 1200.,
            },
            vec![row],
        )?
        .with_noise_stretch([0.69, 1.37])?
        .with_rolling_mist(0.)
    }

    pub(super) fn start_air(
        self,
        state: &mut State,
        surface: Option<&thrum_cloud_model::Surface>,
    ) -> Result<(), WeatherError> {
        let ground = self.mist_ground()?;
        let forcing = self.forcing();
        let air = forcing.air;
        let (source, fetch) = forcing.surface.ok_or(WeatherError::Invalid)?;
        state
            .ground_mut()
            .set_surface_air(&ground, 0, air, source, fetch)?;
        if self.event == Event::Drift {
            // Headless callers can start the weather independently of
            // the walk. Use its same deterministic terrain and water.
            let surveyed;
            let surface = if let Some(s) = surface {
                s
            } else {
                let (lake, _) = crate::shore::bed::prepare(Site::Lake, None)
                    .map_err(|_| WeatherError::Invalid)?;
                surveyed = super::super::surface(&lake)?;
                &surveyed
            };
            state.ground_mut().resolve_surface_air(0, surface)?;
        }
        if let Some(mut sky) = Station::new(self)? {
            return sky.advance(state, &ground, 0.);
        }
        // Integrate the same cold pool when the observer joins later.
        // The crossing starts after five minutes over the warm lake.
        let mut seconds = 0.;
        // One solar second per fixed tick at the fastest supported
        // rate. A shorter stride resolves the first warm-water plumes.
        let stride = if self.inlet() && self.event != Event::Drift {
            0.125
        } else {
            1.
        };
        while seconds < state.time() {
            let dt = (state.time() - seconds).min(stride);
            seconds += dt;
            state.advance_ground_cooling(&ground, dt, self.elevation(seconds))?;
        }
        Ok(())
    }

    #[expect(clippy::cast_possible_truncation, reason = "bounded local solar clock")]
    fn elevation(self, seconds: f64) -> f64 {
        let (_, _, sun, _, hour) = self.mist_view();
        f64::from(if self.solar {
            crate::settings::solar_angles(hour + (seconds / 3600.) as f32).0
        } else {
            sun
        })
    }

    fn update_wind(
        self,
        state: &mut State,
        ground: &Ground,
        wind: Option<([f64; 2], f64)>,
        dt: f64,
    ) -> Result<(), WeatherError> {
        let Some((wind, share)) = wind else {
            return Ok(());
        };
        let forcing = self.forcing();
        let mut air = forcing.air;
        let incoming = forcing.change.ok_or(WeatherError::Invalid)?.inflow;
        air.temperature += (incoming.temperature - air.temperature) * share;
        air.dew_point += (incoming.dew_point - air.dew_point) * share;
        state.set_target(thrum_cloud_model::Parameters {
            wind,
            ..state.parameters()
        })?;
        let (source, fetch) = forcing.surface.ok_or(WeatherError::Invalid)?;
        super::haze::change(state, air, wind[0].hypot(wind[1]) * dt / fetch)?;
        state
            .ground_mut()
            .set_surface_air(ground, 0, air, source, fetch)
    }

    pub(super) fn advance_mist(
        self,
        state: &mut State,
        ground: &Ground,
        tick: u64,
        dt: f64,
        motion: impl IntoIterator<Item = AirMotion>,
        meter: Option<&mut Station>,
    ) -> Result<(), WeatherError> {
        let seconds = f64::from(self.start) + tick as f64 * f64::from(self.rate) / 60.;
        if let Some(station) = meter {
            station.step(state, ground, tick, dt)?;
        } else {
            state.step_day(tick, dt, self.elevation(seconds), ground)?;
        }
        if !(self.crossing() && self.control) {
            for body in motion {
                state.stir_air(body)?;
            }
        }
        Ok(())
    }

    pub(super) fn mist_scene(self, enabled: bool) -> Result<Scene, Box<dyn Error>> {
        let mut bank = crate::shore::weather_walk(Site::Lake, self)?;
        let mut mover = Motion::new(&mut bank, self)?;
        let shore = bank.survey;
        let mut scene = Scene {
            game: super::light_scene(
                if matches!(self.event, Event::Hollow { .. }) {
                    super::night::with_stars(shore.game, SUNRISE_BEARING + 90.)
                } else {
                    shore.game
                },
                crate::quality::launch(),
            )?,
            report: shore.report,
            weather: None,
            ground: None,
        };
        if !enabled {
            scene.game = scene.game.and_fixed_update_endpoint(move |endpoint, step| {
                mover.wind(endpoint, step);
                mover.sweep(self, endpoint.tick, step.as_secs_f64());
            });
            return Ok(scene);
        }
        let ground = mover.model(self)?;
        let model = Arc::clone(&ground.fog);
        let (source, initial) = self.weather_over(Some(&ground.surface))?;
        let mut state = initial.clone();
        let (mut config, sky) = Selection::walk_quality();
        config.seed = self.seed;
        let shade = Shade::new(config)?
            .with_sky_following_extent(sky)?
            .with_ground(ground.clone());
        let provider = shade.provider()?;
        let input = shade.input();
        let publish = input.publisher();
        publish.publish(Arc::new(state.clone()))?;
        let air = publish.clone();
        let game = scene
            .game
            .with_sky_overlay(Some(Aerosol::default()))
            .with_endpoint_aerosol(move |_, _| {
                air.aerosol(super::haze::GAS).expect("published clear air")
            })
            .with_sun_optical_depth(provider)
            .and_fixed_update_endpoint(move |endpoint, step| {
                let tick = endpoint.tick;
                let wind = mover.wind(endpoint, step);
                let motion = mover.sweep(self, tick, step.as_secs_f64());
                if tick == 0 {
                    state.clone_from(&initial);
                } else {
                    self.update_wind(&mut state, &model, wind, step.as_secs_f64())
                        .expect("incoming air");
                    self.advance_mist(
                        &mut state,
                        &model,
                        tick,
                        step.as_secs_f64(),
                        motion.into_iter().flatten(),
                        mover.meter.as_mut(),
                    )
                    .expect("local atmosphere");
                }
                publish
                    .publish(Arc::new(state.clone()))
                    .expect("mist publication");
            })
            .with_contribution(super::front_contribution(shade, source)?, || {
                ContentStatus::Drawn(1)
            });
        scene.game = game;
        scene.weather = Some(input);
        scene.ground = Some(ground);
        Ok(scene)
    }
}
