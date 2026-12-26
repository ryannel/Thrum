//! What hangs under an object of a level file that is spawned: it is spawned with it.
//!
//! A chest's lid, the lantern on a cart and the empties between them hang in the world as they hang
//! in the file, so they go where the chest goes and end with it, and a rule turns the lid as a part
//! of the chest. The entity itself is as solid as all of them together, because a body has the one
//! shape on its own entity.

use std::{any::Any, collections::HashMap};

use thrum_core::sim::{EntityWriter, RegisteredWorldError};
use thrum_scenery::{Kind, Level, Thing, Wish};

use super::{asset, light, posed, print, print_of, stretched, unstretched};
use crate::{
    Collider3d, Data, Light3d, Model, Part, Result, Transform3d,
    data::{DataWriter, Stored, names, schema_id},
    entity::{Spawn, SpawnValue},
    prefab::Field,
    rule::access::Column,
    space3d::MAX_PARTS,
    transform::Transform,
};

/// How a thing looks to a scene that spawns it: its model as the entity has it, and where it stands.
pub(super) fn looks(thing: &Thing, level: &Level) -> (Option<Model>, Transform3d) {
    let model = match &thing.kind {
        Kind::Model { model, .. } => level.models.get(*model as usize),
        _ => None,
    };
    // A copy that is larger on every side alike is a larger entity, with everything on it.
    let model = model.map(|model| stretched(asset(model), unstretched(thing.place)));
    let pose = posed(thing.place, model.is_none() || super::alike(thing.place));
    (model, pose)
}

/// An object under one that is spawned.
#[derive(Clone)]
pub(super) struct Held {
    part: Part,
    name: String,
    world: Transform3d,
    /// Where it stands against what it hangs under.
    pose: Stored<Transform3d>,
    model: Option<Stored<Model>>,
    light: Option<Stored<Light3d>>,
    pub(super) under: Vec<Self>,
}

impl Held {
    fn new(thing: &Thing, level: &Level, above: Transform3d) -> Self {
        let (model, world) = looks(thing, level);
        let light = match &thing.kind {
            Kind::Lamp(lamp) => Some(Stored(light(lamp))),
            _ => None,
        };
        Self {
            part: Part::from_name(""),
            name: thing.name.clone(),
            world,
            pose: Stored(above.local(world)),
            model: model.map(Stored),
            light,
            under: Vec::new(),
        }
    }

    /// Hang it here by the name that a rule finds it by: the object's, without the number that
    /// Blender gives a copy unless another has that name.
    fn hang(mut self, on: &mut Vec<Self>) -> usize {
        let plain = Part::from_name(super::plain(&self.name));
        let taken = on.iter().any(|other| other.part == plain);
        let name = if taken {
            &*self.name
        } else {
            super::plain(&self.name)
        };
        names::keep(schema_id(name, &[]), name);
        self.part = Part::from_name(name);
        on.push(self);
        on.len() - 1
    }

    pub(super) fn write(&self, writer: &mut DataWriter<'_, '_>) {
        self.part.write(writer);
        self.pose.0.write(writer);
        if let Some(model) = &self.model {
            model.0.write(writer);
        }
        if let Some(light) = &self.light {
            light.0.write(writer);
        }
        (self.under.len() as u64).write(writer);
        self.under.iter().for_each(|held| held.write(writer));
    }
}

impl Spawn for Held {}

impl SpawnValue for Held {
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn fill(&self, _: &mut EntityWriter<'_>) -> std::result::Result<(), RegisteredWorldError> {
        unreachable!("it is staged with the prefab that it hangs under")
    }

    fn columns(&self, expect: &mut dyn FnMut(Column)) {
        expect(Column::of::<Transform3d>());
        expect(Column::of::<Model>());
        expect(Column::of::<Light3d>());
    }

    fn fields(&self, add: &mut dyn FnMut(&dyn Field)) {
        add(&self.pose);
        if let Some(model) = &self.model {
            add(model);
        }
        if let Some(light) = &self.light {
            add(light);
        }
    }

    fn part(&self) -> Option<Part> {
        Some(self.part)
    }

    fn children(&self, add: &mut dyn FnMut(&dyn SpawnValue) -> Result) -> Result {
        self.under.iter().try_for_each(|held| add(held))
    }
}

