use thrum_asset_gpu::{CookedAssets, CookedConfig, CookedSource};
use thrum_render::{
    solid::Solid,
    sprite::{CookedSpriteSheet, SpriteFrameSelection, SpritePose, SpriteRow, SpriteScene},
};

use super::super::assets::{Assets, Frame};
use super::hosted::{loading::Loading, props::Props, scene_state::SceneState};
use crate::TestGame;

pub(super) struct AssetReader {
    pub(super) catalog: Assets,
    /// What the pictures wait for, in a game with a cooked store.
    pub(super) loading: Option<SceneState<Loading>>,
    /// The catalog's models in a 3D game.
    pub(super) props: Option<Solid<Props>>,
    sheets: Vec<CookedSpriteSheet>,
    /// What lends the sheets, in a game with a cooked store.
    #[cfg(feature = "ui")]
    pub(super) lease: Option<std::sync::Arc<dyn thrum_render::sprite::SpriteSheetSource>>,
    pub(super) shader_names: Vec<String>,
    #[cfg(all(feature = "dev", any(target_os = "macos", target_arch = "wasm32")))]
    pub(super) pending_shader: Option<Box<super::hosted::shaders::Promotion>>,
}

impl AssetReader {
    pub(super) fn prepare(
        catalog: Assets,
        source: Option<CookedSource>,
        scene: &mut SpriteScene,
        (game, opening): (&TestGame, bool),
    ) -> Result<(Self, Option<CookedAssets>), thrum_app::GameError> {
        let mut sheets = Vec::new();
        let models = if game.is_3d() {
            &catalog.models[..]
        } else {
            &[]
        };
        let props = source
            .as_ref()
            .and_then(|_| Props::new(models))
            .map(Solid::new);
        let assets = if let Some(source) = source {
            let mut config = CookedConfig::new(source, Vec::new());
            config.instances = props.as_deref().map(Props::list);
            for name in &catalog.sheets {
                config.lease_sheet(name);
                sheets.push(
                    scene
                        .add_cooked_sheet(name)
                        .map_err(|error| thrum_app::GameError::Rejected(error.to_string()))?,
                );
            }
            let assets = CookedAssets::new(config)
                .map_err(|error| thrum_app::GameError::Rejected(error.to_string()))?;
            scene.set_sheet_source(assets.lease());
            Some(assets)
        } else {
            None
        };
        let waited = assets.as_ref().filter(|_| catalog.has_pictures());
        let loading = waited.map(|assets| {
            let loading = Loading::new(
                game,
                models,
                props.as_deref().map(Props::list),
                assets.stats(),
                opening,
            );
            SceneState::new(loading)
        });
        let shader_names = catalog.shaders.keys().cloned().collect::<Vec<_>>();
        if !shader_names.is_empty() {
            let shaders = catalog
                .shaders
                .iter()
                .map(|(name, text)| {
                    thrum_render::sprite::SpriteShader::new(&format!("assets/{name}.wgsl"), text)
                        .map_err(|error| thrum_app::GameError::Rejected(error.to_string()))
                })
                .collect::<Result<Vec<_>, _>>()?;
            scene.set_shaders(shaders);
        }
        #[cfg(feature = "ui")]
        #[cfg_attr(
            target_arch = "wasm32",
            expect(
                clippy::arc_with_non_send_sync,
                reason = "the renderer shares its sheets the same way on every device, and a page has one thread"
            )
        )]
        let lease = assets.as_ref().map(
            |assets| -> std::sync::Arc<dyn thrum_render::sprite::SpriteSheetSource> {
                std::sync::Arc::new(assets.lease())
            },
        );
        Ok((
            Self {
                catalog,
                loading,
                props,
                sheets,
                #[cfg(feature = "ui")]
                lease,
                shader_names,
                #[cfg(all(feature = "dev", any(target_os = "macos", target_arch = "wasm32")))]
                pending_shader: None,
            },
            assets,
        ))
    }

    pub(super) fn frame(&self, frame: &Frame, position: [f64; 2]) -> Option<SpriteRow> {
        let selection = self.selection(frame)?;
        let mut row = SpriteRow::new(selection.frame, position);
        row.sheet = selection.sheet;
        Some(row)
    }

    fn selection(&self, frame: &Frame) -> Option<SpriteFrameSelection> {
        let sheet = self.sheets.get(frame.sheet)?;
        Some(SpriteFrameSelection {
            sheet: sheet.slot(),
            frame: sheet.frame(&frame.cooked_name),
        })
    }

    pub(super) fn sprite(
        &self,
        sprite: crate::Sprite,
        at: crate::Transform2d,
    ) -> Option<SpriteRow> {
        let frame = self.catalog.frames.get(&sprite.asset.id)?;
        let pose = sprite_pose(at);
        let mut row = self.frame(frame, pose.position)?;
        row.rotation = pose.rotation;
        row.scale = pose.scale;
        row.layer = sprite.layer;
        row.tint = sprite.tint.0.map(crate::Num::float);
        row.unlit = if sprite.unlit { 1.0 } else { 0.0 };
        row.additive = sprite.glow.float();
        Some(row)
    }

    pub(super) fn clip_frame(
        &self,
        asset: crate::ClipAsset,
        elapsed: f32,
    ) -> Option<SpriteFrameSelection> {
        self.selection(self.catalog.clips.get(&asset.id)?.frame(elapsed)?)
    }
}

pub(super) fn sprite_pose(at: crate::Transform2d) -> SpritePose {
    let direction = at.turn.direction();
    SpritePose {
        position: [at.position.x.float(), at.position.y.float()].map(f64::from),
        rotation: direction.y.float().atan2(direction.x.float()),
        scale: [at.scale.float(); 2],
    }
}
