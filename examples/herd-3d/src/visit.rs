//! The reference visit: 10 ground animals with growing thirst taking turns at 3 drinking spots
//! via a drink routine (claim and go, drink 10 s, lift head 2 s, leave spot), an alarm event that
//! interrupts at least 2 animals walking to a spot and 1 while drinking, and a guard whose search
//! routine goes to a place, looks about via a scene-owned custom step, sweeps 4 places given by a
//! read-only function, and times out before the fourth.
//!
//! No rule of this scene keeps a timer or sub-state for any routine step; all progress lives in
//! `thrum_npc::Cursor`, and the scene's passes are ordered from `thrum_npc::STANDARD_ORDER`.

use std::any::Any;

use thrum_core::{
    Handle, StableId, WorldEpoch,
    profile::{Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader},
    sim::{
        Access, AccessKey, AccessMode, ComponentRegistry, ComponentSchemaId, Edit, EditWriter,
        ExecutionMode, Executor, GameRuntime, HistoryGame, ReadPermit, RegisteredSystem,
        RegisteredWorldError, Stage, SystemId, SystemSpec, TickGame, WorldRead, WritePermit,
    },
};
use thrum_npc::{
    About, ActInput, ActOutbox, ActState, ActivityId, Arg, Cadence, CharacterWants, Choice,
    ClaimEnded, ClaimTarget, Commitment, Cursor, Curve, CustomStepCtx, Doing, Ending, Entity,
    GoTarget, Intent, Limits, LookTarget, Mind, Names, OptionId, Owner, Pass, PassEntry, PassNeed,
    Pose, Repeat, RouteStatus, Routine, RoutineId, RoutineNames, RoutineSet, STANDARD_ORDER,
    Scoring, Spot, SpotRef, SpotTag, Spots, Step, StepKind, StepOutcome, StepView, ThinkCounter,
    Want, Why, act_character, check_pass_order, finish_character_claim, settle_act_pass,
    think_with_routine,
};
use thrum_sim3d::Vector3 as V;

use crate::level::{n, v};

/// Ground animals (deer): slots 0..10.
pub const VISIT_DEER: u32 = 10;
/// The guard: slot 10.
pub const GUARD_SLOT: u32 = VISIT_DEER;
/// Total characters in the visit scene.
pub const VISIT_CHARACTERS: u32 = VISIT_DEER + 1;

const SEED: u64 = 0x5649_5349;
const WATER: SpotTag = SpotTag::bit(0);
const DRINKING: [Owner; 3] = [Owner::Piece(0), Owner::Piece(1), Owner::Piece(2)];

const THINK_SYS: SystemId = SystemId(1);
const ACT_SYS: SystemId = SystemId(2);
const WALK_SYS: SystemId = SystemId(3);

/// Deer options.
const OPT_GRAZE: OptionId = OptionId(0);
const OPT_DRINK: OptionId = OptionId(1);
const OPT_FLEE: OptionId = OptionId(2);
/// Guard options.
const OPT_PATROL: OptionId = OptionId(0);
const OPT_SEARCH: OptionId = OptionId(1);

/// Deer option names.
pub const VISIT_DEER_OPTIONS: &[&str] = &["graze", "drink", "flee"];
/// Guard option names.
pub const VISIT_GUARD_OPTIONS: &[&str] = &["patrol", "search"];

/// Activity IDs (plain data, nothing here draws).
const ACT_DRINK: ActivityId = ActivityId(0);
const ACT_HEAD_UP: ActivityId = ActivityId(1);
const ACT_LOOK_ABOUT: ActivityId = ActivityId(2);
const ACT_GRAZE: ActivityId = ActivityId(3);

/// Activity names for `Doing`.
pub const VISIT_ACTIVITIES: &[&str] = &["drinking", "lifting head", "looking about", "grazing"];

/// Wake events.
const EV_ALARM: u16 = 0;
const EV_ALERT: u16 = 1;
const EVENTS: &[&str] = &["alarm", "alert"];

const CADENCE: u32 = 5;
const STAY: u32 = 30;

/// Tick duration: 0.1 s (10 ticks per second).
pub(super) fn dt() -> N {
    N::ONE / n(10)
}

fn hundredths(value: i32) -> N {
    n(value) / n(100)
}

fn mind() -> Mind<'static> {
    Mind {
        cadence: Cadence::every(CADENCE).expect("cadence"),
        commitment: Commitment {
            bonus: hundredths(15),
            stay: STAY,
        },
        events: EVENTS,
    }
}

