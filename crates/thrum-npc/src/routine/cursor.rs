//! Routine cursor: the complete world state of a character's running routine.
//!
//! Everything a later tick depends on to carry a routine forward lives in [`Cursor`], which
//! implements [`StateEncode`] and [`StateDecode`].

use thrum_core::profile::{
    Digest, Number, StateDecode, StateDecodeError, StateEncode, StateReader,
};
use thrum_sim3d::Vector3;

use crate::{About, Choice, Entity, Pace, SpotRef, SpotTag};

use super::{
    types::{RoutineError, RoutineFailure, RoutineId},
    wants::{
        ActivityId, GestureId, LookTarget, NavGate, NavGateId, NavLink, QueryFilter, ReachTarget,
        StanceId, SupportId, WantSet,
    },
};

/// Values resolved once when a step begins (from `Arg::Ask` or `GoTarget::Asked`), kept in world
/// state so subsequent ticks and decoded states never re-ask.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ResolvedArgs {
    /// Fixed place asked once at step start.
    pub place: Option<Vector3>,
    /// Activity asked once at step start.
    pub activity: Option<ActivityId>,
    /// Duration in ticks asked once at step start.
    pub duration: Option<u64>,
    /// Pace asked once at step start.
    pub pace: Option<Pace>,
    /// Query filter asked once at step start.
    pub filter: Option<QueryFilter>,
    /// Spot tag asked once at step start.
    pub tag: Option<SpotTag>,
    /// Stance asked once at step start.
    pub stance: Option<StanceId>,
    /// Look target asked once at step start.
    pub look: Option<LookTarget>,
    /// Gesture asked once at step start.
    pub gesture: Option<GestureId>,
    /// Reach target asked once at step start.
    pub reach: Option<ReachTarget>,
    /// Held support asked once at step start.
    pub support: Option<SupportId>,
    /// Whether a `ClaimAndGo` or `ClaimSpot` is awaiting Phase-2 settle on its starting tick.
    pub awaiting_claim: bool,
}

/// Side-step stack for an `Alongside` step.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SideStack<State> {
    /// Active frames of the side step (empty if the side step has already ended on its own).
    pub frames: Vec<FrameState<State>>,
    /// Whether the side step has already ended on its own while the main step continues.
    pub ended: bool,
}

/// What kind of crossing or gate handling is active inside a route-following step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CrossingKind {
    /// A declared crossing routine for a nav link.
    Link(NavLink),
    /// A declared gate routine for a nav gate.
    Gate(NavGate),
    /// The default straight-line crossing for a nav link with no declared routine.
    DefaultLink(NavLink),
    /// The default open-gate request for a shut nav gate with no declared routine.
    DefaultGate(NavGateId),
}

/// Active crossing or gate state running inside a `GoTo`, `ClaimAndGo`, or `Pursue` step.
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveCrossing<State> {
    /// Link or gate being crossed/opened.
    pub kind: CrossingKind,
    /// Declared crossing or gate routine ID (`None` for default crossing/gate).
    pub routine_id: Option<RoutineId>,
    /// Tick on which the crossing began.
    pub started_tick: u64,
    /// Step stack for a declared crossing or gate routine.
    pub frames: Vec<FrameState<State>>,
    /// For `DefaultGate`: whether the one-shot open request has already been emitted.
    pub gate_open_asked: bool,
}

impl<State> ActiveCrossing<State> {
    /// Merged wants of all active frames in this crossing.
    pub fn merged_wants(&self) -> WantSet {
        let mut w = WantSet::default();
        for frame in &self.frames {
            w = w.overlay(&frame.merged_wants());
        }
        w
    }

    /// Whether this crossing holds the character's scored choice.
    pub const fn holds_choice(&self) -> bool {
        matches!(
            self.kind,
            CrossingKind::Link(_) | CrossingKind::DefaultLink(_) | CrossingKind::Gate(_)
        )
    }
}

/// Extra per-frame state for WP11 steps (crossings, pick-up, hold-body, and subroutine-owned
/// carried/held-body entities), stored sparsely so frames without it encode byte-for-byte
/// identically to WP10.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameExtra<State> {
    /// Active crossing or gate handling inside a route-following step.
    pub crossing: Option<Box<ActiveCrossing<State>>>,
    /// Target entity resolved for a `PickUp` or `HoldBody` step.
    pub target_entity: Option<Entity>,
    /// Whether a `PickUp` or `HoldBody` step is awaiting Phase-2 hold settlement.
    pub awaiting_hold: bool,
    /// Carried thing owned by this `SubRoutine` frame (put down when this frame ends).
    pub carried: Option<Entity>,
    /// Held body owned by this `SubRoutine` frame (released when this frame ends).
    pub held_body: Option<Entity>,
}

