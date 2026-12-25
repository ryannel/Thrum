//! Where something spawned stands, asked by the rule that spawned it.
//!
//! The world gets it when the rule ends. Until then its place follows from the spawn and from what the rule has asked
//! of the family since, taken in that order, which is how the end of the rule will put it there.

use std::any::Any;

use super::{Changes, Entity, FamilyEdit, Reparent, TransformChange};
use crate::{
    data::Stored,
    transform::{Transform, preserve},
};

/// How many parents up a place is worked out. A longer chain is a ring, which the end of the rule refuses.
const HIGHEST: usize = 64;

pub(super) struct Newborns<'a, T> {
    pub(super) changes: &'a Changes,
    /// Where everything older stood when the rule began.
    pub(super) before: &'a dyn Fn(Entity) -> T,
}

impl<T: Transform> Newborns<'_, T> {
    /// Its place in the world, whether this rule spawned it or it was there before.
    pub(super) fn world(&self, entity: Entity) -> T {
        self.placed(entity, self.changes.family_edits.len(), HIGHEST)
    }

    /// The place after the first `until` edits of the family.
    fn placed(&self, entity: Entity, until: usize, above: usize) -> T {
        if self.changes.birth_index(entity).is_none() {
            return (self.before)(entity);
        }
        if above == 0 {
            return T::ORIGIN;
        }
        let own = self.own(entity, until, above).unwrap_or(T::ORIGIN);
        match self.parent(entity, until) {
            Some(parent) => self.placed(parent, until, above - 1).compose(own),
            None => own,
        }
    }

    fn parent(&self, entity: Entity, until: usize) -> Option<Entity> {
        let mut edits = self.changes.family_edits[..until].iter().rev();
        edits.find_map(|edit| match *edit {
            FamilyEdit::Move(child, parent, ..) if child == entity => Some(parent),
            _ => None,
        })?
    }

    /// Its own transform, which is relative to its parent's.
    fn own(&self, entity: Entity, until: usize, above: usize) -> Option<T> {
        for index in (0..until).rev() {
            match self.changes.family_edits[index] {
                FamilyEdit::SetTransform(set, change) if set == entity => {
                    let change: &dyn Any = match &change {
                        TransformChange::Two(value) => value,
                        TransformChange::Three(value) => value,
                    };
                    if let Some(value) = change.downcast_ref::<Option<Stored<T>>>() {
                        return value.as_ref().map(|value| value.0);
                    }
                }
                FamilyEdit::Move(child, _, Reparent::At(pose), _) if child == entity => {
                    if let Some(pose) = pose.get() {
                        return Some(pose);
                    }
                }
                FamilyEdit::Move(child, parent, Reparent::World, _) if child == entity => {
                    let here = self.placed(entity, index, above - 1);
                    let parent_at = parent.map(|parent| self.placed(parent, index, above - 1));
                    // What cannot be kept is refused when the rule ends.
                    return Some(preserve(parent_at, here, entity, parent).unwrap_or(here));
                }
                _ => {}
            }
        }
        let birth = self.changes.birth_index(entity)?;
        self.changes.spawns[birth].1.get(&self.changes.staging)
    }
}
