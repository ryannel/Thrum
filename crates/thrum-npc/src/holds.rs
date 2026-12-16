//! Claim table for carried things and held bodies: world state.
//!
//! Picking up a thing or holding another character's body is a claim in this table, answered at
//! once from serial rules or settled in entity order at the end of a parallel act pass, with the
//! same semantics as [`crate::Spots`]. Every target entity has at most one holder at a time.

use thrum_core::profile::{Digest, StateDecode, StateDecodeError, StateEncode, StateReader};
use thrum_sim3d::Vector3;

use crate::{ClaimEnd, Entity, HoldMode};

/// Whether a hold in [`Holds`] is a carried thing or a held character body.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum HoldKind {
    /// A carried thing (non-character entity, such as a crate or log).
    CarriedThing,
    /// A held character body, with how the holder moves it.
    HeldBody(HoldMode),
}

/// Phase of a claim in [`Holds`].
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum HoldPhase {
    /// Claimed while the carrier is still walking to pick it up (not yet attached).
    Claimed,
    /// Attached to the carrier (or actively held for a held body).
    Attached,
}

/// One active claim in [`Holds`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HoldEntry {
    /// The carried thing or held body.
    pub target: Entity,
    /// The carrier or holder.
    pub holder: Entity,
    /// Whether this is a carried thing or a held body (and its mode).
    pub kind: HoldKind,
    /// Whether the thing is only claimed (walking to it) or already attached.
    pub phase: HoldPhase,
    /// If held by a routine step, the routine depth (0 = top-level routine, >0 = subroutine);
    /// `None` if held directly by a rule.
    pub routine_depth: Option<u8>,
}

/// Host command emitted when a carried thing is attached or put down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CarryCommand {
    /// Attach `thing` to `carrier` so it rides with the carrier.
    Attach {
        /// The carrier.
        carrier: Entity,
        /// The carried thing.
        thing: Entity,
    },
    /// Detach `thing` from `carrier` and place it at `place`.
    PutDown {
        /// The former carrier.
        carrier: Entity,
        /// The carried thing.
        thing: Entity,
        /// Where the thing now stands (carrier's place or held spot's place).
        place: Vector3,
    },
}

/// Event emitted when a held body is released and returned to its earlier mover.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BodyReleased {
    /// The body that was released.
    pub body: Entity,
    /// The character that held it.
    pub former_holder: Entity,
}

/// Event emitted when a hold claim request was refused during parallel settlement.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HoldRefused {
    /// The character whose request was refused.
    pub holder: Entity,
    /// The target entity it asked to carry or hold.
    pub target: Entity,
    /// Why it was refused (`Taken` or `Settled`).
    pub why: ClaimEnd,
}

/// A hold request queued during Phase 1 of a parallel act pass.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct HoldRequest {
    /// Who asks (entity order breaks ties).
    pub holder: Entity,
    /// What entity to carry or hold.
    pub target: Entity,
    /// Carried thing or held body.
    pub kind: HoldKind,
    /// Initial phase (`Claimed` for pick-up walk, `Attached` for immediate hold).
    pub phase: HoldPhase,
    /// Routine depth owning the claim, or `None` for a rule.
    pub routine_depth: Option<u8>,
}

/// Hold requests collected in Phase 1 and settled in entity order in Phase 2.
#[derive(Clone, Debug, Default)]
pub struct HoldRequests(Vec<HoldRequest>);

impl HoldRequests {
    /// Queue a hold request.
    pub fn request(&mut self, req: HoldRequest) {
        self.0.push(req);
    }

    /// Cancel one unsettled request for `(holder, target)` if present.
    pub fn cancel(&mut self, holder: Entity, target: Entity) -> bool {
        if let Some(pos) = self
            .0
            .iter()
            .rposition(|r| r.holder == holder && r.target == target)
        {
            self.0.remove(pos);
            true
        } else {
            false
        }
    }

    /// Append another worker's requests.
    pub fn append(&mut self, other: &mut Self) {
        self.0.append(&mut other.0);
    }

    /// Number of waiting requests.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether no requests wait.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Clear all requests.
    pub fn clear(&mut self) {
        self.0.clear();
    }
}

/// Every carried thing and held body and who holds each: world state.
///
/// Entries are kept sorted by `target` entity so encoding and iteration are deterministic.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Holds {
    entries: Vec<HoldEntry>,
}

impl Holds {
    /// An empty hold table.
    pub fn new() -> Self {
        Self::default()
    }

