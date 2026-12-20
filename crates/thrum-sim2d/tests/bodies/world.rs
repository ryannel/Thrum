//! WP11.1 (8): bodies are components of a registered world and their pairs' contacts are
//! its authority resources, so the world digest, the undo journal and a baseline all
//! cover them: a rewound world and a world started from a baseline step as a straight one.
use std::{any::Any, num::NonZeroUsize};
use thrum_core::{
    Handle, StableId, WorldEpoch,
    profile::{
        Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader, Vector,
    },
    sim::{
        Access, AccessKey, AccessMode, ComponentRegistry, ComponentSchemaId, Edit, EditWriter,
        Executor, GameRuntime, HistoryGame, ReadPermit, RegisteredSystem, RegisteredWorldError,
        RuleSetIdentity, RuntimeHistory, Stage, SystemId, SystemSpec, TickGame, WorldRead,
        WritePermit,
    },
};
use thrum_sim2d::bodies::{Body, BodyEntry, BodyShape, BodyStep, ContactEvent, Contacts, Settings};

#[derive(Clone, Default, PartialEq, Debug)]
struct Resources {
    contacts: Contacts,
}
impl StateEncode for Resources {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.contacts.encode(digest);
    }
}
impl StateDecode for Resources {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            contacts: Contacts::decode(reader)?,
        })
    }
}

struct Pile {
    read: ReadPermit<Body>,
    write: WritePermit<Body>,
    resources: Resources,
}

struct Candidate {
    step: BodyStep,
    entries: Vec<BodyEntry>,
    handles: Vec<Handle>,
    batch: Vec<(Handle, Body)>,
    events: Vec<ContactEvent>,
    resources: Resources,
}

fn batch(candidate: &Candidate) -> &dyn Any {
    &candidate.batch
}

impl Pile {
    fn simulate(
        &self,
        world: &WorldRead<'_>,
        _executor: Executor,
        _tick: u64,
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
                    acceleration: thrum_core::profile::Vector::default(),
                });
                candidate.handles.push(live.handle());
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
        for (handle, entry) in candidate.handles.iter().zip(&candidate.entries) {
            candidate.batch.push((*handle, entry.body));
        }
        edits.push(Edit::replace_batch(&self.write, batch));
        Ok(())
    }
}

