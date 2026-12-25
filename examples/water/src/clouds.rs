//! The water scene's authored weather, surface field and fog table.
mod valley;

pub mod passage;

/// Fixed-tick clock from the physical weather publication. The valley
/// timing proof observes this independently of the water submission.
#[derive(Clone, Default)]
pub struct Publication(Arc<std::sync::Mutex<Option<Published>>>);

/// The submitted physical atmosphere, including the independent mist control.
#[derive(Clone, Copy)]
pub struct Published {
    /// Simulation tick and integrated seconds.
    pub clock: (u64, f64),
    /// Upper weather coverage.
    pub coverage: f64,
    /// Relative amount of the first, nonradiative fog layer.
    pub mist: f64,
}

impl Publication {
    /// Latest committed weather tick and integrated seconds.
    #[must_use]
    pub fn observed(&self) -> Option<Published> {
        *self.0.lock().ok()?
    }
}

struct Layers {
    state: State,
    ground: Option<GroundConfig>,
    clock: Option<Publication>,
}

use std::{
    error::Error,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
};
use thrum_app::sky::{Camera, ContentStatus, SkyGame};
use thrum_cloud_model::{
    Affinity, Fog, Ground, GroundProfile, GroundState, Parameters, Profile, State, Surface,
    SurfacePoint, Type,
};
use thrum_clouds::{
    GroundConfig, Shade, ShadeConfig, SkyProfile, SunLevel, SunProfile, WeatherInput,
    WeatherProfile,
};
use thrum_render::{atmosphere::Aerosol, contribution::SceneContribution};
use thrum_water_model::Map;

use crate::{SharedMap, SharedReport, island::Wind};

/// Authored cloud preset and the scene that supplies its surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weather {
    /// Fair-weather cumulus over the open sea.
    Fair,
    /// Broken cloud over the open sea.
    Broken,
    /// A line of growing storms crossing the trade wind.
    Front {
        /// Initial weather time in seconds.
        start: u16,
        /// Weather seconds per simulation second.
        rate: u8,
        /// Trace sunlight through the air along each view ray.
        spatial_air: bool,
    },
    /// A bank approaching the island from offshore.
    SeaFog,
    /// Steam mist over the island lake at dawn.
    DawnMist,
}

/// View of the bank from the deck or the shore.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BankView {
    /// Deck camera two kilometres from the leading shoulder.
    #[default]
    Offshore,
    /// Deck camera just outside the leading shoulder.
    Front,
    /// Deck camera inside the bank.
    Inside,
    /// View of the approaching bank and beach.
    Shore,
}

/// Opt-in weather and its authored inspection settings.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent authored inspection switches"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    /// Weather preset.
    pub weather: Weather,
    /// Select the 10° Sun.
    pub low_sun: bool,
    /// Use a 40 m open-sea or inside-the-bank camera.
    pub high: bool,
    /// Use 8× weather time.
    pub fast: bool,
    /// Use the sea scene with the moving craft in view.
    pub craft_view: bool,
    /// Fog bank camera.
    pub bank_view: BankView,
    /// View the lake an hour after sunrise.
    pub after_sunrise: bool,
}

/// A prepared water scene and its optional weather publication and ground model.
pub struct Scene {
    /// The ordinary running sky kit scene.
    pub game: SkyGame,
    /// Water pass report.
    pub report: SharedReport,
    /// Read-only handles for the scene's submitted cloud products.
    pub weather: Option<WeatherInput>,
    ground: Option<GroundConfig>,
}

impl Scene {
    /// Ground configuration with the surface from the game's latest accepted levels.
    #[must_use]
    pub fn ground(&self) -> Option<GroundConfig> {
        let mut ground = self.ground.clone()?;
        if let Some(surface) = self.weather.as_ref().and_then(WeatherInput::ground_surface) {
            ground.surface = surface;
        }
        Some(ground)
    }
}

impl Selection {
    /// Read the default-off selection from the native host's environment.
    pub fn from_variables(variable: impl Fn(&str) -> Option<String>) -> Option<Self> {
        Self::parse(&|(_, name)| variable(name))
    }

