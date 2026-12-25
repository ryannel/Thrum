//! The clouds that a 3D game's weather draws.
//!
//! The game's world holds the weather; this only shows it. Each picture gets the cloud state of
//! its own tick, worked out from the world's record of how far the air has gone, so a rewind, a
//! loaded save and a player who joins late all see the clouds that everybody else saw.

use std::{cell::Cell, sync::Arc};

use thrum_app::GameError;
use thrum_cloud_model::{HeapedForm, Parameters, Profile, State, Type};
use thrum_clouds::{
    CoarseLevel, LightRecord, NoLightCache, Shade, ShadeConfig, SkyProfile, SunLevel, SunProfile,
    WeatherInput, WeatherProfile, WeatherPublisher, WeatherVolumeProfile,
};
use thrum_render::{runtime::FrameError, synthetic::SyntheticScene};

use crate::{TestGame, Weather};

/// The light cache refreshes this many of its columns and bricks a frame, and all of them within
/// this many seconds. The clouds' own light changes over minutes, and a view that sees them turn
/// asks for its own part sooner.
const LIGHT_FILL: u32 = 64;
const LIGHT_SECONDS: u32 = 16;

/// A ray's step has doubled after this many samples. The few rays that pass many distant clouds
/// set the time of all of them.
const STEPS_TO_DOUBLE: u32 = 12;

/// The percentage of the usual sunlight that lit clouds return, so that a heap with the Sun behind
/// the viewer is white beside sunlit ground.
const SUNLIGHT: u32 = 250;

/// A turning sky moves in steps of 1/512, which nobody sees. Each step makes every row of the
/// clouds' maps again, which a change on every picture would too.
fn step(share: f64) -> f64 {
    (share * 512.0).round() / 512.0
}

/// The kinds of cloud from a storm's deck to separate heaps, as `Weather`'s kind selects them.
fn kinds() -> Vec<Type> {
    let kind = |base, depth, liquid_water, droplet_radius, deck, profile| Type {
        base,
        depth,
        liquid_water,
        droplet_radius,
        deck,
        profile,
    };
    vec![
        kind(
            750.0,
            [2500.0, 3000.0],
            0.001_2,
            0.000_012,
            1.0,
            [0.65, 0.19],
        ),
        kind(
            950.0,
            [465.0, 680.0],
            0.000_35,
            0.000_010,
            1.0,
            [0.65, 0.19],
        ),
        kind(
            1150.0,
            [600.0, 5300.0],
            0.000_335,
            0.000_011,
            0.0,
            [0.45, 0.33],
        ),
        kind(
            1200.0,
            [600.0, 5300.0],
            0.000_32,
            0.000_012,
            0.0,
            [0.25, 0.47],
        ),
    ]
}

/// The proving game's cloud settings, with a deck low enough to be a storm's.
fn config() -> ShadeConfig {
    ShadeConfig {
        seed: 39,
        model: Profile {
            pitch: 3200.0,
            puff_fade: 300.0,
            puff_erosion: 0.78,
            period: 1800.0,
            detail_mean: 0.5,
            erosion: 0.61,
        },
        types: kinds(),
        weather: WeatherProfile {
            size: 128,
            texels: vec![160.0, 480.0, 1200.0, 3200.0],
            maximum_age: 4.0,
        },
        volume: WeatherVolumeProfile {
            size: 192,
            coarse: [
                ([100.0, 50.0], 60),
                ([200.0, 100.0], 60),
                ([400.0, 200.0], 60),
                ([800.0, 400.0], 60),
                ([1600.0, 800.0], 38),
            ]
            .map(|(voxel, side)| CoarseLevel { voxel, side })
            .to_vec(),
            coarse_slots: 36_864,
            ..WeatherVolumeProfile::default()
        },
        sun: SunProfile {
            size: 96,
            levels: [(100.0, 96, 1.5), (300.0, 112, 3.0), (1200.0, 112, 6.0)].map(
                |(texel, slices, maximum_age)| SunLevel {
                    texel,
                    slices,
                    maximum_age,
                },
            ),
            ground_size: 1024,
            lowest_elevation: 2.0_f64.to_radians(),
            border_fraction: 0.1,
        },
    }
}