/// Choice names for `Why::lines`.
pub fn visit_names(is_guard: bool) -> Names<'static> {
    Names {
        options: if is_guard {
            VISIT_GUARD_OPTIONS
        } else {
            VISIT_DEER_OPTIONS
        },
        about: &label_about,
    }
}

/// Routine names for `Doing::lines`.
pub fn visit_routine_names() -> RoutineNames<'static> {
    RoutineNames {
        activities: VISIT_ACTIVITIES,
        fail_reasons: &[],
        spot: &label_spot,
        entity: &thrum_npc::default_entity_label,
    }
}

/// Format a visit character's `Why` and `Doing` records together as lines of text.
pub fn format_visit_why(why: Option<&Why>, doing: Option<&Doing>, is_guard: bool) -> Vec<String> {
    let names = visit_names(is_guard);
    let routine_names = visit_routine_names();
    thrum_npc::why_and_doing_lines(why, doing, &names, &routine_names)
}

fn label_spot(spot: SpotRef) -> String {
    match spot.owner {
        Owner::Piece(piece) => format!("drinking spot {}", piece + 1),
        Owner::Entity(e) => format!("spot on entity {}", e.0),
    }
}

fn label_about(about: &About) -> String {
    match about {
        About::Spot(spot) => label_spot(*spot),
        About::Entity(e) => format!("character {}", e.0),
        About::Point { order, .. } => format!("waypoint {}", order + 1),
        About::Percept { id, .. } => format!("percept {}", id.0),
        About::Nothing => String::new(),
    }
}

/// Small state for the guard's scene-owned "look about" step (digested in `Cursor`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct LookState {
    ticks: u32,
}

impl StateEncode for LookState {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.ticks.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for LookState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            ticks: u32::decode(reader)?,
        })
    }
}

/// Shared routine value for the guard's search sweep (tracks which sweep waypoint comes next).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct SweepVal {
    next_place: u16,
}

impl StateEncode for SweepVal {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.next_place.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for SweepVal {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            next_place: u16::decode(reader)?,
        })
    }
}

/// Scene-owned custom step: guard looks about for 2 seconds (20 ticks), then advances the sweep
/// waypoint counter in the routine's shared value.
fn guard_look_about(
    ctx: &mut CustomStepCtx<'_, (), (), SweepVal, ()>,
    state: &mut LookState,
    _ticks_since: u64,
) -> StepOutcome {
    state.ticks += 1;
    let dir = if state.ticks <= 10 {
        V::new(N::ONE, N::ZERO, N::ZERO)
    } else {
        V::new(-N::ONE, N::ZERO, N::ZERO)
    };
    ctx.set_activity(ACT_LOOK_ABOUT);
    ctx.set_look(LookTarget::Direction(dir));
    ctx.set_steering(thrum_npc::SteeringWant::new(Want::Stop));
    if state.ticks >= 20 {
        ctx.routine_value.next_place = ctx.routine_value.next_place.saturating_add(1);
        StepOutcome::Succeeded
    } else {
        StepOutcome::Running
    }
}

/// Read-only function giving each sweep place for the guard's 4-place sweep.
fn guard_sweep_place(view: &StepView<'_, (), SweepVal>) -> V {
    match view.value.next_place {
        0 => v(16, 0, -6),
        1 => v(24, 0, -6),
        2 => v(24, 0, 6),
        _ => v(16, 0, 6),
    }
}

fn build_deer_routines() -> RoutineSet<(), (), LookState, SweepVal, ()> {
    let mut set = RoutineSet::new();
    set.declare(Routine::for_option(
        OPT_DRINK,
        "Drink",
        vec![
            Step::new(
                "claim and go to water",
                StepKind::ClaimAndGo {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(WATER),
                        radius: n(40),
                        least: N::ZERO,
                        owner: None,
                        refuse: None,
                    },
                    arrival: hundredths(50),
                    pace: None,
                    filter: None,
                    keep: false,
                },
            ),
            Step::new(
                "drink",
                StepKind::ActivityFor {
                    activity: Arg::Value(ACT_DRINK),
                    duration: Arg::Value(100),
                },
            ),
            Step::new(
                "lift head",
                StepKind::ActivityFor {
                    activity: Arg::Value(ACT_HEAD_UP),
                    duration: Arg::Value(20),
                },
            ),
            Step::new("leave spot", StepKind::LeaveSpot),
        ],
    ))
    .expect("deer drink routine");

    set.declare(Routine::for_option(
        OPT_FLEE,
        "Flee",
        vec![
            Step::new(
                "flee to meadow",
                StepKind::GoTo {
                    target: GoTarget::Point(v(-16, 0, 0)),
                    arrival: n(2),
                    pace: Some(Arg::Value(thrum_npc::Pace::RUN)),
                    filter: None,
                    succeed_when_gone: false,
                },
            ),
            Step::new(
                "catch breath",
                StepKind::Wait {
                    duration: Arg::Value(20),
                },
            ),
        ],
    ))
    .expect("deer flee routine");

    set
}

