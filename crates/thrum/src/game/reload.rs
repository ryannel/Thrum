//! World image handoff, shape comparison, and setting range clamping for live code reload.

use std::collections::BTreeMap;
#[cfg(feature = "dev")]
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thrum_core::{
    profile::{StateBytes, StateDecodeError},
    sim::{GameRuntime, RuleSetIdentity},
};

use super::{Game, TestGame, restart};
use crate::{
    Error, Result,
    data::ImageContext,
    runtime::{Authority, Resources, State},
    scene::Program,
};

pub(super) const RELOAD_IDENTITY: RuleSetIdentity =
    RuleSetIdentity(*b"THRUM-CODE-RELOAD-WORLD-IMAGE-V1");
pub(super) const IMAGE_LIMIT: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct NamedSchema {
    pub(crate) name: String,
    pub(crate) schema: u128,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ResourceShape {
    pub(crate) name: String,
    pub(crate) schema: u128,
    pub(crate) local: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SceneShape {
    pub(crate) name: String,
    pub(crate) schema: u128,
    pub(crate) phases: Vec<String>,
    pub(crate) resources: Vec<NamedSchema>,
    /// Whether the scene's rules use 3D space or a 3D level, which its image then holds.
    #[serde(default)]
    pub(crate) space3d: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PrefabShape {
    pub(crate) name: String,
    pub(crate) key: u128,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct WorldShape {
    pub(crate) capacity: usize,
    pub(crate) components: Vec<NamedSchema>,
    pub(crate) global_resources: Vec<ResourceShape>,
    pub(crate) scenes: Vec<SceneShape>,
    pub(crate) prefabs: Vec<PrefabShape>,
    pub(crate) content_records: BTreeMap<u128, String>,
    pub(crate) level_maps: BTreeMap<u128, String>,
    pub(crate) offer_types: BTreeMap<u128, String>,
}

impl WorldShape {
    pub(crate) fn from_parts(
        capacity: usize,
        program: &Program,
        global_resources: &Resources,
    ) -> Self {
        let components = program
            .columns
            .iter()
            .map(|column| NamedSchema {
                name: column.name.to_owned(),
                schema: column.schema_id(),
            })
            .collect();
        let global_resources = global_resources
            .active()
            .map(|slot| ResourceShape {
                name: slot.value.name().to_owned(),
                schema: slot.value.schema(),
                local: slot.local,
            })
            .collect();
        let scenes = (0..program.scene_plans_count())
            .map(|index| {
                let names = &program.names().0[index];
                let phases = names
                    .phase_values
                    .iter()
                    .map(|value| value.describe())
                    .collect();
                let resources = program
                    .scene_resources(index)
                    .iter()
                    .map(|value| NamedSchema {
                        name: value.name().to_owned(),
                        schema: value.schema(),
                    })
                    .collect();
                SceneShape {
                    name: program.scene_label(index).to_owned(),
                    schema: names.schema,
                    phases,
                    resources,
                    space3d: program.space3d(index).0,
                }
            })
            .collect();
        let prefabs = program
            .prefabs
            .shape_entries()
            .into_iter()
            .map(|(name, key)| PrefabShape { name, key })
            .collect();
        let content_records = program.content.record_names();
        let level_maps = program.content.tile_names.clone();
        let offer_types = program
            .image_readers
            .iter()
            .filter(|&(&(kind, _), _)| kind == crate::runtime::image::ValueKind::Offer)
            .map(|(&(_, schema), &(_, name, _))| (schema, name.to_owned()))
            .collect();
        Self {
            capacity,
            components,
            global_resources,
            scenes,
            prefabs,
            content_records,
            level_maps,
            offer_types,
        }
    }

    pub(crate) fn compare(&self, rebuilt: &Self) -> std::result::Result<(), String> {
        if self.capacity != rebuilt.capacity {
            return Err(format!(
                "world capacity changed from {} to {}",
                self.capacity, rebuilt.capacity
            ));
        }
        // A prefab declaration, or a rule's first use of 3D space, can add or remove engine-owned
        // columns such as Origin. Name what the author can change.
        if let Some(reason) = compare_prefabs(&self.prefabs, &rebuilt.prefabs) {
            return Err(reason);
        }
        if let Some(reason) = compare_space3d(&self.scenes, &rebuilt.scenes) {
            return Err(reason);
        }
        if let Some(reason) = compare_named("component", &self.components, &rebuilt.components) {
            return Err(reason);
        }
        if let Some(reason) = compare_resources(&self.global_resources, &rebuilt.global_resources) {
            return Err(reason);
        }
        if let Some(reason) = compare_scenes(&self.scenes, &rebuilt.scenes) {
            return Err(reason);
        }
        Ok(())
    }
}

fn short_name(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

fn compare_named(kind: &str, old: &[NamedSchema], new: &[NamedSchema]) -> Option<String> {
    for (index, left) in old.iter().enumerate() {
        match new.get(index) {
            Some(right) if left == right => {}
            Some(right) if left.name == right.name => {
                return Some(format!(
                    "{kind} {} changed its layout",
                    short_name(&left.name)
                ));
            }
            Some(right) => {
                return Some(format!(
                    "{kind} order changed: {} vs {}",
                    short_name(&left.name),
                    short_name(&right.name)
                ));
            }
            None => {
                return Some(format!("{kind} {} was removed", short_name(&left.name)));
            }
        }
    }
    if let Some(added) = new.get(old.len()) {
        return Some(format!("{kind} {} was added", short_name(&added.name)));
    }
    None
}

fn compare_resources(old: &[ResourceShape], new: &[ResourceShape]) -> Option<String> {
    for (index, left) in old.iter().enumerate() {
        match new.get(index) {
            Some(right) if left == right => {}
            Some(right) if left.name == right.name => {
                return Some(format!(
                    "resource {} changed its layout",
                    short_name(&left.name)
                ));
            }
            Some(right) => {
                return Some(format!(
                    "resource order changed: {} vs {}",
                    short_name(&left.name),
                    short_name(&right.name)
                ));
            }
            None => {
                return Some(format!("resource {} was removed", short_name(&left.name)));
            }
        }
    }
    if let Some(added) = new.get(old.len()) {
        return Some(format!("resource {} was added", short_name(&added.name)));
    }
    None
}

fn compare_space3d(old: &[SceneShape], new: &[SceneShape]) -> Option<String> {
    let (_, right) = old
        .iter()
        .zip(new)
        .find(|(left, right)| left.name == right.name && left.space3d != right.space3d)?;
    let uses = if right.space3d {
        "now use"
    } else {
        "no longer use"
    };
    Some(format!(
        "the rules of scene {} {uses} 3D space or a 3D level",
        short_name(&right.name)
    ))
}

fn compare_scenes(old: &[SceneShape], new: &[SceneShape]) -> Option<String> {
    for (index, left) in old.iter().enumerate() {
        match new.get(index) {
            Some(right) if left.name != right.name => {
                return Some(format!(
                    "scene {} changed to {}",
                    short_name(&left.name),
                    short_name(&right.name)
                ));
            }
            Some(right) if left.schema != right.schema => {
                return Some(format!(
                    "scene {} changed its fields",
                    short_name(&left.name)
                ));
            }
            Some(right) if left.phases != right.phases => {
                let changed_phase = right
                    .phases
                    .iter()
                    .zip(&left.phases)
                    .find_map(|(new_p, old_p)| (new_p != old_p).then_some(new_p.as_str()))
                    .or_else(|| {
                        if right.phases.len() > left.phases.len() {
                            right.phases.get(left.phases.len()).map(String::as_str)
                        } else {
                            left.phases.get(right.phases.len()).map(String::as_str)
                        }
                    })
                    .unwrap_or("phase");
                return Some(format!(
                    "phase {} changed in scene {}",
                    changed_phase,
                    short_name(&left.name)
                ));
            }
            Some(right) => {
                if let Some(reason) =
                    compare_named("scene resource", &left.resources, &right.resources)
                {
                    return Some(format!("{reason} in scene {}", short_name(&left.name)));
                }
            }
            None => {
                return Some(format!("scene {} was removed", short_name(&left.name)));
            }
        }
    }
    if let Some(added) = new.get(old.len()) {
        return Some(format!("scene {} was added", short_name(&added.name)));
    }
    None
}

fn compare_prefabs(old: &[PrefabShape], new: &[PrefabShape]) -> Option<String> {
    for (index, left) in old.iter().enumerate() {
        match new.get(index) {
            Some(right) if left == right => {}
            Some(right) => {
                return Some(format!(
                    "prefab order changed: {} vs {}",
                    left.name, right.name
                ));
            }
            None => {
                return Some(format!("prefab {} was removed", left.name));
            }
        }
    }
    if let Some(added) = new.get(old.len()) {
        return Some(format!("prefab {} was added", added.name));
    }
    None
}

/// A portable world image and shape metadata captured before a live code reload.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct ReloadImage {
    pub(crate) tick: u64,
    pub(crate) shape: WorldShape,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    solid_layouts: BTreeMap<u128, u64>,
    /// The input in the image, which rules with other actions read past. An older image has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) input: Option<crate::input::frame::carry::Part>,
    /// The lines that made what is in the image, which the world itself does not hold.
    #[cfg(feature = "dev")]
    #[serde(default, skip_serializing_if = "crate::made::Carried::is_empty")]
    pub(crate) made: crate::made::Carried,
    pub(crate) bytes: Vec<u8>,
}

/// Everything carried across a live code reload: the world image and the scene entry fallback.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct ReloadHandoff {
    pub(crate) image: ReloadImage,
    pub(crate) restart: Option<restart::Restart>,
    /// The 3D level that the standing one was last brought up to, as an image.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    level: Option<Vec<u8>>,
    /// Why there is none, when the old code's own level is refused in the world as it stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    level_refused: Option<String>,
    /// What the resources had worked out, which the new code need not do again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    made: Vec<Vec<u8>>,
    /// The controls that a tool holds, whose hand the new page or app takes over.
    #[cfg(feature = "dev")]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    held: Vec<super::dev::holds::Held>,
    /// What was set by hand of how the scenes are seen.
    #[cfg(feature = "dev")]
    #[serde(default, skip_serializing_if = "super::dev::tuned::Tuned::is_empty")]
    tuned: super::dev::tuned::Tuned,
    /// The save slots that hold something from after this tick, which the game went back to.
    #[cfg(feature = "dev")]
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    saved_later: BTreeSet<String>,
    /// The screen's clock, so that what moves by it goes on from where it was.
    #[serde(default)]
    seconds: f64,
}

impl ReloadHandoff {
    /// A world to go on from in the code that made it, and the screen's clock there.
    pub(super) const fn at(
        image: ReloadImage,
        restart: Option<restart::Restart>,
        seconds: f64,
    ) -> Self {
        Self {
            image,
            restart,
            level: None,
            level_refused: None,
            made: Vec::new(),
            #[cfg(feature = "dev")]
            held: Vec::new(),
            #[cfg(feature = "dev")]
            tuned: super::dev::tuned::Tuned::NONE,
            #[cfg(feature = "dev")]
            saved_later: BTreeSet::new(),
            seconds,
        }
    }

    #[cfg(feature = "dev")]
    pub(super) const fn at_seconds(mut self, seconds: f64) -> Self {
        self.seconds = seconds;
        self
    }

    /// The world a recorded turn starts from, for rules that may not be the recording's.
    #[cfg(feature = "dev")]
    pub(super) fn of_turn(mut image: ReloadImage, restart: Option<restart::Restart>) -> Self {
        image.made.before_reload();
        Self {
            image,
            restart: restart.map(restart::Restart::with_first_counts),
            level: None,
            level_refused: None,
            made: Vec::new(),
            held: Vec::new(),
            tuned: super::dev::tuned::Tuned::NONE,
            #[cfg(feature = "dev")]
            saved_later: BTreeSet::new(),
            seconds: 0.0,
        }
    }
}

/// One setting clamped to the nearest end of its newly declared slider range.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct SettingClamp {
    pub(crate) key: String,
    pub(crate) old_value: f32,
    pub(crate) new_value: f32,
    pub(crate) shared: bool,
}

impl SettingClamp {
    pub(crate) fn diagnostic(&self) -> String {
        format!(
            "setting '{}' clamped from {} to {} to fit its new range",
            self.key, self.old_value, self.new_value
        )
    }
}

/// Result of starting a rebuilt game from a live code reload handoff.
pub(crate) struct ReloadOutcome {
    pub(crate) kept_world: bool,
    pub(crate) diagnostic: Option<String>,
    pub(crate) restart_warning: Option<String>,
    pub(crate) setting_clamps: Vec<SettingClamp>,
}

fn solid_layouts(state: &State, program: &Program) -> BTreeMap<u128, u64> {
    state
        .level
        .solid_layouts(program.level(state.scene).0, &program.content)
}

fn check_layouts(
    image: &ReloadImage,
    state: &State,
    program: &Program,
) -> std::result::Result<(), StateDecodeError> {
    if !image.solid_layouts.is_empty() {
        let layouts = solid_layouts(state, program);
        for (key, hash) in &image.solid_layouts {
            if layouts.get(key) != Some(hash) {
                let name = image
                    .shape
                    .level_maps
                    .get(key)
                    .map_or("unknown map", String::as_str);
                crate::data::record_image_issue(format!("map '{name}' changed its solid layout"));
                return Err(StateDecodeError::Invalid);
            }
        }
    }
    Ok(())
}

pub(super) fn restore_reload_image(
    runtime: &mut GameRuntime<Authority>,
    authority: &Authority,
    capacity: usize,
    image: &ReloadImage,
) -> std::result::Result<State, String> {
    let context = ImageContext {
        content: std::sync::Arc::clone(&authority.program.content),
        library_set: authority.program.library_set,
        record_names: image.shape.content_records.clone(),
        map_names: image.shape.level_maps.clone(),
        offer_types: image.shape.offer_types.clone(),
        issue: None,
    };
    let input = &authority.program.input;
    let other_actions = image.input.as_ref().filter(|part| !part.fits(input));
    let (decoded, issue) = crate::data::with_image_context(context, || {
        crate::library::with_set(authority.program.library_set, || {
            runtime.restore_world_image_with(
                RELOAD_IDENTITY,
                &image.bytes,
                IMAGE_LIMIT,
                |tick, reader| {
                    if tick != image.tick {
                        return Err(StateDecodeError::Invalid);
                    }
                    let state = State::read_image(
                        reader,
                        &authority.program,
                        &authority.state,
                        tick,
                        capacity,
                        other_actions,
                    )?;
                    // Reject before the runtime commits the decoded image.
                    check_layouts(image, &state, &authority.program)?;
                    Ok(state)
                },
            )
        })
    });
    let state = decoded.map_err(|error| issue.unwrap_or_else(|| error.to_string()))?;
    let world = runtime.read();
    let cap_u32 = u32::try_from(capacity).map_err(|_| "invalid world capacity".to_owned())?;
    let bad_entity = (0..cap_u32)
        .filter_map(|slot| world.live_at_slot(slot))
        .any(|slot| slot.stable_id().0 == 0 || slot.stable_id().0 > state.next_entity);
    if bad_entity {
        return Err("an entity exceeds the image identity counter".to_owned());
    }
    for entry in state.roster.iter() {
        if entry
            .character
            .is_some_and(|entity| runtime.handle(entity.stable()).is_none())
        {
            return Err("roster character is not in the world".to_owned());
        }
    }
    for entity in state
        .tree
        .attached_entities()
        .chain(state.tree.hidden_entities())
    {
        if runtime.handle(entity.stable()).is_none()
            || state
                .tree
                .parent(entity)
                .is_some_and(|parent| runtime.handle(parent.stable()).is_none())
        {
            return Err("an entity family references a missing entity".to_owned());
        }
    }
    Ok(state)
}

impl TestGame {
    pub(crate) fn world_shape(&self) -> WorldShape {
        WorldShape::from_parts(
            self.capacity,
            &self.authority.program,
            &self.global_resources,
        )
    }

    pub(crate) fn take_reload_handoff(&self) -> Result<ReloadHandoff> {
        #[cfg(feature = "multiplayer")]
        if self.match_screen.is_some() {
            return Err(Error::refused(
                "T0312",
                "code reload",
                "code reload is refused in a match; every machine must run the same rules",
                "Leave the match or restart the host and players to iterate on multiplayer rules.",
            ));
        }
        #[cfg(all(feature = "dev", feature = "multiplayer"))]
        if !matches!(self.dev_access, super::dev::Access::Solo) {
            return Err(Error::refused(
                "T0312",
                "code reload",
                "code reload is refused in a match; every machine must run the same rules",
                "Leave the match or restart the host and players to iterate on multiplayer rules.",
            ));
        }
        let image = self.world_image("code reload")?;
        let restart = restart::Restart::record_struct(self);
        Ok(ReloadHandoff {
            image,
            restart,
            level: None,
            level_refused: None,
            made: self.authority.state.resources.hand_over(&self.level3d()),
            #[cfg(feature = "dev")]
            held: self.held_by_the_tool(),
            #[cfg(feature = "dev")]
            tuned: self.tuned.clone(),
            #[cfg(feature = "dev")]
            saved_later: self.storage.saved_later(),
            seconds: self.screen.seconds_f64,
        })
    }

    /// The handoff for other code of the same game, which the level that stands is brought up to.
    #[cfg(feature = "dev")]
    pub(crate) fn take_code_handoff(&mut self) -> Result<ReloadHandoff> {
        let mut handoff = self.take_content_handoff()?;
        handoff.image.made.before_reload();
        Ok(handoff)
    }

    /// The same for the code that runs now, after an edit of the game's data alone.
    #[cfg(feature = "dev")]
    pub(crate) fn take_content_handoff(&mut self) -> Result<ReloadHandoff> {
        let mut handoff = self.take_reload_handoff()?;
        let entry = self.authority.state.scene_entry;
        let behind = self.level_behind.clone().filter(|(at, _)| *at == entry);
        if let Some((_, level)) = behind {
            handoff.level = Some(level);
            return Ok(handoff);
        }
        match self.entry_level() {
            Ok(level) => {
                handoff.level = level.and_then(|level| {
                    let mut bytes = StateBytes::new(IMAGE_LIMIT);
                    bytes.record(|sink| level.write_image(&mut crate::data::DataWriter::new(sink)));
                    bytes.into_bytes()
                });
            }
            Err(error) if self.authority.state.level3d.recipe.used() => {
                handoff.level_refused = Some(error.to_string());
            }
            Err(_) => {}
        }
        Ok(handoff)
    }

    /// The 3D level this code makes when the running scene is entered in the world as it stands.
    /// None when the scene has none.
    #[cfg(feature = "dev")]
    fn entry_level(&mut self) -> Result<Option<crate::level3d::Recipe>> {
        if !self.authority.state.space3d {
            return Ok(None);
        }
        let built = std::sync::Arc::default();
        let refused = self.edit(crate::runtime::Operation::Level(std::sync::Arc::clone(
            &built,
        )));
        debug_assert!(refused.is_err(), "building a level changes nothing");
        let built = built.lock().expect("built level").take();
        if built.is_none() {
            refused?;
        }
        Ok(built)
    }

    /// Change the level that stands as far as the new code makes another one. What play has put in
    /// or taken out stays so. When the new level is refused, the next save is compared with
    /// `before` again, as the one that stands is still that.
    #[cfg(feature = "dev")]
    fn follow_level(&mut self, before: Vec<u8>) -> Result {
        let followed = self.bring_level_up(&before);
        if followed.is_err() {
            self.level_behind = Some((self.authority.state.scene_entry, before));
        }
        followed
    }

    #[cfg(feature = "dev")]
    fn bring_level_up(&mut self, before: &[u8]) -> Result {
        let before = thrum_core::profile::StateReader::new(before, IMAGE_LIMIT)
            .and_then(|mut reader| crate::level3d::Recipe::read_image(&mut reader, usize::MAX));
        let (Ok(before), Some(after)) = (before, self.entry_level()?) else {
            return Ok(());
        };
        let standing = &self.authority.state.level3d.recipe;
        let Some(level) = standing.brought_up(&before, &after) else {
            return Ok(());
        };
        let limit = self.authority.program.level(self.authority.state.scene).1;
        if level.piece_count() > limit {
            return Err(crate::level3d::full(limit, "piece slots"));
        }
        self.run(move |mut standing: crate::LevelMut3d<'_>| standing.become_level(level.clone()))?;
        self.initial_image = Some(self.world_image("code reload")?);
        if self.initial_digest.is_some() {
            self.initial_digest = Some(self.digest());
        }
        Ok(())
    }

    /// The committed world as a portable image, the root a reload or a test's change starts a
    /// recording from.
    pub(crate) fn world_image(&self, subject: &str) -> Result<ReloadImage> {
        let shape = self.world_shape();
        let mut buffer = StateBytes::new(IMAGE_LIMIT);
        self.runtime
            .write_world_image_with(RELOAD_IDENTITY, &mut buffer, |sink| {
                self.authority.state.write_image(sink);
            })
            .map_err(|why| Error::invalid(subject, why.to_string()))?;
        let bytes = buffer
            .into_bytes()
            .ok_or_else(|| Error::invalid(subject, "world image exceeds the size limit"))?;
        Ok(ReloadImage {
            tick: self.runtime.tick(),
            shape,
            solid_layouts: solid_layouts(&self.authority.state, &self.authority.program),
            input: Some(crate::input::frame::carry::Part::of(
                &self.authority.state.input,
                &self.authority.state.roster,
            )),
            #[cfg(feature = "dev")]
            made: {
                let pool = self.candidate.edit_pool.lock();
                let makers = &pool.expect("structural edit pool").makers;
                let lives = |entity: crate::Entity| self.runtime.handle(entity.stable()).is_some();
                crate::made::Carried::of(&self.authority.state, makers, lives)
            },
            bytes,
        })
    }

    /// Capture a portable reload handoff JSON string from this running game.
    ///
    /// ```
    /// let game = thrum::Game::new("Room").scene(|_: &mut thrum::Scene| {}).test().unwrap();
    /// assert!(game.__take_reload_handoff().is_ok());
    /// ```
    ///
    /// # Errors
    /// The game is in a match or the world image cannot be written.
    #[doc(hidden)]
    pub fn __take_reload_handoff(&self) -> Result<String> {
        let handoff = self.take_reload_handoff()?;
        serde_json::to_string(&handoff)
            .map_err(|error| Error::invalid("code reload", error.to_string()))
    }

    pub(crate) fn clamp_settings_after_reload(&mut self) -> Result<Vec<SettingClamp>> {
        let (_panel, clamps) = self.settings_panel_clamping(true)?;
        for clamp in &clamps {
            if clamp.shared {
                self.queue_clamped_shared_setting(&clamp.key, clamp.new_value)?;
            } else {
                self.apply_clamped_local_setting(&clamp.key, clamp.new_value)?;
            }
        }
        Ok(clamps)
    }
}

impl super::TestSetup {
    /// Start this test setup from a serialized reload handoff JSON string.
    ///
    /// ```
    /// let old = thrum::Game::new("Room").scene(|_: &mut thrum::Scene| {}).test().unwrap();
    /// let handoff = old.__take_reload_handoff().unwrap();
    /// let (_, kept, _, _, _) = thrum::Game::new("Room")
    ///     .scene(|_: &mut thrum::Scene| {})
    ///     .test_setup()
    ///     .__start_for_reload(&handoff)
    ///     .unwrap();
    /// assert!(kept);
    /// ```
    ///
    /// # Errors
    /// The handoff JSON is malformed or the game fails startup validation.
    #[doc(hidden)]
    #[expect(
        clippy::type_complexity,
        reason = "internal reload test harness tuple avoids exposing extra public SDK types"
    )]
    pub fn __start_for_reload(
        self,
        handoff_json: &str,
    ) -> Result<(TestGame, bool, Option<String>, Option<String>, Vec<String>)> {
        self.game.__start_for_reload(handoff_json)
    }

    /// Replay an in-memory recording with this test setup's content fixtures.
    ///
    /// ```
    /// fn replay(setup: thrum::TestSetup, run: thrum::Recording) -> thrum::Result<thrum::TestGame> {
    ///     setup.__play_run(run)
    /// }
    /// ```
    ///
    /// # Errors
    /// Replay refused the recording.
    #[doc(hidden)]
    pub fn __play_run(self, run: super::Recording) -> Result<TestGame> {
        self.game.play_run(run)
    }
}

impl Game {
    /// Start this game from a serialized reload handoff JSON string, returning the game,
    /// whether the world image was kept, any refusal diagnostic, any scene fallback warning,
    /// and any setting range clamp diagnostics.
    ///
    /// ```
    /// let old = thrum::Game::new("Room").scene(|_: &mut thrum::Scene| {}).test().unwrap();
    /// let handoff = old.__take_reload_handoff().unwrap();
    /// let (_, kept, _, _, _) = thrum::Game::new("Room")
    ///     .scene(|_: &mut thrum::Scene| {})
    ///     .__start_for_reload(&handoff)
    ///     .unwrap();
    /// assert!(kept);
    /// ```
    ///
    /// # Errors
    /// The handoff JSON is malformed or the game fails startup validation.
    #[doc(hidden)]
    #[expect(
        clippy::type_complexity,
        reason = "internal reload test harness tuple avoids exposing extra public SDK types"
    )]
    pub fn __start_for_reload(
        self,
        handoff_json: &str,
    ) -> Result<(TestGame, bool, Option<String>, Option<String>, Vec<String>)> {
        let handoff: ReloadHandoff = serde_json::from_str(handoff_json)
            .map_err(|error| Error::invalid("code reload", error.to_string()))?;
        let (game, outcome) = self.start_for_reload(handoff)?;
        let clamps = outcome
            .setting_clamps
            .iter()
            .map(SettingClamp::diagnostic)
            .collect();
        Ok((
            game,
            outcome.kept_world,
            outcome.diagnostic,
            outcome.restart_warning,
            clamps,
        ))
    }

    pub(crate) fn start_for_reload(
        self,
        handoff: ReloadHandoff,
    ) -> Result<(TestGame, ReloadOutcome)> {
        let first = (self.first)();
        let mut handoff = handoff;
        let seconds = handoff.seconds;
        crate::walkers3d::take_over(std::mem::take(&mut handoff.made));
        #[cfg(feature = "dev")]
        let (level, refused) = (handoff.level.take(), handoff.level_refused.take());
        #[cfg(feature = "dev")]
        let held = std::mem::take(&mut handoff.held);
        #[cfg(feature = "dev")]
        let tuned = std::mem::take(&mut handoff.tuned);
        #[cfg(feature = "dev")]
        let saved_later = std::mem::take(&mut handoff.saved_later);
        let mut game = self.start_with_entry(
            first,
            0,
            super::DEFAULT_HISTORY,
            &restart::Entry::Reload(Box::new(handoff)),
        )?;
        #[cfg_attr(
            not(feature = "dev"),
            expect(unused_mut, reason = "the tools note a level")
        )]
        let mut outcome = game
            .reload_outcome
            .take()
            .expect("reload entry records outcome");
        #[cfg(feature = "dev")]
        {
            game.tuned = tuned;
        }
        if outcome.kept_world {
            game.screen.set_clock(seconds);
            #[cfg(feature = "dev")]
            {
                game.held_before = held;
                game.storage.go_on_with(saved_later, &game.authority.state);
            }
        }
        #[cfg(feature = "dev")]
        if outcome.kept_world {
            let refused = level.map_or(refused, |level| {
                game.follow_level(level)
                    .err()
                    .map(|error| error.to_string())
            });
            if let Some(refused) = refused {
                outcome.restart_warning = Some(format!("the level stands as it was: {refused}"));
            }
        }
        Ok((game, outcome))
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    #[test]
    fn a_first_or_last_use_of_3d_space_is_named() -> Result {
        fn still(_: Query<'_, &Transform3d>) {}
        fn look(space: Space3d<'_>) {
            let _near = space.within(Vec3::ZERO, 1).count();
        }
        let yard = |looks: bool| {
            Game::new("Yard").scene(move |scene: &mut Scene| {
                scene.rules(still);
                if looks {
                    scene.rules(look);
                }
            })
        };
        for (before, says) in [
            (false, "now use 3D space"),
            (true, "no longer use 3D space"),
        ] {
            let handoff = yard(before).test()?.take_reload_handoff()?;
            let (_, outcome) = yard(!before).start_for_reload(handoff)?;
            assert!(!outcome.kept_world);
            let why = outcome.diagnostic.unwrap_or_default();
            assert!(why.contains(says), "{why}");
        }
        Ok(())
    }

    #[test]
    fn removing_the_last_prefab_names_the_game_declaration() -> Result {
        let after = Game::new("Harbour")
            .scene(|_: &mut Scene| {})
            .test()?
            .world_shape();
        // These disappear together. Origin is an internal column introduced
        // by the first prefab, absent from the game's own source.
        let mut before = after.clone();
        before.components.push(super::NamedSchema {
            name: "thrum::prefab::Origin".into(),
            schema: 1,
        });
        before.prefabs.push(super::PrefabShape {
            name: "buoy".into(),
            key: 2,
        });
        assert_eq!(
            before.compare(&after),
            Err("prefab buoy was removed".into())
        );
        Ok(())
    }
}

