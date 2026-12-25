//! Where the colliders of a world stand, kept from tick to tick and corrected by what changed.

use std::{
    collections::{BTreeMap, HashMap},
    hash::BuildHasherDefault,
};

use thrum_core::sim::{ChangePoint, WorldRead};
use thrum_sim2d::{Circle, MovingCircles, QueryError, Shape};

use super::{
    Body, CellSize, Collider2d, Geometry, Layer, SpaceColumns, collider_error, spatial_error,
};
use crate::{
    Entity, Num, Result, Transform2d, Transform3d,
    entity::family::Tree,
    frame::look::IdentityHasher,
    rule::{access::Bindings, looked::Looked},
};

/// The world that a [`Standing`] was last brought up to.
#[derive(Clone, Copy, PartialEq)]
struct Seen {
    colliders: ChangePoint,
    two: ChangePoint,
    three: ChangePoint,
    tree: u64,
    cell: CellSize,
}

/// Every collider of the world with its place, by slot, and a grid of each layer.
#[derive(Default)]
pub(super) struct Standing {
    seen: Option<Seen>,
    rows: Vec<Option<Body>>,
    slots: HashMap<Entity, u32, BuildHasherDefault<IdentityHasher>>,
    pub(super) layers: BTreeMap<Layer, LayerRows>,
    /// The attached and the disabled entities' slots, whose answers follow the family tree.
    family: Vec<u32>,
    /// How often a layer changed.
    pub(super) builds: u64,
    // Scratch: the slots to look at, and which run of changes each was last put on the list in.
    asked: Vec<u32>,
    listed: Vec<u32>,
    run: u32,
}

pub(super) struct LayerRows {
    /// Read through the methods below, which count what they look at.
    grid: MovingCircles,
    /// How many of its colliders are not circles.
    others: usize,
    /// No collider of the layer is further than this from where it stood when the tick began.
    pub(super) travel: Num,
    changed: bool,
    pub(super) builds: u64,
}

impl LayerRows {
    pub(super) fn has_non_circles(&self) -> bool {
        self.others != 0
    }

    pub(super) fn len(&self) -> usize {
        self.grid.len()
    }

    /// The radius that none in the grid's cells is above.
    pub(super) fn largest(&self) -> Num {
        Num(self.grid.largest())
    }

    /// Visit every collider of the layer.
    pub(super) fn each(&self, looked: &Looked, visit: impl FnMut(&Circle)) {
        looked.at(self.grid.len());
        self.grid.each(visit);
    }

    /// Visit those whose circle touches a shape.
    pub(super) fn touching(
        &self,
        looked: &Looked,
        shape: Shape,
        visit: impl FnMut(&Circle),
    ) -> std::result::Result<(), QueryError> {
        looked.at(self.grid.query(shape, visit)?);
        Ok(())
    }

    /// Visit those that may touch a shape, for a caller with a predicate of its own.
    pub(super) fn near(
        &self,
        looked: &Looked,
        shape: Shape,
        visit: impl FnMut(&Circle),
    ) -> std::result::Result<(), QueryError> {
        looked.at(self.grid.query_candidates(shape, visit)?);
        Ok(())
    }
}

fn round(body: &Body) -> bool {
    matches!(body.collider.geometry, Geometry::Circle(_))
}

impl Standing {
    pub(super) fn at(&self, slot: u32) -> Option<&Body> {
        self.rows.get(slot as usize)?.as_ref()
    }

    pub(super) fn body(&self, entity: Entity) -> Option<Body> {
        self.at(*self.slots.get(&entity)?).copied()
    }

    /// A new tick begins, and nothing has moved in it.
    pub(super) fn rest(&mut self) {
        for rows in self.layers.values_mut() {
            rows.travel = Num::ZERO;
        }
    }

    /// The first collider that the grid cannot hold, if there is one.
    pub(super) fn check(&self) -> Result {
        for rows in self.layers.values() {
            rows.grid.check().map_err(|error| {
                let QueryError::Body(slot) = error else {
                    return spatial_error(error);
                };
                let entity = self.at(slot).expect("a grid's body").entity;
                collider_error(entity)
            })?;
        }
        Ok(())
    }

    fn moment(world: &WorldRead<'_>, bindings: &Bindings, tree: &Tree, cell: CellSize) -> Seen {
        let now = "declared spatial read";
        Seen {
            colliders: world
                .changed_since(bindings.read::<Collider2d>(), None)
                .expect(now)
                .now,
            two: world
                .changed_since(bindings.read::<Transform2d>(), None)
                .expect(now)
                .now,
            three: world
                .changed_since(bindings.read::<Transform3d>(), None)
                .expect(now)
                .now,
            tree: tree.stamp(),
            cell,
        }
    }

    /// Whether nothing has changed that decides where a collider stands.
    pub(super) fn current(
        &self,
        world: &WorldRead<'_>,
        bindings: &Bindings,
        tree: &Tree,
        cell: CellSize,
    ) -> bool {
        self.seen == Some(Self::moment(world, bindings, tree, cell))
    }

    /// Bring every collider up to the world as it is. `start` answers where one stood when the
    /// tick began.
    pub(super) fn update(
        &mut self,
        world: &WorldRead<'_>,
        bindings: &Bindings,
        tree: &Tree,
        cell: CellSize,
        start: impl Fn(u32, Entity) -> Option<Body>,
    ) {
        let now = Self::moment(world, bindings, tree, cell);
        if self.seen == Some(now) {
            return;
        }
        if self.seen.is_some_and(|seen| seen.cell != cell) {
            *self = Self::default();
        }
        let columns = SpaceColumns::new(world, bindings, tree);
        self.list_changes(world, bindings, tree, &columns, now);
        let asked = std::mem::take(&mut self.asked);
        world.look_at(asked.len());
        for &slot in &asked {
            let body = world
                .live_at_slot(slot)
                .and_then(|live| columns.body(Entity(live.stable_id().0), live.handle()));
            self.place(slot, body, cell, &start);
        }
        self.asked = asked;
        for rows in self.layers.values_mut() {
            if std::mem::take(&mut rows.changed) {
                rows.grid.settle();
                rows.builds += 1;
                self.builds += 1;
            }
        }
        self.seen = Some(now);
    }

