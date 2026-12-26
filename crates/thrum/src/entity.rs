pub(crate) mod family;
mod newborn;

use std::{
    any::{Any, TypeId},
    fmt,
    sync::{Arc, Mutex},
};

use thrum_core::StableId;

#[cfg(feature = "dev")]
use crate::made::Made;
use crate::{
    Data,
    physics::{Rigid, check_edited},
    save::kept::component,
};

/// The handle for one spawned entity.
///
/// It prints as the tools write it, so what a game prints can be asked for with `entity`.
/// ```
/// use thrum::Entity;
/// fn remember(entity: Entity) -> Option<Entity> { Some(entity) }
/// ```
#[derive(Data, Copy, Eq, Hash, PartialOrd, Ord)]
#[data(own_debug)]
#[data(codec = Self)]
pub struct Entity(pub(crate) u128);

impl fmt::Display for Entity {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(output, "{:x}", self.0)
    }
}

impl fmt::Debug for Entity {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(output, "Entity({:x})", self.0)
    }
}

impl Entity {
    /// Write its number, or what a writer that goes by who and what calls it.
    fn write_fields(&self, writer: &mut DataWriter<'_, '_>) {
        let who = writer.who;
        who.map_or(self.0, |who| who(*self)).write(writer);
    }

    fn read_fields(reader: &mut DataReader<'_, '_>) -> std::result::Result<Self, InvalidData> {
        Ok(Self(reader.field("0")?))
    }

    pub(crate) fn stable(self) -> StableId {
        StableId(self.0)
    }
}

use thrum_core::{
    Handle,
    sim::{Edit, EditWriter, EntityWriter, RegisteredWorldError, StructuralPermit, WorldRead},
};

use crate::{
    Component, Error, Part, Result, Transform2d, Transform3d,
    data::{DataReader, DataWriter, InvalidData, Stored, WritableComponent},
    prefab::{
        Catalog, Pose, Prepared, SpawnPatches,
        staging::{SpawnPatch, Staging},
    },
    rule::{
        access::{Bindings, Column},
        params::{Context, Param, ParameterList, ReadContext},
    },
    runtime::{Candidate, spawn_edit},
    transform::{Transform, preserve},
};

/// A tuple of components with which to spawn an entity.
/// ```
/// use thrum::{Component, Entities, Spawn};
/// #[derive(Component)] struct Health(u32);
/// fn actor() -> impl Spawn { (Health(3),) }
/// fn start(mut entities: Entities) { entities.spawn(actor()); }
/// ```
#[expect(private_bounds, reason = "spawn bundles are implemented by the SDK")]
pub trait Spawn: SpawnValue + Sized + 'static {}

pub(crate) trait SpawnValue: Send + Sync {
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn fill(&self, writer: &mut EntityWriter<'_>)
    -> core::result::Result<(), RegisteredWorldError>;
    fn columns(&self, expect: &mut dyn FnMut(Column));
    fn fields(&self, add: &mut dyn FnMut(&dyn crate::prefab::Field));
    fn patch(&self, _: &mut dyn SpawnPatches) -> Result {
        Ok(())
    }
    fn children(&self, _: &mut dyn FnMut(&dyn SpawnValue) -> Result) -> Result {
        Ok(())
    }
    fn prefab(&self) -> Option<&crate::prefab::SpawnSpec> {
        None
    }
    /// The name that it has under what it is spawned under.
    fn part(&self) -> Option<Part> {
        None
    }
}

impl Spawn for () {}
impl SpawnValue for () {
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
    fn fill(&self, _: &mut EntityWriter<'_>) -> core::result::Result<(), RegisteredWorldError> {
        Ok(())
    }
    fn columns(&self, _: &mut dyn FnMut(Column)) {}
    fn fields(&self, _: &mut dyn FnMut(&dyn crate::prefab::Field)) {}
}

/// Give an entity that is being born a component. One that nothing in the game reads has no column to
/// lie in, and [`Changes::check`] has told the maker of it.
fn add<T: Data>(writer: &mut EntityWriter<'_>, value: T) -> Written {
    match writer.add(Stored(value)) {
        Ok(_) | Err(RegisteredWorldError::UnregisteredComponent) => Ok(()),
        Err(error) => Err(error),
    }
}

macro_rules! bundle {
    ($(($($ty:ident $index:tt),+)),+ $(,)?) => {$(
        impl<$($ty: WritableComponent),+> Spawn for ($($ty,)+) {}
        impl<$($ty: WritableComponent),+> SpawnValue for ($($ty,)+) {
            fn as_any_mut(&mut self) -> &mut dyn Any { self }
            fn fill(&self, writer: &mut EntityWriter<'_>) -> core::result::Result<(), RegisteredWorldError> {
                $(add(writer, self.$index.clone())?;)+
                Ok(())
            }
            fn columns(&self, expect: &mut dyn FnMut(Column)) {
                $(expect(Column::of::<$ty>());)+
            }
            fn fields(&self, add: &mut dyn FnMut(&dyn crate::prefab::Field)) {
                $(add(&Stored(self.$index));)+
            }
        }
    )+};
}

bundle!((A 0), (A 0, B 1), (A 0, B 1, C 2), (A 0, B 1, C 2, D 3), (A 0, B 1, C 2, D 3, E 4), (A 0, B 1, C 2, D 3, E 4, F 5), (A 0, B 1, C 2, D 3, E 4, F 5, G 6), (A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7));

/// Spawn, despawn, insert and remove at the end of a rule.
/// ```
/// use thrum::{Component, Entities};
/// #[derive(Component)] struct Health(u32);
/// fn start(mut entities: Entities) { entities.spawn((Health(2),)); }
/// ```
pub struct Entities<'t>(&'t mut Changes, family::FamilyTransforms);

impl Entities<'_> {
    /// Reserve a new entity handle and stage the tuple that it will carry.
    /// ```
    /// use thrum::{Component, Entities, Entity};
    /// #[derive(Component)] struct Health(u32);
    /// fn spawn(mut entities: Entities) -> Entity { entities.spawn((Health(2),)) }
    /// ```
    /// # Panics
    /// Only if the structural edit pool is poisoned or the entity ID space is exhausted.
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn spawn(&mut self, tuple: impl Spawn) -> Entity {
        self.0.spawn(tuple)
    }

    /// Whether a prefab gives what is spawned from it this component.
    pub(crate) fn gives<T: Component>(&self, spec: &crate::prefab::SpawnSpec) -> bool {
        let prepared = self.0.prefabs.spawn(spec);
        prepared.is_ok_and(|prefab| prefab.get::<T>().is_some())
    }

    /// Rebuild every kept field of a run save, replacing earlier spawns of those prefabs.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Save)] struct Course { coins: Kept<Transform2d> }
    /// fn restore(mut entities: Entities, saved: Restored<Course>) {
    ///     if let Some(saved) = saved.get() { entities.respawn(saved); }
    /// }
    /// ```
    pub fn respawn(&mut self, save: &impl crate::SaveType) {
        let mut plan = crate::save::kept::Respawn::default();
        if let Err(error) = save.__kept(&mut plan).and_then(|()| plan.run(self.0)) {
            self.0.error.get_or_insert(error);
        }
    }

    /// Stage the retirement of a life, once.
    /// ```
    /// use thrum::{Entities, Entity};
    /// fn retire(mut entities: Entities, entity: Entity) -> bool { entities.despawn(entity) }
    /// ```
    /// # Panics
    /// Only if the structural edit pool is poisoned.
    pub fn despawn(&mut self, entity: Entity) -> bool {
        self.0.retire(entity)
    }

    /// Insert or replace a component. An entity spawned earlier in the same rule is born with it.
    /// One that is gone stays gone, and the game's log says so once for this line.
    /// ```
    /// use thrum::{Component, Entities, Entity};
    /// #[derive(Component)] struct Health(u32);
    /// fn heal(mut entities: Entities, entity: Entity) { entities.insert(entity, Health(10)); }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn insert<T: WritableComponent>(&mut self, entity: Entity, value: T) {
        #[cfg(feature = "dev")]
        self.0.tell_gone::<T>(entity, "insert");
        self.0
            .set_explicit(entity, ComponentChange::<T>(Some(Stored(value))));
    }

    /// Remove a component from an entity when the rule finishes. An entity spawned earlier in the
    /// same rule is born without it.
    /// ```
    /// use thrum::{Component, Entities, Entity};
    /// #[derive(Component)] struct Wounded;
    /// fn cure(mut entities: Entities, entity: Entity) { entities.remove::<Wounded>(entity); }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn remove<T: WritableComponent>(&mut self, entity: Entity) {
        #[cfg(feature = "dev")]
        self.0.tell_gone::<T>(entity, "remove");
        self.0.set_explicit(entity, ComponentChange::<T>(None));
    }

    /// Whether this entity was alive when the rule began.
    /// ```
    /// use thrum::{Entities, Entity};
    /// fn living(entities: Entities, entity: Entity) -> bool { entities.alive(entity) }
    /// ```
    pub fn alive(&self, entity: Entity) -> bool {
        self.0.contains(entity)
    }
}