    fn row(&self, target: Entity) -> Result<usize, usize> {
        self.entries.binary_search_by_key(&target, |e| e.target)
    }

    /// Look up the hold entry for `target`, if any.
    pub fn entry(&self, target: Entity) -> Option<HoldEntry> {
        self.row(target).ok().map(|i| self.entries[i])
    }

    /// Who holds `target` (as a carried thing or held body), if anyone.
    pub fn holder_of(&self, target: Entity) -> Option<Entity> {
        self.entry(target).map(|e| e.holder)
    }

    /// If `body` is currently held as a held body, returns `(holder, mode)`.
    pub fn body_held_by(&self, body: Entity) -> Option<(Entity, HoldMode)> {
        match self.entry(body) {
            Some(HoldEntry {
                holder,
                kind: HoldKind::HeldBody(mode),
                ..
            }) => Some((holder, mode)),
            _ => None,
        }
    }

    /// The carried thing held (attached) by `carrier`, if any.
    pub fn carried_by(&self, carrier: Entity) -> Option<Entity> {
        self.entries
            .iter()
            .find(|e| {
                e.holder == carrier
                    && e.kind == HoldKind::CarriedThing
                    && e.phase == HoldPhase::Attached
            })
            .map(|e| e.target)
    }

    /// A carried thing held (attached) by `carrier` directly via a rule (not owned by a routine).
    pub fn rule_carried_by(&self, carrier: Entity) -> Option<Entity> {
        self.entries
            .iter()
            .find(|e| {
                e.holder == carrier
                    && e.kind == HoldKind::CarriedThing
                    && e.phase == HoldPhase::Attached
                    && e.routine_depth.is_none()
            })
            .map(|e| e.target)
    }

    /// Any carried thing claimed or attached by `carrier`.
    pub fn carry_entry_by(&self, carrier: Entity) -> Option<HoldEntry> {
        self.entries
            .iter()
            .copied()
            .find(|e| e.holder == carrier && e.kind == HoldKind::CarriedThing)
    }

    /// The held body currently held by `holder`, if any.
    pub fn held_body_by(&self, holder: Entity) -> Option<HoldEntry> {
        self.entries
            .iter()
            .copied()
            .find(|e| e.holder == holder && matches!(e.kind, HoldKind::HeldBody(_)))
    }

    /// A held body currently held by `holder` directly via a rule (not owned by a routine).
    pub fn rule_held_body_by(&self, holder: Entity) -> Option<HoldEntry> {
        self.entries.iter().copied().find(|e| {
            e.holder == holder
                && matches!(e.kind, HoldKind::HeldBody(_))
                && e.routine_depth.is_none()
        })
    }

    /// All active entries, in ascending target entity order.
    pub fn entries(&self) -> &[HoldEntry] {
        &self.entries
    }

    /// Serial rule claim: immediately pick up `thing` for `carrier` (with no walk), attaching it.
    ///
    /// # Errors
    /// [`ClaimEnd::Taken`] if another character already holds `thing`.
    pub fn pick_up(
        &mut self,
        thing: Entity,
        carrier: Entity,
        commands: &mut Vec<CarryCommand>,
    ) -> Result<(), ClaimEnd> {
        match self.row(thing) {
            Ok(idx) => {
                let existing = &mut self.entries[idx];
                if existing.holder != carrier {
                    return Err(ClaimEnd::Taken);
                }
                if existing.phase != HoldPhase::Attached {
                    existing.phase = HoldPhase::Attached;
                    commands.push(CarryCommand::Attach { carrier, thing });
                }
                Ok(())
            }
            Err(at) => {
                self.entries.insert(
                    at,
                    HoldEntry {
                        target: thing,
                        holder: carrier,
                        kind: HoldKind::CarriedThing,
                        phase: HoldPhase::Attached,
                        routine_depth: None,
                    },
                );
                commands.push(CarryCommand::Attach { carrier, thing });
                Ok(())
            }
        }
    }

    /// Serial rule put-down: release whatever carried thing `carrier` holds and emit `PutDown`
    /// at `place`. Returns the released thing, if any.
    pub fn put_down(
        &mut self,
        carrier: Entity,
        place: Vector3,
        commands: &mut Vec<CarryCommand>,
    ) -> Option<Entity> {
        let pos = self
            .entries
            .iter()
            .position(|e| e.holder == carrier && e.kind == HoldKind::CarriedThing)?;
        let entry = self.entries.remove(pos);
        if entry.phase == HoldPhase::Attached {
            commands.push(CarryCommand::PutDown {
                carrier,
                thing: entry.target,
                place,
            });
        }
        Some(entry.target)
    }

