use std::{
    any::TypeId,
    collections::{BTreeMap, BTreeSet},
    mem::size_of,
    sync::Arc,
};

use thrum_core::{Handle, sim::WorldRead};

use super::SaveCheck;
use crate::{
    Data, Entity, Error, Prefab, Result, Transform2d, Transform3d,
    data::{DataReader, DataWriter},
    prefab::{Fields, Origin, Prepared, SpawnPatches},
    rule::{
        access::Column,
        params::{Context, Param, ParameterList, ReadContext, ReadOnly},
    },
    runtime::ValueRef,
};

#[doc(hidden)]
pub struct At<const INDEX: usize>;
#[doc(hidden)]
pub struct Tuple<I>(std::marker::PhantomData<I>);

#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "kept data is missing required spawn component `{T}`",
    note = "include the component in the Kept type"
)]
pub trait Contains<T, I> {}
impl<T: crate::Component> Contains<T, At<0>> for T {}

macro_rules! members {
    ($all:tt; $($ty:ident $index:literal),+) => { $(members!(@one $all, $ty, $index);)+ };
    (@one ($($all:ident),+), $ty:ident, $index:literal) => {
        impl<$($all: crate::Component),+> Contains<$ty, At<$index>> for ($($all,)+) {}
    };
}
members!((A); A 0);
members!((A,B); A 0,B 1);
members!((A,B,C); A 0,B 1,C 2);
members!((A,B,C,D); A 0,B 1,C 2,D 3);
members!((A,B,C,D,E); A 0,B 1,C 2,D 3,E 4);
members!((A,B,C,D,E,F); A 0,B 1,C 2,D 3,E 4,F 5);

#[doc(hidden)]
/// Relates a prefab’s required components to the kept field’s components.
/// ```standalone_crate
/// use thrum::prelude::*;
/// prefabs! { const COIN: Prefab = "coin"; }
/// fn capture(keep: Keep<'_>) -> Kept<Transform2d> { keep.all(COIN) }
/// ```
pub trait KeptRequirements<N, I> {}
impl<N> KeptRequirements<N, ()> for () {}
impl<T: crate::Component, N: Contains<T, I>, I> KeptRequirements<N, AtIndex<I>> for T {}
#[doc(hidden)]
pub struct AtIndex<I>(std::marker::PhantomData<I>);

macro_rules! requirements {
    ($($t:ident $i:ident),+) => {
        impl<N, $($t: crate::Component, $i),+> KeptRequirements<N, Tuple<($($i,)+)>> for ($($t,)+)
        where $(N: Contains<$t, $i>,)+ {}
    };
}
requirements!(A Ia);
requirements!(A Ia, B Ib);
requirements!(A Ia, B Ib, C Ic);
requirements!(A Ia, B Ib, C Ic, D Id);
requirements!(A Ia, B Ib, C Ic, D Id, E Ie);
requirements!(A Ia, B Ib, C Ic, D Id, E Ie, F If);