impl<State> FrameExtra<State> {
    /// Whether all extra fields are empty/default.
    pub const fn is_empty(&self) -> bool {
        self.crossing.is_none()
            && self.target_entity.is_none()
            && !self.awaiting_hold
            && self.carried.is_none()
            && self.held_body.is_none()
    }
}

/// One active frame in the routine stack (depth 1..=4).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameState<State> {
    /// Index of this step in its parent list (routine steps, subroutine steps, or alternatives).
    pub step_slot: u16,
    /// Tick on which this step began.
    pub started_tick: u64,
    /// Last tick on which this step's body ran (used to compute `ticks_since` for custom steps).
    pub last_run_tick: Option<u64>,
    /// Whether this step has run its begin logic.
    pub begun: bool,
    /// Completed repetitions for `SubRoutine`.
    pub repeats_done: u32,
    /// For `Repeat::Forever`: tick of the last inner failure/time-out, waiting for next think.
    pub waiting_think_after_fail: Option<u64>,
    /// Spot held by this `SubRoutine` frame (released when this frame ends).
    pub held_spot: Option<SpotRef>,
    /// Spot currently being claimed or walked to by `ClaimAndGo` / `ClaimSpot`.
    pub pending_spot: Option<SpotRef>,
    /// Arguments resolved once when this step began.
    pub resolved: ResolvedArgs,
    /// Wants currently held by this step.
    pub wants: WantSet,
    /// Game-defined step state for `StepKind::Custom`.
    pub step_state: State,
    /// Side step state for `StepKind::Alongside`.
    pub side: Option<Box<SideStack<State>>>,
    /// Sparse WP11 frame state (active crossing/gate, pending carry/hold entity).
    pub extra: Option<Box<FrameExtra<State>>>,
}

impl<State> FrameState<State> {
    /// Collect the merged wants of this frame, its active side stack, and any active crossing.
    pub fn merged_wants(&self) -> WantSet {
        let mut w = self.wants;
        if let Some(side) = &self.side
            && !side.ended
        {
            for sf in &side.frames {
                w = w.overlay(&sf.merged_wants());
            }
        }
        if let Some(extra) = &self.extra
            && let Some(crossing) = &extra.crossing
        {
            w = w.overlay(&crossing.merged_wants());
        }
        w
    }

    /// Borrow active crossing if one is running inside this frame.
    pub fn crossing(&self) -> Option<&ActiveCrossing<State>> {
        self.extra.as_deref().and_then(|e| e.crossing.as_deref())
    }

    /// Mutably borrow (creating if needed) this frame's [`FrameExtra`].
    pub fn extra_mut(&mut self) -> &mut FrameExtra<State> {
        self.extra.get_or_insert_with(|| {
            Box::new(FrameExtra {
                crossing: None,
                target_entity: None,
                awaiting_hold: false,
                carried: None,
                held_body: None,
            })
        })
    }

    /// Clean up `self.extra` if it is completely empty.
    pub fn prune_extra(&mut self) {
        if self.extra.as_deref().is_some_and(FrameExtra::is_empty) {
            self.extra = None;
        }
    }
}

impl<State: Default> FrameState<State> {
    /// Create a fresh unbegun frame for `step_slot` at `tick`.
    pub fn new(step_slot: u16, tick: u64) -> Self {
        Self {
            step_slot,
            started_tick: tick,
            last_run_tick: None,
            begun: false,
            repeats_done: 0,
            waiting_think_after_fail: None,
            held_spot: None,
            pending_spot: None,
            resolved: ResolvedArgs::default(),
            wants: WantSet::default(),
            step_state: State::default(),
            side: None,
            extra: None,
        }
    }
}