#[cfg(feature = "dev")]
impl Changes {
    /// Say that a change to an entity which is gone does nothing. Two rules often meet the same entity
    /// in a tick, so it is no error, but whoever waits for the component wonders.
    #[track_caller]
    fn tell_gone<T: 'static>(&self, entity: Entity, call: &str) {
        if !self.knows(entity) || self.retiring(entity) {
            let what = crate::names::type_name::<T>();
            crate::fault::said::once(
                entity,
                format_args!("{call} of {what} did nothing, because this entity is gone"),
            );
        }
    }

    pub(crate) fn dev_set<T: Data>(&mut self, entity: Entity, value: T) {
        self.set_explicit(entity, ComponentChange(Some(Stored(value))));
    }

    pub(crate) fn dev_spawn(&mut self, prefab: &Arc<Prepared>) -> Result {
        let entity = self.reserve();
        self.stage_prepared(
            entity,
            Some(prefab),
            Placement {
                disabled: prefab.disabled,
                ..Placement::default()
            },
        )
    }

    pub(crate) fn finish_dev(
        &mut self,
        candidate: &mut Candidate,
        world: &WorldRead<'_>,
        bindings: &Bindings,
        columns: &[Column],
    ) -> Result {
        self.apply_family(candidate, world, bindings)?;
        self.check(world, bindings, columns, "dev edit", &candidate.state)?;
        candidate.state.next_entity = self.next_entity;
        Ok(())
    }
}

impl Changes {
    #[cfg_attr(feature = "dev", track_caller)]
    pub(crate) fn spawn(&mut self, tuple: impl Spawn) -> Entity {
        if tuple
            .prefab()
            .is_some_and(|spawn| self.skip_glyphs.contains(&spawn.kept_key()))
        {
            // A glyph slot earlier in this rule's authored order was replaced by the save.
            // Its callback cannot see or use the ID returned to the adapter.
            return Entity(0);
        }
        let entity = self.reserve();
        #[cfg(feature = "dev")]
        {
            let here = Made::here();
            let made = here.line().map_or(self.glyph, |_| here);
            let mut pool = self.pool.lock().expect("structural edit pool");
            pool.makers.spawned(entity, made);
        }
        if tuple.prefab().is_some() {
            if let Err(error) = self.spawn_prefab(entity, &tuple, None) {
                self.error.get_or_insert(error);
            }
        } else {
            let value = self.pool.lock().expect("structural edit pool").spawn(tuple);
            self.spawns.push((entity, Birth::tuple(value)));
        }
        entity
    }

    pub(crate) fn retire(&mut self, entity: Entity) -> bool {
        if !self.knows(entity) || self.retiring(entity) {
            return false;
        }
        self.reserve_for_retired_births(entity);
        self.despawns.push(entity);
        if !self.family.tree.empty() || !self.family_edits.is_empty() {
            self.queue_family(FamilyEdit::Retire(entity));
        }
        true
    }

    pub(crate) fn character(&mut self, player: crate::Player, spawn: impl Spawn) -> Entity {
        let entity = self.spawn(spawn);
        if let Some(index) = self.birth_index(entity) {
            self.spawns[index].1.player = Some(player);
        }
        entity
    }

    pub(crate) fn set_player(&mut self, entity: Entity, player: Option<crate::Player>) {
        self.set(entity, ComponentChange(player.map(Stored)));
    }

    pub(crate) fn prepare_player_edits(
        &mut self,
        candidate: &Candidate,
        entities: &crate::runtime::LiveDirectory,
        capacity: usize,
    ) {
        self.prefabs.clone_from(&candidate.prefabs);
        self.staging.clone_from(&candidate.staging);
        self.next_entity = candidate.state.next_entity;
        self.pool.clone_from(&candidate.edit_pool);
        self.world_capacity = capacity;
        self.family.bind_candidate(candidate, entities);
        self.prepare_prefab_buffers();
    }

    pub(crate) fn finish_player_edits(context: &mut Context<'_, '_>) -> Result {
        context.changes.family.release_tree();
        Entities::write(&mut Self::default(), context)
    }
}

#[derive(Default)]
#[doc(hidden)]
/// Scratch used by the structural edits of one rule.
/// ```
/// use thrum::{Entities, __derive::{Changes, Param}};
/// let _: <Entities<'static> as Param>::State = Changes::default();
/// ```
pub struct Changes {
    family: family::FamilyRows,
    family_edits: Vec<FamilyEdit>,
    has_moves: bool,
    /// Where the spawns stand, as far as the rule has asked.
    places: newborn::Places,
    family_retired: Vec<Entity>,
    error: Option<Error>,
    pub(crate) prefabs: Arc<Catalog>,
    kept_roots: Vec<(Entity, u128)>,
    kept_glyphs: Vec<(u64, std::collections::BTreeSet<u128>)>,
    pub(crate) skip_glyphs: std::collections::BTreeSet<u128>,
    level_order: Option<Arc<Mutex<crate::runtime::Requests>>>,
    staging: Arc<Mutex<Staging>>,
    staged_spawns: bool,
    next_entity: u128,
    spawns: Vec<(Entity, Birth)>,
    despawns: Vec<Entity>,
    sets: Vec<(Entity, Box<dyn QueuedComponent>)>,
    pool: Arc<Mutex<EditPool>>,
    world_capacity: usize,
    prefab_capacity: Option<usize>,
    /// Where a tile map's glyph said what it spawns, while that spawns it.
    #[cfg(feature = "dev")]
    pub(crate) glyph: Made,
}

impl Changes {
    fn prepare_prefab_buffers(&mut self) {
        if self.prefabs.is_empty() || self.prefab_capacity.is_some() {
            return;
        }
        let capacity = self.world_capacity;
        let mut pool = self.pool.lock().expect("structural edit pool");
        let buffers = pool.prefab_buffers.take().unwrap_or_else(|| PrefabBuffers {
            births: Vec::with_capacity(capacity),
            edits: Vec::with_capacity(capacity.saturating_mul(3)),
        });
        #[cfg(feature = "dev")]
        pool.makers.make_room(capacity);
        self.spawns = buffers.births;
        self.family_edits = buffers.edits;
        self.prefab_capacity = Some(capacity);
    }

