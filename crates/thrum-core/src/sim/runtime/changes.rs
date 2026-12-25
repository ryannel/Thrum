//! What a reader that keeps something worked out from the world asks to learn whether it still
//! holds, and which slots to work out again.

use super::{
    ColumnRead, GameRuntime, ReadPermit, RegisteredWorldError, TickGame, WorldRead, WorldTxn,
};
use crate::sim::{ChangePoint, ChangedSlots};

impl<G: TickGame> GameRuntime<G> {
    /// How many slots the world, and whoever told it with [`WorldRead::look_at`], has looked at
    /// one by one so far. It says what a tick costs where a time would say how busy the machine
    /// is.
    pub fn looked(&self) -> u64 {
        self.world.looked()
    }
}

impl WorldRead<'_> {
    /// Which running world this is, so that a reader keeps nothing from another one.
    pub fn instance(&self) -> u64 {
        self.nonce
    }

    /// How many slots, from the first, ever held an entity. Every live entity is in one of them.
    pub fn used_slots(&self) -> usize {
        self.world.used()
    }

    /// A number that moves on whenever an entity comes or goes, and never goes back.
    pub fn lives(&self) -> u64 {
        self.world.lives()
    }

    /// Say that this many slots were looked at one by one, for [`GameRuntime::looked`].
    pub fn look_at(&self, slots: usize) {
        self.world.look_at(slots);
    }

    /// The slots of one component written after a moment, or all of them for a reader that has
    /// not looked yet. The component must be [followed](crate::sim::ComponentRegistry::follow):
    /// of any other the answer is always that any slot may have changed.
    ///
    /// # Errors
    ///
    /// The permit belongs to another runtime or callback.
    pub fn changed_since<T: Send + Sync + 'static>(
        &self,
        permit: &ReadPermit<T>,
        moment: Option<ChangePoint>,
    ) -> Result<ChangedSlots<'_>, RegisteredWorldError> {
        self.check(permit)?;
        let now = ChangePoint {
            nonce: self.nonce,
            at: self.world.written(permit.component),
        };
        let slots = moment
            .filter(|moment| moment.nonce == self.nonce)
            .and_then(|moment| self.world.written_since(permit.component, moment.at));
        Ok(ChangedSlots { now, slots })
    }

    pub(super) fn check<T: Send + Sync + 'static>(
        &self,
        permit: &ReadPermit<T>,
    ) -> Result<(), RegisteredWorldError> {
        if permit.nonce != self.nonce {
            return Err(RegisteredWorldError::WrongRuntime);
        }
        if self.system.is_some_and(|system| system != permit.system) {
            return Err(RegisteredWorldError::WrongSystem);
        }
        Ok(())
    }
}

impl WorldTxn<'_> {
    /// As [`WorldRead::look_at`], for what a system finds that it looked at when it ends.
    pub fn look_at(&self, slots: usize) {
        self.world.look_at(slots);
    }
}

impl<T: Send + Sync + 'static> ColumnRead<'_, T> {
    /// A number that moves on whenever an entity gains or loses this component, or its row
    /// moves, and never goes back.
    pub fn members(&self) -> u64 {
        (self.world.installs() << 40) + self.column.members()
    }

    /// How many entities have this component.
    pub fn held(&self) -> usize {
        self.column.held()
    }

    /// The slots of the entities that have this component, in the order their rows are stored.
    ///
    /// # Panics
    /// Never: a world's slots have u32 addresses.
    pub fn slots(&self) -> impl Iterator<Item = u32> + '_ {
        self.column
            .rows_present()
            .map(|row| u32::try_from(self.world.slot_at_row(row)).expect("validated slot capacity"))
    }
}
