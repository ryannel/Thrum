//! The reference chase (NPC WP12): 4 guards with sight that follows the look, on a level of two
//! rooms and an L-shaped corridor with a corner. A walker is seen, goes round the corner and stops
//! out of sight; Guard 0 pursues its percept, shouts telling of it, loses the walker at the corner,
//! and searches from that place; Guard 1 (who never sensed the walker) goes to the told place;
//! Guard 2 is drawn to a makerless noise; Guard 3 refuses the told percept because its own sight
//! percept is newer.

use std::any::Any;

use thrum_core::{
    Handle, StableId, WorldEpoch,
    profile::{Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader},
    sim::{
        Access, AccessKey, AccessMode, ComponentRegistry, ComponentSchemaId, Edit, EditWriter,
        Executor, GameRuntime, HistoryGame, ReadPermit, RegisteredSystem, RegisteredWorldError,
        Stage, SystemId, SystemSpec, TickGame, WorldRead, WritePermit,
    },
};
use thrum_npc::{
    About, ActInput, ActOutbox, ActState, Arg, Cadence, CharacterWants, Choice, Commitment, Cursor,
    Curve, Empty, Ending, Entity, FailReason, GoTarget, HearingEntry, Intent, Limits, LookTarget,
    Memory, MemoryConfig, Mind, Mover, Noise, Observer3d, OptionId, RouteStatus, Routine,
    RoutineId, RoutineSet, Scoring, SenseKind, SensePass, SenseState, SenseTarget3d, SenseWorld3d,
    Senses, Sight, Spots, Step, StepKind, ThinkCounter, ToldPercept, Want, act_character, arrive,
    combine, pursue, seek, settle_act_pass, think_with_routine_and_memory,
};
use thrum_sim3d::{
    Collider, ColliderIndex, FixedLevel, MoveScene, MoveSettings, PieceBuilder, Shape,
    Vector3 as V, move_shape,
};

use crate::{
    level::{n, v},
    rules::Body,
};

/// Number of guards in the chase scene: slots 0..4.
pub const CHASE_GUARDS: u32 = 4;
/// Entity id of the walker on the second layer.
pub const CHASE_WALKER: Entity = Entity(100);

const WALL_LAYER: u64 = 1 << 0;
const WALKER_LAYER: u64 = 1 << 1;

const NOISE_SHOUT: u16 = 1;
const NOISE_PEBBLE: u16 = 2;
const EVT_HEARD: u16 = 0;

const OPT_IDLE: OptionId = OptionId(0);
const OPT_CHASE: OptionId = OptionId(1);
const OPT_SEARCH: OptionId = OptionId(2);
const OPT_INVESTIGATE: OptionId = OptionId(3);

const SENSE_THINK_ACT: SystemId = SystemId(1);
const WALK: SystemId = SystemId(2);

fn dt() -> N {
    N::ONE / n(10)
}

fn arrival_dist() -> N {
    n(3) / n(2)
}

fn guard_radius() -> N {
    N::ONE / n(2)
}

fn guard_senses() -> Senses {
    Senses::new(MemoryConfig::new(8, 120))
        .with_sight(
            Sight::new(n(25), N::ONE / n(4), WALKER_LAYER, WALL_LAYER)
                .expect("sight")
                .following_look(),
        )
        .with_hearing(HearingEntry::waking(NOISE_SHOUT, EVT_HEARD))
        .with_hearing(HearingEntry::waking(NOISE_PEBBLE, EVT_HEARD))
        .with_interval(Cadence::every(1).expect("interval"))
}

fn guard_limits() -> Limits {
    Limits::new(n(5), n(15), n(2), dt()).expect("limits")
}

fn guard_mind() -> Mind<'static> {
    Mind {
        cadence: Cadence::every(2).expect("cadence"),
        commitment: Commitment {
            bonus: N::ONE / n(10),
            stay: 4,
        },
        events: &["heard"],
    }
}