/// Active running routine state inside [`Cursor`].
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveRoutine<State, Val> {
    /// Which routine is running.
    pub routine: RoutineId,
    /// What the routine is about.
    pub about: About,
    /// Tick on which the routine began.
    pub started_tick: u64,
    /// Whether a rule started this routine directly (holds choice until it ends).
    pub rule_started: bool,
    /// Whether `StepKind::ForgetTarget` explicitly removed the percept this routine is about,
    /// so the routine carries on about its last place without ending as lost.
    pub target_forgotten: bool,
    /// Spot held by the top-level routine.
    pub held_spot: Option<SpotRef>,
    /// Carried thing owned by the top-level routine (put down when the routine ends).
    pub carried: Option<Entity>,
    /// Held body owned by the top-level routine (released when the routine ends).
    pub held_body: Option<Entity>,
    /// Shared routine value, read through `StepView` and written by custom steps / endings.
    pub value: Val,
    /// Active step stack from outer (index 0) to inner (last).
    pub frames: Vec<FrameState<State>>,
}

impl<State, Val> ActiveRoutine<State, Val> {
    /// Merged wants across all active frames in this routine.
    pub fn merged_wants(&self) -> WantSet {
        let mut w = WantSet::default();
        for frame in &self.frames {
            w = w.overlay(&frame.merged_wants());
        }
        w
    }

    /// Effective held spot visible to the innermost running step: the innermost `SubRoutine`
    /// frame's `held_spot`, or the top-level routine's `held_spot`.
    pub fn effective_spot(&self) -> Option<SpotRef> {
        for frame in self.frames.iter().rev() {
            if frame.held_spot.is_some() {
                return frame.held_spot;
            }
        }
        self.held_spot
    }

    /// Effective carried thing owned by this routine: innermost `SubRoutine` frame's `carried`,
    /// or the top-level routine's `carried`.
    pub fn effective_carried(&self) -> Option<Entity> {
        for frame in self.frames.iter().rev() {
            if let Some(c) = frame.extra.as_deref().and_then(|e| e.carried) {
                return Some(c);
            }
        }
        self.carried
    }

    /// Effective held body owned by this routine: innermost `SubRoutine` frame's `held_body`,
    /// or the top-level routine's `held_body`.
    pub fn effective_held_body(&self) -> Option<Entity> {
        for frame in self.frames.iter().rev() {
            if let Some(b) = frame.extra.as_deref().and_then(|e| e.held_body) {
                return Some(b);
            }
        }
        self.held_body
    }

    /// Remove and return the innermost routine-owned carried thing.
    pub fn take_effective_carried(&mut self) -> Option<Entity> {
        for frame in self.frames.iter_mut().rev() {
            if let Some(c) = frame.extra.as_deref_mut().and_then(|e| e.carried.take()) {
                frame.prune_extra();
                return Some(c);
            }
        }
        self.carried.take()
    }

    /// Remove and return the innermost routine-owned held body.
    pub fn take_effective_held_body(&mut self) -> Option<Entity> {
        for frame in self.frames.iter_mut().rev() {
            if let Some(b) = frame.extra.as_deref_mut().and_then(|e| e.held_body.take()) {
                frame.prune_extra();
                return Some(b);
            }
        }
        self.held_body.take()
    }

    /// Set the carried thing for the enclosing `SubRoutine` frame (if `Some(depth)`) or top-level
    /// routine (if `None`), returning any previously owned carried thing at that scope.
    pub fn set_carried(&mut self, sub_depth: Option<usize>, thing: Entity) -> Option<Entity> {
        match sub_depth {
            Some(depth) => self.frames[depth].extra_mut().carried.replace(thing),
            None => self.carried.replace(thing),
        }
    }

    /// Set the held body for the enclosing `SubRoutine` frame (if `Some(depth)`) or top-level
    /// routine (if `None`), returning any previously owned held body at that scope.
    pub fn set_held_body(&mut self, sub_depth: Option<usize>, body: Entity) -> Option<Entity> {
        match sub_depth {
            Some(depth) => self.frames[depth].extra_mut().held_body.replace(body),
            None => self.held_body.replace(body),
        }
    }

    /// Whether any active frame currently has a crossing holding the choice.
    pub fn crossing_holds_choice(&self) -> bool {
        self.frames
            .iter()
            .any(|f| f.crossing().is_some_and(ActiveCrossing::holds_choice))
    }
}

/// What happens after an exit activity finishes its exact tick count.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AfterExit {
    /// Continue stepping the current routine (its next step is already queued on the stack).
    ContinueRoutine,
    /// The routine ended; check choice / pending start on the tick after exit finishes.
    StartNext,
}