#[cfg(all(test, feature = "dev"))]
mod known_tests;

#[cfg(all(test, feature = "dev"))]
mod level_tests {
    use crate::prelude::*;

    const SOLID: Layer = Layer::new("solid");

    /// A yard of three posts, and then as many more as `heights` has.
    fn yard(color: Color, heights: &'static [i32]) -> Game {
        Game::new("Yard").scene(move |scene: &mut Scene| {
            scene.camera(Camera3d::default());
            scene.ground(Ground::flat().on(SOLID));
            scene.on_enter(
                move |mut level: LevelMut3d<'_>, mut entities: Entities<'_>| {
                    for (x, height) in (0..).zip(heights) {
                        let post = Model::cuboid(1, *height, 1).standing().material(color);
                        level.add(post, vec3(x * 4, 0, 0), SOLID);
                    }
                    entities.spawn((Transform3d::at(0, 5, 0),));
                },
            );
        })
    }

    #[test]
    fn a_saved_level_shows_in_the_world_that_goes_on() -> Result {
        let mut game = yard(Color::WHITE, &[1, 2, 3]).test()?;
        game.step_ticks(5)?;
        // Play takes the middle post out and puts a wall in.
        let pieces: Vec<_> = game
            .authority
            .state
            .level3d
            .drawn()
            .map(|(id, _)| id)
            .collect();
        let middle = pieces[1];
        game.run(move |mut level: LevelMut3d<'_>| {
            assert!(level.remove(middle));
            level.add(Model::cuboid(1, 9, 1).standing(), vec3(0, 0, 8), SOLID);
        })?;