fn chase_routines() -> RoutineSet<(), (), Empty, Empty, ()> {
    let mut set = RoutineSet::new();
    set.declare(Routine::for_option(
        OPT_IDLE,
        "idle",
        vec![Step::new(
            "stand watch",
            StepKind::Wait {
                duration: Arg::Value(200),
            },
        )],
    ))
    .expect("idle routine");
    set.declare(Routine::for_option(
        OPT_CHASE,
        "chase",
        vec![
            // Brief pause so Guard 3 (closer to the corner) has a strictly newer sight percept
            // when Guard 0 shouts.
            Step::new(
                "spot pause",
                StepKind::Wait {
                    duration: Arg::Value(3),
                },
            ),
            Step::new(
                "shout alarm",
                StepKind::Noise {
                    kind: NOISE_SHOUT,
                    radius: n(30),
                    tell_target: true,
                },
            ),
            Step::new(
                "pursue target",
                StepKind::Pursue {
                    target: GoTarget::About,
                    arrival: arrival_dist(),
                    horizon: N::ONE / n(2),
                    pace: None,
                    filter: None,
                    succeed_when_gone: false,
                },
            ),
        ],
    ))
    .expect("chase routine");
    set.declare(Routine::for_option(
        OPT_SEARCH,
        "search",
        vec![
            Step::new(
                "look left",
                StepKind::Look {
                    target: Arg::Value(LookTarget::Direction(v(0, 0, 1))),
                    duration: Some(Arg::Value(8)),
                },
            ),
            Step::new(
                "look right",
                StepKind::Look {
                    target: Arg::Value(LookTarget::Direction(v(1, 0, 0))),
                    duration: Some(Arg::Value(8)),
                },
            ),
            Step::new(
                "search wait",
                StepKind::Wait {
                    duration: Arg::Value(20),
                },
            ),
        ],
    ))
    .expect("search routine");
    set.declare(Routine::for_option(
        OPT_INVESTIGATE,
        "investigate",
        vec![
            Step::new(
                "go to target",
                StepKind::GoTo {
                    target: GoTarget::About,
                    arrival: arrival_dist(),
                    pace: None,
                    filter: None,
                    succeed_when_gone: false,
                },
            ),
            Step::new("dealt with", StepKind::ForgetTarget),
            Step::new(
                "look about",
                StepKind::Wait {
                    duration: Arg::Value(6),
                },
            ),
        ],
    ))
    .expect("investigate routine");
    set
}

/// Level of two rooms and a corridor with a corner:
/// - Floor plane box (`y in [-1, 0]`)
/// - Corner Wall 1: `x in [-4, 7.5], z in [2.5, 14]` (blocks Room A / west corridor from north leg)
/// - Corner Wall 2: `x in [12.5, 22], z in [-2, 12]` (blocks south corridor / corner from Room B)
fn chase_level() -> FixedLevel {
    let mut builder = PieceBuilder::default();
    let floor = builder
        .solid_box(
            0,
            V::new(n(4), -N::ONE / n(2), n(4)),
            [
                V::new(n(30), N::ZERO, N::ZERO),
                V::new(N::ZERO, N::ONE / n(2), N::ZERO),
                V::new(N::ZERO, N::ZERO, n(30)),
            ],
        )
        .expect("floor");
    let corner_wall_1 = builder
        .solid_box(
            0,
            V::new(n(7) / n(4), n(2), n(33) / n(4)),
            [
                V::new(n(23) / n(4), N::ZERO, N::ZERO),
                V::new(N::ZERO, n(2), N::ZERO),
                V::new(N::ZERO, N::ZERO, n(23) / n(4)),
            ],
        )
        .expect("corner wall 1");
    let corner_wall_2 = builder
        .solid_box(
            0,
            V::new(n(69) / n(4), n(2), n(5)),
            [
                V::new(n(19) / n(4), N::ZERO, N::ZERO),
                V::new(N::ZERO, n(2), N::ZERO),
                V::new(N::ZERO, N::ZERO, n(7)),
            ],
        )
        .expect("corner wall 2");
    FixedLevel::assemble(&[floor, corner_wall_1, corner_wall_2])
}

/// One tick's recorded input to the chase scene.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Command {
    pub tick: u64,
    pub walker_pos: V,
    /// Optional external noise (e.g. a makerless pebble noise).
    pub noise: Option<(V, N, u16, Option<Entity>)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PendingNoise {
    pub pos: V,
    pub radius: N,
    pub kind: u16,
    pub maker: Option<Entity>,
    pub told: Option<ToldPercept>,
}

