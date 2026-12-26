use std::{
    any::{Any, TypeId},
    collections::HashMap,
    sync::{Arc, Mutex},
};

use thrum_core::{
    Handle, StableId,
    profile::{Digest, StateEncode},
    sim::{Edit, EditWriter, SystemId, TickGame, WorldRead},
};

use crate::{
    Data, Entity, Event, PhaseClock, Result, Tick, data::DataWriter, names::type_name,
    time::PhaseTicks,
};

pub(crate) mod image;

pub(crate) trait Value: Send + Sync {
    fn id(&self) -> TypeId;
    fn describe(&self) -> String;
    #[cfg(feature = "dev")]
    fn read_fields(&self) -> crate::dev::FieldValue;
    #[cfg(feature = "dev")]
    fn shape(&self) -> crate::dev::FieldValue;
    #[cfg(feature = "dev")]
    fn read_field(&self, field: &[String]) -> Result<crate::dev::FieldValue>;
    #[cfg(feature = "dev")]
    fn edit_field(&mut self, field: &[String], value: &crate::dev::FieldValue) -> Result;
    fn schema(&self) -> u128;
    /// The identity a recording gives the value, which outlives an edited comment.
    fn saved(&self) -> u128;
    fn name(&self) -> &'static str;
    fn any(&self) -> &dyn Any;
    fn any_mut(&mut self) -> &mut dyn Any;
    fn copy_box(&self) -> Box<dyn Value>;
    fn read_image_value(
        &self,
        reader: &mut thrum_core::profile::StateReader<'_>,
        content: &crate::content::Catalog,
        library_set: usize,
        owner: Option<String>,
    ) -> std::result::Result<Box<dyn Value>, thrum_core::profile::StateDecodeError>;
    fn copy_to(&self, target: &mut dyn Value);
    fn encode_value(&self, digest: &mut Digest<'_>);
    fn visit_content_ids(&self, visit: &mut dyn FnMut(TypeId, u128));
    fn equals(&self, other: &dyn Value) -> bool;
    fn update_players(&mut self, players: crate::Players<'_>, new_tick: bool);
    fn level3d_changed(&mut self, before: &crate::Level3d<'_>, after: &crate::Level3d<'_>);
    fn hand_over(&self, level: &crate::Level3d<'_>) -> Vec<Vec<u8>>;
}

impl<T: Data> Value for T {
    fn id(&self) -> TypeId {
        TypeId::of::<T>()
    }
    fn describe(&self) -> String {
        format!("{self:?}")
    }
    #[cfg(feature = "dev")]
    fn read_fields(&self) -> crate::dev::FieldValue {
        self.dev_read()
    }
    #[cfg(feature = "dev")]
    fn shape(&self) -> crate::dev::FieldValue {
        T::dev_shape()
    }
    #[cfg(feature = "dev")]
    fn read_field(&self, field: &[String]) -> Result<crate::dev::FieldValue> {
        self.dev_field(field)
    }
    #[cfg(feature = "dev")]
    fn edit_field(&mut self, field: &[String], value: &crate::dev::FieldValue) -> Result {
        self.dev_edit(field, value)
    }
    fn schema(&self) -> u128 {
        T::SCHEMA_ID
    }
    fn saved(&self) -> u128 {
        T::SAVED_ID
    }
    fn name(&self) -> &'static str {
        type_name::<T>()
    }
    fn any(&self) -> &dyn Any {
        self
    }
    fn any_mut(&mut self) -> &mut dyn Any {
        self
    }
    fn copy_box(&self) -> Box<dyn Value> {
        Box::new(self.clone())
    }
    fn read_image_value(
        &self,
        reader: &mut thrum_core::profile::StateReader<'_>,
        content: &crate::content::Catalog,
        library_set: usize,
        owner: Option<String>,
    ) -> std::result::Result<Box<dyn Value>, thrum_core::profile::StateDecodeError> {
        use thrum_core::profile::StateDecodeError;
        reader.charge_allocation(size_of::<T>())?;
        let value = T::read(&mut crate::data::DataReader::checking_for(
            reader,
            content,
            library_set,
            owner,
        ))
        .map_err(|_| StateDecodeError::Invalid)?;
        Ok(Box::new(value))
    }
    fn copy_to(&self, target: &mut dyn Value) {
        target
            .any_mut()
            .downcast_mut::<T>()
            .expect("same resource type")
            .clone_from(self);
    }
    fn equals(&self, other: &dyn Value) -> bool {
        other
            .any()
            .downcast_ref::<T>()
            .is_some_and(|other| self.same_encoding(other))
    }
    fn update_players(&mut self, players: crate::Players<'_>, new_tick: bool) {
        Data::update_players(self, players, new_tick);
    }
    fn level3d_changed(&mut self, before: &crate::Level3d<'_>, after: &crate::Level3d<'_>) {
        Data::level3d_changed(self, before, after);
    }
    fn hand_over(&self, level: &crate::Level3d<'_>) -> Vec<Vec<u8>> {
        Data::hand_over(self, level)
    }
    fn encode_value(&self, digest: &mut Digest<'_>) {
        self.write(&mut DataWriter::new(digest));
    }
    fn visit_content_ids(&self, visit: &mut dyn FnMut(TypeId, u128)) {
        self.write(&mut DataWriter::visiting_content_ids(
            &mut Digest::default(),
            visit,
        ));
    }
}

impl StateEncode for dyn Value + '_ {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.encode_value(digest);
    }
}

pub(crate) fn check_value(value: &dyn Value) -> Result {
    if value.is_finite() {
        Ok(())
    } else {
        Err(crate::Error::refused(
            "T0308",
            value.name(),
            "the value contains a non-finite Num",
            "Supply a finite world value.",
        ))
    }
}

pub(crate) type DecodeValue =
    fn(&[u8], &crate::content::Catalog) -> std::result::Result<ValueRef, String>;

pub(crate) type ValueRef = Arc<dyn Value>;

#[derive(Default)]
pub(crate) struct ValuePool(HashMap<TypeId, SceneValues>);

#[derive(Default)]
struct SceneValues {
    entries: Vec<ValueRef>,
    next: usize,
}

impl ValuePool {
    pub(crate) fn store<T: Data>(&mut self, value: T) -> ValueRef {
        let pool = self.0.entry(TypeId::of::<T>()).or_default();
        for _ in 0..pool.entries.len() {
            let index = pool.next;
            pool.next = (index + 1) % pool.entries.len();
            let entry = &mut pool.entries[index];
            if let Some(stored) = Arc::get_mut(entry) {
                *stored
                    .any_mut()
                    .downcast_mut::<T>()
                    .expect("typed scene value pool") = value;
                return Arc::clone(entry);
            }
        }
        let value: ValueRef = Arc::new(value);
        pool.entries.push(Arc::clone(&value));
        value
    }
}