        let digest = game.digest();
        let handoff = game.take_code_handoff()?;
        assert_eq!(game.digest(), digest, "the running world is as it was");
        let (again, _) = yard(Color::WHITE, &[1, 2, 3]).start_for_reload(handoff.clone())?;
        assert_eq!(again.digest(), digest, "the same code changes nothing");

        let (mut next, outcome) = yard(Color::RED, &[4, 2, 3, 6]).start_for_reload(handoff)?;
        assert!(outcome.kept_world && outcome.restart_warning.is_none());
        assert_eq!(
            (next.runtime.tick(), next.count::<With<Transform3d>>()),
            (game.runtime.tick(), 1)
        );
        let height = |game: &crate::TestGame, x: i32, z: i32| game.level3d().ground_height(x, z);
        assert_eq!(
            height(&next, 0, 0),
            Some(num(4.0)),
            "the first post is higher"
        );
        assert_eq!(
            height(&next, 4, 0),
            Some(Num::ZERO),
            "the middle one is still out"
        );
        assert_eq!(height(&next, 8, 0), Some(num(3.0)));
        assert_eq!(height(&next, 12, 0), Some(num(6.0)), "a new one stands");
        assert_eq!(height(&next, 0, 8), Some(num(9.0)), "and what play put in");
        let shown: Vec<_> = next.authority.state.level3d.drawn().collect();
        let red = |index: usize| {
            matches!(shown[index].1, crate::level3d::Drawn::Model(model, _)
                if model.material == Color::RED.into())
        };
        assert_eq!([0, 1, 2, 3].map(red), [true, true, false, true]);
        assert_eq!(
            shown[0].0, pieces[0],
            "a rule's handle still names its piece"
        );
        next.step()?;

