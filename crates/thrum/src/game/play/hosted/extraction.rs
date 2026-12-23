use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use thrum_core::sim::SnapshotId;

use super::{
    AssetReader, Entity, PublicationPage, Shape2d, SourceTick, Sprite, SpritePose, SpriteRow,
    SpriteSink, Stored, TestGame, Transform2d, shape_row, sprite_pose,
};
use crate::{
    ClipAsset, Vec2,
    entity::family::Tree,
    frame::look::Looks,
    game::stage::Stage,
    level::{DrawnLayer, LevelPiece, Recipe},
};

pub(super) struct Retained {
    endpoint: Option<(SnapshotId, u64)>,
    tree: Arc<Tree>,
    cuts: Vec<Entity>,
    changed: Vec<u32>,
    sprites: Vec<Option<PictureSprite>>,
    clips: BTreeSet<u32>,
    /// Slots of attached entities whose parent turned or grew in the tick, so that they swing
    /// between its ends. The renderer blends a row in a straight line, so each picture places them.
    swinging: BTreeSet<u32>,
    sprite_slot_start: u32,
    tiles: TileRows,
    #[cfg(all(test, target_os = "macos"))]
    pub(super) work: [usize; 3],
    #[cfg(all(test, target_os = "macos"))]
    pub(super) patch: bool,
}

#[derive(Clone, Copy)]
pub(super) struct PictureSprite {
    pub(super) slot: u32,
    pub(super) generation: u64,
    pub(super) entity: Entity,
    pub(super) clip: Option<ClipAsset>,
    /// The world's colour, which a picture's alpha multiplies when it sets no tint.
    pub(super) tint: crate::Color,
}

impl Retained {
    pub(super) fn new(shapes: u32, sprites: u32, tiles: u32) -> Self {
        Self {
            endpoint: None,
            tree: Arc::default(),
            cuts: Vec::new(),
            changed: Vec::new(),
            sprites: vec![None; sprites as usize],
            clips: BTreeSet::new(),
            swinging: BTreeSet::new(),
            sprite_slot_start: shapes,
            tiles: TileRows::new(shapes + sprites, tiles),
            #[cfg(all(test, target_os = "macos"))]
            work: [0; 3],
            #[cfg(all(test, target_os = "macos"))]
            patch: false,
        }
    }

    /// The same prepared rows with nothing in them, for another game to fill.
    #[cfg(all(feature = "dev", any(target_os = "macos", target_arch = "wasm32")))]
    pub(super) fn emptied(&self) -> Self {
        let sprites = u32::try_from(self.sprites.len()).unwrap_or(u32::MAX);
        Self::new(self.sprite_slot_start, sprites, self.tiles.capacity)
    }

    pub(super) fn extract(
        &mut self,
        sink: &mut SpriteSink<'_>,
        page: &PublicationPage,
        game: &TestGame,
        assets: &AssetReader,
    ) {
        let patch = self.endpoint.is_some_and(|(id, timeline)| {
            Some((id, timeline)) == page.source_endpoint()
                && sink.retain_unchanged(SourceTick {
                    epoch: id.epoch.0,
                    tick: id.tick,
                    timeline,
                })
        });
        let state = &game.authority.state;
        let mut changed = std::mem::take(&mut self.changed);
        changed.clear();
        if patch {
            let dirt = page.dirty();
            for slots in [
                dirt.structural(),
                dirt.component::<Stored<Transform2d>>(),
                dirt.temporal::<Stored<Transform2d>>(),
                dirt.component::<Stored<Shape2d>>(),
                dirt.component::<Stored<Sprite>>(),
            ] {
                changed.extend_from_slice(slots);
            }
            if !Arc::ptr_eq(&self.tree, &state.tree) {
                changed.extend(
                    self.tree
                        .hidden_entities()
                        .chain(state.tree.hidden_entities())
                        .filter(|&entity| {
                            self.tree.is_disabled(entity) != state.tree.is_disabled(entity)
                        })
                        .filter_map(|entity| {
                            game.runtime
                                .handle(entity.stable())
                                .map(|handle| handle.slot)
                        }),
                );
                changed.extend(
                    self.tree
                        .attached_entities()
                        .chain(state.tree.attached_entities())
                        .filter(|&entity| self.tree.parent(entity) != state.tree.parent(entity))
                        .filter_map(|entity| {
                            let handle = game.runtime.handle(entity.stable())?;
                            Some(handle.slot)
                        }),
                );
            }
            changed.extend(self.cuts.iter().chain(&state.cuts).filter_map(|entity| {
                game.runtime
                    .handle(entity.stable())
                    .map(|handle| handle.slot)
            }));
            // What is attached to a thing goes with it.
            if state.tree.attached_entities().next().is_some() {
                let carried = game.stage(page, 1.0).carried_by(
                    changed
                        .iter()
                        .filter_map(|&slot| Some(Entity(page.stable_id(slot)?.0))),
                );
                changed.extend(
                    carried
                        .into_iter()
                        .filter_map(|entity| Some(game.runtime.handle(entity.stable())?.slot)),
                );
            }
            changed.sort_unstable();
            changed.dedup();
            for &slot in &changed {
                self.update_slot(sink, page, game, assets, slot);
            }
        } else {
            self.sprites.fill(None);
            self.clips.clear();
            self.swinging.clear();
            page.visit(|handle, _| self.update_slot(sink, page, game, assets, handle.slot));
        }
        self.changed = changed;
        self.tree = Arc::clone(&state.tree);
        self.cuts.clone_from(&state.cuts);
        self.endpoint = Some((page.id(), page.timeline()));
        self.tiles.extract(sink, game, assets, patch);
        #[cfg(all(test, target_os = "macos"))]
        {
            self.patch = patch;
            self.work = [
                if patch {
                    self.changed.len()
                } else {
                    page.len()
                },
                self.tiles.layers.len(),
                self.tiles.built,
            ];
        }
    }