    /// Read the default-off selection from the browser's page query.
    pub fn from_query(query: &str) -> Option<Self> {
        Self::parse(&|(key, _)| crate::settings::query_value(query, key))
    }

    fn parse(get: &impl Fn((&str, &str)) -> Option<String>) -> Option<Self> {
        let weather = match get(("clouds", "THRUM_WATER_CLOUDS")).as_deref()? {
            "fair" => Weather::Fair,
            "broken" => Weather::Broken,
            "front" => {
                let start = get(("front-time", "THRUM_WATER_FRONT_TIME"))
                    .map_or(Some(320), |s| s.parse().ok())?;
                let rate = match get(("weather-speed", "THRUM_WATER_WEATHER_SPEED")).as_deref() {
                    None | Some("1") => 1,
                    Some("8") => 8,
                    Some("60") => 60,
                    _ => return None,
                };
                let spatial_air = match get(("front-air", "THRUM_WATER_FRONT_AIR")).as_deref() {
                    None | Some("average") => false,
                    Some("spatial") => true,
                    _ => return None,
                };
                Weather::Front {
                    start,
                    rate,
                    spatial_air,
                }
            }
            "sea-fog" => Weather::SeaFog,
            "dawn-mist" => Weather::DawnMist,
            _ => return None,
        };
        let bank_view = match get(("bank-view", "THRUM_WATER_BANK_VIEW")).as_deref() {
            Some("front") => BankView::Front,
            Some("inside") => BankView::Inside,
            Some("shore") => BankView::Shore,
            _ => BankView::Offshore,
        };
        Some(Self {
            weather,
            low_sun: get(("cloud-sun", "THRUM_WATER_CLOUD_SUN")).as_deref() == Some("low"),
            high: get(("cloud-height", "THRUM_WATER_CLOUD_HEIGHT")).as_deref() == Some("40"),
            fast: get(("weather-speed", "THRUM_WATER_WEATHER_SPEED")).as_deref() == Some("8"),
            craft_view: get(("cloud-view", "THRUM_WATER_CLOUD_VIEW")).as_deref() == Some("craft"),
            bank_view,
            after_sunrise: get(("mist-time", "THRUM_WATER_MIST_TIME")).as_deref() == Some("after"),
        })
    }

    pub(crate) fn front(self) -> bool {
        matches!(self.weather, Weather::Front { .. })
    }

    pub(crate) fn sun(self) -> f32 {
        match self.weather {
            Weather::DawnMist if self.after_sunrise => 12.0,
            Weather::DawnMist => 1.0,
            _ if self.low_sun => 10.0,
            _ => 60.0,
        }
    }

    pub(crate) fn height(self) -> f32 {
        if self.high { 40.0 } else { 2.0 }
    }

    pub(crate) fn open_sea_offset(self) -> [f32; 3] {
        // Frame the edge of the GPU Sun-path footprint where it crosses the
        // swell in the direction of the Sun. Both heights share the same view.
        match (self.weather, self.low_sun) {
            (Weather::Fair, false) => [-308.0, 0.0, -32.0],
            (Weather::Fair, true) => [-4348.0, 0.0, -232.0],
            (Weather::Broken, true) => [252.0, 0.0, 8.0],
            _ => [0.0; 3],
        }
    }