fn build_guard_routines() -> RoutineSet<(), (), LookState, SweepVal, ()> {
    let mut set = RoutineSet::new();
    set.declare(
        Routine::for_option(
            OPT_SEARCH,
            "Search",
            vec![
                Step::new(
                    "go to report",
                    StepKind::GoTo {
                        target: GoTarget::Point(v(12, 0, 0)),
                        arrival: hundredths(50),
                        pace: None,
                        filter: None,
                        succeed_when_gone: false,
                    },
                ),
                Step::new(
                    "look about",
                    StepKind::Custom {
                        run: guard_look_about,
                        end: None,
                    },
                ),
                Step::new(
                    "sweep",
                    StepKind::SubRoutine {
                        steps: vec![
                            Step::new(
                                "go to hiding place",
                                StepKind::GoTo {
                                    target: GoTarget::Asked(guard_sweep_place),
                                    arrival: hundredths(50),
                                    pace: None,
                                    filter: None,
                                    succeed_when_gone: false,
                                },
                            ),
                            Step::new(
                                "look about",
                                StepKind::Custom {
                                    run: guard_look_about,
                                    end: None,
                                },
                            ),
                        ],
                        repeat: Repeat::Times(4),
                    },
                ),
            ],
        )
        .with_time_limit(175),
    )
    .expect("guard search routine");
    set
}

/// Per-character `Copy` component world state for the visit scene (no rule-owned timers or
/// routine sub-states!).
#[derive(Clone, Copy, Debug, Default)]
struct CharState {
    position: V,
    velocity: V,
    facing: V,
    thirst: N,
    thirst_rate: N,
    alarmed: bool,
    search_ordered: bool,
    is_guard: bool,
    choice: Choice,
    wants: CharacterWants,
}

impl StateEncode for CharState {
    fn encode(&self, digest: &mut Digest<'_>) {
        [self.position.x, self.position.y, self.position.z].encode(digest);
        [self.velocity.x, self.velocity.y, self.velocity.z].encode(digest);
        [self.facing.x, self.facing.y, self.facing.z].encode(digest);
        self.thirst.encode(digest);
        self.thirst_rate.encode(digest);
        self.alarmed.encode(digest);
        self.search_ordered.encode(digest);
        self.is_guard.encode(digest);
        self.choice.encode(digest);
        self.wants.encode(digest);
    }
}

impl StateDecode for CharState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let [px, py, pz] = <[N; 3]>::decode(reader)?;
        let [vx, vy, vz] = <[N; 3]>::decode(reader)?;
        let [fx, fy, fz] = <[N; 3]>::decode(reader)?;
        Ok(Self {
            position: V::new(px, py, pz),
            velocity: V::new(vx, vy, vz),
            facing: V::new(fx, fy, fz),
            thirst: N::decode(reader)?,
            thirst_rate: N::decode(reader)?,
            alarmed: bool::decode(reader)?,
            search_ordered: bool::decode(reader)?,
            is_guard: bool::decode(reader)?,
            choice: Choice::decode(reader)?,
            wants: CharacterWants::decode(reader)?,
        })
    }
}

/// Shared world state (spots table, routine cursors, think counter, and current tick's inputs).
#[derive(Clone, Debug, Default)]
pub(super) struct SharedState {
    spots: Spots,
    cursors: Vec<Cursor<LookState, SweepVal>>,
    counter: ThinkCounter,
    alarm: bool,
    order_search: bool,
}

impl StateEncode for SharedState {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.spots.encode(digest);
        (self.cursors.len() as u64).encode(digest);
        for c in &self.cursors {
            c.encode(digest);
        }
        self.counter.encode(digest);
        self.alarm.encode(digest);
        self.order_search.encode(digest);
    }
}

impl StateDecode for SharedState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let spots = Spots::decode(reader)?;
        let len = usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
        reader.charge_allocation(len.saturating_mul(size_of::<Cursor<LookState, SweepVal>>()))?;
        let mut cursors = Vec::with_capacity(len);
        for _ in 0..len {
            cursors.push(Cursor::decode(reader)?);
        }
        Ok(Self {
            spots,
            cursors,
            counter: ThinkCounter::decode(reader)?,
            alarm: bool::decode(reader)?,
            order_search: bool::decode(reader)?,
        })
    }
}

