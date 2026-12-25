use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet, HashMap},
    fmt,
    hash::BuildHasherDefault,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use thrum_core::{
    profile::{Digest, StateEncode},
    sim::{RuleColumn, RuleRows},
};

use crate::{
    Data, Entity, Error, Result, Transform2d, Transform3d,
    data::{DataReader, DataWriter, InvalidData, schema_id},
    frame::look::IdentityHasher,
    rule::params::{Param, ParameterList, ReadContext, ReadOnly},
    runtime::{LiveDirectory, Requests},
    transform::Transform,
};

/// The name of a part within a prefab.
#[derive(Clone, Copy)]
/// ```
/// use thrum::prelude::*;
/// const SOCKET: Part = Part::new("back");
/// assert_eq!(SOCKET, Part::new("back"));
/// ```
pub struct Part {
    id: u128,
    label: Option<&'static str>,
}

impl Part {
    /// Name a part shared by a prefab definition and the rules using it.
    /// ```
    /// use thrum::prelude::*;
    /// assert_ne!(Part::new("eye"), Part::new("back"));
    /// ```
    pub const fn new(name: &'static str) -> Self {
        Self {
            label: Some(name),
            ..Self::from_name(name)
        }
    }

    pub(crate) const fn from_name(name: &str) -> Self {
        Self {
            id: schema_id(name, &[]),
            label: None,
        }
    }
}

impl fmt::Debug for Part {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(name) = self.label {
            output.write_str(name)
        } else {
            write!(output, "{:032x}", self.id)
        }
    }
}

impl PartialEq for Part {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}
impl Eq for Part {}
impl PartialOrd for Part {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Part {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.id.cmp(&other.id)
    }
}

impl Data for Part {
    const SCHEMA: &'static str = "thrum::Part";
    fn same_encoding(&self, other: &Self) -> bool {
        self == other
    }
    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        self.id.write(writer);
    }

    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        self.id.dev_read()
    }

    #[cfg(feature = "dev")]
    fn dev_decode(value: &crate::dev::FieldValue) -> Result<Self> {
        let id = u128::dev_decode(value)?;
        Ok(Self { id, label: None })
    }

    fn read(reader: &mut DataReader<'_, '_>) -> std::result::Result<Self, InvalidData> {
        Ok(Self {
            id: u128::read(reader)?,
            label: None,
        })
    }
}

#[derive(Clone, Default, PartialEq)]
pub(crate) struct Tree {
    parents: BTreeMap<Entity, Entity>,
    #[expect(
        clippy::rc_buffer,
        reason = "snapshots share the ordered children and later edits grow the buffer in place"
    )]
    children: BTreeMap<Entity, Arc<Vec<Entity>>>,
    parts: BTreeMap<Entity, BTreeMap<Part, Entity>>,
    disabled: BTreeSet<Entity>,
    // Derived from explicit disables and the ancestry. Used for query visibility,
    // while only the authoritative edges and explicit flags enter the digest.
    hidden: BTreeSet<Entity>,
    stamp: Stamp,
}

/// Another number after each change of a tree, and never one that a different tree has. It says
/// that something worked out from the tree still holds; it is no part of the tree's value.
#[derive(Clone, Copy, Default)]
struct Stamp(u64);

impl PartialEq for Stamp {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Stamp {
    fn renew(&mut self) {
        static LAST: AtomicU64 = AtomicU64::new(0);
        self.0 = LAST.fetch_add(1, Ordering::Relaxed) + 1;
    }
}

mod image;

impl Tree {
    /// See [`Stamp`]. An empty tree that was never changed has zero.
    pub(crate) fn stamp(&self) -> u64 {
        self.stamp.0
    }

    pub(crate) fn parent(&self, child: Entity) -> Option<Entity> {
        self.parents.get(&child).copied()
    }

    /// Whether any entity is attached to another.
    pub(crate) fn attached(&self) -> bool {
        !self.parents.is_empty()
    }

    /// Everything the entity is attached to, nearest first.
    pub(crate) fn ancestors(&self, entity: Entity) -> impl Iterator<Item = Entity> + '_ {
        std::iter::successors(self.parent(entity), |&entity| self.parent(entity))
    }

