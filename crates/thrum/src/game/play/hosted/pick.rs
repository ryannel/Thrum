//! What the things of a picture are to the game: whose they are, what they show and which line of
//! the game made them.
//!
//! The renderer tells which of its rows drew a pixel, a few pictures after it was asked. What the
//! rows were is noted while the picture is still at hand, and only for a picture that is asked.

use std::sync::Arc;

use serde_json::{Value, json};
use thrum_asset_gpu::COPIES;
use thrum_core::sim::PublicationPage;
use thrum_render::{
    error::RenderError,
    pick::{PickAsk, Picked, PickedThing, Thing},
    sprite::SpriteRow,
};

use super::{DeviceEvent, PointerEvent, Source, drawn3d, extraction, props, solids, wheels};
use crate::{
    Entity, Model, Shape2d, Sprite, TestGame, Vec3,
    data::Stored,
    dev::pointing::{Asker, By, Mark, Question},
    frame::model::Solid,
    level3d::Drawn,
    made::Made,
};

/// The most lamps an answer names, the strongest first.
const LAMPS: usize = 6;

/// What one thing that a frame function drew is.
#[derive(Clone, Debug)]
struct Named {
    kind: &'static str,
    /// Which shape, of those that a frame function draws in 2D.
    shape: Option<&'static str>,
    asset: Option<String>,
    /// The entity it was drawn on.
    on: Option<Entity>,
    made: Made,
}

impl Named {
    fn plain(kind: &'static str) -> Self {
        Self {
            kind,
            shape: None,
            asset: None,
            on: None,
            made: Made::default(),
        }
    }
}

/// A light of the picture, in its own scene's units.
struct Lamp {
    entity: Option<Entity>,
    made: Made,
    at: [f32; 3],
    /// How strong it is where it stands, for an order among them.
    strength: f32,
    reach: f32,
}

/// What a picture was drawn from, while a question about it is out.
pub(super) struct Names {
    page: Arc<PublicationPage>,
    level: Arc<crate::level3d::Recipe>,
    tiles: Arc<crate::level::Recipe>,
    /// The rows of a 2D picture that are drawn anew for every picture: how many, and what they are.
    listed: Vec<(usize, Named)>,
    bursts: Vec<Named>,
    ribbons: Vec<Named>,
    decals: Vec<Named>,
    /// The interface's rows, in the same way.
    #[cfg(feature = "ui")]
    interface: Vec<(usize, super::interface::Painted)>,
    lamps: Vec<Lamp>,
    /// The middle of a 2D picture in the world, and its pixels to a unit.
    view: Option<([f64; 2], f64)>,
}

fn called(label: Option<&str>) -> Option<String> {
    label.map(str::to_owned)
}

/// The place of a thing in a list of runs.
fn at_row<T>(runs: &[(usize, T)], row: u32) -> Option<&T> {
    let mut row = row as usize;
    for (rows, thing) in runs {
        if row < *rows {
            return Some(thing);
        }
        row -= rows;
    }
    None
}

impl Names {
    /// The rows of the interface that are the game's. After them come the marks that tools have in
    /// the window, which a question looks through.
    #[cfg(feature = "ui")]
    fn interface_rows(&self) -> Option<u32> {
        u32::try_from(self.interface.iter().map(|(rows, _)| rows).sum::<usize>()).ok()
    }

    #[cfg(not(feature = "ui"))]
    #[expect(
        clippy::unused_self,
        reason = "a game with an interface counts its rows"
    )]
    fn interface_rows(&self) -> Option<u32> {
        None
    }
}