/// Per-tick trace input for the visit scene.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct VisitCommand {
    /// Current tick number (1-based).
    pub tick: u64,
    /// Whether an alarm sounds on this tick (startles deer).
    pub alarm: bool,
    /// Whether the guard is ordered to search on this tick.
    pub order_search: bool,
}

/// Witnesses collected per tick (not world state).
#[derive(Clone, Debug, Default)]
pub(super) struct VisitObservations {
    pub crowded_ticks: usize,
    pub unheld_drink_ticks: usize,
    pub leaked_spot_ticks: usize,
    pub interrupted_walking: Vec<u32>,
    pub interrupted_drinking: Vec<u32>,
    pub completed_drinks: u32,
    pub guard_timed_out: u32,
    pub parallel_jobs: usize,
    pub whys: Vec<Why>,
    pub doings: Vec<Doing>,
}

#[derive(Clone, Default)]
struct ActJob {
    slot: u32,
    handle: Option<Handle>,
    state: CharState,
    cursor: Cursor<LookState, SweepVal>,
    pre_step: Option<&'static str>,
    why: Option<Why>,
    outbox: ActOutbox,
    doing: Doing,
}

/// Per-tick candidate workspace.
#[derive(Default)]
pub(super) struct VisitCandidate {
    shared: SharedState,
    record: bool,
    jobs: Vec<ActJob>,
    positions: Vec<V>,
    think_batch: Vec<(Handle, CharState)>,
    act_batch: Vec<(Handle, CharState)>,
    walk_batch: Vec<(Handle, CharState)>,
    doing_history: Vec<Doing>,
    pub observations: VisitObservations,
}

fn think_batch_ref(c: &VisitCandidate) -> &dyn Any {
    &c.think_batch
}

fn act_batch_ref(c: &VisitCandidate) -> &dyn Any {
    &c.act_batch
}

fn walk_batch_ref(c: &VisitCandidate) -> &dyn Any {
    &c.walk_batch
}

/// The registered runtime's game state for the visit scene.
pub(super) struct VisitScene {
    think_read: ReadPermit<CharState>,
    think_write: WritePermit<CharState>,
    act_read: ReadPermit<CharState>,
    act_write: WritePermit<CharState>,
    walk_read: ReadPermit<CharState>,
    walk_write: WritePermit<CharState>,
    shared: SharedState,
    record: bool,
    deer_routines: RoutineSet<(), (), LookState, SweepVal, ()>,
    guard_routines: RoutineSet<(), (), LookState, SweepVal, ()>,
    limits: Limits,
}

impl VisitScene {
    pub(super) fn shared(&self) -> &SharedState {
        &self.shared
    }

    fn routines_for(&self, is_guard: bool) -> &RoutineSet<(), (), LookState, SweepVal, ()> {
        if is_guard {
            &self.guard_routines
        } else {
            &self.deer_routines
        }
    }

