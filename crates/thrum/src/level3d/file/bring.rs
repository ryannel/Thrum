//! The rule that holds a world to what its level file says.
//!
//! It runs as the scene is entered, and again in the first tick after the file changed: after a save
//! while the game runs, or when a world was kept by a game with an older file. What the file changed
//! is changed, and nothing else: a door that play took out stays out, and a guard who walked away is
//! where he walked to.

use std::{collections::HashMap, sync::Arc};

use super::{Given, Held, LevelAsset, Objects, Plan, Spawned};
use crate::{
    Collider3d, Component, Entities, Entity, Level3d, LevelMut3d, LevelPiece, Light3d, Mark, Model,
    Query, Result, Transform3d,
    data::Stored,
    entity::{Spawn, SpawnValue},
    level3d::{Feel, Piece, Solid},
    prefab::{Field, SpawnPatches, SpawnSpec},
    rule::access::Column,
};
use thrum_core::sim::{EntityWriter, RegisteredWorldError};

/// Which object of a level file an entity was spawned for.
#[derive(Component)]
pub(crate) struct Standing {
    pub(crate) object: u64,
}

/// Which object of a level file a piece is, and one number for the piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FromFile {
    pub(crate) object: u64,
    pub(crate) print: u64,
}

/// An object as a world last took it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Taken {
    pub(crate) object: u64,
    /// Whether it was spawned, and is no piece.
    pub(crate) spawned: bool,
    pub(crate) place: u64,
    pub(crate) rest: u64,
}

/// What a world last took from a level file.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Known {
    pub(crate) level: LevelAsset,
    /// One number for all of it.
    pub(crate) print: u64,
    pub(crate) marks: Vec<(Mark, Transform3d)>,
    /// By their numbers, in order.
    pub(crate) objects: Vec<Taken>,
}

impl Known {
    fn of(plan: &Plan, objects: &Objects) -> Self {
        let parts = objects.parts.iter().map(|part| Taken {
            object: part.from.object,
            spawned: false,
            place: 0,
            rest: part.from.print,
        });
        let spawned = objects.spawned.iter().map(|own| Taken {
            object: own.object,
            spawned: true,
            place: own.place,
            rest: own.rest,
        });
        let mut all: Vec<_> = parts.chain(spawned).collect();
        all.sort_unstable_by_key(|taken| taken.object);
        Self {
            level: plan.level,
            print: objects.print,
            marks: objects.marks.clone(),
            objects: all,
        }
    }

    fn get(&self, object: u64) -> Option<&Taken> {
        let at = self.objects.binary_search_by_key(&object, |own| own.object);
        at.ok().map(|at| &self.objects[at])
    }
}

/// Whether the world has what the file says now.
pub(crate) fn stands(plan: &Plan, level: &Level3d<'_>) -> bool {
    let known = level.recipe.files().find(|known| known.level == plan.level);
    known.is_some_and(|known| known.print == plan.print())
}

