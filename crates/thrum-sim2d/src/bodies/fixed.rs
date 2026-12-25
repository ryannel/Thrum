//! The bodies that never move, kept from step to step, so that a step pays for those that a
//! moving body is near and not for the level.
use thrum_core::{
    StableId,
    profile::{Number as N, StateEncode},
};

use super::math::{half, length};
use super::solver::{BodyStep, SPECULATIVE, StepError};
use super::{BodyEntry, BodyKind, ContactEvent, Contacts, Settings};
use crate::{Circle, CircleIndex, valid_circle};

/// Static bodies that stay where they are. Their identities are above those of every other body
/// that is stepped among them.
#[derive(Default)]
pub struct FixedBodies {
    /// By identity.
    entries: Vec<BodyEntry>,
    ids: Vec<StableId>,
    circles: Vec<Circle>,
    /// A step refuses one of them, or two share an identity.
    faulty: bool,
    index: Option<(N, CircleIndex)>,
    chosen: Vec<usize>,
    given: usize,
}

impl FixedBodies {
    /// Keep these static bodies, which may come in any order.
    ///
    /// # Panics
    /// There are more than `u32::MAX`.
    pub fn new(mut entries: Vec<BodyEntry>) -> Self {
        entries.sort_unstable_by_key(|entry| entry.id);
        let circles: Vec<_> = (0..)
            .zip(&entries)
            .map(|(slot, entry)| Circle {
                slot,
                centre: entry.body.position,
                radius: entry.body.shape.bound() + SPECULATIVE * half(),
            })
            .collect();
        let ids: Vec<_> = entries.iter().map(|entry| entry.id).collect();
        let faulty = ids.windows(2).any(|pair| pair[0] == pair[1])
            || entries.iter().zip(&circles).any(|(entry, circle)| {
                entry.body.kind != BodyKind::Static
                    || !entry.body.is_finite()
                    || !valid_circle(circle)
            });
        Self {
            entries,
            ids,
            circles,
            faulty,
            index: None,
            chosen: Vec::new(),
            given: 0,
        }
    }

    /// How many there are.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// How many the last step was given.
    pub fn given(&self) -> usize {
        self.given
    }

    pub(super) fn ids(&self) -> &[StableId] {
        &self.ids
    }

    /// Add to `bodies` every one that can take part in the step: those a moving body may reach,
    /// those of the pairs kept and those the last step did not have.
    fn join(&mut self, settings: &Settings, bodies: &mut Vec<BodyEntry>, contacts: &Contacts) {
        /// Looking for a body's neighbours costs what a few fixed bodies cost a step.
        const WORTH: usize = 4;
        const FEW: usize = 32;
        let moving = bodies
            .iter()
            .filter(|entry| entry.body.kind == BodyKind::Dynamic)
            .count();
        if self.faulty
            || self.len() <= FEW
            || self.len() * WORTH <= moving
            || self.choose(settings, bodies, contacts).is_none()
        {
            bodies.extend_from_slice(&self.entries);
            self.given = self.len();
            return;
        }
        self.chosen.sort_unstable();
        self.chosen.dedup();
        bodies.extend(self.chosen.iter().map(|&at| self.entries[at]));
        self.given = self.chosen.len();
    }

    fn choose(
        &mut self,
        settings: &Settings,
        bodies: &[BodyEntry],
        contacts: &Contacts,
    ) -> Option<()> {
        let chosen = &mut self.chosen;
        chosen.clear();
        if self
            .index
            .as_ref()
            .is_none_or(|(cell, _)| *cell != settings.cell)
        {
            let mut index = CircleIndex::new(settings.cell).ok()?;
            index.build(&self.circles).ok()?;
            self.index = Some((settings.cell, index));
        }
        let (_, index) = self.index.as_ref()?;
        for entry in bodies {
            let body = &entry.body;
            if body.kind != BodyKind::Dynamic {
                continue;
            }
            // The solver looks no further than this, and less far for a body that sleeps.
            let bound = body.shape.bound();
            let travel = (length(body.linear) + body.angular.abs() * bound) * settings.tick;
            index
                .overlap(
                    body.position,
                    bound + travel + SPECULATIVE * half(),
                    |circle| chosen.push(circle.slot as usize),
                )
                .ok()?;
        }
        let ids = &self.ids;
        chosen.extend(
            contacts
                .pairs
                .iter()
                .flat_map(|pair| [pair.a, pair.b])
                .filter_map(|id| ids.binary_search(&id).ok()),
        );
        if let Some(supports) = &contacts.supports {
            let first = supports.partition_point(|id| *id < ids[0]);
            if supports[first..] != *ids.as_slice() {
                chosen
                    .extend((0..ids.len()).filter(|&at| supports.binary_search(&ids[at]).is_err()));
            }
        }
        Some(())
    }
}

impl BodyStep {
    /// [`step`](Self::step) among bodies that stay. The result is what it would be with them at
    /// the end of `bodies`, and `bodies` is left without them unless the step was refused.
    ///
    /// # Errors
    /// As [`step`](Self::step).
    ///
    /// # Panics
    /// As [`step`](Self::step).
    pub fn step_among(
        &mut self,
        settings: &Settings,
        bodies: &mut Vec<BodyEntry>,
        fixed: &mut FixedBodies,
        contacts: &mut Contacts,
        events: &mut Vec<ContactEvent>,
    ) -> Result<(), StepError> {
        let own = bodies.len();
        fixed.join(settings, bodies, contacts);
        self.run(settings, bodies, contacts, events)?;
        bodies.truncate(own);
        // The step wrote down those that it had.
        if let Some(supports) = &mut contacts.supports
            && let Some(first) = fixed.ids().first()
        {
            supports.truncate(supports.partition_point(|id| id < first));
            supports.extend_from_slice(fixed.ids());
        }
        Ok(())
    }
}