impl Source {
    /// Note what the picture that was just drawn is made of.
    fn names(&self, game: &TestGame) -> Option<Names> {
        let page = game.runtime.latest()?;
        let state = &game.authority.state;
        let looks = game.screen.looks.borrow();
        let on = |spot: crate::Spot3d| match spot.0 {
            crate::frame::spot::Spot::On(entity, _) => Some(entity),
            crate::frame::spot::Spot::At(_) => None,
        };
        let particles = looks.particles.as_deref();
        let bursts = particles.map_or(&[][..], |particles| &particles.groups);
        let bursts = bursts.iter().map(|group| Named {
            kind: "particles",
            shape: None,
            asset: called(group.effect.label),
            on: on(group.spot),
            made: group.made,
        });
        let drawn = looks.drawn3d.as_deref();
        let ribbons = drawn.map_or(&[][..], |drawn| &drawn.ribbons);
        let ribbons = ribbons.iter().map(|ribbon| Named {
            made: ribbon.made,
            ..Named::plain(match ribbon.kind {
                crate::DrawnLineKind3d::Tracer => "tracer",
                crate::DrawnLineKind3d::Trail => "trail",
                crate::DrawnLineKind3d::Line => "line",
            })
        });
        let decals = drawn.map_or(&[][..], |drawn| &drawn.shown_decals);
        let decals = decals.iter().map(|decal| Named {
            kind: "decal",
            shape: None,
            asset: called(decal.drawn.sprite.label),
            on: decal.drawn.on,
            made: decal.made,
        });
        let lamps = if self.solids.is_some() {
            let lit = &looks.lamps.lights[..looks.lamps.lit];
            let lamps = lit.iter().map(|lamp| Lamp {
                entity: lamp.entity,
                made: lamp.made,
                at: lamp.at,
                strength: lamp.candela(),
                reach: lamp.reach,
            });
            lamps.collect()
        } else {
            let all = &looks.lights.lights;
            let of = all.len().saturating_sub(looks.lights.made.len());
            let made = |index: usize| Some(looks.lights.made[index.checked_sub(of)?]);
            let lamps = all.iter().enumerate().map(|(index, light)| Lamp {
                entity: light.entity,
                made: made(index).unwrap_or_default(),
                at: [light.at[0], light.at[1], 0.0],
                strength: light.strength,
                reach: light.radius,
            });
            lamps.collect()
        };
        let picture = self.picture.as_ref();
        Some(Names {
            page,
            level: Arc::clone(&state.level3d.recipe),
            tiles: Arc::clone(&state.level),
            listed: picture.map_or_else(Vec::new, |picture| {
                self.listed(&looks, picture.view, picture.rows.len())
            }),
            bursts: bursts.collect(),
            ribbons: ribbons.collect(),
            decals: decals.collect(),
            #[cfg(feature = "ui")]
            interface: self.interface_of(game),
            lamps,
            view: picture.map(|picture| {
                let view = picture.view;
                (view.centre, f64::from(view.pixels_per_unit))
            }),
        })
    }

    #[cfg(feature = "ui")]
    fn interface_of(&self, game: &TestGame) -> Vec<(usize, super::interface::Painted)> {
        let Some(interface) = &self.interface else {
            return Vec::new();
        };
        let said = game.screen.interface.borrow();
        // A replay that stands still shows what its own display laid out.
        match game.trace_display().filter(|_| game.frozen_trace()) {
            Some(display) => display.painted(&said.submitted),
            None => interface.borrow_mut().painted(&said.draft),
        }
    }

    /// What the rows of a 2D picture are, in the order [`Source::picture`] lists them.
    fn listed(
        &self,
        looks: &crate::frame::look::Looks,
        view: thrum_render::sprite::SpriteView,
        all: usize,
    ) -> Vec<(usize, Named)> {
        let mut runs = Vec::new();
        for sprite in &looks.sprites {
            let frame = self.assets.catalog.frames.get(&sprite.asset.id);
            let row = frame.and_then(|frame| self.assets.frame(frame, [0.0; 2]));
            if row.is_some() {
                let named = Named {
                    kind: "sprite",
                    shape: None,
                    asset: called(sprite.asset.label),
                    on: None,
                    made: sprite.made,
                };
                runs.push((1, named));
            }
        }
        runs.extend(looks.bursts.iter().map(|burst| {
            let named = Named {
                kind: "particles",
                shape: None,
                asset: called(burst.effect.label),
                on: None,
                made: burst.made,
            };
            (1, named)
        }));
        let camera = crate::Camera2d::default();
        for (shape, &made) in looks.shapes.settled.iter().zip(&looks.shapes.made) {
            // The rows a shape is cut into depend on the picture's scale and not on its place.
            let mut rows: Vec<SpriteRow> = Vec::new();
            let one = std::slice::from_ref(shape);
            super::push_drawn_shapes(&mut rows, one, camera, [1.0; 2], view.pixels_per_unit);
            let (kind, called) = match shape.kind {
                crate::DrawnShapeKind::Rect => ("shape", Some("rect")),
                crate::DrawnShapeKind::Line { .. } | crate::DrawnShapeKind::Polyline { .. } => {
                    ("line", None)
                }
                crate::DrawnShapeKind::Circle => ("shape", Some("circle")),
                crate::DrawnShapeKind::Ring => ("shape", Some("ring")),
                crate::DrawnShapeKind::Shape(_) => ("shape", None),
            };
            let named = Named {
                shape: called,
                made,
                ..Named::plain(kind)
            };
            runs.push((rows.len(), named));
        }
        if let Some(particles) = looks.particles.as_deref() {
            for (particle, &made) in particles.settled.iter().zip(&particles.settled_made) {
                let named = Named {
                    kind: "particles",
                    shape: None,
                    asset: called(particle.effect.label),
                    on: None,
                    made,
                };
                runs.push((1, named));
            }
        }
        // What stands before them is the background and the bars beside a fixed region.
        let first = all.saturating_sub(runs.iter().map(|(rows, _)| rows).sum());
        let mut before = vec![(1, Named::plain("background"))];
        if let Some(bars) = first.checked_sub(1).filter(|bars| *bars > 0) {
            before.push((bars, Named::plain("bars beside the picture")));
        }
        before.extend(runs);
        before
    }