    /// Pass 1 (Think): update needs/events and score options on cadence.
    fn think_pass(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        tick: u64,
        candidate: &mut VisitCandidate,
        edits: &mut EditWriter<'_, VisitCandidate>,
    ) -> Result<(), RegisteredWorldError> {
        let chars = world.column(&self.think_read)?;
        candidate
            .jobs
            .resize_with(VISIT_CHARACTERS as usize, ActJob::default);
        for (slot, job) in (0..).zip(candidate.jobs.iter_mut()) {
            job.slot = slot;
            job.handle = Some(world.live_at_slot(slot).expect("char").handle());
            job.state = *chars.at_slot(slot).expect("char");
            job.cursor = candidate.shared.cursors[slot as usize].clone();
            job.why = None;
        }

        let alarm = candidate.shared.alarm;
        let order_search = candidate.shared.order_search;
        let m = mind();
        let record = candidate.record;

        executor.for_each_query_row(&mut candidate.jobs, |job| {
            let entity = Entity(job.slot);
            let state = &mut job.state;
            if !state.is_guard {
                if state.wants.activity() == Some(ACT_DRINK) {
                    state.thirst = (state.thirst - hundredths(1) / n(2)).max(N::ZERO);
                } else {
                    state.thirst = (state.thirst + state.thirst_rate).min(N::ONE);
                }
                if alarm {
                    state.alarmed = true;
                    state.choice.think_now(EV_ALARM);
                } else if state.choice.option == Some(OPT_FLEE) && !job.cursor.is_running() {
                    state.alarmed = false;
                }
            } else if order_search {
                state.search_ordered = true;
                state.choice.think_now(EV_ALERT);
            }

            let mut scoring = Scoring::default();
            let mut why = record.then(Why::default);
            let is_guard = state.is_guard;
            let thirst = state.thirst;
            let alarmed = state.alarmed;
            let search_ordered = state.search_ordered;
            let ran = think_with_routine(
                entity,
                (&mut state.choice, &mut job.cursor),
                tick,
                &m,
                &mut scoring,
                |view, s| {
                    if is_guard {
                        let search_score = if search_ordered
                            && view.last_failure.is_none_or(|f| f.option != OPT_SEARCH)
                        {
                            hundredths(95)
                        } else {
                            N::ZERO
                        };
                        let _ = s
                            .score(OPT_PATROL)
                            .by("duty", hundredths(40), Curve::plain());
                        let _ = s
                            .score(OPT_SEARCH)
                            .by("alert", search_score, Curve::plain());
                    } else {
                        let flee_score = if alarmed { N::ONE } else { N::ZERO };
                        let safe_score = if alarmed { N::ZERO } else { N::ONE };
                        let drink_penalty = if view.last_failure.is_some_and(|f| {
                            f.option == OPT_DRINK && tick.saturating_sub(f.tick) < 15
                        }) {
                            hundredths(10)
                        } else {
                            N::ONE
                        };
                        let _ = s
                            .score(OPT_GRAZE)
                            .by("calm", hundredths(25), Curve::plain());
                        let _ = s
                            .score(OPT_DRINK)
                            .by(
                                "thirst",
                                thirst,
                                Curve::rising(hundredths(15), hundredths(80)),
                            )
                            .by("open", drink_penalty, Curve::plain())
                            .by("safe", safe_score, Curve::plain());
                        let _ = s.score(OPT_FLEE).by("alarm", flee_score, Curve::plain());
                    }
                },
                why.as_mut(),
            );
            if ran && is_guard && state.choice.option == Some(OPT_PATROL) {
                state.search_ordered = false;
            }
            if ran {
                job.why = why;
            }
        });

        if executor.mode() == ExecutionMode::RayonForced && !cfg!(target_arch = "wasm32") {
            candidate.observations.parallel_jobs += candidate.jobs.len();
        }
        candidate.think_batch.clear();
        for job in &candidate.jobs {
            candidate.shared.cursors[job.slot as usize] = job.cursor.clone();
            candidate
                .think_batch
                .push((job.handle.expect("handle"), job.state));
            if let Some(w) = &job.why {
                candidate.observations.whys.push(w.clone());
            }
        }
        edits.push(Edit::replace_batch(&self.think_write, think_batch_ref));
        Ok(())
    }