pub(crate) struct ResourceSlot {
    pub(crate) value: Box<dyn Value>,
    pub(crate) local: bool,
    active: bool,
}

#[derive(Default)]
pub(crate) struct Resources(Vec<ResourceSlot>);

impl Clone for Resources {
    fn clone(&self) -> Self {
        let mut result = Self::default();
        result.clone_from(self);
        result
    }

    fn clone_from(&mut self, source: &Self) {
        for slot in &mut self.0 {
            slot.active = false;
        }
        for slot in source.active() {
            self.install(slot.value.as_ref(), slot.local);
        }
    }
}

impl Resources {
    pub(crate) fn update_players(&mut self, roster: &crate::player::Roster, new_tick: bool) {
        for slot in &mut self.0 {
            if slot.active {
                slot.value.update_players(crate::Players(roster), new_tick);
            }
        }
    }

    /// Tell the resources that follow the 3D level what a rule has done to it.
    pub(crate) fn level3d_changed(
        &mut self,
        before: &crate::Level3d<'_>,
        after: &crate::Level3d<'_>,
    ) {
        for slot in self.0.iter_mut().filter(|slot| slot.active) {
            slot.value.level3d_changed(before, after);
        }
    }

    /// What a reload of the code hands over besides the world.
    pub(crate) fn hand_over(&self, level: &crate::Level3d<'_>) -> Vec<Vec<u8>> {
        let active = self.active();
        active
            .flat_map(|slot| slot.value.hand_over(level))
            .collect()
    }

    pub(crate) fn active(&self) -> impl Iterator<Item = &ResourceSlot> {
        self.0.iter().filter(|slot| slot.active)
    }

    #[cfg(any(feature = "dev", feature = "multiplayer"))]
    pub(crate) fn value(&self, kind: TypeId) -> Option<&dyn Value> {
        self.active()
            .find(|slot| slot.value.id() == kind)
            .map(|slot| slot.value.as_ref())
    }

    pub(crate) fn get<T: Data>(&self) -> Option<&T> {
        self.active()
            .find_map(|slot| slot.value.any().downcast_ref())
    }

    pub(crate) fn get_mut<T: Data>(&mut self) -> Option<&mut T> {
        self.0
            .iter_mut()
            .filter(|slot| slot.active)
            .find_map(|slot| slot.value.any_mut().downcast_mut())
    }

    pub(crate) fn replace<T: Data>(&mut self, value: T) {
        if let Some(current) = self
            .0
            .iter_mut()
            .filter(|slot| slot.active)
            .find_map(|slot| slot.value.any_mut().downcast_mut::<T>())
        {
            *current = value;
        }
    }

    pub(crate) fn admit_setting(&mut self, value: &dyn Value) -> Result {
        let slot = self
            .0
            .iter_mut()
            .find(|slot| slot.active && slot.value.id() == value.id())
            .ok_or_else(|| crate::Error::invalid(value.name(), "shared setting is not active"))?;
        value.copy_to(slot.value.as_mut());
        Ok(())
    }

    pub(crate) fn install(&mut self, value: &dyn Value, local: bool) {
        if let Some(slot) = self
            .0
            .iter_mut()
            .find(|slot| slot.value.id() == value.id() && slot.local == local)
        {
            value.copy_to(slot.value.as_mut());
            slot.active = true;
        } else {
            self.0.push(ResourceSlot {
                value: value.copy_box(),
                local,
                active: true,
            });
            self.0
                .sort_unstable_by_key(|slot| (slot.value.name(), !slot.local));
        }
    }

    pub(crate) fn types(&self) -> Vec<TypeId> {
        self.active().map(|slot| slot.value.id()).collect()
    }

    pub(crate) fn remove_scene(&mut self) {
        for slot in &mut self.0 {
            slot.active &= !slot.local;
        }
    }

    fn encode(&self, digest: &mut Digest<'_>) {
        (self.active().count() as u64).encode(digest);
        for slot in self.active() {
            (slot.value.name().len() as u64).encode(digest);
            digest.bytes(slot.value.name().as_bytes());
            slot.local.encode(digest);
            slot.value.encode_value(digest);
        }
    }
}

impl PartialEq for Resources {
    fn eq(&self, other: &Self) -> bool {
        let mut other = other.active();
        self.active().all(|slot| {
            other
                .next()
                .is_some_and(|rhs| slot.local == rhs.local && slot.value.equals(rhs.value.as_ref()))
        }) && other.next().is_none()
    }
}

trait EventsBuffer: Send + Sync {
    #[cfg(feature = "dev")]
    fn read_new(&self, from: usize) -> Vec<serde_json::Value>;
    #[cfg(feature = "sound")]
    fn name(&self) -> &'static str;
    fn len(&self) -> usize;
    fn clear(&mut self);
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn append(&mut self, other: &mut dyn EventsBuffer);
    fn copy_from(&mut self, other: &dyn EventsBuffer, skip: usize);
    fn select(&self, keep: &mut dyn FnMut(usize) -> bool) -> Box<dyn EventsBuffer>;
    #[cfg(feature = "multiplayer")]
    fn mark(&self, index: usize, who: &dyn Fn(Entity) -> u128) -> u64;
    fn clone_box(&self, skip: usize) -> Box<dyn EventsBuffer>;
}

impl<E: Event> EventsBuffer for Vec<E> {
    #[cfg(feature = "dev")]
    fn read_new(&self, from: usize) -> Vec<serde_json::Value> {
        self.iter().skip(from).map(Data::dev_read).collect()
    }
    #[cfg(feature = "sound")]
    fn name(&self) -> &'static str {
        type_name::<E>()
    }
    fn len(&self) -> usize {
        self.len()
    }
    fn clear(&mut self) {
        self.clear();
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
    fn copy_from(&mut self, other: &dyn EventsBuffer, skip: usize) {
        let events = other
            .as_any()
            .downcast_ref::<Self>()
            .expect("same event type");
        events[skip..].clone_into(self);
    }
    fn select(&self, keep: &mut dyn FnMut(usize) -> bool) -> Box<dyn EventsBuffer> {
        Box::new(
            self.iter()
                .enumerate()
                .filter(|(index, _)| keep(*index))
                .map(|(_, event)| event.clone())
                .collect::<Vec<_>>(),
        )
    }
    #[cfg(feature = "multiplayer")]
    fn mark(&self, index: usize, who: &dyn Fn(Entity) -> u128) -> u64 {
        let mut digest = Digest::default();
        let mut writer = DataWriter::new(&mut digest);
        writer.who = Some(who);
        self[index].write(&mut writer);
        digest.finish()
    }
    fn clone_box(&self, skip: usize) -> Box<dyn EventsBuffer> {
        Box::new(self[skip..].to_vec())
    }
    fn append(&mut self, other: &mut dyn EventsBuffer) {
        self.append(
            other
                .as_any_mut()
                .downcast_mut::<Self>()
                .expect("same event type"),
        );
    }
}

