//! The reference errand (WP11): 6 porters carrying loads across a custom ladder crossing, a
//! default bridge crossing, and a default-opened gate; an alarm interrupting one porter while
//! carrying and one while crossing; one porter despawned while carrying; a watchman keeping a
//! spot across two routines; a bedded animal whose rest step has a "getting up" exit activity;
//! and an overlay on every porter that glances at a passing walker without stopping work.
//!
//! Passes are built and validated from `thrum_npc::STANDARD_ORDER` with a scene rule tied
//! directly after `Pass::Senses`.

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
    About, ActInput, ActOutbox, ActState, ActivityId, Arg, BaseMover, BodyMover, Cadence,
    CarryCommand, CharacterWants, Choice, ClaimEnded, ClaimTarget, Commitment, Cursor, Curve,
    CustomStepCtx, Doing, Empty, Entity, EntityTarget, GoTarget, HoldRefused, Holds, Limits,
    LookTarget, Mind, Mover, Names, NavGate, NavGateId, NavGateKind, NavLink, NavLinkKind,
    OptionId, Overlay, Owner, Pass, PassNeed, Pose, RouteStatus, Routine, RoutineId, RoutineNames,
    RoutineSet, RuleTie, Scoring, Spot, SpotRef, SpotTag, Spots, Step, StepKind, StepOutcome,
    StepView, ThinkCounter, Why, act_character, act_overlay, build_pass_schedule,
    check_pass_schedule, decide_mover, despawn_character_with_holds, finish_character_hold,
    settle_act_pass_with_holds, steer_body, think_overlay, think_with_routine_and_holds,
    why_and_doing_with_overlay_lines,
};
use thrum_sim3d::Vector3 as V;

use crate::level::{n, v};

/// Number of porters: slots 0..6.
pub const ERRAND_PORTERS: u32 = 6;
/// Watchman slot: 6.
pub const WATCHMAN_SLOT: u32 = 6;
/// Bedded animal slot: 7.
pub const ANIMAL_SLOT: u32 = 7;
/// Walker on another layer: slot 8.
pub const WALKER_SLOT: u32 = 8;
/// Total characters in the errand scene.
pub const ERRAND_CHARACTERS: u32 = 9;
/// Base entity slot for the 6 loads (entities 100..106).
pub const LOAD_BASE: u32 = 100;

const SEED: u64 = 0x4552_5241;
const STORE_TAG: SpotTag = SpotTag::bit(0);
const WATCH_TAG: SpotTag = SpotTag::bit(1);

const LADDER_LINK: NavLinkKind = NavLinkKind(1);
const BRIDGE_LINK: NavLinkKind = NavLinkKind(2);
const PLAIN_GATE: NavGateKind = NavGateKind(1);
const GATE_ID: NavGateId = NavGateId(1);

const SENSES_SYS: SystemId = SystemId(1);
const ALARM_WATCH_SYS: SystemId = SystemId(2);
const THINK_SYS: SystemId = SystemId(3);
const ACT_SYS: SystemId = SystemId(4);
const WALK_SYS: SystemId = SystemId(5);

const OPT_ERRAND: OptionId = OptionId(0);
const OPT_FLEE: OptionId = OptionId(1);
const OPT_POST: OptionId = OptionId(0);
const OPT_OBSERVE: OptionId = OptionId(1);
const OPT_REST: OptionId = OptionId(0);
const OPT_ANIMAL_FLEE: OptionId = OptionId(1);
const OV_GLANCE: OptionId = OptionId(0);
const OV_IGNORE: OptionId = OptionId(1);

const ACT_REST: ActivityId = ActivityId(0);
const ACT_GET_UP: ActivityId = ActivityId(1);
const ACT_CLIMB: ActivityId = ActivityId(2);
const ACT_WATCH: ActivityId = ActivityId(3);
const ACT_FLEE: ActivityId = ActivityId(4);

const ERRAND_ACTIVITIES: &[&str] = &[
    "resting",
    "getting up",
    "climbing ladder",
    "watching",
    "fleeing",
];
const PORTER_OPTIONS: &[&str] = &["Errand", "Flee"];
const WATCHMAN_OPTIONS: &[&str] = &["Post", "Observe"];
const ANIMAL_OPTIONS: &[&str] = &["Rest", "Flee"];
const OVERLAY_OPTIONS: &[&str] = &["Glance", "Ignore"];

const EV_ALARM: u16 = 0;
const EVENTS: &[&str] = &["alarm"];
const LADDER_TICKS: u32 = 20;

pub(super) fn dt() -> N {
    N::ONE / n(10)
}

fn hundredths(value: i32) -> N {
    n(value) / n(100)
}

fn main_mind() -> Mind<'static> {
    Mind {
        cadence: Cadence::every(2).expect("cadence"),
        commitment: Commitment {
            bonus: hundredths(10),
            stay: 6,
        },
        events: EVENTS,
    }
}

fn overlay_mind() -> Mind<'static> {
    Mind {
        cadence: Cadence::every(1).expect("cadence"),
        commitment: Commitment {
            bonus: hundredths(5),
            stay: 1,
        },
        events: &[],
    }
}

fn label_spot(spot: SpotRef) -> String {
    match spot.owner {
        Owner::Piece(0) => format!("store spot {}", spot.index + 1),
        Owner::Piece(1) => "watch post".to_owned(),
        Owner::Piece(p) => format!("spot {}.{}", p, spot.index + 1),
        Owner::Entity(e) => format!("spot on entity {}", e.0),
    }
}

fn label_entity(entity: Entity) -> String {
    if entity.0 >= LOAD_BASE && entity.0 < LOAD_BASE + ERRAND_PORTERS {
        format!("load {}", entity.0 - LOAD_BASE + 1)
    } else if entity.0 == WALKER_SLOT {
        "walker".to_owned()
    } else if entity.0 < ERRAND_PORTERS {
        format!("porter {}", entity.0 + 1)
    } else if entity.0 == WATCHMAN_SLOT {
        "watchman".to_owned()
    } else if entity.0 == ANIMAL_SLOT {
        "animal".to_owned()
    } else {
        format!("entity {}", entity.0)
    }
}

fn label_about(about: &About) -> String {
    match about {
        About::Spot(s) => label_spot(*s),
        About::Entity(e) => label_entity(*e),
        About::Point { order, .. } => format!("waypoint {}", order + 1),
        About::Percept { id, .. } => format!("percept {}", id.0),
        About::Nothing => String::new(),
    }
}