    /// The question for the picture that was just drawn.
    pub(super) fn next_pick(&mut self) -> Option<PickAsk> {
        let mut game = self.game.borrow_mut();
        let pointing = &mut game.dev_link.as_mut()?.pointing;
        let loading = self.assets.loading.as_ref();
        let mut ask = pointing.next(loading.is_none_or(|loading| !loading.borrow_mut().waits()))?;
        self.asked = self.names(&game);
        ask.interface = self.asked.as_ref().and_then(Names::interface_rows);
        Some(ask)
    }

    /// Say what a pixel's things are to the game, and give the answer to whoever asked.
    pub(super) fn answer_pick(
        &mut self,
        id: u64,
        answer: Result<Picked, RenderError>,
    ) -> Option<Result<Picked, RenderError>> {
        let names = self.asked.take();
        let mut game = self.game.borrow_mut();
        let Some(question) = game
            .dev_link
            .as_mut()
            .and_then(|link| link.pointing.answered(id))
        else {
            return Some(answer);
        };
        let told = match (answer, names) {
            (Ok(picked), Some(names)) => {
                let answer = self.told(&game, &names, &picked);
                let mark = self.mark_of(&game, &names, &picked, &answer);
                Ok((answer, mark))
            }
            (Err(error), _) => Err(crate::Error::invalid("pixel", error.to_string())),
            (Ok(_), None) => Err(crate::Error::invalid("pixel", "no picture was drawn")),
        };
        game.pointed(&question, told);
        None
    }

    fn told(&self, game: &TestGame, names: &Names, picked: &Picked) -> Value {
        let mut things: Vec<Value> = Vec::with_capacity(picked.things.len());
        for thing in &picked.things {
            let mut told = self.named(game, names, thing, picked);
            told["covers"] = share(thing.covers);
            told["shows"] = share(thing.shows);
            if let Some(bounds) = thing.bounds {
                told["box"] = json!(bounds.map(f32::round));
            }
            // The two passes of one thing, such as a model with a clear part, stay apart: each says
            // its own part.
            things.push(told);
        }
        let mut answer = json!({
            "known": !things.is_empty(),
            "things": things,
            "tick": picked.source.tick,
            "extent": picked.extent,
        });
        if let Some(at) = picked.at {
            answer["at"] = json!(at.map(|axis| (axis * 1e3).round() / 1e3));
        }
        if picked.cut {
            answer["more"] = "more things lie over one another here than are looked at".into();
        }
        let at = picked.at.map(|at| {
            #[expect(clippy::cast_possible_truncation, reason = "a place in the world")]
            at.map(|axis| axis as f32)
        });
        let flat = names.view.map(|(centre, density)| {
            #[expect(clippy::cast_possible_truncation, reason = "a place in the world")]
            [
                (centre[0]
                    + (f64::from(picked.ask.pixel[0]) + 0.5 - f64::from(picked.extent[0]) / 2.0)
                        / density) as f32,
                (centre[1]
                    - (f64::from(picked.ask.pixel[1]) + 0.5 - f64::from(picked.extent[1]) / 2.0)
                        / density) as f32,
                0.0,
            ]
        });
        if let Some([x, y, _]) = flat {
            answer["at"] = json!([x, y]);
        }
        if let Some(at) = at.or(flat) {
            let lamps = lit_by(game, names, at);
            if !lamps.is_empty() {
                answer["lit_by"] = lamps.into();
            }
        }
        answer
    }