    pub(crate) fn return_prefab_buffers(&mut self) {
        if self.prefab_capacity.take().is_some() {
            self.reset();
            let buffers = PrefabBuffers {
                births: std::mem::take(&mut self.spawns),
                edits: std::mem::take(&mut self.family_edits),
            };
            self.pool
                .lock()
                .expect("structural edit pool")
                .prefab_buffers = Some(buffers);
        }
    }

    pub(crate) fn release_directory(&mut self) {
        self.family.release_directory();
    }

    pub(crate) fn reset(&mut self) {
        if !self.spawns.is_empty() || !self.sets.is_empty() {
            let mut pool = self.pool.lock().expect("structural edit pool");
            for (_, spawn) in self.spawns.drain(..) {
                spawn.recycle(&mut pool);
            }
            pool.components
                .extend(self.sets.drain(..).map(|(_, edit)| edit));
        }
        self.despawns.clear();
        self.family_edits.clear();
        self.kept_roots.clear();
        self.kept_glyphs.clear();
        self.skip_glyphs.clear();
        self.level_order = None;
        self.has_moves = false;
        self.places.clear();
        self.family_retired.clear();
        self.error = None;
        self.staged_spawns = false;
    }

    fn contains(&self, entity: Entity) -> bool {
        self.family.alive(entity)
    }

    fn knows(&self, entity: Entity) -> bool {
        self.contains(entity) || self.birth_index(entity).is_some()
    }

    fn birth_index(&self, entity: Entity) -> Option<usize> {
        self.spawns
            .binary_search_by_key(&entity, |birth| birth.0)
            .ok()
    }

    fn reserve(&mut self) -> Entity {
        self.next_entity += 1;
        Entity(self.next_entity)
    }

    fn spawn_prefab(
        &mut self,
        entity: Entity,
        spawn: &dyn SpawnValue,
        parent: Option<Entity>,
    ) -> Result {
        self.check_birth_room()?;
        let spec = spawn.prefab().expect("prefab spawn");
        let prepared = self.prefabs.spawn(spec)?;
        let overridden = self.apply_spawn_patches(entity, spawn, Some(&prepared))?;
        self.stage_prepared(
            entity,
            Some(&prepared),
            Placement {
                parent: parent.or(spec.parent),
                disabled: spec.disabled,
                overridden,
                ..Placement::default()
            },
        )?;
        spawn.children(&mut |child| self.spawn_child(child, entity))
    }

    fn spawn_child(&mut self, child: &dyn SpawnValue, parent: Entity) -> Result {
        let id = self.reserve();
        if child.prefab().is_some() {
            return self.spawn_prefab(id, child, Some(parent));
        }
        self.check_birth_room()?;
        let overridden = self.apply_spawn_patches(id, child, None)?;
        self.stage_prepared(
            id,
            None,
            Placement {
                parent: Some(parent),
                part: child.part(),
                overridden,
                ..Placement::default()
            },
        )?;
        child.children(&mut |own| self.spawn_child(own, id))
    }

    fn apply_spawn_patches(
        &mut self,
        entity: Entity,
        spawn: &dyn SpawnValue,
        template: Option<&Prepared>,
    ) -> Result<bool> {
        let mut patch = SpawnPatch {
            staging: &self.staging,
            entity,
            template,
            changed: false,
        };
        let mut result = Ok(());
        spawn.fields(&mut |field| {
            if result.is_ok() {
                result = patch.set(field);
            }
        });
        result?;
        spawn.patch(&mut patch)?;
        self.staged_spawns |= patch.changed;
        Ok(patch.changed)
    }

    pub(crate) fn retire_kept(&mut self, names: &std::collections::BTreeSet<u128>) {
        if names.is_empty() {
            return;
        }
        let roots: Vec<_> = self
            .kept_roots
            .iter()
            .filter(|(_, key)| names.contains(key))
            .map(|&(entity, _)| entity)
            .chain(self.spawns.iter().filter_map(|(entity, birth)| {
                if birth.defined_child || birth.player.is_some() {
                    return None;
                }
                if let BirthValue::Prefab(Some(prefab)) = &birth.value
                    && names.contains(&prefab.key())
                {
                    return Some(*entity);
                }
                None
            }))
            .collect();
        for entity in roots {
            self.retire(entity);
        }
        if let Some(requests) = &self.level_order {
            let at = requests.lock().expect("level edits").level_order;
            self.kept_glyphs.push((at, names.clone()));
        }
    }

    pub(crate) fn spawn_kept(
        &mut self,
        prefab: &Arc<Prepared>,
        parent: Option<Entity>,
        disabled: bool,
    ) -> Result<Entity> {
        let entity = self.reserve();
        self.stage_prepared(
            entity,
            Some(prefab),
            Placement {
                parent,
                disabled,
                ..Placement::default()
            },
        )?;
        Ok(entity)
    }

    fn stage_prepared(
        &mut self,
        entity: Entity,
        prepared: Option<&Arc<Prepared>>,
        placement: Placement,
    ) -> Result {
        self.check_birth_room()?;
        self.spawns.push((
            entity,
            Birth {
                value: BirthValue::Prefab(prepared.map(Arc::clone)),
                changes: Vec::new(),
                two: None,
                three: None,
                part: placement.part,
                defined_child: placement.defined_child,
                overridden: placement.overridden,
                entity: Some(entity),
                player: None,
            },
        ));
        if let Some(parent) = placement.parent {
            self.queue_family_birth(FamilyEdit::Move(
                entity,
                Some(parent),
                Reparent::Local,
                placement.part,
            ));
        }
        if placement.disabled {
            self.queue_family_birth(FamilyEdit::Disable(entity, true));
        }
        if let Some(prepared) = prepared {
            for child in &prepared.children {
                let id = self.reserve();
                self.stage_prepared(
                    id,
                    Some(&child.value),
                    Placement {
                        parent: Some(entity),
                        part: child.part,
                        disabled: child.value.disabled,
                        defined_child: true,
                        ..Placement::default()
                    },
                )?;
            }
        }
        Ok(())
    }

    fn set_explicit<T: Data>(&mut self, entity: Entity, change: ComponentChange<T>) {
        if !self.has_moves {
            // Before the first move there is no intermediate pose to observe.
            // Flat structural writes can use the ordinary component queue.
            self.set(entity, change);
            return;
        }
        let value: &dyn Any = &change.0;
        if let Some(&two) = value.downcast_ref::<Option<Stored<Transform2d>>>() {
            self.queue_family(FamilyEdit::SetTransform(entity, TransformChange::Two(two)));
        } else if let Some(&three) = value.downcast_ref::<Option<Stored<Transform3d>>>() {
            self.queue_family(FamilyEdit::SetTransform(
                entity,
                TransformChange::Three(three),
            ));
        } else {
            self.set(entity, change);
        }
    }

    fn set<T: Data>(&mut self, entity: Entity, change: ComponentChange<T>) {
        if let Some(index) = self.birth_index(entity) {
            self.spawns[index].1.set(change, &self.pool);
        } else if let Some((_, stored)) = self.sets.iter_mut().find(|(known, change)| {
            *known == entity && change.column().key == Column::of::<T>().key
        }) {
            *stored
                .as_any_mut()
                .downcast_mut::<ComponentChange<T>>()
                .expect("same component type") = change;
        } else {
            let change = self
                .pool
                .lock()
                .expect("structural edit pool")
                .component(change);
            self.sets.push((entity, change));
        }
    }

    fn queue_family(&mut self, edit: FamilyEdit) {
        if let Some(limit) = self.prefab_capacity {
            let remaining_births = limit.saturating_sub(self.spawns.len());
            let needed = remaining_births.saturating_mul(2).saturating_add(
                usize::from(self.family_edits.is_empty() && self.family.tree.empty())
                    .saturating_mul(self.despawns.len())
                    .saturating_add(1),
            );
            self.family_edits.reserve(needed);
        }
        self.queue_family_birth(edit);
    }