#[derive(Default)]
pub(crate) struct EventBuffers(Vec<(TypeId, Box<dyn EventsBuffer>)>);

impl EventBuffers {
    #[cfg(feature = "dev")]
    pub(crate) fn emitted(&self, kind: TypeId, from: usize) -> Vec<serde_json::Value> {
        self.0
            .iter()
            .find(|(id, _)| *id == kind)
            .map_or_else(Vec::new, |(_, e)| e.read_new(from))
    }
    /// The events to keep, asked of each by its type and its place in that type's buffer.
    pub(crate) fn select(&self, mut keep: impl FnMut(TypeId, usize) -> bool) -> Self {
        Self(
            self.0
                .iter()
                .map(|(kind, events)| (*kind, events.select(&mut |index| keep(*kind, index))))
                .collect(),
        )
    }

    /// Who and what one event is of, without its measures: where, how fast, how much. `who` says what an entity in it
    /// is called.
    #[cfg(feature = "multiplayer")]
    pub(crate) fn mark(&self, kind: TypeId, index: usize, who: &dyn Fn(Entity) -> u128) -> u64 {
        let events = self.0.iter().find(|(id, _)| *id == kind);
        events.map_or(0, |(_, events)| events.mark(index, who))
    }

    pub(crate) fn lengths(&self) -> impl Iterator<Item = (TypeId, usize)> + '_ {
        self.0.iter().map(|(kind, events)| (*kind, events.len()))
    }

    /// Each type that has a buffer, its name and how many events are in it.
    #[cfg(feature = "sound")]
    pub(crate) fn named(&self) -> impl Iterator<Item = (TypeId, &'static str, usize)> + '_ {
        let all = self.0.iter();
        all.map(|(kind, events)| (*kind, events.name(), events.len()))
    }

    pub(crate) fn copy_events(&mut self, source: &Self, skip: impl Fn(TypeId) -> usize) {
        for (kind, target) in &mut self.0 {
            if let Some((_, events)) = source.0.iter().find(|(source, _)| source == kind) {
                target.copy_from(events.as_ref(), skip(*kind));
            } else {
                target.clear();
            }
        }
        for (kind, events) in &source.0 {
            let skip = skip(*kind);
            if events.len() > skip && !self.0.iter().any(|(target, _)| target == kind) {
                self.0.push((*kind, events.clone_box(skip)));
            }
        }
    }

    pub(crate) fn read<E: Event>(&self) -> &[E] {
        self.0
            .iter()
            .find(|(id, _)| *id == TypeId::of::<E>())
            .and_then(|(_, events)| events.as_any().downcast_ref::<Vec<E>>())
            .map_or(&[], Vec::as_slice)
    }

    pub(crate) fn extend<E: Event>(&mut self, events: impl Iterator<Item = E>) {
        let id = TypeId::of::<E>();
        if let Some((_, buffer)) = self.0.iter_mut().find(|(known, _)| *known == id) {
            buffer
                .as_any_mut()
                .downcast_mut::<Vec<E>>()
                .expect("typed event buffer")
                .extend(events);
        } else {
            self.0.push((id, Box::new(events.collect::<Vec<E>>())));
        }
    }

    pub(crate) fn collect(&mut self, source: &mut Self) {
        let mut index = 0;
        while index < source.0.len() {
            let type_id = source.0[index].0;
            if let Some((_, buffer)) = self.0.iter_mut().find(|(id, _)| *id == type_id) {
                buffer.append(source.0[index].1.as_mut());
                index += 1;
            } else {
                self.0.push(source.0.swap_remove(index));
            }
        }
    }

    pub(crate) fn take<E: Event>(&mut self) -> Vec<E> {
        self.0
            .iter_mut()
            .find(|(id, _)| *id == TypeId::of::<E>())
            .and_then(|(_, buffer)| buffer.as_any_mut().downcast_mut::<Vec<E>>())
            .map_or_else(Vec::new, |buffer| {
                let mut events = Vec::with_capacity(buffer.len());
                events.append(buffer);
                events
            })
    }

    pub(crate) fn discard_prefix<E: Event>(&mut self, count: usize) {
        if count != 0
            && let Some(events) = self
                .0
                .iter_mut()
                .find_map(|(_, buffer)| buffer.as_any_mut().downcast_mut::<Vec<E>>())
        {
            events.drain(..count);
        }
    }

    pub(crate) fn clear(&mut self) {
        for (_, buffer) in &mut self.0 {
            buffer.clear();
        }
    }
}

#[derive(Clone)]
pub(crate) enum Transition {
    Scene(usize, ValueRef),
    Phase(usize),
}

impl PartialEq for Transition {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Scene(index, value), Self::Scene(rhs, other)) => {
                index == rhs && value.equals(other.as_ref())
            }
            (Self::Phase(index), Self::Phase(rhs)) => index == rhs,
            _ => false,
        }
    }
}

impl Transition {
    fn encode(&self, digest: &mut Digest<'_>) {
        match self {
            Self::Scene(index, value) => {
                0_u8.encode(digest);
                (*index as u64).encode(digest);
                value.encode_value(digest);
            }
            Self::Phase(index) => {
                1_u8.encode(digest);
                (*index as u64).encode(digest);
            }
        }
    }
}

#[derive(Clone)]
pub(crate) struct SceneValue(pub(crate) ValueRef);

impl PartialEq for SceneValue {
    fn eq(&self, other: &Self) -> bool {
        self.0.equals(other.0.as_ref())
    }
}

/// What one admitted pause request says: its sender's own part of the pause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PauseAsk {
    /// The switch `Pause`, `TestGame::pause` and the dev link work.
    Switch(bool),
    /// The sender's pausing modal holds, or has let go.
    Hold(bool),
}

/// One pause request with the player it is admitted for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PauseRequest {
    pub(crate) player: crate::Player,
    pub(crate) ask: PauseAsk,
}