    fn update_slot(
        &mut self,
        sink: &mut SpriteSink<'_>,
        page: &PublicationPage,
        game: &TestGame,
        assets: &AssetReader,
        slot: u32,
    ) {
        let state = &game.authority.state;
        let stage = game.stage(page, 1.0);
        let sample = page.handle(slot).and_then(|handle| {
            let entity = Entity(page.stable_id(slot)?.0);
            page.component::<Stored<Transform2d>>(handle)?;
            if state.tree.is_disabled(entity) {
                return None;
            }
            let (at, previous) = stage.world_at::<Transform2d>(handle, entity);
            Some((handle, entity, at, previous))
        });
        if sample.is_some_and(|(_, entity, ..)| stage.swings::<Transform2d>(entity)) {
            self.swinging.insert(slot);
        } else {
            self.swinging.remove(&slot);
        }
        let shape = sample.and_then(|(handle, entity, at, previous)| {
            let shape = page.component::<Stored<Shape2d>>(handle)?.0;
            sink.push_pair(
                slot,
                handle.generation,
                entity.0,
                shape_row(shape, at),
                Some(SpritePose::from(shape_row(shape, previous))),
            );
            #[cfg(feature = "multiplayer")]
            let predicted = game.my_character().ok() == Some(entity) && game.match_screen.is_some();
            #[cfg(not(feature = "multiplayer"))]
            let predicted = false;
            if predicted || state.tree.parent(entity).is_some() {
                sink.allow_picture_transform(slot);
            }
            Some(())
        });
        if shape.is_none() {
            sink.remove(slot);
        }
        let Some(picture) = self.sprites.get_mut(slot as usize) else {
            return;
        };
        let draw_slot = self.sprite_slot_start + slot;
        *picture = sample.and_then(|(handle, entity, at, previous)| {
            let sprite = page.component::<Stored<Sprite>>(handle)?.0;
            let row = assets.sprite(sprite, at)?;
            sink.push_pair(
                draw_slot,
                handle.generation,
                entity.0,
                row,
                Some(sprite_pose(previous)),
            );
            sink.allow_picture_transform(draw_slot);
            Some(PictureSprite {
                slot: draw_slot,
                generation: handle.generation,
                entity,
                clip: sprite.clip,
                tint: sprite.tint,
            })
        });
        if picture.is_none() {
            sink.remove(draw_slot);
        }
        if picture.is_some_and(|sprite| sprite.clip.is_some()) {
            self.clips.insert(slot);
        } else {
            self.clips.remove(&slot);
        }
    }

    /// The entities this picture shows elsewhere than the tick has them, in order, before a frame
    /// function dresses them alone: the player's predicted character, what is attached to it or to
    /// a dressed sprite, and what swings on a turning parent.
    pub(super) fn picture_places(
        &self,
        game: &TestGame,
        looks: &Looks,
        stage: &Stage<'_>,
    ) -> Vec<Entity> {
        let predicted = stage.predicted();
        let tree = &game.authority.state.tree;
        let mut places = Vec::new();
        if tree.attached_entities().next().is_some() {
            places = stage.carried_by(looks.dressing.keys().copied().chain(predicted));
            places.extend(self.swinging.iter().filter_map(|&slot| {
                let entity = stage.page.stable_id(slot)?;
                Some(Entity(entity.0))
            }));
        }
        places.extend(predicted);
        places.retain(|&entity| !tree.is_disabled(entity));
        places.sort_unstable();
        places.dedup();
        places
    }

    /// The sprites this picture shows unlike the tick: animated, dressed, or among `places`.
    pub(super) fn picture_sprites<'a>(
        &'a self,
        game: &'a TestGame,
        looks: &'a Looks,
        places: &'a [Entity],
    ) -> impl Iterator<Item = PictureSprite> + 'a {
        let placed = places
            .iter()
            .copied()
            .filter(|entity| looks.dressing.get(entity).is_none());
        self.clips
            .iter()
            .filter_map(|&slot| self.sprites[slot as usize])
            .chain(
                looks
                    .dressing
                    .keys()
                    .copied()
                    .chain(placed)
                    .filter_map(|entity| {
                        let handle = game.runtime.handle(entity.stable())?;
                        self.sprites
                            .get(handle.slot as usize)
                            .copied()
                            .flatten()
                            .filter(|sprite| sprite.clip.is_none())
                    }),
            )
    }
}