    fn named(&self, game: &TestGame, names: &Names, thing: &PickedThing, of: &Picked) -> Value {
        match &thing.thing {
            Thing::Sky if self.solids.is_some() => json!({"kind": "sky"}),
            Thing::Sky => json!({"kind": "nothing"}),
            Thing::Instance(row) => {
                let solids = self.solids.as_deref();
                match solids.and_then(|solids| solids.owner(*row)) {
                    Some(solids::Owner::Ground) => ground(game, of),
                    Some(solids::Owner::Slot(slot)) => slot_told(game, names, slot),
                    Some(solids::Owner::Piece(piece)) => piece_told(game, names, piece, of),
                    Some(solids::Owner::Wheel(car)) => wheel(entity_told(game, car)),
                    None => json!({"kind": "model"}),
                }
            }
            Thing::Piece { system, key, .. }
                if *system == COPIES && wheels::slot_of(*key).is_some() =>
            {
                let slot = wheels::slot_of(*key).unwrap_or(u32::MAX);
                wheel(slot_told(game, names, slot))
            }
            Thing::Piece { system, key, part } if *system == COPIES => {
                let mut told = props::piece_of(*key).map_or_else(
                    || slot_told(game, names, u32::try_from(*key).unwrap_or(u32::MAX)),
                    |piece| piece_told(game, names, piece, of),
                );
                told["part"] = (*part).into();
                told
            }
            Thing::Piece { system, key, .. } if *system == drawn3d::DRAWN => {
                let (list, index) = match drawn3d::Source::from_key(*key) {
                    drawn3d::Source::Thrown(index) => (&names.bursts, index),
                    drawn3d::Source::Ribbon(index) => (&names.ribbons, index),
                    drawn3d::Source::Decal(index) => (&names.decals, index),
                };
                drawn_told(game, list.get(index as usize))
            }
            Thing::Piece { system, key, .. } if *system == thrum_asset_gpu::wood::OWNER => {
                piece_told(game, names, *key, of)
            }
            Thing::Piece { system, .. } => json!({"kind": "scenery", "system": system}),
            Thing::System(system) if **system == *thrum_land_gpu::OWNER => ground(game, of),
            Thing::System(system) if **system == *thrum_land_gpu::GRASS => {
                let mut told = ground(game, of);
                told["kind"] = "grass".into();
                told
            }
            Thing::System(system) => {
                let mut told = json!({"kind": "scenery", "system": &**system});
                let poured = of.at.filter(|_| **system == *"water");
                if let Some((piece, called, line)) =
                    poured.and_then(|[x, _, z]| names.level.water_at([x, z]))
                {
                    told = json!({"kind": "water", "water": called, "piece": piece.0});
                    made(&mut told, line);
                }
                told
            }
            Thing::Sprite(slot) => self.sprite_told(game, names, *slot),
            Thing::Listed(row) => drawn_told(game, at_row(&names.listed, *row)),
            Thing::Interface(row) => interface_told(names, *row),
        }
    }

    fn sprite_told(&self, game: &TestGame, names: &Names, slot: u32) -> Value {
        let retained = self.retained.borrow();
        let maps = &game.authority.program.content.tiles;
        let rows = |map: u128| maps.get(&map).map_or(0, |map| map.size().1 as usize);
        match retained.owner(slot, rows) {
            Some(extraction::Owner::Shape(slot)) => slot_told(game, names, slot),
            Some(extraction::Owner::Sprite(entity)) => {
                let mut told = entity_told(game, entity);
                let handle = game.runtime.handle(entity.stable());
                let sprite =
                    handle.and_then(|handle| names.page.component::<Stored<Sprite>>(handle));
                told["kind"] = "sprite".into();
                let label = sprite.and_then(|sprite| sprite.0.asset.label);
                if let Some(asset) = label {
                    told["asset"] = asset.into();
                }
                told
            }
            Some(extraction::Owner::Tile {
                piece,
                map,
                sheet,
                cell,
            }) => {
                let (tileset, _) = (game.authority.program).level(game.authority.state.scene);
                let tile = maps.get(&map).and_then(|map| {
                    let [across, down] = cell.map(u32::try_from);
                    tileset.drawn(map.glyph_at((across.ok()?, down.ok()?)))
                });
                let name = |tile: &str| tile.rsplit('/').next().unwrap_or(tile).to_owned();
                let asset = tile.map_or_else(
                    || sheet.to_owned(),
                    |tile| format!("{sheet}/{}", name(tile)),
                );
                let mut told = json!({
                    "kind": "tile", "cell": cell, "asset": asset, "piece": piece.0,
                });
                made(&mut told, names.tiles.made(piece));
                told
            }
            None => json!({"kind": "sprite"}),
        }
    }