    /// Pass 2 (Act): run routines in parallel across characters, then settle spots and events in
    /// entity order.
    fn act_pass(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        tick: u64,
        candidate: &mut VisitCandidate,
        edits: &mut EditWriter<'_, VisitCandidate>,
    ) -> Result<(), RegisteredWorldError> {
        let chars = world.column(&self.act_read)?;
        candidate
            .jobs
            .resize_with(VISIT_CHARACTERS as usize, ActJob::default);
        candidate.positions.clear();
        if candidate.doing_history.len() != VISIT_CHARACTERS as usize {
            candidate.doing_history = (0..VISIT_CHARACTERS)
                .map(|i| Doing {
                    character: Entity(i),
                    ..Doing::default()
                })
                .collect();
        }
        for (slot, job) in (0..).zip(candidate.jobs.iter_mut()) {
            job.slot = slot;
            job.handle = Some(world.live_at_slot(slot).expect("char").handle());
            job.state = *chars.at_slot(slot).expect("char");
            job.cursor = candidate.shared.cursors[slot as usize].clone();
            candidate.positions.push(job.state.position);
            let r = self.routines_for(job.state.is_guard);
            job.pre_step = job.cursor.active.as_ref().and_then(|a| {
                let routine = r.get(a.routine)?;
                let first = a.frames.first()?;
                Some(routine.steps[usize::from(first.step_slot)].name)
            });
            job.outbox = ActOutbox::default();
            job.doing = candidate.doing_history[slot as usize].clone();
            if candidate.record {
                job.doing.recent_steps.retain(|r| r.tick < tick);
                job.doing.recent_routines.retain(|r| r.tick < tick);
            }
        }

        let spots_read = &candidate.shared.spots;
        let positions = &candidate.positions;
        let entity_place = |e: Entity| positions.get(e.0 as usize).copied();
        let deer_routines = &self.deer_routines;
        let guard_routines = &self.guard_routines;
        let record = candidate.record;

        // Phase 1: per-character act (parallel-safe!).
        executor.for_each_query_row(&mut candidate.jobs, |job| {
            let entity = Entity(job.slot);
            let routines = if job.state.is_guard {
                guard_routines
            } else {
                deer_routines
            };
            let input = ActInput {
                character: entity,
                position: job.state.position,
                tick,
                dt: dt(),
                seed: SEED,
                route_status: RouteStatus::None,
                spots: spots_read,
                world: &(),
                entity_place: &entity_place,
            };
            let mut char_data = ();
            let mut act_state = ActState::new(
                &mut job.cursor,
                &mut job.state.wants,
                &mut char_data,
                &mut job.outbox,
            )
            .with_choice(&mut job.state.choice)
            .with_doing(record.then_some(&mut job.doing));
            act_character(routines, &input, &mut act_state);
        });

        // Merge outboxes in entity order.
        let mut merged = ActOutbox::default();
        for job in &mut candidate.jobs {
            merged.append(&mut job.outbox);
        }

        // Phase 2: settle releases and claims in entity order.
        let mut claim_ended: Vec<ClaimEnded> = Vec::new();
        let spots = &mut candidate.shared.spots;
        let jobs = &mut candidate.jobs;
        settle_act_pass(
            deer_routines,
            spots,
            &mut merged,
            &mut claim_ended,
            |settled_spots, ob| {
                for job in jobs.iter_mut() {
                    let entity = Entity(job.slot);
                    let routines = if job.state.is_guard {
                        guard_routines
                    } else {
                        deer_routines
                    };
                    let input = ActInput {
                        character: entity,
                        position: job.state.position,
                        tick,
                        dt: dt(),
                        seed: SEED,
                        route_status: RouteStatus::None,
                        spots: settled_spots,
                        world: &(),
                        entity_place: &entity_place,
                    };
                    let mut char_data = ();
                    let mut act_state =
                        ActState::new(&mut job.cursor, &mut job.state.wants, &mut char_data, ob)
                            .with_choice(&mut job.state.choice)
                            .with_doing(record.then_some(&mut job.doing));
                    finish_character_claim(routines, &input, &mut act_state);
                }
            },
        );

        // Count witnesses.
        for ev in &merged.ended {
            let idx = ev.character.0 as usize;
            if idx < VISIT_DEER as usize {
                if ev.routine == RoutineId::Option(OPT_DRINK) {
                    match ev.ending {
                        Ending::Succeeded => candidate.observations.completed_drinks += 1,
                        Ending::Interrupted => {
                            if candidate.jobs[idx].pre_step == Some("claim and go to water") {
                                candidate
                                    .observations
                                    .interrupted_walking
                                    .push(ev.character.0);
                            } else if candidate.jobs[idx].pre_step == Some("drink") {
                                candidate
                                    .observations
                                    .interrupted_drinking
                                    .push(ev.character.0);
                            }
                        }
                        _ => {}
                    }
                }
            } else if ev.routine == RoutineId::Option(OPT_SEARCH) && ev.ending == Ending::TimedOut {
                candidate.observations.guard_timed_out += 1;
            }
        }

        let mut spot_counts = [0_u32; 3];
        for (spot, _) in candidate.shared.spots.holders() {
            if let Owner::Piece(p) = spot.owner
                && (p as usize) < 3
            {
                spot_counts[p as usize] += 1;
            }
        }
        if spot_counts.iter().any(|&c| c > 1) {
            candidate.observations.crowded_ticks += 1;
        }
        for job in &candidate.jobs {
            let entity = Entity(job.slot);
            let held: Vec<SpotRef> = candidate.shared.spots.held_by(entity).collect();
            let on_drink_routine =
                job.cursor.running_routine() == Some(RoutineId::Option(OPT_DRINK));
            let drinking_or_head_up =
                matches!(job.state.wants.activity(), Some(ACT_DRINK | ACT_HEAD_UP));
            if drinking_or_head_up && held.is_empty() {
                candidate.observations.unheld_drink_ticks += 1;
            }
            if !on_drink_routine && !held.is_empty() {
                candidate.observations.leaked_spot_ticks += 1;
            }
            if record {
                candidate.doing_history[job.slot as usize] = job.doing.clone();
            }
        }
        if record {
            candidate.observations.doings = candidate.doing_history.clone();
        }
        if executor.mode() == ExecutionMode::RayonForced && !cfg!(target_arch = "wasm32") {
            candidate.observations.parallel_jobs += candidate.jobs.len();
        }

        candidate.act_batch.clear();
        for job in &candidate.jobs {
            candidate.shared.cursors[job.slot as usize] = job.cursor.clone();
            candidate
                .act_batch
                .push((job.handle.expect("handle"), job.state));
        }
        edits.push(Edit::replace_batch(&self.act_write, act_batch_ref));
        Ok(())
    }