    /// The entities whose parent differs between two trees, among those attached in either.
    pub(crate) fn moved_since(&self, before: &Self, mut visit: impl FnMut(Entity)) {
        use std::cmp::Ordering;
        let mut now = self.parents.iter().peekable();
        let mut then = before.parents.iter().peekable();
        loop {
            let order = match (now.peek(), then.peek()) {
                (Some((a, _)), Some((b, _))) => a.cmp(b),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => return,
            };
            let from_now = order.is_le().then(|| now.next()).flatten();
            let from_then = order.is_ge().then(|| then.next()).flatten();
            if from_now != from_then
                && let Some((&entity, _)) = from_now.or(from_then)
            {
                visit(entity);
            }
        }
    }

    pub(crate) fn children(&self, parent: Entity) -> &[Entity] {
        self.children
            .get(&parent)
            .map_or(&[], |children| children.as_slice())
    }

    pub(super) fn child_iter(
        &self,
        parent: Entity,
    ) -> impl ExactSizeIterator<Item = Entity> + use<> {
        let children = self.children.get(&parent).cloned();
        (0..children.as_ref().map_or(0, |items| items.len())).map(move |index| {
            children
                .as_ref()
                .expect("this range is empty without children")[index]
        })
    }

    pub(crate) fn hidden_entities(&self) -> impl Iterator<Item = Entity> + '_ {
        self.hidden.iter().copied()
    }

    pub(crate) fn attached_entities(&self) -> impl Iterator<Item = Entity> + '_ {
        self.parents.keys().copied()
    }

    pub(crate) fn explicitly_disabled(&self, entity: Entity) -> bool {
        self.disabled.contains(&entity)
    }

    pub(crate) fn is_disabled(&self, entity: Entity) -> bool {
        self.hidden.contains(&entity)
    }

    pub(crate) fn refresh_visibility(&mut self, entities: &[Entity]) {
        if self.disabled.is_empty() && self.hidden.is_empty() {
            return;
        }
        // The caller visits every affected subtree in parent-before-child order.
        for &entity in entities {
            let hidden = self.explicitly_disabled(entity)
                || self
                    .parent(entity)
                    .is_some_and(|parent| self.is_disabled(parent));
            let changed = if hidden {
                self.hidden.insert(entity)
            } else {
                self.hidden.remove(&entity)
            };
            if changed {
                self.stamp.renew();
            }
        }
    }

    pub(crate) fn attach(&mut self, child: Entity, parent: Entity, part: Option<Part>) -> Result {
        if std::iter::successors(Some(parent), |&entity| self.parent(entity))
            .any(|ancestor| ancestor == child)
        {
            return Err(Error::refused(
                "T0310",
                format!("child {child:?}, parent {parent:?}"),
                "attachment would make a cycle",
                "Choose a parent outside the child's descendants.",
            ));
        }
        if self.parent(child) != Some(parent) {
            self.detach(child);
            self.stamp.renew();
            self.parents.insert(child, parent);
            Arc::make_mut(self.children.entry(parent).or_default()).push(child);
        }
        if let Some(part) = part {
            self.parts.entry(parent).or_default().insert(part, child);
        }
        Ok(())
    }

    pub(crate) fn detach(&mut self, child: Entity) {
        if let Some(parent) = self.parents.remove(&child) {
            self.stamp.renew();
            let siblings = self
                .children
                .get_mut(&parent)
                .expect("parent has this child");
            Arc::make_mut(siblings).retain(|&entity| entity != child);
            if siblings.is_empty() {
                self.children.remove(&parent);
            }
            if let Some(parts) = self.parts.get_mut(&parent) {
                parts.retain(|_, entity| *entity != child);
                if parts.is_empty() {
                    self.parts.remove(&parent);
                }
            }
        }
    }

    pub(crate) fn retire(&mut self, entity: Entity) {
        self.detach(entity);
        let disabled = self.disabled.remove(&entity);
        if self.hidden.remove(&entity) || disabled {
            self.stamp.renew();
        }
    }

    pub(crate) fn disable(&mut self, entity: Entity, disabled: bool) {
        let changed = if disabled {
            self.disabled.insert(entity)
        } else {
            self.disabled.remove(&entity)
        };
        if changed {
            self.stamp.renew();
        }
    }

    pub(crate) fn empty(&self) -> bool {
        self.parents.is_empty() && self.disabled.is_empty()
    }

    pub(crate) fn encode(&self, digest: &mut Digest<'_>) {
        // The digest visits attached children and explicitly disabled entities only.
        (self.children.len() as u64).encode(digest);
        for (&parent, children) in &self.children {
            parent.0.encode(digest);
            (children.len() as u64).encode(digest);
            for child in children.iter() {
                child.0.encode(digest);
            }
        }
        (self.parts.len() as u64).encode(digest);
        for (&parent, parts) in &self.parts {
            parent.0.encode(digest);
            (parts.len() as u64).encode(digest);
            for (&part, child) in parts {
                part.id.encode(digest);
                child.0.encode(digest);
            }
        }
        (self.disabled.len() as u64).encode(digest);
        for entity in &self.disabled {
            entity.0.encode(digest);
        }
    }

    pub(crate) fn world<T: Transform>(
        &self,
        entity: Entity,
        local: impl Fn(Entity) -> Option<T>,
    ) -> T {
        fn world<T: Transform>(
            tree: &Tree,
            entity: Entity,
            local: &impl Fn(Entity) -> Option<T>,
        ) -> T {
            count(1);
            let place = local(entity).unwrap_or(T::ORIGIN);
            tree.parent(entity)
                .map_or(place, |parent| world(tree, parent, local).compose(place))
        }
        world(self, entity, &local)
    }
}