    /// The frame for whoever points: round everything that the front thing is drawn as.
    fn mark_of(
        &self,
        game: &TestGame,
        names: &Names,
        picked: &Picked,
        answer: &Value,
    ) -> Option<Mark> {
        // What hides nothing, such as a glow, is pointed through.
        let solid = |thing: &&PickedThing| thing.shows > 0.25;
        let index = picked
            .things
            .iter()
            .position(|thing| solid(&thing))
            .unwrap_or(0);
        let front = picked.things.get(index)?;
        let whole = matches!(front.thing, Thing::Sky | Thing::System(_));
        let told = &answer["things"][index];
        let entity = told["entity"].as_str();
        let entity = entity
            .and_then(|id| u128::from_str_radix(id, 16).ok())
            .map(Entity);
        let handle = entity.and_then(|entity| game.runtime.handle(entity.stable()));
        let things = match (&front.thing, handle) {
            _ if whole => Vec::new(),
            (Thing::Instance(_), Some(handle)) => self.rows_of(handle.slot),
            (Thing::Interface(row), _) => interface_rows(names, *row),
            (thing, _) => vec![thing.clone()],
        };
        Some(Mark {
            things,
            entity,
            label: label(told),
            by: By::Hover,
            at: Some(picked.ask.pixel),
            bounds: front.bounds.filter(|_| !whole),
            placed: true,
        })
    }

    fn rows_of(&self, slot: u32) -> Vec<Thing> {
        self.solids.as_deref().map_or_else(Vec::new, |solids| {
            solids.rows_of(slot).map(Thing::Instance).collect()
        })
    }

    /// Everything that an entity is drawn as.
    pub(super) fn things_of(&self, game: &TestGame, entity: Entity) -> Vec<Thing> {
        let Some(handle) = game.runtime.handle(entity.stable()) else {
            return Vec::new();
        };
        if self.solids.is_some() {
            let mut things = self.rows_of(handle.slot);
            things.push(Thing::Piece {
                system: COPIES,
                key: u64::from(handle.slot),
                part: 0,
            });
            things
        } else {
            let retained = self.retained.borrow();
            let slots = retained.slots_of(handle.slot);
            slots.into_iter().map(Thing::Sprite).collect()
        }
    }

    /// Paint what is marked over the game's own interface.
    #[cfg(feature = "ui")]
    pub(super) fn paint_marks(
        &self,
        paint: Option<thrum_ui::PaintList>,
        extent: [u32; 2],
    ) -> Option<thrum_ui::PaintList> {
        let Some(interface) = &self.interface else {
            return paint;
        };
        let game = self.game.borrow_mut();
        let Some(link) = &game.dev_link else {
            return paint;
        };
        let pointing = &link.pointing;
        let mut interface = interface.borrow_mut();
        interface.mark(paint, extent, &pointing.marks, pointing.on().is_some())
    }

    /// Everything that is marked in the window, in the order of [`Self::place_marks`].
    pub(super) fn list_marks(&self) -> Vec<Thing> {
        let mut game = self.game.borrow_mut();
        let Some(link) = &mut game.dev_link else {
            return Vec::new();
        };
        link.pointing.forget_words();
        let mut marks = std::mem::take(&mut link.pointing.marks);
        let mut things = Vec::new();
        for mark in &mut marks {
            // An agent's entity is found in whatever draws it now, which a reload may have changed.
            if let Some(entity) = mark.entity.filter(|_| mark.by == By::Agent) {
                mark.things = self.things_of(&game, entity);
            }
            mark.placed = true;
            things.extend(mark.things.iter().cloned());
        }
        if let Some(link) = &mut game.dev_link {
            link.pointing.marks = marks;
        }
        things
    }