/// World state of the chase scene (digested and rewound).
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct SharedState {
    pub counter: ThinkCounter,
    pub choices: Vec<Choice>,
    pub cursors: Vec<Cursor<Empty, Empty>>,
    pub wants: Vec<CharacterWants>,
    pub memories: Vec<Memory>,
    pub sense_state: SenseState,
    pub walker_pos: V,
    pub pending_noises: Vec<PendingNoise>,
    /// Last lost target place per guard so `OPT_SEARCH` searches from that place.
    pub lost_places: Vec<Option<V>>,
}

impl StateEncode for SharedState {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.counter.encode(digest);
        u32::try_from(self.choices.len())
            .unwrap_or(u32::MAX)
            .encode(digest);
        for c in &self.choices {
            c.encode(digest);
        }
        for cur in &self.cursors {
            cur.encode(digest);
        }
        for w in &self.wants {
            w.encode(digest);
        }
        for m in &self.memories {
            m.encode(digest);
        }
        self.sense_state.encode(digest);
        [self.walker_pos.x, self.walker_pos.y, self.walker_pos.z].encode(digest);
        u32::try_from(self.pending_noises.len())
            .unwrap_or(u32::MAX)
            .encode(digest);
        for &PendingNoise {
            pos,
            radius,
            kind,
            maker,
            told,
        } in &self.pending_noises
        {
            [pos.x, pos.y, pos.z, radius].encode(digest);
            kind.encode(digest);
            match maker {
                Some(e) => {
                    1_u8.encode(digest);
                    e.0.encode(digest);
                }
                None => 0_u8.encode(digest),
            }
            match told {
                Some(ToldPercept {
                    subject,
                    place: tp,
                    tick: tt,
                }) => {
                    1_u8.encode(digest);
                    match subject {
                        Some(e) => {
                            1_u8.encode(digest);
                            e.0.encode(digest);
                        }
                        None => 0_u8.encode(digest),
                    }
                    [tp.x, tp.y, tp.z].encode(digest);
                    tt.encode(digest);
                }
                None => 0_u8.encode(digest),
            }
        }
        for lp in &self.lost_places {
            match lp {
                Some(p) => {
                    1_u8.encode(digest);
                    [p.x, p.y, p.z].encode(digest);
                }
                None => 0_u8.encode(digest),
            }
        }
    }
}

impl StateDecode for SharedState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let counter = ThinkCounter::decode(reader)?;
        let len = usize::try_from(u32::decode(reader)?).map_err(|_| StateDecodeError::Invalid)?;
        let mut choices = Vec::with_capacity(len);
        for _ in 0..len {
            choices.push(Choice::decode(reader)?);
        }
        let mut cursors = Vec::with_capacity(len);
        for _ in 0..len {
            cursors.push(Cursor::decode(reader)?);
        }
        let mut wants = Vec::with_capacity(len);
        for _ in 0..len {
            wants.push(CharacterWants::decode(reader)?);
        }
        let mut memories = Vec::with_capacity(len);
        for _ in 0..len {
            memories.push(Memory::decode(reader)?);
        }
        let sense_state = SenseState::decode(reader)?;
        let [wx, wy, wz] = <[N; 3]>::decode(reader)?;
        let nlen = usize::try_from(u32::decode(reader)?).map_err(|_| StateDecodeError::Invalid)?;
        let mut pending_noises = Vec::with_capacity(nlen);
        for _ in 0..nlen {
            let [px, py, pz, radius] = <[N; 4]>::decode(reader)?;
            let kind = u16::decode(reader)?;
            let maker = match u8::decode(reader)? {
                0 => None,
                1 => Some(Entity(u32::decode(reader)?)),
                _ => return Err(StateDecodeError::Invalid),
            };
            let told = match u8::decode(reader)? {
                0 => None,
                1 => {
                    let subj = match u8::decode(reader)? {
                        0 => None,
                        1 => Some(Entity(u32::decode(reader)?)),
                        _ => return Err(StateDecodeError::Invalid),
                    };
                    let [tx, ty, tz] = <[N; 3]>::decode(reader)?;
                    let tt = u64::decode(reader)?;
                    Some(ToldPercept {
                        subject: subj,
                        place: V::new(tx, ty, tz),
                        tick: tt,
                    })
                }
                _ => return Err(StateDecodeError::Invalid),
            };
            pending_noises.push(PendingNoise {
                pos: V::new(px, py, pz),
                radius,
                kind,
                maker,
                told,
            });
        }
        let mut lost_places = Vec::with_capacity(len);
        for _ in 0..len {
            lost_places.push(match u8::decode(reader)? {
                0 => None,
                1 => {
                    let [x, y, z] = <[N; 3]>::decode(reader)?;
                    Some(V::new(x, y, z))
                }
                _ => return Err(StateDecodeError::Invalid),
            });
        }
        Ok(Self {
            counter,
            choices,
            cursors,
            wants,
            memories,
            sense_state,
            walker_pos: V::new(wx, wy, wz),
            pending_noises,
            lost_places,
        })
    }
}