/// An exit activity currently playing for a fixed number of ticks with steering at stop.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExitState {
    /// Activity being played.
    pub activity: ActivityId,
    /// Remaining ticks after the current tick (0 means this is the final tick; next tick begins
    /// the following step or routine).
    pub remaining_ticks: u32,
    /// Total ticks the exit activity runs for.
    pub total_ticks: u32,
    /// Tick on which the exit activity began.
    pub started_tick: u64,
    /// What to do when the exit finishes.
    pub after: AfterExit,
}

/// A rule-started routine queued behind an active exit activity.
#[derive(Clone, Debug, PartialEq)]
pub struct PendingStart<Val> {
    /// Routine to start.
    pub routine: RoutineId,
    /// Target it is about.
    pub about: About,
    /// Initial routine value.
    pub value: Val,
}

/// Complete world state of a character's routine progress.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cursor<State = (), Val = ()> {
    /// Currently running routine, if any.
    pub active: Option<ActiveRoutine<State, Val>>,
    /// Exit activity currently playing, if any.
    pub exit: Option<ExitState>,
    /// Most recent routine failure or time-out, shown to the next scoring.
    pub last_failure: Option<RoutineFailure>,
    /// Tick on which the character last ran its think pass.
    pub last_think_tick: u64,
    /// Whether the character currently has a running step marked `hold_choice`.
    pub step_holding_choice: bool,
    /// Pending rule-started routine waiting for an exit activity to finish.
    pub pending_start: Option<PendingStart<Val>>,
}

impl<State, Val> Cursor<State, Val> {
    /// An idle cursor with no running routine.
    pub fn new() -> Self
    where
        State: Default,
        Val: Default,
    {
        Self {
            active: None,
            exit: None,
            last_failure: None,
            last_think_tick: 0,
            step_holding_choice: false,
            pending_start: None,
        }
    }

    /// Whether the character is currently running a routine (or playing its exit activity).
    pub fn is_running(&self) -> bool {
        self.active.is_some()
    }

    /// Whether a routine or step currently holds the character's scored choice.
    pub fn holds_choice(&self) -> bool {
        self.step_holding_choice
            || self
                .active
                .as_ref()
                .is_some_and(|a| a.rule_started || a.target_forgotten)
    }

    /// The running routine's ID, if any.
    pub fn running_routine(&self) -> Option<RoutineId> {
        self.active.as_ref().map(|a| a.routine)
    }

    /// The spot currently held by the running routine (innermost frame or top-level), if any.
    pub fn held_spot(&self) -> Option<SpotRef> {
        self.active.as_ref().and_then(ActiveRoutine::effective_spot)
    }

    /// The running routine's shared value, if a routine is running.
    pub fn value(&self) -> Option<&Val> {
        self.active.as_ref().map(|a| &a.value)
    }

    /// The last failure or time-out waiting to be seen by the next scoring.
    pub fn last_failure(&self) -> Option<RoutineFailure> {
        self.last_failure
    }
}

/// A character's overlay: a second, light scored choice and its own routine cursor. World state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay<State = (), Val = ()> {
    /// Overlay scored choice (own cadence, bonus, minimum stay).
    pub choice: Choice,
    /// Overlay routine cursor (world state).
    pub cursor: Cursor<State, Val>,
}

impl<State, Val> Overlay<State, Val> {
    /// Construct a fresh idle overlay.
    pub fn new() -> Self
    where
        State: Default,
        Val: Default,
    {
        Self {
            choice: Choice::default(),
            cursor: Cursor::new(),
        }
    }
}

/// Slot holding at most one [`Overlay`] on a character; attaching a second is refused.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CharacterOverlay<State = (), Val = ()> {
    overlay: Option<Overlay<State, Val>>,
}

impl<State, Val> CharacterOverlay<State, Val> {
    /// An empty overlay slot.
    pub fn new() -> Self {
        Self { overlay: None }
    }

    /// Attach an overlay to this character.
    ///
    /// # Errors
    /// [`RoutineError::SecondOverlay`] if an overlay is already attached.
    pub fn attach(&mut self, overlay: Overlay<State, Val>) -> Result<(), RoutineError> {
        if self.overlay.is_some() {
            return Err(RoutineError::SecondOverlay);
        }
        self.overlay = Some(overlay);
        Ok(())
    }

