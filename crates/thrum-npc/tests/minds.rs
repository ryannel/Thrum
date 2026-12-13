//! A small world of thinking characters stepped by the registered runtime: a think pass over
//! every character on one worker or many, and a rule that marks characters to think now,
//! written above or below the think pass.

use std::{any::Any, num::NonZeroUsize};

use thrum_core::{
    Handle, StableId, WorldEpoch,
    profile::{
        Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader, folded_random,
    },
    sim::{
        Access, AccessKey, AccessMode, ComponentRegistry, ComponentSchemaId, Edit, EditWriter,
        ExecutionMode, Executor, GameRuntime, HistoryGame, ReadPermit, RegisteredSystem,
        RegisteredWorldError, RuntimeHistory, Stage, SystemId, SystemSpec, TickGame, WorldRead,
        WritePermit,
    },
};
use thrum_npc::{
    About, Cadence, Choice, Commitment, Curve, Entity, Mind, OptionId, Scoring, ThinkCounter, Why,
    think,
};

use crate::support::n;

const SEED: u64 = 0x4d49_4e44;
const MARK_BEFORE: SystemId = SystemId(1);
const THINK: SystemId = SystemId(2);
const MARK_AFTER: SystemId = SystemId(3);
/// The event number a rule's mark carries, and its name.
pub(crate) const CALLED: u16 = 0;
pub(crate) const EVENTS: &[&str] = &["called"];

/// Where the marking rule stands in the written order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Placement {
    Above,
    Below,
}

/// The run asked for.
#[derive(Clone, Debug)]
pub(crate) struct Config {
    pub characters: u32,
    pub cadence: u32,
    pub stay: u32,
    pub ticks: u64,
    pub many: bool,
    pub placement: Placement,
    /// Characters the rule marks to think now, by tick and slot.
    pub marks: Vec<(u64, u32)>,
    /// Keep the record of every scoring.
    pub record: bool,
    /// Rewind the last eight ticks and replay them with the same inputs.
    pub rewind: bool,
}

impl Config {
    pub(crate) fn new(characters: u32, cadence: u32, ticks: u64) -> Self {
        Self {
            characters,
            cadence,
            stay: 0,
            ticks,
            many: false,
            placement: Placement::Above,
            marks: Vec::new(),
            record: false,
            rewind: false,
        }
    }
}

/// What each tick showed.
#[derive(Clone, Debug, Default)]
pub(crate) struct Tick {
    /// Slots scored in this tick, ascending.
    pub scored: Vec<u32>,
    /// Ticks since its last scoring, for each slot scored.
    pub elapsed: Vec<u64>,
    /// The world digest after the tick.
    pub digest: u64,
    /// Slots whose committed choice holds a mark after the tick.
    pub marked: Vec<u32>,
    /// The records written this tick, when asked for.
    pub whys: Vec<Why>,
}

/// A need each character scores, drawn once.
#[derive(Clone, Copy, Debug, Default)]
struct Need(N);

impl StateEncode for Need {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.0.encode(digest);
    }
    fn is_finite(&self) -> bool {
        self.0.is_finite()
    }
}
impl StateDecode for Need {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self(N::decode(reader)?))
    }
}

/// The trace's input for one tick: whom the rule marks.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Command {
    tick: u64,
    marks: Vec<u32>,
}

/// The game's resources: the group's think counter.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Shared {
    counter: ThinkCounter,
}

impl StateEncode for Shared {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.counter.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}
impl StateDecode for Shared {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            counter: ThinkCounter::decode(reader)?,
        })
    }
}

#[derive(Clone, Default)]
struct Job {
    handle: Option<Handle>,
    slot: u32,
    choice: Choice,
    need: N,
    scored: bool,
    elapsed: u64,
    scoring: Scoring,
    why: Why,
}

#[derive(Default)]
pub(crate) struct Candidate {
    jobs: Vec<Job>,
    choices: Vec<(Handle, Choice)>,
    shared: Shared,
    tick: Tick,
}

fn choices(candidate: &Candidate) -> &dyn Any {
    &candidate.choices
}

pub(crate) struct Scene {
    config: Config,
    read_choice: [ReadPermit<Choice>; 3],
    write_choice: [WritePermit<Choice>; 3],
    read_need: ReadPermit<Need>,
    shared: Shared,
    marks: Vec<u32>,
}

const A: OptionId = OptionId(0);
const B: OptionId = OptionId(1);

