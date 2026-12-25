use std::{any::TypeId, collections::HashMap, marker::PhantomData, slice, sync::Arc};

use smallvec::SmallVec;
use thrum_core::{
    Handle,
    profile::StateEncode,
    sim::{ColumnRead, Executor, PublicationPage, RuleColumn, WorldRead},
};

#[cfg(feature = "dev")]
use crate::fault;
use crate::{
    Component, Entity, Error, Pose2d, Pose3d, Result, Transform2d, Transform3d,
    data::{FrameComponent, Stored, WritableComponent},
    entity::family::Tree,
    frame::{
        EventCursor, FrameArgument, FrameContext,
        standing::{Jumped, Showing},
    },
    physics::settle_written,
};

use super::{
    access::{AccessColumn, Bindings, Column, Loans, Parameter, Projection},
    params::{Context, Param, ParameterList, ReadContext, ReadOnly},
};

/// Select entities that carry a component.
/// ```
/// use thrum::{Component, Query, With};
/// #[derive(Component)] struct Hero;
/// fn one(query: Query<(), With<Hero>>) -> bool { query.count() == 1 }
/// ```
pub struct With<T: Component>(PhantomData<T>);

/// Select entities that lack a component.
/// ```
/// use thrum::{Component, Query, Without};
/// #[derive(Component)] struct Exhausted;
/// fn can_run(query: Query<(), Without<Exhausted>>) -> bool { !query.is_empty() }
/// ```
pub struct Without<T: Component>(PhantomData<T>);

/// Select entities that are disabled directly or through an ancestor.
/// ```
/// use thrum::prelude::*;
/// fn sleepers(query: Query<Entity, Disabled>) -> u32 { query.count() }
/// ```
pub struct Disabled;

/// Include enabled and disabled entities in one query.
/// ```
/// use thrum::prelude::*;
/// fn all_lives(query: Query<Entity, WithDisabled>) -> u32 { query.count() }
/// ```
pub struct WithDisabled;

/// The rows that match one rule parameter, in spawn order.
/// ```
/// use thrum::{Component, Query};
/// #[derive(Component)] struct Health(u32);
/// fn heal(mut health: Query<&mut Health>) {
///     for health in &mut health { health.0 += 1; }
/// }
/// ```
pub struct Query<'a, D: QueryData, F: Filter = ()> {
    rows: &'a mut [Row<D::Owned>],
    child_rows: &'a HashMap<Entity, usize>,
    tree: Arc<Tree>,
    columns: D::Columns,
    executor: Executor,
    filter: PhantomData<F>,
    characters: SmallVec<[(crate::Player, Entity); crate::player::FIRST_SEATS]>,
}

impl<D: QueryData, F: Filter> Query<'_, D, F> {
    /// Iterate through shared views of the matching rows.
    /// ```
    /// use thrum::{Component, Query};
    /// #[derive(Component)] struct Health(u32);
    /// fn total(health: Query<&Health>) -> u32 { health.iter().map(|health| health.0).sum() }
    /// ```
    pub fn iter(&self) -> impl ExactSizeIterator<Item = D::Read<'_>> {
        self.into_iter()
    }

    /// Iterate through the matching rows with the access declared by this query.
    /// ```
    /// use thrum::{Component, Query};
    /// #[derive(Component)] struct Health(u32);
    /// fn heal(mut health: Query<&mut Health>) {
    ///     health.iter_mut().for_each(|health| health.0 += 1);
    /// }
    /// ```
    pub fn iter_mut(&mut self) -> IterMut<'_, D> {
        IterMut {
            rows: self.rows.iter_mut(),
            columns: &self.columns,
            #[cfg(feature = "dev")]
            hand: fault::hand(),
        }
    }

    /// Access matching direct children in the order they were attached.
    ///
    /// ```
    /// use thrum::{Component, Entity, Query};
    /// #[derive(Component)] struct Health(u32);
    /// fn heal(mut query: Query<&mut Health>, parent: Entity) {
    ///     for health in query.under(parent) { health.0 += 1; }
    /// }
    /// ```
    #[expect(
        unsafe_code,
        reason = "ordered iteration lends each distinct child row at most once"
    )]
    pub fn under(&mut self, parent: Entity) -> impl Iterator<Item = D::Item<'_>> + '_ {
        let rows = self.rows.as_mut_ptr();
        let child_rows = self.child_rows;
        let columns = &self.columns;
        #[cfg(feature = "dev")]
        let mut hand = fault::hand();
        self.tree.children(parent).iter().filter_map(move |&child| {
            let row = rows.wrapping_add(*child_rows.get(&child)?);
            #[cfg(feature = "dev")]
            hand.hold(Some(child));
            // SAFETY: The index was built from these rows. The parent's child
            // list is unique, so earlier items cannot borrow this row.
            let row = unsafe { &mut *row };
            Some(D::item(columns, child, row.physical, &mut row.data))
        })
    }

    /// Read the matching item for this entity.
    /// ```
    /// use thrum::{Component, Entity, Query};
    /// #[derive(Component)] struct Health(u32);
    /// fn living(query: Query<&Health>, entity: Entity) -> bool {
    ///     query.get(entity).is_some_and(|health| health.0 > 0)
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn get(&self, entity: impl Into<Option<Entity>>) -> Option<D::Read<'_>> {
        let index = self.index(entity.into()?)?;
        let row = &self.rows[index];
        Some(D::read(&self.columns, row.entity, row.physical, &row.data))
    }

    /// Find this player's assigned character among the query's matching rows.
    ///
    /// ```
    /// use thrum::{Entity, Player, Query};
    /// fn hero(query: Query<'_, Entity>, player: Player) -> Option<Entity> { query.of_player(player) }
    /// ```
    pub fn of_player(&self, player: crate::Player) -> Option<D::Read<'_>> {
        let (_, character) = self.characters.iter().find(|(owner, _)| *owner == player)?;
        self.get(*character)
    }

    /// Access the matching item for this entity.
    /// ```
    /// use thrum::{Component, Entity, Query};
    /// #[derive(Component)] struct Health(u32);
    /// fn heal(mut query: Query<&mut Health>, entity: Entity) {
    ///     if let Some(health) = query.get_mut(entity) { health.0 += 1; }
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn get_mut(&mut self, entity: impl Into<Option<Entity>>) -> Option<D::Item<'_>> {
        let index = self.index(entity.into()?)?;
        let row = &mut self.rows[index];
        Some(D::item(
            &self.columns,
            row.entity,
            row.physical,
            &mut row.data,
        ))
    }

    /// Access two distinct matching rows at once, in argument order.
    /// ```
    /// use thrum::{Component, Entity, Query};
    /// #[derive(Component)] struct Health(u32);
    /// fn copy(mut query: Query<&mut Health>, from: Entity, to: Entity) {
    ///     if let Some((from, to)) = query.pair_mut(from, to) { to.0 = from.0; }
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn pair_mut(&mut self, a: Entity, b: Entity) -> Option<(D::Item<'_>, D::Item<'_>)> {
        let [a, b] = [self.index(a)?, self.index(b)?];
        let [a, b] = self.rows.get_disjoint_mut([a, b]).ok()?;
        Some((
            D::item(&self.columns, a.entity, a.physical, &mut a.data),
            D::item(&self.columns, b.entity, b.physical, &mut b.data),
        ))
    }

    /// The number of matching entities.
    /// ```
    /// fn count(query: thrum::Query<thrum::Entity>) -> u32 { query.count() }
    /// ```
    pub fn count(&self) -> u32 {
        u32::try_from(self.rows.len()).unwrap_or(u32::MAX)
    }

    /// Whether there are zero matching entities.
    /// ```
    /// fn empty(query: thrum::Query<thrum::Entity>) -> bool { query.is_empty() }
    /// ```
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Run independent work over the matching rows using the engine executor.
    /// ```
    /// use thrum::{Component, Query};
    /// #[derive(Component)] struct Health(u32);
    /// fn heal(mut query: Query<&mut Health>) { query.par_each(|health| health.0 += 1); }
    /// ```
    pub fn par_each(&mut self, run: impl Fn(D::Item<'_>) + Send + Sync) {
        let columns = &self.columns;
        #[cfg(feature = "dev")]
        let run = {
            let lent = fault::lend();
            move |entity, item: D::Item<'_>| lent.on(entity, || run(item))
        };
        #[cfg(not(feature = "dev"))]
        let run = |_: Entity, item: D::Item<'_>| run(item);
        if let Some(writes) = crate::space::path::writes() {
            self.executor.for_each_query_row(self.rows, |row| {
                crate::space::path::scope(writes.clone(), || {
                    let item = D::item(columns, row.entity, row.physical, &mut row.data);
                    run(row.entity, item);
                });
            });
        } else {
            self.executor.for_each_query_row(self.rows, |row| {
                let item = D::item(columns, row.entity, row.physical, &mut row.data);
                run(row.entity, item);
            });
        }
    }

    #[cfg_attr(feature = "dev", track_caller)]
    fn index(&self, entity: Entity) -> Option<usize> {
        let found = self.rows.binary_search_by_key(&entity, |row| row.entity);
        #[cfg(feature = "dev")]
        if found.is_err() {
            fault::missing(entity);
        }
        found.ok()
    }
}

