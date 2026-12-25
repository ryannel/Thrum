//! Scoped access to fixed physical column storage for the SDK's rule adapter.

use std::{any::TypeId, marker::PhantomData, ptr::NonNull};

use super::{Handle, ReadPermit, RegisteredWorldError, WorldTxn, WritePermit};

/// Erased pointer to one fixed-capacity column. Access is checked by type and
/// requires the caller to uphold the transaction's scoped loan contract.
#[derive(Clone, Copy)]
pub struct RuleStorage {
    values: NonNull<()>,
    presence: Option<NonNull<u64>>,
    len: usize,
    type_id: TypeId,
}

// SAFETY: The token is inert unless accessed through the unsafe loan methods.
// Moving or sharing it does not borrow, dereference, or mutate its storage.
#[expect(unsafe_code, reason = "inert, transaction-scoped column address")]
unsafe impl Send for RuleStorage {}
// SAFETY: As for Send. Workers may access only the disjoint rows they own.
#[expect(unsafe_code, reason = "inert, transaction-scoped column address")]
unsafe impl Sync for RuleStorage {}

/// Typed fixed-capacity column address, bound once before a rule iterates rows.
pub struct RuleColumn<T> {
    storage: RuleStorage,
    marker: PhantomData<T>,
}

/// The fixed mapping from logical slots to physical rows during a rule.
#[derive(Clone, Copy)]
pub struct RuleRows {
    rows_by_slot: Option<NonNull<usize>>,
    len: usize,
}

// SAFETY: The token is inert without its unsafe lookup. During a valid loan
// the directory is immutable and every worker may read it.
#[expect(unsafe_code, reason = "inert, transaction-scoped directory address")]
unsafe impl Send for RuleRows {}
// SAFETY: As for Send. Lookups never write to the directory.
#[expect(unsafe_code, reason = "inert, transaction-scoped directory address")]
unsafe impl Sync for RuleRows {}

impl RuleStorage {
    /// Bind this address to its registered type.
    ///
    /// # Panics
    ///
    /// The requested type is not the column's type.
    pub fn typed<T: 'static>(self) -> RuleColumn<T> {
        assert_eq!(self.type_id, TypeId::of::<T>());
        RuleColumn {
            storage: self,
            marker: PhantomData,
        }
    }
}

impl RuleRows {
    /// Resolve the physical row of a logical slot in this rule's fixed layout.
    ///
    /// # Safety
    ///
    /// The loan must be live in its originating callback, before any further
    /// world access. The slot must belong to that world.
    ///
    /// # Panics
    ///
    /// The slot is outside the registered column.
    #[expect(
        unsafe_code,
        reason = "read the fixed directory of a scoped column loan"
    )]
    pub unsafe fn physical_row(self, slot: u32) -> usize {
        let slot = slot as usize;
        assert!(slot < self.len);
        self.rows_by_slot.map_or(slot, |rows| {
            // SAFETY: The live callback keeps the fixed-length directory
            // unchanged, and the slot is within its capacity.
            unsafe { *rows.as_ptr().wrapping_add(slot) }
        })
    }
}

impl<T> RuleColumn<T> {
    pub(in crate::sim) fn published(values: &[Option<T>]) -> Self
    where
        T: 'static,
    {
        RuleStorage {
            values: NonNull::from(values).cast(),
            presence: None,
            len: values.len(),
            type_id: TypeId::of::<T>(),
        }
        .typed()
    }