impl TickGame for Pile {
    type Error = RegisteredWorldError;
    type Candidate = Candidate;
    type ParallelOutput = ();
    fn reset_candidate(&self, candidate: &mut Candidate) {
        candidate.entries.clear();
        candidate.handles.clear();
        candidate.batch.clear();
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

impl HistoryGame for Pile {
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

const IDENTITY: RuleSetIdentity = RuleSetIdentity([7; 32]);

struct World {
    runtime: GameRuntime<Pile>,
    game: Pile,
    candidate: Candidate,
    history: RuntimeHistory<Resources, ()>,
}

fn parts() -> (GameRuntime<Pile>, Pile, Candidate) {
    let mut registry = ComponentRegistry::default();
    let body = registry
        .register_profile::<Body>(ComponentSchemaId(1))
        .expect("body schema");
    let system = SystemId(1);
    let runtime = GameRuntime::new_published(
        WorldEpoch(1),
        256,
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
            Pile::simulate,
        )],
    )
    .expect("pile runtime");
    let game = Pile {
        read: runtime.read_permit(system).expect("body read"),
        write: runtime.write_permit(system).expect("body write"),
        resources: Resources::default(),
    };
    let candidate = Candidate {
        step: BodyStep::new(),
        entries: Vec::with_capacity(256),
        handles: Vec::with_capacity(256),
        batch: Vec::with_capacity(256),
        events: Vec::new(),
        resources: Resources::default(),
    };
    (runtime, game, candidate)
}

fn wall(x: i32, y: i32, half_x: i32, half_y: i32) -> Body {
    Body::fixed(BodyShape::Box {
        half: Vector {
            x: N::from_i32(half_x),
            y: N::from_i32(half_y),
        },
    })
    .at(Vector {
        x: N::from_i32(x),
        y: N::from_i32(y),
    })
}

impl World {
    /// 200 circles of three sizes dropped in rows into a walled box, so they land,
    /// bounce, roll and pile up across the run.
    fn new() -> Self {
        let (mut runtime, mut game, mut candidate) = parts();
        let walls = [
            wall(0, -1, 12, 1),
            wall(-12, 10, 1, 12),
            wall(12, 10, 1, 12),
        ];
        for (index, body) in walls.into_iter().enumerate() {
            runtime
                .seed(StableId(u128::try_from(index).expect("id") + 1), |writer| {
                    writer.add(body)?;
                    Ok(())
                })
                .expect("seed wall");
        }
        for index in 0..200_i32 {
            let radius = N::from_i32(3 + index % 3) / N::from_i32(10);
            let x = N::from_i32(index % 20 - 10) + N::from_i32(index / 20 % 2) / N::from_i32(2);
            let y = N::from_i32(2 + index / 20) + N::from_i32(index % 7) / N::from_i32(10);
            let body = Body::dynamic(BodyShape::Circle { radius }, N::ONE)
                .at(Vector { x, y })
                .moving(Vector {
                    x: N::from_i32(index % 5 - 2),
                    y: N::ZERO,
                })
                .bounce(N::from_i32(index % 4) / N::from_i32(5));
            runtime
                .seed(
                    StableId(u128::try_from(index).expect("id") + 100),
                    |writer| {
                        writer.add(body)?;
                        Ok(())
                    },
                )
                .expect("seed circle");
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

    fn from_baseline(image: &[u8]) -> Self {
        let (mut runtime, mut game, mut candidate) = parts();
        runtime
            .restore_world_image(IDENTITY, &mut game.resources, image, 1 << 24)
            .expect("baseline restores");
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

    fn rewind_and_replay(&mut self, ticks: usize) -> Vec<u64> {
        self.history
            .rewind(&mut self.runtime, &mut self.game, ticks)
            .expect("rewind");
        let mut replayed = Vec::new();
        while self
            .history
            .replay_next(&mut self.runtime, &mut self.game, &mut self.candidate)
            .expect("replay")
        {
            replayed.push(self.digest());
        }
        replayed
    }

    fn digest(&self) -> u64 {
        self.runtime
            .world_digest(&self.game.resources, |_, _| {})
            .expect("portable schema")
    }

    fn baseline(&self) -> Vec<u8> {
        let mut image = Vec::new();
        self.runtime
            .write_world_image(IDENTITY, &self.game.resources, &mut image)
            .expect("image");
        image
    }
}

#[test]
fn a_rewound_world_and_one_from_a_baseline_step_as_the_straight_run() {
    let mut straight = World::new();
    let mut timeline = Vec::with_capacity(600);
    let mut image = Vec::new();
    let mut held = 0;
    for tick in 1..=600 {
        straight.tick();
        timeline.push(straight.digest());
        held = held.max(straight.game.resources.contacts.touching());
        if tick == 300 {
            image = straight.baseline();
        }
    }
    assert!(held > 100, "the pile never formed: {held} touching pairs");

    let mut rewound = World::new();
    let mut rewinds = 0;
    for tick in 1..=600_usize {
        rewound.tick();
        assert_eq!(rewound.digest(), timeline[tick - 1], "tick {tick}");
        if tick % 40 == 0 {
            let replayed = rewound.rewind_and_replay(8);
            assert_eq!(
                replayed,
                timeline[tick - 8..tick],
                "replay before tick {tick}"
            );
            rewinds += 1;
        }
    }
    assert_eq!(rewinds, 15);

    let mut joined = World::from_baseline(&image);
    assert_eq!(joined.digest(), timeline[299], "baseline at tick 300");
    for tick in 301..=600 {
        joined.tick();
        assert_eq!(
            joined.digest(),
            timeline[tick - 1],
            "tick {tick} from the baseline"
        );
    }

    // The contacts matter: a world started from the same baseline without its pairs'
    // impulses goes its own way.
    let mut forgetful = World::from_baseline(&image);
    forgetful.game.resources.contacts = Contacts::new();
    let mut parted = false;
    for tick in 301..=320 {
        forgetful.tick();
        parted |= forgetful.digest() != timeline[tick - 1];
    }
    assert!(parted, "the contacts made no difference");
}