    /// List the slots whose collider may stand elsewhere than it did.
    fn list_changes(
        &mut self,
        world: &WorldRead<'_>,
        bindings: &Bindings,
        tree: &Tree,
        columns: &SpaceColumns<'_>,
        now: Seen,
    ) {
        self.asked.clear();
        self.run = self.run.wrapping_add(1);
        if self.run == 0 {
            self.listed.fill(0);
            self.run = 1;
        }
        let used = world.used_slots().max(self.rows.len());
        self.rows.resize(used, None);
        self.listed.resize(used, 0);
        let Self {
            asked, listed, run, ..
        } = self;
        let mut ask = |slot: u32| {
            if std::mem::replace(&mut listed[slot as usize], *run) != *run {
                asked.push(slot);
            }
        };
        let changed = self.seen.and_then(|seen| {
            let declared = "declared spatial read";
            Some([
                world
                    .changed_since(bindings.read::<Collider2d>(), Some(seen.colliders))
                    .expect(declared)
                    .slots?,
                world
                    .changed_since(bindings.read::<Transform2d>(), Some(seen.two))
                    .expect(declared)
                    .slots?,
                world
                    .changed_since(bindings.read::<Transform3d>(), Some(seen.three))
                    .expect(declared)
                    .slots?,
            ])
        });
        let Some([colliders, two, three]) = changed else {
            // Whatever stood here, and whatever stands here now.
            self.slots.values().copied().for_each(&mut ask);
            columns.colliders.slots().for_each(&mut ask);
            self.list_family(world, tree);
            return;
        };
        colliders.iter().copied().for_each(&mut ask);
        for &slot in two.iter().chain(three) {
            ask(slot);
            if tree.attached()
                && let Some(live) = world.live_at_slot(slot)
            {
                ask_below(world, tree, Entity(live.stable_id().0), &mut ask);
            }
        }
        if self.seen.is_none_or(|seen| seen.tree != now.tree) {
            self.family.iter().copied().for_each(&mut ask);
            self.list_family(world, tree);
            for &slot in &self.family {
                if std::mem::replace(&mut self.listed[slot as usize], self.run) != self.run {
                    self.asked.push(slot);
                }
            }
        }
    }

    fn list_family(&mut self, world: &WorldRead<'_>, tree: &Tree) {
        self.family.clear();
        self.family.extend(
            tree.attached_entities()
                .chain(tree.hidden_entities())
                .filter_map(|entity| Some(world.handle(entity.stable())?.slot)),
        );
    }

    /// Put what a slot holds now in place of what it held.
    fn place(
        &mut self,
        slot: u32,
        body: Option<Body>,
        cell: CellSize,
        start: &impl Fn(u32, Entity) -> Option<Body>,
    ) {
        let old = std::mem::replace(&mut self.rows[slot as usize], body);
        if old == body {
            // It may still have come from elsewhere in this tick, as in one that is played again.
            if let Some(body) = &body {
                self.travelled(slot, body, start);
            }
            return;
        }
        if let Some(old) = &old {
            // The entity may already have been found in another slot of a restored world.
            if body.is_none_or(|body| body.entity != old.entity)
                && self.slots.get(&old.entity) == Some(&slot)
            {
                self.slots.remove(&old.entity);
            }
            let layer = old.collider.layer;
            let rows = self.layers.get_mut(&layer).expect("a body's layer");
            rows.others -= usize::from(!round(old));
            if body.is_none_or(|body| body.collider.layer != layer) {
                rows.grid.take(slot);
                rows.changed = true;
            }
        }
        let Some(body) = body else { return };
        if old.is_none_or(|old| old.entity != body.entity) {
            self.slots.insert(body.entity, slot);
        }
        let rows = self
            .layers
            .entry(body.collider.layer)
            .or_insert_with(|| LayerRows {
                grid: MovingCircles::new(cell.0.0),
                others: 0,
                travel: Num::ZERO,
                changed: false,
                builds: 0,
            });
        rows.others += usize::from(!round(&body));
        let same_collision = old.is_some_and(|old| {
            old.entity == body.entity && old.centre == body.centre && old.collider == body.collider
        });
        if !same_collision {
            rows.grid.put(body.circle(slot));
            rows.changed = true;
        }
        self.travelled(slot, &body, start);
    }

    fn travelled(&mut self, slot: u32, body: &Body, start: &impl Fn(u32, Entity) -> Option<Body>) {
        if let Some(from) = start(slot, body.entity) {
            let rows = self.layers.get_mut(&body.collider.layer);
            let rows = rows.expect("a body's layer");
            rows.travel = rows.travel.max((from.centre - body.centre).length());
        }
    }
}

/// Everything that is carried by an entity.
fn ask_below(world: &WorldRead<'_>, tree: &Tree, entity: Entity, ask: &mut impl FnMut(u32)) {
    for &child in tree.children(entity) {
        if let Some(handle) = world.handle(child.stable()) {
            ask(handle.slot);
        }
        ask_below(world, tree, child, ask);
    }
}

#[cfg(test)]
mod tests;