    /// Build the scene used by both shells. The control arm uses the same scene settings
    /// with no weather state, provider, or cloud contribution.
    /// # Errors
    /// Propagates invalid scene assets, terrain, weather or controls.
    /// # Panics
    /// Panics if a rendered lake control encounters a poisoned water map.
    pub fn build(self, draw_craft: bool, enabled: bool) -> Result<Scene, Box<dyn Error>> {
        let (game, report, map) = match self.weather {
            Weather::Fair | Weather::Broken | Weather::Front { .. } if self.craft_view => {
                let scene =
                    crate::floating::build(Wind::Trade, false, 1.0, std::f32::consts::PI, false)?;
                (scene.game, scene.report, None)
            }
            Weather::Fair | Weather::Broken | Weather::Front { .. } => {
                let (game, report) =
                    crate::build_open_sea(draw_craft, true, Some(Wind::Trade), Some(self))?;
                (game, report, None)
            }
            Weather::SeaFog | Weather::DawnMist => {
                let (game, report, map) =
                    crate::island::build_cloud_view(Wind::Trade, self, draw_craft)?;
                (game, report, Some(map))
            }
        };
        let game = game.with_temporal_sampling(true);
        if enabled {
            let (game, weather, ground) = self.install(game, map.as_ref())?;
            Ok(Scene {
                game,
                report,
                weather: Some(weather),
                ground,
            })
        } else {
            let game = if let Some(map) = map {
                game.with_render_control("lake.stage", move |stage, _| {
                    set_lake_stage(&mut map.lock().expect("island map"), stage);
                })?
            } else {
                game
            };
            Ok(Scene {
                game,
                report,
                weather: None,
                ground: None,
            })
        }
    }

    /// Build the selected Ground weather over the island with the forest river's water
    /// declaration: a mapped surface with its scene mirror, caustics and foam. On WebGPU's
    /// portable limits its bindings fit only without the Ground band.
    /// # Errors
    /// Propagates invalid scene assets, terrain, weather or controls.
    pub fn build_ground_river(self) -> Result<Scene, Box<dyn Error>> {
        let (game, report, map) = crate::island::build_ground_river_view(Wind::Trade, self)?;
        let (game, weather, ground) =
            self.install(game.with_temporal_sampling(true), Some(&map))?;
        Ok(Scene {
            game,
            report,
            weather: Some(weather),
            ground,
        })
    }

    pub(crate) fn camera(self) -> Camera {
        match self.weather {
            Weather::DawnMist => Camera::look_at([181.0, 18.0, 30.0], [182.0, 12.2, 6.0], 55.0),
            _ => match self.bank_view {
                BankView::Offshore => {
                    Camera::look_at([-4090.0, 2.0, 150.0], [-1000.0, 22.0, 22.0], 55.0)
                }
                BankView::Front => {
                    Camera::look_at([-2040.0, 2.0, 126.0], [-1150.0, 25.0, 22.0], 58.0)
                }
                BankView::Inside => {
                    Camera::look_at([-1320.0, self.height(), 100.0], [-110.0, 8.0, 10.0], 60.0)
                }
                BankView::Shore => {
                    Camera::look_at([-270.0, 17.0, 145.0], [-216.0, 3.0, 26.0], 72.0)
                }
            },
        }
    }

    pub(crate) fn over_walk(self, game: SkyGame) -> Result<SkyGame, Box<dyn Error>> {
        if !matches!(
            self.weather,
            Weather::Fair | Weather::Broken | Weather::Front { .. }
        ) {
            return Err("a water walk supports fair, broken or front clouds. Ground fog requires the island".into());
        }
        let (config, sky) = Self::walk_quality();
        self.install_sky(game, None, config, sky)
            .map(|(game, _, _)| game)
    }

    fn install(
        self,
        game: SkyGame,
        map: Option<&SharedMap>,
    ) -> Result<(SkyGame, WeatherInput, Option<GroundConfig>), Box<dyn Error>> {
        self.install_sky(game, map, profile(), sky_profile())
    }

    fn install_sky(
        self,
        game: SkyGame,
        map: Option<&SharedMap>,
        config: ShadeConfig,
        sky: SkyProfile,
    ) -> Result<(SkyGame, WeatherInput, Option<GroundConfig>), Box<dyn Error>> {
        let ground = map
            .map(|map| {
                let map = map.lock().map_err(|_| "water map")?;
                Ok::<_, Box<dyn Error>>(self.ground(&map)?)
            })
            .transpose()?;
        let state = self.state(ground.as_ref())?;
        self.install_layers(
            game,
            map,
            config,
            sky,
            Layers {
                state,
                ground,
                clock: None,
            },
        )
    }

