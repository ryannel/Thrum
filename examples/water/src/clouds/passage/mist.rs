use super::{Passage, Scene, Selection};
use crate::shore::Site;
use std::{error::Error, sync::Arc};
use thrum_app::sky::ContentStatus;
use thrum_cloud_model::{Affinity, Fog, Ground, GroundProfile};
use thrum_clouds::{GroundConfig, Shade};
use thrum_render::atmosphere::Aerosol;

impl Passage {
    pub(super) fn advance_mist(
        self,
        state: &mut thrum_cloud_model::State,
        tick: u64,
        dt: f64,
        motion: Option<thrum_cloud_model::AirMotion>,
    ) {
        state.step(tick, dt).expect("mist step");
        if let Some(body) = motion.filter(|_| !self.control) {
            state.stir_air(body).expect("air motion");
        }
    }
    pub(super) fn mist_scene(self, enabled: bool) -> Result<Scene, Box<dyn Error>> {
        let crate::shore::WeatherShore {
            survey: shore,
            mut launch,
        } = crate::shore::weather_walk(Site::Lake, self)?;
        let lake = Arc::clone(&shore.map);
        let mut advance = move |tick, dt| {
            launch
                .as_mut()
                .map(|vessel| vessel.step(tick, dt, &lake.lock().expect("lake")))
        };
        let mut scene = Scene {
            game: shore.game.with_nightglow(),
            report: shore.report,
            weather: None,
            ground: None,
        };
        if !enabled {
            scene.game = scene.game.and_fixed_update(move |tick, step| {
                advance(tick, step.as_secs_f64());
            });
            return Ok(scene);
        }
        let map = shore.map.lock().map_err(|_| "shore map")?;
        let surface = Arc::new(super::super::surface(&map)?);
        let row = Fog {
            liquid_water: 0.00060,
            droplet_radius: 5.5e-6,
            depth: 4.3,
            softness: 0.82,
            depression: 0.,
            pooling: 0.,
            drifting: false,
            affinity: Affinity::Water,
            centre: [0.; 2],
            radius: [50.; 2],
            noise: 1.,
            noise_scale: 4.1,
            radiative: false,
        };
        let fog = Ground::new(
            GroundProfile {
                shore_margin: 2.4,
                calm: [2., 8.],
                twilight: [-6., 10.],
                cooling_seconds: 10800.,
                warming_seconds: 3600.,
            },
            vec![row],
        )?
        .with_noise_stretch([0.69, 1.37])?
        .with_rolling_mist(61.)?;
        let ground = GroundConfig {
            surface,
            fog: Arc::new(fog),
        };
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
                let motion = advance(tick, step.as_secs_f64());
                if tick == 0 {
                    state.clone_from(&initial);
                } else {
                    self.advance_mist(&mut state, tick, step.as_secs_f64(), motion);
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
