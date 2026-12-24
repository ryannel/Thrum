//! What walkers have in mind, for the tools: everybody in words, and names to tell them apart by.

use std::{
    any::TypeId,
    collections::{BTreeMap, HashMap},
};

use serde_json::{Value, json};
use thrum_core::sim::WorldRead;

use super::{TestGame, lives};
use crate::{
    Collider3d, Entity, Error, Player, Result, Senses3d, Transform3d, Walker3d,
    walkers3d::{
        WalkersGround3d,
        words::{Around, Stage, Thing},
    },
};

/// The most minds one answer tells of.
const MOST: usize = 200;

impl TestGame {
    /// What one walker, or everybody who walks or has senses, has in mind.
    pub(super) fn dev_minds(&self, entity: Option<&str>) -> Result<Value> {
        let one = entity.map(|id| self.dev_entity(id)).transpose()?;
        let around = Around::new(self.dev_things(true), &self.authority.state.tree);
        let thinks = |thing: &&Thing| thing.walker.is_some() || thing.senses.is_some();
        let minds = around.things.iter().filter(thinks);
        let mut minds: Vec<&Thing> = minds
            .filter(|thing| one.is_none_or(|(who, _)| who == thing.who))
            .collect();
        if let (Some(id), true) = (entity, minds.is_empty()) {
            return Err(Error::invalid(
                id,
                "it has neither a Walker3d nor a Senses3d, so it has nothing in mind. Leave `entity` out for everybody who has",
            ));
        }
        let all = minds.len();
        minds.truncate(MOST);
        let stage = self.dev_stage(&around);
        let minds = minds.into_iter().map(|thing| stage.words(thing));
        let minds: Vec<Value> = minds.collect();
        Ok(json!({"minds": minds, "of": all}))
    }

    /// Whether anybody can walk or has senses in this game.
    pub(in crate::game) fn dev_has_minds(&self) -> bool {
        let mut columns = self.authority.program.columns.iter();
        let minds = [TypeId::of::<Walker3d>(), TypeId::of::<Senses3d>()];
        columns.any(|column| minds.contains(&column.type_id))
    }

    /// The world as it stands, for minds to be read in.
    pub(in crate::game) fn dev_stage<'a>(&'a self, around: &'a Around) -> Stage<'a, 'a> {
        let state = &self.authority.state;
        let rate = self.authority.program.rate();
        Stage {
            around,
            tree: &state.tree,
            level: state
                .level3d
                .view(None, crate::Num::ratio(1, u64::from(rate))),
            ground: state.resource::<WalkersGround3d>(),
            tick: self.runtime.tick(),
            rate,
        }
    }

    /// Everything with a place in the scene, each with a name of its own when they are asked for.
    pub(in crate::game) fn dev_things(&self, named: bool) -> Vec<Thing> {
        let world = self.runtime.read();
        let names = if named {
            self.dev_names(&world)
        } else {
            HashMap::new()
        };
        let tree = &self.authority.state.tree;
        let own = |who| self.get::<Transform3d>(who).ok();
        let mut things: Vec<Thing> = lives(&world)
            .filter_map(|(who, _)| {
                own(who)?;
                Some(Thing {
                    who,
                    name: names.get(&who).cloned().unwrap_or_default(),
                    at: tree.world(who, own),
                    collider: self.get::<Collider3d>(who).ok(),
                    walker: self.get::<Walker3d>(who).ok(),
                    senses: self.get::<Senses3d>(who).ok(),
                })
            })
            .collect();
        things.sort_by_key(|thing| thing.who);
        things
    }

    /// A short name for everybody: his prefab's, or else that of the component of the game's own that
    /// fewest others have, first of all one without fields, which says what he is. Where several share
    /// it they have numbers.
    fn dev_names(&self, world: &WorldRead<'_>) -> HashMap<Entity, String> {
        let program = &self.authority.program;
        let prefabs: HashMap<_, _> = program.prefabs.keys_and_names().collect();
        let own = program.columns.iter().filter(|column| {
            !column.name.starts_with("thrum") || column.type_id == TypeId::of::<Player>()
        });
        let own: Vec<_> = own.collect();
        let marks = own.iter().map(|column| (column.shape)());
        let marks: Vec<bool> = marks.map(|shape| shape == json!({})).collect();
        let mut counts = vec![0_usize; own.len()];
        let mut everybody: Vec<(Entity, Vec<usize>, Option<&str>)> = lives(world)
            .map(|(who, handle)| {
                let has = |&index: &usize| world.has_component(handle, own[index].key);
                let has: Vec<usize> = (0..own.len()).filter(has).collect();
                for &index in &has {
                    counts[index] += 1;
                }
                let prefab = self.dev_origin(world, handle);
                (who, has, prefab.and_then(|key| prefabs.get(&key).copied()))
            })
            .collect();
        everybody.sort_by_key(|(who, ..)| *who);
        let mut shared: BTreeMap<String, Vec<Entity>> = BTreeMap::new();
        for (who, has, prefab) in everybody {
            let rarest = has
                .into_iter()
                .min_by_key(|&index| (counts[index], !marks[index], index));
            let name = prefab.or_else(|| rarest.map(|index| own[index].name));
            let name = name.unwrap_or("entity");
            let last = name.rsplit("::").next().unwrap_or(name);
            shared.entry(last.to_lowercase()).or_default().push(who);
        }
        let mut names = HashMap::new();
        for (name, who) in shared {
            if let [one] = who[..] {
                names.insert(one, name);
                continue;
            }
            for (index, who) in who.into_iter().enumerate() {
                names.insert(who, format!("{name} {}", index + 1));
            }
        }
        names
    }
}