impl PauseRequest {
    /// How a trace names this request.
    #[cfg_attr(
        not(all(
            feature = "dev",
            feature = "ui",
            any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
        )),
        expect(dead_code, reason = "only input traces name requests")
    )]
    pub(crate) fn describe(self) -> String {
        let ask = match self.ask {
            PauseAsk::Switch(true) => "switch on",
            PauseAsk::Switch(false) => "switch off",
            PauseAsk::Hold(true) => "modal holds",
            PauseAsk::Hold(false) => "modal lets go",
        };
        format!("{ask} by player {}", self.player.index())
    }
}

#[derive(Clone, Default, PartialEq)]
pub(crate) struct PauseState {
    pub(crate) game_tick: u64,
    /// Who turned the switch on, while it is on.
    pub(crate) by: Option<crate::Player>,
    /// Each player whose pausing modal is open, in the order they took hold.
    pub(crate) holds: Vec<crate::Player>,
    pub(crate) waiting_joins: Vec<crate::Player>,
    /// The ticks still to stand still for a blow, after this one.
    pub(crate) still: u16,
    /// This tick stood still for a blow.
    pub(crate) stood: bool,
}

impl PauseState {
    /// Whether the rules wait in this tick, for a pause or for a blow.
    pub(crate) fn waits(&self) -> bool {
        self.on() || self.stood
    }

    /// Begin a tick that nobody paused: it stands still while any of a blow's ticks are left.
    pub(crate) fn begin_tick(&mut self) {
        self.stood = self.still > 0;
        self.still = self.still.saturating_sub(1);
    }

    /// Whether the switch is on or any player holds.
    pub(crate) fn on(&self) -> bool {
        self.by.is_some() || !self.holds.is_empty()
    }

    /// Who turned the switch on, or else the player whose modal has held longest.
    pub(crate) fn who(&self) -> Option<crate::Player> {
        self.by.or_else(|| self.holds.first().copied())
    }

    /// Who the screen sees holding the game. `tool` is where the game's own switch would be while
    /// a tool has the switch.
    pub(crate) fn shown(&self, tool: Option<bool>) -> Option<crate::Player> {
        match tool {
            None => self.who(),
            Some(true) => Some(crate::Player::FIRST),
            Some(false) => self.holds.first().copied(),
        }
    }

    /// Apply one admitted request to the record as it stands. A request that
    /// says what the record already says changes nothing.
    pub(crate) fn apply(&mut self, request: PauseRequest) {
        match request.ask {
            PauseAsk::Switch(true) => {
                self.by.get_or_insert(request.player);
            }
            PauseAsk::Switch(false) => self.by = None,
            PauseAsk::Hold(true) => {
                if !self.holds.contains(&request.player) {
                    self.holds.push(request.player);
                }
            }
            PauseAsk::Hold(false) => self.release(request.player),
        }
    }

    /// End a player's hold without its screen.
    pub(crate) fn release(&mut self, player: crate::Player) {
        self.holds.retain(|holder| *holder != player);
    }
}

#[derive(Default, PartialEq)]
pub(crate) struct State {
    pub(crate) restoring: Option<Arc<crate::game::save::Assembly>>,
    pub(crate) entry_counts: Option<crate::game::restart::EntryCounts>,
    pub(crate) resources: Resources,
    pub(crate) scene_value: Option<SceneValue>,
    pub(crate) scene: usize,
    pub(crate) space_cell: Option<crate::CellSize>,
    pub(crate) level: Arc<crate::level::Recipe>,
    pub(crate) level_built: crate::level::Derived,
    /// The scene's rules read colliders in space or edit a 3D level.
    pub(crate) space3d: bool,
    pub(crate) level3d: crate::level3d::Held,
    pub(crate) scene_entered: u64,
    // The scene entry count scopes offer identities and presentation state.
    // Several entries can happen at the same game tick.
    pub(crate) scene_entry: u64,
    pub(crate) phase: Option<usize>,
    pub(crate) phase_clock: PhaseTicks,
    /// What the air has done since the game's first weather. It outlives scenes.
    pub(crate) air: Option<crate::weather::Air>,
    pub(crate) presentation: bool,
    pub(crate) cuts: Vec<Entity>,
    pub(crate) pause: Option<PauseState>,
    pub(crate) commands: Vec<crate::input::command::Message>,
    pub(crate) offers: crate::input::offer::Book,
    pub(crate) held: Option<Transition>,
    pub(crate) next_entity: u128,
    pub(crate) tree: Arc<crate::entity::family::Tree>,
    /// The tree before the last commit, when that commit changed it. A page's previous transforms
    /// are relative to its parents.
    pub(crate) tree_before: Option<Arc<crate::entity::family::Tree>>,
    pub(crate) seed: u64,
    pub(crate) random_runs: Vec<(&'static str, u64)>,
    pub(crate) roster: crate::player::Roster,
    pub(crate) input: crate::input::frame::Maps,
    pub(crate) away: crate::Away,
    pub(crate) entry_characters: Vec<crate::CharacterSpawned>,
}

impl Clone for State {
    fn clone(&self) -> Self {
        let mut state = Self::default();
        state.clone_from(self);
        state
    }

    fn clone_from(&mut self, source: &Self) {
        self.restoring.clone_from(&source.restoring);
        self.resources.clone_from(&source.resources);
        self.scene_value.clone_from(&source.scene_value);
        self.scene = source.scene;
        self.space_cell = source.space_cell;
        self.level.clone_from(&source.level);
        self.level_built.clone_from(&source.level_built);
        self.space3d = source.space3d;
        self.level3d.clone_from(&source.level3d);
        self.scene_entered = source.scene_entered;
        self.scene_entry = source.scene_entry;
        self.entry_counts = source.entry_counts;
        self.phase = source.phase;
        self.phase_clock = source.phase_clock;
        self.air = source.air;
        self.presentation = source.presentation;
        self.cuts.clone_from(&source.cuts);
        self.pause.clone_from(&source.pause);
        self.commands.clone_from(&source.commands);
        self.offers.clone_from(&source.offers);
        self.held.clone_from(&source.held);
        self.next_entity = source.next_entity;
        self.tree.clone_from(&source.tree);
        self.tree_before.clone_from(&source.tree_before);
        self.seed = source.seed;
        self.random_runs.clone_from(&source.random_runs);
        self.roster.clone_from(&source.roster);
        self.input.clone_from(&source.input);
        self.away = source.away;
        self.entry_characters.clone_from(&source.entry_characters);
    }
}

impl Candidate {
    /// Put back the switch and holds a dev step set aside to run its tick.
    #[cfg(feature = "dev")]
    pub(crate) fn restore_stepped_pause(&mut self) {
        if let Some(pause) = &mut self.state.pause {
            let (by, holds) = self.stepped_pause.take().unwrap_or_default();
            pause.by = by.or(holds.is_empty().then_some(crate::Player::FIRST));
            pause.holds = holds;
        }
    }
}

impl State {
    /// What was attached to what before the last commit.
    pub(crate) fn tree_before(&self) -> &Arc<crate::entity::family::Tree> {
        self.tree_before.as_ref().unwrap_or(&self.tree)
    }