/// A prefab or tuple of prefabs accepted by a kept field.
#[doc(hidden)]
/// ```standalone_crate
/// use thrum::prelude::*;
/// prefabs! { const COIN: Prefab = "coin"; }
/// fn capture(keep: Keep<'_>) -> Kept<Transform2d> { keep.all(COIN) }
/// ```
pub trait KeptPrefabs<N, I> {
    #[doc(hidden)]
    /// Resolve the portable names of the prefabs selected by a capture.
    /// ```standalone_crate
    /// use thrum::prelude::*;
    /// prefabs! { const COIN: Prefab = "coin"; }
    /// fn capture(keep: Keep<'_>) -> Kept<Transform2d> { keep.all(COIN) }
    /// ```
    fn names(self, add: &mut impl FnMut(&'static str, u128));
}

impl<N, Need: KeptRequirements<N, I>, I> KeptPrefabs<N, I> for Prefab<Need> {
    fn names(self, add: &mut impl FnMut(&'static str, u128)) {
        add(self.kept_name(), self.kept_key());
    }
}

macro_rules! prefabs {
    ($($p:ident $i:ident $index:tt),+) => {
        impl<N, $($p: KeptPrefabs<N, $i>, $i),+> KeptPrefabs<N, Tuple<($($i,)+)>> for ($($p,)+) {
            fn names(self, add: &mut impl FnMut(&'static str, u128)) {
                $(self.$index.names(add);)+
            }
        }
    };
}
prefabs!(A Ia 0, B Ib 1);
prefabs!(A Ia 0, B Ib 1, C Ic 2);
prefabs!(A Ia 0, B Ib 1, C Ic 2, D Id 3);
prefabs!(A Ia 0, B Ib 1, C Ic 2, D Id 3, E Ie 4);
prefabs!(A Ia 0, B Ib 1, C Ic 2, D Id 3, E Ie 4, F If 5);

/// A typed group of entities that belongs to a run save, not the live world.
///
/// ```
/// use thrum::prelude::*;
/// let coins = Kept::<Transform2d>::none();
/// assert_eq!(coins, Kept::none());
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Kept<N> {
    names: Vec<String>,
    rows: Vec<KeptRow<N>>,
    error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct KeptRow<N> {
    name: u32,
    key: u32,
    parent: Option<u32>,
    disabled: bool,
    position: Option<(Option<Transform2d>, Option<Transform3d>)>,
    value: N,
}

impl<N> Kept<N> {
    /// Supply an empty field that does not replace any prefab.
    ///
    /// ```
    /// let _ = thrum::Kept::<thrum::Transform2d>::none();
    /// ```
    pub const fn none() -> Self {
        Self {
            names: Vec::new(),
            rows: Vec::new(),
            error: None,
        }
    }

    /// Convert the kept values in a save version conversion.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _next = Kept::<Transform2d>::none().map(|pos| (pos,));
    /// ```
    pub fn map<M>(self, mut convert: impl FnMut(N) -> M) -> Kept<M> {
        Kept {
            names: self.names,
            error: self.error,
            rows: self
                .rows
                .into_iter()
                .map(|row| KeptRow {
                    name: row.name,
                    key: row.key,
                    parent: row.parent,
                    disabled: row.disabled,
                    position: row.position,
                    value: convert(row.value),
                })
                .collect(),
        }
    }

    /// Rename a kept prefab during a save version conversion.
    ///
    /// ```standalone_crate
    /// use thrum::prelude::*;
    /// prefabs! { const HUSK: Prefab = "husk"; }
    /// let _next = Kept::<Transform2d>::none().renamed("warden", HUSK);
    /// ```
    #[must_use]
    pub fn renamed<I>(mut self, old: &str, new: impl KeptPrefabs<N, I>) -> Self {
        new.names(&mut |name, _| {
            for held in &mut self.names {
                if held == old {
                    *held = name.into();
                }
            }
        });
        self
    }
}

#[expect(private_bounds, reason = "only SDK component bundles can be kept")]
impl<N: Data + Fields> Kept<N> {
    #[doc(hidden)]
    /// The wire layout of a kept field.
    /// ```
    /// assert_ne!(thrum::Kept::<thrum::Transform2d>::__LAYOUT, 0);
    /// ```
    pub const __LAYOUT: u128 = crate::__derive::schema_id("thrum::Kept v1", &[N::SAVED_ID]);

    #[doc(hidden)]
    /// The layout written before a save's identity left out how its fields are declared.
    /// ```
    /// assert_ne!(thrum::Kept::<thrum::Transform2d>::__FORMER_LAYOUT, 0);
    /// ```
    pub const __FORMER_LAYOUT: u128 = crate::__derive::schema_id("thrum::Kept v1", &[N::SCHEMA_ID]);

    #[doc(hidden)]
    /// Collect the component columns read during capture.
    /// ```
    /// let mut columns = Vec::new();
    /// thrum::Kept::<thrum::Transform2d>::__columns(&mut columns);
    /// assert_eq!(columns.len(), 1);
    /// ```
    pub fn __columns(columns: &mut Vec<Column>) {
        N::field_columns(&mut |column| {
            if !columns.iter().any(|known| known.key == column.key) {
                columns.push(column);
            }
        });
    }

    #[doc(hidden)]
    /// Write an encoded kept field.
    /// ```
    /// fn write(out: &mut thrum::__derive::DataWriter<'_, '_>) -> thrum::Result {
    ///     thrum::Kept::<thrum::Transform2d>::none().__write("coins", out)
    /// }
    /// ```
    pub fn __write(&self, field: &str, writer: &mut DataWriter<'_, '_>) -> Result {
        if let Some(error) = &self.error {
            return Err(Error::invalid(field, error));
        }
        let length =
            |len| u32::try_from(len).map_err(|_| Error::invalid(field, "too many kept values"));
        length(self.names.len())?.write(writer);
        for name in &self.names {
            length(name.len())?.write(writer);
            writer.digest.bytes(name.as_bytes());
        }
        length(self.rows.len())?.write(writer);
        for row in &self.rows {
            row.name.write(writer);
            row.key.write(writer);
            row.parent.write(writer);
            row.disabled.write(writer);
            row.position.write(writer);
            row.value.write(writer);
        }
        Ok(())
    }

    #[doc(hidden)]
    /// Decode a kept field and report problems under its name.
    /// ```
    /// fn read(input: &mut thrum::__derive::DataReader<'_, '_>) -> thrum::Result<thrum::Kept<thrum::Transform2d>> {
    ///     thrum::Kept::<thrum::Transform2d>::__read("coins", input)
    /// }
    /// ```
    pub fn __read(field: &'static str, reader: &mut DataReader<'_, '_>) -> Result<Self> {
        let invalid = |why| Error::invalid(field, why);
        let count = super::read_save_data::<u32>(reader, field)? as usize;
        reader
            .0
            .charge_allocation(count.saturating_mul(size_of::<String>()))
            .map_err(|_| invalid("too many kept names"))?;
        let mut names = Vec::with_capacity(count);
        for _ in 0..count {
            let len = super::read_save_data::<u32>(reader, field)? as usize;
            reader
                .0
                .charge_allocation(len)
                .map_err(|_| invalid("kept name is too long"))?;
            let mut bytes = Vec::with_capacity(len);
            for _ in 0..len {
                bytes.push(u8::read(reader).map_err(|_| invalid("kept name is truncated"))?);
            }
            names.push(String::from_utf8(bytes).map_err(|_| invalid("kept name is not UTF-8"))?);
        }
        let count = super::read_save_data::<u32>(reader, field)? as usize;
        // Decoded rows are larger than their wire representation. Charge their
        // full host size before allocating, within the reader's separate heap budget.
        reader
            .0
            .charge_allocation(count.saturating_mul(size_of::<KeptRow<N>>()))
            .map_err(|_| invalid("too many kept entities"))?;
        let mut rows = Vec::with_capacity(count);
        for _ in 0..count {
            let name = super::read_save_data(reader, field)?;
            let key = super::read_save_data(reader, field)?;
            let parent = super::read_save_data(reader, field)?;
            let disabled = super::read_save_data(reader, field)?;
            let position = super::read_save_data(reader, field)?;
            let value = super::read_save_data(reader, field)?;
            if name as usize >= names.len() {
                return Err(invalid("a kept entity has no prefab name"));
            }
            rows.push(KeptRow {
                name,
                key,
                parent,
                disabled,
                position,
                value,
            });
        }
        Ok(Self {
            names,
            rows,
            error: None,
        })
    }

    #[doc(hidden)]
    /// Check the names and components against the current game.
    /// ```
    /// fn check(catalogs: &thrum::__derive::SaveCheck<'_>) -> thrum::Result {
    ///     thrum::Kept::<thrum::Transform2d>::none().__check("coins", catalogs)
    /// }
    /// ```
    pub fn __check(&self, field: &str, check: &SaveCheck<'_>) -> Result {
        if let Some(error) = &self.error {
            return Err(Error::invalid(field, error));
        }
        if self.names.is_empty() {
            return Ok(());
        }
        let catalog = check
            .prefabs
            .ok_or_else(|| Error::invalid(field, "no prefab catalog"))?;
        let mut columns = Vec::new();
        N::field_columns(&mut |column| columns.push(column.key));
        for name in &self.names {
            let prefab = catalog
                .named(name)
                .map_err(|error| Error::invalid(field, error.to_string()))?;
            if let Some(missing) = prefab
                .required()
                .iter()
                .find(|required| !columns.contains(&required.key))
            {
                return Err(Error::invalid(
                    field,
                    format!(
                        "kept prefab {name} is missing required component {}",
                        missing.name
                    ),
                ));
            }
        }
        for row in &self.rows {
            check.data(field, &row.value)?;
            check.data(field, &row.position)?;
        }
        Ok(())
    }

    #[doc(hidden)]
    /// Stage this field’s entities for scene entry.
    /// ```
    /// let mut next = thrum::__derive::Respawn::default();
    /// thrum::Kept::<thrum::Transform2d>::none().__prepare("coins", &mut next).unwrap();
    /// ```
    pub fn __prepare(&self, field: &str, out: &mut Respawn) -> Result {
        if let Some(error) = &self.error {
            return Err(Error::invalid(field, error));
        }
        out.names.extend(self.names.iter().cloned());
        for row in &self.rows {
            let name = self
                .names
                .get(row.name as usize)
                .ok_or_else(|| Error::invalid(field, "a kept entity has no prefab name"))?;
            let mut fields = Vec::new();
            row.value
                .fields(&mut |field| fields.push(field.copy_field()));
            out.rows.push(SpawnRow {
                name: name.clone(),
                key: row.key,
                parent: row.parent,
                disabled: row.disabled,
                position: row.position,
                fields,
            });
        }
        Ok(())
    }
}

/// Read the prefab roots a capture may keep.
///
/// ```standalone_crate
/// use thrum::prelude::*;
/// prefabs! { const COIN: Prefab = "coin"; }
/// fn capture(keep: Keep) -> Kept<Transform2d> { keep.all(COIN) }
/// ```
pub struct Keep<'a>(&'a KeepState);

impl Keep<'_> {
    /// Capture the named prefab roots that exist at the committed tick.
    ///
    /// ```standalone_crate
    /// use thrum::prelude::*;
    /// #[derive(Component)] struct Rock(u32);
    /// prefabs! { const STONE: Prefab<Rock> = "stone"; }
    /// fn capture(keep: Keep) -> Kept<(Transform2d, Rock)> { keep.all(STONE) }
    /// ```
    ///
    /// ```compile_fail
    /// use thrum::prelude::*;
    /// #[derive(Component)] struct Rock(u32);
    /// prefabs! { const STONE: Prefab<Rock> = "stone"; }
    /// fn wrong(keep: Keep) -> Kept<Transform2d> { keep.all(STONE) }
    /// ```
    #[expect(
        private_bounds,
        reason = "the captured values must be SDK component bundles"
    )]
    pub fn all<N: Data + KeptComponents, I>(&self, prefabs: impl KeptPrefabs<N, I>) -> Kept<N> {
        let mut kept = Kept::none();
        let mut names = Vec::new();
        prefabs.names(&mut |name, key| {
            if !names.contains(&key) {
                names.push(key);
                kept.names.push(name.into());
            }
        });
        for row in &self.0.rows {
            let Some(name) = names.iter().position(|name| *name == row.prefab) else {
                continue;
            };
            let value = match N::from_values(&row.components) {
                Ok(value) => value,
                Err(missing) => {
                    kept.error = Some(format!(
                        "prefab {}, entity {:?}, missing component {missing}",
                        kept.names[name], row.entity
                    ));
                    break;
                }
            };
            let Ok(name) = u32::try_from(name) else {
                kept.error = Some("too many prefab names in one field".into());
                break;
            };
            kept.rows.push(KeptRow {
                name,
                key: row.key,
                parent: row.parent,
                disabled: row.disabled,
                value,
                position: row.position,
            });
        }
        kept
    }
}

pub(crate) trait KeptComponents: Sized {
    fn from_values(values: &[(TypeId, ValueRef)]) -> std::result::Result<Self, &'static str>;
}

impl KeptComponents for () {
    fn from_values(_: &[(TypeId, ValueRef)]) -> std::result::Result<Self, &'static str> {
        Ok(())
    }
}

