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
    entity::family::{Climb, Tree},
    frame::{
        look::{Dressing, Looks},
        standing::{Showing, Standing},
    },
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
    /// Slots of attached entities whose parent turned or grew in the tick, so that they swing
    /// between its ends. The renderer blends a row in a straight line, so each picture places them.
    swinging: BTreeSet<u32>,
    parts: Parts,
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
            swinging: BTreeSet::new(),
            parts: Parts::default(),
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
        let standing = game.standing(page);
        self.parts.0.values_mut().for_each(Climb::clear);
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
            self.swinging.clear();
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
            page.component::<Stored<Transform2d>>(handle)?;
            if state.tree.is_disabled(entity) {
                return None;
            }
            let ends = standing.ends::<Transform2d>(handle, entity);
            Some((handle, entity, standing.parent(entity), ends))
        });
        if sample.is_some_and(|(.., ends)| ends.swings) {
            self.swinging.insert(slot);
        } else {
            self.swinging.remove(&slot);
        }
        let parts = &mut self.parts;
        let shape = sample.and_then(|(handle, entity, parent, ends)| {
            let shape = page.component::<Stored<Shape2d>>(handle)?.0;
            sink.push_pair(
                slot,
                handle.generation,
                entity.0,
                shape_row(shape, ends.now),
                Some(SpritePose::from(shape_row(shape, ends.from))),
            );
            if let Some(part) = parts.of(page, game, standing, parent, SHAPES) {
                sink.draw_as_part(slot, part.whole.0, part.sort, part.depth);
            }
            // A picture can move what an attached shape is attached to.
            #[cfg(feature = "multiplayer")]
            let predicted = game.my_character().ok() == Some(entity) && game.match_screen.is_some();
            #[cfg(not(feature = "multiplayer"))]
            let predicted = false;
            if predicted || parent.is_some() {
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
        *picture = sample.and_then(|(handle, entity, parent, ends)| {
            let sprite = page.component::<Stored<Sprite>>(handle)?.0;
            let row = assets.sprite(sprite, ends.now)?;
            sink.push_pair(
                draw_slot,
                handle.generation,
                entity.0,
                row,
                Some(sprite_pose(ends.from)),
            );
            if let Some(part) = parts.of(page, game, standing, parent, sprite.layer) {
                sink.draw_as_part(draw_slot, part.whole.0, part.sort, part.depth);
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

    /// The entities this picture shows elsewhere than the tick has them, in order, before a frame
    /// function dresses them alone: the player's predicted character, what is attached to it or to
    /// a sprite dressed elsewhere, and what swings on a turning parent.
    pub(super) fn picture_places(
        &self,
        page: &PublicationPage,
        tree: &Tree,
        showing: Showing<'_>,
    ) -> Vec<Entity> {
        let standing = showing.standing;
        let mut places: Vec<Entity> = standing.predicted().into_iter().collect();
        if standing.families() {
            let dressing = showing.looks.map(|looks| &looks.dressing);
            let dressed = dressing.into_iter().flat_map(|dressing| {
                let carries =
                    |entity: &&Entity| dressing.get(entity).is_some_and(Dressing::carries);
                dressing.keys().filter(carries).copied()
            });
            places.extend(standing.carried_by(dressed.chain(standing.predicted())));
            let swinging = self.swinging.iter();
            places.extend(swinging.filter_map(|&slot| Some(Entity(page.stable_id(slot)?.0))));
        }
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

/// What has a slot of the scene's sprite table.
#[cfg(feature = "dev")]
pub(super) enum Owner<'a> {
    /// The world slot of an entity's shape.
    Shape(u32),
    Sprite(Entity),
    Tile {
        piece: LevelPiece,
        map: u128,
        sheet: &'a str,
        /// Its cell of the map, across and down.
        cell: [i64; 2],
    },
}

#[cfg(feature = "dev")]
impl Retained {
    /// The slots that the entity in a world slot may be drawn in: its shape's and its sprite's.
    pub(super) fn slots_of(&self, slot: u32) -> Vec<u32> {
        let sprite = self.sprites.get(slot as usize).copied().flatten();
        let sprite = sprite.map(|_| self.sprite_slot_start + slot);
        std::iter::once(slot).chain(sprite).collect()
    }

    pub(super) fn owner(&self, slot: u32, rows_of: impl Fn(u128) -> usize) -> Option<Owner<'_>> {
        if slot < self.sprite_slot_start {
            return Some(Owner::Shape(slot));
        }
        let index = (slot - self.sprite_slot_start) as usize;
        if let Some(sprite) = self.sprites.get(index) {
            return sprite.map(|sprite| Owner::Sprite(sprite.entity));
        }
        self.tiles.layers.iter().find_map(|(&piece, layer)| {
            let (_, row) = layer.rows.iter().find(|(known, _)| *known == slot)?;
            let origin = [layer.origin.x.float(), layer.origin.y.float()].map(f64::from);
            let size = f64::from(row.scale[0]).max(f64::EPSILON);
            #[expect(clippy::cast_possible_truncation, reason = "a cell of a map")]
            let [across, up] =
                [0, 1].map(|axis| ((row.position[axis] - origin[axis]) / size).floor() as i64);
            let rows = i64::try_from(rows_of(layer.map)).unwrap_or(i64::MAX);
            Some(Owner::Tile {
                piece,
                map: layer.map,
                sheet: &layer.sheet,
                cell: [across, rows - 1 - up],
            })
        })
    }
}

/// The layer entity shapes are drawn on.
const SHAPES: i32 = 0;

/// What a thing is drawn as part of: the topmost thing it hangs from that is drawn on its layer,
/// that one's place in the order, and how many attachments lie between them.
#[derive(Clone, Copy)]
struct Part {
    whole: Entity,
    sort: f64,
    depth: u32,
}

/// What things on a layer that are attached to an entity are drawn as part of, for the entities
/// this extraction has asked about. Under parents that draw nothing on the layer, things sort by
/// their own places.
#[derive(Default)]
struct Parts(BTreeMap<i32, Climb<Option<Part>>>);

impl Parts {
    fn of(
        &mut self,
        page: &PublicationPage,
        game: &TestGame,
        standing: Standing<'_>,
        parent: Option<Entity>,
        layer: i32,
    ) -> Option<Part> {
        let tree = &game.authority.state.tree;
        let part = |entity: Entity, above: Option<Option<Part>>| {
            if let Some(part) = above.flatten() {
                let depth = part.depth + 1;
                return Some(Part { depth, ..part });
            }
            let handle = game.runtime.handle(entity.stable())?;
            let sprite = page.component::<Stored<Sprite>>(handle);
            let drawn = sprite.is_some_and(|sprite| sprite.0.layer == layer)
                || layer == SHAPES && page.component::<Stored<Shape2d>>(handle).is_some();
            drawn.then(|| Part {
                whole: entity,
                sort: -f64::from(
                    standing
                        .ends::<Transform2d>(handle, entity)
                        .now
                        .position
                        .y
                        .float(),
                ),
                depth: 1,
            })
        };
        self.0.entry(layer).or_default().answer(tree, parent?, part)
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