    /// Borrow the attached overlay, if any.
    pub fn get(&self) -> Option<&Overlay<State, Val>> {
        self.overlay.as_ref()
    }

    /// Mutably borrow the attached overlay, if any.
    pub fn get_mut(&mut self) -> Option<&mut Overlay<State, Val>> {
        self.overlay.as_mut()
    }
}

// --- StateEncode / StateDecode ---

fn encode_opt<T: StateEncode>(value: Option<&T>, digest: &mut Digest<'_>) {
    match value {
        Some(v) => {
            true.encode(digest);
            v.encode(digest);
        }
        None => false.encode(digest),
    }
}

fn decode_opt<T: StateDecode>(reader: &mut StateReader<'_>) -> Result<Option<T>, StateDecodeError> {
    if bool::decode(reader)? {
        Ok(Some(T::decode(reader)?))
    } else {
        Ok(None)
    }
}

fn encode_opt_vec3(value: Option<Vector3>, digest: &mut Digest<'_>) {
    match value {
        Some(v) => {
            true.encode(digest);
            [v.x, v.y, v.z].encode(digest);
        }
        None => false.encode(digest),
    }
}

fn decode_opt_vec3(reader: &mut StateReader<'_>) -> Result<Option<Vector3>, StateDecodeError> {
    if bool::decode(reader)? {
        let [x, y, z] = <[Number; 3]>::decode(reader)?;
        Ok(Some(Vector3::new(x, y, z)))
    } else {
        Ok(None)
    }
}

impl StateEncode for ResolvedArgs {
    fn encode(&self, digest: &mut Digest<'_>) {
        encode_opt_vec3(self.place, digest);
        encode_opt(self.activity.as_ref(), digest);
        encode_opt(self.duration.as_ref(), digest);
        encode_opt(self.pace.as_ref(), digest);
        encode_opt(self.filter.as_ref(), digest);
        match self.tag {
            Some(SpotTag(bits)) => {
                true.encode(digest);
                bits.encode(digest);
            }
            None => false.encode(digest),
        }
        encode_opt(self.stance.as_ref(), digest);
        encode_opt(self.look.as_ref(), digest);
        encode_opt(self.gesture.as_ref(), digest);
        encode_opt(self.reach.as_ref(), digest);
        encode_opt(self.support.as_ref(), digest);
        self.awaiting_claim.encode(digest);
    }

    fn is_finite(&self) -> bool {
        self.place.is_none_or(|v| [v.x, v.y, v.z].is_finite())
            && self.look.as_ref().is_none_or(StateEncode::is_finite)
            && self.reach.as_ref().is_none_or(StateEncode::is_finite)
    }
}

impl StateDecode for ResolvedArgs {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let place = decode_opt_vec3(reader)?;
        let activity = decode_opt(reader)?;
        let duration = decode_opt(reader)?;
        let pace = decode_opt(reader)?;
        let filter = decode_opt(reader)?;
        let tag = if bool::decode(reader)? {
            Some(SpotTag(u32::decode(reader)?))
        } else {
            None
        };
        let stance = decode_opt(reader)?;
        let look = decode_opt(reader)?;
        let gesture = decode_opt(reader)?;
        let reach = decode_opt(reader)?;
        let support = decode_opt(reader)?;
        let awaiting_claim = bool::decode(reader)?;
        Ok(Self {
            place,
            activity,
            duration,
            pace,
            filter,
            tag,
            stance,
            look,
            gesture,
            reach,
            support,
            awaiting_claim,
        })
    }
}

impl<State: StateEncode> StateEncode for SideStack<State> {
    fn encode(&self, digest: &mut Digest<'_>) {
        (self.frames.len() as u64).encode(digest);
        for f in &self.frames {
            f.encode(digest);
        }
        self.ended.encode(digest);
    }

    fn is_finite(&self) -> bool {
        self.frames.iter().all(StateEncode::is_finite)
    }
}

impl<State: StateDecode> StateDecode for SideStack<State> {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let len = usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
        if len > super::types::MAX_ROUTINE_DEPTH {
            return Err(StateDecodeError::Invalid);
        }
        reader.charge_allocation(len.saturating_mul(size_of::<FrameState<State>>()))?;
        let mut frames = Vec::with_capacity(len);
        for _ in 0..len {
            frames.push(FrameState::decode(reader)?);
        }
        let ended = bool::decode(reader)?;
        Ok(Self { frames, ended })
    }
}