    /// Whether the switch or a modal holds the game. The game's clock, its devices, its menus and
    /// the sounds on entities stand still with it.
    pub(crate) fn paused(&self) -> bool {
        self.pause.as_ref().is_some_and(PauseState::on)
    }

    /// Whether the rules wait in this tick, for a pause or for a blow. What the rules moved, and
    /// every clock of theirs, stands still.
    pub(crate) fn rules_wait(&self) -> bool {
        self.pause.as_ref().is_some_and(PauseState::waits)
    }

    /// Whether the rules will wait in the next tick, unless somebody asks for something else.
    pub(crate) fn rules_wait_next(&self) -> bool {
        self.pause
            .as_ref()
            .is_some_and(|pause| pause.on() || pause.still > 0)
    }

    /// Stand still for a blow, from the next tick on. The longest wins.
    pub(crate) fn stand_still(&mut self, ticks: u16, committed: u64) {
        if ticks == 0 {
            return;
        }
        let game_tick = self.tick_number(committed);
        let pause = self.pause.get_or_insert_with(|| PauseState {
            game_tick,
            ..PauseState::default()
        });
        pause.still = pause.still.max(ticks);
    }

    /// How far a picture is on its way through this tick. Nothing moved in one that stood still for
    /// a blow, so its pictures are all of its end.
    pub(crate) fn way_through(&self, alpha: f32) -> f32 {
        if self.pause.as_ref().is_some_and(|pause| pause.stood) {
            1.0
        } else {
            alpha
        }
    }

    /// Whether the game would be paused once these requests are applied.
    pub(crate) fn paused_after(&self, requests: &[PauseRequest]) -> bool {
        if requests.is_empty() {
            return self.paused();
        }
        let mut pause = self.pause.clone().unwrap_or_default();
        for request in requests {
            pause.apply(*request);
        }
        pause.on()
    }

    /// Whether the world's record holds the pause for this player's modal.
    pub(crate) fn holds_pause(&self, player: crate::Player) -> bool {
        self.pause
            .as_ref()
            .is_some_and(|pause| pause.holds.contains(&player))
    }

    pub(crate) fn tick_number(&self, committed: u64) -> u64 {
        self.pause
            .as_ref()
            .map_or(committed, |pause| pause.game_tick)
    }

    /// The game's clock as a picture of this committed tick shows it.
    pub(crate) fn shown_tick(&self, committed: u64, rate: u32) -> Tick {
        Tick {
            number: crate::TickNumber(self.tick_number(committed)),
            rate,
            scene_entered: crate::TickNumber(self.scene_entered),
            phase_time: self.phase_clock.time(rate),
        }
    }

    pub(crate) fn resource<T: Data>(&self) -> Option<&T> {
        self.scene_value
            .as_ref()
            .and_then(|scene| scene.0.any().downcast_ref())
            .or_else(|| self.resources.get::<T>())
    }

    #[cfg(feature = "dev")]
    pub(crate) fn dev_resources(&self) -> impl Iterator<Item = (&dyn Value, bool)> {
        let scene = self.scene_value.as_ref().map(|scene| scene.0.as_ref());
        scene
            .into_iter()
            .map(|value| (value, true))
            .chain(self.resources.active().filter_map(move |slot| {
                let value = slot.value.as_ref();
                scene
                    .is_none_or(|scene| scene.id() != value.id())
                    .then_some((value, false))
            }))
    }

    #[cfg(feature = "dev")]
    pub(crate) fn dev_resource(&self, name: &str) -> Result<(&dyn Value, bool)> {
        let mut values = self
            .dev_resources()
            .filter(|(value, _)| crate::dev::names_match(value.name(), name));
        let found = values.next().ok_or_else(|| {
            let known = self.dev_resources().map(|(value, _)| value.name());
            crate::error::unknown_name("active resource", name, known)
        })?;
        if values.any(|(value, _)| value.id() != found.0.id()) {
            return Err(crate::Error::invalid(
                name,
                "ambiguous resource, use its full name",
            ));
        }
        Ok(found)
    }

    pub(crate) fn count_random_run(&mut self, name: &str) -> u64 {
        let index = self
            .random_runs
            .binary_search_by_key(&name, |&(registered, _)| registered)
            .expect("registered Random function");
        let count = &mut self.random_runs[index].1;
        let previous = *count;
        *count = count.saturating_add(1);
        previous
    }

