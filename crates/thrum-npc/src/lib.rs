//! Neighbour pass, steering, local avoidance, smart object and scored choice kernels for non-player characters, in the portable rules profile.
//!
//! Every kernel reads state committed before it runs and writes only the output of the member it is
//! working on, so members may be processed in any order on any number of workers. No kernel moves a
//! body: steering ends at an [`Intent`], a wanted velocity and facing, that the game's movement
//! rule gives to SIM-3D's kinematic move or integrates itself.

mod avoidance;
mod choice;
mod edges;
mod error;
mod neighbours;
mod pass_order;
mod plane;
mod routine;
mod smart;
mod steering;

pub use avoidance::{
    AvoidCounts, AvoidRequest, AvoidScratch, AvoidSettings, AvoidancePass, Avoided, Avoider, avoid,
};
pub use choice::{
    About, Cadence, Candidate, Choice, Commitment, Consideration, Curve, Mind, Names, OptionId,
    Reason, Scored, Scoring, Shape, ThinkCounter, ThinkView, Wake, Why, compensate, think,
};
pub use edges::{Edge, EdgeKind, EdgeList, EdgeSource, edge_distance};
pub use error::NpcError;
pub use neighbours::{GatherCounts, Group, Neighbour, NeighbourPass};
pub use pass_order::{
    Pass, PassEntry, PassNeed, PassOrderError, PassSpec, STANDARD_ORDER, check_pass_order,
};
pub use routine::{
    ActInput, ActOutbox, ActState, ActiveRoutine, ActiveStepRecord, ActivityId, AfterExit, Arg,
    CharacterWants, ClaimTarget, Cursor, CustomEndFn, CustomRunFn, CustomStepCtx, Doing, Empty,
    EndStepCtx, EndedRecord, Ending, ExitActivity, ExitRecord, ExitState, FailReason, FrameState,
    GestureId, GoTarget, LookTarget, MAX_RECENT, MAX_ROUTINE_DEPTH, OwnerRefuseFn, PendingStart,
    QueryFilter, ReachTarget, Repeat, ResolvedArgs, RouteStatus, RouteWant, Routine, RoutineEnded,
    RoutineError, RoutineFailure, RoutineId, RoutineNames, RoutineSet, RunningRecord, SideStack,
    StanceId, StartRefused, Step, StepKind, StepOutcome, StepView, SupportId, WantSet,
    act_character, despawn_character, finish_character_claim, settle_act_pass, start_routine,
    think_with_routine, why_and_doing_lines,
};
pub use smart::{
    ClaimEnd, ClaimEnded, ClaimRequests, Entity, Find, Found, MAX_SPOTS, Owner, Pose, Spot,
    SpotRef, SpotTag, Spots,
};
pub use steering::{
    Band, Intent, Limits, Mover, PACES, Pace, Region, SteeringWant, Want, Weighted, altitude_band,
    arrive, combine, evade, flee, follow_leader, keep_apart, keep_together, match_heading, pursue,
    seek, stay_inside, wander,
};

use thrum_core::profile::{Number, StateEncode};
use thrum_sim3d::Vector3;

fn n(value: i32) -> Number {
    Number::from_i32(value)
}

/// Unit vector, or none for the zero vector or one too short to give a direction.
fn unit(vector: Vector3) -> Option<Vector3> {
    let scale = vector.x.abs().max(vector.y.abs()).max(vector.z.abs());
    if scale == Number::ZERO || !scale.is_finite() {
        return None;
    }
    let scaled = vector / scale;
    Some(scaled / scaled.dot(scaled).sqrt())
}

/// Scale a vector down to a length, leaving a shorter one as it is.
fn clamp_length(vector: Vector3, limit: Number) -> Vector3 {
    let length = vector.length();
    if length <= limit {
        return vector;
    }
    match unit(vector) {
        // Shrink by one part in a million so rounding never lands above the limit.
        Some(direction) => direction * (limit * shrink()),
        None => Vector3::ZERO,
    }
}

fn shrink() -> Number {
    Number::ONE - Number::ONE / n(1 << 20)
}
