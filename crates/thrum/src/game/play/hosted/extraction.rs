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
    frame::{look::Looks, standing::Standing},
    level::{DrawnLayer, LevelPiece, Recipe},
};

pub(super) struct Retained {
    endpoint: Option<(SnapshotId, u64)>,
    tree: Arc<Tree>,
    cuts: Vec<Entity>,
    /// Entities attached or let go in the last extracted tick, whose last place now settles.
    moved: Vec<Entity>,
    changed: Vec<u32>,
    /// World slots already in `changed`, by the extraction that put them there.
    seen: Vec<u32>,
    pass: u32,
    sprites: Vec<Option<PictureSprite>>,
    clips: BTreeSet<u32>,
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
            moved: Vec::new(),
            changed: Vec::new(),
            seen: Vec::new(),
            pass: 0,
            sprites: vec![None; sprites as usize],
            clips: BTreeSet::new(),
            sprite_slot_start: shapes,
            tiles: TileRows::new(shapes + sprites, tiles),
            #[cfg(all(test, target_os = "macos"))]
            work: [0; 3],
            #[cfg(all(test, target_os = "macos"))]
            patch: false,
        }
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
        let standing = game.screen.standing(state, &game.runtime, page);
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
            }
            changed.extend(self.cuts.iter().chain(&state.cuts).filter_map(|entity| {
                game.runtime
                    .handle(entity.stable())
                    .map(|handle| handle.slot)
            }));
            // What was let go last still settles once nothing is attached to anything.
            if standing.families() || self.tree.attached() || !self.moved.is_empty() {
                self.add_attached(page, game, &mut changed);
            }
            changed.sort_unstable();
            changed.dedup();
            for &slot in &changed {
                self.update_slot(sink, page, game, assets, standing, slot);
            }
        } else {
            self.moved.clear();
            state
                .tree
                .moved_since(state.tree_before(), |entity| self.moved.push(entity));
            self.sprites.fill(None);
            self.clips.clear();
            page.visit(|handle, _| {
                self.update_slot(sink, page, game, assets, standing, handle.slot);
            });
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

    /// Add what is attached to anything that changed, and what was just attached or let go.
    fn add_attached(&mut self, page: &PublicationPage, game: &TestGame, changed: &mut Vec<u32>) {
        let state = &game.authority.state;
        let slot = |entity: Entity| Some(game.runtime.handle(entity.stable())?.slot);
        // A thing's last place is told by the tree of the last tick, so it also changes in the
        // tick after the tree did.
        changed.extend(self.moved.drain(..).filter_map(slot));
        if !Arc::ptr_eq(&self.tree, &state.tree) {
            state
                .tree
                .moved_since(&self.tree, |entity| self.moved.push(entity));
            changed.extend(self.moved.iter().copied().filter_map(slot));
        }
        self.seen.resize(page.slot_capacity(), 0);
        self.pass = self.pass.checked_add(1).unwrap_or_else(|| {
            self.seen.fill(0);
            1
        });
        for &slot in &*changed {
            self.seen[slot as usize] = self.pass;
        }
        let mut next = 0;
        while let Some(&carrier) = changed.get(next) {
            next += 1;
            let Some(carrier) = page.stable_id(carrier) else {
                continue;
            };
            for slot in state
                .tree
                .children(Entity(carrier.0))
                .iter()
                .copied()
                .filter_map(slot)
            {
                if std::mem::replace(&mut self.seen[slot as usize], self.pass) != self.pass {
                    changed.push(slot);
                }
            }
        }
    }

    fn update_slot(
        &mut self,
        sink: &mut SpriteSink<'_>,
        page: &PublicationPage,
        game: &TestGame,
        assets: &AssetReader,
        standing: Standing<'_>,
        slot: u32,
    ) {
        let state = &game.authority.state;
        let sample = page.handle(slot).and_then(|handle| {
            let entity = Entity(page.stable_id(slot)?.0);
            if state.tree.is_disabled(entity) {
                return None;
            }
            let own = page.component::<Stored<Transform2d>>(handle)?.0;
            let parent = standing.parent(entity);
            let (at, last) = standing.ends_on(handle, entity, Some(own), parent);
            let previous = last.filter(|_| !standing.cut(entity));
            Some((handle, entity, parent, at, previous))
        });
        let shape = sample.and_then(|(handle, entity, parent, at, previous)| {
            let shape = page.component::<Stored<Shape2d>>(handle)?.0;
            sink.push_pair(
                slot,
                handle.generation,
                entity.0,
                shape_row(shape, at),
                previous.map(|at| SpritePose::from(shape_row(shape, at))),
            );
            if let Some((whole, sort, depth)) = part_of(page, game, standing, parent, SHAPES) {
                sink.draw_as_part(slot, whole.0, sort, depth);
            }
            // A picture can move what an attached shape is attached to.
            let attached = parent.is_some();
            #[cfg(feature = "multiplayer")]
            let attached =
                attached || game.my_character().ok() == Some(entity) && game.match_screen.is_some();
            if attached {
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
        *picture = sample.and_then(|(handle, entity, parent, at, previous)| {
            let sprite = page.component::<Stored<Sprite>>(handle)?.0;
            let row = assets.sprite(sprite, at)?;
            sink.push_pair(
                draw_slot,
                handle.generation,
                entity.0,
                row,
                previous.map(sprite_pose),
            );
            if let Some((whole, sort, depth)) = part_of(page, game, standing, parent, sprite.layer)
            {
                sink.draw_as_part(draw_slot, whole.0, sort, depth);
            }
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

    /// The sprites this picture draws other than as extracted: those that play a clip or are
    /// dressed, this screen's character, and the attached things `carried` along with them.
    pub(super) fn picture_sprites<'a>(
        &'a self,
        game: &'a TestGame,
        looks: &'a Looks,
        carried: &'a [Entity],
    ) -> impl Iterator<Item = PictureSprite> + 'a {
        #[cfg(feature = "multiplayer")]
        let local = game.my_character().ok().filter(|entity| {
            game.screen.prediction.pose2d(*entity).is_some() && !looks.dressing.contains_key(entity)
        });
        #[cfg(not(feature = "multiplayer"))]
        let local: Option<Entity> = None;
        let carried = carried
            .iter()
            .copied()
            .filter(move |entity| !looks.dressing.contains_key(entity) && local != Some(*entity));
        self.clips
            .iter()
            .filter_map(|&slot| self.sprites[slot as usize])
            .chain(
                looks
                    .dressing
                    .keys()
                    .copied()
                    .chain(local)
                    .chain(carried)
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

/// The layer entity shapes are drawn on.
const SHAPES: i32 = 0;

/// What a thing on a layer attached to `parent` is drawn as part of: the topmost thing it hangs
/// from that is drawn on that layer, that one's place in the order, and how many attachments lie
/// between them. Under parents that draw nothing there, things sort by their own places.
fn part_of(
    page: &PublicationPage,
    game: &TestGame,
    standing: Standing<'_>,
    parent: Option<Entity>,
    layer: i32,
) -> Option<(Entity, f64, u32)> {
    let mut whole = None;
    let mut next = parent;
    for depth in 1.. {
        let Some(ancestor) = next else { break };
        next = standing.parent(ancestor);
        let handle = game.runtime.handle(ancestor.stable())?;
        let shape = page.component::<Stored<Shape2d>>(handle);
        let sprite = page.component::<Stored<Sprite>>(handle);
        if shape.is_some_and(|_| layer == SHAPES)
            || sprite.is_some_and(|sprite| sprite.0.layer == layer)
        {
            whole = Some((handle, ancestor, next, depth));
        }
    }
    let (handle, whole, parent, depth) = whole?;
    let own = page.component::<Stored<Transform2d>>(handle)?.0;
    let (at, _) = standing.ends_on(handle, whole, Some(own), parent);
    Some((whole, -f64::from(at.position.y.float()), depth))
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
