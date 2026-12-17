//! An executor from the registered runtime, and a body that checks its limits every tick.

use thrum_core::{
    WorldEpoch,
    profile::Number as N,
    sim::{
        ComponentRegistry, EditWriter, ExecutionMode, Executor, GameRuntime, RegisteredSystem,
        RegisteredWorldError, Stage, SystemId, SystemSpec, TickGame, WorldRead,
    },
};
use thrum_npc::{Limits, Mover};
use thrum_sim3d::Vector3 as V;

/// A rule that hands out the executor it was given, after checking it is the one asked for.
struct Probe {
    many: bool,
}

impl Probe {
    fn simulate(
        &self,
        _: &WorldRead<'_>,
        executor: Executor,
        _: u64,
        candidate: &mut Option<Executor>,
        _: &mut EditWriter<'_, Option<Executor>>,
    ) -> Result<(), RegisteredWorldError> {
        if (executor.mode() == ExecutionMode::RayonForced) != self.many {
            return Err(RegisteredWorldError::InvalidHandle);
        }
        *candidate = Some(executor);
        Ok(())
    }
}

impl TickGame for Probe {
    type Error = RegisteredWorldError;
    type Candidate = Option<Executor>;
    type ParallelOutput = ();
    fn reset_candidate(&self, _: &mut Option<Executor>) {}
    fn reset_parallel_output(&self, (): &mut ()) {}
    fn merge_parallel(
        &self,
        _: SystemId,
        (): &mut (),
        _: &mut Option<Executor>,
        _: u64,
        _: &mut EditWriter<'_, Option<Executor>>,
    ) {
    }
    fn apply(&mut self, _: &WorldRead<'_>, _: u64, _: &Option<Executor>) {}
}

/// The executor the registered runtime hands a rule: one worker, or every worker forced.
pub(crate) fn executor(many: bool) -> Executor {
    let mut runtime = GameRuntime::new_published(
        WorldEpoch(1),
        1,
        ComponentRegistry::default(),
        vec![RegisteredSystem::new(
            SystemSpec {
                id: SystemId(1),
                stage: Stage::Simulate,
                after: vec![],
                accesses: vec![],
            },
            Probe::simulate,
        )],
    )
    .expect("probe runtime");
    if many {
        runtime.set_execution_mode(ExecutionMode::RayonForced);
    }
    let mut probe = Probe { many };
    let mut candidate = None;
    runtime.publish_initial(&mut probe, &mut candidate);
    runtime
        .step(&mut probe, &mut candidate)
        .expect("probe tick");
    let executor = candidate.expect("the rule ran");
    assert_eq!(
        executor.mode(),
        if many {
            ExecutionMode::RayonForced
        } else {
            ExecutionMode::Serial
        }
    );
    executor
}

pub(crate) fn n(value: i32) -> N {
    N::from_i32(value)
}

pub(crate) fn v(x: i32, y: i32, z: i32) -> V {
    V::new(n(x), n(y), n(z))
}

pub(crate) fn dt() -> N {
    N::ONE / n(10)
}

pub(crate) fn tt(tick: u64, day_clock: Option<&thrum_npc::DayClock>) -> thrum_npc::TierTick<'_> {
    thrum_npc::TierTick {
        tick,
        dt: dt(),
        day_clock,
    }
}

pub(crate) fn no_entity(_: thrum_npc::Entity) -> Option<V> {
    None
}

pub(crate) fn encode_bytes<T: thrum_core::profile::StateEncode>(value: &T) -> Vec<u8> {
    let mut bytes = thrum_core::profile::StateBytes::new(1 << 16);
    bytes.record(|digest| value.encode(digest));
    bytes.into_bytes().expect("within limit")
}

pub(crate) fn act_input<'a, Ctx>(
    character: thrum_npc::Entity,
    position: V,
    tick: u64,
    route_status: thrum_npc::RouteStatus,
    spots: &'a thrum_npc::Spots,
    world: &'a Ctx,
    entity_place: &'a dyn Fn(thrum_npc::Entity) -> Option<V>,
) -> thrum_npc::ActInput<'a, Ctx> {
    thrum_npc::ActInput {
        character,
        position,
        tick,
        dt: dt(),
        seed: 99,
        route_status,
        spots,
        world,
        entity_place,
    }
}

/// A body moved by its limited velocity, which fails the test the tick a limit is broken.
pub(crate) struct Body {
    pub mover: Mover,
    pub limits: Limits,
}

impl Body {
    pub(crate) fn new(position: V, velocity: V) -> Self {
        Self {
            mover: Mover { position, velocity },
            limits: Limits::new(n(4), n(8), N::ONE / n(2), dt()).expect("fixture limits"),
        }
    }

    /// Move one tick by the limited form of `wanted`, and return the velocity used.
    pub(crate) fn step(&mut self, wanted: V) -> V {
        let previous = self.mover.velocity;
        let velocity = self.limits.apply(previous, wanted);
        assert!(
            velocity.length() <= self.limits.speed(),
            "speed {:?} above {:?}",
            velocity.length(),
            self.limits.speed()
        );
        assert!(
            (velocity - previous).length() <= self.limits.change(),
            "change {:?} above {:?}",
            (velocity - previous).length(),
            self.limits.change()
        );
        if let Some(cosine) = self.limits.turn_cosine() {
            let from = previous.length();
            let to = velocity.length();
            if from > N::ZERO && to > N::ZERO {
                let along = (previous / from).dot(velocity / to);
                // One part in a hundred thousand allows the rounding of the cosine itself.
                assert!(
                    along >= cosine - N::ONE / n(100_000),
                    "turned to cosine {along:?} below {cosine:?}: {previous:?} -> {velocity:?}"
                );
            }
        }
        self.mover.velocity = velocity;
        self.mover.position = self.mover.position + velocity * dt();
        velocity
    }
}