impl<T: crate::Component> KeptComponents for T {
    fn from_values(values: &[(TypeId, ValueRef)]) -> std::result::Result<Self, &'static str> {
        values
            .iter()
            .find(|(kind, _)| *kind == TypeId::of::<T>())
            .and_then(|(_, value)| value.any().downcast_ref::<T>())
            .copied()
            .ok_or(crate::names::type_name::<T>())
    }
}

macro_rules! components {
    ($($ty:ident),+) => {
        impl<$($ty: crate::Component),+> KeptComponents for ($($ty,)+) {
            fn from_values(values: &[(TypeId, ValueRef)]) -> std::result::Result<Self, &'static str> {
                Ok(($($ty::from_values(values)?,)+))
            }
        }
    };
}
components!(A);
components!(A, B);
components!(A, B, C);
components!(A, B, C, D);
components!(A, B, C, D, E);
components!(A, B, C, D, E, F);

#[doc(hidden)]
#[derive(Default)]
/// Scratch for reading a world through a capture’s `Keep` parameter.
/// ```standalone_crate
/// use thrum::prelude::*;
/// prefabs! { const COIN: Prefab = "coin"; }
/// fn capture(keep: Keep<'_>) -> Kept<Transform2d> { keep.all(COIN) }
/// ```
pub struct KeepState {
    rows: Vec<CaptureRow>,
}
struct CaptureRow {
    entity: Entity,
    prefab: u128,
    key: u32,
    parent: Option<u32>,
    position: Option<(Option<Transform2d>, Option<Transform3d>)>,
    disabled: bool,
    components: Vec<(TypeId, ValueRef)>,
}