    /// Serial rule hold of another character's body.
    ///
    /// # Errors
    /// [`ClaimEnd::Taken`] if another character already holds `body`.
    pub fn hold_body(
        &mut self,
        body: Entity,
        holder: Entity,
        mode: HoldMode,
    ) -> Result<(), ClaimEnd> {
        match self.row(body) {
            Ok(idx) => {
                if self.entries[idx].holder != holder {
                    return Err(ClaimEnd::Taken);
                }
                self.entries[idx].kind = HoldKind::HeldBody(mode);
                self.entries[idx].phase = HoldPhase::Attached;
                Ok(())
            }
            Err(at) => {
                self.entries.insert(
                    at,
                    HoldEntry {
                        target: body,
                        holder,
                        kind: HoldKind::HeldBody(mode),
                        phase: HoldPhase::Attached,
                        routine_depth: None,
                    },
                );
                Ok(())
            }
        }
    }

    /// Update how `holder` moves its held body (still, carried, or led). Returns whether `holder`
    /// currently holds `body`.
    pub fn set_body_mode(&mut self, body: Entity, holder: Entity, mode: HoldMode) -> bool {
        if let Ok(idx) = self.row(body)
            && self.entries[idx].holder == holder
            && matches!(self.entries[idx].kind, HoldKind::HeldBody(_))
        {
            self.entries[idx].kind = HoldKind::HeldBody(mode);
            true
        } else {
            false
        }
    }

    /// Serial rule release of a held body held by `holder`. Emits [`BodyReleased`] if held.
    pub fn let_go_body(
        &mut self,
        holder: Entity,
        released: &mut Vec<BodyReleased>,
    ) -> Option<Entity> {
        let pos = self
            .entries
            .iter()
            .position(|e| e.holder == holder && matches!(e.kind, HoldKind::HeldBody(_)))?;
        let entry = self.entries.remove(pos);
        released.push(BodyReleased {
            body: entry.target,
            former_holder: holder,
        });
        Some(entry.target)
    }

    /// Mark an already-claimed carried thing as attached when the carrier arrives, emitting
    /// [`CarryCommand::Attach`].
    pub fn attach_claimed(
        &mut self,
        thing: Entity,
        carrier: Entity,
        commands: &mut Vec<CarryCommand>,
    ) -> bool {
        if let Ok(idx) = self.row(thing)
            && self.entries[idx].holder == carrier
            && self.entries[idx].kind == HoldKind::CarriedThing
        {
            if self.entries[idx].phase != HoldPhase::Attached {
                self.entries[idx].phase = HoldPhase::Attached;
                commands.push(CarryCommand::Attach { carrier, thing });
            }
            true
        } else {
            false
        }
    }

    /// Release a specific claim held by `holder` on `target`. Emits `PutDown` if it was an
    /// attached carried thing, or `BodyReleased` if it was a held body.
    pub fn release(
        &mut self,
        target: Entity,
        holder: Entity,
        place: Vector3,
        commands: &mut Vec<CarryCommand>,
        released: &mut Vec<BodyReleased>,
    ) -> bool {
        let Ok(idx) = self.row(target) else {
            return false;
        };
        if self.entries[idx].holder != holder {
            return false;
        }
        let entry = self.entries.remove(idx);
        match entry.kind {
            HoldKind::CarriedThing => {
                if entry.phase == HoldPhase::Attached {
                    commands.push(CarryCommand::PutDown {
                        carrier: holder,
                        thing: target,
                        place,
                    });
                }
            }
            HoldKind::HeldBody(_) => {
                released.push(BodyReleased {
                    body: target,
                    former_holder: holder,
                });
            }
        }
        true
    }

