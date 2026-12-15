//! Routines: multi-step behaviours over time with guaranteed clean-up, four nesting forms,
//! digested cursor state, and human-readable records.

mod cursor;
mod exec;
mod record;
mod side;
mod types;
mod wants;

pub use cursor::{
    ActiveRoutine, AfterExit, Cursor, ExitState, FrameState, PendingStart, ResolvedArgs, SideStack,
};
pub use exec::{
    ActInput, ActOutbox, ActState, RoutineEnded, act_character, despawn_character,
    finish_character_claim, settle_act_pass, start_routine, think_with_routine,
};
pub use record::{
    ActiveStepRecord, Doing, EndedRecord, ExitRecord, MAX_RECENT, RoutineNames, RunningRecord,
    why_and_doing_lines,
};
pub use types::{
    Arg, ClaimTarget, CustomEndFn, CustomRunFn, CustomStepCtx, Empty, EndStepCtx, Ending,
    ExitActivity, FailReason, GoTarget, MAX_ROUTINE_DEPTH, OwnerRefuseFn, Repeat, Routine,
    RoutineError, RoutineFailure, RoutineId, RoutineSet, StartRefused, Step, StepKind, StepOutcome,
    StepView,
};
pub use wants::{
    ActivityId, CharacterWants, GestureId, LookTarget, QueryFilter, ReachTarget, RouteStatus,
    RouteWant, StanceId, SupportId, WantSet,
};
