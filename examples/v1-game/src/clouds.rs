//! The V1 game's cloud look and weather defaults; the engine supplies mechanisms.
pub(crate) mod ground;
pub use ground::{GroundTargets, GroundWeather};
use thrum_cloud_model::{Parameters, State, Type};
use thrum_clouds::{OpenSky, ShadeConfig};

/// Checks for the weather map produced at the game's authored scale.
#[cfg(feature = "proving")]
pub mod qualification;

mod library;
pub use library::PlacedSky;

/// The four weather presets authored for this game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeatherPreset {
    /// No procedural cloud.
    Clear,
    /// Scattered heaped cloud.
    Fair,
    /// Banks of heaps with light between them.
    Broken,
    /// A closed layered deck.
    Overcast,
}

impl WeatherPreset {
    #[cfg(any(not(target_arch = "wasm32"), feature = "proving"))]
    pub(crate) fn named(name: &str) -> Option<Self> {
        match name {
            "clear" => Some(Self::Clear),
            "fair" => Some(Self::Fair),
            "broken" => Some(Self::Broken),
            "overcast" => Some(Self::Overcast),
            _ => None,
        }
    }

    /// Initial controls for this sky, with the game's usual wind and time scale.
    pub fn parameters(self) -> Parameters {
        let (coverage, kind) = match self {
            Self::Clear => (0.0, OpenSky::HEAPS),
            Self::Fair => (0.45, OpenSky::HEAPS),
            Self::Broken => (0.5, OpenSky::BANKS),
            Self::Overcast => (1.0, OpenSky::OVERCAST),
        };
        Parameters {
            coverage,
            kind,
            wind: [10.0, 0.0],
            time_scale: 1.0,
            tower: None,
        }
    }
}

/// An optional, deterministic weather sequence in the V1 scene.
#[cfg(feature = "proving")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WeatherSequence {
    /// Keep the selected initial parameters.
    #[default]
    Held,
    /// Ease through clear, fair, broken, overcast and clear over four minutes.
    Presets,
    /// Ease the coverage of the deck from clear to closed and back in two minutes.
    CoverageSweep,
    /// Ease the valley mist amount from zero to full and back over two minutes.
    MistSweep,
    /// Drive the forest proving ground through its shared world-tick route.
    ForestDay,
    /// Drive the five-selection forest rain and timing proving-ground route.
    ForestRain,
    /// Turn the selected wind 90 degrees after ten seconds.
    WindTurn,
}

#[cfg(feature = "proving")]
impl WeatherSequence {
    pub(crate) fn target(self, initial: Parameters, seconds: f64) -> Parameters {
        match self {
            Self::Held | Self::MistSweep | Self::ForestDay | Self::ForestRain => initial,
            Self::WindTurn => Parameters {
                wind: if seconds < 10.0 {
                    initial.wind
                } else {
                    [-initial.wind[1], initial.wind[0]]
                },
                ..initial
            },
            Self::CoverageSweep => {
                let t = (1.0 - (seconds / 60.0 - 1.0).abs()).clamp(0.0, 1.0);
                Parameters {
                    coverage: t * t * (3.0 - 2.0 * t),
                    kind: OpenSky::OVERCAST,
                    ..initial
                }
            }
            Self::Presets => {
                let (from, to, start) = match seconds {
                    t if t < 60.0 => (WeatherPreset::Clear, WeatherPreset::Fair, 0.0),
                    t if t < 120.0 => (WeatherPreset::Fair, WeatherPreset::Broken, 60.0),
                    t if t < 180.0 => (WeatherPreset::Broken, WeatherPreset::Overcast, 120.0),
                    _ => (WeatherPreset::Overcast, WeatherPreset::Clear, 180.0),
                };
                let elapsed = seconds - start;
                let ease = |fraction: f64| {
                    let t = fraction.clamp(0.0, 1.0);
                    t * t * (3.0 - 2.0 * t)
                };
                // Let the deck start forming before losing the heaped banks.
                let coverage_duration = if from == WeatherPreset::Fair {
                    48.0
                } else {
                    60.0
                };
                let coverage_blend = ease(elapsed / coverage_duration);
                // Return to the fair type only after the layer has cleared.
                // Bringing up its cumulus sooner can grow new clouds in the
                // last thin patches of the dissolving deck.
                let kind_blend = if to == WeatherPreset::Clear {
                    ease((elapsed - 60.0) / 10.0)
                } else {
                    ease(elapsed / 60.0)
                };
                let a = from.parameters();
                let b = to.parameters();
                let coverage = if to == WeatherPreset::Clear {
                    // Spend most of the minute opening holes in the deck.
                    // A small coverage change here thins a broad area at once.
                    let thinning = 0.20 * ease(elapsed / 8.0);
                    let opening = 0.26 * ease((elapsed - 8.0) / 43.0);
                    let clearing = 0.54 * ease((elapsed - 51.0) / 9.0);
                    1.0 - (thinning + opening + clearing)
                } else {
                    (b.coverage - a.coverage).mul_add(coverage_blend, a.coverage)
                };
                Parameters {
                    coverage,
                    kind: (b.kind - a.kind).mul_add(kind_blend, a.kind),
                    ..initial
                }
            }
        }
    }
}