thread_local! {
    static WORKED: Cell<usize> = const { Cell::new(0) };
}

fn count(places: usize) {
    WORKED.set(WORKED.get().wrapping_add(places));
}

/// How many places of things on or under a parent this thread has worked out, by any route. It
/// says what attached things cost where a time would say how busy the machine is.
pub(crate) fn places_worked() -> usize {
    WORKED.get()
}

/// Answers about entities that each follow from the answer about what the entity is attached to.
///
/// Parents are worked out before their children and each answer once until the next
/// [`clear`](Self::clear), so asking about every link of a chain costs the chain's length.
pub(crate) struct Climb<R> {
    known: HashMap<Entity, R, BuildHasherDefault<IdentityHasher>>,
    /// The entities between the one asked about and the nearest known answer.
    walk: Vec<Entity>,
}

impl<R> Default for Climb<R> {
    fn default() -> Self {
        Self {
            known: HashMap::default(),
            walk: Vec::new(),
        }
    }
}

impl<R> Climb<R> {
    pub(crate) fn clear(&mut self) {
        if !self.known.is_empty() {
            self.known.clear();
        }
    }
}

impl<R: Copy> Climb<R> {
    /// The answer about an entity. `work` gives one from the entity and its parent's answer.
    pub(crate) fn answer(
        &mut self,
        tree: &Tree,
        entity: Entity,
        mut work: impl FnMut(Entity, Option<R>) -> R,
    ) -> R {
        let mut above = self.known.get(&entity).copied();
        let mut lowest = entity;
        self.walk.clear();
        while above.is_none() {
            self.walk.push(lowest);
            let Some(parent) = tree.parent(lowest) else {
                break;
            };
            lowest = parent;
            above = self.known.get(&parent).copied();
        }
        count(self.walk.len());
        while let Some(entity) = self.walk.pop() {
            let answer = work(entity, above);
            self.known.insert(entity, answer);
            above = Some(answer);
        }
        above.expect("the walk began at the entity")
    }
}

impl<T: Transform> Climb<T> {
    /// An entity's place in the world, each transform on the way there taken from `own`.
    pub(crate) fn world(
        &mut self,
        tree: &Tree,
        entity: Entity,
        own: impl Fn(Entity) -> Option<T>,
    ) -> T {
        self.answer(tree, entity, |entity, parent| {
            let own = own(entity).unwrap_or(T::ORIGIN);
            parent.map_or(own, |parent| parent.compose(own))
        })
    }
}

static EMPTY_TREE: std::sync::LazyLock<Arc<Tree>> = std::sync::LazyLock::new(Arc::default);

#[doc(hidden)]
/// ```
/// use thrum::{Family, __derive::Param};
/// let _ = <Family<'static> as Param>::State::default();
/// ```
pub struct FamilyRows {
    pub(super) tree: Arc<Tree>,
    live: Option<LiveDirectory>,
    requests: Arc<Mutex<Requests>>,
}

