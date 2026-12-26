//! A pair of independently switchable weather layers for the valley comparison.
use super::{
    Affinity, Error, Fog, Ground, GroundConfig, GroundProfile, GroundState, OpenSky, Parameters,
    Selection, SharedMap, SkyGame, State, Weather, WeatherInput, surface,
};
use std::sync::Arc;

impl Selection {
    pub(crate) fn over_valley(
        self,
        game: SkyGame,
        map: &SharedMap,
        mist: bool,
        stride: Option<u32>,
        clock: Option<super::Publication>,
    ) -> Result<(SkyGame, WeatherInput), Box<dyn Error>> {
        let (config, mut sky) = Self::walk_quality();
        if let Some(stride) = stride {
            sky.refresh_stride = stride;
        }
        let (coverage, kind) = match self.weather {
            Weather::Front { .. } => {
                let state = self.state(None)?;
                return self
                    .install_layers(
                        game,
                        None,
                        config,
                        sky,
                        super::Layers {
                            state,
                            ground: None,
                            clock,
                        },
                    )
                    .map(|(game, input, _)| (game, input));
            }
            Weather::Fair => (0.45, OpenSky::HEAPS),
            Weather::Broken => (0.5, OpenSky::BANKS),
            Weather::SeaFog => (0., OpenSky::HEAPS),
            Weather::DawnMist => return Err("dawn-mist needs the island cooling history".into()),
        };
        let mut state = State::new(
            Parameters {
                coverage,
                kind,
                wind: [-2.94, -0.59],
                time_scale: if self.fast { 8. } else { 1. },
                tower: None,
            },
            5.,
            0,
        )?;
        let ground = if mist {
            let water = map.lock().map_err(|_| "surveyed water map")?;
            state.set_ground(GroundState::new(vec![1.], 1., 244_000.)?);
            Some(GroundConfig {
                surface: Arc::new(surface(&water)?),
                fog: Arc::new(moving_bank()?),
            })
        } else {
            None
        };
        // The channel is static throughout a take. The shared map owns
        // water elevation even in the control with its draw disabled.
        let (game, weather, _) = self.install_layers(
            game,
            None,
            config,
            sky,
            super::Layers {
                state,
                ground,
                clock,
            },
        )?;
        Ok((game, weather))
    }
}
fn moving_bank() -> Result<Ground, thrum_cloud_model::Error> {
    let fog = Ground::new(
        GroundProfile {
            shore_margin: 8.,
            calm: [2., 8.],
            twilight: [-6., 10.],
            cooling_seconds: 10_800.,
            warming_seconds: 3600.,
        },
        vec![Fog {
            liquid_water: 0.000_087,
            droplet_radius: 9.0e-6,
            depth: 7.8,
            softness: 5.1,
            depression: 0.,
            pooling: 0.63,
            drifting: true,
            affinity: Affinity::Any,
            centre: [72., 20.],
            radius: [263., 172.],
            noise: 0.72,
            noise_scale: 14.,
            radiative: false,
        }],
    )?;
    fog.with_noise_stretch([1.74, 1.0])
}