    fn install_layers(
        self,
        game: SkyGame,
        map: Option<&SharedMap>,
        config: ShadeConfig,
        sky: SkyProfile,
        layers: Layers,
    ) -> Result<(SkyGame, WeatherInput, Option<GroundConfig>), Box<dyn Error>> {
        let Layers {
            mut state,
            ground,
            clock,
        } = layers;
        let mut shade = Shade::new(config)?.with_sky_following_extent(sky)?;
        if let Some(ground) = &ground {
            shade = shade.with_ground(ground.clone());
        }
        let provider = shade.provider()?;
        let input = shade.input();
        let contribution: Box<dyn SceneContribution> = if self.front() {
            front_contribution(shade, trade_front(&state)?)?
        } else {
            Box::new(shade)
        };
        let publication = input.publisher();
        let aerosol = ground.as_ref().map(|_| Aerosol::default());
        let radiative = ground
            .as_ref()
            .filter(|_| self.weather == Weather::DawnMist)
            .map(|ground| Arc::clone(&ground.fog));
        let sun = Arc::new(AtomicU32::new(self.sun().to_bits()));
        if let Some(ground) = &ground {
            publication.publish_surface(Arc::clone(&ground.surface))?;
        }
        let game = if let (Some(map), Some(_)) = (map, &ground) {
            let map = Arc::clone(map);
            let sun = Arc::clone(&sun);
            let publication = publication.clone();
            let mut last_stage = 0.0_f32.to_bits();
            game.with_render_control("lake.stage", move |stage, sky| {
                sun.store(sky.sun_elevation_degrees.to_bits(), Ordering::Relaxed);
                if stage.to_bits() != last_stage {
                    let mut map = map.lock().expect("island map");
                    set_lake_stage(&mut map, stage);
                    publication
                        .publish_surface(Arc::new(surface(&map).expect("bounded water levels")))
                        .expect("weather surface publication");
                    last_stage = stage.to_bits();
                }
            })?
        } else {
            game
        };
        let game = if self.front() {
            game.with_overcast_adaptation()
        } else {
            game
        };
        let game = if matches!(
            self.weather,
            Weather::Front {
                spatial_air: true,
                ..
            }
        ) {
            game.with_shadowed_sky_overlay()
        } else {
            game.with_sky_overlay(aerosol)
        };
        let game = game
            .with_sun_optical_depth(provider)
            .and_fixed_update(move |tick, step| {
                if tick != 0 {
                    if let Some(fog) = &radiative {
                        let elevation = f32::from_bits(sun.load(Ordering::Relaxed));
                        state.step_day(tick, step.as_secs_f64(), f64::from(elevation), fog)
                    } else {
                        state.step(tick, step.as_secs_f64())
                    }
                    .expect("fixed weather tick");
                }
                publication
                    .publish(Arc::new(state.clone()))
                    .expect("weather publication");
                if let Some(clock) = &clock {
                    *clock.0.lock().expect("published weather clock") = Some(Published {
                        clock: (state.tick(), state.time()),
                        coverage: state.parameters().coverage,
                        mist: state.ground().amount(0, false),
                    });
                }
            })
            .with_contribution(contribution, || ContentStatus::Drawn(1));
        Ok((game, input, ground))
    }