// SAFETY: Own the snapshot in scratch, with no component loans during the callback.
#[expect(unsafe_code, reason = "trusted SDK kept snapshot")]
unsafe impl Param for Keep<'_> {
    type State = KeepState;
    type Item<'a> = Keep<'a>;

    fn describe(_: &str, list: &mut ParameterList) {
        list.family();
        list.0.0.push(crate::rule::access::Parameter::Keep);
    }

    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        state.rows.clear();
        let candidate = context.candidate;
        if candidate.prefabs.is_empty() {
            return Ok(());
        }
        let world = context.world.expect("preparing a kept capture");
        let bindings = context.bindings;
        let tree = &candidate.state.tree;
        let directory = context.entities;
        let handle_for = |entity| {
            directory
                .binary_search_by_key(&entity, |row| row.0)
                .ok()
                .map(|index| directory[index].1)
        };
        for (index, &(entity, handle)) in directory.iter().enumerate() {
            let Some(origin) = component::<Origin>(world, bindings, handle) else {
                continue;
            };
            if origin.child
                || origin.prefab == 0
                || candidate
                    .state
                    .roster
                    .iter()
                    .any(|seat| seat.character == Some(entity))
            {
                continue;
            }
            let parent = tree.parent(entity);
            let position = parent.map(|_| {
                let two = component::<Transform2d>(world, bindings, handle).map(|_| {
                    tree.world(entity, |entity| {
                        component(world, bindings, handle_for(entity)?)
                    })
                });
                let three = component::<Transform3d>(world, bindings, handle).map(|_| {
                    tree.world(entity, |entity| {
                        component(world, bindings, handle_for(entity)?)
                    })
                });
                (two, three)
            });
            state.rows.push(CaptureRow {
                entity,
                prefab: origin.prefab,
                key: u32::try_from(index).expect("entity capacity fits u32"),
                parent: parent
                    .and_then(|parent| directory.binary_search_by_key(&parent, |row| row.0).ok())
                    .and_then(|index| u32::try_from(index).ok()),
                position,
                disabled: tree.explicitly_disabled(entity),
                components: context
                    .columns
                    .iter()
                    .filter_map(|column| {
                        (column.keep)(bindings, world, handle).map(|value| (column.type_id, value))
                    })
                    .collect(),
            });
        }
        Ok(())
    }

    fn item<'a>(state: &'a mut Self::State, _: &ReadContext<'_>) -> Self::Item<'a> {
        Keep(state)
    }
    fn journal(state: &mut Self::State, _: &mut Context<'_, '_>) -> Result {
        state.rows.clear();
        Ok(())
    }
}