/// Witnesses counted on one tick of the chase scene (not world state).
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Observations {
    pub lost_steps: u64,
    pub guard0_lost_steps: u64,
    pub search_from_last_known: u64,
    pub guard0_search_from_last_known: u64,
    pub set_out_for_told: u64,
    pub set_out_for_place: u64,
    pub told_refused: u64,
    pub investigate_succeeded: u64,
    pub investigate_interrupted: u64,
    pub wrong_steering_target_ticks: u64,
    pub parallel_jobs: usize,
}

#[derive(Default)]
pub(super) struct Candidate {
    pub bodies: Vec<(Handle, Body)>,
    pub intents: Vec<(Handle, Intent)>,
    pub shared: SharedState,
    pub observations: Observations,
}

pub(super) struct Scene {
    pub level: FixedLevel,
    pub routines: RoutineSet<(), (), Empty, Empty, ()>,
    pub senses: Senses,
    pub limits: Limits,
    pub mind: Mind<'static>,
    pub read_body: ReadPermit<Body>,
    pub read_intent: ReadPermit<Intent>,
    pub write_intent: WritePermit<Intent>,
    pub walk_body: ReadPermit<Body>,
    pub walk_intent: ReadPermit<Intent>,
    pub walk_write: WritePermit<Body>,
    pub shared: SharedState,
    pub command: Command,
}

fn intent_of(candidate: &Candidate, slot: usize) -> &dyn Any {
    &candidate.intents[slot].1
}

fn body_of(candidate: &Candidate, slot: usize) -> &dyn Any {
    &candidate.bodies[slot].1
}

fn resolve_look_dir(pos: V, facing: V, wants: &CharacterWants) -> V {
    match wants.look() {
        Some(LookTarget::Direction(d)) if d.dot(d) > N::ZERO => d,
        Some(LookTarget::Point(p)) => {
            let delta = p - pos;
            if delta.dot(delta) > N::ZERO {
                delta
            } else {
                facing
            }
        }
        _ => facing,
    }
}

impl Scene {
    fn sense_think_act(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        tick: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        let body_col = world.column(&self.read_body)?;
        let intent_col = world.column(&self.read_intent)?;
        let count = CHASE_GUARDS as usize;
        let guards: Vec<(Handle, Body, Intent)> = (0..CHASE_GUARDS)
            .map(|slot| {
                (
                    world.live_at_slot(slot).expect("guard handle").handle(),
                    *body_col.at_slot(slot).expect("guard body"),
                    *intent_col.at_slot(slot).expect("guard intent"),
                )
            })
            .collect();

        let next = &mut candidate.shared;
        next.walker_pos = self.command.walker_pos;

        // Build noises for this tick's sense pass (pending shouts from last act pass + trace noise).
        let mut noises: Vec<Noise> = Vec::new();
        for &PendingNoise {
            pos,
            radius,
            kind,
            maker,
            told,
        } in &next.pending_noises
        {
            let mut noise = Noise::new(pos, radius, kind, maker).expect("pending noise");
            if let Some(t) = told {
                noise = noise.with_told(t);
            }
            noises.push(noise);
        }
        next.pending_noises.clear();
        if let Some((pos, radius, kind, maker)) = self.command.noise {
            noises.push(Noise::new(pos, radius, kind, maker).expect("command noise"));
        }

        // 1. Sense pass (sight follows each guard's look, handed from world state by the scene).
        let target = [SenseTarget3d {
            entity: CHASE_WALKER,
            position: next.walker_pos,
            layer: WALKER_LAYER,
            visibility: N::ONE,
        }];
        let mut target_index = ColliderIndex::default();
        target_index
            .build(&[Collider {
                slot: 0,
                shape: Shape::Sphere {
                    center: target[0].position,
                    radius: N::ONE / n(2),
                },
            }])
            .expect("target index");

        let observers: Vec<Observer3d<'_>> = (0..count)
            .map(|i| Observer3d {
                entity: Entity(u32::try_from(i).expect("guard slot")),
                position: guards[i].1.position + V::new(N::ZERO, N::ONE, N::ZERO),
                facing: guards[i].2.facing,
                look: Some(resolve_look_dir(
                    guards[i].1.position,
                    guards[i].2.facing,
                    &next.wants[i],
                )),
                number: next.choices[i].number,
                senses: &self.senses,
                neighbours: &[],
            })
            .collect();
        let sense_world = SenseWorld3d {
            tick,
            think_cadence: self.mind.cadence,
            ray_allowance: 16,
            fixed: &self.level,
            target_index: &target_index,
            targets: &target,
            observer_index: None,
            noises: &noises,
            resolve_neighbour: None,
            custom_test: None,
        };
        let mut pass = SensePass::new();
        let mut choice_refs: Vec<Option<&mut Choice>> = next.choices.iter_mut().map(Some).collect();
        let sense_counts = pass
            .step_3d(
                &sense_world,
                &mut next.sense_state,
                &observers,
                &mut next.memories,
                &mut choice_refs,
                executor,
            )
            .expect("chase sense pass");
        candidate.observations.told_refused = sense_counts.told_refused;

        self.think_guards(&guards, tick, next, &mut candidate.observations);
        self.act_and_steer_guards(&guards, tick, executor, candidate, edits);
        Ok(())
    }

