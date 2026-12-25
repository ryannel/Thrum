//! The V1 game's cloud look and weather defaults; the engine supplies mechanisms.
pub(crate) mod ground;
pub use ground::{GroundTargets, GroundWeather};
use thrum_cloud_model::{Parameters, Profile, State, Type};
use thrum_clouds::{ShadeConfig, SunLevel, SunProfile, WeatherProfile};

/// Checks for the weather map produced at the game's authored scale.
#[cfg(feature = "proving")]
pub mod qualification;

mod library;
pub use library::PlacedSky;
pub(crate) use library::PlacementDemo;

pub(crate) const GROUND_SIZE: u32 = 1024;

/// The four weather presets authored for this game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeatherPreset {
    /// No procedural cloud.
    Clear,
    /// Scattered heaped cloud.
    Fair,
    /// A broken deck with heaped banks.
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
            Self::Clear => (0.0, 1.0),
            Self::Fair => (0.50, 1.0),
            Self::Broken => (0.726, 0.42),
            Self::Overcast => (1.0, 0.0),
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
                    kind: 0.0,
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
    /// WorldLight with local density volumes for distant heaped clouds.
    WorldLightLocalVolumes,
    /// A finite, wind-driven convective line crossing the valley.
    Front,
    /// Ground condensate with the valley surface, visible sky and world light.
    Ground(GroundWeather),
}

impl CloudSelection {
    pub(crate) const NAMES: &str = "off, shade, sky, world-light, world-light-local-volumes, front, ground-clear, ground-half, ground, ground-fog, ground-fog-edge, ground-fog-outside, ground-mist-bank, ground-mist-far, dawn-mist, forest-ground, sea-fog, ground-low-deck or ground-bank-<metres>";

