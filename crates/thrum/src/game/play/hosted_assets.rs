use thrum_asset_gpu::{CookedAssets, CookedConfig, CookedSource};
use thrum_render::sprite::{
    CookedSpriteSheet, SpriteFrameSelection, SpritePose, SpriteRow, SpriteScene,
};

use super::super::assets::{Assets, Frame};

pub(super) struct AssetReader {
    pub(super) catalog: Assets,
    sheets: Vec<CookedSpriteSheet>,
}

impl AssetReader {
    pub(super) fn prepare(
        catalog: Assets,
        source: Option<CookedSource>,
        scene: &mut SpriteScene,
    ) -> Result<(Self, Option<CookedAssets>), thrum_app::GameError> {
        let mut sheets = Vec::new();
        let assets = if let Some(source) = source {
            let mut config = CookedConfig::new(source, Vec::new());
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
        Ok((Self { catalog, sheets }, assets))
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
            frame: sheet.frame(&frame.name),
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
        Some(row)
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the elapsed clip loop selects a bounded nonnegative frame"
    )]
    pub(super) fn clip_frame(
        &self,
        asset: crate::ClipAsset,
        elapsed: f32,
    ) -> Option<SpriteFrameSelection> {
        let clip = self.catalog.clips.get(&asset.id)?;
        if clip.frames.is_empty() {
            return None;
        }
        let index = (elapsed * clip.fps).floor() as usize % clip.frames.len();
        self.selection(&clip.frames[index])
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