struct TileRows {
    recipe: Option<(usize, Arc<Recipe>)>,
    layers: BTreeMap<LevelPiece, TileLayer>,
    revision: u64,
    free: Vec<u32>,
    capacity: u32,
    /// What to say of tiles that could not be drawn, once until all can be.
    notice: Option<String>,
    noticed: bool,
    #[cfg(all(test, target_os = "macos"))]
    built: usize,
}

struct TileLayer {
    scene: usize,
    map: u128,
    origin: Vec2,
    sheet: String,
    revision: u64,
    rows: Vec<(u32, SpriteRow)>,
    /// Tiles left out because every slot was taken.
    refused: usize,
}

impl TileLayer {
    fn matches(&self, scene: usize, layer: &DrawnLayer<'_>) -> bool {
        self.scene == scene
            && self.map == layer.map
            && self.origin == layer.origin
            && self.sheet == layer.sheet
    }
}

impl Retained {
    pub(super) fn take_tile_notice(&mut self) -> Option<String> {
        self.tiles.notice.take()
    }
}

impl TileRows {
    fn new(start: u32, capacity: u32) -> Self {
        Self {
            recipe: None,
            layers: BTreeMap::new(),
            revision: 0,
            free: (start..start + capacity).rev().collect(),
            capacity,
            notice: None,
            noticed: false,
            #[cfg(all(test, target_os = "macos"))]
            built: 0,
        }
    }

    fn extract(
        &mut self,
        sink: &mut SpriteSink<'_>,
        game: &TestGame,
        assets: &AssetReader,
        patch: bool,
    ) {
        let state = &game.authority.state;
        #[cfg(all(test, target_os = "macos"))]
        {
            self.built = 0;
        }
        let unchanged = self.recipe.as_ref().is_some_and(|(scene, recipe)| {
            *scene == state.scene && Arc::ptr_eq(recipe, &state.level)
        });
        if !unchanged {
            self.refresh(sink, game, assets, patch);
            self.recipe = Some((state.scene, Arc::clone(&state.level)));
        }
        if !patch {
            for layer in self.layers.values() {
                for &(slot, row) in &layer.rows {
                    push_tile(sink, slot, row);
                }
            }
        }
    }

    fn refresh(
        &mut self,
        sink: &mut SpriteSink<'_>,
        game: &TestGame,
        assets: &AssetReader,
        patch: bool,
    ) {
        let state = &game.authority.state;
        let (set, _) = game.authority.program.level(state.scene);
        let content = &game.authority.program.content;
        self.revision += 1;
        for (id, layer) in state.level.drawn_layers(set) {
            if let Some(old) = self
                .layers
                .get_mut(&id)
                .filter(|old| old.refused == 0 && old.matches(state.scene, &layer))
            {
                old.revision = self.revision;
            }
        }
        self.layers.retain(|_, layer| {
            if layer.revision == self.revision {
                return true;
            }
            for &(slot, _) in &layer.rows {
                sink.remove(slot);
                self.free.push(slot);
            }
            false
        });
        for (id, layer) in state.level.drawn_layers(set) {
            self.layers.entry(id).or_insert_with(|| {
                #[cfg(all(test, target_os = "macos"))]
                {
                    self.built += 1;
                }
                let mut rows = Vec::new();
                let mut refused = 0;
                layer.visit(set, content, |sheet, tile, at, size, top| {
                    let Some(tile) = assets
                        .catalog
                        .tiles
                        .get(sheet)
                        .and_then(|tiles| tiles.get(tile))
                    else {
                        return;
                    };
                    let frame = if top {
                        tile.top.as_ref().unwrap_or(&tile.fill)
                    } else {
                        &tile.fill
                    };
                    let pos = [f64::from(at.x.float()), f64::from(at.y.float())];
                    if let Some(mut row) = assets.frame(frame, pos) {
                        let Some(slot) = self.free.pop() else {
                            refused += 1;
                            return;
                        };
                        row.layer = -5;
                        row.scale = [size.float(); 2];
                        rows.push((slot, row));
                        if patch {
                            push_tile(sink, slot, row);
                        }
                    }
                });
                TileLayer {
                    scene: state.scene,
                    map: layer.map,
                    origin: layer.origin,
                    sheet: layer.sheet.to_owned(),
                    revision: self.revision,
                    rows,
                    refused,
                }
            });
        }
        let refused: usize = self.layers.values().map(|layer| layer.refused).sum();
        if refused > 0 && !self.noticed {
            self.notice = Some(format!(
                "T0317: {refused} tiles past the scene's limit of {} were not drawn. Show fewer tiles at once, or increase Game::max_entities(..).",
                self.capacity
            ));
        }
        self.noticed = refused > 0;
    }
}

fn push_tile(sink: &mut SpriteSink<'_>, slot: u32, row: SpriteRow) {
    sink.push_pair(slot, 0, u128::from(slot), row, None);
}