/// Mutable traversal of a query's matching rows.
/// ```
/// fn visit(mut query: thrum::Query<thrum::Entity>) {
///     for entity in &mut query { let _ = entity; }
/// }
/// ```
pub struct IterMut<'a, D: QueryData> {
    rows: slice::IterMut<'a, Row<D::Owned>>,
    columns: &'a D::Columns,
    #[cfg(feature = "dev")]
    hand: fault::Hand,
}

impl<'a, D: QueryData> Iterator for IterMut<'a, D> {
    type Item = D::Item<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let row = self.rows.next();
        #[cfg(feature = "dev")]
        self.hand.hold(row.as_ref().map(|row| row.entity));
        row.map(|row| D::item(self.columns, row.entity, row.physical, &mut row.data))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.rows.size_hint()
    }
}

impl<D: QueryData> ExactSizeIterator for IterMut<'_, D> {}

impl<'b, D: QueryData, F: Filter> IntoIterator for &'b mut Query<'_, D, F> {
    type Item = D::Item<'b>;
    type IntoIter = IterMut<'b, D>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

/// Shared traversal of a query's matching rows.
/// ```
/// fn visit(query: thrum::Query<thrum::Entity>) {
///     for entity in &query { let _ = entity; }
/// }
/// ```
pub struct Iter<'a, D: QueryData> {
    rows: slice::Iter<'a, Row<D::Owned>>,
    columns: &'a D::Columns,
    #[cfg(feature = "dev")]
    hand: fault::Hand,
}

impl<'a, D: QueryData> Iterator for Iter<'a, D> {
    type Item = D::Read<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let row = self.rows.next();
        #[cfg(feature = "dev")]
        self.hand.hold(row.map(|row| row.entity));
        row.map(|row| D::read(self.columns, row.entity, row.physical, &row.data))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.rows.size_hint()
    }
}

impl<D: QueryData> ExactSizeIterator for Iter<'_, D> {}

impl<'b, D: QueryData, F: Filter> IntoIterator for &'b Query<'_, D, F> {
    type Item = D::Read<'b>;
    type IntoIter = Iter<'b, D>;

    fn into_iter(self) -> Self::IntoIter {
        Iter {
            rows: self.rows.iter(),
            columns: &self.columns,
            #[cfg(feature = "dev")]
            hand: fault::hand(),
        }
    }
}

/// Exactly one query match, checked before the rule is called.
/// ```
/// use thrum::{Component, Single};
/// #[derive(Component)] struct Hero(u32);
/// fn hero_health(hero: Single<&Hero>) -> u32 { hero.0 }
/// ```
pub struct Single<'a, D: QueryData, F: Filter = ()> {
    item: D::Item<'a>,
    filter: PhantomData<F>,
}

impl<'a, D: QueryData, F: Filter> Single<'a, D, F> {
    /// Take the projection out of the single match.
    /// ```
    /// use thrum::{Component, Entity, Single};
    /// #[derive(Component)] struct Hero;
    /// fn find(hero: Single<(Entity, &Hero)>) -> Entity { hero.into_inner().0 }
    /// ```
    pub fn into_inner(self) -> D::Item<'a> {
        self.item
    }
}

impl<F: Filter> std::ops::Deref for Single<'_, Entity, F> {
    type Target = Entity;
    fn deref(&self) -> &Entity {
        &self.item
    }
}

impl<T: Component, F: Filter> std::ops::Deref for Single<'_, &T, F> {
    type Target = T;
    fn deref(&self) -> &T {
        self.item
    }
}

/// Where a frame function sees something drawn, which is no component of the world.
impl<F: Filter> std::ops::Deref for Single<'_, &Pose2d, F> {
    type Target = Pose2d;
    fn deref(&self) -> &Pose2d {
        self.item
    }
}

impl<F: Filter> std::ops::Deref for Single<'_, &Pose3d, F> {
    type Target = Pose3d;
    fn deref(&self) -> &Pose3d {
        self.item
    }
}

impl<T: WritableComponent, F: Filter> std::ops::Deref for Single<'_, &mut T, F> {
    type Target = T;
    fn deref(&self) -> &T {
        self.item
    }
}

impl<T: WritableComponent, F: Filter> std::ops::DerefMut for Single<'_, &mut T, F> {
    fn deref_mut(&mut self) -> &mut T {
        self.item
    }
}