    pub(crate) fn clock(&self, tick: Tick) -> PhaseClock {
        PhaseClock::capture(self.phase_clock, tick.rate)
    }
}

impl StateEncode for State {
    fn encode(&self, digest: &mut Digest<'_>) {
        if let Some(restore) = &self.restoring {
            restore.encode(digest);
        }
        (self.scene as u64).encode(digest);
        if let Some(value) = &self.scene_value {
            value.0.encode_value(digest);
        }
        self.scene_entered.encode(digest);
        // A first entry carries no additional identity information. Keep its
        // encoding unchanged for retained traces that never leave that entry.
        if self.scene_entry > 1 {
            digest.bytes(b"thrum scene re-entry");
            self.scene_entry.encode(digest);
        }
        self.phase
            .map_or(u64::MAX, |phase| phase as u64)
            .encode(digest);
        self.phase_clock.write(&mut DataWriter::new(digest));
        // A game that never had weather digests as it did before there was any.
        if let Some(air) = &self.air {
            digest.bytes(b"thrum air");
            air.write(&mut DataWriter::new(digest));
        }
        if let Some(pause) = &self.pause {
            digest.bytes(b"thrum pause");
            pause.game_tick.encode(digest);
            let mut writer = DataWriter::new(digest);
            pause.by.write(&mut writer);
            (pause.waiting_joins.len() as u64).write(&mut writer);
            for player in &pause.waiting_joins {
                player.write(&mut writer);
            }
            // A record with no modal hold digests as a record from before holds.
            if !pause.holds.is_empty() {
                digest.bytes(b"thrum pause holds");
                let mut writer = DataWriter::new(digest);
                (pause.holds.len() as u64).write(&mut writer);
                for player in &pause.holds {
                    player.write(&mut writer);
                }
            }
            if pause.still > 0 || pause.stood {
                digest.bytes(b"thrum hit stop");
                pause.still.encode(digest);
                pause.stood.encode(digest);
            }
        }
        if !self.commands.is_empty() {
            digest.bytes(b"thrum pending commands");
            (self.commands.len() as u64).encode(digest);
            for command in &self.commands {
                command.encode(digest);
            }
        }
        self.offers.encode(digest);
        self.held.is_some().encode(digest);
        if let Some(request) = &self.held {
            request.encode(digest);
        }
        self.next_entity.encode(digest);
        self.seed.encode(digest);
        (self
            .random_runs
            .iter()
            .filter(|(_, count)| *count != 0)
            .count() as u64)
            .encode(digest);
        for &(name, count) in &self.random_runs {
            if count != 0 {
                (name.len() as u64).encode(digest);
                digest.bytes(name.as_bytes());
                count.encode(digest);
            }
        }
        self.resources.encode(digest);
        if !self.tree.empty() {
            self.tree.encode(digest);
        }
        if let Some(cell) = self.space_cell {
            cell.write(&mut DataWriter::new(digest));
        }
        if self.level.used() {
            self.level.encode(&mut DataWriter::new(digest));
        }
        if self.level3d.recipe.used() {
            self.level3d.recipe.encode(&mut DataWriter::new(digest));
        }
        self.roster.write(&mut DataWriter::new(digest));
        self.input.encode(digest, self.roster.is_wide());
        // Preserve the retained encoding for arrivals in seat order, at most one for each of the first seats.
        let mut seats = [None; crate::player::FIRST_SEATS];
        for &event in &self.entry_characters {
            if let Some(seat) = seats.get_mut(event.player.seat()) {
                *seat = Some(event);
            }
        }
        seats.write(&mut DataWriter::new(digest));
        if !self
            .entry_characters
            .iter()
            .copied()
            .eq(seats.into_iter().flatten())
        {
            (self.entry_characters.len() as u64).encode(digest);
            for event in &self.entry_characters {
                event.write(&mut DataWriter::new(digest));
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Requests {
    pub(crate) next: Option<Transition>,
    pub(crate) resume: Option<(usize, PhaseClock)>,
    pub(crate) level_order: u64,
    /// The ticks a blow asks the world to stand still.
    pub(crate) still: u16,
    pub(crate) error: Option<crate::Error>,
}

// Rules borrow the same ordered directory. The candidate is its only owner
// again before a barrier edits it, so the backing buffer stays reusable.
pub(crate) type LiveDirectory = Arc<Vec<(Entity, Handle)>>;

#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag records an independent fact about the tick being built"
)]
pub(crate) struct Candidate {
    #[cfg(feature = "dev")]
    pub(crate) trace: Option<Box<crate::scene::RuleTrace>>,
    pub(crate) attempt: u64,
    pub(crate) state: State,
    pub(crate) space: Mutex<crate::space::SpaceRows>,
    pub(crate) space3d: Mutex<crate::space3d::SpaceRows>,
    pub(crate) path_writes: Arc<crate::space::path::Writes>,
    pub(crate) level_cache: crate::level::Cache,
    pub(crate) level3d_cache: crate::level3d::Cache,
    pub(crate) content: Arc<crate::content::Catalog>,
    pub(crate) tiles: Arc<crate::Tileset>,
    pub(crate) level_limit: usize,
    pub(crate) glyphs: Vec<(crate::Placed, u64)>,
    pub(crate) replaced_glyphs: Vec<(u64, std::collections::BTreeSet<u128>)>,
    pub(crate) placed: Option<crate::Placed>,
    pub(crate) asked: Option<crate::Asked>,
    pub(crate) deal_names: Arc<[(&'static str, TypeId)]>,
    pub(crate) events: EventBuffers,
    /// The rule that runs has read a press, or a command, that came in with this tick.
    pub(crate) answers: std::sync::atomic::AtomicBool,
    /// The events sent by rules that had, which the screen reads at once.
    pub(crate) answered: Vec<crate::frame::events::Answer>,
    #[cfg(feature = "multiplayer")]
    pub(crate) control_emissions: Option<Vec<crate::game::multiplayer::prediction::EmissionRange>>,
    /// What this tick made, on a machine that may play it again.
    #[cfg(feature = "multiplayer")]
    pub(crate) newborns: Option<crate::game::multiplayer::prediction::births::Newborns>,
    pub(crate) carried_arrivals: usize,
    pub(crate) outgoing_events: Vec<(TypeId, usize)>,
    pub(crate) offer_notices: Vec<crate::input::offer::OfferNotice>,
    // The pause under which this tick admitted input, even if a scene
    // transition releases it before all the tick's rules have run.
    pub(crate) admission_paused: Option<bool>,
    // The switch and holds a dev step set aside to run its tick.
    #[cfg(feature = "dev")]
    pub(crate) stepped_pause: Option<(Option<crate::Player>, Vec<crate::Player>)>,
    pub(crate) requests: Arc<Mutex<Requests>>,
    pub(crate) transition: Option<Transition>,
    pub(crate) resumed: bool,
    pub(crate) restored: Option<crate::save::params::RestoredValue>,
    pub(crate) save_requests: Vec<crate::save::params::SaveRequest>,
    pub(crate) entities: LiveDirectory,
    pub(crate) entities_valid: bool,
    /// The world and its count of lives that `entities` lists, if it lists a whole world.
    pub(crate) entities_at: Option<(u64, u64)>,
    pub(crate) hierarchy_rows: crate::rule::query::HierarchyRows,
    pub(crate) changed_entities: Vec<Entity>,
    // Whether this rule boundary has a world edit staged, so the runtime's
    // barrier (`after_rule_edits`) will check `changed_entities`. A rule that
    // changes only the family tree stages none, and the SDK checks it itself.
    pub(crate) staged_world_edits: bool,
    pub(crate) spawned_entities: Vec<Entity>,
    pub(crate) retired_entities: Vec<Entity>,
    /// Where each entity that went in this tick last stood, for the game's own screen.
    pub(crate) departed: Vec<(Entity, crate::Transform3d)>,
    pub(crate) spawns: Vec<crate::entity::Birth>,
    pub(crate) prefabs: Arc<crate::prefab::Catalog>,
    pub(crate) staging: Arc<Mutex<crate::prefab::staging::Staging>>,
    pub(crate) staged_spawns: bool,
    pub(crate) changes: Vec<Box<dyn crate::entity::QueuedComponent>>,
    pub(crate) values: Arc<Mutex<ValuePool>>,
    pub(crate) edit_pool: Arc<Mutex<crate::entity::EditPool>>,
    pub(crate) player_edits: Vec<crate::player::PlayerEdit>,
    pub(crate) reserved_seats: [bool; crate::player::SEAT_COUNT],
    pub(crate) seat_limit: Option<usize>,
}

impl Candidate {
    /// List the living entities, unless the list already is the world's.
    pub(crate) fn list_entities(&mut self, world: &WorldRead<'_>) {
        if std::mem::replace(&mut self.entities_valid, true) {
            return;
        }
        let now = Some((world.instance(), world.lives()));
        if self.entities_at != now {
            let entities = Arc::get_mut(&mut self.entities).expect("directory loans ended");
            collect_entities(world, entities);
            self.hierarchy_rows.invalidate();
            self.entities_at = now;
        }
    }

    /// Whether the list of entities is all of the world's. It is not while the entities of the
    /// scene that ends are on their way out.
    pub(crate) fn lists_world(&self, world: &WorldRead<'_>) -> bool {
        self.entities_at == Some((world.instance(), world.lives()))
    }

    /// How many events of each kind at the head of this tick are not for the screen's functions of the scene it
    /// left the game in: the outgoing scene's, and arrivals its entry has told of.
    pub(crate) fn unseen_from(&self) -> impl Fn(TypeId) -> usize + '_ {
        let entering = matches!(self.transition, Some(Transition::Scene(..)));
        move |kind| {
            if entering {
                // This tick contains outgoing rules as well as scene entry.
                self.outgoing_events
                    .iter()
                    .find(|(outgoing, _)| *outgoing == kind)
                    .map_or(0, |(_, count)| *count)
            } else if kind == TypeId::of::<crate::CharacterSpawned>() {
                self.carried_arrivals
            } else {
                0
            }
        }
    }

    pub(crate) fn end_motion(&mut self) {
        self.space.get_mut().expect("motion scratch").end_motion();
        self.space3d.get_mut().expect("motion scratch").end_motion();
    }

    /// Whether this tick keeps the paths transforms take: for a space that asks after them, or
    /// for a picture that must not draw across a cut.
    pub(crate) const fn tracks_paths(&self) -> bool {
        self.state.space_cell.is_some() || self.state.space3d || self.state.presentation
    }

    /// Forget the built levels of ticks the game can no longer go back to.
    pub(crate) fn discard_levels_before(&mut self, oldest: u64) {
        self.level_cache.discard_before(oldest);
        self.level3d_cache.discard_before(oldest);
    }

    /// Say what made the things of a world that was read from an image.
    #[cfg(feature = "dev")]
    pub(crate) fn give_makers(&self, state: &mut State, made: &crate::made::Carried) {
        let mut pool = self.edit_pool.lock().expect("structural edit pool");
        made.give(state, &mut pool.makers);
    }

    /// What is made from here on is this rule's work, for one player if the rule runs once for each.
    #[cfg_attr(
        not(feature = "multiplayer"),
        expect(
            unused_variables,
            clippy::unused_self,
            reason = "only a match plays a tick again"
        )
    )]
    pub(crate) const fn made_by(&mut self, rule: usize, player: Option<crate::Player>) {
        #[cfg(feature = "multiplayer")]
        if let Some(newborns) = &mut self.newborns {
            newborns.maker = crate::game::multiplayer::prediction::births::Maker { rule, player };
        }
    }

    /// A rule reads what a player did in this tick: what it sends is an answer that a hand waits for.
    pub(crate) fn hear_a_hand(&self) {
        self.answers
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// Whether the calls since the last question read what a player did.
    pub(crate) fn heard_a_hand(&mut self) -> bool {
        std::mem::take(self.answers.get_mut())
    }

    /// Keep what a rule sent, and that it answers a hand if it does.
    pub(crate) fn send_events<E: Event>(&mut self, events: &mut Vec<E>) {
        if *self.answers.get_mut() && !events.is_empty() {
            let from = self.events.read::<E>().len();
            let answer = (TypeId::of::<E>(), from..from + events.len());
            self.answered.push(answer);
        }
        self.events.extend(events.drain(..));
    }

    fn recycle_edits(&mut self) {
        if !self.spawns.is_empty() || !self.changes.is_empty() {
            let mut pool = self.edit_pool.lock().expect("structural edit pool");
            for spawn in self.spawns.drain(..) {
                spawn.recycle(&mut pool);
            }
            pool.components.append(&mut self.changes);
        }
    }
}

pub(crate) enum Operation {
    Tick,
    Start(usize, ValueRef),
    Transition(Transition),
    Manual(crate::rule::Invocation<()>),
    /// Build the level that entering the running scene makes, and refuse the rest: the world stays
    /// as it was.
    #[cfg(feature = "dev")]
    Level(Arc<Mutex<Option<crate::level3d::Recipe>>>),
}

pub(crate) struct Authority {
    #[cfg(feature = "dev")]
    pub(crate) profile: Option<crate::dev::Profile>,
    pub(crate) state: State,
    pub(crate) events: EventBuffers,
    pub(crate) operation: Mutex<Operation>,
    pub(crate) program: crate::scene::Program,
    pub(crate) inputs: crate::player::TickInputs,
}

impl TickGame for Authority {
    type Error = crate::Error;
    type Candidate = Candidate;
    type ParallelOutput = ();

    fn reset_candidate(&self, candidate: &mut Candidate) {
        candidate.attempt = candidate.attempt.wrapping_add(1);
        candidate.state.clone_from(&self.state);
        #[cfg(feature = "multiplayer")]
        if let Some(emissions) = &mut candidate.control_emissions {
            emissions.clear();
        }
        #[cfg(feature = "multiplayer")]
        if let Some(newborns) = &mut candidate.newborns {
            newborns.clear();
        }
        candidate.end_motion();
        let (tiles, level_limit) = self.program.level(candidate.state.scene);
        candidate.tiles.clone_from(tiles);
        candidate.level_limit = level_limit;
        candidate.content.clone_from(&self.program.content);
        candidate.glyphs.clear();
        candidate.replaced_glyphs.clear();
        candidate.placed = None;
        candidate.asked = None;
        candidate
            .deal_names
            .clone_from(self.program.deals(candidate.state.scene));
        candidate.prefabs.clone_from(&self.program.prefabs);
        candidate.staged_spawns = false;
        candidate.staging.clone_from(&self.program.staging);
        if !candidate.prefabs.is_empty() {
            candidate
                .staging
                .lock()
                .expect("prefab spawn staging")
                .clear();
        }
        candidate.events.clear();
        candidate.answered.clear();
        candidate.carried_arrivals = 0;
        candidate.outgoing_events.clear();
        candidate.offer_notices.clear();
        candidate.admission_paused = None;
        #[cfg(feature = "dev")]
        {
            candidate.stepped_pause = None;
        }
        *candidate.requests.lock().expect("requests lock") = Requests {
            next: if matches!(*self.operation.lock().expect("operation"), Operation::Tick) {
                candidate.state.held.take()
            } else {
                None
            },
            ..Requests::default()
        };
        candidate.transition = None;
        candidate.resumed = false;
        candidate.restored = None;
        candidate.save_requests.clear();
        candidate.recycle_edits();
        candidate.entities_valid = false;
        candidate.changed_entities.clear();
        candidate.staged_world_edits = false;
        candidate.departed.clear();
        candidate.spawned_entities.clear();
        candidate.retired_entities.clear();
        candidate.player_edits.clear();
    }

    fn profile_resource_encoding<'a>(
        &self,
        candidate: &'a Candidate,
    ) -> Option<&'a dyn StateEncode> {
        Some(&candidate.state)
    }