/// Cloud capabilities selected by the V1 game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CloudSelection {
    /// Keep the original world, publication and render graph.
    #[default]
    Off,
    /// Weather and ground shade, with no visible cloud layer.
    Shade,
    /// Weather, shade and the visible cloud layer.
    Sky,
    /// Weather, shade, visible clouds and world lighting through the sky overlay.
    WorldLight,
    /// A finite, wind-driven convective line crossing the valley.
    Front,
    /// Ground condensate with the valley surface, visible sky and world light.
    Ground(GroundWeather),
}

impl CloudSelection {
    pub(crate) const NAMES: &str = "off, shade, sky, world-light, front, ground-clear, ground-half, ground, ground-fog, ground-fog-edge, ground-fog-outside, ground-mist-bank, ground-mist-far, dawn-mist, forest-ground, sea-fog, ground-low-deck or ground-bank-<metres>";

    pub(crate) fn named(name: &str) -> Option<Self> {
        Some(match name {
            "off" => Self::Off,
            "shade" => Self::Shade,
            "sky" => Self::Sky,
            "world-light" | "world-light-local-volumes" => Self::WorldLight,
            "front" => Self::Front,
            "ground-clear" => Self::Ground(GroundWeather::Clear),
            "ground-half" => Self::Ground(GroundWeather::HalfMist),
            "ground" => Self::Ground(GroundWeather::Mist),
            "ground-fog" => Self::Ground(GroundWeather::Fog),
            "ground-fog-edge" => Self::Ground(GroundWeather::FogEdge),
            "ground-fog-outside" => Self::Ground(GroundWeather::FogOutside),
            "ground-mist-bank" => Self::Ground(GroundWeather::MistAndBank),
            "ground-mist-far" => Self::Ground(GroundWeather::FarMist),
            "dawn-mist" => Self::Ground(GroundWeather::DawnMist),
            "forest-ground" => Self::Ground(GroundWeather::ForestMist),
            "sea-fog" => Self::Ground(GroundWeather::SeaFog),
            "ground-low-deck" => Self::Ground(GroundWeather::LowDeck),
            "ground-bank-200" => Self::Ground(GroundWeather::HandoverBank(200)),
            "ground-bank-350" => Self::Ground(GroundWeather::HandoverBank(350)),
            "ground-bank-450" => Self::Ground(GroundWeather::HandoverBank(450)),
            "ground-bank-700" => Self::Ground(GroundWeather::HandoverBank(700)),
            _ => return None,
        })
    }

    pub(crate) fn profile(self, shapes: Option<&PlacedSky>) -> ShadeConfig {
        let authored = shapes.and_then(PlacedSky::profile);
        let mut config = authored.cloned().unwrap_or_else(shade_config);
        if self == Self::Front {
            config.sun.ground_size = 256;
        }
        if self == Self::Ground(GroundWeather::LowDeck) {
            config.model.pitch = 250.0;
            config.model.puff_fade = 100.0;
            config.model.erosion = 0.64;
            config.weather.texels = vec![20.0, 80.0, 320.0, 1600.0];
            config.weather.size = 256;
            config.weather.maximum_age = 0.5;
            let deck = Type {
                base: 125.0,
                depth: [108.0, 119.0],
                liquid_water: 0.000_22,
                droplet_radius: 5e-6,
                deck: 1.0,
                profile: [0.23, 0.22],
            };
            config.types.fill(deck);
        }
        config
    }

    pub(crate) fn default_weather(self) -> Parameters {
        match self {
            Self::Front => Parameters {
                coverage: 0.9,
                kind: 1.0,
                wind: [0.0; 2],
                time_scale: 1.0,
                tower: None,
            },
            Self::Ground(GroundWeather::DawnMist | GroundWeather::ForestMist) => Parameters {
                wind: [0.0; 2],
                ..WeatherPreset::Clear.parameters()
            },
            Self::Ground(GroundWeather::SeaFog) => Parameters {
                wind: [2.0, 0.0],
                ..WeatherPreset::Clear.parameters()
            },
            _ => WeatherPreset::Fair.parameters(),
        }
    }