/// Data projected for one matching query row.
/// ```
/// use thrum::{Query, QueryData};
/// fn count<D: QueryData>(query: Query<'_, D>) -> u32 { query.count() }
/// ```
#[expect(private_bounds, reason = "only the SDK can define a query projection")]
pub trait QueryData: sealed::Data<Owned = Self::RowData> {
    /// Reusable data held for one matching row.
    /// ```
    /// use thrum::{Entity, QueryData};
    /// let _: <Entity as QueryData>::RowData = Default::default();
    /// ```
    type RowData: Default + Send + 'static;
    /// A shared view of one row.
    /// ```
    /// use thrum::{Entity, Query, QueryData};
    /// fn first<'a>(query: &'a Query<'_, Entity>) -> Option<<Entity as QueryData>::Read<'a>> {
    ///     query.iter().next()
    /// }
    /// ```
    type Read<'a>;
    /// A view with the access declared by the query.
    /// ```
    /// use thrum::{Component, Query, QueryData};
    /// #[derive(Component)] struct Health(u32);
    /// fn heal(mut query: Query<'_, &mut Health>) {
    ///     for health in &mut query {
    ///         let health: <&mut Health as QueryData>::Item<'_> = health;
    ///         health.0 += 1;
    ///     }
    /// }
    /// ```
    type Item<'a>;
    /// The same projection with references tied to the current rule.
    /// ```
    /// use thrum::{Component, Query, QueryData};
    /// #[derive(Component)] struct Health(u32);
    /// fn count<'a>(query: Query<'a, <&'static Health as QueryData>::For<'a>>) -> u32 {
    ///     query.count()
    /// }
    /// ```
    type For<'a>: QueryData<RowData = Self::RowData>;
}

/// A component presence filter.
/// ```
/// use thrum::{Component, Entity, Filter, Query, With};
/// #[derive(Component)] struct Player;
/// fn count<F: Filter>(query: Query<'_, Entity, F>) -> u32 { query.count() }
/// fn players(query: Query<'_, Entity, With<Player>>) -> u32 { count(query) }
/// ```
#[expect(private_bounds, reason = "only the SDK can define a query filter")]
pub trait Filter: sealed::Filter {}

mod sealed {
    use super::{
        Bindings, Context, Entity, Loans, Members, Projection, QueryData, Result, Row, WorldRead,
    };

    pub(crate) trait Data: Sized {
        type Owned: Default + Send + 'static;
        type Presence<'a>;
        type Columns: Sync;

        fn describe(projection: &mut Projection);
        fn presence<'a>(world: &'a WorldRead<'_>, bindings: &'a Bindings) -> Self::Presence<'a>;
        fn matches(presence: &Self::Presence<'_>, slot: u32) -> bool;
        /// Count the components whose membership decides a match. A query keeps its rows until one
        /// of these counts changes, so a match that hangs on anything else needs another way to say so.
        fn members<'a>(presence: &'a Self::Presence<'_>, members: &mut Members<'a>);
        fn bind(loans: &Loans) -> Self::Columns;
        fn read<'a>(
            columns: &Self::Columns,
            entity: Entity,
            physical: usize,
            data: &'a Self::Owned,
        ) -> <Self as QueryData>::Read<'a>
        where
            Self: QueryData;
        fn item<'a>(
            columns: &Self::Columns,
            entity: Entity,
            physical: usize,
            data: &'a mut Self::Owned,
        ) -> <Self as QueryData>::Item<'a>
        where
            Self: QueryData;
        fn journal<R>(
            _: &mut [Row<R>],
            _: impl Fn(&mut R) -> &mut Self::Owned,
            _: &mut Context<'_, '_>,
        ) -> Result {
            Ok(())
        }
    }

    pub(crate) trait Filter {
        const VISIBILITY: Option<u8> = None;
        type Columns<'a>;
        fn describe(projection: &mut Projection);
        fn bind<'a>(world: &'a WorldRead<'_>, bindings: &'a Bindings) -> Self::Columns<'a>;
        fn matches(columns: &Self::Columns<'_>, slot: u32) -> bool;
        /// As [`Data::members`].
        fn members<'a>(columns: &'a Self::Columns<'_>, members: &mut Members<'a>);
        fn published(_: &super::PublicationPage, _: super::Handle) -> bool {
            true
        }
    }
}

impl<T: Component> Filter for With<T> {}
impl<T: Component> Filter for Without<T> {}
impl Filter for () {}
impl Filter for Disabled {}
impl Filter for WithDisabled {}

macro_rules! visibility_filter {
    ($filter:ident, $mask:literal) => {
        impl sealed::Filter for $filter {
            const VISIBILITY: Option<u8> = Some($mask);
            type Columns<'a> = ();
            fn describe(_: &mut Projection) {}
            fn bind<'a>(_: &'a WorldRead<'_>, _: &'a Bindings) {}
            fn matches((): &(), _: u32) -> bool {
                true
            }
            fn members<'a>((): &'a (), _: &mut Members<'a>) {}
        }
    };
}
visibility_filter!(Disabled, 2);
visibility_filter!(WithDisabled, 3);

const fn intersect(first: Option<u8>, second: Option<u8>) -> Option<u8> {
    match (first, second) {
        (Some(a), Some(b)) => Some(a & b),
        (Some(mask), None) | (None, Some(mask)) => Some(mask),
        (None, None) => None,
    }
}

macro_rules! presence_filter {
    ($filter:ident, $field:ident, $expected:literal) => {
        impl<T: Component> sealed::Filter for $filter<T> {
            type Columns<'a> = ColumnRead<'a, Stored<T>>;
            fn describe(projection: &mut Projection) {
                projection.$field.push(Column::of::<T>());
            }
            fn bind<'a>(world: &'a WorldRead<'_>, bindings: &'a Bindings) -> Self::Columns<'a> {
                world
                    .column(bindings.read::<T>())
                    .expect("bound filter column")
            }
            fn matches(column: &Self::Columns<'_>, slot: u32) -> bool {
                column.at_slot(slot).is_some() == $expected
            }
            fn members<'a>(column: &'a Self::Columns<'_>, members: &mut Members<'a>) {
                members.count(column, $expected);
            }
            fn published(page: &PublicationPage, handle: Handle) -> bool {
                page.component::<Stored<T>>(handle).is_some() == $expected
            }
        }
    };
}
presence_filter!(With, present, true);
presence_filter!(Without, absent, false);

impl sealed::Filter for () {
    type Columns<'a> = ();
    fn describe(_: &mut Projection) {}
    fn bind<'a>(_: &'a WorldRead<'_>, _: &'a Bindings) {}
    fn matches((): &(), _: u32) -> bool {
        true
    }
    fn members<'a>((): &'a (), _: &mut Members<'a>) {}
}