    fn think_guards(
        &self,
        guards: &[(Handle, Body, Intent)],
        tick: u64,
        next: &mut SharedState,
        observations: &mut Observations,
    ) {
        let mut scoring = Scoring::default();
        for (i, &(_, body, _)) in guards.iter().enumerate() {
            let guard = Entity(u32::try_from(i).expect("guard slot"));
            let mem = &next.memories[i];
            let lost_place = next.lost_places[i];
            let prev_opt = next.choices[i].option;
            let guard_pos = body.position;
            let ran = think_with_routine_and_memory(
                guard,
                &self.routines,
                (&mut next.choices[i], &mut next.cursors[i]),
                (None, Some(mem)),
                tick,
                &self.mind,
                &mut scoring,
                |_, s| {
                    let _ = s.score(OPT_IDLE).by("base", N::ONE / n(5), Curve::plain());
                    if let Some(lp) = lost_place {
                        let _ = s
                            .score(OPT_SEARCH)
                            .about(About::Point {
                                order: 0,
                                place: lp,
                            })
                            .by("search", n(9) / n(10), Curve::plain());
                    }

                    for p in mem.percepts() {
                        if p.subject == Some(CHASE_WALKER) {
                            if p.sense == SenseKind::Sight {
                                // Guard 0 chases by Pursue (and shouts); Guard 3 stays on watch
                                // so Guard 3 keeps a newer sight percept to refuse Guard 0's shout.
                                if i == 0 {
                                    let _ = s.score(OPT_CHASE).about(About::from_percept(p)).by(
                                        "chase",
                                        n(8) / n(10),
                                        Curve::plain(),
                                    );
                                }
                            } else if p.sense == SenseKind::Noise(NOISE_SHOUT) && i == 1 {
                                let _ = s.score(OPT_INVESTIGATE).about(About::from_percept(p)).by(
                                    "told",
                                    n(8) / n(10),
                                    Curve::plain(),
                                );
                            }
                        } else if p.subject.is_none() && p.sense == SenseKind::Noise(NOISE_PEBBLE) {
                            let _ = s.score(OPT_INVESTIGATE).about(About::from_percept(p)).by(
                                "pebble",
                                n(8) / n(10),
                                Curve::plain(),
                            );
                        }
                    }
                },
                None,
            );
            if ran
                && next.choices[i].option == Some(OPT_SEARCH)
                && prev_opt != Some(OPT_SEARCH)
                && let Some(lp) = next.lost_places[i]
            {
                let horiz = V::new(guard_pos.x - lp.x, N::ZERO, guard_pos.z - lp.z).length();
                if horiz <= arrival_dist() {
                    observations.search_from_last_known += 1;
                    if i == 0 {
                        observations.guard0_search_from_last_known += 1;
                    }
                }
            }
            if ran
                && next.choices[i].changed
                && next.choices[i].option == Some(OPT_INVESTIGATE)
                && let Some(pid) = next.choices[i].about.percept_id()
                && let Some(p) = next.memories[i].by_id(pid)
            {
                if p.subject == Some(CHASE_WALKER) && p.sense == SenseKind::Noise(NOISE_SHOUT) {
                    observations.set_out_for_told += 1;
                } else if p.subject.is_none() {
                    observations.set_out_for_place += 1;
                }
            }
        }
    }