impl Scene {
    fn mind(&self) -> Mind<'static> {
        Mind {
            cadence: Cadence::every(self.config.cadence).expect("a cadence"),
            commitment: Commitment {
                bonus: N::ONE / n(10),
                stay: self.config.stay,
            },
            events: EVENTS,
        }
    }

    fn mark(
        &self,
        index: usize,
        world: &WorldRead<'_>,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        let acts = match self.config.placement {
            Placement::Above => index == 0,
            Placement::Below => index == 2,
        };
        if !acts {
            return Ok(());
        }
        let column = world.column(&self.read_choice[index])?;
        candidate.choices.clear();
        for &slot in &self.marks {
            let mut choice = *column.at_slot(slot).expect("choice");
            choice.think_now(CALLED);
            let handle = world.live_at_slot(slot).expect("character").handle();
            candidate.choices.push((handle, choice));
        }
        if !candidate.choices.is_empty() {
            edits.push(Edit::replace_batch(&self.write_choice[index], choices));
        }
        Ok(())
    }

    fn mark_before(
        &self,
        world: &WorldRead<'_>,
        _: Executor,
        _: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        self.mark(0, world, candidate, edits)
    }

    fn mark_after(
        &self,
        world: &WorldRead<'_>,
        _: Executor,
        _: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        self.mark(2, world, candidate, edits)
    }

    fn think(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        tick: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        let column = world.column(&self.read_choice[1])?;
        let needs = world.column(&self.read_need)?;
        candidate
            .jobs
            .resize_with(self.config.characters as usize, Job::default);
        for (slot, job) in (0..).zip(candidate.jobs.iter_mut()) {
            job.handle = Some(world.live_at_slot(slot).expect("character").handle());
            job.slot = slot;
            job.choice = *column.at_slot(slot).expect("choice");
            job.need = needs.at_slot(slot).expect("need").0;
        }
        let mind = self.mind();
        let record = self.config.record;
        executor.for_each_query_row(&mut candidate.jobs, |job| {
            let need = job.need;
            let slot = job.slot;
            let mut elapsed = 0;
            job.scored = think(
                Entity(slot),
                &mut job.choice,
                tick,
                &mind,
                &mut job.scoring,
                |view, scoring| {
                    elapsed = view.elapsed;
                    let urge = folded_random(SEED, tick, u128::from(slot), 0);
                    let _ = scoring.score(A).by("need", need, Curve::plain());
                    let _ = scoring
                        .score(B)
                        .about(About::Entity(Entity((slot + 1) % 7)))
                        .by("urge", urge, Curve::rising(N::ZERO, N::ONE))
                        .by("calm", N::ONE - need / n(2), Curve::plain());
                },
                record.then_some(&mut job.why),
            );
            job.elapsed = elapsed;
        });
        candidate.choices.clear();
        candidate.tick.scored.clear();
        candidate.tick.elapsed.clear();
        candidate.tick.whys.clear();
        for job in &candidate.jobs {
            candidate
                .choices
                .push((job.handle.expect("handle"), job.choice));
            if job.scored {
                candidate.tick.scored.push(job.slot);
                candidate.tick.elapsed.push(job.elapsed);
                if record {
                    candidate.tick.whys.push(job.why.clone());
                }
            }
        }
        edits.push(Edit::replace_batch(&self.write_choice[1], choices));
        Ok(())
    }
}

impl TickGame for Scene {
    type Error = RegisteredWorldError;
    type Candidate = Candidate;
    type ParallelOutput = ();
    fn reset_candidate(&self, candidate: &mut Candidate) {
        candidate.shared = self.shared;
    }
    fn reset_parallel_output(&self, (): &mut ()) {}
    fn profile_resources<'a>(&self, candidate: &'a Candidate) -> Option<&'a dyn StateDecode> {
        Some(&candidate.shared)
    }
    fn merge_parallel(
        &self,
        _: SystemId,
        (): &mut (),
        _: &mut Candidate,
        _: u64,
        _: &mut EditWriter<'_, Candidate>,
    ) {
    }
    fn apply(&mut self, _: &WorldRead<'_>, _: u64, candidate: &Candidate) {
        self.shared = candidate.shared;
    }
}

impl HistoryGame for Scene {
    type HistoryState = Shared;
    type HistoryRecord = Command;
    type TickRequest = Command;
    fn history_revision(&self) -> u64 {
        0
    }
    fn history_state(&self) -> &Shared {
        &self.shared
    }
    fn restore_history_state(&mut self, state: &Shared) {
        self.shared = *state;
    }
    fn new_history_record(&self) -> Command {
        Command::default()
    }
    fn record_history_tick(&self, request: &Command, record: &mut Command) {
        record.clone_from(request);
    }
    fn prepare_history_tick(
        &mut self,
        _: &GameRuntime<Self>,
        tick: u64,
        record: &Command,
    ) -> Result<(), Self::Error> {
        if record.tick != tick {
            return Err(RegisteredWorldError::InvalidHandle);
        }
        self.marks.clone_from(&record.marks);
        Ok(())
    }
}