impl StateEncode for CrossingKind {
    fn encode(&self, digest: &mut Digest<'_>) {
        match *self {
            Self::Link(link) => {
                0_u8.encode(digest);
                link.encode(digest);
            }
            Self::Gate(gate) => {
                1_u8.encode(digest);
                gate.encode(digest);
            }
            Self::DefaultLink(link) => {
                2_u8.encode(digest);
                link.encode(digest);
            }
            Self::DefaultGate(id) => {
                3_u8.encode(digest);
                id.encode(digest);
            }
        }
    }
    fn is_finite(&self) -> bool {
        match *self {
            Self::Link(link) | Self::DefaultLink(link) => link.is_finite(),
            Self::Gate(_) | Self::DefaultGate(_) => true,
        }
    }
}

impl StateDecode for CrossingKind {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Link(NavLink::decode(reader)?),
            1 => Self::Gate(NavGate::decode(reader)?),
            2 => Self::DefaultLink(NavLink::decode(reader)?),
            3 => Self::DefaultGate(NavGateId::decode(reader)?),
            _ => return Err(StateDecodeError::Invalid),
        })
    }
}

impl<State: StateEncode> StateEncode for ActiveCrossing<State> {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.kind.encode(digest);
        encode_opt(self.routine_id.as_ref(), digest);
        self.started_tick.encode(digest);
        (self.frames.len() as u64).encode(digest);
        for f in &self.frames {
            f.encode(digest);
        }
        self.gate_open_asked.encode(digest);
    }
    fn is_finite(&self) -> bool {
        self.kind.is_finite() && self.frames.iter().all(StateEncode::is_finite)
    }
}

impl<State: StateDecode> StateDecode for ActiveCrossing<State> {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let kind = CrossingKind::decode(reader)?;
        let routine_id = decode_opt(reader)?;
        let started_tick = u64::decode(reader)?;
        let len = usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
        if len > super::types::MAX_ROUTINE_DEPTH {
            return Err(StateDecodeError::Invalid);
        }
        reader.charge_allocation(len.saturating_mul(size_of::<FrameState<State>>()))?;
        let mut frames = Vec::with_capacity(len);
        for _ in 0..len {
            frames.push(FrameState::decode(reader)?);
        }
        let gate_open_asked = bool::decode(reader)?;
        Ok(Self {
            kind,
            routine_id,
            started_tick,
            frames,
            gate_open_asked,
        })
    }
}

impl<State: StateEncode> StateEncode for FrameExtra<State> {
    fn encode(&self, digest: &mut Digest<'_>) {
        encode_opt(self.crossing.as_deref(), digest);
        encode_opt_entity(self.target_entity, digest);
        self.awaiting_hold.encode(digest);
        encode_opt_entity(self.carried, digest);
        encode_opt_entity(self.held_body, digest);
    }
    fn is_finite(&self) -> bool {
        self.crossing.as_deref().is_none_or(StateEncode::is_finite)
    }
}

impl<State: StateDecode> StateDecode for FrameExtra<State> {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let crossing = decode_opt::<ActiveCrossing<State>>(reader)?.map(Box::new);
        let target_entity = decode_opt_entity(reader)?;
        let awaiting_hold = bool::decode(reader)?;
        let carried = decode_opt_entity(reader)?;
        let held_body = decode_opt_entity(reader)?;
        Ok(Self {
            crossing,
            target_entity,
            awaiting_hold,
            carried,
            held_body,
        })
    }
}

fn encode_opt_entity(entity: Option<Entity>, digest: &mut Digest<'_>) {
    match entity {
        Some(Entity(slot)) => {
            true.encode(digest);
            slot.encode(digest);
        }
        None => false.encode(digest),
    }
}

fn decode_opt_entity(reader: &mut StateReader<'_>) -> Result<Option<Entity>, StateDecodeError> {
    if bool::decode(reader)? {
        Ok(Some(Entity(u32::decode(reader)?)))
    } else {
        Ok(None)
    }
}