    pub(super) fn place_marks(&mut self, boxes: &[Option<[f32; 4]>]) {
        let mut game = self.game.borrow_mut();
        let Some(link) = &mut game.dev_link else {
            return;
        };
        let mut boxes = boxes.iter();
        for mark in &mut link.pointing.marks {
            if mark.things.is_empty() {
                continue;
            }
            let found = boxes.by_ref().take(mark.things.len()).copied().flatten();
            let found = found.reduce(|a, b| {
                [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ]
            });
            // What a frame function drew is no thing of the next picture, so its frame stays put.
            if found.is_some() || mark.entity.is_some() {
                mark.bounds = found;
            }
        }
    }
}

fn share(value: f32) -> Value {
    json!((f64::from(value) * 100.0).round() / 100.0)
}

fn made(told: &mut Value, made: Made) {
    if let Some(line) = made.json() {
        told["made"] = line;
    }
}

/// An entity as every answer names it: itself, its prefab and the line that spawned it.
pub(in crate::game) fn entity_told(game: &TestGame, entity: Entity) -> Value {
    let mut told = json!({"kind": "entity", "entity": format!("{:032x}", entity.0)});
    let world = game.runtime.read();
    let Some(handle) = world.handle(entity.stable()) else {
        told["gone"] = true.into();
        return told;
    };
    if let Some(prefab) = game.dev_origin(&world, handle) {
        let prefabs = &game.authority.program.prefabs;
        let name = prefabs.keys_and_names().find(|(key, _)| *key == prefab);
        if let Some((_, name)) = name {
            told["prefab"] = name.into();
        }
    }
    // A part of a prefab was made with the whole.
    let pool = game.candidate.edit_pool.lock();
    let makers = &pool.expect("structural edit pool").makers;
    let tree = &game.authority.state.tree;
    if let Some(parent) = tree.parent(entity) {
        told["part_of"] = format!("{:032x}", parent.0).into();
    }
    let maker = std::iter::successors(Some(entity), |entity| tree.parent(*entity))
        .take(64)
        .map(|entity| makers.of(entity))
        .find(|made| made.line().is_some());
    made(&mut told, maker.unwrap_or_default());
    told
}

fn slot_told(game: &TestGame, names: &Names, slot: u32) -> Value {
    let (Some(handle), Some(id)) = (names.page.handle(slot), names.page.stable_id(slot)) else {
        return json!({"kind": "entity", "gone": true});
    };
    let mut told = entity_told(game, Entity(id.0));
    if let Some(model) = names.page.component::<Stored<Model>>(handle) {
        model_told(&mut told, &model.0);
    } else if let Some(shape) = names.page.component::<Stored<Shape2d>>(handle) {
        told["kind"] = "shape".into();
        told["shape"] = format!("{:?}", shape.0.shape).to_lowercase().into();
    }
    if names
        .page
        .component::<Stored<crate::Light3d>>(handle)
        .is_some()
    {
        told["lamp"] = true.into();
    }
    if names
        .page
        .component::<Stored<crate::Player>>(handle)
        .is_some()
    {
        told["player"] = true.into();
    }
    told
}

fn model_told(told: &mut Value, model: &Model) {
    let shape = match model.solid {
        Solid::Asset(asset) => {
            told["kind"] = "model".into();
            told["asset"] = json!(asset.name.label);
            return;
        }
        Solid::Cuboid => "cuboid",
        Solid::Sphere => "sphere",
        Solid::Capsule => "capsule",
        Solid::Cylinder => "cylinder",
        Solid::Cone => "cone",
        Solid::Made(made) => made.0.called(),
    };
    told["kind"] = "shape".into();
    told["shape"] = shape.into();
    if let Some(laid) = model.material.cover.laid() {
        told["surface"] = format!("{:?}", laid.pattern).to_lowercase().into();
    }
}

fn piece_told(game: &TestGame, names: &Names, piece: u64, of: &Picked) -> Value {
    let mut told = json!({"kind": "level", "piece": piece});
    let Some((line, drawn)) = names.level.piece(piece) else {
        told["gone"] = true.into();
        return told;
    };
    match drawn {
        Some(Drawn::Model(model, _)) => model_told(&mut told, model),
        Some(Drawn::Terrain(_)) => {
            told["kind"] = "ground".into();
            soil(&mut told, game, of);
        }
        None => {
            if let Some(model) = names.level.planted(piece) {
                model_told(&mut told, model);
                told["kind"] = "plant".into();
            }
        }
    }
    made(&mut told, line);
    told
}

/// A wheel, by the car that it is under.
fn wheel(mut car: Value) -> Value {
    car["kind"] = "wheel".into();
    car
}