// These adapters are private to monomorphised QueryData. Rows are prepared
// against the live component set, with no conflicting access across parameters.
// Query iteration lends at most one write to a row, and the rule owns the loan
// scope until it has journaled all touched rows.
fn buffers_writes<T: Component>() -> bool {
    let ty = TypeId::of::<T>();
    ty == TypeId::of::<Transform2d>()
        || ty == TypeId::of::<Transform3d>()
        || T::rigid().is_some()
        || ty == TypeId::of::<crate::Collider2d>()
        || ty == TypeId::of::<crate::Collider3d>()
}

#[expect(
    unsafe_code,
    reason = "lend a row admitted exclusively by the scoped query"
)]
fn write_component<'a, T: Component>(
    column: &RuleColumn<Stored<T>>,
    row: usize,
    pending: &'a mut Option<T>,
    entity: Entity,
) -> Option<&'a mut T> {
    if !buffers_writes::<T>() {
        // SAFETY: A non-transform row cannot be read through the family view.
        // The projection owns the row and journals its first preimage.
        return unsafe { column.write(row, pending, |stored| stored.0) }
            .map(|stored| &mut stored.0);
    }
    if pending.is_none() {
        *pending = read_optional(column, row).copied();
    }
    if crate::space::path::tracks::<T>()
        && let Some(value) = pending.as_ref()
    {
        crate::space::path::lend(value, entity);
    }
    pending.as_mut()
}

#[expect(
    unsafe_code,
    reason = "apply values to the current rows of the ended projection"
)]
fn journal_component<T: Component, R>(
    rows: &mut [Row<R>],
    project: impl Fn(&mut R) -> &mut Option<T>,
    context: &mut Context<'_, '_>,
) -> Result {
    if crate::space::path::tracks::<T>() && context.candidate.tracks_paths() {
        for row in rows.iter_mut() {
            if let Some(value) = project(&mut row.data).as_ref() {
                crate::space::path::submit(value, row.entity, context.candidate);
            }
        }
    }
    let written = rows
        .iter_mut()
        .filter_map(|row| Some((row.handle, project(&mut row.data).as_mut()?)));
    let reshaped = settle_written(context, written)?;
    let writes = rows.iter_mut().filter_map(|row| {
        project(&mut row.data)
            .take()
            .map(|value| (row.handle, Stored(value)))
    });
    let permit = context.bindings.write::<T>();
    let result = if buffers_writes::<T>() {
        // SAFETY: All loans have ended. The writes belong to the projection's live rows.
        unsafe {
            context
                .world
                .as_mut()
                .expect("query world")
                .apply_rule_column(permit, writes, StateEncode::is_finite)
        }
    } else {
        // SAFETY: All loans have ended. These are the first preimages of the projection's rows.
        unsafe {
            context
                .world
                .as_mut()
                .expect("query world")
                .journal_rule_column(permit, writes, StateEncode::is_finite)
        }
    };
    result.map_err(|error| {
        Error::refused(
            "T0308",
            crate::names::type_name::<T>(),
            error.to_string(),
            "Correct the rule's component value.",
        )
    })?;
    reshaped.map_or(Ok(()), |write| write(context))
}

macro_rules! component_data {
    ([$($projection:tt)*]; $component:ident; $write:literal; $required:literal; $owned:ty;
        $read:ty; $item:ty; $read_expr:expr $(, $borrow:ident)?; $item_expr:expr; $($journal:item)?) => {
        impl<T: $component> RuleProjection for $($projection)* {}
        impl<T: $component> QueryData for $($projection)* {
            type RowData = $owned;
            type Read<'a> = $read;
            type Item<'a> = $item;
            type For<'a> = $item;
        }
        impl<T: $component> sealed::Data for $($projection)* {
            type Owned = $owned;
            type Presence<'a> = ColumnRead<'a, Stored<T>>;
            type Columns = RuleColumn<Stored<T>>;

            fn describe(projection: &mut Projection) {
                projection.access.push(AccessColumn { column: Column::of::<T>(), write: $write, required: $required });
            }
            fn presence<'a>(world: &'a WorldRead<'_>, bindings: &'a Bindings) -> Self::Presence<'a> {
                world.column(bindings.read::<T>()).expect("bound query column")
            }
            fn matches(column: &Self::Presence<'_>, slot: u32) -> bool {
                !$required || column.at_slot(slot).is_some()
            }
            fn members<'a>(column: &'a Self::Presence<'_>, members: &mut Members<'a>) {
                members.count(column, $required);
            }
            fn bind(loans: &Loans) -> Self::Columns {
                loans.column::<T>()
            }
            fn read<'a>(column: &Self::Columns, _: Entity, row: usize, data: &'a Self::Owned) -> <Self as QueryData>::Read<'a> {
                $read_expr(column, row, data$(.$borrow())?)
            }
            fn item<'a>(column: &Self::Columns, entity: Entity, row: usize, prior: &'a mut Self::Owned) -> <Self as QueryData>::Item<'a> {
                $item_expr(column, row, prior, entity)
            }
            $($journal)?
        }
    };
}

component_data!([&T]; Component; false; true; (); &'a T; &'a T;
    |column, row, &()| read_required(column, row); |column, row, &mut (), _| read_required(column, row); );
component_data!([Option<&T>]; Component; false; false; (); Option<&'a T>; Option<&'a T>;
    |column, row, &()| read_optional(column, row); |column, row, &mut (), _| read_optional(column, row); );
component_data!([&mut T]; WritableComponent; true; true; Option<T>; &'a T; &'a mut T;
    read_writable_required, as_ref; |column, row, prior, entity| write_component(column, row, prior, entity).expect("matched component");
    fn journal<R>(rows: &mut [Row<R>], project: impl Fn(&mut R) -> &mut Self::Owned, context: &mut Context<'_, '_>) -> Result {
        journal_component(rows, project, context)
    }
);
component_data!([Option<&mut T>]; WritableComponent; true; false; Option<T>; Option<&'a T>; Option<&'a mut T>;
    read_writable, as_ref; write_component;
    fn journal<R>(rows: &mut [Row<R>], project: impl Fn(&mut R) -> &mut Self::Owned, context: &mut Context<'_, '_>) -> Result {
        journal_component(rows, project, context)
    }
);

#[expect(
    unsafe_code,
    reason = "read stays inside the rule's admitted projection"
)]
fn read_optional<'a, T: Component>(column: &RuleColumn<Stored<T>>, row: usize) -> Option<&'a T> {
    // SAFETY: Only the rule's prepared QueryData can use this helper, and only
    // for a row admitted for this projection and the lifetime of that query.
    let result = unsafe { column.read(row) };
    result.map(|stored| &stored.0)
}

fn read_required<'a, T: Component>(column: &RuleColumn<Stored<T>>, row: usize) -> &'a T {
    read_optional(column, row).expect("matched component")
}

fn read_writable<'a, T: Component>(
    column: &RuleColumn<Stored<T>>,
    row: usize,
    scratch: Option<&'a T>,
) -> Option<&'a T> {
    if buffers_writes::<T>()
        && let Some(value) = scratch
    {
        return Some(value);
    }
    read_optional(column, row)
}