impl<State: StateEncode> StateEncode for FrameState<State> {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.step_slot.encode(digest);
        self.started_tick.encode(digest);
        encode_opt(self.last_run_tick.as_ref(), digest);
        self.begun.encode(digest);
        self.repeats_done.encode(digest);
        encode_opt(self.waiting_think_after_fail.as_ref(), digest);
        encode_opt(self.held_spot.as_ref(), digest);
        encode_opt(self.pending_spot.as_ref(), digest);
        self.resolved.encode(digest);
        self.wants.encode(digest);
        self.step_state.encode(digest);
        let extra = self.extra.as_deref().filter(|e| !e.is_empty());
        // Tags 0/1 match WP10 Option<SideStack> byte-for-byte when `extra` is empty.
        match (self.side.as_deref(), extra) {
            (None, None) => 0_u8.encode(digest),
            (Some(side), None) => {
                1_u8.encode(digest);
                side.encode(digest);
            }
            (None, Some(ex)) => {
                2_u8.encode(digest);
                ex.encode(digest);
            }
            (Some(side), Some(ex)) => {
                3_u8.encode(digest);
                side.encode(digest);
                ex.encode(digest);
            }
        }
    }

    fn is_finite(&self) -> bool {
        self.resolved.is_finite()
            && self.wants.is_finite()
            && self.step_state.is_finite()
            && self.side.as_deref().is_none_or(StateEncode::is_finite)
            && self.extra.as_deref().is_none_or(StateEncode::is_finite)
    }
}

impl<State: StateDecode> StateDecode for FrameState<State> {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let step_slot = u16::decode(reader)?;
        let started_tick = u64::decode(reader)?;
        let last_run_tick = decode_opt(reader)?;
        let begun = bool::decode(reader)?;
        let repeats_done = u32::decode(reader)?;
        let waiting_think_after_fail = decode_opt(reader)?;
        let held_spot = decode_opt(reader)?;
        let pending_spot = decode_opt(reader)?;
        let resolved = ResolvedArgs::decode(reader)?;
        let wants = WantSet::decode(reader)?;
        let step_state = State::decode(reader)?;
        let (side, extra) = match u8::decode(reader)? {
            0 => (None, None),
            1 => (Some(Box::new(SideStack::decode(reader)?)), None),
            2 => (None, Some(Box::new(FrameExtra::decode(reader)?))),
            3 => (
                Some(Box::new(SideStack::decode(reader)?)),
                Some(Box::new(FrameExtra::decode(reader)?)),
            ),
            _ => return Err(StateDecodeError::Invalid),
        };
        Ok(Self {
            step_slot,
            started_tick,
            last_run_tick,
            begun,
            repeats_done,
            waiting_think_after_fail,
            held_spot,
            pending_spot,
            resolved,
            wants,
            step_state,
            side,
            extra,
        })
    }
}

impl<State: StateEncode, Val: StateEncode> StateEncode for ActiveRoutine<State, Val> {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.routine.encode(digest);
        self.about.encode(digest);
        self.started_tick.encode(digest);
        let has_holds = self.carried.is_some() || self.held_body.is_some();
        // Tags 0/1 match WP10 bool `rule_started` byte-for-byte when no carried/held_body and
        // `!target_forgotten`; bits: 0 = rule_started, 1 = has_holds, 2 = target_forgotten.
        let tag = u8::from(self.rule_started)
            + if has_holds { 2 } else { 0 }
            + if self.target_forgotten { 4 } else { 0 };
        tag.encode(digest);
        if has_holds {
            encode_opt_entity(self.carried, digest);
            encode_opt_entity(self.held_body, digest);
        }
        encode_opt(self.held_spot.as_ref(), digest);
        self.value.encode(digest);
        (self.frames.len() as u64).encode(digest);
        for f in &self.frames {
            f.encode(digest);
        }
    }

    fn is_finite(&self) -> bool {
        self.about.is_finite()
            && self.value.is_finite()
            && self.frames.iter().all(StateEncode::is_finite)
    }
}