    /// Read a physical row.
    ///
    /// # Safety
    ///
    /// The source publication must stay borrowed for the returned lifetime,
    /// or the rule loan must still be in its originating callback before any
    /// further world access. The row must have no live mutable reference.
    ///
    /// # Panics
    ///
    /// The physical row is outside the registered column.
    #[expect(
        unsafe_code,
        reason = "read a row admitted by a scoped rule projection"
    )]
    pub unsafe fn read<'a>(&self, row: usize) -> Option<&'a T> {
        // SAFETY: Structural edits cannot change column presence during a live loan.
        let cell = unsafe { self.present_row_address(row) }?;
        // SAFETY: The caller guarantees the column is still live and that
        // this physical row has no concurrent exclusive loan.
        unsafe { &*cell }.as_ref()
    }

    /// Lend a physical row mutably and capture its first preimage for this rule.
    ///
    /// # Safety
    ///
    /// The column loan must still be in its originating callback, before any
    /// further world access. The callback must hold a write permit and must
    /// own the row exclusively for the lifetime of the returned reference.
    /// Submit the preimage to the transaction after all loans have ended,
    /// including on refusal or unwind.
    ///
    /// # Panics
    ///
    /// The physical row is outside the registered column.
    #[expect(
        unsafe_code,
        reason = "lend a row admitted exclusively by a scoped rule projection"
    )]
    pub unsafe fn write<'a, P>(
        &self,
        row: usize,
        prior: &'a mut Option<P>,
        capture: impl FnOnce(&T) -> P,
    ) -> Option<&'a mut T> {
        assert!(
            self.storage.presence.is_some(),
            "published columns are read-only"
        );
        // SAFETY: Structural edits cannot change column presence during a live loan.
        let cell = unsafe { self.present_row_address(row) }?;
        // SAFETY: The caller guarantees the column is still live and that it
        // holds the only loan of this physical row.
        let current = unsafe { &mut *cell }.as_mut()?;
        prior.get_or_insert_with(|| capture(current));
        Some(current)
    }

    #[expect(unsafe_code, reason = "read the presence bitmap of a live column")]
    unsafe fn present_row_address(&self, row: usize) -> Option<*mut Option<T>> {
        if row >= self.storage.len {
            // A page has no more rows than its last value needs.
            assert!(self.storage.presence.is_none(), "a row of the column");
            return None;
        }
        let present = self.storage.presence.is_none_or(|presence| {
            let word = presence.as_ptr().wrapping_add(row / 64);
            // SAFETY: The row bound gives a valid presence word during a live loan.
            unsafe { *word & (1 << (row % 64)) != 0 }
        });
        // Several optional projections may share a missing component. Do
        // not create even a temporary reference to its vacant cell.
        present.then(|| {
            self.storage
                .values
                .cast::<Option<T>>()
                .as_ptr()
                .wrapping_add(row)
        })
    }
}

impl WorldTxn<'_> {
    /// Prepare the logical-to-physical row mapping for scoped rule lookups.
    pub fn rule_rows(&self) -> RuleRows {
        RuleRows {
            rows_by_slot: self
                .world
                .directory()
                .map(|directory| NonNull::from(directory.rows_by_slot()).cast()),
            len: self.world.capacity(),
        }
    }

    /// Prepare a raw column address under a checked permit. Rule callbacks use
    /// read permits to bind projections and independently require a write
    /// permit for each exclusive projection.
    ///
    /// # Errors
    ///
    /// The permit belongs to another runtime or callback.
    pub fn rule_storage<T: Send + Sync + 'static>(
        &mut self,
        permit: &ReadPermit<T>,
    ) -> Result<RuleStorage, RegisteredWorldError> {
        if permit.nonce != self.nonce {
            return Err(RegisteredWorldError::WrongRuntime);
        }
        if permit.system != self.system {
            return Err(RegisteredWorldError::WrongSystem);
        }
        let (values, presence, len) = self.world.rule_column_addresses::<T>(permit.component);
        Ok(RuleStorage {
            values,
            presence: Some(presence),
            len,
            type_id: TypeId::of::<T>(),
        })
    }

    /// Journal the preimages from one column after a scoped callback.
    ///
    /// # Errors
    ///
    /// The permit belongs to another runtime or callback.
    ///
    /// # Safety
    ///
    /// Each row must be a current, present handle of this callback, with its
    /// true preimage from before the loan. No column loans may still be in use.
    #[expect(
        unsafe_code,
        reason = "preimages must belong to this callback's scoped loans"
    )]
    pub unsafe fn journal_rule_column<T: PartialEq + Send + Sync + 'static>(
        &mut self,
        permit: &WritePermit<T>,
        preimages: impl IntoIterator<Item = (Handle, T)>,
        finite: impl Fn(&T) -> bool,
    ) -> Result<(), RegisteredWorldError> {
        if permit.nonce != self.nonce {
            return Err(RegisteredWorldError::WrongRuntime);
        }
        if permit.system != self.system {
            return Err(RegisteredWorldError::WrongSystem);
        }
        self.world
            .journal_rule_column(permit.component, preimages, self.undo, self.dirty, finite)
    }
    /// Apply a column’s queued values after a scoped callback.
    ///
    /// # Errors
    ///
    /// The permit belongs to another runtime or callback.
    ///
    /// # Safety
    ///
    /// Each row must be a current, present handle of this callback, owned by this projection. No column loans may still be in use.
    #[expect(
        unsafe_code,
        reason = "writes must belong to this callback's scoped projection"
    )]
    pub unsafe fn apply_rule_column<T: PartialEq + Send + Sync + 'static>(
        &mut self,
        permit: &WritePermit<T>,
        writes: impl IntoIterator<Item = (Handle, T)>,
        finite: impl Fn(&T) -> bool,
    ) -> Result<(), RegisteredWorldError> {
        if permit.nonce != self.nonce {
            return Err(RegisteredWorldError::WrongRuntime);
        }
        if permit.system != self.system {
            return Err(RegisteredWorldError::WrongSystem);
        }
        self.world
            .apply_rule_column(permit.component, writes, self.undo, self.dirty, finite)
    }
}
