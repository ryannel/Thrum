//! What a game sends, keeps or describes and nothing in it reads.
//!
//! Each is right in some games: an event for a rule not written yet, a resource that only a test
//! looks at. So `thrum check` tells the maker and refuses nothing.

use std::{
    any::TypeId,
    collections::{BTreeMap, BTreeSet},
};

use crate::{
    frame::NeedKind,
    rule::access::{Kind, Parameter, Signature},
};

use super::{
    super::{Definition, SceneNames},
    named, short, signatures,
};

/// What a game describes outside its scenes.
#[derive(Default)]
pub(crate) struct Kept {
    /// The resources of the whole game, by name.
    pub(crate) resources: Vec<(TypeId, &'static str)>,
    /// The settings a rule reads.
    pub(crate) settings: Vec<(TypeId, &'static str)>,
    /// The settings of one screen.
    pub(crate) local_settings: Vec<(TypeId, &'static str)>,
    /// What saves read.
    pub(crate) captures: Vec<Signature>,
    /// Kinds of value that a save slot keeps, which the slot itself reads.
    pub(crate) saved: Vec<TypeId>,
    /// Whether a lobby takes its players between scenes.
    pub(crate) lobby: bool,
}

/// Every name some rule or frame function sends or reads, with who first does.
#[derive(Default)]
struct Used {
    sent: BTreeMap<TypeId, &'static str>,
    heard: BTreeMap<TypeId, (&'static str, &'static str)>,
    offered: BTreeMap<TypeId, &'static str>,
    shown: BTreeSet<TypeId>,
    read: BTreeSet<TypeId>,
}

impl Used {
    /// What one scene's rules, conditions, tiles and frame functions send and read.
    fn scene(&mut self, scene: &Definition) {
        for (rule, signature) in super::rules_and_signatures(scene) {
            self.rule(rule, signature);
        }
        for glyph in scene.tiles.callbacks() {
            let spawn = glyph.invoke.lock().expect("glyph callback");
            self.rule(spawn.name, &spawn.signature);
        }
        self.frames(scene);
    }

    fn rule(&mut self, rule: &'static str, signature: &Signature) {
        for parameter in &signature.0 {
            match parameter {
                Parameter::Exclusive(_, access) => match access.kind {
                    Kind::EventWriter => {
                        self.sent.entry(access.id).or_insert(access.name);
                    }
                    Kind::Resource => {
                        self.read.insert(access.id);
                    }
                    Kind::Writer => {}
                },
                Parameter::Events(_, id, name) => {
                    self.heard.entry(*id).or_insert((name, rule));
                }
                _ => {}
            }
        }
        for (kind, _, id, name, _) in &signature.2 {
            if *kind == crate::runtime::image::ValueKind::Offer {
                self.offered.entry(*id).or_insert(name);
            }
        }
    }

    fn frames(&mut self, scene: &Definition) {
        for frame in &scene.frames {
            for need in &frame.needs {
                match need.kind {
                    NeedKind::Event => {
                        self.heard.entry(need.id).or_insert((need.name, frame.name));
                    }
                    NeedKind::Offer => {
                        self.shown.insert(need.id);
                    }
                    NeedKind::Resource => {
                        self.read.insert(need.id);
                    }
                    NeedKind::Phase | NeedKind::Flat | NeedKind::Deep => {}
                }
            }
        }
    }
}

/// Whether some rule or frame function of a scene takes a resource.
pub(super) fn reads(scene: &Definition, resource: TypeId) -> bool {
    let mut used = Used::default();
    used.scene(scene);
    used.read.contains(&resource)
}

/// Whether the SDK owns a type, which its own code sends and reads.
fn own(name: &str) -> bool {
    name.starts_with("thrum::")
}

/// Say what nothing in the game reads.
pub(crate) fn notes(scenes: &[&(SceneNames, Definition)], kept: &Kept) -> Vec<String> {
    let mut used = Used::default();
    for (_, scene) in scenes {
        used.scene(scene);
    }
    for signature in &kept.captures {
        used.rule("a save", signature);
    }
    let mut notes = Vec::new();
    events(scenes, &used, &mut notes);
    for (id, name) in &used.offered {
        if !own(name) && !used.shown.contains(id) {
            let name = short(name);
            notes.push(format!(
                "offers of {name} are opened, and no frame function shows them to a player. Take MyOffer<{name}> in one."
            ));
        }
    }
    let provided = scenes.iter().flat_map(|(_, scene)| &scene.resources);
    let provided = provided.map(|value| (value.id(), value.name()));
    let mut told = BTreeSet::new();
    for (id, name) in kept.resources.iter().copied().chain(provided) {
        let setting = kept.settings.iter().any(|(known, _)| *known == id);
        if !own(name)
            && !setting
            && !kept.saved.contains(&id)
            && !used.read.contains(&id)
            && told.insert(id)
        {
            let name = short(name);
            notes.push(format!(
                "resource {name} is provided, and no rule or frame function reads it. Read it with Res<{name}>, or take it out."
            ));
        }
    }
    for (id, name) in &kept.settings {
        if !own(name) && !used.read.contains(id) {
            let name = short(name);
            notes.push(format!(
                "setting {name} is registered, and no rule or frame function reads it. Read it with Res<{name}>, or take it out."
            ));
        }
    }
    for (id, name) in &kept.local_settings {
        let mut frames = scenes.iter().flat_map(|(_, scene)| &scene.frames);
        if !own(name) && !frames.any(|frame| frame.takes_screen(*id)) {
            let name = short(name);
            notes.push(format!(
                "setting {name} is registered, and no frame function reads it. Read it with Screen<{name}>, or take it out."
            ));
        }
    }
    pictures(scenes, &mut notes);
    if !kept.lobby {
        unreached(scenes, &mut notes);
    }
    notes
}

fn events(scenes: &[&(SceneNames, Definition)], used: &Used, notes: &mut Vec<String>) {
    for (id, name) in &used.sent {
        if !own(name) && !used.heard.contains_key(id) {
            let name = short(name);
            notes.push(format!(
                "event {name} is sent, and no rule or frame function reads it. Read it with Events<{name}>, or take it out."
            ));
        }
    }
    for (id, (name, reader)) in &used.heard {
        if !own(name) && !used.sent.contains_key(id) {
            let name = short(name);
            notes.push(format!(
                "{reader} reads event {name}, and no rule sends it. Send it with Emit<{name}>, or take it out."
            ));
        }
    }
    for (contact, settings, module) in [
        (
            TypeId::of::<crate::Contact2d>(),
            TypeId::of::<crate::Physics2d>(),
            "physics",
        ),
        (
            TypeId::of::<crate::Contact3d>(),
            TypeId::of::<crate::Physics3d>(),
            "physics3d",
        ),
    ] {
        for (_, scene) in scenes {
            let mut here = Used::default();
            here.scene(scene);
            if let Some((name, reader)) = here.heard.get(&contact)
                && !crate::physics::steps(scene, settings)
            {
                notes.push(format!(
                    "{reader} reads {}, and {} never moves bodies, so there are none. Add {module}::step to scene.rules(..).",
                    short(name),
                    named(scene.label)
                ));
            }
        }
    }
}

/// Say which screen values change a picture that no scene of the game has. One frame function may
/// serve a lit scene and an unlit one, so it is enough that one of them reads the value.
fn pictures(scenes: &[&(SceneNames, Definition)], notes: &mut Vec<String>) {
    let lit = scenes.iter().any(|(_, scene)| scene.lighting.is_some());
    let shaded = scenes.iter().any(|(_, scene)| scene.shader.is_some());
    for (used, kind, name, problem, add) in [
        (
            lit,
            TypeId::of::<crate::Lighting2d>(),
            "Lighting2d",
            "no scene of the game is lit",
            "scene.lighting(Lighting2d::ambient(..))",
        ),
        (
            shaded,
            TypeId::of::<crate::ShaderInputs>(),
            "ShaderInputs",
            "no scene of the game has a shader",
            "scene.shader(..)",
        ),
    ] {
        let mut frames = scenes.iter().flat_map(|(_, scene)| &scene.frames);
        if !used && let Some(frame) = frames.find(|frame| frame.takes_screen(kind)) {
            notes.push(format!(
                "{} takes Screen<{name}>, and {problem}, so it changes nothing. Add {add} to the scene.",
                frame.name
            ));
        }
    }
}

/// Say which scenes nothing can enter, in a game whose screens go from one scene to another. One
/// that never does opens each with `thrum run --scene Boss`, or in a test.
fn unreached(scenes: &[&(SceneNames, Definition)], notes: &mut Vec<String>) {
    let goes = scenes.iter().any(|(_, scene)| {
        signatures(scene).any(|signature| {
            signature.0.iter().any(|parameter| {
                matches!(parameter, Parameter::Exclusive(_, access)
                    if access.id == TypeId::of::<super::super::SceneRequests>())
            })
        })
    });
    let screens_go = scenes.iter().any(|(_, scene)| !scene.accepts.is_empty());
    if goes || !screens_go {
        return;
    }
    for (names, scene) in scenes.iter().skip(1) {
        let accepted = scenes
            .iter()
            .any(|(_, from)| from.accepts.contains_key(&names.id));
        if !accepted {
            let name = short(scene.label);
            notes.push(format!(
                "scene {name} is never entered: no scene accepts it, and no rule takes Scenes to go there. Say scene.accepts::<{name}>() in the scene whose screen asks for it, or go there from a rule with scenes.go_to(..)."
            ));
        }
    }
}

/// Refuse a scene that says it accepts one the game doesn't have.
pub(crate) fn accepted(scenes: &[(SceneNames, Definition)]) -> crate::Result {
    for (_, scene) in scenes {
        for (id, name) in &scene.accepts {
            if !scenes.iter().any(|(names, _)| names.id == *id) {
                return Err(crate::Error::refused(
                    "T0305",
                    named(scene.label),
                    format!(
                        "the scene accepts {}, and that scene was never registered",
                        short(name)
                    ),
                    "Add its description with Game::scene(..).",
                ));
            }
        }
    }
    Ok(())
}