fn read_writable_required<'a, T: Component>(
    column: &RuleColumn<Stored<T>>,
    row: usize,
    scratch: Option<&'a T>,
) -> &'a T {
    read_writable(column, row, scratch).expect("matched component")
}

macro_rules! row_value {
    ($ty:ty, $value:expr) => {
        impl RuleProjection for $ty {}
        impl RuleReadProjection for $ty {}
        impl QueryData for $ty {
            type RowData = ();
            type Read<'a> = Self;
            type Item<'a> = Self;
            type For<'a> = Self;
        }

        impl sealed::Data for $ty {
            type Owned = ();
            type Presence<'a> = ();
            type Columns = ();
            fn describe(_: &mut Projection) {}
            fn presence<'a>(_: &'a WorldRead<'_>, _: &'a Bindings) {}
            fn matches((): &(), _: u32) -> bool {
                true
            }
            fn members<'a>((): &'a (), _: &mut Members<'a>) {}
            fn bind(_: &Loans) {}
            fn read((): &(), entity: Entity, _: usize, (): &()) -> Self {
                $value(entity)
            }
            fn item((): &(), entity: Entity, _: usize, (): &mut ()) -> Self {
                $value(entity)
            }
        }
    };
}

row_value!(Entity, |entity| entity);
row_value!((), |_| ());

macro_rules! tuples {
    ($(($($ty:ident $index:tt),+)),+ $(,)?) => {$(
        impl<$($ty: RuleProjection),+> RuleProjection for ($($ty,)+) {}
        impl<$($ty: RuleReadProjection),+> RuleReadProjection for ($($ty,)+) {}
        impl<$($ty: QueryData),+> QueryData for ($($ty,)+) {
            type RowData = ($($ty::RowData,)+);
            type Read<'a> = ($($ty::Read<'a>,)+);
            type Item<'a> = ($($ty::Item<'a>,)+);
            type For<'a> = ($($ty::For<'a>,)+);
        }
        impl<$($ty: QueryData),+> sealed::Data for ($($ty,)+) {
            type Owned = ($($ty::Owned,)+);
            type Presence<'a> = ($($ty::Presence<'a>,)+);
            type Columns = ($($ty::Columns,)+);
            fn describe(projection: &mut Projection) { $($ty::describe(projection);)+ }
            fn presence<'a>(world: &'a WorldRead<'_>, bindings: &'a Bindings) -> Self::Presence<'a> {
                ($($ty::presence(world, bindings),)+)
            }
            fn matches(columns: &Self::Presence<'_>, slot: u32) -> bool {
                true $(&& $ty::matches(&columns.$index, slot))+
            }
            fn members<'a>(columns: &'a Self::Presence<'_>, members: &mut Members<'a>) {
                $($ty::members(&columns.$index, members);)+
            }
            fn bind(loans: &Loans) -> Self::Columns { ($($ty::bind(loans),)+) }
            fn read<'a>(columns: &Self::Columns, entity: Entity, physical: usize, data: &'a Self::Owned) -> <Self as QueryData>::Read<'a> {
                ($($ty::read(&columns.$index, entity, physical, &data.$index),)+)
            }
            fn item<'a>(columns: &Self::Columns, entity: Entity, physical: usize, data: &'a mut Self::Owned) -> <Self as QueryData>::Item<'a> {
                ($($ty::item(&columns.$index, entity, physical, &mut data.$index),)+)
            }
            fn journal<R>(rows: &mut [Row<R>], project: impl Fn(&mut R) -> &mut Self::Owned, context: &mut Context<'_, '_>) -> Result {
                let result = Ok(());
                $(let result = result.and($ty::journal(rows, |data| &mut project(data).$index, context));)+
                result
            }
        }
        impl<$($ty: ReadProjection),+> ReadProjection for ($($ty,)+) {
            fn bind_frame(page: &PublicationPage) -> Self::Columns {
                ($($ty::bind_frame(page),)+)
            }
            fn sample(picture: &Sampled<'_>, handle: Handle, entity: Entity) -> Option<Self::Owned> {
                Some(($($ty::sample(picture, handle, entity)?,)+))
            }
        }
        impl<$($ty: Filter),+> Filter for ($($ty,)+) {}
        impl<$($ty: Filter),+> sealed::Filter for ($($ty,)+) {
            const VISIBILITY: Option<u8> = {
                let mask = None;
                $(let mask = intersect(mask, $ty::VISIBILITY);)+
                mask
            };
            type Columns<'a> = ($($ty::Columns<'a>,)+);
            fn describe(projection: &mut Projection) { $($ty::describe(projection);)+ }
            fn bind<'a>(world: &'a WorldRead<'_>, bindings: &'a Bindings) -> Self::Columns<'a> {
                ($($ty::bind(world, bindings),)+)
            }
            fn matches(columns: &Self::Columns<'_>, slot: u32) -> bool {
                true $(&& $ty::matches(&columns.$index, slot))+
            }
            fn members<'a>(columns: &'a Self::Columns<'_>, members: &mut Members<'a>) {
                $($ty::members(&columns.$index, members);)+
            }
            fn published(page: &PublicationPage, handle: Handle) -> bool {
                true $(&& $ty::published(page, handle))+
            }
        }
    )+};
}

tuples!((A 0, B 1), (A 0, B 1, C 2), (A 0, B 1, C 2, D 3), (A 0, B 1, C 2, D 3, E 4), (A 0, B 1, C 2, D 3, E 4, F 5));

pub(crate) struct Row<T> {
    entity: Entity,
    handle: Handle,
    physical: usize,
    data: T,
}

/// Scratch for a query's prepared rows.
/// ```
/// use thrum::{Entity, Query, __derive::{Param, Rows}};
/// let _: <Query<'static, Entity> as Param>::State = Rows::default();
/// ```
#[doc(hidden)]
pub struct Rows<T> {
    list: Vec<Row<T>>,
    /// Of rows with children, by entity.
    by_entity: HashMap<Entity, usize>,
    /// What the rows were matched in. None while a rule may have left something in them.
    matched: Option<Matched>,
    lent: Option<Matched>,
}

impl<T> Default for Rows<T> {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            by_entity: HashMap::new(),
            matched: None,
            lent: None,
        }
    }
}

impl<T> Rows<T> {
    /// The rows are lent. They are only good for another call if this one ends well.
    fn lend(&mut self) {
        self.lent = self.matched.take();
    }

    /// Everything that the rule left in the rows was taken out.
    fn returned(&mut self) {
        self.matched = self.lent.take();
    }
}

/// The world, its family tree and the membership of a query's components, each as a number that
/// moves on with every change. The same rows match for as long as all of them stay.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Matched {
    world: u64,
    tree: u64,
    /// The sum over the components, or the world's lives if the query requires none.
    members: u64,
}

