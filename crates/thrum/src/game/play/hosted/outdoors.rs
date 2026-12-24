//! What a 3D game draws of its weather, beside its solids.
//!
//! Drawing takes the `outdoors` feature, because every 2D game would otherwise compile the cloud
//! crates. Without it a 3D game whose scene has weather is refused with the line to write.

use thrum_app::GameError;
use thrum_render::{
    contribution::{SceneContribution, SceneContributions},
    runtime::{FrameHost, FrameWorld, SceneSource},
};

#[cfg(feature = "outdoors")]
mod clouds;
#[cfg(feature = "outdoors")]
pub(super) use clouds::{Clouds, prepare};
#[cfg(feature = "outdoors")]
pub(super) use thrum_clouds::Shade as Sky;

#[cfg(not(feature = "outdoors"))]
pub(super) use missing::{Clouds, Sky, prepare};

/// Attach what is drawn beside the rows of a scene: the game's model files, its clouds, and last what
/// `Draw3d` drew, which hangs before both.
pub(super) fn attach<W: FrameWorld, V: SceneSource<W::Page>>(
    host: &mut FrameHost<W, V>,
    models: Option<thrum_asset_gpu::CookedAssets>,
    sky: Option<Sky>,
    drawn: Option<Box<dyn SceneContribution>>,
) -> Result<(), GameError> {
    let models = models.map(member);
    #[cfg(feature = "outdoors")]
    let sky = sky.map(member);
    #[cfg(not(feature = "outdoors"))]
    let sky = sky.map(|none| match none {});
    let mut members: Vec<_> = models.into_iter().chain(sky).chain(drawn).collect();
    match members.len() {
        0 => {}
        1 => host.set_scene_contribution(members.remove(0))?,
        _ => host.set_scene_contribution(Box::new(SceneContributions::new(members)))?,
    }
    Ok(())
}

fn member(part: impl SceneContribution + 'static) -> Box<dyn SceneContribution> {
    Box::new(part)
}

#[cfg(not(feature = "outdoors"))]
mod missing {
    use thrum_app::GameError;
    use thrum_render::{runtime::FrameError, synthetic::SyntheticScene};

    use crate::TestGame;

    pub(in super::super) enum Clouds {}
    pub(in super::super) enum Sky {}

    pub(in super::super) fn prepare(
        game: &TestGame,
        _: &mut SyntheticScene,
    ) -> Result<Option<(Clouds, Sky)>, GameError> {
        if !game.has_weather() {
            return Ok(None);
        }
        let refused = crate::Error::refused(
            "T0623",
            "scene.weather",
            "a 3D scene has weather, and this game is built without the part of the SDK that draws it",
            "Add \"thrum/outdoors\" to the play line of [features] in Cargo.toml.",
        );
        Err(GameError::Rejected(refused.to_string()))
    }

    impl Clouds {
        pub(in super::super) fn show(&self, _: &TestGame, _: u64) -> Result<(), FrameError> {
            match *self {}
        }
    }
}

#[cfg(all(test, not(feature = "outdoors")))]
mod tests {
    use thrum_render::synthetic::SyntheticScene;

    use crate::{Game, Scene, Weather};

    #[test]
    fn a_game_with_weather_says_which_feature_draws_it() {
        let mut empty = SyntheticScene::grid(1).expect("a scene");
        let plain = Game::new("Plain").scene(|_: &mut Scene| {}).test();
        assert!(super::prepare(&plain.expect("a game"), &mut empty).is_ok());
        let sky = |scene: &mut Scene| scene.weather(Weather::fair());
        let game = Game::new("Sky").scene(sky).test().expect("a game");
        let refused = super::prepare(&game, &mut empty).err().expect("a refusal");
        let words = refused.to_string();
        assert!(
            words.contains("T0623") && words.contains("thrum/outdoors"),
            "{words}"
        );
    }
}