    /// Settle queued parallel hold requests in ascending `(holder, target)` entity order.
    ///
    /// Returns the list of newly-granted held bodies `(body, holder)` so the caller can interrupt
    /// their routines and hold their choices on the same tick.
    pub fn settle(
        &mut self,
        requests: &mut HoldRequests,
        refused: &mut Vec<HoldRefused>,
    ) -> Vec<(Entity, Entity)> {
        requests.0.sort_unstable();
        requests
            .0
            .dedup_by(|a, b| a.holder == b.holder && a.target == b.target);
        let mut newly_held_bodies = Vec::new();
        for req in requests.0.drain(..) {
            match self.row(req.target) {
                Ok(idx) => {
                    let existing = &mut self.entries[idx];
                    if existing.holder == req.holder {
                        existing.kind = req.kind;
                        existing.phase = req.phase;
                        existing.routine_depth = req.routine_depth;
                    } else {
                        refused.push(HoldRefused {
                            holder: req.holder,
                            target: req.target,
                            why: ClaimEnd::Taken,
                        });
                    }
                }
                Err(at) => {
                    self.entries.insert(
                        at,
                        HoldEntry {
                            target: req.target,
                            holder: req.holder,
                            kind: req.kind,
                            phase: req.phase,
                            routine_depth: req.routine_depth,
                        },
                    );
                    if matches!(req.kind, HoldKind::HeldBody(_)) {
                        newly_held_bodies.push((req.target, req.holder));
                    }
                }
            }
        }
        newly_held_bodies
    }

    /// Release everything held by a despawning `holder`: carried things are put down at
    /// `last_place` (and NOT despawned), and held bodies are released with [`BodyReleased`].
    pub fn holder_despawned(
        &mut self,
        holder: Entity,
        last_place: Vector3,
        commands: &mut Vec<CarryCommand>,
        released: &mut Vec<BodyReleased>,
    ) {
        let mut i = 0;
        while i < self.entries.len() {
            if self.entries[i].holder == holder {
                let entry = self.entries.remove(i);
                match entry.kind {
                    HoldKind::CarriedThing => {
                        if entry.phase == HoldPhase::Attached {
                            commands.push(CarryCommand::PutDown {
                                carrier: holder,
                                thing: entry.target,
                                place: last_place,
                            });
                        }
                    }
                    HoldKind::HeldBody(_) => {
                        released.push(BodyReleased {
                            body: entry.target,
                            former_holder: holder,
                        });
                    }
                }
            } else {
                i += 1;
            }
        }
    }

    /// Remove any claim targeting a despawned entity.
    pub fn target_despawned(&mut self, target: Entity) {
        if let Ok(idx) = self.row(target) {
            self.entries.remove(idx);
        }
    }
}

// --- StateEncode / StateDecode ---

impl StateEncode for HoldKind {
    fn encode(&self, digest: &mut Digest<'_>) {
        match *self {
            Self::CarriedThing => 0_u8.encode(digest),
            Self::HeldBody(mode) => {
                1_u8.encode(digest);
                mode.encode(digest);
            }
        }
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for HoldKind {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        match u8::decode(reader)? {
            0 => Ok(Self::CarriedThing),
            1 => Ok(Self::HeldBody(HoldMode::decode(reader)?)),
            _ => Err(StateDecodeError::Invalid),
        }
    }
}

impl StateEncode for HoldPhase {
    fn encode(&self, digest: &mut Digest<'_>) {
        match self {
            Self::Claimed => 0_u8.encode(digest),
            Self::Attached => 1_u8.encode(digest),
        }
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for HoldPhase {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        match u8::decode(reader)? {
            0 => Ok(Self::Claimed),
            1 => Ok(Self::Attached),
            _ => Err(StateDecodeError::Invalid),
        }
    }
}

impl StateEncode for HoldEntry {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.target.0.encode(digest);
        self.holder.0.encode(digest);
        self.kind.encode(digest);
        self.phase.encode(digest);
        match self.routine_depth {
            Some(d) => {
                true.encode(digest);
                d.encode(digest);
            }
            None => false.encode(digest),
        }
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for HoldEntry {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let target = Entity(u32::decode(reader)?);
        let holder = Entity(u32::decode(reader)?);
        let kind = HoldKind::decode(reader)?;
        let phase = HoldPhase::decode(reader)?;
        let routine_depth = if bool::decode(reader)? {
            Some(u8::decode(reader)?)
        } else {
            None
        };
        Ok(Self {
            target,
            holder,
            kind,
            phase,
            routine_depth,
        })
    }
}

impl StateEncode for Holds {
    fn encode(&self, digest: &mut Digest<'_>) {
        (self.entries.len() as u64).encode(digest);
        for entry in &self.entries {
            entry.encode(digest);
        }
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for Holds {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let count = usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
        reader.charge_allocation(count.saturating_mul(size_of::<HoldEntry>()))?;
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            let entry = HoldEntry::decode(reader)?;
            if entries
                .last()
                .is_some_and(|last: &HoldEntry| last.target >= entry.target)
            {
                return Err(StateDecodeError::Invalid);
            }
            entries.push(entry);
        }
        Ok(Self { entries })
    }
}