impl ReadOnly for Keep<'_> {}

pub(crate) fn component<T: Data + Copy>(
    world: &WorldRead<'_>,
    bindings: &crate::rule::access::Bindings,
    handle: Handle,
) -> Option<T> {
    let permit = bindings.try_read::<T>()?;
    world.with(permit, handle, |stored| stored.0).ok()
}

#[doc(hidden)]
#[derive(Default)]
/// Prepared kept-entity data for one restore.
/// ```
/// let _restore = thrum::__derive::Respawn::default();
/// ```
pub struct Respawn {
    names: BTreeSet<String>,
    rows: Vec<SpawnRow>,
}
struct SpawnRow {
    name: String,
    key: u32,
    parent: Option<u32>,
    disabled: bool,
    position: Option<(Option<Transform2d>, Option<Transform3d>)>,
    fields: Vec<Box<dyn crate::prefab::Field>>,
}

impl Respawn {
    pub(crate) fn run(self, changes: &mut crate::entity::Changes) -> Result {
        let catalog = Arc::clone(&changes.prefabs);
        let mut names = BTreeSet::new();
        for name in &self.names {
            names.insert(catalog.named(name)?.key());
        }
        let mut keys = BTreeMap::new();
        for (index, row) in self.rows.iter().enumerate() {
            if keys.insert(row.key, index).is_some() {
                return Err(Error::invalid(
                    &row.name,
                    "an entity is kept in more than one field",
                ));
            }
        }
        changes.retire_kept(&names);
        let mut spawned = BTreeMap::new();
        let mut visiting = BTreeSet::new();
        for index in 0..self.rows.len() {
            let mut next = index;
            let mut path = Vec::new();
            while !spawned.contains_key(&self.rows[next].key) {
                let row = &self.rows[next];
                if !visiting.insert(next) {
                    return Err(Error::invalid(
                        &row.name,
                        "kept parent chain contains a cycle",
                    ));
                }
                path.push(next);
                let Some(&parent) = row.parent.and_then(|parent| keys.get(&parent)) else {
                    break;
                };
                next = parent;
            }
            while let Some(next) = path.pop() {
                visiting.remove(&next);
                let row = &self.rows[next];
                let parent = row.parent.and_then(|parent| spawned.get(&parent)).copied();
                let mut prefab: Prepared = (*catalog.named(&row.name)?).clone();
                for field in &row.fields {
                    SpawnPatches::set(&mut prefab, field.as_ref())?;
                }
                if parent.is_none()
                    && let Some((two, three)) = row.position
                {
                    if let Some(two) = two {
                        SpawnPatches::set(&mut prefab, &crate::data::Stored(two))?;
                    }
                    if let Some(three) = three {
                        SpawnPatches::set(&mut prefab, &crate::data::Stored(three))?;
                    }
                }
                let entity = changes.spawn_kept(&Arc::new(prefab), parent, row.disabled)?;
                spawned.insert(row.key, entity);
            }
        }
        Ok(())
    }
}
