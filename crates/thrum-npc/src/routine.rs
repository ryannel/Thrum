//! Routines: multi-step behaviours over time with guaranteed clean-up, four nesting forms,
//! digested cursor state, and human-readable records.

mod crossing;
mod cursor;
mod exec;
mod outbox;
mod overlay;
mod record;
mod side;
mod steps;
mod tiered;
mod types;
mod wants;

pub use crossing::{DefaultCrossingRequest, OpenGateRequest};
pub use cursor::{
    ActiveCrossing, ActiveRoutine, AfterExit, CharacterOverlay, CrossingKind, Cursor, ExitState,
    FrameExtra, FrameState, Overlay, PendingStart, ResolvedArgs, SideStack,
};
pub use exec::{
    ActInput, ActOutbox, ActState, NoiseRequest, RoutineEnded, act_character, despawn_character,
    despawn_character_with_holds, finish_character_claim, finish_character_hold,
    interrupt_held_body, settle_act_pass, settle_act_pass_with_holds, start_routine,
    think_with_routine, think_with_routine_and_holds, think_with_routine_and_memory,
};
pub use overlay::{act_overlay, think_overlay};
pub use record::{
    ActiveStepRecord, Doing, EndedRecord, ExitRecord, MAX_RECENT, RoutineNames, RunningRecord,
    default_entity_label, why_and_doing_lines, why_and_doing_with_overlay_lines,
};
pub use tiered::{SleepRequest, act_character_tiered, think_with_routine_tiered};
pub use types::{
    Arg, ClaimTarget, CustomEndFn, CustomRunFn, CustomStepCtx, Empty, EndStepCtx, Ending,
    EntityTarget, ExitActivity, FailReason, GoTarget, MAX_ROUTINE_DEPTH, OwnerRefuseFn, Repeat,
    Routine, RoutineError, RoutineFailure, RoutineId, RoutineSet, SleepUntil, StartRefused, Step,
    StepKind, StepOutcome, StepView,
};
pub use wants::{
    ActivityId, CharacterWants, GestureId, LookTarget, NavGate, NavGateId, NavGateKind, NavLink,
    NavLinkKind, OverlayWants, QueryFilter, ReachTarget, RouteStatus, RouteWant, StanceId,
    SupportId, WantSet,
};