    fn act_and_steer_guards(
        &self,
        guards: &[(Handle, Body, Intent)],
        tick: u64,
        executor: Executor,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) {
        let count = guards.len();
        let next = &mut candidate.shared;
        let mut spots = Spots::new();
        let mut outbox = ActOutbox::default();
        let walker_pos = next.walker_pos;
        let lookup = |e: Entity| (e == CHASE_WALKER).then_some(walker_pos);
        for (i, &(_, body, _)) in guards.iter().enumerate() {
            let pos = V::new(body.position.x, N::ONE, body.position.z);
            let input = ActInput {
                character: Entity(u32::try_from(i).expect("guard slot")),
                position: pos,
                tick,
                dt: dt(),
                seed: 1,
                route_status: RouteStatus::None,
                spots: &spots,
                world: &(),
                entity_place: &lookup,
            };
            act_character(
                &self.routines,
                &input,
                &mut ActState::new(
                    &mut next.cursors[i],
                    &mut next.wants[i],
                    &mut (),
                    &mut outbox,
                )
                .with_choice(&mut next.choices[i])
                .with_memory(&mut next.memories[i]),
            );
        }
        let mut claim_ended = Vec::new();
        settle_act_pass(
            &self.routines,
            &mut spots,
            &mut outbox,
            &mut claim_ended,
            |_, _| {},
        );

        // Queue act-pass noises for next tick's sense pass.
        for req in &outbox.noises {
            next.pending_noises.push(PendingNoise {
                pos: req.place,
                radius: req.radius,
                kind: req.kind,
                maker: Some(req.character),
                told: req.telling,
            });
        }

        // Count lost steps & record lost place for OPT_SEARCH; forget the lost percept so the
        // guard does not loop back into OPT_CHASE/OPT_INVESTIGATE after searching. Clear
        // lost_place once search ends.
        for ev in &outbox.ended {
            let idx = ev.character.0 as usize;
            if ev.ending == Ending::Failed(FailReason::Lost) {
                candidate.observations.lost_steps += 1;
                if idx == 0 {
                    candidate.observations.guard0_lost_steps += 1;
                }
                next.lost_places[idx] = ev.about_place;
                if let Some(pid) = ev.about.percept_id() {
                    next.memories[idx].forget_id(pid);
                }
            } else if ev.routine == RoutineId::Option(OPT_SEARCH) {
                next.lost_places[idx] = None;
            } else if ev.routine == RoutineId::Option(OPT_INVESTIGATE) {
                if ev.ending == Ending::Succeeded {
                    candidate.observations.investigate_succeeded += 1;
                } else if ev.ending == Ending::Interrupted {
                    candidate.observations.investigate_interrupted += 1;
                }
            }
        }

        // Witness: on every tick each guard on a go-to or pursue step about a percept has its
        // steering target at that percept's place.
        for i in 0..count {
            if let Some(active) = &next.cursors[i].active
                && let About::Percept { id, place } = active.about
                && let Some(steering) = next.wants[i].steering()
            {
                let expected = next.memories[i].by_id(id).map_or(place, |p| p.place);
                let target_pos = match steering.want {
                    Want::Seek(p) => Some(p),
                    Want::Pursue { quarry, .. } => Some(quarry.position),
                    _ => None,
                };
                if let Some(got) = target_pos
                    && got != expected
                {
                    candidate.observations.wrong_steering_target_ticks += 1;
                }
            }
        }

        // 4. Steering: turn each guard's steering want into an Intent (parallelized over guards).
        let mut steer_rows: Vec<(usize, Intent)> = (0..count).map(|i| (i, guards[i].2)).collect();
        let limits = self.limits;
        let wants_slice = &next.wants;
        let guards_slice = &guards;
        executor.for_each_query_row(&mut steer_rows, |(i, intent)| {
            let (_, body, prev_intent) = guards_slice[*i];
            let pos = V::new(body.position.x, N::ZERO, body.position.z);
            let vel = V::new(body.velocity.x, N::ZERO, body.velocity.z);
            let mover = Mover {
                position: pos,
                velocity: vel,
            };
            let desired = match wants_slice[*i].steering().map(|s| s.want) {
                Some(Want::Seek(dest)) => {
                    let d = V::new(dest.x, N::ZERO, dest.z);
                    seek(pos, d, limits.speed())
                }
                Some(Want::Pursue { quarry, horizon }) => {
                    let q = Mover {
                        position: V::new(quarry.position.x, N::ZERO, quarry.position.z),
                        velocity: V::new(quarry.velocity.x, N::ZERO, quarry.velocity.z),
                    };
                    pursue(mover, q, limits.speed(), horizon)
                }
                Some(Want::Arrive {
                    target,
                    deceleration,
                }) => {
                    let d = V::new(target.x, N::ZERO, target.z);
                    arrive(pos, d, limits.speed(), deceleration, dt())
                }
                _ => V::ZERO,
            };
            let combined = combine(&[thrum_npc::Weighted {
                weight: N::ONE,
                velocity: desired,
            }]);
            let vel_out = limits.apply(vel, combined);
            let facing_out = if vel_out.length() > N::ONE / n(10) {
                vel_out
            } else {
                prev_intent.facing
            };
            *intent = Intent::new(vel_out, facing_out);
        });
        if executor.mode() == thrum_core::sim::ExecutionMode::RayonForced
            && !cfg!(target_arch = "wasm32")
        {
            candidate.observations.parallel_jobs += count;
        }
        candidate.intents.clear();
        for (slot, (i, intent)) in steer_rows.into_iter().enumerate() {
            let handle = guards[i].0;
            candidate.intents.push((handle, intent));
            edits.push(Edit::replace(&self.write_intent, handle, slot, intent_of));
        }
    }