    pub(crate) fn named(name: &str) -> Option<Self> {
        Some(match name {
            "off" => Self::Off,
            "shade" => Self::Shade,
            "sky" => Self::Sky,
            "world-light" => Self::WorldLight,
            "front" => Self::Front,
            "world-light-local-volumes" => Self::WorldLightLocalVolumes,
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
        if self.local_volumes() {
            config.volume.size = 192;
            // Distant banks read coarse levels out to the horizon, finer in
            // height than across because the valley sees them edge-on.
            config.volume.coarse = COARSE_LEVELS
                .map(|(voxel, side)| thrum_clouds::CoarseLevel { voxel, side })
                .to_vec();
            config.volume.coarse_slots = COARSE_SLOTS;
            // Authored weather windows can bound the number of hashed placement
            // blocks, so apply the local-volume defaults only to the default sky.
            if authored.is_none() {
                config.weather.size = 128;
                config.weather.texels = WEATHER_TEXELS.to_vec();
                config.weather.maximum_age = 4.0;
            }
            config.sun.size = 96;
            // Keep lobe-scale nodes along grazing Sun rays even in the
            // far window. Wind drift updates every frame via mapping; row
            // refreshes track slow cloud evolution (1800 s period).
            for ((level, (texel, slices)), age) in config
                .sun
                .levels
                .iter_mut()
                .zip(SUN_WINDOWS)
                .zip([1.5, 3.0, 6.0])
            {
                level.texel = texel;
                level.slices = slices;
                level.maximum_age = age;
            }
        }
        if self == Self::Ground(GroundWeather::ForestMist) {
            // Give the connected plume shoulders room to taper under
            // the bank rather than joining them with a low sheet.
            config.volume.size = 192;
            config.weather.size = 64;
            config.weather.texels = vec![64.0, 128.0, 208.0, 280.0];
            config.sun.size = 96;
            // The ground mist also uses this seed. Preserve the frozen valley.
            config.seed = 39;
            config.model.period = 160.0;
            config.model.pitch = 2850.0;
            config.model.puff_fade = 460.0;
            config.model.puff_erosion = 0.62;
            config.model.erosion = 0.67;
            // Keep types[0] (kind = 0.0, selected by Overcast and Rain) as a real
            // stratiform overcast deck that closes the sky and attenuates direct
            // sunlight, while types[1..3] (kind = 0.66) preserve the broken fair
            // and dusk plumes for Clear / LowMist / Fog.
            config.types[0].base = 1150.0;
            config.types[0].depth = [480.0, 780.0];
            config.types[0].deck = 1.0;
            config.types[0].profile = [0.65, 0.19];
            for (ty, depth) in config.types[1..]
                .iter_mut()
                .zip([[620.0, 1020.0], [1600.0, 2900.0]])
            {
                ty.base = 1460.0;
                ty.depth = depth;
                ty.deck = 0.0;
                ty.profile = [0.65, 0.35];
                // Overlapping plumes contribute on the same sightline. Size
                // extinction for the entire broken bank, not one plume.
                ty.liquid_water *= 0.12;
            }
        }
        if self == Self::Ground(GroundWeather::LowDeck) {
            config.model.pitch = 250.0;
            config.model.puff_fade = 100.0;
            config.model.erosion = 0.64;
            let deck = Type {
                base: 125.0,
                depth: [108.0, 119.0],
                liquid_water: 0.000_22,
                droplet_radius: 5e-6,
                profile: [0.23, 0.22],
                ..config.types[0]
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
        matches!(
            self,
            Self::WorldLight | Self::WorldLightLocalVolumes | Self::Front | Self::Ground(_)
        )
    }

    pub(crate) fn local_volumes(self) -> bool {
        self == Self::WorldLightLocalVolumes
    }

    pub(crate) fn sky_profile(self, extent: [u32; 2]) -> Option<thrum_clouds::SkyProfile> {
        let forest = self == Self::Ground(GroundWeather::ForestMist);
        (self == Self::Sky || self.world_light()).then_some(thrum_clouds::SkyProfile {
            extent,
            // Match the local-volume march stride so fine cumulus erosion stays crisp.
            step: if forest || self.local_volumes() {
                42.0
            } else {
                15.0
            },
            light_samples: if self.local_volumes() { 0 } else { 3 },
            refresh_stride: if self.local_volumes() { 2 } else { 1 },
        })
    }
}

pub(crate) const HEAPED_FORM: thrum_cloud_model::HeapedForm = thrum_cloud_model::HeapedForm::Plumes;
const WEATHER_TEXELS: [f64; 4] = [160.0, 480.0, 1200.0, 3200.0];
// Sparse coarse levels from the fine levels' reach to the horizon. Each
// doubles the last level's voxel and reach; the voxel stays near the larger of
// a bank's baked profile cell and the sample's footprint.
const COARSE_LEVELS: [([f64; 2], u32); 5] = [
    ([100.0, 50.0], 60),
    ([200.0, 100.0], 60),
    ([400.0, 200.0], 60),
    ([800.0, 400.0], 60),
    ([1600.0, 800.0], 38),
];
const COARSE_SLOTS: u32 = 36_864;
const SUN_WINDOWS: [(f64, u32); 3] = [(100.0, 96), (300.0, 112), (1200.0, 112)];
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
        let selection = CloudSelection::WorldLightLocalVolumes;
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
    let shade = thrum_clouds::Shade::new(selection.profile(shapes))?;
    let follow_extent =
        selection.local_volumes() || selection == CloudSelection::Ground(GroundWeather::ForestMist);
    let shade = if follow_extent {
        shade.with_heaped_form(HEAPED_FORM)
    } else {
        shade
    };
    let shade = match sky {
        Some(profile) if follow_extent => shade.with_sky_following_extent(profile)?,
        Some(profile) => shade.with_sky(profile)?,
        None => shade,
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

/// Game-authored Weather and Shade configuration, with no visible cloud layer.
pub fn shade_config() -> ShadeConfig {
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
                liquid_water: 0.00035,
                droplet_radius: 0.00001,
                deck: 1.0,
                // Let the billow field shape the underside over a deeper
                // condensation ramp. Keep the upper layer optically thick.
                profile: [0.65, 0.19],
            },
            Type {
                // Broken banks keep enough depth for separate crowns and
                // shaded undersides while the neighbouring gaps stay open.
                base: 1600.0,
                depth: [1550.0, 2900.0],
                liquid_water: 0.000_335,
                droplet_radius: 0.000_011,
                deck: 0.5,
                profile: [0.45, 0.33],
            },
            Type {
                base: 1600.0,
                depth: [1450.0, 3800.0],
                liquid_water: 0.00032,
                droplet_radius: 0.000_012,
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
            // At a grazing angle, one height interval spans a long reach
            // along the Sun path. Finer nodes resolve the lighting relief
            // without increasing the height-independent ground texture size.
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
            ground_size: GROUND_SIZE,
            lowest_elevation: 2.0_f64.to_radians(),
            border_fraction: 0.1,
        },
    }
}

/// Initial fair weather. Travel and weather time start at the world's tick zero.
/// # Panics
/// Only if the game's static defaults violate the model's invariants.
pub fn initial_state() -> State {
    State::new(WeatherPreset::Fair.parameters(), 5.0, 0)
        .expect("the game's weather defaults are finite and in range")
}
