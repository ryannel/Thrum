use std::{any::Any, num::NonZeroUsize};
use thrum_core::{
    ActorId, Handle, Origin, PeerId, StableId, WorldEpoch,
    profile::{
        Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader, Vector,
        random,
    },
    sim::{
        Access, AccessKey, AccessMode, ComponentRegistry, ComponentSchemaId, Edit, EditWriter,
        EntityWriter, Executor, GameRuntime, HistoryGame, InputFrame, ReadPermit, RegisteredSystem,
        RegisteredWorldError, RuntimeHistory, Stage, StructuralPermit, SystemId, SystemSpec,
        TickGame, WorldRead, WritePermit,
    },
};
use thrum_sim2d::bodies::{
    Body, BodyEntry, BodyKind, BodyShape, BodyStep, ContactEvent, ContactEventKind, Contacts,
    Rotation, Settings,
};

/// The kinematic paddle's stable identity.
pub const PUSHER: StableId = StableId(10);
const FIRST_POURED: u64 = 100;
const SEED: u64 = 11;

/// Authority resources restored with world history: the pairs' contacts, held
/// controls, and counts of what happened.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Resources {
    /// Every pair's contact points and impulses.
    pub contacts: Contacts,
    /// The paddle's held control.
    pub control: N,
    /// Last accepted input sequence.
    pub sequence: u64,
    /// Bodies poured so far.
    pub poured: u32,
    /// Pairs that began to touch.
    pub begins: u64,
    /// Ticks a pair pressed above the report threshold.
    pub presses: u64,
    /// Pairs that stopped touching.
    pub ends: u64,
    /// Pairs the paddle began to touch.
    pub pushes: u64,
    /// Bodies struck by a rule's impulse.
    pub strikes: u64,
    /// Largest impulse a pair exchanged in one tick, in millionths.
    pub hardest: u64,
}

impl StateEncode for Resources {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.contacts.encode(digest);
        self.control.encode(digest);
        self.sequence.encode(digest);
        self.poured.encode(digest);
        self.begins.encode(digest);
        self.presses.encode(digest);
        self.ends.encode(digest);
        self.pushes.encode(digest);
        self.strikes.encode(digest);
        self.hardest.encode(digest);
    }
}

impl StateDecode for Resources {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            contacts: Contacts::decode(reader)?,
            control: N::decode(reader)?,
            sequence: u64::decode(reader)?,
            poured: u32::decode(reader)?,
            begins: u64::decode(reader)?,
            presses: u64::decode(reader)?,
            ends: u64::decode(reader)?,
            pushes: u64::decode(reader)?,
            strikes: u64::decode(reader)?,
            hardest: u64::decode(reader)?,
        })
    }
}

/// Reference rule set and registered capabilities.
pub struct Bodies {
    count: u32,
    settings: Settings,
    read: ReadPermit<Body>,
    write: WritePermit<Body>,
    structure: StructuralPermit,
    /// Committed resources.
    pub resources: Resources,
    frame: InputFrame<()>,
}

/// Reusable derived state and candidate edits.
pub struct Candidate {
    step: BodyStep,
    handles: Vec<Handle>,
    entries: Vec<BodyEntry>,
    batch: Vec<(Handle, Body)>,
    births: Vec<Body>,
    /// This tick's contact events, in the pairs' fixed order.
    pub events: Vec<ContactEvent>,
    resources: Resources,
}