    fn queue_family_birth(&mut self, edit: FamilyEdit) {
        // Flat rules need no second retirement queue. If one starts using
        // the tree, put its preceding retirements back in structural order.
        if self.family_edits.is_empty() && self.family.tree.empty() {
            self.family_edits
                .extend(self.despawns.iter().copied().map(FamilyEdit::Retire));
        }
        self.has_moves |= matches!(edit, FamilyEdit::Move(..));
        self.family_edits.push(edit);
    }

    fn check_birth_room(&self) -> Result {
        if self
            .prefab_capacity
            .is_some_and(|limit| self.spawns.len() >= limit)
        {
            return Err(capacity_error("prefab spawn"));
        }
        Ok(())
    }

    fn reserve_for_retired_births(&mut self, entity: Entity) {
        let Some(limit) = self.prefab_capacity else {
            return;
        };
        let retired = if self.family.tree.empty() && self.family_edits.is_empty() {
            usize::from(self.birth_index(entity).is_some())
        } else {
            self.spawns
                .iter()
                .filter(|(birth, _)| {
                    !self.retiring(*birth)
                        && (*birth == entity
                            || self.has_ancestor(*birth, |parent| parent == entity))
                })
                .count()
        };
        if retired != 0 {
            // A reserved life can be retired and its capacity reused in the
            // same rule. Extend scratch on retirement, before another spawn.
            let limit = limit.saturating_add(retired);
            self.prefab_capacity = Some(limit);
            self.spawns.reserve(limit.saturating_sub(self.spawns.len()));
            self.family_edits.reserve(
                limit
                    .saturating_sub(self.spawns.len())
                    .saturating_mul(2)
                    .saturating_add(self.despawns.len())
                    .saturating_add(1),
            );
            self.staging
                .lock()
                .expect("prefab spawn staging")
                .reserve(limit);
        }
    }

    fn retiring(&self, entity: Entity) -> bool {
        if self.despawns.is_empty() {
            return false;
        }
        if self.despawns.contains(&entity) {
            return true;
        }
        self.has_ancestor(entity, |parent| self.despawns.contains(&parent))
    }

    fn has_ancestor(&self, mut entity: Entity, mut matches: impl FnMut(Entity) -> bool) -> bool {
        // A staged cycle will be refused at the barrier. The hop budget
        // keeps this synchronous answer bounded in that invalid batch.
        for _ in 0..self.family.len() + self.spawns.len() {
            let parent = self
                .family_edits
                .iter()
                .rev()
                .find_map(|edit| match *edit {
                    FamilyEdit::Move(child, parent, ..) if child == entity => Some(parent),
                    _ => None,
                })
                .unwrap_or_else(|| self.family.tree.parent(entity));
            let Some(parent) = parent else { break };
            if matches(parent) {
                return true;
            }
            entity = parent;
        }
        false
    }

    fn check(
        &mut self,
        world: &WorldRead<'_>,
        bindings: &Bindings,
        columns: &[Column],
        rule: &str,
        state: &crate::runtime::State,
    ) -> Result {
        let mut unknown: Vec<&'static str> = Vec::new();
        let [mut walks, mut hangs] = [false; 2];
        let mut check = |column: Column| {
            hangs |= column.type_id == TypeId::of::<crate::Door3d>();
            walks |= column.type_id == TypeId::of::<crate::Walker3d>()
                || column.type_id == TypeId::of::<crate::Senses3d>();
            if !columns.iter().any(|known| known.key == column.key) {
                unknown.push(column.name);
            }
        };
        for (_, value) in &self.spawns {
            value.columns(&mut check);
        }
        for (_, change) in &self.sets {
            check(change.column());
        }
        if !unknown.is_empty() {
            crate::rule::access::leave_out(rule, unknown)?;
            let known = |column: Column| columns.iter().any(|known| known.key == column.key);
            self.sets.retain(|(_, change)| known(change.column()));
        }
        if walks
            && state
                .resource::<crate::walkers3d::WalkersGround3d>()
                .is_none()
        {
            return Err(crate::walkers3d::unstepped(rule));
        }
        if hangs && state.resource::<crate::doors3d::Hung>().is_none() {
            return Err(crate::doors3d::unstepped(rule));
        }
        for (_, birth) in &self.spawns {
            for hooks in crate::physics::bodies(columns) {
                hooks.check_spawn(birth, &self.staging, rule)?;
            }
        }
        for hooks in crate::physics::bodies(columns) {
            (hooks.check_edits)(self, world, bindings, rule)?;
        }
        let real_despawns = self
            .despawns
            .iter()
            .filter(|id| world.handle(id.stable()).is_some())
            .count();
        if world.capacity() - self.family.len() + real_despawns < self.spawns.len() {
            return Err(capacity_error(rule));
        }
        Ok(())
    }

    pub(crate) fn check_body_edits<B: Rigid>(
        &mut self,
        world: &WorldRead<'_>,
        bindings: &Bindings,
        rule: &str,
    ) -> Result {
        let body_key = Column::of::<B>().key;
        let collider_key = Column::of::<B::Collider>().key;
        let transform_key = Column::of::<B::Transform>().key;
        let mut touched = Vec::new();
        for (entity, change) in &self.sets {
            let key = change.column().key;
            if (key == body_key || key == collider_key)
                && !self.despawns.contains(entity)
                && !touched.contains(entity)
            {
                touched.push(*entity);
            }
        }
        if touched.is_empty() {
            return Ok(());
        }
        let mut reshaped = Vec::new();
        for entity in touched {
            let Some(handle) = world.handle(entity.stable()) else {
                continue;
            };
            let existing_body = component::<B>(world, bindings, handle);
            let existing_collider = component::<B::Collider>(world, bindings, handle);
            let mut body = existing_body;
            let mut body_edited = false;
            let mut collider = existing_collider;
            let mut at = component(world, bindings, handle).unwrap_or(B::Transform::ORIGIN);
            for (target, change) in &self.sets {
                if *target != entity {
                    continue;
                }
                let key = change.column().key;
                if key == body_key {
                    body = change
                        .value()
                        .and_then(|v| v.downcast_ref::<Stored<B>>().map(|s| s.0));
                    body_edited = true;
                } else if key == collider_key {
                    collider = change
                        .value()
                        .and_then(|v| v.downcast_ref::<Stored<B::Collider>>().map(|s| s.0));
                } else if key == transform_key
                    && let Some(next) = change
                        .value()
                        .and_then(|v| v.downcast_ref::<Stored<B::Transform>>().map(|s| s.0))
                {
                    at = next;
                }
            }
            check_edited(rule, body, collider, at)?;
            if let (Some(body), Some(collider)) = (body, collider) {
                let updated = if body_edited {
                    let mut shaped = body.shaped_by(collider, at);
                    if existing_body.is_some() {
                        shaped.mark_support_changed();
                    }
                    shaped
                } else {
                    body.reshaped_by(existing_collider, collider, at)
                };
                reshaped.push((entity, updated));
            }
        }
        for (entity, body) in reshaped {
            self.sets
                .retain(|(target, change)| !(*target == entity && change.column().key == body_key));
            let change = self
                .pool
                .lock()
                .expect("structural edit pool")
                .component(ComponentChange(Some(Stored(body))));
            self.sets.push((entity, change));
        }
        Ok(())
    }