    /// Seed the same weather state as the scene's fixed clock.
    /// # Errors
    /// Returns invalid model parameters.
    pub fn state(self, ground: Option<&GroundConfig>) -> Result<State, thrum_cloud_model::Error> {
        let (coverage, kind, wind) = match self.weather {
            Weather::Front { start, rate, .. } => {
                let forcing = Wind::Trade.forcing();
                let (s, c) = forcing.wind_direction.sin_cos();
                let params = Parameters {
                    coverage: 0.91,
                    kind: 1.0,
                    wind: [forcing.wind_speed * c, forcing.wind_speed * s],
                    time_scale: f64::from(rate),
                    tower: None,
                };
                return State::new(params, 5.0, 0)?.with_initial_time(f64::from(start));
            }
            Weather::Fair => (0.50, 1.0, [10.0, 1.0]),
            Weather::Broken => (0.726, 0.42, [10.0, 1.0]),
            Weather::SeaFog => (0.0, 1.0, [5.5, 0.0]),
            Weather::DawnMist => (0.0, 1.0, [0.3, 0.1]),
        };
        let mut state = State::new(
            Parameters {
                coverage,
                kind,
                wind,
                time_scale: if self.fast { 8.0 } else { 1.0 },
                tower: None,
            },
            5.0,
            0,
        )?;
        if let Some(ground) = ground {
            let mist = self.weather == Weather::DawnMist;
            let mut controls =
                GroundState::new(vec![1.0], if mist { 0.46 } else { 1.0 }, 244_000.0)?;
            controls.set_radiative_day(mist);
            state.set_ground(controls);
            if mist {
                state.advance_ground_cooling(&ground.fog, 36_000.0, -10.0)?;
                if self.after_sunrise {
                    state.advance_ground_cooling(&ground.fog, 3600.0, 12.0)?;
                }
            }
        }
        Ok(state)
    }

    fn ground(self, map: &Map) -> Result<GroundConfig, thrum_cloud_model::Error> {
        let steam = self.weather == Weather::DawnMist;
        let row = Fog {
            liquid_water: if steam { 0.002_100 } else { 0.000_067 },
            droplet_radius: if steam { 8e-6 } else { 10e-6 },
            depth: if steam { 10.5 } else { 100.0 },
            softness: if steam { 1.2 } else { 48.0 },
            depression: 0.0,
            pooling: 0.0,
            drifting: !steam,
            affinity: Affinity::Water,
            centre: [-1110.0, 0.0],
            radius: [950.0, 1700.0],
            noise: if steam { 1.0 } else { 0.30 },
            noise_scale: if steam { 5.0 } else { 110.0 },
            radiative: steam,
        };
        let fog = Ground::new(
            GroundProfile {
                shore_margin: if steam { 3.5 } else { 18.0 },
                calm: [2.0, 8.0],
                twilight: [-6.0, 10.0],
                cooling_seconds: 10_800.0,
                warming_seconds: 3600.0,
            },
            vec![row],
        )?;
        let fog = if steam {
            fog.with_noise_stretch([2.1, 1.0])?
        } else {
            fog
        };
        Ok(GroundConfig {
            surface: Arc::new(surface(map)?),
            fog: Arc::new(fog),
        })
    }
}

fn front_contribution(
    shade: Shade,
    source: thrum_cloud_model::Front,
) -> Result<Box<dyn SceneContribution>, Box<dyn Error>> {
    use thrum_water::quality::Preset;
    // A front owns its own trace settings. The fair weather profile
    // above only sets its overlay extent and shadow map size.
    let level = match crate::quality::launch().preset().unwrap_or_default() {
        Preset::Low => 0,
        Preset::Medium => 1,
        Preset::High | Preset::Ultra => 2,
    };
    let mut front = shade.into_front(source)?;
    front.set_quality_knob("cloud front quality", level)?;
    front.commit_quality_knobs();
    Ok(Box::new(front))
}

fn trade_front(state: &State) -> Result<thrum_cloud_model::Front, thrum_cloud_model::Error> {
    // The trade wind was steady before tick zero. The weather epoch ages
    // cells but the committed wind integral starts at zero at that tick.
    let [dx, dz] = state.parameters().wind.map(|v| v * state.time());
    // Travel across the prevailing sea wind. The west end of the line
    // advects into view as the downdraft brings the rain towards the deck.
    thrum_cloud_model::Front::new(
        73,
        thrum_cloud_model::Sounding {
            temperature: 27.5,
            dew_point: 21.5,
            lapse_rate: 7.7,
            cap: 11800.0,
            shear: [14.0, -4.0],
        },
        thrum_cloud_model::ColdPool {
            origin: [-9500.0 + dx, 0.0, -21000.0 + dz],
            direction: [0.0, 1.0],
            depth: 1280.0,
            deficit: 7.6,
        },
    )?
    .with_local_trigger(-300.0)?
    .with_mixed_layer(1700.0, 0.0028)?
    .with_cirrus(1850.0, 0.42)
}