/// The components whose membership decides a query's rows.
#[derive(Default)]
pub(crate) struct Members<'a> {
    changes: u64,
    /// The required component that the fewest entities have.
    fewest: Option<(usize, &'a dyn Slots)>,
}

impl<'a> Members<'a> {
    fn count<T: Component>(&mut self, column: &'a ColumnRead<'_, Stored<T>>, required: bool) {
        self.changes += column.members();
        let held = column.held();
        if required && self.fewest.is_none_or(|(fewest, _)| held < fewest) {
            self.fewest = Some((held, column));
        }
    }
}

/// The slots of the entities that have a component.
trait Slots {
    fn visit(&self, visit: &mut dyn FnMut(u32));
}

impl<T: Component> Slots for ColumnRead<'_, Stored<T>> {
    fn visit(&self, visit: &mut dyn FnMut(u32)) {
        self.slots().for_each(visit);
    }
}

fn describe<D: QueryData, F: Filter>(name: &str, list: &mut ParameterList) {
    let mut projection = Projection {
        visibility: F::VISIBILITY.unwrap_or(1),
        ..Projection::default()
    };
    D::describe(&mut projection);
    F::describe(&mut projection);
    list.0.0.push(Parameter::Query(name.to_owned(), projection));
}

fn read_rows<D: QueryData, F: Filter>(
    rows: &mut Rows<D::Owned>,
    context: &ReadContext<'_>,
    index_children: bool,
) {
    let world = context.world.expect("preparing query matches");
    let columns = D::presence(world, context.bindings);
    let filters = F::bind(world, context.bindings);
    let tree = &*context.candidate.state.tree;
    let mut members = Members::default();
    D::members(&columns, &mut members);
    F::members(&filters, &mut members);
    // The entities of a scene that ends are in the world and not in the list.
    let whole = context.candidate.lists_world(world);
    let matched = whole.then(|| Matched {
        world: world.instance(),
        tree: tree.stamp(),
        members: match members.fewest {
            Some(_) => members.changes,
            None => members.changes + world.lives(),
        },
    });
    if matched.is_some() && rows.matched == matched {
        return;
    }
    rows.matched = matched;
    rows.list.clear();
    rows.by_entity.clear();
    let mask = F::VISIBILITY.unwrap_or(1);
    let entities = context.entities;
    if let Some((held, fewest)) = members.fewest
        && whole
        && held < entities.len() / 8
    {
        world.look_at(held);
        fewest.visit(&mut |slot| {
            let live = world.live_at_slot(slot).expect("a component's entity");
            let (entity, handle) = (Entity(live.stable_id().0), live.handle());
            if mask & if tree.is_disabled(entity) { 2 } else { 1 } != 0
                && F::matches(&filters, slot)
                && D::matches(&columns, slot)
            {
                rows.list.push(Row {
                    entity,
                    handle,
                    physical: world.physical_row(handle).expect("matching live handle"),
                    data: D::Owned::default(),
                });
            }
        });
        rows.list.sort_unstable_by_key(|row| row.entity);
        if index_children && tree.attached() {
            for (index, row) in rows.list.iter().enumerate() {
                if tree.parent(row.entity).is_some() {
                    rows.by_entity.insert(row.entity, index);
                }
            }
        }
        return;
    }
    world.look_at(entities.len());
    context
        .candidate
        .hierarchy_rows
        .visit(entities, mask, |range, attached, _| {
            let first = rows.list.len();
            for &(entity, handle) in range {
                if F::matches(&filters, handle.slot) && D::matches(&columns, handle.slot) {
                    rows.list.push(Row {
                        entity,
                        handle,
                        physical: world.physical_row(handle).expect("matching live handle"),
                        data: D::Owned::default(),
                    });
                }
            }
            if index_children && attached && rows.list.len() > first {
                rows.by_entity.insert(rows.list[first].entity, first);
            }
        });
}

struct HierarchyRow {
    index: usize,
    attached: bool,
    hidden: bool,
}

/// Sparse positions in the spawn-ordered live list, shared by a rule's queries.
#[derive(Default)]
pub(crate) struct HierarchyRows {
    /// The stamp of the tree that the rows are of.
    ready: Option<u64>,
    rows: Vec<HierarchyRow>,
}

impl HierarchyRows {
    pub(crate) fn invalidate(&mut self) {
        self.ready = None;
    }

    pub(crate) fn prepare(&mut self, entities: &[(Entity, Handle)], tree: &Tree) {
        if self.ready != Some(tree.stamp()) {
            self.rebuild(entities, tree, true);
            self.ready = Some(tree.stamp());
        }
    }

    fn rebuild(&mut self, entities: &[(Entity, Handle)], tree: &Tree, index_children: bool) {
        self.rows.clear();
        let mut attached = tree
            .attached_entities()
            .take_while(|_| index_children)
            .peekable();
        let mut hidden = tree.hidden_entities().peekable();
        loop {
            let entity = match (attached.peek(), hidden.peek()) {
                (Some(&left), Some(&right)) => left.min(right),
                (Some(&only), None) | (None, Some(&only)) => only,
                (None, None) => break,
            };
            let attached = attached.next_if_eq(&entity).is_some();
            let hidden = hidden.next_if_eq(&entity).is_some();
            if let Ok(index) = entities.binary_search_by_key(&entity, |row| row.0) {
                self.rows.push(HierarchyRow {
                    index,
                    attached,
                    hidden,
                });
            }
        }
    }

    pub(crate) fn visit(
        &self,
        entities: &[(Entity, Handle)],
        mask: u8,
        mut visit: impl FnMut(&[(Entity, Handle)], bool, bool),
    ) {
        let mut start = 0;
        for &HierarchyRow {
            index,
            attached,
            hidden,
        } in &self.rows
        {
            if mask & 1 != 0 && start < index {
                visit(&entities[start..index], false, false);
            }
            if mask & if hidden { 2 } else { 1 } != 0 {
                visit(&entities[index..=index], attached, hidden);
            }
            start = index + 1;
        }
        if mask & 1 != 0 && start < entities.len() {
            visit(&entities[start..], false, false);
        }
    }
}

// SAFETY: This adapter prepares, lends and journals exactly its declared rows.
#[expect(unsafe_code, reason = "trusted scoped query projection")]
unsafe impl<D: RuleProjection, F: Filter + 'static> Param for Query<'_, D, F> {
    type State = Rows<D::RowData>;
    type Item<'t> = Query<'t, D::For<'t>, F>;
    fn describe(name: &str, list: &mut ParameterList) {
        describe::<D, F>(name, list);
    }
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        read_rows::<D, F>(state, context, true);
        Ok(())
    }
    fn item<'t>(state: &'t mut Self::State, context: &ReadContext<'_>) -> Self::Item<'t> {
        state.lend();
        Query {
            rows: &mut state.list,
            child_rows: &state.by_entity,
            tree: Arc::clone(&context.candidate.state.tree),
            columns: <D::For<'t> as sealed::Data>::bind(
                context.loans.expect("lending query columns"),
            ),
            executor: context.executor,
            filter: PhantomData,
            characters: context.candidate.state.roster.characters().collect(),
        }
    }
    fn journal(state: &mut Self::State, context: &mut Context<'_, '_>) -> Result {
        D::journal(&mut state.list, |data| data, context)?;
        state.returned();
        Ok(())
    }
}