    pub(crate) fn weather(self, initial: Parameters) -> Parameters {
        if self == Self::Ground(GroundWeather::LowDeck) {
            Parameters {
                coverage: 0.78,
                kind: 0.0,
                ..initial
            }
        } else {
            initial
        }
    }

    pub(crate) fn world_light(self) -> bool {
        matches!(self, Self::WorldLight | Self::Front | Self::Ground(_))
    }

    pub(crate) fn sky_profile(self, extent: [u32; 2]) -> Option<thrum_clouds::SkyProfile> {
        let sky = thrum_clouds::SkyProfile {
            extent,
            ..OpenSky::sky()
        };
        match self {
            Self::Ground(_) => Some(OpenSky::sky_over_ground(sky)),
            _ => (self == Self::Sky || self.world_light()).then_some(sky),
        }
    }
}

pub(crate) const WORLD_LIGHT_AIR_SHADOW: bool = true;

/// Distant heaped density reader, fill and sparse residency for a run record.
#[cfg(feature = "proving")]
pub(crate) fn heaped_report(input: &thrum_clouds::WeatherInput) -> Option<serde_json::Value> {
    let record = input.heaped_record()?;
    let frames = record.sparse_frames + record.walk_frames;
    #[expect(clippy::cast_precision_loss, reason = "record means")]
    let mean = |sum: u64| {
        if frames == 0 {
            0.0
        } else {
            sum as f64 / frames as f64
        }
    };
    Some(serde_json::json!({
        "reader": if record.walks { "formation walk" } else { "coarse levels" },
        "sparse_frames": record.sparse_frames,
        "walk_frames": record.walk_frames,
        "fill_words_mean": mean(record.fill_words),
        "fill_words_peak": record.fill_words_peak,
        "bricks_filled_mean": mean(record.bricks_filled),
        "bricks_filled_peak": record.bricks_filled_peak,
        "missing_peak": record.missing_peak,
        "coarse": record.coarse.map(|coarse| serde_json::json!({
            "resident": coarse.resident,
            "missing": coarse.missing,
            "slots": coarse.slots,
            "filled": coarse.filled,
            "pool_bytes": coarse.pool_bytes,
            "levels": coarse.levels.iter().flatten().map(|level| serde_json::json!({
                "voxel_m": level.voxel,
                "side": level.side,
            })).collect::<Vec<_>>(),
            "largest_storage_binding": coarse.largest_binding,
            "storage_binding_limit": coarse.binding_limit,
        })),
        "local_light": light_report(input),
    }))
}

/// The local light selection, fill, size and fallbacks for a run record.
#[cfg(feature = "proving")]
fn light_report(input: &thrum_clouds::WeatherInput) -> Option<serde_json::Value> {
    let light = input.light_record()?;
    #[expect(clippy::cast_precision_loss, reason = "record means")]
    let fill_mean = if light.cache_frames == 0 {
        0.0
    } else {
        light.nodes_filled as f64 / light.cache_frames as f64
    };
    Some(serde_json::json!({
        "selection": if light.cached { "cache" } else { "taps" },
        "cache_frames": light.cache_frames,
        "tap_frames": light.tap_frames,
        "nodes_filled_mean": fill_mean,
        "nodes_filled_peak": light.nodes_filled_peak,
        "nodes": light.nodes,
        "bytes": light.bytes,
        "storage_binding_limit": light.binding_limit,
        "fallback_samples": light.fallback_samples,
        "last_fallback_frame": light.last_fallback_frame,
        "deck_samples": light.deck_samples,
        "last_deck_frame": light.last_deck_frame,
        "fine_filling": light.fine_filling,
        "bricks_waiting": light.bricks_waiting,
    }))
}