    pub(crate) fn submit(
        &mut self,
        world: &WorldRead<'_>,
        bindings: &Bindings,
        permit: &StructuralPermit,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) {
        candidate.staged_spawns = self.staged_spawns;
        for entity in &self.despawns {
            if let Some(handle) = world.handle(entity.stable()) {
                if candidate.state.presentation {
                    // One that `apply_family` found on a parent is there already, and counts.
                    let place = component::<Transform3d>(world, bindings, handle);
                    candidate.departed.extend(place.map(|at| (*entity, at)));
                }
                candidate.retired_entities.push(*entity);
                #[cfg(feature = "dev")]
                let mut pool = self.pool.lock().expect("structural edit pool");
                #[cfg(feature = "dev")]
                pool.makers.retired(*entity);
                candidate.staged_world_edits = true;
                edits.push(Edit::despawn(permit, handle));
            }
        }
        for (entity, value) in self.spawns.drain(..) {
            #[cfg(feature = "multiplayer")]
            let value = {
                let mut value = value;
                if let Some(newborns) = &mut candidate.newborns {
                    newborns.push(entity, value.kind());
                }
                value
            };
            candidate.spawned_entities.push(entity);
            candidate.changed_entities.push(entity);
            spawn_edit(permit, edits, candidate, entity.stable(), value);
        }
        for (entity, change) in self.sets.drain(..) {
            if self.despawns.contains(&entity) {
                self.pool
                    .lock()
                    .expect("structural edit pool")
                    .components
                    .push(change);
                continue;
            }
            if let Some(handle) = world.handle(entity.stable()) {
                let index = candidate.changes.len();
                let edit = change.edit(world, handle, bindings, index);
                if let Some(edit) = edit {
                    candidate.changed_entities.push(entity);
                    candidate.changes.push(change);
                    candidate.staged_world_edits = true;
                    edits.push(edit);
                    continue;
                }
            }
            self.pool
                .lock()
                .expect("structural edit pool")
                .components
                .push(change);
        }
    }
}

fn capacity_error(rule: &str) -> Error {
    Error::refused(
        "T0302",
        rule,
        "spawn exceeds the world's entity capacity",
        "Increase Game::max_entities(..) or despawn an entity first.",
    )
}

pub(crate) trait QueuedComponent: Send + Sync {
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn column(&self) -> Column;
    fn any(&self) -> &dyn Any;
    fn value(&self) -> Option<&dyn Any>;
    fn edit(
        &self,
        world: &WorldRead<'_>,
        handle: Handle,
        bindings: &Bindings,
        index: usize,
    ) -> Option<Edit<Candidate>>;
    /// Give an entity that is being born the new value, if there is one.
    fn fill(&self, writer: &mut EntityWriter<'_>) -> Written;
}

type Written = core::result::Result<(), RegisteredWorldError>;

struct ComponentChange<T: Data>(Option<Stored<T>>);

impl<T: Data> QueuedComponent for ComponentChange<T> {
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
    fn column(&self) -> Column {
        Column::of::<T>()
    }
    fn value(&self) -> Option<&dyn Any> {
        self.0.as_ref().map(|value| -> &dyn Any { value })
    }

    fn any(&self) -> &dyn Any {
        self.0
            .as_ref()
            .expect("only insert and replace use the value")
    }
    fn edit(
        &self,
        world: &WorldRead<'_>,
        handle: Handle,
        bindings: &Bindings,
        index: usize,
    ) -> Option<Edit<Candidate>> {
        fn value(candidate: &Candidate, index: usize) -> &dyn Any {
            candidate.changes[index].any()
        }
        let permit = bindings.write::<T>();
        let present = world.has_component(handle, self.column().key);
        match (&self.0, present) {
            (Some(next), true) => {
                let unchanged = world
                    .with(bindings.read::<T>(), handle, |current| current == next)
                    .expect("registered component on a live entity");
                (!unchanged).then(|| Edit::replace(permit, handle, index, value))
            }
            (Some(_), false) => Some(Edit::insert(permit, handle, index, value)),
            (None, true) => Some(Edit::remove(permit, handle)),
            (None, false) => None,
        }
    }
    fn fill(&self, writer: &mut EntityWriter<'_>) -> Written {
        if let Some(Stored(value)) = &self.0 {
            add(writer, value.clone())?;
        }
        Ok(())
    }
}

// SAFETY: This adapter only lends its own scratch and acquires no column loans.
#[expect(unsafe_code, reason = "trusted SDK parameter adapter")]
unsafe impl Param for Entities<'_> {
    type State = Changes;
    type Item<'t> = Entities<'t>;
    fn describe(name: &str, list: &mut ParameterList) {
        list.writer::<Changes>(name);
    }
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        state.prefabs.clone_from(&context.candidate.prefabs);
        state.staging.clone_from(&context.candidate.staging);
        state.next_entity = context.candidate.state.next_entity;
        state.reset();
        state.pool = Arc::clone(&context.candidate.edit_pool);
        if context.candidate.restored.is_some() && !state.prefabs.is_empty() {
            let world = context.world.expect("preparing structural edits");
            for &(entity, handle) in context.entities.iter() {
                if let Some(origin) =
                    component::<crate::prefab::Origin>(world, context.bindings, handle)
                    && !origin.child
                    && origin.prefab != 0
                    && !context
                        .candidate
                        .state
                        .roster
                        .iter()
                        .any(|entry| entry.character == Some(entity))
                {
                    state.kept_roots.push((entity, origin.prefab));
                }
            }
            state.level_order = Some(Arc::clone(&context.candidate.requests));
        }

