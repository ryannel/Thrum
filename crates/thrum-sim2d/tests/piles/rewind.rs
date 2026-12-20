//! WP12.1 (8): each world of this file, stepped through a registered world, rewound eight
//! ticks and stepped again, has the digest of the straight run. Bodies, with whether they
//! sleep, are components; the pairs' contacts are the world's authority resources.
use super::{
    Action, Material, Plan, fast, i, n, pour, pyramid, shapes, stack, struck_and_removed,
    two_piles,
};
use std::{any::Any, num::NonZeroUsize};
use thrum_core::{
    Handle, StableId, WorldEpoch,
    profile::{Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader},
    sim::{
        Access, AccessKey, AccessMode, ComponentRegistry, ComponentSchemaId, Edit, EditWriter,
        EntityWriter, Executor, GameRuntime, HistoryGame, ReadPermit, RegisteredSystem,
        RegisteredWorldError, RuntimeHistory, Stage, StructuralPermit, SystemId, SystemSpec,
        TickGame, WorldRead, WritePermit,
    },
};
use thrum_sim2d::bodies::{Body, BodyEntry, BodyStep, ContactEvent, Contacts, Settings};

#[derive(Clone, Default, PartialEq, Debug)]
struct Resources {
    contacts: Contacts,
    asleep: u64,
}
impl StateEncode for Resources {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.contacts.encode(digest);
        self.asleep.encode(digest);
    }
}
impl StateDecode for Resources {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            contacts: Contacts::decode(reader)?,
            asleep: u64::decode(reader)?,
        })
    }
}

struct Game {
    plan: Plan,
    read: ReadPermit<Body>,
    write: WritePermit<Body>,
    structure: StructuralPermit,
    resources: Resources,
}

struct Candidate {
    step: BodyStep,
    entries: Vec<BodyEntry>,
    handles: Vec<Handle>,
    batch: Vec<(Handle, Body)>,
    births: Vec<Body>,
    events: Vec<ContactEvent>,
    resources: Resources,
}

fn batch(candidate: &Candidate) -> &dyn Any {
    &candidate.batch
}
fn birth(
    candidate: &Candidate,
    index: usize,
    writer: &mut EntityWriter<'_>,
) -> Result<(), RegisteredWorldError> {
    writer.add(candidate.births[index])?;
    Ok(())
}

impl Game {
    fn simulate(
        &self,
        world: &WorldRead<'_>,
        _executor: Executor,
        tick: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        let column = world.column(&self.read)?;
        for slot in 0..u32::try_from(world.capacity()).expect("capacity fits") {
            if let Some(live) = world.live_at_slot(slot)
                && let Some(body) = column.at_slot(slot)
            {
                candidate.entries.push(BodyEntry {
                    id: live.stable_id(),
                    body: *body,
                });
                candidate.handles.push(live.handle());
            }
        }
        for action in self.plan.at(tick) {
            match action {
                Action::Impulse(id, impulse) => {
                    if let Some(entry) = candidate
                        .entries
                        .iter_mut()
                        .find(|entry| entry.id == StableId(id))
                    {
                        entry.body.apply_impulse(impulse);
                    }
                }
                Action::Remove(id) => {
                    if let Some(at) = candidate
                        .entries
                        .iter()
                        .position(|entry| entry.id == StableId(id))
                    {
                        candidate.entries.remove(at);
                        let handle = candidate.handles.remove(at);
                        edits.push(Edit::despawn(&self.structure, handle));
                    }
                }
                Action::Add(id, body) => {
                    candidate.births.push(body);
                    edits.push(Edit::spawn(
                        &self.structure,
                        StableId(id),
                        candidate.births.len() - 1,
                        birth,
                    ));
                }
            }
        }
        let settings = Settings::new(N::ONE / N::from_i32(60));
        candidate
            .step
            .step(
                &settings,
                &mut candidate.entries,
                &mut candidate.resources.contacts,
                &mut candidate.events,
            )
            .map_err(|_| RegisteredWorldError::InvalidHandle)?;
        candidate.resources.asleep +=
            u64::try_from(candidate.step.stats().slept).expect("count fits");
        for (handle, entry) in candidate.handles.iter().zip(&candidate.entries) {
            candidate.batch.push((*handle, entry.body));
        }
        edits.push(Edit::replace_batch(&self.write, batch));
        Ok(())
    }
}

impl TickGame for Game {
    type Error = RegisteredWorldError;
    type Candidate = Candidate;
    type ParallelOutput = ();
    fn reset_candidate(&self, candidate: &mut Candidate) {
        candidate.entries.clear();
        candidate.handles.clear();
        candidate.batch.clear();
        candidate.births.clear();
        candidate.events.clear();
        candidate.resources.clone_from(&self.resources);
    }
    fn reset_parallel_output(&self, _output: &mut ()) {}
    fn profile_resources<'a>(&self, candidate: &'a Candidate) -> Option<&'a dyn StateDecode> {
        Some(&candidate.resources)
    }
    fn merge_parallel(
        &self,
        _system: SystemId,
        _output: &mut (),
        _candidate: &mut Candidate,
        _tick: u64,
        _edits: &mut EditWriter<'_, Candidate>,
    ) {
    }
    fn apply(&mut self, _world: &WorldRead<'_>, _tick: u64, candidate: &Candidate) {
        self.resources.clone_from(&candidate.resources);
    }
}