impl Default for FamilyRows {
    fn default() -> Self {
        Self {
            tree: Arc::clone(&EMPTY_TREE),
            live: None,
            requests: Arc::default(),
        }
    }
}

impl FamilyRows {
    pub(super) fn bind(&mut self, context: &ReadContext<'_>) {
        self.bind_candidate(context.candidate, context.entities);
    }

    pub(super) fn bind_candidate(
        &mut self,
        candidate: &crate::runtime::Candidate,
        entities: &LiveDirectory,
    ) {
        self.tree.clone_from(&candidate.state.tree);
        self.requests.clone_from(&candidate.requests);
        self.live = Some(Arc::clone(entities));
    }

    pub(super) fn release_tree(&mut self) {
        self.tree = Arc::clone(&EMPTY_TREE);
    }

    pub(super) fn release_directory(&mut self) {
        self.live = None;
    }

    pub(super) fn len(&self) -> usize {
        self.live.as_ref().map_or(0, |live| live.len())
    }

    fn slot(&self, entity: Entity) -> Option<u32> {
        let live = self.live.as_ref()?;
        let index = live.binary_search_by_key(&entity, |row| row.0).ok()?;
        Some(live[index].1.slot)
    }

    pub(super) fn alive(&self, entity: Entity) -> bool {
        self.slot(entity).is_some()
    }

    pub(super) fn part(&self, parent: Entity, part: Part) -> Entity {
        if let Some(&entity) = self
            .tree
            .parts
            .get(&parent)
            .and_then(|parts| parts.get(&part))
        {
            return entity;
        }
        self.refuse(|| {
            Error::refused(
                "T0309",
                format!("part {part:?} of {parent:?}"),
                "the entity has no such part",
                "Define the part with PrefabDef::part or use a part the prefab declares.",
            )
        });
        parent
    }

    /// Refuse the tick for a question about the place of something that has none.
    fn expect_alive(&self, entity: Entity) {
        if !self.alive(entity) {
            self.refuse(|| {
                Error::refused(
                    "T0313",
                    format!("the place of {entity:?}"),
                    "it was not in the world when the rule began",
                    "Ask alive(..) first. The rule that spawns something can ask its own Entities where it is, not its Family.",
                )
            });
        }
    }

    fn refuse(&self, error: impl FnOnce() -> Error) {
        self.requests
            .lock()
            .expect("rule requests")
            .error
            .get_or_insert_with(error);
    }
}

#[expect(unsafe_code, reason = "read the immutable rule-entry transform column")]
fn entry<T: Copy>(column: &RuleColumn<crate::data::Stored<T>>, row: usize) -> Option<T> {
    // SAFETY: The row is from this callback's live directory. Query writes are
    // held in projection scratch until the callback releases its loans.
    unsafe { column.read(row) }.map(|stored| stored.0)
}

pub(super) struct FamilyTransforms {
    rows: RuleRows,
    two: RuleColumn<crate::data::Stored<Transform2d>>,
    three: RuleColumn<crate::data::Stored<Transform3d>>,
}

impl FamilyTransforms {
    pub(super) fn bind(context: &ReadContext<'_>) -> Self {
        let loans = context.loans.expect("lending family transforms");
        Self {
            rows: loans.rows.expect("lending family row directory"),
            two: loans.column(),
            three: loans.column(),
        }
    }

    fn own2d(&self, rows: &FamilyRows, entity: Entity) -> Option<Transform2d> {
        entry(&self.two, self.physical(rows, entity)?)
    }

    fn own3d(&self, rows: &FamilyRows, entity: Entity) -> Option<Transform3d> {
        entry(&self.three, self.physical(rows, entity)?)
    }

    pub(super) fn world2d(&self, rows: &FamilyRows, entity: Entity) -> Transform2d {
        rows.expect_alive(entity);
        rows.tree.world(entity, |entity| self.own2d(rows, entity))
    }

    pub(super) fn world3d(&self, rows: &FamilyRows, entity: Entity) -> Transform3d {
        rows.expect_alive(entity);
        rows.tree.world(entity, |entity| self.own3d(rows, entity))
    }