fn set_lake_stage(map: &mut Map, stage: f32) {
    map.set_stage(1, f64::from(stage))
        .expect("bounded lake stage");
}

fn surface(map: &Map) -> Result<Surface, thrum_cloud_model::Error> {
    let bed = map.bed();
    let (origin, spacing, size) = bed.lattice();
    let nodes = bed
        .heights()
        .iter()
        .enumerate()
        .map(|(index, &ground)| {
            let water = map.sample(bed.point(index)).map(|sample| sample.row.level);
            SurfacePoint { ground, water }
        })
        .collect::<Vec<_>>();
    Surface::new(origin, size, spacing, 3000.0, &nodes)
}

fn sky_profile() -> SkyProfile {
    SkyProfile {
        extent: [64, 36],
        step: 15.0,
        light_samples: 3,
        refresh_stride: 1,
    }
}

fn profile() -> ShadeConfig {
    ShadeConfig {
        seed: 39,
        model: Profile {
            pitch: 4600.0,
            puff_fade: 300.0,
            puff_erosion: 0.85,
            period: 1800.0,
            detail_mean: 0.5,
            erosion: 0.61,
        },
        types: vec![
            Type {
                base: 1600.0,
                depth: [465.0, 680.0],
                liquid_water: 0.000_350,
                droplet_radius: 10e-6,
                deck: 1.0,
                profile: [0.65, 0.19],
            },
            Type {
                base: 1600.0,
                depth: [1550.0, 2900.0],
                liquid_water: 0.000_335,
                droplet_radius: 11e-6,
                deck: 0.5,
                profile: [0.45, 0.33],
            },
            Type {
                base: 1600.0,
                depth: [1450.0, 3800.0],
                liquid_water: 0.000_320,
                droplet_radius: 12e-6,
                deck: 0.0,
                profile: [0.25, 0.47],
            },
        ],
        volume: thrum_clouds::WeatherVolumeProfile::default(),
        weather: WeatherProfile {
            size: 256,
            texels: vec![20.0, 80.0, 320.0, 1600.0],
            maximum_age: 0.5,
        },
        sun: SunProfile {
            size: 256,
            levels: [
                SunLevel {
                    texel: 80.0,
                    slices: 96,
                    maximum_age: 8.0 / 120.0,
                },
                SunLevel {
                    texel: 320.0,
                    slices: 128,
                    maximum_age: 32.0 / 120.0,
                },
                SunLevel {
                    texel: 1600.0,
                    slices: 128,
                    maximum_age: 128.0 / 120.0,
                },
            ],
            ground_size: 1024,
            lowest_elevation: 2.0_f64.to_radians(),
            border_fraction: 0.1,
        },
    }
}

impl Selection {
    fn walk_quality() -> (ShadeConfig, SkyProfile) {
        use thrum_water::quality::Preset;
        let (divisor, refresh_stride, light_samples) =
            match crate::quality::launch().preset().unwrap_or_default() {
                Preset::Low => (4, 4, 1),
                Preset::Medium => (2, 4, 2),
                Preset::High => (2, 2, 3),
                Preset::Ultra => (1, 1, 3),
            };
        let mut config = profile();
        // Keep the angular domain, including the penumbra, at every rung.
        // Preserve the weather map's physical reach as well as that of
        // the sun. The same row age now refreshes fewer columns.
        config.weather.size /= divisor;
        for texel in &mut config.weather.texels {
            *texel *= f64::from(divisor);
        }
        config.sun.size /= divisor;
        config.sun.ground_size /= divisor;
        for level in &mut config.sun.levels {
            level.texel *= f64::from(divisor);
        }
        let sky = SkyProfile {
            refresh_stride,
            light_samples,
            ..sky_profile()
        };
        (config, sky)
    }
}