/// Hold the world to the file.
pub(crate) fn bring_in(
    plan: &Plan,
    level: &mut LevelMut3d<'_>,
    entities: &mut Entities<'_>,
    standing: &Query<'_, (Entity, &Standing)>,
) {
    let objects = plan.objects();
    let recipe = level.recipe();
    let known = recipe
        .pieces
        .iter()
        .position(|piece| matches!(&piece.solid, Solid::File(known) if known.level == plan.level));
    let next = Arc::new(Known::of(plan, &objects));
    let before = if let Some(at) = known {
        let solid = &mut recipe.pieces[at].solid;
        let Solid::File(before) = std::mem::replace(solid, Solid::File(next)) else {
            unreachable!("a level file's own piece");
        };
        before
    } else {
        recipe.next += 1;
        recipe.pieces.push(Piece {
            id: LevelPiece(recipe.next),
            solid: Solid::File(next),
            made: plan.made,
            feel: Feel::default(),
            from: None,
        });
        Arc::new(Known {
            level: plan.level,
            print: 0,
            marks: Vec::new(),
            objects: Vec::new(),
        })
    };
    let was = |object: u64, spawned: bool| {
        let taken = before.get(object);
        taken.filter(|taken| taken.spawned == spawned)
    };
    let parts: HashMap<_, _> = objects
        .parts
        .iter()
        .map(|part| (part.from.object, part))
        .collect();
    recipe.pieces.retain_mut(|piece| {
        let Some(from) = piece.from else {
            return true;
        };
        if before.get(from.object).is_none() {
            // It is another file's.
            return true;
        }
        let Some(part) = parts.get(&from.object) else {
            return false;
        };
        if part.from != from {
            piece.solid.clone_from(&part.solid);
            (piece.feel, piece.from) = (part.feel, Some(part.from));
        }
        true
    });
    for part in &objects.parts {
        if was(part.from.object, false).is_none() {
            recipe.next += 1;
            recipe.pieces.push(Piece {
                id: LevelPiece(recipe.next),
                solid: part.solid.clone(),
                made: plan.made,
                feel: part.feel,
                from: Some(part.from),
            });
        }
    }
    let (pieces, limit) = (recipe.pieces.len(), level.limit);
    if pieces > limit {
        level.full("piece slots");
        return;
    }
    let spawned: HashMap<_, _> = objects
        .spawned
        .iter()
        .map(|own| (own.object, own))
        .collect();
    let mut again = Vec::new();
    for (entity, standing) in standing {
        let Some(taken) = was(standing.object, true) else {
            continue;
        };
        match spawned.get(&standing.object) {
            None => _ = entities.despawn(entity),
            Some(own) if own.rest != taken.rest => {
                entities.despawn(entity);
                again.push(*own);
            }
            Some(own) if own.place != taken.place => entities.insert(entity, own.pose),
            Some(_) => {}
        }
    }
    let new = objects.spawned.iter();
    let new = new.filter(|own| was(own.object, true).is_none());
    for own in new.chain(again) {
        let spec = own.prefab.spec();
        let lacks = Lacks {
            model: !entities.gives::<Model>(&spec),
            light: !entities.gives::<Light3d>(&spec),
            collider: !entities.gives::<Collider3d>(&spec),
        };
        entities.spawn(Arrival::of(plan, own, &lacks));
    }
}

/// An object that comes into the world as its prefab, where the file has it.
struct Arrival {
    spec: SpawnSpec,
    pose: Stored<Transform3d>,
    standing: Stored<Standing>,
    model: Option<Stored<Model>>,
    light: Option<Stored<Light3d>>,
    collider: Option<Stored<Collider3d>>,
    held: Vec<Held>,
    given: Vec<Given>,
}

/// What a prefab does not say, so that the file does.
struct Lacks {
    model: bool,
    light: bool,
    collider: bool,
}

impl Arrival {
    fn of(plan: &Plan, own: &Spawned, lacks: &Lacks) -> Self {
        let says = plan.says();
        let given = own.values.iter().flat_map(|(name, value)| {
            let takers = says
                .properties
                .iter()
                .filter(move |taker| taker.name == *name);
            takers.map(|taker| (taker.tweak)(value))
        });
        Self {
            spec: own.prefab.spec(),
            pose: Stored(own.pose),
            standing: Stored(Standing { object: own.object }),
            model: own.model.filter(|_| lacks.model).map(Stored),
            light: own.light.filter(|_| lacks.light).map(Stored),
            collider: own.collider.filter(|_| lacks.collider).map(Stored),
            held: own.held.clone(),
            given: given.collect(),
        }
    }
}

impl Spawn for Arrival {}

impl SpawnValue for Arrival {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn fill(&self, _: &mut EntityWriter<'_>) -> std::result::Result<(), RegisteredWorldError> {
        unreachable!("prefab spawn is resolved before landing")
    }

    fn columns(&self, expect: &mut dyn FnMut(Column)) {
        expect(Column::of::<Transform3d>());
        expect(Column::of::<Standing>());
        expect(Column::of::<Model>());
        expect(Column::of::<Light3d>());
        expect(Column::of::<Collider3d>());
    }

    fn fields(&self, add: &mut dyn FnMut(&dyn Field)) {
        add(&self.pose);
        add(&self.standing);
        if let Some(model) = &self.model {
            add(model);
        }
        if let Some(light) = &self.light {
            add(light);
        }
        if let Some(collider) = &self.collider {
            add(collider);
        }
    }

    fn prefab(&self) -> Option<&SpawnSpec> {
        Some(&self.spec)
    }

    fn patch(&self, builder: &mut dyn SpawnPatches) -> Result {
        builder.set(&self.pose)?;
        builder.set(&self.standing)?;
        if let Some(model) = &self.model {
            builder.set(model)?;
        }
        if let Some(light) = &self.light {
            builder.set(light)?;
        }
        if let Some(collider) = &self.collider {
            builder.set(collider)?;
        }
        self.given
            .iter()
            .try_for_each(|given| builder.tweak(&**given))
    }

    fn children(&self, add: &mut dyn FnMut(&dyn SpawnValue) -> Result) -> Result {
        self.held.iter().try_for_each(|held| add(held))
    }
}