    #[expect(
        unsafe_code,
        reason = "resolve live slots in the rule's fixed directory"
    )]
    fn physical(&self, family: &FamilyRows, entity: Entity) -> Option<usize> {
        let slot = family.slot(entity)?;
        // SAFETY: The family and directory come from the same live callback.
        Some(unsafe { self.rows.physical_row(slot) })
    }
}

/// Read the hierarchy and transforms as they stood when the rule began.
/// ```
/// use thrum::prelude::*;
/// fn living(family: Family, entity: Entity) -> bool { family.alive(entity) }
/// ```
pub struct Family<'a>(&'a FamilyRows, FamilyTransforms);

impl Family<'_> {
    /// Whether the entity was alive when the rule began.
    /// ```
    /// use thrum::prelude::*;
    /// fn living(family: Family, entity: Entity) -> bool { family.alive(entity) }
    /// ```
    pub fn alive(&self, entity: Entity) -> bool {
        self.0.alive(entity)
    }

    /// The entity's parent, if attached.
    /// ```
    /// use thrum::prelude::*;
    /// fn is_root(family: Family, entity: Entity) -> bool { family.parent(entity).is_none() }
    /// ```
    pub fn parent(&self, child: Entity) -> Option<Entity> {
        self.0.tree.parent(child)
    }

    /// The direct children of this parent, in attachment order.
    /// ```
    /// use thrum::prelude::*;
    /// fn first(family: Family, root: Entity) -> Option<Entity> { family.children(root).next() }
    /// ```
    pub fn children(&self, parent: Entity) -> impl ExactSizeIterator<Item = Entity> + use<> {
        self.0.tree.child_iter(parent)
    }

    /// Find a named child. A missing part refuses the tick.
    ///
    /// # Panics
    /// Only if the rule's request lock is poisoned.
    /// ```
    /// use thrum::prelude::*;
    /// fn socket(family: Family, root: Entity) -> Entity { family.part(root, Part::new("back")) }
    /// ```
    pub fn part(&self, parent: Entity, part: Part) -> Entity {
        self.0.part(parent, part)
    }

    /// Compose the 2D transform through its parents. An entity that is gone refuses the tick.
    /// ```
    /// use thrum::prelude::*;
    /// fn place(family: Family, entity: Entity) -> Vec2 { family.world2d(entity).position }
    /// ```
    pub fn world2d(&self, entity: Entity) -> Transform2d {
        self.1.world2d(self.0, entity)
    }

    /// What is attached to what.
    pub(crate) fn tree(&self) -> &Tree {
        &self.0.tree
    }

    /// An entity's own 2D transform when the rule began, which is relative to its parent.
    pub(crate) fn own2d(&self, entity: Entity) -> Option<Transform2d> {
        self.1.own2d(self.0, entity)
    }

    /// As [`own2d`](Self::own2d), in 3D.
    pub(crate) fn own3d(&self, entity: Entity) -> Option<Transform3d> {
        self.1.own3d(self.0, entity)
    }

    /// Compose the 3D transform through its parents. An entity that is gone refuses the tick.
    /// ```
    /// use thrum::prelude::*;
    /// fn place(family: Family, entity: Entity) -> Vec3 { family.world3d(entity).position }
    /// ```
    pub fn world3d(&self, entity: Entity) -> Transform3d {
        self.1.world3d(self.0, entity)
    }
}

// SAFETY: The adapter lends only snapshots of the transforms and the hierarchy.
#[expect(unsafe_code, reason = "read-only family parameter adapter")]
unsafe impl Param for Family<'_> {
    type State = FamilyRows;
    type Item<'t> = Family<'t>;

    fn describe(_: &str, list: &mut ParameterList) {
        list.family();
    }

    fn read(_: &mut Self::State, _: &ReadContext<'_>) -> Result {
        Ok(())
    }

    fn item<'t>(state: &'t mut Self::State, context: &ReadContext<'_>) -> Self::Item<'t> {
        state.bind(context);
        Family(state, FamilyTransforms::bind(context))
    }

    fn journal(state: &mut Self::State, _: &mut crate::rule::params::Context<'_, '_>) -> Result {
        state.release_tree();
        state.release_directory();
        Ok(())
    }
}

impl ReadOnly for Family<'_> {}
