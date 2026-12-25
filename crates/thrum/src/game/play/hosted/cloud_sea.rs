//! The sea of cloud that a 3D scene hangs over, as [`Sky::over_clouds`](crate::Sky::over_clouds) asks.
//!
//! [`gpu`] draws it over the finished scene, before what `Draw3d` drew. A game none of whose scenes
//! starts over clouds holds no part of it.
use std::sync::{Arc, Mutex, PoisonError};

use bytemuck::{Pod, Zeroable};
use thrum_render::contribution::SceneContribution;

use crate::{Below, Sky, TestGame};

mod billows;
mod gpu;
#[cfg(test)]
mod tests;

/// How far below its highest billows the deepest hollow of the cloud is, in metres.
const DEEP: f32 = 40.0;
/// The wind that takes it along, in metres a second.
const WIND: [f32; 2] = [1.1, 0.4];

/// One picture's cloud. `cloud_sea/sea.wgsl` declares the same.
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
#[repr(C)]
struct Sea {
    top: f32,
    deep: f32,
    drift: [f32; 2],
}

/// What a picture shows of it, shared with the part that draws.
type Shared = Arc<Mutex<Option<Sea>>>;

/// Brings each picture's cloud to the part that draws it.
pub(super) struct CloudSea {
    shared: Shared,
    /// Whether the part that draws was made.
    drawn: bool,
    told: std::cell::Cell<bool>,
    notice: std::cell::Cell<bool>,
}

/// Whether a scene of the game starts over a sea of cloud.
fn used(game: &TestGame) -> bool {
    let mut skies = game.views.iter().map(|view| view.sky.below);
    game.is_3d() && skies.any(|below| matches!(below, Below::Clouds(_)))
}

impl CloudSea {
    #[cfg_attr(
        target_arch = "wasm32",
        expect(
            clippy::arc_with_non_send_sync,
            reason = "the browser host is single-threaded"
        )
    )]
    pub(super) fn of(game: &TestGame) -> Self {
        Self {
            shared: Arc::default(),
            drawn: used(game),
            told: std::cell::Cell::new(false),
            notice: std::cell::Cell::new(false),
        }
    }

    /// What draws it, for a game with some.
    pub(super) fn drawer(&self) -> Option<Box<dyn SceneContribution>> {
        if !self.drawn {
            return None;
        }
        Some(Box::new(gpu::Drawer::new(Arc::clone(&self.shared))))
    }

    /// Whether the part that was made draws another build of the game too.
    #[cfg(all(feature = "dev", target_os = "macos"))]
    pub(super) fn draws(&self, game: &TestGame) -> bool {
        self.drawn || !used(game)
    }

    /// Take this picture's sky.
    pub(super) fn show(&self, sky: &Sky, game: &TestGame) {
        #[expect(clippy::cast_precision_loss, reason = "a game of a million years")]
        let ticks = game.runtime.tick() as f64;
        let seconds = ticks / f64::from(game.authority.program.rate());
        let sea = match sky.below {
            Below::Clouds(top) if top.is_finite() => Some(Sea {
                top,
                deep: DEEP,
                drift: WIND.map(|wind| drifted(wind, seconds)),
            }),
            _ => None,
        };
        if sea.is_some() && !self.drawn && !self.told.get() {
            self.told.set(true);
            self.notice.set(true);
        }
        *self.shared.lock().unwrap_or_else(PoisonError::into_inner) = sea;
    }

    /// What the player should be told of a cloud that is not drawn.
    pub(super) fn take_notice(&self) -> Option<String> {
        self.notice.take().then(|| {
            String::from(
                "A frame function set Sky::below to Below::Clouds, and no scene of this game starts \
                 over clouds, so nothing draws them. Give one of its scenes a sky with over_clouds.",
            )
        })
    }
}

/// How far the wind has gone.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a distance that starts again long before a float is too coarse"
)]
fn drifted(wind: f32, seconds: f64) -> f32 {
    // The cloud jumps once in ten days.
    const ROUND: f64 = 1_000_000.0;
    (f64::from(wind) * seconds).rem_euclid(ROUND) as f32
}