#[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
pub(crate) fn form_digest() -> &'static str {
    static DIGEST: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    DIGEST.get_or_init(|| {
        let selection = CloudSelection::WorldLight;
        let config = selection.profile(None);
        let sky = selection.sky_profile([1; 2]).expect("WorldLight has a sky");
        let settings = config
            .weather
            .texels
            .iter()
            .map(|v| v.to_bits())
            .chain(config.volume.voxels.into_iter().map(f64::to_bits))
            .chain(config.volume.coarse.into_iter().flat_map(|level| {
                [
                    level.voxel[0].to_bits(),
                    level.voxel[1].to_bits(),
                    u64::from(level.side),
                ]
            }))
            .chain([u64::from(config.volume.coarse_slots)])
            .chain(config.sun.levels.into_iter().flat_map(|level| {
                [
                    level.texel.to_bits(),
                    u64::from(level.slices),
                    level.maximum_age.to_bits(),
                ]
            }))
            .chain([
                u64::from(config.seed),
                u64::from(config.weather.size),
                u64::from(config.volume.size),
                u64::from(config.sun.size),
                u64::from(sky.step.to_bits()),
                u64::from(sky.refresh_stride),
                u64::from(sky.light_samples),
                u64::from(WORLD_LIGHT_AIR_SHADOW),
            ])
            .collect::<Vec<_>>();
        thrum_clouds::form_digest_with_settings(&settings)
    })
}

pub(crate) fn prepare_shade(
    selection: CloudSelection,
    sky: Option<thrum_clouds::SkyProfile>,
    shapes: Option<&PlacedSky>,
    ground: Option<&thrum_clouds::GroundConfig>,
) -> Result<thrum_clouds::Shade, thrum_clouds::Error> {
    let config = selection.profile(shapes);
    let shade = match sky {
        // The storm line has clouds of its own, and takes only the size of its maps from here.
        Some(profile) if selection == CloudSelection::Front => {
            thrum_clouds::Shade::new(config)?.with_sky(profile)?
        }
        sky => OpenSky::dressed(config, sky)?,
    };
    Ok(if let Some(ground) = ground {
        shade.with_ground(ground.clone())
    } else {
        shade
    })
}

pub(crate) fn front_sky(
    shade: thrum_clouds::Shade,
    shapes: Option<&PlacedSky>,
) -> Result<Box<dyn thrum_render::contribution::SceneContribution>, String> {
    if shapes.is_some() {
        return Err("placed clouds and a convective line require separate skies".into());
    }
    let front = thrum_cloud_model::Front::new(
        39,
        thrum_cloud_model::Sounding {
            temperature: 25.0,
            dew_point: 19.0,
            lapse_rate: 7.6,
            cap: 10200.0,
            shear: [13.0, -4.0],
        },
        thrum_cloud_model::ColdPool {
            origin: [0.0, 0.0, -21000.0],
            direction: [0.0, 1.0],
            depth: 1200.0,
            deficit: 7.0,
        },
    )
    .and_then(|line| line.with_local_trigger(-300.0))
    .and_then(|line| line.with_mixed_layer(1950.0, 0.004))
    .and_then(|line| line.with_cirrus(1600.0, 0.38))
    .map_err(|e| e.to_string())?;
    let sky = shade.into_front(front).map_err(|e| e.to_string())?;
    Ok(Box::new(sky))
}

pub(crate) fn with_shade(
    contribution: Box<dyn thrum_render::contribution::SceneContribution>,
    input: Option<&thrum_clouds::WeatherInput>,
    sky: Option<thrum_clouds::SkyProfile>,
    shapes: Option<&PlacedSky>,
    ground: Option<&thrum_clouds::GroundConfig>,
    selection: CloudSelection,
) -> Result<Box<dyn thrum_render::contribution::SceneContribution>, String> {
    let Some(input) = input else {
        return Ok(contribution);
    };
    let shade = prepare_shade(selection, sky, shapes, ground)
        .map_err(|error| error.to_string())?
        .with_input(input.clone());
    let members = if selection == CloudSelection::Front {
        vec![contribution, front_sky(shade, shapes)?]
    } else if let Some(shapes) = shapes {
        let (assets, shade) = shapes.shade(shade)?;
        vec![contribution, Box::new(assets), Box::new(shade)]
    } else {
        vec![contribution, Box::new(shade)]
    };
    Ok(Box::new(
        thrum_render::contribution::SceneContributions::new(members),
    ))
}

/// The clouds of the valley: the sky that every game stands under, raised clear of the ridges.
pub fn shade_config() -> ShadeConfig {
    OpenSky {
        raised: 300.0,
        ..OpenSky::default()
    }
    .config()
}

/// Initial fair weather. Travel and weather time start at the world's tick zero.
/// # Panics
/// Only if the game's static defaults violate the model's invariants.
pub fn initial_state() -> State {
    State::new(WeatherPreset::Fair.parameters(), 5.0, 0)
        .expect("the game's weather defaults are finite and in range")
}