/// The soil at the place that was picked.
fn soil(told: &mut Value, game: &TestGame, of: &Picked) {
    let Some(at) = of.at else {
        return;
    };
    let level = game.authority.state.level3d.view(None, crate::Num::ZERO);
    #[expect(clippy::cast_possible_truncation, reason = "a place in the world")]
    let [x, y, z] = at.map(|axis| crate::num(axis as f32));
    if let Some(soil) = level.soil_at(Vec3 { x, y, z }) {
        told["soil"] = soil.to_string().into();
    }
}

/// The ground of the scene, which its rules did not put there.
fn ground(game: &TestGame, of: &Picked) -> Value {
    let view = &game.views[game.authority.state.scene];
    let mut told = json!({"kind": "ground"});
    // A game with one scene need not name it.
    if view.label != "()" {
        told["scene"] = view.label.into();
    }
    soil(&mut told, game, of);
    // A terrain that a rule loaded lies in place of the scene's own.
    let loaded = game.authority.state.level3d.recipe.terrain();
    let line = loaded.or_else(|| view.ground.as_ref().map(|ground| ground.made));
    made(&mut told, line.unwrap_or_default());
    told
}

fn drawn_told(game: &TestGame, named: Option<&Named>) -> Value {
    let Some(named) = named else {
        return json!({"kind": "drawing"});
    };
    let mut told = json!({"kind": named.kind});
    if let Some(shape) = named.shape {
        told["shape"] = shape.into();
    }
    if let Some(asset) = &named.asset {
        told["asset"] = asset.as_str().into();
    }
    if let Some(on) = named.on {
        told["on"] = entity_told(game, on);
    }
    made(&mut told, named.made);
    told
}

#[cfg(feature = "ui")]
fn interface_told(names: &Names, row: u32) -> Value {
    let Some(painted) = at_row(&names.interface, row) else {
        return json!({"kind": "interface"});
    };
    let mut told = json!({"kind": "interface", "what": painted.what, "place": painted.place});
    if let Some(text) = &painted.text {
        told["text"] = text.as_str().into();
    }
    made(&mut told, painted.made);
    told
}

#[cfg(not(feature = "ui"))]
fn interface_told(_: &Names, _: u32) -> Value {
    json!({"kind": "interface"})
}

/// The rows of the interface that belong together with one.
#[cfg(feature = "ui")]
fn interface_rows(names: &Names, row: u32) -> Vec<Thing> {
    let mut first = 0;
    for (rows, _) in &names.interface {
        if (row as usize) < first + rows {
            let rows = u32::try_from(first).unwrap_or(0)..;
            return rows
                .take(names_len(names, first))
                .map(Thing::Interface)
                .collect();
        }
        first += rows;
    }
    Vec::new()
}

#[cfg(feature = "ui")]
fn names_len(names: &Names, first: usize) -> usize {
    let mut at = 0;
    for (rows, _) in &names.interface {
        if at == first && *rows > 0 {
            return *rows;
        }
        at += rows;
    }
    0
}

#[cfg(not(feature = "ui"))]
fn interface_rows(_: &Names, row: u32) -> Vec<Thing> {
    vec![Thing::Interface(row)]
}

/// The lamps whose light reaches a place, the strongest there first. They are not things of the
/// picture, so a glow on a wall is known by them.
fn lit_by(game: &TestGame, names: &Names, at: [f32; 3]) -> Vec<Value> {
    let away = |lamp: &Lamp| {
        let squared: f32 = (0..3).map(|axis| (lamp.at[axis] - at[axis]).powi(2)).sum();
        squared.sqrt()
    };
    let mut near: Vec<_> = names
        .lamps
        .iter()
        .map(|lamp| (away(lamp), lamp))
        .filter(|(away, lamp)| *away < lamp.reach)
        .collect();
    let strength = |(away, lamp): &(f32, &Lamp)| lamp.strength / away.mul_add(*away, 0.01);
    near.sort_by(|a, b| strength(b).total_cmp(&strength(a)));
    let near = near.into_iter().take(LAMPS).map(|(away, lamp)| {
        let mut told = lamp.entity.map_or_else(
            || {
                let mut told = json!({});
                made(&mut told, lamp.made);
                told
            },
            |entity| entity_told(game, entity),
        );
        told["kind"] = "lamp".into();
        told["away"] = share(away);
        told
    });
    near.collect()
}