    /// Pass 3 (Steer + Walk): follow each character's `wants.steering()` cleanly.
    fn walk_pass(
        &self,
        world: &WorldRead<'_>,
        _executor: Executor,
        _tick: u64,
        candidate: &mut VisitCandidate,
        edits: &mut EditWriter<'_, VisitCandidate>,
    ) -> Result<(), RegisteredWorldError> {
        let chars = world.column(&self.walk_read)?;
        candidate.walk_batch.clear();
        for slot in 0..VISIT_CHARACTERS {
            let handle = world.live_at_slot(slot).expect("char").handle();
            let mut state = *chars.at_slot(slot).expect("char");
            let me = thrum_npc::Mover {
                position: state.position,
                velocity: state.velocity,
            };
            let wanted = if let Some(sw) = state.wants.steering() {
                let (v_want, lim) = sw.wanted(me, self.limits, dt());
                lim.apply(state.velocity, v_want)
            } else {
                self.limits.apply(state.velocity, V::ZERO)
            };
            let intent = Intent::new(wanted, state.facing);
            state.velocity = intent.velocity;
            state.facing = intent.facing;
            state.position = state.position + intent.velocity * dt();
            candidate.walk_batch.push((handle, state));
        }
        edits.push(Edit::replace_batch(&self.walk_write, walk_batch_ref));
        Ok(())
    }
}

impl TickGame for VisitScene {
    type Error = RegisteredWorldError;
    type Candidate = VisitCandidate;
    type ParallelOutput = ();

    fn reset_candidate(&self, candidate: &mut VisitCandidate) {
        candidate.shared.clone_from(&self.shared);
        candidate.record = self.record;
        candidate.observations = VisitObservations::default();
    }

    fn reset_parallel_output(&self, (): &mut ()) {}

    fn profile_resources<'a>(&self, candidate: &'a VisitCandidate) -> Option<&'a dyn StateDecode> {
        Some(&candidate.shared)
    }

    fn merge_parallel(
        &self,
        _: SystemId,
        (): &mut (),
        _: &mut VisitCandidate,
        _: u64,
        _: &mut EditWriter<'_, VisitCandidate>,
    ) {
    }

    fn apply(&mut self, _: &WorldRead<'_>, _: u64, candidate: &VisitCandidate) {
        self.shared.clone_from(&candidate.shared);
    }
}

impl HistoryGame for VisitScene {
    type HistoryState = SharedState;
    type HistoryRecord = VisitCommand;
    type TickRequest = VisitCommand;

    fn history_revision(&self) -> u64 {
        0
    }

    fn history_state(&self) -> &SharedState {
        &self.shared
    }

    fn restore_history_state(&mut self, state: &SharedState) {
        self.shared.clone_from(state);
    }

    fn new_history_record(&self) -> VisitCommand {
        VisitCommand::default()
    }

    fn record_history_tick(&self, request: &VisitCommand, record: &mut VisitCommand) {
        *record = *request;
    }

    fn prepare_history_tick(
        &mut self,
        _: &GameRuntime<Self>,
        tick: u64,
        record: &VisitCommand,
    ) -> Result<(), Self::Error> {
        if record.tick != tick {
            return Err(RegisteredWorldError::InvalidHandle);
        }
        self.shared.alarm = record.alarm;
        self.shared.order_search = record.order_search;
        Ok(())
    }
}