/// A [`Single`] that matches none or several, with those that it does.
#[cold]
fn not_single<D, F, R>(object: &str, rows: &[Row<R>]) -> Error {
    let mut wanted = crate::names::type_name::<D>().to_owned();
    let filter = crate::names::type_name::<F>();
    if filter != "()" {
        wanted += ", ";
        wanted += filter;
    }
    let mut some: Vec<_> = rows
        .iter()
        .take(4)
        .map(|row| row.entity.to_string())
        .collect();
    if rows.len() > some.len() {
        some.push("others".to_owned());
    }
    let (cause, remedy) = match some.split_last() {
        Some((last, first)) => (
            format!(
                "Single<{wanted}> matches {} entities, {} and {last}",
                rows.len(),
                first.join(", ")
            ),
            "Narrow it with a filter such as With<..> until one is left, or use Query for all of them.",
        ),
        None => (
            format!("Single<{wanted}> matches no entity"),
            "Take Option<Single<..>> when there may be none, or spawn one before this runs.",
        ),
    };
    Error::refused("T0304", object, cause, remedy)
}

// SAFETY: This adapter prepares, lends and journals exactly its declared rows.
#[expect(unsafe_code, reason = "trusted scoped query projection")]
unsafe impl<D: RuleProjection, F: Filter + 'static> Param for Single<'_, D, F> {
    type State = Rows<D::RowData>;
    type Item<'t> = Single<'t, D::For<'t>, F>;
    fn describe(name: &str, list: &mut ParameterList) {
        describe::<D, F>(name, list);
    }
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        read_rows::<D, F>(state, context, false);
        if state.list.len() != 1 {
            return Err(not_single::<D, F, _>(context.name, &state.list));
        }
        Ok(())
    }
    fn item<'t>(state: &'t mut Self::State, context: &ReadContext<'_>) -> Self::Item<'t> {
        state.lend();
        let row = &mut state.list[0];
        let columns =
            <D::For<'t> as sealed::Data>::bind(context.loans.expect("lending single columns"));
        Single {
            item: <D::For<'t> as sealed::Data>::item(
                &columns,
                row.entity,
                row.physical,
                &mut row.data,
            ),
            filter: PhantomData,
        }
    }
    fn journal(state: &mut Self::State, context: &mut Context<'_, '_>) -> Result {
        D::journal(&mut state.list, |data| data, context)?;
        state.returned();
        Ok(())
    }
}

// SAFETY: This adapter prepares, lends and journals exactly its declared rows.
#[expect(unsafe_code, reason = "trusted scoped query projection")]
unsafe impl<D: RuleProjection, F: Filter + 'static> Param for Option<Single<'_, D, F>> {
    type State = Rows<D::RowData>;
    type Item<'t> = Option<Single<'t, D::For<'t>, F>>;

    fn describe(name: &str, list: &mut ParameterList) {
        describe::<D, F>(name, list);
    }
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        read_rows::<D, F>(state, context, false);
        if state.list.len() > 1 {
            return Err(not_single::<D, F, _>(context.name, &state.list));
        }
        Ok(())
    }
    fn item<'t>(state: &'t mut Self::State, context: &ReadContext<'_>) -> Self::Item<'t> {
        state.lend();
        let columns = <D::For<'t> as sealed::Data>::bind(
            context.loans.expect("lending optional single columns"),
        );
        state.list.first_mut().map(|row| Single {
            item: <D::For<'t> as sealed::Data>::item(
                &columns,
                row.entity,
                row.physical,
                &mut row.data,
            ),
            filter: PhantomData,
        })
    }
    fn journal(state: &mut Self::State, context: &mut Context<'_, '_>) -> Result {
        D::journal(&mut state.list, |data| data, context)?;
        state.returned();
        Ok(())
    }
}

#[diagnostic::on_unimplemented(
    message = "T0102: a rule's query cannot ask for `{Self}`",
    note = "Ask for components, such as `(Entity, &Speed, &mut Transform3d)`. A pose is what a picture shows: in a rule, ask for the transform."
)]
trait RuleProjection: QueryData {}

trait RuleReadProjection: RuleProjection {}

impl<T: Component> RuleReadProjection for &T {}
impl<T: Component> RuleReadProjection for Option<&T> {}

/// The picture a frame function's query reads.
struct Sampled<'a> {
    page: &'a PublicationPage,
    showing: Showing<'a>,
    /// What jumped since the last picture.
    jumped: Jumped<'a>,
}

#[diagnostic::on_unimplemented(
    message = "T0102: a frame function's query cannot ask for `{Self}`",
    note = "A picture reads components and never writes them: ask for `&T`. To change one, send a `Command` with `Outbox` and read it in a rule.",
    note = "For a transform, ask for `&Pose2d` or `&Pose3d`, which is where this picture shows the entity."
)]
trait ReadProjection: QueryData {
    fn bind_frame(page: &PublicationPage) -> Self::Columns;
    fn sample(_: &Sampled<'_>, _: Handle, _: Entity) -> Option<Self::Owned> {
        Some(Self::Owned::default())
    }
}

impl<T: FrameComponent> ReadProjection for &T {
    fn bind_frame(page: &PublicationPage) -> Self::Columns {
        page.projection_column::<Stored<T>>()
            .expect("selected frame column")
    }

    fn sample(picture: &Sampled<'_>, handle: Handle, _: Entity) -> Option<()> {
        picture.page.component::<Stored<T>>(handle).map(|_| ())
    }
}
impl<T: FrameComponent> ReadProjection for Option<&T> {
    fn bind_frame(page: &PublicationPage) -> Self::Columns {
        <&T as ReadProjection>::bind_frame(page)
    }
}
impl ReadProjection for Entity {
    fn bind_frame(_: &PublicationPage) {}
}
impl ReadProjection for () {
    fn bind_frame(_: &PublicationPage) {}
}