    fn walk(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        _: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        let body_col = world.column(&self.walk_body)?;
        let intent_col = world.column(&self.walk_intent)?;
        let mut rows: Vec<(Handle, Body, Intent)> = (0..CHASE_GUARDS)
            .map(|slot| {
                (
                    world.live_at_slot(slot).expect("guard handle").handle(),
                    *body_col.at_slot(slot).expect("guard body"),
                    *intent_col.at_slot(slot).expect("guard intent"),
                )
            })
            .collect();

        let level = &self.level;
        executor.for_each_query_row(&mut rows, |(_, body, intent)| {
            let delta = intent.velocity * dt();
            let shape = Shape::Sphere {
                center: body.position + V::new(N::ZERO, guard_radius() + n(3) / n(256), N::ZERO),
                radius: guard_radius(),
            };
            let scene = MoveScene {
                fixed: Some((level, WALL_LAYER)),
                indexes: &[],
            };
            if let Ok(result) = move_shape(
                shape,
                delta,
                intent.velocity,
                scene,
                MoveSettings::default(),
            ) {
                body.position = V::new(result.end.x, N::ZERO, result.end.z);
                body.velocity = intent.velocity;
            }
        });
        if executor.mode() == thrum_core::sim::ExecutionMode::RayonForced
            && !cfg!(target_arch = "wasm32")
        {
            candidate.observations.parallel_jobs += rows.len();
        }
        candidate.bodies.clear();
        for (slot, (handle, body, _)) in rows.into_iter().enumerate() {
            candidate.bodies.push((handle, body));
            edits.push(Edit::replace(&self.walk_write, handle, slot, body_of));
        }
        Ok(())
    }
}

impl TickGame for Scene {
    type Error = RegisteredWorldError;
    type Candidate = Candidate;
    type ParallelOutput = ();

    fn reset_candidate(&self, candidate: &mut Candidate) {
        candidate.shared = self.shared.clone();
        candidate.bodies.clear();
        candidate.intents.clear();
        candidate.observations = Observations::default();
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
        self.shared = candidate.shared.clone();
    }
}

impl HistoryGame for Scene {
    type HistoryState = SharedState;
    type HistoryRecord = Command;
    type TickRequest = Command;