/// Format a character's `Why` + `Doing` + overlay records for `why --trace errand`.
pub fn format_errand_why(
    slot: u32,
    why: Option<&Why>,
    doing: Option<&Doing>,
    ov_why: Option<&Why>,
    ov_doing: Option<&Doing>,
) -> Vec<String> {
    let options = if slot < ERRAND_PORTERS {
        PORTER_OPTIONS
    } else if slot == WATCHMAN_SLOT {
        WATCHMAN_OPTIONS
    } else {
        ANIMAL_OPTIONS
    };
    let main_names = Names {
        options,
        about: &label_about,
    };
    let ov_names = Names {
        options: OVERLAY_OPTIONS,
        about: &label_about,
    };
    let rnames = RoutineNames {
        activities: ERRAND_ACTIVITIES,
        fail_reasons: &[],
        spot: &label_spot,
        entity: &label_entity,
    };
    why_and_doing_with_overlay_lines(
        (why, doing, &main_names, &rnames),
        (ov_why, ov_doing, &ov_names, &rnames),
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct ClimbState {
    ticks: u32,
}

impl StateEncode for ClimbState {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.ticks.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for ClimbState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            ticks: u32::decode(reader)?,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct ClimbMove {
    pub next_pos: Option<V>,
}

fn climb_ladder_step(
    ctx: &mut CustomStepCtx<'_, (), ClimbMove, Empty, ()>,
    state: &mut ClimbState,
    _ticks: u64,
) -> StepOutcome {
    if state.ticks >= LADDER_TICKS {
        // Already placed at link.end on the previous tick while moved by the game;
        // hand control back to the engine walk on this tick without writing a second position.
        return StepOutcome::Succeeded;
    }
    state.ticks += 1;
    let link = ctx.view().link;
    ctx.set_activity(ACT_CLIMB);
    if let Some(link) = link {
        let t = n(state.ticks.cast_signed()) / n(LADDER_TICKS.cast_signed());
        let pos = link.start + (link.end - link.start) * t;
        ctx.character_data.next_pos = Some(pos);
    }
    StepOutcome::Running
}

fn porter_load(view: &StepView<'_, (), Empty>) -> Option<Entity> {
    let slot = view.character.0;
    (slot < ERRAND_PORTERS).then_some(Entity(LOAD_BASE + slot))
}

fn build_porter_routines() -> RoutineSet<(), ClimbMove, ClimbState, Empty, ()> {
    let mut set = RoutineSet::new();
    set.declare(Routine::for_crossing(
        LADDER_LINK,
        "Climb ladder",
        vec![
            Step::new(
                "climb ladder",
                StepKind::Custom {
                    run: climb_ladder_step,
                    end: None,
                },
            )
            .moving_body(),
        ],
    ))
    .expect("ladder crossing");

    set.declare(Routine::for_option(
        OPT_ERRAND,
        "Errand",
        vec![
            Step::new(
                "claim store spot",
                StepKind::ClaimSpot {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(STORE_TAG),
                        radius: n(100),
                        least: N::ZERO,
                        owner: None,
                        refuse: None,
                    },
                    keep: false,
                },
            ),
            Step::new(
                "pick up load",
                StepKind::PickUp {
                    target: EntityTarget::Asked(porter_load),
                    arrival: hundredths(50),
                    pace: None,
                    filter: None,
                },
            ),
            Step::new(
                "carry to store",
                StepKind::GoTo {
                    target: GoTarget::HeldSpot,
                    arrival: hundredths(50),
                    pace: None,
                    filter: None,
                    succeed_when_gone: false,
                },
            ),
            Step::new("put down load", StepKind::PutDown { at_held_spot: true }),
            Step::new(
                "finish errand",
                StepKind::Wait {
                    duration: Arg::Value(50),
                },
            ),
        ],
    ))
    .expect("errand routine");

    set.declare(Routine::for_option(
        OPT_FLEE,
        "Flee",
        vec![
            Step::new(
                "flee to safety",
                StepKind::GoTo {
                    target: GoTarget::Point(v(-12, 0, 0)),
                    arrival: n(1),
                    pace: None,
                    filter: None,
                    succeed_when_gone: false,
                },
            ),
            Step::new(
                "shelter",
                StepKind::ActivityFor {
                    activity: Arg::Value(ACT_FLEE),
                    duration: Arg::Value(100),
                },
            ),
        ],
    ))
    .expect("flee routine");

    set
}

fn build_watchman_routines() -> RoutineSet<(), ClimbMove, ClimbState, Empty, ()> {
    let mut set = RoutineSet::new();
    set.declare(Routine::for_option(
        OPT_POST,
        "Post",
        vec![
            Step::new(
                "claim watch post",
                StepKind::ClaimAndGo {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(WATCH_TAG),
                        radius: n(40),
                        least: N::ZERO,
                        owner: None,
                        refuse: None,
                    },
                    arrival: hundredths(50),
                    pace: None,
                    filter: None,
                    keep: true,
                },
            ),
            Step::new(
                "stand post",
                StepKind::ActivityFor {
                    activity: Arg::Value(ACT_WATCH),
                    duration: Arg::Value(15),
                },
            ),
        ],
    ))
    .expect("post routine");

    set.declare(Routine::for_option(
        OPT_OBSERVE,
        "Observe",
        vec![Step::new(
            "observe yard",
            StepKind::ActivityFor {
                activity: Arg::Value(ACT_WATCH),
                duration: Arg::Value(200),
            },
        )],
    ))
    .expect("observe routine");
    set
}

fn build_animal_routines() -> RoutineSet<(), ClimbMove, ClimbState, Empty, ()> {
    let mut set = RoutineSet::new();
    set.declare(Routine::for_option(
        OPT_REST,
        "Rest",
        vec![
            Step::new(
                "rest",
                StepKind::ActivityFor {
                    activity: Arg::Value(ACT_REST),
                    duration: Arg::Value(200),
                },
            )
            .with_exit(ACT_GET_UP, 14),
        ],
    ))
    .expect("rest routine");

    set.declare(Routine::for_option(
        OPT_ANIMAL_FLEE,
        "Flee",
        vec![Step::new(
            "bolt away",
            StepKind::GoTo {
                target: GoTarget::Point(v(-20, 0, -6)),
                arrival: n(1),
                pace: None,
                filter: None,
                succeed_when_gone: false,
            },
        )],
    ))
    .expect("animal flee routine");
    set
}

fn build_overlay_routines() -> RoutineSet<(), ClimbMove, ClimbState, Empty, ()> {
    let mut set = RoutineSet::new();
    set.declare_overlay(Routine::for_option(
        OV_GLANCE,
        "Glance",
        vec![Step::new(
            "glance at walker",
            StepKind::Look {
                target: Arg::Value(LookTarget::Entity(Entity(WALKER_SLOT))),
                duration: Some(Arg::Value(6)),
            },
        )],
    ))
    .expect("glance overlay");

    set.declare_overlay(Routine::for_option(
        OV_IGNORE,
        "Ignore",
        vec![Step::new(
            "keep working",
            StepKind::Wait {
                duration: Arg::Value(4),
            },
        )],
    ))
    .expect("ignore overlay");
    set
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct ErrandCommand {
    pub tick: u64,
    pub alarm: bool,
    pub despawn_porter_2: bool,
    pub walker_nudge: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct CharState {
    position: V,
    velocity: V,
    facing: V,
    alive: bool,
    alarmed: bool,
    crossed_link: bool,
    watch_phase: u8,
    choice: Choice,
    wants: CharacterWants,
}

impl StateEncode for CharState {
    fn encode(&self, digest: &mut Digest<'_>) {
        [self.position.x, self.position.y, self.position.z].encode(digest);
        [self.velocity.x, self.velocity.y, self.velocity.z].encode(digest);
        [self.facing.x, self.facing.y, self.facing.z].encode(digest);
        self.alive.encode(digest);
        self.alarmed.encode(digest);
        self.crossed_link.encode(digest);
        (self.watch_phase != 0).encode(digest);
        self.choice.encode(digest);
        self.wants.encode(digest);
    }
    fn is_finite(&self) -> bool {
        [self.position.x, self.position.y, self.position.z].is_finite()
            && [self.velocity.x, self.velocity.y, self.velocity.z].is_finite()
            && [self.facing.x, self.facing.y, self.facing.z].is_finite()
            && self.choice.is_finite()
            && self.wants.is_finite()
    }
}

impl StateDecode for CharState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let [px, py, pz] = <[N; 3]>::decode(reader)?;
        let [vx, vy, vz] = <[N; 3]>::decode(reader)?;
        let [fx, fy, fz] = <[N; 3]>::decode(reader)?;
        let alive = bool::decode(reader)?;
        let alarmed = bool::decode(reader)?;
        let crossed_link = bool::decode(reader)?;
        let watch_phase = u8::from(bool::decode(reader)?);
        let choice = Choice::decode(reader)?;
        let wants = CharacterWants::decode(reader)?;
        Ok(Self {
            position: V::new(px, py, pz),
            velocity: V::new(vx, vy, vz),
            facing: V::new(fx, fy, fz),
            alive,
            alarmed,
            crossed_link,
            watch_phase,
            choice,
            wants,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
struct LoadState {
    entity: Entity,
    place: V,
    exists: bool,
}

impl StateEncode for LoadState {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.entity.0.encode(digest);
        [self.place.x, self.place.y, self.place.z].encode(digest);
        self.exists.encode(digest);
    }
    fn is_finite(&self) -> bool {
        [self.place.x, self.place.y, self.place.z].is_finite()
    }
}

impl StateDecode for LoadState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let entity = Entity(u32::decode(reader)?);
        let [x, y, z] = <[N; 3]>::decode(reader)?;
        let exists = bool::decode(reader)?;
        Ok(Self {
            entity,
            place: V::new(x, y, z),
            exists,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct CmdFlags {
    alarm: bool,
    despawn_porter_2: bool,
    walker_nudge: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct SharedState {
    spots: Spots,
    holds: Holds,
    cursors: Vec<Cursor<ClimbState, Empty>>,
    overlays: Vec<Option<Overlay<ClimbState, Empty>>>,
    loads: Vec<LoadState>,
    counter: ThinkCounter,
    ov_counter: ThinkCounter,
    gate_open: bool,
    alarm_active: bool,
    cmd: CmdFlags,
    sense_saw_walker: [bool; ERRAND_PORTERS as usize],
}

impl StateEncode for SharedState {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.spots.encode(digest);
        self.holds.encode(digest);
        (self.cursors.len() as u64).encode(digest);
        for c in &self.cursors {
            c.encode(digest);
        }
        (self.overlays.len() as u64).encode(digest);
        for o in &self.overlays {
            match o {
                Some(ov) => {
                    true.encode(digest);
                    ov.encode(digest);
                }
                None => false.encode(digest),
            }
        }
        (self.loads.len() as u64).encode(digest);
        for l in &self.loads {
            l.encode(digest);
        }
        self.counter.encode(digest);
        self.ov_counter.encode(digest);
        self.gate_open.encode(digest);
        self.alarm_active.encode(digest);
        self.cmd.alarm.encode(digest);
        self.cmd.despawn_porter_2.encode(digest);
        self.cmd.walker_nudge.encode(digest);
        for &b in &self.sense_saw_walker {
            b.encode(digest);
        }
    }
}

impl StateDecode for SharedState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let spots = Spots::decode(reader)?;
        let holds = Holds::decode(reader)?;
        let clen = usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
        let mut cursors = Vec::with_capacity(clen);
        for _ in 0..clen {
            cursors.push(Cursor::decode(reader)?);
        }
        let olen = usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
        let mut overlays = Vec::with_capacity(olen);
        for _ in 0..olen {
            overlays.push(if bool::decode(reader)? {
                Some(Overlay::decode(reader)?)
            } else {
                None
            });
        }
        let llen = usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
        let mut loads = Vec::with_capacity(llen);
        for _ in 0..llen {
            loads.push(LoadState::decode(reader)?);
        }
        let counter = ThinkCounter::decode(reader)?;
        let ov_counter = ThinkCounter::decode(reader)?;
        let gate_open = bool::decode(reader)?;
        let alarm_active = bool::decode(reader)?;
        let cmd = CmdFlags {
            alarm: bool::decode(reader)?,
            despawn_porter_2: bool::decode(reader)?,
            walker_nudge: bool::decode(reader)?,
        };
        let mut sense_saw_walker = [false; ERRAND_PORTERS as usize];
        for slot in &mut sense_saw_walker {
            *slot = bool::decode(reader)?;
        }
        Ok(Self {
            spots,
            holds,
            cursors,
            overlays,
            loads,
            counter,
            ov_counter,
            gate_open,
            alarm_active,
            cmd,
            sense_saw_walker,
        })
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PorterWitnessFlags {
    /// Whether porter 1 was interrupted while carrying.
    pub porter1_interrupted_carrying: bool,
    /// Whether porter 0 was interrupted while on the ladder crossing.
    pub porter0_interrupted_on_crossing: bool,
    /// Whether porter 0 finished its ladder crossing before flee began.
    pub porter0_finished_crossing_before_flee: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct WatchObsFlags {
    pub despawned_load_missing: bool,
    pub watchman_holds_spot: bool,
    pub watchman_in_observe: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct ErrandObservations {
    pub two_carrier_ticks: u64,
    pub missing_load_ticks: u64,
    pub intent_for_game_moved_ticks: u64,
    pub porter_flags: PorterWitnessFlags,
    pub porter1_held_after_interrupt_ticks: u64,
    pub watch_flags: WatchObsFlags,
    pub animal_in_exit: bool,
    pub animal_pos: Option<V>,
    pub alarm_tick: bool,
    pub overlay_glanced_while_main_ran: u64,
    pub main_ended_by_overlay: u64,
    pub default_crossing_ticks: u64,
    pub gate_opened_events: u64,
    pub parallel_jobs: u64,
    pub whys: Vec<Why>,
    pub doings: Vec<Doing>,
    pub ov_whys: Vec<Why>,
    pub ov_doings: Vec<Doing>,
}

struct CharJob {
    handle: Handle,
    slot: u32,
    state: CharState,
    cursor: Cursor<ClimbState, Empty>,
    overlay: Option<Overlay<ClimbState, Empty>>,
    outbox: ActOutbox<()>,
    why: Why,
    doing: Doing,
    ov_why: Why,
    ov_doing: Doing,
    scored: bool,
    ov_scored: bool,
    climb_move: ClimbMove,
}

#[derive(Default)]
pub(super) struct ErrandCandidate {
    shared: SharedState,
    record: bool,
    jobs: Vec<CharJob>,
    default_crossings: Vec<(u32, NavLink)>,
    game_moved_slots: [bool; ERRAND_CHARACTERS as usize],
    senses_batch: Vec<(Handle, CharState)>,
    alarm_batch: Vec<(Handle, CharState)>,
    think_batch: Vec<(Handle, CharState)>,
    act_batch: Vec<(Handle, CharState)>,
    walk_batch: Vec<(Handle, CharState)>,
    pub observations: ErrandObservations,
}

fn senses_batch_ref(c: &ErrandCandidate) -> &dyn Any {
    &c.senses_batch
}

fn alarm_batch_ref(c: &ErrandCandidate) -> &dyn Any {
    &c.alarm_batch
}

fn think_batch_ref(c: &ErrandCandidate) -> &dyn Any {
    &c.think_batch
}

fn act_batch_ref(c: &ErrandCandidate) -> &dyn Any {
    &c.act_batch
}

fn walk_batch_ref(c: &ErrandCandidate) -> &dyn Any {
    &c.walk_batch
}

pub(super) struct ErrandScene {
    senses_read: ReadPermit<CharState>,
    senses_write: WritePermit<CharState>,
    alarm_read: ReadPermit<CharState>,
    alarm_write: WritePermit<CharState>,
    think_read: ReadPermit<CharState>,
    think_write: WritePermit<CharState>,
    act_read: ReadPermit<CharState>,
    act_write: WritePermit<CharState>,
    walk_read: ReadPermit<CharState>,
    walk_write: WritePermit<CharState>,
    shared: SharedState,
    record: bool,
    porter_routines: RoutineSet<(), ClimbMove, ClimbState, Empty, ()>,
    watchman_routines: RoutineSet<(), ClimbMove, ClimbState, Empty, ()>,
    animal_routines: RoutineSet<(), ClimbMove, ClimbState, Empty, ()>,
    overlay_routines: RoutineSet<(), ClimbMove, ClimbState, Empty, ()>,
    limits: Limits,
}

impl ErrandScene {
    pub(super) fn shared(&self) -> &SharedState {
        &self.shared
    }

    fn senses_pass(
        &self,
        world: &WorldRead<'_>,
        _executor: Executor,
        tick: u64,
        candidate: &mut ErrandCandidate,
        edits: &mut EditWriter<'_, ErrandCandidate>,
    ) -> Result<(), RegisteredWorldError> {
        let col = world.column(&self.senses_read)?;
        let mut chars: Vec<(Handle, u32, CharState)> = (0..ERRAND_CHARACTERS)
            .map(|slot| {
                let h = world.live_at_slot(slot).expect("char").handle();
                (h, slot, *col.at_slot(slot).expect("char"))
            })
            .collect();

        // Move the walker along x = 4, z = -4 -> 14.
        let nudge = if candidate.shared.cmd.walker_nudge {
            n(2)
        } else {
            N::ZERO
        };
        if (10..=90).contains(&tick) {
            let walker = &mut chars[WALKER_SLOT as usize].2;
            walker.position = V::new(n(4) + nudge, N::ZERO, walker.position.z + hundredths(22));
        }
        let walker_pos = chars[WALKER_SLOT as usize].2.position;

        for (i, (_, _, p)) in chars.iter().enumerate().take(ERRAND_PORTERS as usize) {
            candidate.shared.sense_saw_walker[i] =
                p.alive && (p.position - walker_pos).length() <= n(5);
        }

        candidate.senses_batch.clear();
        for (h, _, cs) in chars {
            candidate.senses_batch.push((h, cs));
        }
        edits.push(Edit::replace_batch(&self.senses_write, senses_batch_ref));
        Ok(())
    }

    /// Scene rule tied directly after `Pass::Senses`: delivers the alarm event and watchman phase.
    fn alarm_watch_rule(
        &self,
        world: &WorldRead<'_>,
        _executor: Executor,
        tick: u64,
        candidate: &mut ErrandCandidate,
        edits: &mut EditWriter<'_, ErrandCandidate>,
    ) -> Result<(), RegisteredWorldError> {
        let col = world.column(&self.alarm_read)?;
        let mut chars: Vec<(Handle, u32, CharState)> = (0..ERRAND_CHARACTERS)
            .map(|slot| {
                let h = world.live_at_slot(slot).expect("char").handle();
                (h, slot, *col.at_slot(slot).expect("char"))
            })
            .collect();

        if candidate.shared.cmd.alarm {
            candidate.shared.alarm_active = true;
            candidate.observations.alarm_tick = true;
            for &slot in &[0_usize, 1, ANIMAL_SLOT as usize] {
                if chars[slot].2.alive {
                    chars[slot].2.alarmed = true;
                    chars[slot].2.choice.think_now(EV_ALARM);
                }
            }
        }
        if tick >= 30 && chars[WATCHMAN_SLOT as usize].2.watch_phase == 0 {
            chars[WATCHMAN_SLOT as usize].2.watch_phase = 1;
            chars[WATCHMAN_SLOT as usize].2.choice.think_now(EV_ALARM);
        }

        candidate.alarm_batch.clear();
        for (h, _, cs) in chars {
            candidate.alarm_batch.push((h, cs));
        }
        edits.push(Edit::replace_batch(&self.alarm_write, alarm_batch_ref));
        Ok(())
    }

    fn think_pass(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        tick: u64,
        candidate: &mut ErrandCandidate,
        edits: &mut EditWriter<'_, ErrandCandidate>,
    ) -> Result<(), RegisteredWorldError> {
        if executor.mode() == ExecutionMode::RayonForced {
            candidate.observations.parallel_jobs += 1;
        }
        let col = world.column(&self.think_read)?;
        candidate.jobs.clear();
        for slot in 0..ERRAND_CHARACTERS {
            let handle = world.live_at_slot(slot).expect("char").handle();
            let state = *col.at_slot(slot).expect("char");
            let cursor = candidate.shared.cursors[slot as usize].clone();
            let overlay = candidate.shared.overlays[slot as usize].clone();
            candidate.jobs.push(CharJob {
                handle,
                slot,
                state,
                cursor,
                overlay,
                outbox: ActOutbox::default(),
                why: Why::default(),
                doing: Doing::default(),
                ov_why: Why::default(),
                ov_doing: Doing::default(),
                scored: false,
                ov_scored: false,
                climb_move: ClimbMove::default(),
            });
        }

        let holds = &candidate.shared.holds;
        let saw_walker = candidate.shared.sense_saw_walker;
        let mind = main_mind();
        let ov_mind = overlay_mind();
        let record = candidate.record;

        executor.for_each_query_row(&mut candidate.jobs, |job| {
            if !job.state.alive || job.slot == WALKER_SLOT {
                return;
            }
            let entity = Entity(job.slot);
            let mut scoring = Scoring::default();
            let alarmed = job.state.alarmed;
            let phase_two = job.state.watch_phase != 0;
            let slot = job.slot;

            job.scored = think_with_routine_and_holds(
                entity,
                (&mut job.state.choice, &mut job.cursor),
                Some(holds),
                tick,
                &mind,
                &mut scoring,
                |_, s| {
                    if slot < ERRAND_PORTERS {
                        let errand_val = if alarmed {
                            hundredths(20)
                        } else {
                            hundredths(80)
                        };
                        let flee_val = if alarmed {
                            hundredths(95)
                        } else {
                            hundredths(10)
                        };
                        let _ = s.score(OPT_ERRAND).by("duty", errand_val, Curve::plain());
                        let _ = s.score(OPT_FLEE).by("alarm", flee_val, Curve::plain());
                    } else if slot == WATCHMAN_SLOT {
                        let post_val = if phase_two {
                            hundredths(20)
                        } else {
                            hundredths(90)
                        };
                        let obs_val = if phase_two {
                            hundredths(90)
                        } else {
                            hundredths(20)
                        };
                        let _ = s.score(OPT_POST).by("post", post_val, Curve::plain());
                        let _ = s.score(OPT_OBSERVE).by("observe", obs_val, Curve::plain());
                    } else if slot == ANIMAL_SLOT {
                        let rest_val = if alarmed {
                            hundredths(10)
                        } else {
                            hundredths(90)
                        };
                        let flee_val = if alarmed {
                            hundredths(95)
                        } else {
                            hundredths(10)
                        };
                        let _ = s.score(OPT_REST).by("tired", rest_val, Curve::plain());
                        let _ = s
                            .score(OPT_ANIMAL_FLEE)
                            .by("alarm", flee_val, Curve::plain());
                    }
                },
                record.then_some(&mut job.why),
            );

            if let Some(ov) = job.overlay.as_mut() {
                let near = saw_walker[slot as usize];
                let mut ov_scoring = Scoring::default();
                job.ov_scored = think_overlay(
                    entity,
                    ov,
                    tick,
                    &ov_mind,
                    &mut ov_scoring,
                    |_, s| {
                        let glance_val = if near { hundredths(95) } else { hundredths(5) };
                        let ignore_val = if near { hundredths(10) } else { hundredths(80) };
                        let _ = s
                            .score(OV_GLANCE)
                            .about(About::Entity(Entity(WALKER_SLOT)))
                            .by("walker near", glance_val, Curve::plain());
                        let _ = s.score(OV_IGNORE).by("focus", ignore_val, Curve::plain());
                    },
                    record.then_some(&mut job.ov_why),
                );
            }
        });

        candidate.think_batch.clear();
        for job in &candidate.jobs {
            candidate.shared.cursors[job.slot as usize] = job.cursor.clone();
            candidate.shared.overlays[job.slot as usize] = job.overlay.clone();
            if record {
                if job.scored {
                    candidate.observations.whys.push(job.why.clone());
                }
                if job.ov_scored {
                    candidate.observations.ov_whys.push(job.ov_why.clone());
                }
            }
            candidate.think_batch.push((job.handle, job.state));
        }
        edits.push(Edit::replace_batch(&self.think_write, think_batch_ref));
        Ok(())
    }

    fn act_pass(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        tick: u64,
        candidate: &mut ErrandCandidate,
        edits: &mut EditWriter<'_, ErrandCandidate>,
    ) -> Result<(), RegisteredWorldError> {
        let col = world.column(&self.act_read)?;
        candidate.jobs.clear();
        candidate.default_crossings.clear();
        for slot in 0..ERRAND_CHARACTERS {
            let handle = world.live_at_slot(slot).expect("char").handle();
            let state = *col.at_slot(slot).expect("char");
            let cursor = candidate.shared.cursors[slot as usize].clone();
            let overlay = candidate.shared.overlays[slot as usize].clone();
            candidate.jobs.push(CharJob {
                handle,
                slot,
                state,
                cursor,
                overlay,
                outbox: ActOutbox::default(),
                why: Why::default(),
                doing: Doing::default(),
                ov_why: Why::default(),
                ov_doing: Doing::default(),
                scored: false,
                ov_scored: false,
                climb_move: ClimbMove::default(),
            });
        }

        let spots_snap = candidate.shared.spots.clone();
        let holds_snap = candidate.shared.holds.clone();
        let loads_snap = candidate.shared.loads.clone();
        let gate_open = candidate.shared.gate_open;
        let despawn_p2 = candidate.shared.cmd.despawn_porter_2;
        let record = candidate.record;
        let porter_routines = &self.porter_routines;
        let watchman_routines = &self.watchman_routines;
        let animal_routines = &self.animal_routines;
        let overlay_routines = &self.overlay_routines;

        let char_places: Vec<Option<V>> = candidate
            .jobs
            .iter()
            .map(|j| j.state.alive.then_some(j.state.position))
            .collect();
        let entity_place = |e: Entity| -> Option<V> {
            if e.0 >= LOAD_BASE {
                let idx = (e.0 - LOAD_BASE) as usize;
                loads_snap.get(idx).filter(|l| l.exists).map(|l| l.place)
            } else {
                char_places.get(e.0 as usize).copied().flatten()
            }
        };

        // Phase 1: parallel act_character + act_overlay.
        executor.for_each_query_row(&mut candidate.jobs, |job| {
            if !job.state.alive || job.slot == WALKER_SLOT {
                return;
            }
            if despawn_p2 && job.slot == 2 {
                return;
            }
            let entity = Entity(job.slot);
            let route_status = route_status_for(job.slot, &job.state, gate_open);
            let routines = if job.slot < ERRAND_PORTERS {
                porter_routines
            } else if job.slot == WATCHMAN_SLOT {
                watchman_routines
            } else {
                animal_routines
            };

            let inp = ActInput {
                character: entity,
                position: job.state.position,
                tick,
                dt: dt(),
                seed: SEED,
                route_status,
                spots: &spots_snap,
                world: &(),
                entity_place: &entity_place,
            };
            let mut st = ActState::new(
                &mut job.cursor,
                &mut job.state.wants,
                &mut job.climb_move,
                &mut job.outbox,
            )
            .with_choice(&mut job.state.choice)
            .with_holds(&holds_snap)
            .with_doing(record.then_some(&mut job.doing));
            act_character(routines, &inp, &mut st);

            if job.slot < ERRAND_PORTERS && job.state.position.x >= n(12) {
                job.state.crossed_link = true;
            }

            if let Some(ov) = job.overlay.as_mut() {
                let mut dummy_move = ClimbMove::default();
                act_overlay(
                    overlay_routines,
                    &inp,
                    ov,
                    &mut job.state.wants,
                    (
                        &mut dummy_move,
                        &mut job.outbox,
                        record.then_some(&mut job.ov_doing),
                    ),
                );
            }
        });

        for (i, job) in candidate.jobs.iter().enumerate() {
            if i < ERRAND_PORTERS as usize
                && job.state.alive
                && job.state.wants.overlay.look.is_some()
                && job.cursor.is_running()
            {
                candidate.observations.overlay_glanced_while_main_ran += 1;
            }
        }

        self.settle_and_apply_act(
            tick,
            despawn_p2,
            record,
            &spots_snap,
            &holds_snap,
            &entity_place,
            candidate,
        );
        edits.push(Edit::replace_batch(&self.act_write, act_batch_ref));
        Ok(())
    }

    fn settle_and_apply_act(
        &self,
        tick: u64,
        despawn_p2: bool,
        record: bool,
        spots_snap: &Spots,
        holds_snap: &Holds,
        entity_place: &dyn Fn(Entity) -> Option<V>,
        candidate: &mut ErrandCandidate,
    ) {
        let porter_routines = &self.porter_routines;
        let watchman_routines = &self.watchman_routines;
        let animal_routines = &self.animal_routines;

        let mut merged = ActOutbox::default();
        for job in &mut candidate.jobs {
            merged.append(&mut job.outbox);
        }

        if despawn_p2 && candidate.jobs[2].state.alive {
            let job = &mut candidate.jobs[2];
            let inp = ActInput {
                character: Entity(2),
                position: job.state.position,
                tick,
                dt: dt(),
                seed: SEED,
                route_status: RouteStatus::None,
                spots: spots_snap,
                world: &(),
                entity_place,
            };
            let mut st = ActState::new(
                &mut job.cursor,
                &mut job.state.wants,
                &mut job.climb_move,
                &mut merged,
            )
            .with_choice(&mut job.state.choice)
            .with_holds(holds_snap);
            despawn_character_with_holds(
                porter_routines,
                &inp,
                &mut candidate.shared.spots,
                &mut candidate.shared.holds,
                &mut st,
            );
            job.state.alive = false;
        }

        let mut claim_ended: Vec<ClaimEnded> = Vec::new();
        let mut hold_refused: Vec<HoldRefused> = Vec::new();
        let spots = &mut candidate.shared.spots;
        let holds = &mut candidate.shared.holds;
        let jobs = &mut candidate.jobs;
        settle_act_pass_with_holds(
            porter_routines,
            spots,
            holds,
            &mut merged,
            &mut claim_ended,
            &mut hold_refused,
            |_, _, _, _, _| {},
            |sp, h, ob| {
                for job in jobs.iter_mut() {
                    if !job.state.alive || job.slot == WALKER_SLOT {
                        continue;
                    }
                    let routines = if job.slot < ERRAND_PORTERS {
                        porter_routines
                    } else if job.slot == WATCHMAN_SLOT {
                        watchman_routines
                    } else {
                        animal_routines
                    };
                    let inp = ActInput {
                        character: Entity(job.slot),
                        position: job.state.position,
                        tick,
                        dt: dt(),
                        seed: SEED,
                        route_status: RouteStatus::None,
                        spots: sp,
                        world: &(),
                        entity_place,
                    };
                    let mut st = ActState::new(
                        &mut job.cursor,
                        &mut job.state.wants,
                        &mut job.climb_move,
                        ob,
                    )
                    .with_choice(&mut job.state.choice)
                    .with_holds(h)
                    .with_doing(record.then_some(&mut job.doing));
                    finish_character_hold(routines, &inp, &mut st);
                }
            },
        );

        for cmd in &merged.carry_commands {
            if let CarryCommand::PutDown { thing, place, .. } = *cmd {
                let idx = (thing.0 - LOAD_BASE) as usize;
                if let Some(load) = candidate.shared.loads.get_mut(idx) {
                    load.place = place;
                    load.exists = true;
                }
            }
        }

        for req in &merged.open_gates {
            if req.gate == GATE_ID && !candidate.shared.gate_open {
                candidate.shared.gate_open = true;
                candidate.observations.gate_opened_events += 1;
            }
        }

        for req in &merged.default_crossings {
            candidate
                .default_crossings
                .push((req.character.0, req.link));
            candidate.observations.default_crossing_ticks += 1;
        }

        // Apply custom ladder climb position right before walk pass so walk pass sees it.
        candidate.act_batch.clear();
        candidate.game_moved_slots = [false; ERRAND_CHARACTERS as usize];
        for job in &mut candidate.jobs {
            if let Some(pos) = job.climb_move.next_pos.take() {
                job.state.position = pos;
                job.state.velocity = V::ZERO;
                candidate.game_moved_slots[job.slot as usize] = true;
                if job.state.position.x >= n(12) {
                    job.state.crossed_link = true;
                }
            }
            candidate.shared.cursors[job.slot as usize].clone_from(&job.cursor);
            candidate.shared.overlays[job.slot as usize].clone_from(&job.overlay);
            if record && job.slot != WALKER_SLOT && job.state.alive {
                candidate.observations.doings.push(job.doing.clone());
                if job.overlay.is_some() {
                    candidate.observations.ov_doings.push(job.ov_doing.clone());
                }
            }
            candidate.act_batch.push((job.handle, job.state));
        }
    }

    fn walk_pass(
        &self,
        world: &WorldRead<'_>,
        _executor: Executor,
        _tick: u64,
        candidate: &mut ErrandCandidate,
        edits: &mut EditWriter<'_, ErrandCandidate>,
    ) -> Result<(), RegisteredWorldError> {
        let col = world.column(&self.walk_read)?;
        let mut chars: Vec<(Handle, u32, CharState)> = (0..ERRAND_CHARACTERS)
            .map(|slot| {
                let h = world.live_at_slot(slot).expect("char").handle();
                (h, slot, *col.at_slot(slot).expect("char"))
            })
            .collect();

        let holds = &candidate.shared.holds;

        for (_, slot, cs) in &mut chars {
            if !cs.alive || *slot == WALKER_SLOT {
                continue;
            }
            let entity = Entity(*slot);
            let mover = decide_mover(
                BaseMover::EngineWalk,
                cs.wants.steering(),
                holds.body_held_by(entity),
            );
            let steer_out = steer_body(
                mover,
                Mover {
                    position: cs.position,
                    velocity: cs.velocity,
                },
                cs.facing,
                cs.wants.steering(),
                self.limits,
                dt(),
            );
            if (mover == BodyMover::Game || candidate.game_moved_slots[*slot as usize])
                && steer_out.is_some()
            {
                candidate.observations.intent_for_game_moved_ticks += 1;
            }

            if mover.is_engine_walk() {
                if let Some(intent) = steer_out.walk_intent() {
                    cs.velocity = intent.velocity;
                    cs.facing = intent.facing;
                    cs.position = cs.position + intent.velocity * dt();
                } else {
                    cs.velocity = V::ZERO;
                }
            } else if let Some(&(_, link)) = candidate
                .default_crossings
                .iter()
                .find(|&&(s, _)| s == *slot)
            {
                let to_end = link.end - cs.position;
                let dist = to_end.length();
                let step = n(2) * dt();
                if dist <= step {
                    cs.position = link.end;
                    cs.crossed_link = true;
                } else {
                    cs.position = cs.position + (to_end / dist) * step;
                }
                cs.velocity = V::ZERO;
            }

            if let Some(thing) = holds.carried_by(entity) {
                let idx = (thing.0 - LOAD_BASE) as usize;
                if let Some(load) = candidate.shared.loads.get_mut(idx) {
                    load.place = cs.position;
                }
            }
        }

        // Per-tick invariant checks.
        for i in 0..(ERRAND_PORTERS as usize) {
            let load_entity = Entity(LOAD_BASE + u32::try_from(i).expect("porter index"));
            let carrier_count = holds
                .entries()
                .iter()
                .filter(|e| e.target == load_entity)
                .count();
            if carrier_count > 1 {
                candidate.observations.two_carrier_ticks += 1;
            }
            if carrier_count == 0 && !candidate.shared.loads[i].exists {
                candidate.observations.missing_load_ticks += 1;
            }
        }
        if !chars[2].2.alive && !candidate.shared.loads[2].exists {
            candidate.observations.watch_flags.despawned_load_missing = true;
        }
        if chars[1].2.alarmed && holds.carry_entry_by(Entity(1)).is_some() {
            candidate.observations.porter1_held_after_interrupt_ticks += 1;
        }
        if candidate.shared.cmd.alarm && holds.carry_entry_by(Entity(1)).is_none() {
            candidate
                .observations
                .porter_flags
                .porter1_interrupted_carrying = true;
        }
        if candidate.shared.cmd.alarm && candidate.shared.cursors[0].step_holding_choice {
            candidate
                .observations
                .porter_flags
                .porter0_interrupted_on_crossing = true;
        }
        if chars[0].2.alarmed
            && chars[0].2.crossed_link
            && candidate.shared.cursors[0].running_routine() == Some(RoutineId::Option(OPT_FLEE))
        {
            candidate
                .observations
                .porter_flags
                .porter0_finished_crossing_before_flee = true;
        }

        let watch_spot = SpotRef {
            owner: Owner::Piece(1),
            index: 0,
        };
        candidate.observations.watch_flags.watchman_holds_spot =
            candidate.shared.spots.holder(watch_spot) == Some(Entity(WATCHMAN_SLOT));
        candidate.observations.watch_flags.watchman_in_observe =
            candidate.shared.cursors[WATCHMAN_SLOT as usize].running_routine()
                == Some(RoutineId::Option(OPT_OBSERVE));

        candidate.observations.animal_in_exit = candidate.shared.cursors[ANIMAL_SLOT as usize]
            .exit
            .is_some();
        candidate.observations.animal_pos = Some(chars[ANIMAL_SLOT as usize].2.position);

        candidate.walk_batch.clear();
        for (h, _, cs) in chars {
            candidate.walk_batch.push((h, cs));
        }
        edits.push(Edit::replace_batch(&self.walk_write, walk_batch_ref));
        Ok(())
    }
}

fn route_status_for(slot: u32, cs: &CharState, gate_open: bool) -> RouteStatus {
    if slot >= ERRAND_PORTERS {
        return RouteStatus::None;
    }
    let Some(route) = cs.wants.route() else {
        return RouteStatus::None;
    };
    let z = n(slot.cast_signed() * 2);
    if route.target.x > n(15) {
        if !cs.crossed_link && cs.position.x >= n(8) && cs.position.x < n(12) {
            let kind = if slot == 5 { BRIDGE_LINK } else { LADDER_LINK };
            return RouteStatus::LinkAhead(NavLink {
                kind,
                start: v(8, 0, slot.cast_signed() * 2),
                end: v(12, 4, slot.cast_signed() * 2),
            });
        }
        if cs.crossed_link && !gate_open && cs.position.x >= n(17) && cs.position.x < n(19) {
            return RouteStatus::GateAhead(NavGate {
                id: GATE_ID,
                kind: PLAIN_GATE,
                open: false,
                at_stop: true,
            });
        }
        if !cs.crossed_link {
            return RouteStatus::Following {
                corner: V::new(n(8), N::ZERO, z),
            };
        }
        if !gate_open {
            return RouteStatus::Following {
                corner: V::new(n(17), n(4), z),
            };
        }
    }
    RouteStatus::Following {
        corner: route.target,
    }
}

impl TickGame for ErrandScene {
    type Error = RegisteredWorldError;
    type Candidate = ErrandCandidate;
    type ParallelOutput = ();

    fn reset_candidate(&self, candidate: &mut ErrandCandidate) {
        candidate.shared.clone_from(&self.shared);
        candidate.record = self.record;
        candidate.observations = ErrandObservations::default();
    }

    fn reset_parallel_output(&self, (): &mut ()) {}

    fn profile_resources<'a>(&self, candidate: &'a ErrandCandidate) -> Option<&'a dyn StateDecode> {
        Some(&candidate.shared)
    }

    fn merge_parallel(
        &self,
        _: SystemId,
        (): &mut (),
        _: &mut ErrandCandidate,
        _: u64,
        _: &mut EditWriter<'_, ErrandCandidate>,
    ) {
    }

    fn apply(&mut self, _: &WorldRead<'_>, _: u64, candidate: &ErrandCandidate) {
        self.shared.clone_from(&candidate.shared);
    }
}

impl HistoryGame for ErrandScene {
    type HistoryState = SharedState;
    type HistoryRecord = ErrandCommand;
    type TickRequest = ErrandCommand;

    fn history_revision(&self) -> u64 {
        0
    }

    fn history_state(&self) -> &SharedState {
        &self.shared
    }

    fn restore_history_state(&mut self, state: &SharedState) {
        self.shared.clone_from(state);
    }

    fn new_history_record(&self) -> ErrandCommand {
        ErrandCommand::default()
    }

    fn record_history_tick(&self, request: &ErrandCommand, record: &mut ErrandCommand) {
        *record = *request;
    }

    fn prepare_history_tick(
        &mut self,
        _: &GameRuntime<Self>,
        tick: u64,
        record: &ErrandCommand,
    ) -> Result<(), Self::Error> {
        if record.tick != tick {
            return Err(RegisteredWorldError::InvalidHandle);
        }
        self.shared.cmd = CmdFlags {
            alarm: record.alarm,
            despawn_porter_2: record.despawn_porter_2,
            walker_nudge: record.walker_nudge,
        };
        Ok(())
    }
}

pub(super) fn setup_errand(
    record: bool,
) -> (GameRuntime<ErrandScene>, ErrandScene, ErrandCandidate) {
    // Place passes from STANDARD_ORDER with one scene rule tied directly after Pass::Senses.
    let passes = [
        Pass::Senses,
        Pass::Think,
        Pass::Act,
        Pass::Routes,
        Pass::Steer,
        Pass::Walk,
    ];
    let ties = [RuleTie::after("alarm_watch", Pass::Senses)];
    let schedule = build_pass_schedule(&passes, &ties).expect("build errand schedule");
    check_pass_schedule(
        &schedule,
        &[PassNeed::Senses, PassNeed::Choice, PassNeed::Routine],
        &ties,
    )
    .expect("errand schedule valid");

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
        ERRAND_CHARACTERS as usize,
        registry,
        vec![
            rule(SENSES_SYS, vec![], ErrandScene::senses_pass),
            rule(
                ALARM_WATCH_SYS,
                vec![SENSES_SYS],
                ErrandScene::alarm_watch_rule,
            ),
            rule(THINK_SYS, vec![ALARM_WATCH_SYS], ErrandScene::think_pass),
            rule(ACT_SYS, vec![THINK_SYS], ErrandScene::act_pass),
            rule(WALK_SYS, vec![ACT_SYS], ErrandScene::walk_pass),
        ],
    )
    .expect("errand runtime");

    let mut spots = Spots::new();
    let store_spots: Vec<Spot> = (0..ERRAND_PORTERS)
        .map(|i| Spot::at(v(0, 0, i.cast_signed() * 2), STORE_TAG))
        .collect();
    spots
        .place(Owner::Piece(0), Pose::at(v(24, 4, 0)), &store_spots)
        .expect("store spots");
    spots
        .place(
            Owner::Piece(1),
            Pose::at(v(18, 0, -4)),
            &[Spot::at(v(0, 0, 0), WATCH_TAG)],
        )
        .expect("watch post");

    let mut loads = Vec::new();
    for i in 0..ERRAND_PORTERS {
        let load_x = match i {
            1 => -4,
            2 => 0,
            _ => 1,
        };
        loads.push(LoadState {
            entity: Entity(LOAD_BASE + i),
            place: v(load_x, 0, i.cast_signed() * 2),
            exists: true,
        });
    }

    let limits = Limits::new(n(2), n(20), n(4), dt()).expect("limits");

    let mut scene = ErrandScene {
        senses_read: runtime.read_permit(SENSES_SYS).expect("senses read"),
        senses_write: runtime.write_permit(SENSES_SYS).expect("senses write"),
        alarm_read: runtime.read_permit(ALARM_WATCH_SYS).expect("alarm read"),
        alarm_write: runtime.write_permit(ALARM_WATCH_SYS).expect("alarm write"),
        think_read: runtime.read_permit(THINK_SYS).expect("think read"),
        think_write: runtime.write_permit(THINK_SYS).expect("think write"),
        act_read: runtime.read_permit(ACT_SYS).expect("act read"),
        act_write: runtime.write_permit(ACT_SYS).expect("act write"),
        walk_read: runtime.read_permit(WALK_SYS).expect("walk read"),
        walk_write: runtime.write_permit(WALK_SYS).expect("walk write"),
        shared: SharedState {
            spots,
            holds: Holds::new(),
            cursors: (0..ERRAND_CHARACTERS).map(|_| Cursor::new()).collect(),
            overlays: vec![None; ERRAND_CHARACTERS as usize],
            loads,
            counter: ThinkCounter::default(),
            ov_counter: ThinkCounter::default(),
            gate_open: false,
            alarm_active: false,
            cmd: CmdFlags::default(),
            sense_saw_walker: [false; ERRAND_PORTERS as usize],
        },
        record,
        porter_routines: build_porter_routines(),
        watchman_routines: build_watchman_routines(),
        animal_routines: build_animal_routines(),
        overlay_routines: build_overlay_routines(),
        limits,
    };

    for slot in 0..ERRAND_CHARACTERS {
        let pos = if slot < ERRAND_PORTERS {
            let start_x = match slot {
                1 => -6,
                2 => -2,
                _ => 0,
            };
            v(start_x, 0, slot.cast_signed() * 2)
        } else if slot == WATCHMAN_SLOT {
            v(18, 0, -4)
        } else if slot == ANIMAL_SLOT {
            v(-4, 0, -6)
        } else {
            v(4, 0, -4)
        };
        let choice = if slot < WALKER_SLOT {
            scene.shared.counter.join(0)
        } else {
            Choice::default()
        };
        if slot < ERRAND_PORTERS {
            let mut ov = Overlay::new();
            ov.choice = scene.shared.ov_counter.join(0);
            scene.shared.overlays[slot as usize] = Some(ov);
        }
        let cs = CharState {
            position: pos,
            velocity: V::ZERO,
            facing: V::new(N::ONE, N::ZERO, N::ZERO),
            alive: true,
            alarmed: false,
            crossed_link: false,
            watch_phase: 0,
            choice,
            wants: CharacterWants::default(),
        };
        runtime
            .seed(StableId(u128::from(slot) + 1), |writer| {
                writer.add(cs)?;
                Ok(())
            })
            .expect("seed errand char");
    }

    let mut candidate = ErrandCandidate::default();
    runtime.publish_initial(&mut scene, &mut candidate);
    let _ = std::any::TypeId::of::<dyn Any>();
    (runtime, scene, candidate)
}