        state.world_capacity = context
            .world
            .expect("preparing structural edits")
            .capacity();
        Ok(())
    }
    fn item<'t>(state: &'t mut Self::State, context: &ReadContext<'_>) -> Entities<'t> {
        state.family.bind(context);
        state.prepare_prefab_buffers();
        Entities(state, family::FamilyTransforms::bind(context))
    }
    fn journal(state: &mut Self::State, context: &mut Context<'_, '_>) -> Result {
        state.family.release_tree();
        // Return the structural scratch even if a query journal or the rule
        // itself refuses. The barrier will only apply it on a successful rule.
        std::mem::swap(context.changes, state);
        Ok(())
    }

    fn write(_: &mut Self::State, context: &mut Context<'_, '_>) -> Result {
        let state = &mut *context.changes;
        if let Some(error) = state.error.take() {
            return Err(error);
        }
        let world = context.world.as_ref().expect("authoritative rule").read();
        state.apply_family(context.candidate, &world, context.bindings)?;
        state.family_edits.clear();
        context
            .candidate
            .replaced_glyphs
            .append(&mut state.kept_glyphs);
        state.check(
            &world,
            context.bindings,
            context.columns,
            context.name,
            &context.candidate.state,
        )?;
        context.candidate.state.next_entity = state.next_entity;
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct EditPool {
    pub(crate) births: Vec<Box<dyn SpawnValue>>,
    pub(crate) components: Vec<Box<dyn QueuedComponent>>,
    prefab_buffers: Option<PrefabBuffers>,
    #[cfg(feature = "dev")]
    pub(crate) makers: crate::made::Makers,
}

struct PrefabBuffers {
    births: Vec<(Entity, Birth)>,
    edits: Vec<FamilyEdit>,
}

impl EditPool {
    fn spawn<S: Spawn>(&mut self, value: S) -> Box<dyn SpawnValue> {
        if let Some(index) = self
            .births
            .iter_mut()
            .position(|bundle| bundle.as_any_mut().is::<S>())
        {
            let mut bundle = self.births.swap_remove(index);
            *bundle
                .as_any_mut()
                .downcast_mut::<S>()
                .expect("same bundle type") = value;
            bundle
        } else {
            Box::new(value)
        }
    }

    fn component<T: Data>(&mut self, value: ComponentChange<T>) -> Box<dyn QueuedComponent> {
        if let Some(index) = self
            .components
            .iter_mut()
            .position(|edit| edit.as_any_mut().is::<ComponentChange<T>>())
        {
            let mut edit = self.components.swap_remove(index);
            *edit
                .as_any_mut()
                .downcast_mut::<ComponentChange<T>>()
                .expect("same component type") = value;
            edit
        } else {
            Box::new(value)
        }
    }
}

pub(crate) fn contains_entities(signature: &crate::rule::access::Signature) -> bool {
    signature.0.iter().any(|parameter| {
        if let crate::rule::access::Parameter::Exclusive(_, access) = parameter {
            access.id == TypeId::of::<Changes>()
        } else {
            false
        }
    })
}

enum BirthValue {
    Tuple(Box<dyn SpawnValue>),
    Prefab(Option<Arc<Prepared>>),
}

#[derive(Clone, Copy, Default)]
struct Placement {
    parent: Option<Entity>,
    part: Option<Part>,
    disabled: bool,
    defined_child: bool,
    overridden: bool,
}

pub(crate) struct Birth {
    value: BirthValue,
    /// What the spawning rule inserted or removed after the spawn: the last change to each component.
    changes: Vec<Box<dyn QueuedComponent>>,
    /// Where the family put it, after any transform among the changes.
    two: Option<Transform2d>,
    three: Option<Transform3d>,
    part: Option<Part>,
    defined_child: bool,
    overridden: bool,
    entity: Option<Entity>,
    player: Option<crate::Player>,
}

impl Birth {
    /// What it is, for telling it from what else its rule makes.
    #[cfg(feature = "multiplayer")]
    fn kind(&mut self) -> crate::game::multiplayer::prediction::births::Kind {
        use crate::game::multiplayer::prediction::births::Kind;
        match &mut self.value {
            BirthValue::Tuple(value) => Kind::Bundle((*value.as_any_mut()).type_id()),
            BirthValue::Prefab(value) => Kind::Prefab(value.as_ref().map(|value| value.key())),
        }
    }

    fn tuple(value: Box<dyn SpawnValue>) -> Self {
        Self {
            value: BirthValue::Tuple(value),
            changes: Vec::new(),
            two: None,
            three: None,
            part: None,
            defined_child: false,
            overridden: false,
            entity: None,
            player: None,
        }
    }

    pub(crate) fn recycle(mut self, pool: &mut EditPool) {
        pool.components.append(&mut self.changes);
        if let BirthValue::Tuple(value) = self.value {
            pool.births.push(value);
        }
    }

    fn set<T: Data>(&mut self, change: ComponentChange<T>, pool: &Mutex<EditPool>) {
        let column = change.column();
        if column.type_id == TypeId::of::<Transform2d>() {
            self.two = None;
        } else if column.type_id == TypeId::of::<Transform3d>() {
            self.three = None;
        }
        self.changes
            .retain(|known| known.column().key != column.key);
        let change = pool.lock().expect("structural edit pool").component(change);
        self.changes.push(change);
    }

    fn change(&self, column: Column) -> Option<&dyn QueuedComponent> {
        let found = self
            .changes
            .iter()
            .find(|known| known.column().key == column.key);
        found.map(|change| &**change)
    }

    fn columns(&self, check: &mut impl FnMut(Column)) {
        // Prepared and staged components were registered before this rule.
        if let BirthValue::Tuple(value) = &self.value {
            value.columns(check);
        }
        for change in &self.changes {
            check(change.column());
        }
    }

    /// What is wrong with a rigid body this spawn would make, if anything. A prefab as it was
    /// declared was checked at startup.
    pub(crate) fn body_fault<B: Rigid>(&self, staging: &Mutex<Staging>) -> Option<String> {
        let declared = matches!(self.value, BirthValue::Prefab(_)) && !self.overridden;
        if declared && self.changes.is_empty() {
            return None;
        }
        let body = self.get::<B>(staging);
        let collider = self.get::<B::Collider>(staging);
        if body.is_none() && collider.is_none() {
            return None;
        }
        B::fault(
            body,
            collider,
            self.get(staging).unwrap_or(B::Transform::ORIGIN),
        )
    }

    fn get<T: Component>(&self, staging: &Mutex<Staging>) -> Option<T> {
        let two = self.two.and_then(|pose| Pose::Two(pose).get());
        let three = self.three.and_then(|pose| Pose::Three(pose).get());
        if let Some(pose) = two.or(three) {
            return Some(pose);
        }
        if let Some(change) = self.change(Column::of::<T>()) {
            let value = change.value()?.downcast_ref::<Stored<T>>();
            return value.map(|value| value.0);
        }
        match &self.value {
            BirthValue::Prefab(value) => {
                if self.overridden {
                    let staging = staging.lock().expect("prefab spawn staging");
                    if let Some(value) =
                        staging.get(self.entity.expect("staged spawn"), Column::of::<T>())
                    {
                        return value.downcast_ref::<T>().copied();
                    }
                }
                value.as_ref().and_then(|value| value.get())
            }
            BirthValue::Tuple(value) => {
                let mut result = None;
                value.fields(&mut |field| {
                    if let Some(&value) = field.read().downcast_ref::<T>() {
                        result = Some(value);
                    }
                });
                result
            }
        }
    }

    /// Write this entity's body, if it has one. A rigid body meets its collider as it is born:
    /// its mass, shape, place and turn are set before any rule reads it, even when it is
    /// copied from another shaped body.
    pub(crate) fn fill_body<B: Rigid>(
        &self,
        staging: &Mutex<Staging>,
        writer: &mut EntityWriter<'_>,
    ) -> std::result::Result<bool, RegisteredWorldError> {
        let Some(body) = self.get::<B>(staging) else {
            return Ok(false);
        };
        let Some(collider) = self.get(staging) else {
            return Ok(false);
        };
        let at = self.get(staging).unwrap_or(B::Transform::ORIGIN);
        writer.add(Stored(body.shaped_by(collider, at)))?;
        Ok(true)
    }

    pub(crate) fn fill(
        &self,
        writer: &mut EntityWriter<'_>,
        staging: &Mutex<Staging>,
    ) -> std::result::Result<(), RegisteredWorldError> {
        let poses = [self.two.map(Pose::Two), self.three.map(Pose::Three)];
        let mut bodies = staging.lock().expect("prefab spawn staging").bodies;
        for body in &mut bodies {
            if let Some(hooks) = *body
                && !(hooks.spawn)(self, staging, writer)?
            {
                *body = None;
            }
        }
        let bodies = bodies.map(|hooks| hooks.map(|hooks| (hooks.body)()));
        let placed = |column: Column| {
            bodies.iter().flatten().any(|body| body.key == column.key)
                || poses
                    .iter()
                    .flatten()
                    .any(|pose| pose.column().key == column.key)
        };
        let at = |column: Column| placed(column) || self.change(column).is_some();
        match &self.value {
            BirthValue::Tuple(value)
                if self.two.is_none()
                    && self.three.is_none()
                    && self.changes.is_empty()
                    && bodies.iter().all(Option::is_none) =>
            {
                value.fill(writer)?;
            }
            BirthValue::Tuple(value) => {
                let mut result = Ok(());
                value.fields(&mut |field| {
                    if !at(field.column()) && result.is_ok() {
                        result = field.fill(writer);
                    }
                });
                result?;
            }
            BirthValue::Prefab(value) if self.overridden => {
                let staging = staging.lock().expect("prefab spawn staging");
                let entity = self.entity.expect("staged spawn");
                if let Some(value) = value {
                    value.fill(writer, self.defined_child, self.part, |column| {
                        at(column) || staging.get(entity, column).is_some()
                    })?;
                }
                staging.fill(entity, writer, at)?;
            }
            BirthValue::Prefab(value) => {
                if let Some(value) = value {
                    value.fill(writer, self.defined_child, self.part, at)?;
                }
            }
        }
        for change in &self.changes {
            if !placed(change.column()) {
                change.fill(writer)?;
            }
        }
        for pose in poses.into_iter().flatten() {
            pose.fill(writer)?;
        }
        if let Some(player) = self.player {
            writer.add(Stored(player))?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Reparent {
    World,
    Local,
    At(Pose),
}

#[derive(Clone, Copy)]
enum TransformChange {
    Two(Option<Stored<Transform2d>>),
    Three(Option<Stored<Transform3d>>),
}

#[derive(Clone, Copy)]
enum FamilyEdit {
    SetTransform(Entity, TransformChange),
    Move(Entity, Option<Entity>, Reparent, Option<Part>),
    Disable(Entity, bool),
    Retire(Entity),
}

impl Changes {
    fn apply_family(
        &mut self,
        candidate: &mut Candidate,
        world: &WorldRead<'_>,
        bindings: &Bindings,
    ) -> Result {
        if self.family_edits.is_empty() {
            self.cancel_births();
            return Ok(());
        }
        let tree = &mut candidate.state.tree;
        for index in 0..self.family_edits.len() {
            let edit = self.family_edits[index];
            match edit {
                FamilyEdit::SetTransform(entity, change) => match change {
                    TransformChange::Two(value) => self.set(entity, ComponentChange(value)),
                    TransformChange::Three(value) => self.set(entity, ComponentChange(value)),
                },
                FamilyEdit::Move(child, parent, how, part) => {
                    candidate.hierarchy_rows.invalidate();
                    let tree = Arc::make_mut(tree);
                    for entity in [Some(child), parent].into_iter().flatten() {
                        if !self.knows(entity) || self.family_retired.contains(&entity) {
                            return Err(Error::refused(
                                "T0313",
                                format!("entity {entity}"),
                                "attachment needs a live or reserved entity",
                                "Use a handle that has not been despawned.",
                            ));
                        }
                    }
                    match how {
                        Reparent::World => {
                            self.preserve_in::<Transform2d>(
                                tree,
                                child,
                                parent,
                                Pose::Two,
                                world,
                                bindings,
                            )?;
                            self.preserve_in::<Transform3d>(
                                tree,
                                child,
                                parent,
                                Pose::Three,
                                world,
                                bindings,
                            )?;
                        }
                        Reparent::At(pose) => self.place(child, pose),
                        Reparent::Local => {}
                    }
                    if let Some(parent) = parent {
                        tree.attach(child, parent, part)?;
                    } else {
                        tree.detach(child);
                    }
                    mark_changed_family(tree, child, &mut candidate.changed_entities);
                }
                FamilyEdit::Disable(entity, disabled) => {
                    if !self.family_retired.contains(&entity) {
                        candidate.hierarchy_rows.invalidate();
                        let tree = Arc::make_mut(tree);
                        tree.disable(entity, disabled);
                        mark_changed_family(tree, entity, &mut candidate.changed_entities);
                    }
                }
                FamilyEdit::Retire(entity) => {
                    let start = self.family_retired.len();
                    mark_family(tree, entity, &mut self.family_retired);
                    if !tree.empty() {
                        candidate.hierarchy_rows.invalidate();
                        if candidate.state.presentation {
                            // A part stood on what carried it, which is known only until here.
                            for &retired in &self.family_retired[start..] {
                                candidate
                                    .departed
                                    .extend(self.last_place(tree, retired, world, bindings));
                            }
                        }
                        let tree = Arc::make_mut(tree);
                        for &retired in &self.family_retired[start..] {
                            tree.retire(retired);
                        }
                    }
                }
            }
        }

        self.family_edits.clear();
        self.despawns.append(&mut self.family_retired);
        self.despawns.sort_unstable();
        self.despawns.dedup();
        self.cancel_births();
        Ok(())
    }

    fn cancel_births(&mut self) {
        if self.despawns.is_empty() {
            return;
        }
        let mut index = 0;
        while index < self.spawns.len() {
            if self.despawns.contains(&self.spawns[index].0) {
                let (_, value) = self.spawns.remove(index);
                value.recycle(&mut self.pool.lock().expect("structural edit pool"));
            } else {
                index += 1;
            }
        }
    }

    /// An entity's own transform with what this rule has asked for it.
    fn own<T: Transform>(
        &self,
        entity: Entity,
        world: &WorldRead<'_>,
        bindings: &Bindings,
    ) -> Option<T> {
        if let Some(index) = self.birth_index(entity) {
            return self.spawns[index].1.get::<T>(&self.staging);
        }
        if let Some((_, change)) = self.sets.iter().find(|(id, change)| {
            *id == entity && change.column().type_id == Column::of::<T>().type_id
        }) {
            return change
                .value()
                .and_then(|value| value.downcast_ref::<Stored<T>>())
                .map(|value| value.0);
        }
        let handle = world.handle(entity.stable())?;
        component(world, bindings, handle)
    }

    /// Where an entity that is about to go stands in the world, if it stands in 3D.
    fn last_place(
        &self,
        tree: &family::Tree,
        entity: Entity,
        world: &WorldRead<'_>,
        bindings: &Bindings,
    ) -> Option<(Entity, Transform3d)> {
        let local = |entity| self.own::<Transform3d>(entity, world, bindings);
        local(entity)?;
        Some((entity, tree.world(entity, local)))
    }

    fn preserve_in<T: Transform>(
        &mut self,
        tree: &family::Tree,
        child: Entity,
        parent: Option<Entity>,
        pose: impl FnOnce(T) -> Pose,
        world: &WorldRead<'_>,
        bindings: &Bindings,
    ) -> Result {
        let local = |entity| self.own::<T>(entity, world, bindings);
        let has_transform = |start| {
            std::iter::successors(start, |&entity| tree.parent(entity))
                .any(|entity| local(entity).is_some())
        };
        let store_transform = has_transform(Some(child)) || has_transform(parent);
        let before = tree.world(child, local);
        let parent_pose = parent.map(|entity| tree.world(entity, local));
        let local = preserve(
            parent_pose,
            before,
            child,
            parent.or_else(|| tree.parent(child)),
        )?;
        if store_transform {
            self.place(child, pose(local));
        }
        Ok(())
    }

    fn place(&mut self, entity: Entity, pose: Pose) {
        if let Some(index) = self.birth_index(entity) {
            let birth = &mut self.spawns[index].1;
            match pose {
                Pose::Two(value) => birth.two = Some(value),
                Pose::Three(value) => birth.three = Some(value),
            }
        } else {
            match pose {
                Pose::Two(value) => self.set(entity, ComponentChange(Some(Stored(value)))),
                Pose::Three(value) => self.set(entity, ComponentChange(Some(Stored(value)))),
            }
        }
    }
}

fn mark_family(tree: &family::Tree, entity: Entity, output: &mut Vec<Entity>) {
    let mut index = output.len();
    output.push(entity);
    while index < output.len() {
        let parent = output[index];
        output.extend_from_slice(tree.children(parent));
        index += 1;
    }
}

fn mark_changed_family(tree: &mut family::Tree, entity: Entity, output: &mut Vec<Entity>) {
    let start = output.len();
    mark_family(tree, entity, output);
    tree.refresh_visibility(&output[start..]);
}

impl Entities<'_> {
    /// Read the hierarchy as it stood when this rule started.
    /// ```
    /// use thrum::prelude::*;
    /// fn is_root(entities: Entities, entity: Entity) -> bool { entities.parent(entity).is_none() }
    /// ```
    pub fn parent(&self, child: Entity) -> Option<Entity> {
        self.0.family.tree.parent(child)
    }

    /// Read direct children in attachment order.
    /// ```
    /// use thrum::prelude::*;
    /// fn count_parts(entities: Entities, root: Entity) -> usize { entities.children(root).len() }
    /// ```
    pub fn children(&self, parent: Entity) -> impl ExactSizeIterator<Item = Entity> + use<> {
        self.0.family.tree.child_iter(parent)
    }

    /// Find a named child, of something spawned in this rule too, or refuse the tick when the part
    /// is missing.
    ///
    /// # Panics
    /// Only if the rule's request lock is poisoned.
    /// ```
    /// use thrum::prelude::*;
    /// fn socket(entities: Entities, parent: Entity) -> Entity { entities.part(parent, Part::new("back")) }
    /// ```
    pub fn part(&self, parent: Entity, part: Part) -> Entity {
        self.0
            .newborn_part(parent, part)
            .unwrap_or_else(|| self.0.family.part(parent, part))
    }

    /// An entity's composed 2D transform: as the rule began, and for one that this rule spawned, as it
    /// is asked for so far.
    /// ```
    /// use thrum::prelude::*;
    /// fn place(entities: Entities, entity: Entity) -> Vec2 { entities.world2d(entity).position }
    /// ```
    pub fn world2d(&self, entity: Entity) -> Transform2d {
        self.0.place_of(&self.0.places.two, entity, &|entity| {
            self.1.world2d(&self.0.family, entity)
        })
    }

    /// An entity's composed 3D transform: as the rule began, and for one that this rule spawned, as it
    /// is asked for so far.
    /// ```
    /// use thrum::prelude::*;
    /// fn place(entities: Entities, entity: Entity) -> Vec3 { entities.world3d(entity).position }
    /// ```
    pub fn world3d(&self, entity: Entity) -> Transform3d {
        self.0.place_of(&self.0.places.three, entity, &|entity| {
            self.1.world3d(&self.0.family, entity)
        })
    }

    /// Choose the parent and placement of an attachment.
    /// ```
    /// use thrum::prelude::*;
    /// fn carry(mut entities: Entities, child: Entity, socket: Entity) {
    ///     entities.attach(child).to(socket).keep_local(Transform3d::ORIGIN);
    /// }
    /// ```
    pub fn attach(&mut self, child: Entity) -> Attach<'_> {
        Attach {
            edits: self.0,
            child,
        }
    }

    /// Choose the placement of an entity to detach.
    /// ```
    /// use thrum::prelude::*;
    /// fn drop_at_hand(mut entities: Entities, child: Entity) { entities.detach(child).keep_world(); }
    /// ```
    pub fn detach(&mut self, child: Entity) -> Detach<'_> {
        Detach(Reparenting {
            edits: self.0,
            child,
            parent: None,
        })
    }

    /// Disable an entity and its descendants after this rule.
    /// ```
    /// use thrum::prelude::*;
    /// fn hide(mut entities: Entities, item: Entity) -> bool { entities.disable(item) }
    /// ```
    pub fn disable(&mut self, entity: Entity) -> bool {
        self.0.set_disabled(entity, true)
    }

    /// Enable an entity after this rule, retaining any independently disabled descendants.
    /// ```
    /// use thrum::prelude::*;
    /// fn wake(mut entities: Entities, item: Entity) -> bool { entities.enable(item) }
    /// ```
    pub fn enable(&mut self, entity: Entity) -> bool {
        self.0.set_disabled(entity, false)
    }
}

impl Changes {
    /// Where an entity stands, with what this rule asked for the ones it spawned.
    fn place_of<T: Transform>(
        &self,
        places: &Mutex<newborn::Births<T>>,
        entity: Entity,
        before: &dyn Fn(Entity) -> T,
    ) -> T {
        let mut places = places.lock().expect("places of a rule's spawns");
        places.world(self, entity, before)
    }

    /// The part of something that this rule spawned.
    fn newborn_part(&self, parent: Entity, part: Part) -> Option<Entity> {
        self.birth_index(parent)?;
        self.family_edits.iter().rev().find_map(|edit| match *edit {
            FamilyEdit::Move(child, Some(above), _, Some(named))
                if (above, named) == (parent, part) =>
            {
                Some(child)
            }
            _ => None,
        })
    }

    fn set_disabled(&mut self, entity: Entity, disabled: bool) -> bool {
        let current = self
            .family_edits
            .iter()
            .rev()
            .find_map(|edit| {
                if let FamilyEdit::Disable(id, value) = edit
                    && *id == entity
                {
                    Some(*value)
                } else {
                    None
                }
            })
            .unwrap_or_else(|| self.family.tree.explicitly_disabled(entity));
        if current == disabled || !self.knows(entity) || self.retiring(entity) {
            return false;
        }
        self.queue_family(FamilyEdit::Disable(entity, disabled));
        true
    }
}

/// An attachment awaiting its parent.
#[must_use]
/// ```
/// use thrum::prelude::*;
/// fn carry(attachment: thrum::Attach<'_>, parent: Entity) { attachment.to(parent).keep_world(); }
/// ```
pub struct Attach<'a> {
    edits: &'a mut Changes,
    child: Entity,
}