        // A save whose level is refused changes nothing and says so. The one that puts it right is
        // compared with the level that stands.
        let digest = next.digest();
        let mut standing = next;
        for (heights, code) in [(&[4, 2, 0, 6][..], "T0609"), (&[1; 300][..], "T0607")] {
            let handoff = standing.take_code_handoff()?;
            let (bad, outcome) = yard(Color::BLUE, heights).start_for_reload(handoff)?;
            let said = outcome.restart_warning.unwrap_or_default();
            assert!(outcome.kept_world && said.contains(code), "{said:?}");
            assert_eq!(bad.digest(), digest);
            standing = bad;
        }
        let handoff = standing.take_code_handoff()?;
        let (mut next, outcome) = yard(Color::RED, &[5, 2, 3, 6]).start_for_reload(handoff)?;
        assert!(outcome.restart_warning.is_none());
        assert_eq!(height(&next, 0, 0), Some(num(5.0)));
        assert_eq!(height(&next, 4, 0), Some(Num::ZERO));

        // The next save starts from the level that stands now.
        let handoff = next.take_code_handoff()?;
        let (last, _) = yard(Color::RED, &[4, 2]).start_for_reload(handoff)?;
        assert_eq!(height(&last, 8, 0), Some(Num::ZERO));
        assert_eq!(height(&last, 0, 8), Some(num(9.0)));
        Ok(())
    }

    #[test]
    fn a_piece_changes_after_others_were_put_in_before_it() -> Result {
        /// Balls up in the air, and then two posts.
        fn posts(color: Color, balls: i32) -> Game {
            Game::new("Yard").scene(move |scene: &mut Scene| {
                scene.camera(Camera3d::default());
                scene.on_enter(move |mut level: LevelMut3d<'_>| {
                    for x in 0..balls {
                        level.place(Model::sphere(1), vec3(x, 9, 0));
                    }
                    for x in 0..2 {
                        level.add(
                            Model::cuboid(1, 2, 1).material(color),
                            vec3(x * 4, 0, 0),
                            SOLID,
                        );
                    }
                });
            })
        }
        let mut game = posts(Color::WHITE, 0).test()?;
        for (color, balls) in [(Color::WHITE, 5), (Color::RED, 0), (Color::RED, 1)] {
            let handoff = game.take_code_handoff()?;
            game = posts(color, balls).start_for_reload(handoff)?.0;
            let solids = |game: &crate::TestGame| {
                let level = &game.authority.state.level3d;
                let drawn = level.drawn().map(|(_, drawn)| format!("{drawn:?}"));
                let mut drawn: Vec<_> = drawn.collect();
                drawn.sort();
                drawn
            };
            assert_eq!(solids(&game), solids(&posts(color, balls).test()?));
        }
        Ok(())
    }

    #[test]
    fn a_saved_level_leaves_one_that_a_rule_has_loaded_alone() -> Result {
        let mut game = yard(Color::WHITE, &[1, 2]).test()?;
        game.run(|mut level: LevelMut3d<'_>| {
            level.clear();
            level.add(Model::cuboid(1, 9, 1).standing(), vec3(0, 0, 8), SOLID);
        })?;
        let digest = game.digest();
        let handoff = game.take_code_handoff()?;
        let (next, _) = yard(Color::WHITE, &[1, 2, 3]).start_for_reload(handoff)?;
        assert_eq!(next.digest(), digest);
        Ok(())
    }
}