fn seed_visit(runtime: &mut GameRuntime<VisitScene>, scene: &mut VisitScene) {
    for i in 0..VISIT_DEER {
        let choice = scene.shared.counter.join(0);
        // Deer 1 (thinks tick 1) starts close to spot 0 -> arrives ~tick 12 and is drinking when
        // alarm sounds at tick 45. Deer 2 and 3 (think ticks 2 and 3) start at x = -18 -> walking
        // to spots 1 and 2 at tick 45. Other deer take turns drinking afterwards.
        let (x, z, thirst, rate) = match i {
            1 => (n(1), n(-4), hundredths(90), hundredths(1)),
            2 => (n(-18), n(0), hundredths(90), hundredths(1)),
            3 => (n(-18), n(4), hundredths(90), hundredths(1)),
            _ => {
                let row = i32::try_from(i).expect("few deer");
                (
                    n(-10 - (row % 3) * 2),
                    n((row - 4) * 3),
                    hundredths(30 + (row % 4) * 5),
                    hundredths(1),
                )
            }
        };
        let mut wants = CharacterWants::default();
        wants.write_activity(Some(ACT_GRAZE));
        let state = CharState {
            position: V::new(x, N::ZERO, z),
            velocity: V::ZERO,
            facing: V::new(N::ONE, N::ZERO, N::ZERO),
            thirst,
            thirst_rate: rate,
            alarmed: false,
            search_ordered: false,
            is_guard: false,
            choice,
            wants,
        };
        runtime
            .seed(StableId(u128::from(i) + 1), |writer| {
                writer.add(state)?;
                Ok(())
            })
            .expect("seed deer");
    }

    let guard_choice = scene.shared.counter.join(0);
    let guard_state = CharState {
        position: v(10, 0, -8),
        velocity: V::ZERO,
        facing: V::new(N::ZERO, N::ZERO, N::ONE),
        thirst: N::ZERO,
        thirst_rate: N::ZERO,
        alarmed: false,
        search_ordered: false,
        is_guard: true,
        choice: guard_choice,
        wants: CharacterWants::default(),
    };
    runtime
        .seed(StableId(u128::from(GUARD_SLOT) + 1), |writer| {
            writer.add(guard_state)?;
            Ok(())
        })
        .expect("seed guard");
}

/// Build the registered runtime, scene and candidate for the reference visit, with passes
/// placed from [`STANDARD_ORDER`].
pub(super) fn setup_visit(record: bool) -> (GameRuntime<VisitScene>, VisitScene, VisitCandidate) {
    // Verify the scene's passes against STANDARD_ORDER!
    let pass_list: Vec<PassEntry> = STANDARD_ORDER
        .iter()
        .filter(|s| matches!(s.pass, Pass::Think | Pass::Act | Pass::Steer | Pass::Walk))
        .map(|s| PassEntry::new(s.pass))
        .collect();
    check_pass_order(&pass_list, &[PassNeed::Choice, PassNeed::Routine])
        .expect("visit passes follow standard order");

    let mut registry = ComponentRegistry::default();
    let char_key = registry
        .register_profile::<CharState>(ComponentSchemaId(1))
        .expect("char schema");

    let write = Access {
        key: AccessKey::Component(char_key),
        mode: AccessMode::Write,
    };
    let rule = |id, after: Vec<SystemId>, callback| {
        RegisteredSystem::new(
            SystemSpec {
                id,
                stage: Stage::Simulate,
                after,
                accesses: vec![write],
            },
            callback,
        )
    };

    let mut runtime = GameRuntime::new_published_with_rule_boundaries(
        WorldEpoch(1),
        VISIT_CHARACTERS as usize,
        registry,
        vec![
            rule(THINK_SYS, vec![], VisitScene::think_pass),
            rule(ACT_SYS, vec![THINK_SYS], VisitScene::act_pass),
            rule(WALK_SYS, vec![ACT_SYS], VisitScene::walk_pass),
        ],
    )
    .expect("visit runtime");

    let mut spots = Spots::new();
    for (i, &owner) in DRINKING.iter().enumerate() {
        let z = (i32::try_from(i).expect("three spots") - 1) * 4;
        spots
            .place(owner, Pose::at(v(4, 0, z)), &[Spot::at(V::ZERO, WATER)])
            .expect("drinking spot");
    }
    let limits = Limits::new(n(3), n(12), N::ONE, dt())
        .expect("limits")
        .with_pace(thrum_npc::Pace::RUN, n(5))
        .expect("run pace");

    let mut scene = VisitScene {
        think_read: runtime.read_permit(THINK_SYS).expect("think read"),
        think_write: runtime.write_permit(THINK_SYS).expect("think write"),
        act_read: runtime.read_permit(ACT_SYS).expect("act read"),
        act_write: runtime.write_permit(ACT_SYS).expect("act write"),
        walk_read: runtime.read_permit(WALK_SYS).expect("walk read"),
        walk_write: runtime.write_permit(WALK_SYS).expect("walk write"),
        shared: SharedState {
            spots,
            cursors: (0..VISIT_CHARACTERS).map(|_| Cursor::new()).collect(),
            counter: ThinkCounter::default(),
            alarm: false,
            order_search: false,
        },
        record,
        deer_routines: build_deer_routines(),
        guard_routines: build_guard_routines(),
        limits,
    };
    seed_visit(&mut runtime, &mut scene);
    let mut candidate = VisitCandidate::default();
    runtime.publish_initial(&mut scene, &mut candidate);
    (runtime, scene, candidate)
}
