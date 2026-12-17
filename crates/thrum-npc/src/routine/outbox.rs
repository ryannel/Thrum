//! Act-pass outbox, requests, and routine-ended events collected in Phase 1 and settled in
//! entity order in Phase 2.

use thrum_core::profile::Number;
use thrum_sim3d::Vector3;

use crate::{
    About, BodyReleased, CarryCommand, ClaimRequests, Entity, HoldRequests, Noise, NpcError,
    SpotRef, ToldPercept,
};

use super::{
    crossing::{DefaultCrossingRequest, OpenGateRequest},
    tiered::SleepRequest,
    types::{Ending, RoutineId},
};

/// Noise request emitted by `StepKind::Noise` during an act pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoiseRequest {
    /// Character that made the noise.
    pub character: Entity,
    /// Game-defined noise kind.
    pub kind: u16,
    /// Hearing radius.
    pub radius: Number,
    /// Position where the noise was made.
    pub place: Vector3,
    /// Optional percept carried by this noise when `tell_target` was requested.
    pub telling: Option<ToldPercept>,
}

impl NoiseRequest {
    /// Convert this act-pass noise request into a [`Noise`] for the sense pass.
    ///
    /// # Errors
    /// [`NpcError::Senses`] when `radius`, `place`, or `telling` is invalid.
    pub fn to_noise(self) -> Result<Noise, NpcError> {
        let mut noise = Noise::new(self.place, self.radius, self.kind, Some(self.character))?;
        if let Some(told) = self.telling {
            noise = noise.with_told(told);
            noise.validate()?;
        }
        Ok(noise)
    }
}

/// Event emitted by the act pass when a routine ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoutineEnded {
    /// Character whose routine ended.
    pub character: Entity,
    /// The routine's option or standalone name ID.
    pub routine: RoutineId,
    /// How the routine ended.
    pub ending: Ending,
    /// For a failure, time-out, or interruption, the name of the step where it ended.
    pub step: Option<&'static str>,
    /// What the routine was about.
    pub about: About,
    /// The place what the routine was about had on the tick it ended.
    pub about_place: Option<Vector3>,
    /// The spot the routine held as it ended (before release).
    pub held_spot: Option<SpotRef>,
    /// The carried thing the routine held as it ended (before put-down).
    pub carried: Option<Entity>,
    /// The body the routine held as it ended (before let-go).
    pub held_body: Option<Entity>,
}

/// Per-worker / per-pass outbox collected in Phase 1 and settled in entity order in Phase 2.
#[derive(Clone, Debug)]
pub struct ActOutbox<Evt = ()> {
    /// Spot claims requested this pass, settled in entity order.
    pub claims: ClaimRequests,
    /// Spot releases requested this pass, applied before claims settle.
    pub releases: Vec<(Entity, SpotRef)>,
    /// Carried-thing and held-body claims requested this pass, settled in entity order.
    pub hold_requests: HoldRequests,
    /// Carried-thing and held-body releases `(holder, target, put_down_place)`.
    pub hold_releases: Vec<(Entity, Entity, Vector3)>,
    /// Carried-thing attach transitions `(carrier, thing)` on arrival.
    pub hold_attaches: Vec<(Entity, Entity)>,
    /// Host commands for attaching or putting down carried things.
    pub carry_commands: Vec<CarryCommand>,
    /// Events emitted when held bodies are released.
    pub body_released: Vec<BodyReleased>,
    /// Default crossing requests for links with no declared crossing routine.
    pub default_crossings: Vec<DefaultCrossingRequest>,
    /// One-shot open-gate requests for shut gates with no declared gate routine.
    pub open_gates: Vec<OpenGateRequest>,
    /// Noise requests emitted by `StepKind::Noise`.
    pub noises: Vec<NoiseRequest>,
    /// Sleep requests emitted by `StepKind::AsleepUntil`.
    pub sleep_requests: Vec<SleepRequest>,
    /// Game events sent by `SendEvent` or `Custom` steps and their ending functions.
    pub step_events: Vec<(Entity, Evt)>,
    /// One event for each routine that ended this pass.
    pub ended: Vec<RoutineEnded>,
}

impl<Evt> Default for ActOutbox<Evt> {
    fn default() -> Self {
        Self {
            claims: ClaimRequests::default(),
            releases: Vec::new(),
            hold_requests: HoldRequests::default(),
            hold_releases: Vec::new(),
            hold_attaches: Vec::new(),
            carry_commands: Vec::new(),
            body_released: Vec::new(),
            default_crossings: Vec::new(),
            open_gates: Vec::new(),
            noises: Vec::new(),
            sleep_requests: Vec::new(),
            step_events: Vec::new(),
            ended: Vec::new(),
        }
    }
}

impl<Evt> ActOutbox<Evt> {
    /// Merge another worker's outbox into this one.
    pub fn append(&mut self, other: &mut Self) {
        self.claims.append(&mut other.claims);
        self.releases.append(&mut other.releases);
        self.hold_requests.append(&mut other.hold_requests);
        self.hold_releases.append(&mut other.hold_releases);
        self.hold_attaches.append(&mut other.hold_attaches);
        self.carry_commands.append(&mut other.carry_commands);
        self.body_released.append(&mut other.body_released);
        self.default_crossings.append(&mut other.default_crossings);
        self.open_gates.append(&mut other.open_gates);
        self.noises.append(&mut other.noises);
        self.sleep_requests.append(&mut other.sleep_requests);
        self.step_events.append(&mut other.step_events);
        self.ended.append(&mut other.ended);
    }

    /// Clear all buffers for reuse on the next tick.
    pub fn clear(&mut self) {
        self.releases.clear();
        self.hold_requests.clear();
        self.hold_releases.clear();
        self.hold_attaches.clear();
        self.carry_commands.clear();
        self.body_released.clear();
        self.default_crossings.clear();
        self.open_gates.clear();
        self.noises.clear();
        self.sleep_requests.clear();
        self.step_events.clear();
        self.ended.clear();
    }
}