impl<State: StateDecode, Val: StateDecode> StateDecode for ActiveRoutine<State, Val> {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let routine = RoutineId::decode(reader)?;
        let about = About::decode(reader)?;
        let started_tick = u64::decode(reader)?;
        let tag = u8::decode(reader)?;
        if tag > 7 {
            return Err(StateDecodeError::Invalid);
        }
        let rule_started = (tag & 1) != 0;
        let has_holds = (tag & 2) != 0;
        let target_forgotten = (tag & 4) != 0;
        let (carried, held_body) = if has_holds {
            (decode_opt_entity(reader)?, decode_opt_entity(reader)?)
        } else {
            (None, None)
        };
        let held_spot = decode_opt(reader)?;
        let value = Val::decode(reader)?;
        let len = usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
        if len > super::types::MAX_ROUTINE_DEPTH {
            return Err(StateDecodeError::Invalid);
        }
        reader.charge_allocation(len.saturating_mul(size_of::<FrameState<State>>()))?;
        let mut frames = Vec::with_capacity(len);
        for _ in 0..len {
            frames.push(FrameState::decode(reader)?);
        }
        Ok(Self {
            routine,
            about,
            started_tick,
            rule_started,
            target_forgotten,
            held_spot,
            carried,
            held_body,
            value,
            frames,
        })
    }
}

impl StateEncode for AfterExit {
    fn encode(&self, digest: &mut Digest<'_>) {
        match self {
            Self::ContinueRoutine => 0_u8.encode(digest),
            Self::StartNext => 1_u8.encode(digest),
        }
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for AfterExit {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        match u8::decode(reader)? {
            0 => Ok(Self::ContinueRoutine),
            1 => Ok(Self::StartNext),
            _ => Err(StateDecodeError::Invalid),
        }
    }
}

impl StateEncode for ExitState {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.activity.encode(digest);
        self.remaining_ticks.encode(digest);
        self.total_ticks.encode(digest);
        self.started_tick.encode(digest);
        self.after.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for ExitState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            activity: ActivityId::decode(reader)?,
            remaining_ticks: u32::decode(reader)?,
            total_ticks: u32::decode(reader)?,
            started_tick: u64::decode(reader)?,
            after: AfterExit::decode(reader)?,
        })
    }
}

impl<Val: StateEncode> StateEncode for PendingStart<Val> {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.routine.encode(digest);
        self.about.encode(digest);
        self.value.encode(digest);
    }
    fn is_finite(&self) -> bool {
        self.about.is_finite() && self.value.is_finite()
    }
}

impl<Val: StateDecode> StateDecode for PendingStart<Val> {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            routine: RoutineId::decode(reader)?,
            about: About::decode(reader)?,
            value: Val::decode(reader)?,
        })
    }
}

impl<State: StateEncode, Val: StateEncode> StateEncode for Cursor<State, Val> {
    fn encode(&self, digest: &mut Digest<'_>) {
        encode_opt(self.active.as_ref(), digest);
        encode_opt(self.exit.as_ref(), digest);
        encode_opt(self.last_failure.as_ref(), digest);
        self.last_think_tick.encode(digest);
        self.step_holding_choice.encode(digest);
        encode_opt(self.pending_start.as_ref(), digest);
    }

    fn is_finite(&self) -> bool {
        self.active.as_ref().is_none_or(StateEncode::is_finite)
            && self
                .pending_start
                .as_ref()
                .is_none_or(StateEncode::is_finite)
    }
}

impl<State: StateDecode, Val: StateDecode> StateDecode for Cursor<State, Val> {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            active: decode_opt(reader)?,
            exit: decode_opt(reader)?,
            last_failure: decode_opt(reader)?,
            last_think_tick: u64::decode(reader)?,
            step_holding_choice: bool::decode(reader)?,
            pending_start: decode_opt(reader)?,
        })
    }
}

impl<State: StateEncode, Val: StateEncode> StateEncode for Overlay<State, Val> {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.choice.encode(digest);
        self.cursor.encode(digest);
    }
    fn is_finite(&self) -> bool {
        self.choice.is_finite() && self.cursor.is_finite()
    }
}

impl<State: StateDecode, Val: StateDecode> StateDecode for Overlay<State, Val> {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            choice: Choice::decode(reader)?,
            cursor: Cursor::decode(reader)?,
        })
    }
}

impl<State: StateEncode, Val: StateEncode> StateEncode for CharacterOverlay<State, Val> {
    fn encode(&self, digest: &mut Digest<'_>) {
        encode_opt(self.overlay.as_ref(), digest);
    }
    fn is_finite(&self) -> bool {
        self.overlay.as_ref().is_none_or(StateEncode::is_finite)
    }
}

impl<State: StateDecode, Val: StateDecode> StateDecode for CharacterOverlay<State, Val> {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            overlay: decode_opt(reader)?,
        })
    }
}