    fn after_rule_edits(
        &self,
        world: &WorldRead<'_>,
        candidate: &mut Candidate,
        tick: u64,
    ) -> Result {
        #[cfg(feature = "dev")]
        if let Some(mut trace) = candidate.trace.take() {
            trace.barrier(world, candidate, self.program.spatial_bindings());
            candidate.trace = Some(trace);
        }
        for &entity in &candidate.retired_entities {
            for seat in 0..crate::player::SEAT_COUNT {
                if let Some(occupant) = candidate.state.roster.occupant(seat)
                    && occupant.character == Some(entity)
                {
                    candidate
                        .state
                        .roster
                        .get_mut(occupant.player)
                        .expect("current player")
                        .character = None;
                }
            }
        }
        if candidate.entities_valid
            && (!candidate.retired_entities.is_empty() || !candidate.spawned_entities.is_empty())
        {
            let entities = Arc::get_mut(&mut candidate.entities).expect("directory loans ended");
            if !candidate.retired_entities.is_empty() {
                candidate.hierarchy_rows.invalidate();
            }
            for entity in candidate.retired_entities.drain(..) {
                if let Ok(index) = entities.binary_search_by_key(&entity, |row| row.0) {
                    entities.remove(index);
                }
            }
            for &entity in &candidate.spawned_entities {
                let handle = world
                    .handle(entity.stable())
                    .expect("new life in tentative world");
                entities.push((entity, handle));
            }
        }
        candidate.entities_at = candidate
            .entities_valid
            .then(|| (world.instance(), world.lives()));
        if candidate.state.space_cell.is_some() && !candidate.spawned_entities.is_empty() {
            let mut space = candidate.space.lock().expect("space births");
            for &entity in &candidate.spawned_entities {
                let handle = world
                    .handle(entity.stable())
                    .expect("new life in tentative world");
                space.newborn(
                    world,
                    self.program.spatial_bindings(),
                    entity,
                    handle,
                    &candidate.state.tree,
                );
            }
        }
        if candidate.state.space3d && !candidate.spawned_entities.is_empty() {
            let mut space = candidate.space3d.lock().expect("space births");
            for &entity in &candidate.spawned_entities {
                let handle = world
                    .handle(entity.stable())
                    .expect("new life in tentative world");
                space.newborn(
                    world,
                    self.program.spatial_bindings(),
                    entity,
                    handle,
                    &candidate.state.tree,
                );
            }
        }
        candidate.retired_entities.clear();
        candidate.spawned_entities.clear();
        candidate.recycle_edits();
        if std::mem::take(&mut candidate.staged_spawns) {
            candidate
                .staging
                .lock()
                .expect("prefab spawn staging")
                .clear();
        }
        let result = self.program.validate_queries(
            world,
            &candidate.state,
            &candidate.changed_entities,
            &candidate.state.tree,
            tick,
        );
        candidate.changed_entities.clear();
        candidate.staged_world_edits = false;
        result
    }