fn n(value: f32) -> N {
    N::literal(value)
}
fn vector(x: N, y: N) -> Vector {
    Vector { x, y }
}
fn between(draw: N, low: f32, high: f32) -> N {
    n(low) + draw * (n(high) - n(low))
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

/// The body poured as the `index`th, keyed by the tick and its identity.
fn poured(tick: u64, index: u32) -> Body {
    let id = u128::from(FIRST_POURED + u64::from(index));
    let draw = |stream| random(SEED, tick, id, stream);
    let shape = if index.is_multiple_of(2) {
        BodyShape::Circle {
            radius: between(draw(0), 0.25, 0.5),
        }
    } else {
        BodyShape::Box {
            half: vector(between(draw(0), 0.2, 0.5), between(draw(1), 0.2, 0.5)),
        }
    };
    let turn = Rotation::from_direction(vector(
        draw(2) * N::from_i32(2) - N::ONE,
        draw(3) * N::from_i32(2) - N::ONE,
    ))
    .unwrap_or(Rotation::IDENTITY);
    Body::dynamic(shape, between(draw(4), 0.5, 2.0))
        .at(vector(between(draw(5), -9.0, 9.0), n(26.0)))
        .turned(turn)
        .moving(vector(between(draw(6), -2.0, 2.0), N::ZERO))
        .bounce(between(draw(7), 0.0, 0.6))
        .with_friction(between(draw(8), 0.3, 0.8))
}

impl Bodies {
    fn simulate(
        &self,
        world: &WorldRead<'_>,
        _executor: Executor,
        tick: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        let frame = &self.frame;
        if frame.tick != tick || frame.origin.sequence <= self.resources.sequence {
            return Err(RegisteredWorldError::InvalidHandle);
        }
        candidate.resources.control = N::from_axis(frame.axes[0]);
        candidate.resources.sequence = frame.origin.sequence;
        let column = world.column(&self.read)?;
        for slot in 0..u32::try_from(world.capacity()).expect("capacity fits") {
            if let Some(live) = world.live_at_slot(slot)
                && let Some(body) = column.at_slot(slot)
            {
                candidate.handles.push(live.handle());
                candidate.entries.push(BodyEntry {
                    id: live.stable_id(),
                    body: *body,
                });
            }
        }
        // Rules apply before the step, so they act in this tick.
        let control = candidate.resources.control;
        let mut dynamic = 0_u32;
        for entry in &mut candidate.entries {
            if entry.id == PUSHER {
                let mut speed = control * N::from_i32(3);
                let x = entry.body.position.x;
                if (x <= n(-8.5) && speed < N::ZERO) || (x >= n(8.5) && speed > N::ZERO) {
                    speed = N::ZERO;
                }
                entry.body.linear = vector(speed, N::ZERO);
            }
            dynamic += u32::from(entry.body.kind() == BodyKind::Dynamic);
        }
        if tick % 150 == 75 && dynamic > 0 {
            let draw = |stream| random(SEED, tick, 0, stream);
            let pick = (draw(10) * N::from_i32(i32::try_from(dynamic).expect("count fits")))
                .floor()
                .to_i32();
            let target = candidate
                .entries
                .iter_mut()
                .filter(|entry| entry.body.kind() == BodyKind::Dynamic)
                .nth(usize::try_from(pick).expect("nonnegative pick"))
                .expect("picked body");
            let body = &mut target.body;
            let strength = body.mass() * N::from_i32(12);
            let direction = vector(between(draw(11), -1.0, 1.0), between(draw(12), 0.2, 1.0));
            let impulse = vector(direction.x * strength, direction.y * strength);
            let lever = body.shape().bound() / N::from_i32(2);
            let point = vector(body.position.x + lever, body.position.y + lever);
            body.apply_impulse_at(impulse, point);
            candidate.resources.strikes += 1;
        }
        candidate
            .step
            .step(
                &self.settings,
                &mut candidate.entries,
                &mut candidate.resources.contacts,
                &mut candidate.events,
            )
            .map_err(|_| RegisteredWorldError::InvalidHandle)?;
        for event in &candidate.events {
            let resources = &mut candidate.resources;
            match event.kind {
                ContactEventKind::Begin => {
                    resources.begins += 1;
                    resources.pushes += u64::from(event.a == PUSHER || event.b == PUSHER);
                }
                ContactEventKind::Pressed => {
                    resources.presses += 1;
                    let millionths = (event.impulse * N::from_i32(1_000_000)).to_i32();
                    resources.hardest = resources
                        .hardest
                        .max(u64::try_from(millionths.max(0)).expect("nonnegative"));
                }
                ContactEventKind::End => resources.ends += 1,
            }
        }
        for (handle, entry) in candidate.handles.iter().zip(&candidate.entries) {
            candidate.batch.push((*handle, entry.body));
        }
        edits.push(Edit::replace_batch(&self.write, batch));
        if tick % 4 == 1 && candidate.resources.poured < self.count {
            let index = candidate.resources.poured;
            candidate.births.push(poured(tick, index));
            candidate.resources.poured += 1;
            edits.push(Edit::spawn(
                &self.structure,
                StableId(u128::from(FIRST_POURED + u64::from(index))),
                0,
                birth,
            ));
        }
        Ok(())
    }
}

impl TickGame for Bodies {
    type Error = RegisteredWorldError;
    type Candidate = Candidate;
    type ParallelOutput = ();
    fn reset_candidate(&self, candidate: &mut Candidate) {
        candidate.handles.clear();
        candidate.entries.clear();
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

impl HistoryGame for Bodies {
    type HistoryState = Resources;
    type HistoryRecord = InputFrame<()>;
    type TickRequest = InputFrame<()>;
    fn history_revision(&self) -> u64 {
        0
    }
    fn history_state(&self) -> &Resources {
        &self.resources
    }
    fn restore_history_state(&mut self, state: &Resources) {
        self.resources.clone_from(state);
    }
    fn new_history_record(&self) -> Self::HistoryRecord {
        self.frame.clone()
    }
    fn record_history_tick(&self, request: &Self::TickRequest, record: &mut Self::HistoryRecord) {
        record.clone_from(request);
    }
    fn prepare_history_tick(
        &mut self,
        _runtime: &GameRuntime<Self>,
        tick: u64,
        record: &Self::HistoryRecord,
    ) -> Result<(), Self::Error> {
        if record.tick != tick
            || record.actor != ActorId(0)
            || record.origin.peer != PeerId(0)
            || record.origin.connection_epoch != 1
            || record.origin.sequence <= self.resources.sequence
            || record.validate_axes().is_err()
        {
            return Err(RegisteredWorldError::InvalidHandle);
        }
        self.frame.clone_from(record);
        Ok(())
    }
}

/// Registered runtime, rule resources and rollback retention for one bodies world.
pub struct Simulation {
    /// Engine authority.
    pub runtime: GameRuntime<Bodies>,
    /// Game rules and resources.
    pub game: Bodies,
    /// Reusable candidate work.
    pub candidate: Candidate,
    /// Eight-tick sparse history.
    pub history: RuntimeHistory<Resources, InputFrame<()>>,
}

fn fixed(x: f32, y: f32, half_x: f32, half_y: f32, rotation: Rotation) -> Body {
    Body::fixed(BodyShape::Box {
        half: vector(n(half_x), n(half_y)),
    })
    .at(vector(n(x), n(y)))
    .turned(rotation)
    .with_friction(n(0.6))
}

impl Simulation {
    /// A walled box with a ramp and a paddle, into which `count` bodies will be poured.
    ///
    /// # Panics
    /// If count is outside 1..=1,000 bodies.
    pub fn new(count: u32, epoch: u128) -> Self {
        let (mut runtime, mut game, mut candidate) = Self::runtime_parts(count, epoch);
        let ramp = Rotation::from_direction(vector(n(0.965_925_8), n(-0.258_819_04)))
            .expect("ramp direction");
        let statics = [
            fixed(0.0, -1.0, 12.0, 1.0, Rotation::IDENTITY),
            fixed(-12.0, 15.0, 1.0, 16.0, Rotation::IDENTITY),
            fixed(12.0, 15.0, 1.0, 16.0, Rotation::IDENTITY),
            fixed(0.0, 31.0, 12.0, 1.0, Rotation::IDENTITY),
            fixed(-6.0, 12.0, 4.0, 0.25, ramp),
        ];
        for (index, body) in statics.into_iter().enumerate() {
            runtime
                .seed(StableId(u128::try_from(index).expect("id") + 1), |writer| {
                    writer.add(body)?;
                    Ok(())
                })
                .expect("seed static body");
        }
        let paddle = Body::kinematic(BodyShape::Box {
            half: vector(n(0.5), n(1.5)),
        })
        .at(vector(n(-8.5), n(1.5)))
        .with_friction(n(0.6));
        runtime
            .seed(PUSHER, |writer| {
                writer.add(paddle)?;
                Ok(())
            })
            .expect("seed paddle");
        runtime.publish_initial(&mut game, &mut candidate);
        let history = RuntimeHistory::new(&runtime, &game, NonZeroUsize::new(8).expect("window"));
        Self {
            runtime,
            game,
            candidate,
            history,
        }
    }

    fn runtime_parts(count: u32, epoch: u128) -> (GameRuntime<Bodies>, Bodies, Candidate) {
        assert!((1..=1_000).contains(&count), "reference bodies count");
        let capacity = count as usize + 16;
        let mut registry = ComponentRegistry::default();
        let body = registry
            .register_profile::<Body>(ComponentSchemaId(1))
            .expect("body schema");
        let system = SystemId(1);
        let runtime = GameRuntime::new_published(
            WorldEpoch(epoch),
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
                Bodies::simulate,
            )],
        )
        .expect("bodies runtime");
        let mut settings = Settings::new(N::ONE / N::from_i32(60));
        settings.report_threshold = N::ONE / N::from_i32(2);
        let game = Bodies {
            count,
            settings,
            read: runtime.read_permit(system).expect("body read"),
            write: runtime.write_permit(system).expect("body write"),
            structure: runtime
                .structural_permit(system, 1)
                .expect("structural permit"),
            resources: Resources::default(),
            frame: InputFrame::new(
                Origin {
                    peer: PeerId(0),
                    connection_epoch: 1,
                    sequence: 0,
                },
                ActorId(0),
                0,
                [0.0; 3],
            ),
        };
        let candidate = Candidate {
            step: BodyStep::new(),
            handles: Vec::with_capacity(capacity),
            entries: Vec::with_capacity(capacity),
            batch: Vec::with_capacity(capacity),
            births: Vec::with_capacity(1),
            events: Vec::new(),
            resources: Resources::default(),
        };
        (runtime, game, candidate)
    }

    /// Every body at the committed endpoint, in slot order.
    ///
    /// # Panics
    /// If the registered body read capability is invalid.
    pub fn bodies(&self) -> Vec<BodyEntry> {
        let world = self.runtime.read();
        let column = world.column(&self.game.read).expect("registered body read");
        (0..u32::try_from(world.capacity()).expect("capacity fits"))
            .filter_map(|slot| {
                let live = world.live_at_slot(slot)?;
                Some(BodyEntry {
                    id: live.stable_id(),
                    body: *column.at_slot(slot)?,
                })
            })
            .collect()
    }

    /// Digest the current endpoint, contacts included.
    ///
    /// # Panics
    /// If the body's portable schema has been replaced.
    pub fn digest(&self) -> u64 {
        self.runtime
            .world_digest(&self.game.resources, |_, _| {})
            .expect("portable schema")
    }
}