/// Where the host posts the weather that a picture shows.
pub(super) struct Clouds {
    weather: WeatherPublisher,
    /// The sky's own record, until a frame has filled it and it has been read.
    unread: Cell<Option<WeatherInput>>,
}

/// The optical depth of the thickest cirrus: enough for its fibres to show white, and the blue through them.
const HIGH_ICE: f64 = 0.45;

/// Make the clouds of a game whose scenes have weather, and let its 3D scene be shaded by them.
/// A scene of the same game that has none posts nothing, and its sky stays clear.
pub(super) fn prepare(
    game: &TestGame,
    scene: &mut SyntheticScene,
) -> Result<Option<(Clouds, Shade)>, GameError> {
    if !game.has_weather() {
        return Ok(None);
    }
    let refuse = |error: thrum_clouds::Error| FrameError::Scene(error.to_string());
    let shade = Shade::new(config())
        .and_then(|shade| {
            shade
                .with_heaped_form(HeapedForm::Plumes)
                .with_sky_following_extent(SkyProfile {
                    // The layer takes the size of the picture it is prepared for.
                    extent: [2, 2],
                    step: 42.0,
                    light_samples: 0,
                    refresh_stride: 2,
                })
        })
        .and_then(|shade| shade.with_local_light_refresh(LIGHT_FILL, LIGHT_SECONDS))
        .and_then(|shade| shade.with_lengthening_steps(STEPS_TO_DOUBLE))
        .and_then(|shade| shade.with_sunlight(SUNLIGHT))
        .and_then(Shade::with_governed_refresh)
        .map(|shade| shade.with_shared_light().with_high_ice(HIGH_ICE))
        .map_err(refuse)?;
    scene.sky_overlay = true;
    scene.sun_optical_depth = Some(shade.provider().map_err(FrameError::Render)?);
    let clouds = Clouds {
        weather: shade.input().publisher(),
        unread: Cell::new(Some(shade.input())),
    };
    Ok(Some((clouds, shade)))
}

impl Clouds {
    /// Post the weather of the tick that a picture shows, if its scene has any.
    pub(super) fn show(&self, game: &TestGame, tick: u64) -> Result<(), FrameError> {
        let state = &game.authority.state;
        let Some(weather) = state.resources.get::<Weather>() else {
            return Ok(());
        };
        let shown = weather.shown(state.rules_wait());
        let state = State::at(
            tick,
            Parameters {
                coverage: step(shown.coverage),
                kind: step(shown.kind),
                wind: shown.wind,
                time_scale: 1.0,
                tower: shown.tower,
            },
            shown.travel,
            shown.before,
            shown.age,
        )
        .map_err(|error| FrameError::Scene(format!("the weather cannot be drawn: {error:?}")))?;
        drop(self.weather.publish(Arc::new(state)));
        Ok(())
    }

    /// What the maker of the game should know of this device's sky, told once.
    pub(super) fn take_notice(&self) -> Option<String> {
        let input = self.unread.take()?;
        let Some(light) = input.light_record() else {
            self.unread.set(Some(input));
            return None;
        };
        slow_light(&light)
    }
}

/// What to say of a sky that cannot keep the light of its clouds.
fn slow_light(light: &LightRecord) -> Option<String> {
    let mib = |bytes: u64| bytes.div_ceil(1 << 20);
    let NoLightCache::TooLarge { bytes } = light.without? else {
        return None;
    };
    Some(format!(
        "clouds: this device cannot keep the light inside the clouds, which takes a storage binding of {} MiB where it offers {}. The sky looks the same and is lit anew at every sample, which takes the graphics processor much longer.",
        mib(bytes),
        mib(light.binding_limit),
    ))
}

#[cfg(test)]
mod tests;
