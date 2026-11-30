use thrum_asset_gpu::{CookedAssets, CookedConfig, CookedSource};
use thrum_render::sprite::{CookedSpriteSheet, SpriteRow, SpriteScene};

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
        let sheet = self.sheets.get(frame.sheet)?;
        let mut row = SpriteRow::new(sheet.frame(&frame.name), position);
        row.sheet = sheet.slot();
        Some(row)
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the elapsed clip loop selects a bounded nonnegative frame"
    )]
    pub(super) fn sprite(
        &self,
        sprite: crate::Sprite,
        dressing: Option<&crate::frame::look::Dressing>,
        time: f32,
        game_time: f32,
        position: [f64; 2],
    ) -> Option<SpriteRow> {
        if dressing.is_some_and(|dressing| dressing.hidden) {
            return None;
        }
        let selected = if let Some(playing) = dressing.and_then(|value| value.playing) {
            Some((playing.clip, (time - playing.since).max(0.0)))
        } else {
            sprite.clip.map(|clip| (clip, game_time))
        };
        let frame = selected
            .and_then(|(asset, elapsed)| {
                let clip = self.catalog.clips.get(&asset.id)?;
                let index = (elapsed * clip.fps).floor() as usize % clip.frames.len();
                clip.frames.get(index)
            })
            .or_else(|| self.catalog.frames.get(&sprite.asset.id))?;
        let mut row = self.frame(frame, position)?;
        row.layer = sprite.layer;
        row.tint = dressing
            .and_then(|value| value.tint)
            .unwrap_or(sprite.tint)
            .0
            .map(crate::Num::float);
        if dressing.is_some_and(|value| value.flip) {
            row.scale[0] = -row.scale[0];
        }
        Some(row)
    }
}