    fn reset_parallel_output(&self, (): &mut ()) {}
    fn merge_parallel(
        &self,
        _: SystemId,
        (): &mut (),
        _: &mut Candidate,
        _: u64,
        _: &mut EditWriter<'_, Candidate>,
    ) {
    }

    fn apply(&mut self, _: &WorldRead<'_>, _: u64, candidate: &Candidate) {
        let before = Arc::clone(&self.state.tree);
        self.state.clone_from(&candidate.state);
        self.state.tree_before = (!Arc::ptr_eq(&before, &self.state.tree)).then_some(before);
        let mut space = candidate.space.lock().expect("motion scratch");
        let mut space3d = candidate.space3d.lock().expect("motion scratch");
        if self.state.presentation {
            self.state.cuts.clear();
            space.cuts(&mut self.state.cuts);
            space3d.cuts(&mut self.state.cuts);
        }
        space.end_motion();
        space3d.end_motion();
    }
}

pub(crate) fn collect_entities(world: &WorldRead<'_>, entities: &mut Vec<(Entity, Handle)>) {
    entities.clear();
    world.look_at(world.used_slots());
    for slot in 0..world.used_slots() {
        if let Some(slot) =
            world.live_at_slot(u32::try_from(slot).expect("world capacity is checked"))
        {
            entities.push((Entity(slot.stable_id().0), slot.handle()));
        }
    }
    entities.sort_unstable_by_key(|&(entity, _)| entity);
}

pub(crate) fn despawn_all(
    permit: &thrum_core::sim::StructuralPermit,
    edits: &mut EditWriter<'_, Candidate>,
    world: &WorldRead<'_>,
    staged_world_edits: &mut bool,
) {
    for slot in 0..world.used_slots() {
        if let Some(slot) =
            world.live_at_slot(u32::try_from(slot).expect("world capacity is checked"))
        {
            *staged_world_edits = true;
            edits.push(Edit::despawn(permit, slot.handle()));
        }
    }
}

pub(crate) fn spawn_edit(
    permit: &thrum_core::sim::StructuralPermit,
    edits: &mut EditWriter<'_, Candidate>,
    candidate: &mut Candidate,
    id: StableId,
    value: crate::entity::Birth,
) {
    let index = candidate.spawns.len();
    candidate.spawns.push(value);
    candidate.staged_world_edits = true;
    edits.push(Edit::spawn(
        permit,
        id,
        index,
        |candidate, index, writer| candidate.spawns[index].fill(writer, &candidate.staging),
    ));
}

pub(crate) fn operation_result(error: thrum_core::sim::TickError<crate::Error>) -> crate::Error {
    match error {
        thrum_core::sim::TickError::Game(error) => error,
        error => crate::Error::refused(
            "T0308",
            "world transaction",
            error.to_string(),
            "Correct the rule or increase Game::max_entities(..).",
        ),
    }
}
