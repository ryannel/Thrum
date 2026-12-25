//! What a 3D game draws of its weather and its water, beside its solids.
//!
//! Drawing takes the `outdoors` feature. A game's engine has it, but for the page of a game with 2D
//! scenes alone. A program that compiles the engine with itself, such as one of this repository's
//! examples, turns it on, or is refused with the line to write when a 3D scene has weather or water.

use thrum_app::GameError;
use thrum_render::{
    contribution::{SceneContribution, SceneContributions},
    runtime::{FrameHost, FrameWorld, SceneSource},
};

#[cfg(feature = "outdoors")]
mod clouds;
#[cfg(feature = "outdoors")]
mod water;
#[cfg(feature = "outdoors")]
pub(super) use drawn::{Outdoors, Parts, prepare};

#[cfg(not(feature = "outdoors"))]
pub(super) use missing::{Outdoors, Parts, prepare};

/// Attach what is drawn beside the rows of a scene: the game's model files, the hills it stands on, its
/// water, the clouds over that, and what is drawn `late`: a sea of cloud below it all, then what
/// `Draw3d` drew, which hangs before all of them, and over the whole picture what the tools show.
pub(super) fn attach<W: FrameWorld, V: SceneSource<W::Page>>(
    host: &mut FrameHost<W, V>,
    models: Option<thrum_asset_gpu::CookedAssets>,
    hills: Option<thrum_land_gpu::Ground>,
    parts: Option<Parts>,
    late: [Option<Box<dyn SceneContribution>>; 3],
) -> Result<(), GameError> {
    let beside = models.map(member).into_iter().chain(hills.map(member));
    let mut members: Vec<_> = beside.collect();
    #[cfg(feature = "outdoors")]
    if let Some(Parts { water, sky }) = parts {
        let mut list = SceneContributions::new(members);
        list.push_place(water);
        for part in sky
            .map(member)
            .into_iter()
            .chain(late.into_iter().flatten())
        {
            list.push(part);
        }
        return Ok(host.set_scene_contribution(Box::new(list))?);
    }
    #[cfg(not(feature = "outdoors"))]
    if let Some(none) = parts {
        match none {}
    }
    members.extend(late.into_iter().flatten());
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

#[cfg(feature = "outdoors")]
mod drawn {
    use thrum_app::GameError;
    use thrum_render::{contribution::ScenePlace, runtime::FrameError, synthetic::SyntheticScene};

    use super::{clouds::Clouds, water::Lakes};
    use crate::TestGame;

    /// What brings each picture's weather and water to the parts that draw them.
    pub(in super::super) struct Outdoors {
        clouds: Option<Clouds>,
        lakes: Lakes,
    }

    /// The parts that draw, for the scene to hold.
    pub(in super::super) struct Parts {
        pub(super) water: ScenePlace,
        pub(super) sky: Option<thrum_clouds::Shade>,
    }

    /// Make the clouds and the water of a game's 3D scenes.
    pub(in super::super) fn prepare(
        game: &TestGame,
        scene: &mut SyntheticScene,
    ) -> Result<Option<(Outdoors, Parts)>, GameError> {
        let (clouds, sky) = super::clouds::prepare(game, scene)?.unzip();
        let (lakes, water) = super::water::prepare(game, scene)?;
        Ok(Some((Outdoors { clouds, lakes }, Parts { water, sky })))
    }

    impl Outdoors {
        /// Bring the sky and the water to the tick that a picture shows.
        pub(in super::super) fn show(&self, game: &TestGame, tick: u64) -> Result<(), FrameError> {
            if let Some(clouds) = &self.clouds {
                clouds.show(game, tick)?;
            }
            self.lakes.show(game);
            Ok(())
        }

        /// Whether the parts that stand can draw this game's weather too.
        #[cfg(all(feature = "dev", target_os = "macos"))]
        pub(in super::super) fn draws(&self, game: &TestGame) -> bool {
            self.clouds.is_some() == game.has_weather()
        }

        pub(in super::super) fn take_notice(&self) -> Option<String> {
            let clouds = self.clouds.as_ref().and_then(Clouds::take_notice);
            clouds.or_else(|| self.lakes.take_notice())
        }
    }
}

#[cfg(not(feature = "outdoors"))]
mod missing {
    use thrum_app::GameError;
    use thrum_render::{runtime::FrameError, synthetic::SyntheticScene};

    use crate::TestGame;

    pub(in super::super) enum Outdoors {}
    pub(in super::super) enum Parts {}

    pub(in super::super) fn prepare(
        game: &TestGame,
        _: &mut SyntheticScene,
    ) -> Result<Option<(Outdoors, Parts)>, GameError> {
        let (named, has) = if game.has_weather() {
            ("scene.weather", "a 3D scene has weather")
        } else if game.authority.state.level3d.flooded().is_some() {
            ("level.pour", "a level has water")
        } else {
            return Ok(None);
        };
        let refused = crate::Error::refused(
            "T0623",
            named,
            format!("{has}, and this program's engine has no part that draws it"),
            "Depend on the one crate thrum, or turn on the outdoors feature of thrum-engine.",
        );
        Err(GameError::Rejected(refused.to_string()))
    }

    impl Outdoors {
        pub(in super::super) fn show(&self, _: &TestGame, _: u64) -> Result<(), FrameError> {
            match *self {}
        }

        #[cfg(all(feature = "dev", target_os = "macos"))]
        pub(in super::super) fn draws(&self, _: &TestGame) -> bool {
            match *self {}
        }

        pub(in super::super) fn take_notice(&self) -> Option<String> {
            match *self {}
        }
    }
}

#[cfg(all(test, not(feature = "outdoors")))]
mod tests {
    use thrum_render::synthetic::SyntheticScene;

    use crate::{Game, Layer, LevelMut3d, Scene, Terrain, Water, Weather};

    #[test]
    fn a_game_with_weather_says_which_feature_draws_it() {
        let mut empty = SyntheticScene::grid(1).expect("a scene");
        let plain = Game::new("Plain").scene(|_: &mut Scene| {}).test();
        assert!(super::prepare(&plain.expect("a game"), &mut empty).is_ok());
        let sky = |scene: &mut Scene| scene.weather(Weather::fair());
        let pond = |scene: &mut Scene| {
            scene.on_enter(|mut level: LevelMut3d<'_>| {
                level.load(&Terrain::flat(64), Layer::new("ground"));
                level.pour(Water::lake((0, 0)).dug(12, 2));
            });
        };
        for (game, named) in [
            (Game::new("Sky").scene(sky), "scene.weather"),
            (Game::new("Pond").scene(pond), "level.pour"),
        ] {
            let game = game.test().expect("a game");
            let refused = super::prepare(&game, &mut empty).err().expect("a refusal");
            let words = refused.to_string();
            for part in ["T0623", named, "outdoors feature"] {
                assert!(words.contains(part), "{words}");
            }
        }
    }
}