/// Which spawned object each object of a file belongs to, as the file is read from its start.
#[derive(Default)]
pub(super) struct Families<'l> {
    /// The last object of each name under the same others.
    known: HashMap<(&'l [String], &'l str), Way>,
}

/// The way to an object: the spawned one that it goes with, and its place under each one from there.
#[derive(Clone)]
pub(super) struct Way {
    pub(super) root: usize,
    steps: Vec<usize>,
}

impl<'l> Families<'l> {
    /// The object is spawned itself, as this one of all that are.
    pub(super) fn is_spawned(&mut self, thing: &'l Thing, root: usize) {
        let way = Way {
            root,
            steps: Vec::new(),
        };
        self.known.insert((&thing.under, &thing.name), way);
    }

    /// The nearest object above this one that goes with a spawned one, or is one.
    pub(super) fn above(&self, thing: &Thing) -> Option<Way> {
        let mut under = &thing.under[..];
        while let Some((name, rest)) = under.split_last() {
            if let Some(way) = self.known.get(&(rest, &**name)) {
                return Some(way.clone());
            }
            under = rest;
        }
        None
    }

    /// Hang the object where [`above`](Self::above) found the way to. `root` is where the entity stands,
    /// with what hangs there already.
    pub(super) fn hang(
        &mut self,
        thing: &'l Thing,
        level: &Level,
        mut above: Way,
        (root, held): (Transform3d, &mut Vec<Held>),
    ) {
        let (mut on, mut at) = (held, root);
        for &step in &above.steps {
            at = on[step].world;
            on = &mut on[step].under;
        }
        above.steps.push(Held::new(thing, level, at).hang(on));
        self.known.insert((&thing.under, &thing.name), above);
    }
}

/// Everything that a spawned object is solid by: its own model, and those under it.
#[derive(Default)]
pub(super) struct Solids(Vec<(Model, Transform3d)>);

impl Solids {
    /// Take the shape of an object that is as solid as its file wishes. `root` is where the entity
    /// stands.
    pub(super) fn take(&mut self, thing: &Thing, level: &Level, root: Transform3d) {
        let Kind::Model { solid, .. } = &thing.kind else {
            return;
        };
        let (Some(mut model), world) = looks(thing, level) else {
            return;
        };
        match solid {
            Wish::Nothing => return,
            Wish::Box => model = model.as_box(),
            Wish::AsItLooks | Wish::Unseen => {}
        }
        if !super::super::shapes::Placed::is_air(&model) {
            self.0.push((model, root.local(world)));
        }
    }

    /// One shape of them all. Where they are more parts than a body has, each is the box around it,
    /// and where those are too many the first of them is all.
    pub(super) fn collider(&self) -> Option<Collider3d> {
        let shape = |&(mut model, at): &(Model, Transform3d)| {
            model.size = model.size * at.scale;
            let Transform3d {
                position, rotation, ..
            } = at;
            let own = model.collider().turned(rotation);
            own.offset(position.x, position.y, position.z)
        };
        let [first, rest @ ..] = &self.0[..] else {
            return None;
        };
        if rest.is_empty() {
            return Some(shape(first));
        }
        let whole = |each: &dyn Fn(&(Model, Transform3d)) -> Collider3d| {
            let all: Vec<_> = self.0.iter().map(each).collect();
            let count: usize = all.iter().map(|own| own.parts().len()).sum();
            (count <= MAX_PARTS).then(|| Collider3d::compound(&all))
        };
        let boxed = |&(model, at): &(Model, Transform3d)| shape(&(model.as_box(), at));
        let found = whole(&shape).or_else(|| whole(&boxed));
        Some(found.unwrap_or_else(|| shape(first)))
    }

    /// How many objects are solid, where a body cannot have a part for each.
    pub(super) fn too_many(&self) -> Option<usize> {
        (self.0.len() > MAX_PARTS).then_some(self.0.len())
    }
}

/// One number for what hangs under an object, and for how solid it is with it.
pub(super) fn number(held: &[Held], collider: Option<&Collider3d>) -> u64 {
    let solid = collider.map_or(0, print_of);
    print(|digest| {
        digest.bytes(&solid.to_le_bytes());
        for own in held {
            own.write(&mut DataWriter::new(digest));
        }
    })
}