fn setup(config: &Config) -> (GameRuntime<Scene>, Scene, Candidate) {
    let mut registry = ComponentRegistry::default();
    let choice = registry
        .register_profile::<Choice>(ComponentSchemaId(1))
        .expect("choice schema");
    let need = registry
        .register_profile::<Need>(ComponentSchemaId(2))
        .expect("need schema");
    let access = |key, mode| Access {
        key: AccessKey::Component(key),
        mode,
    };
    // Both marking rules stand in the written order, one above and one below the think pass;
    // the placement says which of them marks.
    let rule = |id, after: Vec<SystemId>, accesses, callback| {
        RegisteredSystem::new(
            SystemSpec {
                id,
                stage: Stage::Simulate,
                after,
                accesses,
            },
            callback,
        )
    };
    let systems = vec![
        rule(
            MARK_BEFORE,
            vec![],
            vec![access(choice, AccessMode::Write)],
            Scene::mark_before,
        ),
        rule(
            THINK,
            vec![MARK_BEFORE],
            vec![
                access(choice, AccessMode::Write),
                access(need, AccessMode::Read),
            ],
            Scene::think,
        ),
        rule(
            MARK_AFTER,
            vec![THINK],
            vec![access(choice, AccessMode::Write)],
            Scene::mark_after,
        ),
    ];
    let mut runtime = GameRuntime::new_published_with_rule_boundaries(
        WorldEpoch(1),
        config.characters as usize,
        registry,
        systems,
    )
    .expect("minds runtime");
    if config.many {
        runtime.set_execution_mode(ExecutionMode::RayonForced);
    }
    let read = |id| runtime.read_permit(id).expect("choice read");
    let write = |id| runtime.write_permit(id).expect("choice write");
    let mut scene = Scene {
        config: config.clone(),
        read_choice: [read(MARK_BEFORE), read(THINK), read(MARK_AFTER)],
        write_choice: [write(MARK_BEFORE), write(THINK), write(MARK_AFTER)],
        read_need: runtime.read_permit(THINK).expect("need read"),
        shared: Shared::default(),
        marks: Vec::new(),
    };
    for slot in 0..config.characters {
        let stable = u128::from(slot) + 1;
        let choice = scene.shared.counter.join(0);
        let need = Need(folded_random(SEED, 0, stable, 1));
        runtime
            .seed(StableId(stable), |writer| {
                writer.add(choice)?;
                writer.add(need)?;
                Ok(())
            })
            .expect("seed character");
    }
    let mut candidate = Candidate::default();
    runtime.publish_initial(&mut scene, &mut candidate);
    (runtime, scene, candidate)
}

fn command(config: &Config, tick: u64) -> Command {
    Command {
        tick,
        marks: config
            .marks
            .iter()
            .filter(|(at, _)| *at == tick)
            .map(|&(_, slot)| slot)
            .collect(),
    }
}

fn observe(runtime: &GameRuntime<Scene>, scene: &Scene, candidate: &Candidate) -> Tick {
    let mut tick = candidate.tick.clone();
    tick.digest = runtime
        .world_digest(&scene.shared, |_, _| {})
        .expect("minds schema");
    let world = runtime.read();
    let column = world.column(&scene.read_choice[1]).expect("choices");
    tick.marked = (0..scene.config.characters)
        .filter(|&slot| column.at_slot(slot).expect("choice").wake.is_some())
        .collect();
    tick
}

/// Run the configured ticks, and return what each tick showed.
pub(crate) fn run(config: &Config) -> Vec<Tick> {
    let (mut runtime, mut scene, mut candidate) = setup(config);
    let window = NonZeroUsize::new(8).expect("window");
    let mut history = RuntimeHistory::new(&runtime, &scene, window);
    let mut ticks = Vec::new();
    for tick in 1..=config.ticks {
        history
            .step(
                &mut runtime,
                &mut scene,
                &mut candidate,
                &command(config, tick),
            )
            .expect("minds tick");
        ticks.push(observe(&runtime, &scene, &candidate));
    }
    if config.rewind {
        history
            .rewind(&mut runtime, &mut scene, window.get())
            .expect("rewind");
        while history
            .replay_next(&mut runtime, &mut scene, &mut candidate)
            .expect("replay")
        {
            let i = usize::try_from(runtime.tick() - 1).expect("index");
            ticks[i] = observe(&runtime, &scene, &candidate);
        }
    }
    ticks
}
