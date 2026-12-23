//! World image handoff, shape comparison, and setting range clamping for live code reload.

use std::collections::BTreeMap;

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
    pub(crate) bytes: Vec<u8>,
}

/// Everything carried across a live code reload: the world image and the scene entry fallback.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct ReloadHandoff {
    pub(crate) image: ReloadImage,
    pub(crate) restart: Option<restart::Restart>,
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
        Ok(ReloadHandoff { image, restart })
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
        let mut game = self.start_with_entry(
            first,
            0,
            super::DEFAULT_HISTORY,
            &restart::Entry::Reload(handoff),
        )?;
        let outcome = game
            .reload_outcome
            .take()
            .expect("reload entry records outcome");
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