impl HistoryGame for Game {
    type HistoryState = Resources;
    type HistoryRecord = ();
    type TickRequest = ();
    fn history_revision(&self) -> u64 {
        0
    }
    fn history_state(&self) -> &Resources {
        &self.resources
    }
    fn restore_history_state(&mut self, state: &Resources) {
        self.resources.clone_from(state);
    }
    fn new_history_record(&self) {}
    fn record_history_tick(&self, _request: &(), _record: &mut ()) {}
    fn prepare_history_tick(
        &mut self,
        _runtime: &GameRuntime<Self>,
        _tick: u64,
        _record: &(),
    ) -> Result<(), RegisteredWorldError> {
        Ok(())
    }
}

struct World {
    runtime: GameRuntime<Game>,
    game: Game,
    candidate: Candidate,
    history: RuntimeHistory<Resources, ()>,
}

impl World {
    fn new(plan: &Plan) -> Self {
        let capacity = plan.bodies.len()
            + plan
                .actions
                .iter()
                .filter(|(_, action)| matches!(action, Action::Add(..)))
                .count()
            + 8;
        let mut registry = ComponentRegistry::default();
        let body = registry
            .register_profile::<Body>(ComponentSchemaId(1))
            .expect("body schema");
        let system = SystemId(1);
        let mut runtime = GameRuntime::new_published(
            WorldEpoch(1),
            capacity,
            registry,
            vec![RegisteredSystem::new(
                SystemSpec {
                    id: system,
                    stage: Stage::Simulate,
                    accesses: vec![
                        Access {
                            key: AccessKey::Component(body),
                            mode: AccessMode::Write,
                        },
                        Access {
                            key: AccessKey::External(1),
                            mode: AccessMode::Write,
                        },
                    ],
                    after: vec![],
                },
                Game::simulate,
            )],
        )
        .expect("piles runtime");
        let mut game = Game {
            plan: plan.clone(),
            read: runtime.read_permit(system).expect("body read"),
            write: runtime.write_permit(system).expect("body write"),
            structure: runtime.structural_permit(system, 1).expect("structure"),
            resources: Resources::default(),
        };
        let mut candidate = Candidate {
            step: BodyStep::new(),
            entries: Vec::with_capacity(capacity),
            handles: Vec::with_capacity(capacity),
            batch: Vec::with_capacity(capacity),
            births: Vec::new(),
            events: Vec::new(),
            resources: Resources::default(),
        };
        for planned in &plan.bodies {
            runtime
                .seed(planned.id, |writer| {
                    writer.add(planned.body)?;
                    Ok(())
                })
                .expect("seed body");
        }
        runtime.publish_initial(&mut game, &mut candidate);
        let history = RuntimeHistory::new(&runtime, &game, NonZeroUsize::new(8).expect("window"));
        Self {
            runtime,
            game,
            candidate,
            history,
        }
    }

    fn tick(&mut self) {
        self.history
            .step(&mut self.runtime, &mut self.game, &mut self.candidate, &())
            .expect("tick");
    }

    fn digest(&self) -> u64 {
        self.runtime
            .world_digest(&self.game.resources, |_, _| {})
            .expect("portable schema")
    }
}

/// Step `plan` straight, then again with an eight-tick rewind and replay every `every`
/// ticks, and require the same digest at every tick. Returns the bodies that slept.
fn rewound_as_straight(plan: &Plan, every: u64) -> u64 {
    let mut straight = World::new(plan);
    let mut timeline = Vec::new();
    for _ in 0..plan.ticks {
        straight.tick();
        timeline.push(straight.digest());
    }
    let mut rewound = World::new(plan);
    let mut changed = 0;
    for tick in 1..=plan.ticks {
        rewound.tick();
        let index = usize::try_from(tick).expect("tick") - 1;
        assert_eq!(rewound.digest(), timeline[index], "tick {tick}");
        if tick % every == 0 {
            rewound
                .history
                .rewind(&mut rewound.runtime, &mut rewound.game, 8)
                .expect("rewind");
            let mut replayed = 0;
            while rewound
                .history
                .replay_next(
                    &mut rewound.runtime,
                    &mut rewound.game,
                    &mut rewound.candidate,
                )
                .expect("replay")
            {
                replayed += 1;
                let at = index + replayed - 8;
                assert_eq!(rewound.digest(), timeline[at], "replay of tick {}", at + 1);
            }
            assert_eq!(replayed, 8);
            changed += 1;
        }
    }
    assert!(changed > 0);
    straight.game.resources.asleep
}

#[test]
fn a_rewound_stack_and_pyramid_step_as_the_straight_run() {
    for plan in [stack(), pyramid()] {
        assert!(rewound_as_straight(&plan, 37) > 0, "the boxes slept");
    }
}

#[test]
fn a_rewound_pile_steps_as_the_straight_run() {
    let mut plan = pour(120, 4);
    plan.ticks = plan.ticks.min(900);
    assert!(rewound_as_straight(&plan, 41) > 0, "the pile slept");
}

#[test]
#[ignore = "long: 2,000 circles stepped twice for about forty seconds of simulated time"]
fn a_rewound_pile_of_two_thousand_steps_as_the_straight_run() {
    let plan = pour(2_000, 10);
    assert!(rewound_as_straight(&plan, 113) > 0, "the pile slept");
}

#[test]
fn rewound_piles_woken_by_a_ball_a_strike_and_a_removal_step_as_the_straight_run() {
    for plan in [two_piles(), struck_and_removed()] {
        assert!(rewound_as_straight(&plan, 29) > 0, "the piles slept");
    }
}

#[test]
fn rewound_shapes_and_fast_bodies_step_as_the_straight_run() {
    let resting = Material {
        bounce: n(0.5),
        friction: n(0.4),
        sideways: n(0.5),
    };
    rewound_as_straight(&shapes(i(1), resting), 23);
    rewound_as_straight(&fast(n(0.37)), 11);
}