macro_rules! screen_pose {
    ($pose:ident, $transform:ident) => {
        impl QueryData for &$pose {
            type RowData = $pose;
            type Read<'a> = &'a $pose;
            type Item<'a> = &'a $pose;
            type For<'a> = &'a $pose;
        }

        impl sealed::Data for &$pose {
            type Owned = $pose;
            type Presence<'a> = ();
            type Columns = ();

            fn describe(projection: &mut Projection) {
                projection.present.push(Column::of::<$transform>());
            }
            fn presence<'a>(_: &'a WorldRead<'_>, _: &'a Bindings) {}
            fn matches((): &(), _: u32) -> bool {
                unreachable!("a screen pose has no world row")
            }
            fn members<'a>((): &'a (), _: &mut Members<'a>) {}
            fn bind(_: &Loans) {}
            fn read<'a>(
                (): &Self::Columns,
                _: Entity,
                _: usize,
                pose: &'a Self::Owned,
            ) -> <Self as QueryData>::Read<'a> {
                pose
            }
            fn item<'a>(
                (): &Self::Columns,
                _: Entity,
                _: usize,
                pose: &'a mut Self::Owned,
            ) -> <Self as QueryData>::Item<'a> {
                pose
            }
        }

        impl ReadProjection for &$pose {
            fn bind_frame(_: &PublicationPage) {}

            fn sample(picture: &Sampled<'_>, handle: Handle, entity: Entity) -> Option<$pose> {
                let showing = picture.showing;
                let mut pose = showing.place::<$transform>(handle, entity)?.pose;
                pose.cut |= !showing.predicts::<$transform>(entity) && picture.jumped.has(entity);
                Some(pose)
            }
        }
    };
}

screen_pose!(Pose2d, Transform2d);
screen_pose!(Pose3d, Transform3d);

fn frame_columns<D: ReadProjection, F: Filter>(columns: &mut Vec<Column>) {
    let mut projection = Projection::default();
    D::describe(&mut projection);
    F::describe(&mut projection);
    columns.extend(projection.access.into_iter().map(|access| access.column));
    columns.extend(projection.present);
    columns.extend(projection.absent);
}

fn frame_rows<D: ReadProjection, F: Filter>(rows: &mut Rows<D::Owned>, context: &FrameContext<'_>) {
    rows.list.clear();
    rows.by_entity.clear();
    let tree = &context.world.tree;
    let visibility = F::VISIBILITY.unwrap_or(1);
    let looks = context.looks.borrow();
    let picture = Sampled {
        page: context.page,
        showing: context.standing.showing(context.alpha, Some(&looks)),
        jumped: context.standing.jumped(context.pose_cuts),
    };
    context.page.visit_rows(|handle, stable, physical| {
        let entity = Entity(stable.0);
        let mask = if tree.is_disabled(entity) { 2 } else { 1 };
        if mask & visibility != 0
            && F::published(context.page, handle)
            && let Some(data) = D::sample(&picture, handle, entity)
        {
            rows.list.push(Row {
                entity,
                handle,
                physical,
                data,
            });
        }
    });
    rows.list.sort_unstable_by_key(|row| row.entity);
    for (index, row) in rows.list.iter().enumerate() {
        if tree.parent(row.entity).is_some() {
            rows.by_entity.insert(row.entity, index);
        }
    }
}

impl<D, F> FrameArgument for Query<'_, D, F>
where
    D: ReadProjection,
    for<'a> D::For<'a>: ReadProjection,
    F: Filter + 'static,
{
    type Scratch = Rows<D::RowData>;
    type Item<'a> = Query<'a, D::For<'a>, F>;

    fn columns(columns: &mut Vec<Column>) {
        frame_columns::<D, F>(columns);
    }

    fn item<'a>(
        rows: &'a mut Self::Scratch,
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> Result<Self::Item<'a>> {
        frame_rows::<D, F>(rows, context);
        Ok(Query {
            rows: &mut rows.list,
            child_rows: &rows.by_entity,
            tree: Arc::clone(&context.world.tree),
            columns: <D::For<'a> as ReadProjection>::bind_frame(context.page),
            executor: Executor::serial(),
            filter: PhantomData,
            characters: context.world.roster.characters().collect(),
        })
    }
}

fn one_frame_row<'a, D, F>(
    rows: &'a mut Rows<D::Owned>,
    context: &'a FrameContext<'_>,
    optional: bool,
) -> Result<Option<Single<'a, D::For<'a>, F>>>
where
    D: ReadProjection,
    D::For<'a>: ReadProjection,
    F: Filter,
{
    frame_rows::<D, F>(rows, context);
    if rows.list.len() > 1 || (!optional && rows.list.is_empty()) {
        return Err(not_single::<D, F, _>("", &rows.list));
    }
    let columns = <D::For<'a> as ReadProjection>::bind_frame(context.page);
    Ok(rows.list.first_mut().map(|row| Single {
        item: <D::For<'a> as sealed::Data>::item(&columns, row.entity, row.physical, &mut row.data),
        filter: PhantomData,
    }))
}

macro_rules! frame_single {
    ($arg:ty, $item:ty, $body:expr) => {
        impl<D, F> FrameArgument for $arg
        where
            D: ReadProjection,
            for<'a> D::For<'a>: ReadProjection,
            F: Filter + 'static,
        {
            type Scratch = Rows<D::RowData>;
            type Item<'a> = $item;

            fn columns(columns: &mut Vec<Column>) {
                frame_columns::<D, F>(columns);
            }

            fn item<'a>(
                rows: &'a mut Self::Scratch,
                context: &'a FrameContext<'_>,
                _: &EventCursor,
            ) -> Result<Self::Item<'a>> {
                $body(rows, context)
            }
        }
    };
}
frame_single!(
    Single<'_, D, F>,
    Single<'a, D::For<'a>, F>,
    |rows, context| {
        one_frame_row::<D, F>(rows, context, false).map(|row| row.expect("validated Single"))
    }
);
frame_single!(
    Option<Single<'_, D, F>>,
    Option<Single<'a, D::For<'a>, F>>,
    |rows, context| { one_frame_row::<D, F>(rows, context, true) }
);
impl<D: RuleReadProjection, F: Filter + 'static> ReadOnly for Query<'_, D, F> {}
impl<D: RuleReadProjection, F: Filter + 'static> ReadOnly for Single<'_, D, F> {}
impl<D: RuleReadProjection, F: Filter + 'static> ReadOnly for Option<Single<'_, D, F>> {}

pub(crate) fn matching<F: Filter>(
    world: &WorldRead<'_>,
    entities: &[(Entity, Handle)],
    tree: &Tree,
) -> Vec<Entity> {
    let mut projection = Projection::default();
    F::describe(&mut projection);
    let mask = F::VISIBILITY.unwrap_or(1);
    let mut found = Vec::new();
    let mut hierarchy = HierarchyRows::default();
    if mask != 3 {
        hierarchy.rebuild(entities, tree, false);
    }
    hierarchy.visit(entities, mask, |range, _, _| {
        for &(entity, handle) in range {
            if projection
                .present
                .iter()
                .all(|column| world.has_component(handle, column.key))
                && projection
                    .absent
                    .iter()
                    .all(|column| !world.has_component(handle, column.key))
            {
                found.push(entity);
            }
        }
    });
    found
}