    fn history_revision(&self) -> u64 {
        0
    }

    fn history_state(&self) -> &SharedState {
        &self.shared
    }

    fn restore_history_state(&mut self, state: &SharedState) {
        self.shared = state.clone();
    }

    fn new_history_record(&self) -> Command {
        Command::default()
    }

    fn record_history_tick(&self, request: &Command, record: &mut Command) {
        *record = request.clone();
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
        self.command = record.clone();
        Ok(())
    }
}

pub(super) fn setup(initial: Command) -> (GameRuntime<Scene>, Scene, Candidate) {
    let mut registry = ComponentRegistry::default();
    let body = registry
        .register_profile::<Body>(ComponentSchemaId(1))
        .expect("body schema");
    let intent = registry
        .register_profile::<Intent>(ComponentSchemaId(2))
        .expect("intent schema");

    let read = |key| Access {
        key: AccessKey::Component(key),
        mode: AccessMode::Read,
    };
    let write = |key| Access {
        key: AccessKey::Component(key),
        mode: AccessMode::Write,
    };

    let mut runtime = GameRuntime::new_published_with_rule_boundaries(
        WorldEpoch(1),
        CHASE_GUARDS as usize,
        registry,
        vec![
            RegisteredSystem::new(
                SystemSpec {
                    id: SENSE_THINK_ACT,
                    stage: Stage::Simulate,
                    after: vec![],
                    accesses: vec![read(body), read(intent), write(intent)],
                },
                Scene::sense_think_act,
            ),
            RegisteredSystem::new(
                SystemSpec {
                    id: WALK,
                    stage: Stage::Simulate,
                    after: vec![SENSE_THINK_ACT],
                    accesses: vec![write(body), read(intent)],
                },
                Scene::walk,
            ),
        ],
    )
    .expect("chase runtime");

    // Place 4 guards:
    // - Guard 0: (0, 0, 0) looking east (1, 0, 0) down the corridor
    // - Guard 1: (-6, 0, -4) looking west (-1, 0, 0) — never sees walker, hears Guard 0's shout
    // - Guard 2: (-4, 0, -8) looking south (0, 0, -1) — drawn to makerless pebble noise at (-8, 0, -8)
    // - Guard 3: (8, 0, -1) looking north (0, 0, 1) — sees walker continuously into north corridor
    let starts = [
        (v(0, 0, 0), v(1, 0, 0)),
        (v(-6, 0, -4), v(-1, 0, 0)),
        (v(-4, 0, -8), v(0, 0, -1)),
        (v(8, 0, -1), v(0, 0, 1)),
    ];
    let mut counter = ThinkCounter::default();
    let mut choices = Vec::with_capacity(starts.len());
    for (i, &(pos, facing)) in starts.iter().enumerate() {
        runtime
            .seed(StableId(i as u128 + 1), |writer| {
                writer.add(Body {
                    position: pos,
                    velocity: V::ZERO,
                })?;
                writer.add(Intent::new(V::ZERO, facing))?;
                Ok(())
            })
            .expect("seed guard");
        choices.push(counter.join(0));
    }

    let shared = SharedState {
        counter,
        choices,
        cursors: vec![Cursor::new(); starts.len()],
        wants: vec![CharacterWants::default(); starts.len()],
        memories: vec![Memory::new(); starts.len()],
        sense_state: SenseState::new(),
        walker_pos: initial.walker_pos,
        pending_noises: Vec::new(),
        lost_places: vec![None; starts.len()],
    };

    let mut scene = Scene {
        level: chase_level(),
        routines: chase_routines(),
        senses: guard_senses(),
        limits: guard_limits(),
        mind: guard_mind(),
        read_body: runtime.read_permit(SENSE_THINK_ACT).expect("body read"),
        read_intent: runtime.read_permit(SENSE_THINK_ACT).expect("intent read"),
        write_intent: runtime.write_permit(SENSE_THINK_ACT).expect("intent write"),
        walk_body: runtime.read_permit(WALK).expect("walk body read"),
        walk_intent: runtime.read_permit(WALK).expect("walk intent read"),
        walk_write: runtime.write_permit(WALK).expect("walk body write"),
        shared,
        command: initial,
    };
    let mut candidate = Candidate::default();
    runtime.publish_initial(&mut scene, &mut candidate);
    (runtime, scene, candidate)
}
