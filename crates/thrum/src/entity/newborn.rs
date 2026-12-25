//! Where something spawned stands, asked by the rule that spawned it.
//!
//! The world gets it when the rule ends. Until then its place follows from the spawn and from what the rule has asked
//! of the family since, taken in that order, which is how the end of the rule will put it there. Each edit is taken
//! once and each place is remembered, so a long chain costs its length however often it is asked for.

use std::{
    any::Any,
    sync::{Mutex, PoisonError},
};

use super::{Changes, Entity, FamilyEdit, Reparent, TransformChange};
use crate::{
    data::Stored,
    transform::{Transform, Transform2d, Transform3d, preserve},
};

/// What a rule has learned of the places of its own spawns.
#[derive(Default)]
pub(super) struct Places {
    pub(super) two: Mutex<Births<Transform2d>>,
    pub(super) three: Mutex<Births<Transform3d>>,
}

impl Places {
    pub(super) fn clear(&mut self) {
        let two = self.two.get_mut();
        two.unwrap_or_else(PoisonError::into_inner).clear();
        let three = self.three.get_mut();
        three.unwrap_or_else(PoisonError::into_inner).clear();
    }
}

/// The spawns of a rule in the order of their births, after the first `taken` edits of the family.
pub(super) struct Births<T> {
    rows: Vec<Birth<T>>,
    taken: usize,
    /// How often something moved that carries others. Every place worked out before is out of date.
    moves: usize,
    /// The births between the one asked for and the nearest place that is known.
    walk: Vec<usize>,
}

struct Birth<T> {
    /// Its own transform, which is relative to its parent's.
    own: Option<T>,
    parent: Option<Entity>,
    /// Whether anything was ever attached to it.
    carries: bool,
    /// Its place in the world, and the moves it is true after.
    place: Option<(usize, T)>,
}

impl<T> Default for Births<T> {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            taken: 0,
            moves: 0,
            walk: Vec::new(),
        }
    }
}

impl<T> Births<T> {
    fn clear(&mut self) {
        self.rows.clear();
        (self.taken, self.moves) = (0, 0);
    }
}

impl<T: Transform> Births<T> {
    /// The place in the world of something this rule spawned, or of anything older as `before` gives it.
    pub(super) fn world(
        &mut self,
        changes: &Changes,
        entity: Entity,
        before: &dyn Fn(Entity) -> T,
    ) -> T {
        let Some(birth) = changes.birth_index(entity) else {
            return before(entity);
        };
        let own = |birth: usize| changes.spawns[birth].1.get::<T>(&changes.staging);
        if !changes.has_moves {
            // Nothing is attached yet, and what the rule sets goes straight into the spawn.
            return own(birth).unwrap_or(T::ORIGIN);
        }
        for birth in self.rows.len()..changes.spawns.len() {
            self.rows.push(Birth {
                own: own(birth),
                parent: None,
                carries: false,
                place: None,
            });
        }
        while let Some(&edit) = changes.family_edits.get(self.taken) {
            self.taken += 1;
            self.take(changes, edit, before);
        }
        self.place(changes, birth, before)
    }

    fn take(&mut self, changes: &Changes, edit: FamilyEdit, before: &dyn Fn(Entity) -> T) {
        match edit {
            FamilyEdit::SetTransform(entity, change) => {
                let change: &dyn Any = match &change {
                    TransformChange::Two(value) => value,
                    TransformChange::Three(value) => value,
                };
                if let Some(birth) = changes.birth_index(entity)
                    && let Some(value) = change.downcast_ref::<Option<Stored<T>>>()
                {
                    self.rows[birth].own = value.as_ref().map(|value| value.0);
                    self.moved(birth);
                }
            }
            FamilyEdit::Move(child, parent, how, _) => {
                let Some(birth) = changes.birth_index(child) else {
                    return;
                };
                if parent.is_some_and(|parent| self.hangs_on(changes, parent, birth)) {
                    // The end of the rule refuses a ring, so nothing moves.
                    return;
                }
                match how {
                    Reparent::World => {
                        let here = self.place(changes, birth, before);
                        let above = parent.map(|parent| match changes.birth_index(parent) {
                            Some(parent) => self.place(changes, parent, before),
                            None => before(parent),
                        });
                        // What cannot be kept is refused when the rule ends.
                        let own = preserve(above, here, child, parent).unwrap_or(here);
                        self.rows[birth].own = Some(own);
                    }
                    Reparent::At(pose) => {
                        if let Some(own) = pose.get() {
                            self.rows[birth].own = Some(own);
                        }
                    }
                    Reparent::Local => {}
                }
                self.rows[birth].parent = parent;
                if let Some(parent) = parent.and_then(|parent| changes.birth_index(parent)) {
                    self.rows[parent].carries = true;
                }
                self.moved(birth);
            }
            FamilyEdit::Disable(..) | FamilyEdit::Retire(_) => {}
        }
    }

    fn moved(&mut self, birth: usize) {
        self.rows[birth].place = None;
        self.moves += usize::from(self.rows[birth].carries);
    }

    /// Whether `entity` is this birth, or is attached to it or to anything that it carries.
    fn hangs_on(&self, changes: &Changes, entity: Entity, birth: usize) -> bool {
        let up = |&at: &usize| changes.birth_index(self.rows[at].parent?);
        let mut chain = std::iter::successors(changes.birth_index(entity), up);
        if self.rows[birth].carries {
            chain.any(|at| at == birth)
        } else {
            chain.next() == Some(birth)
        }
    }

    fn place(&mut self, changes: &Changes, birth: usize, before: &dyn Fn(Entity) -> T) -> T {
        self.walk.clear();
        let mut at = birth;
        let mut above = loop {
            let row = &self.rows[at];
            if let Some((moves, place)) = row.place
                && moves == self.moves
            {
                break Some(place);
            }
            self.walk.push(at);
            match row
                .parent
                .map(|parent| (parent, changes.birth_index(parent)))
            {
                Some((_, Some(parent))) => at = parent,
                Some((parent, None)) => break Some(before(parent)),
                None => break None,
            }
        };
        while let Some(at) = self.walk.pop() {
            let row = &mut self.rows[at];
            let own = row.own.unwrap_or(T::ORIGIN);
            let place = above.map_or(own, |above| above.compose(own));
            row.place = Some((self.moves, place));
            above = Some(place);
        }
        above.expect("the walk began at the birth")
    }
}