impl<'a> Attach<'a> {
    /// Choose the entity that will own the child.
    /// ```
    /// use thrum::prelude::*;
    /// fn carry(attachment: thrum::Attach<'_>, parent: Entity) { attachment.to(parent).keep_world(); }
    /// ```
    pub fn to(self, parent: Entity) -> Reparenting<'a> {
        Reparenting {
            edits: self.edits,
            child: self.child,
            parent: Some(parent),
        }
    }
}

/// An attachment or detachment awaiting placement.
#[must_use]
/// ```
/// use thrum::prelude::*;
/// fn dock(move_to: thrum::Reparenting<'_>) { move_to.keep_local(Transform2d::ORIGIN); }
/// ```
pub struct Reparenting<'a> {
    edits: &'a mut Changes,
    child: Entity,
    parent: Option<Entity>,
}

impl Reparenting<'_> {
    /// Preserve the child's world transform within the hierarchy's bound.
    /// ```
    /// fn keep_place(move_to: thrum::Reparenting<'_>) { move_to.keep_world(); }
    /// ```
    pub fn keep_world(self) {
        self.stage(Reparent::World);
    }

    /// Use the supplied pose relative to the new parent.
    /// ```
    /// use thrum::prelude::*;
    /// fn move_to_socket(move_to: thrum::Reparenting<'_>) { move_to.keep_local(Transform3d::ORIGIN); }
    /// ```
    pub fn keep_local(self, pose: impl Into<Pose>) {
        self.stage(Reparent::At(pose.into()));
    }

    fn stage(self, how: Reparent) {
        self.edits
            .queue_family(FamilyEdit::Move(self.child, self.parent, how, None));
    }
}

/// A detachment awaiting placement.
#[must_use]
/// ```
/// fn drop_at_hand(detach: thrum::Detach<'_>) { detach.keep_world(); }
/// ```
pub struct Detach<'a>(Reparenting<'a>);

impl Detach<'_> {
    /// Leave the entity at its composed world transform.
    /// ```
    /// fn keep_place(detach: thrum::Detach<'_>) { detach.keep_world(); }
    /// ```
    pub fn keep_world(self) {
        self.0.stage(Reparent::World);
    }

    /// Use the former local transform as the new world transform.
    /// ```
    /// fn become_root(detach: thrum::Detach<'_>) { detach.keep_local(); }
    /// ```
    pub fn keep_local(self) {
        self.0.stage(Reparent::Local);
    }

    /// Set the detached entity's world transform.
    /// ```
    /// use thrum::prelude::*;
    /// fn put_down(detach: thrum::Detach<'_>) { detach.at(Transform2d::at(2, 3)); }
    /// ```
    pub fn at(self, pose: impl Into<Pose>) {
        self.0.stage(Reparent::At(pose.into()));
    }
}
