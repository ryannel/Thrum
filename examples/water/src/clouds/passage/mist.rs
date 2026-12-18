use super::{Event, Passage, Scene, Selection};
use crate::shore::Site;
use std::{error::Error, sync::Arc};
use thrum_app::sky::ContentStatus;
use thrum_cloud_model::{
    Affinity, AirMotion, Error as WeatherError, Fog, Ground, GroundProfile, MistSurface, State,
};
use thrum_clouds::{GroundConfig, Shade};
use thrum_render::atmosphere::Aerosol;

const NIGHT_START: f32 = 17.5;
const SUNRISE_BEARING: f32 = 64.;

// The playable scene and headless survey step the very same launch
// and walker paths. Their contact with the air precedes publication.
pub(super) struct Motion {
    lake: Arc<std::sync::Mutex<thrum_water_model::Map>>,
    launch: Option<crate::floating::Launch>,
}

impl Motion {
    fn new(shore: &mut crate::shore::WeatherShore) -> Self {
        Self {
            lake: Arc::clone(&shore.survey.map),
            launch: shore.launch.take(),
        }
    }

    fn sweep(&mut self, take: Passage, tick: u64, dt: f64) -> Option<AirMotion> {
        if let Some(boat) = &mut self.launch {
            return Some(boat.step(tick, dt, &self.lake.lock().expect("launch")));
        }
        take.walking().then(|| {
            crate::shore::weather_walker(take, tick, &self.lake.lock().expect("lake trail"))
        })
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
        let mut motion = Motion::new(&mut shore);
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

    pub(super) fn step(
        &mut self,
        take: Passage,
        state: &mut State,
        tick: u64,
        dt: f64,
    ) -> Result<(), WeatherError> {
        let body = self.motion.sweep(take, tick, dt);
        take.advance_mist(state, &self.config.fog, tick, dt, body)
    }
}

impl Passage {
    pub(crate) fn local_mist(self) -> bool {
        matches!(self.event, Event::Crossing | Event::Mist | Event::Hollow)
    }

    pub(crate) fn inlet(self) -> bool {
        matches!(self.event, Event::Crossing | Event::Mist)
    }

    pub(super) fn mist_view(self) -> (f32, f32, f32, f32, f32) {
        if self.inlet() {
            (19., -3., 16., 88., 6.5)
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
            affinity: if water {
                Affinity::Water
            } else {
                Affinity::Any
            },
            centre: [0.; 2],
            radius: [50.; 2],
            noise: if water { 1. } else { 0.70 },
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

    pub(super) fn start_air(self, state: &mut State) -> Result<(), WeatherError> {
        let ground = self.mist_ground()?;
        let air = self.forcing().air;
        let (source, fetch) = if self.inlet() {
            let t = if self.control && !self.crossing() {
                air.temperature
            } else {
                21.
            };
            (MistSurface::Water(t), crate::shore::bed::LAKE_FETCH)
        } else {
            (
                MistSurface::Ground(if self.control { 0. } else { 6. }),
                1600.,
            )
        };
        state
            .ground_mut()
            .set_surface_air(&ground, 0, air, source, fetch)?;
        // Integrate the same cold pool when the observer joins later.
        // The crossing starts after five minutes over the warm lake.
        let mut seconds = 0.;
        // One solar second per fixed tick at the fastest supported
        // rate. A shorter stride resolves the first warm-water plumes.
        let stride = if self.inlet() { 0.125 } else { 1. };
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

    pub(super) fn advance_mist(
        self,
        state: &mut State,
        ground: &Ground,
        tick: u64,
        dt: f64,
        motion: Option<AirMotion>,
    ) -> Result<(), WeatherError> {
        let seconds = f64::from(self.start) + tick as f64 * f64::from(self.rate) / 60.;
        state.step_day(tick, dt, self.elevation(seconds), ground)?;
        if let Some(body) = motion.filter(|_| !(self.crossing() && self.control)) {
            state.stir_air(body)?;
        }
        Ok(())
    }

    pub(super) fn mist_scene(self, enabled: bool) -> Result<Scene, Box<dyn Error>> {
        let mut bank = crate::shore::weather_walk(Site::Lake, self)?;
        let mut mover = Motion::new(&mut bank);
        let shore = bank.survey;
        let mut scene = Scene {
            game: if self.event == Event::Hollow {
                super::night::with_stars(shore.game, SUNRISE_BEARING + 90.)
            } else {
                shore.game
            }
            .with_nightglow(),
            report: shore.report,
            weather: None,
            ground: None,
        };
        if !enabled {
            scene.game = scene.game.and_fixed_update(move |tick, step| {
                mover.sweep(self, tick, step.as_secs_f64());
            });
            return Ok(scene);
        }
        let ground = mover.model(self)?;
        let model = Arc::clone(&ground.fog);
        let (source, initial) = self.weather()?;
        let mut state = initial.clone();
        let (mut config, sky) = Selection::walk_quality();
        config.seed = self.seed;
        let shade = Shade::new(config)?
            .with_sky_following_extent(sky)?
            .with_ground(ground.clone());
        let provider = shade.provider()?;
        let input = shade.input();
        let publish = input.publisher();
        let game = scene
            .game
            .with_sky_overlay(Some(Aerosol::default()))
            .with_sun_optical_depth(provider)
            .and_fixed_update(move |tick, step| {
                let motion = mover.sweep(self, tick, step.as_secs_f64());
                if tick == 0 {
                    state.clone_from(&initial);
                } else {
                    self.advance_mist(&mut state, &model, tick, step.as_secs_f64(), motion)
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
