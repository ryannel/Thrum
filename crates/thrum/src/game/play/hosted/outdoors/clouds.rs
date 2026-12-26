//! The clouds that a 3D game's weather draws.
//!
//! The game's world holds the weather; this only shows it. Each picture gets the cloud state of
//! its own tick, worked out from the world's record of how far the air has gone, so a rewind, a
//! loaded save and a player who joins late all see the clouds that everybody else saw.

use std::{cell::Cell, sync::Arc};

use thrum_app::GameError;
use thrum_cloud_model::{Parameters, State};
use thrum_clouds::{LightRecord, NoLightCache, OpenSky, Shade, WeatherInput, WeatherPublisher};
use thrum_render::{runtime::FrameError, synthetic::SyntheticScene};

use crate::{TestGame, Weather};

/// A turning sky moves in steps of 1/512, which nobody sees. Each step makes every row of the
/// clouds' maps again, which a change on every picture would too.
fn step(share: f64) -> f64 {
    (share * 512.0).round() / 512.0
}

/// The part of a thunderhead's shade on a deck that the camera does not open for, in stops.
const KEPT_DARK: f64 = 0.4;

/// How many stops darker than the light at this eye a picture is, for the shade of a thunderhead.
///
/// The camera reads the light where it stands. It would open for the shade until the deck further off,
/// which has more light, was white.
pub(in super::super) fn darker(game: &TestGame, eye: [f32; 3]) -> f32 {
    let state = &game.authority.state;
    let Some(weather) = state.resources.get::<Weather>() else {
        return 0.0;
    };
    let shown = weather.shown(state.rules_wait());
    let Some(tower) = shown.tower else {
        return 0.0;
    };
    let [x, y, z] = eye.map(f64::from);
    let [east, south] = [0, 1].map(|axis| tower.centre[axis] + shown.travel[axis]);
    let left = tower
        .shade(y - OpenSky::LOWEST_BASE)
        .leaves((east - x).hypot(south - z));
    // Separate heaps are no deck to shade, and below this coverage there is none.
    let deck = (OpenSky::BANKS - shown.kind) / (OpenSky::BANKS - OpenSky::OVERCAST);
    let closed = (shown.coverage - 0.55) / 0.35;
    let stops = -left.log2() * deck.clamp(0.0, 1.0) * closed.clamp(0.0, 1.0);
    #[expect(clippy::cast_possible_truncation, reason = "a stop or two")]
    let kept = (KEPT_DARK * stops) as f32;
    kept
}

/// Where the host posts the weather that a picture shows.
pub(super) struct Clouds {
    weather: WeatherPublisher,
    /// The sky's own record, until a frame has filled it and it has been read.
    unread: Cell<Option<WeatherInput>>,
}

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
    let shade = OpenSky::default().shade().map_err(refuse)?;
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