/// A short name for the window: what a person would call the thing.
pub(in crate::game) fn label(told: &Value) -> String {
    let word = |key: &str| told[key].as_str();
    let what = word("prefab")
        .or_else(|| word("asset"))
        .or_else(|| word("text"))
        .or_else(|| word("shape"))
        .or_else(|| word("what"))
        .or_else(|| word("system"))
        .or_else(|| word("kind"))
        .unwrap_or("thing");
    let mut label: String = what.chars().take(40).collect();
    if let (Some(file), Some(line)) = (told["made"]["file"].as_str(), told["made"]["line"].as_u64())
    {
        let file = file.rsplit('/').next().unwrap_or(file);
        label = format!("{label}  {file}:{line}");
    }
    label
}

/// Whether the person's pointer picks, and this event is its and not the game's.
pub(super) fn takes(game: &mut TestGame, event: &DeviceEvent) -> bool {
    let Some(link) = &mut game.dev_link else {
        return false;
    };
    if link.pointing.on().is_none() {
        return false;
    }
    match event {
        DeviceEvent::Pointer(PointerEvent::Position(at)) => {
            link.pointing.moved(pixel(at.map(f64::from)));
        }
        DeviceEvent::Pointer(PointerEvent::Button(0, true)) => link.pointing.pressed(),
        DeviceEvent::Pointer(PointerEvent::Motion(_)) => {}
        // A button that was down when the pointing began is let go in the game.
        DeviceEvent::Pointer(PointerEvent::Button(_, down)) => return *down,
        DeviceEvent::Key(crate::Key::Escape, down) => {
            if *down {
                game.point(None);
            }
        }
        #[cfg(feature = "ui")]
        DeviceEvent::Interface(event) => return takes_interface(game, event),
        _ => return false,
    }
    true
}

#[cfg(feature = "ui")]
fn takes_interface(game: &mut TestGame, event: &thrum_ui::Event<thrum_app::KeyCode>) -> bool {
    use thrum_ui::{Contact, Event};
    let link = game.dev_link.as_mut().expect("a tool is attached");
    match event {
        Event::Hover(at) | Event::Move(_, at) => link.pointing.moved(pixel(*at)),
        Event::Press {
            contact: Contact::Pointer(0) | Contact::Touch(_),
            position,
            ..
        } => {
            if let Some(at) = position {
                link.pointing.moved(pixel(*at));
            }
            link.pointing.pressed();
        }
        Event::Press {
            contact: Contact::Pointer(_),
            ..
        }
        | Event::Scroll(..) => {}
        Event::Press {
            contact: Contact::Key(thrum_app::KeyCode::Escape),
            ..
        } => game.point(None),
        _ => return false,
    }
    true
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a pointer's place, held to the picture's first pixel"
)]
fn pixel(at: [f64; 2]) -> [u32; 2] {
    at.map(|axis| axis.max(0.0) as u32)
}

impl TestGame {
    /// Give an answer to whoever asked.
    fn pointed(&mut self, question: &Question, told: crate::Result<(Value, Option<Mark>)>) {
        let Some(link) = &mut self.dev_link else {
            return;
        };
        let pixel = question.ask.pixel;
        match question.by {
            Asker::Person { pressed } => {
                // A pointer outside the picture is over nothing.
                let Ok((mut answer, mark)) = told else {
                    return;
                };
                answer["pixel"] = json!(pixel);
                let by = if pressed { By::Person } else { By::Hover };
                let mark = mark.map(|mark| Mark { by, ..mark });
                let known = link.pointing.read();
                let known = if pressed {
                    &known["chosen"]
                } else {
                    &known["under_pointer"]
                };
                // The page beside the game hears of another thing, and not of every look.
                let same = |answer: &Value| label(&answer["things"][0]);
                let news = pressed || known.is_null() || same(known) != same(&answer);
                link.pointing.found(pressed, answer.clone(), mark);
                if let Some(watcher) = link.pointing.on().filter(|_| news) {
                    link.send(&json!({
                        "id": watcher, "event": "pointed", "chosen": pressed, "answer": answer,
                    }));
                    link.flush();
                }
            }
            Asker::Tool { id, show, light } => {
                let told = told.map(|(answer, mark)| {
                    if show {
                        let mark = mark.map(|mark| Mark {
                            by: By::Agent,
                            ..mark
                        });
                        link.pointing.show(mark);
                    }
                    answer
                });
                self.answer_pixel(id, pixel, told, light);
            }
        }
    }
}

#[cfg(test)]
mod tests;
