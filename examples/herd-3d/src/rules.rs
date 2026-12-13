use std::any::Any;

use thrum_core::{
    Handle, StableId, WorldEpoch,
    profile::{
        Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader, folded_random,
    },
    sim::{
        Access, AccessKey, AccessMode, ComponentRegistry, ComponentSchemaId, Edit, EditWriter,
        Executor, GameRuntime, HistoryGame, ReadPermit, RegisteredSystem, RegisteredWorldError,
        Stage, SystemId, SystemSpec, TickGame, WorldRead, WritePermit,
    },
};
use thrum_npc::{
    Band, GatherCounts, Group, Intent, Limits, Mover, NeighbourPass, Weighted, altitude_band,
    arrive, combine, keep_apart, keep_together, match_heading, seek,
};
use thrum_sim3d::{
    Collider, ColliderIndex, FixedLevel, MoveScene, MoveSettings, Shape, Vector3 as V, move_shape,
};

use crate::level::{RIDGE_Z, level, n, v};

pub(super) const HERD: u32 = 64;
pub(super) const FLOCK: u32 = 64;
const SEED: u64 = 0x4845_5244;
const HERD_SYSTEM: SystemId = SystemId(1);
const FLOCK_SYSTEM: SystemId = SystemId(2);
const WALK_SYSTEM: SystemId = SystemId(3);
/// Terms each member's steering combines from its one neighbour list.
pub(super) const HERD_TERMS: usize = 4;
pub(super) const FLOCK_TERMS: usize = 5;

pub(super) fn dt() -> N {
    N::ONE / n(10)
}
fn herd_radius() -> N {
    N::ONE / n(2)
}
pub(super) fn band() -> Band {
    Band {
        floor: n(4),
        ceiling: n(12),
    }
}

fn words(value: V) -> [N; 3] {
    [value.x, value.y, value.z]
}
fn vector([x, y, z]: [N; 3]) -> V {
    V::new(x, y, z)
}
fn flat(value: V) -> V {
    V::new(value.x, N::ZERO, value.z)
}

/// A member's committed place and velocity. The movement rule alone writes it.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Body {
    pub position: V,
    pub velocity: V,
}

impl StateEncode for Body {
    fn encode(&self, digest: &mut Digest<'_>) {
        words(self.position).encode(digest);
        words(self.velocity).encode(digest);
    }
    fn is_finite(&self) -> bool {
        words(self.position).is_finite() && words(self.velocity).is_finite()
    }
}
impl StateDecode for Body {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            position: vector(<[N; 3]>::decode(reader)?),
            velocity: vector(<[N; 3]>::decode(reader)?),
        })
    }
}

/// A member's own speed and weights, drawn once by the keyed random function.
#[derive(Clone, Copy, Debug)]
pub(super) struct Tuning {
    speed: N,
    /// Goal, keep apart, match heading, keep together.
    weights: [N; 4],
}

impl Tuning {
    fn drawn(id: u128, base: N, spread: N) -> Self {
        let draw = |stream: u32| folded_random(SEED, 0, id, stream) - N::ONE / n(2);
        Self {
            speed: base + draw(0) * spread,
            weights: [1, 2, 3, 4].map(|stream| N::ONE + draw(stream) * (N::ONE / n(2))),
        }
    }
}

impl StateEncode for Tuning {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.speed.encode(digest);
        self.weights.encode(digest);
    }
    fn is_finite(&self) -> bool {
        self.speed.is_finite() && self.weights.is_finite()
    }
}
impl StateDecode for Tuning {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            speed: N::decode(reader)?,
            weights: <[N; 4]>::decode(reader)?,
        })
    }
}

/// What the trace gives each tick: where the herd's goal and the flock's goal stand.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Command {
    pub tick: u64,
    pub herd_goal: V,
    pub flock_goal: V,
}

/// The game's resources: this tick's goals.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Goals {
    herd: V,
    flock: V,
}

impl StateEncode for Goals {
    fn encode(&self, digest: &mut Digest<'_>) {
        words(self.herd).encode(digest);
        words(self.flock).encode(digest);
    }
    fn is_finite(&self) -> bool {
        words(self.herd).is_finite() && words(self.flock).is_finite()
    }
}
impl StateDecode for Goals {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            herd: vector(<[N; 3]>::decode(reader)?),
            flock: vector(<[N; 3]>::decode(reader)?),
        })
    }
}

/// What one tick showed, counted by the trace.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Observations {
    pub herd_counts: GatherCounts,
    pub flock_counts: GatherCounts,
    pub herd_centre: V,
    /// Farthest a herd member stands from the herd's centre, across the ground.
    pub herd_spread: N,
    /// Flyers below the ground.
    pub below_ground: u32,
    /// Flyers over the ridge below the band's floor.
    pub below_floor_over_ridge: u32,
    /// Flyers over the ridge's upper slopes.
    pub over_ridge: u32,
    /// Lowest height of a flyer above the ground below it, and that flyer's place.
    pub lowest: (N, V),
    pub parallel_jobs: usize,
}

#[derive(Clone, Copy, Default)]
struct Job {
    handle: Option<Handle>,
    slot: u32,
    me: Mover,
    tuning: Option<Tuning>,
    facing: V,
    intent: Intent,
}

#[derive(Clone, Copy, Default)]
struct Walker {
    handle: Option<Handle>,
    body: Body,
    intent: Intent,
    flyer: bool,
}

#[derive(Default)]
pub(super) struct Candidate {
    members: Vec<(u32, V)>,
    colliders: Vec<Collider>,
    movers: Vec<Mover>,
    index: ColliderIndex,
    pass: NeighbourPass,
    jobs: Vec<Job>,
    walkers: Vec<Walker>,
    intents: Vec<(Handle, Intent)>,
    bodies: Vec<(Handle, Body)>,
    goals: Goals,
    pub observations: Observations,
}

fn intents_batch(candidate: &Candidate) -> &dyn Any {
    &candidate.intents
}
fn bodies_batch(candidate: &Candidate) -> &dyn Any {
    &candidate.bodies
}

struct Permits {
    body: ReadPermit<Body>,
    tuning: ReadPermit<Tuning>,
    intent: ReadPermit<Intent>,
    write: WritePermit<Intent>,
}

pub(super) struct Scene {
    herd: Permits,
    flock: Permits,
    walk_intent: ReadPermit<Intent>,
    walk_body: ReadPermit<Body>,
    walk_write: WritePermit<Body>,
    level: FixedLevel,
    pub goals: Goals,
}

/// One group of the scene: which slots, how it gathers, and how a member steers.
#[derive(Clone, Copy)]
enum Kind {
    Herd,
    Flock,
}

impl Kind {
    fn slots(self) -> std::ops::Range<u32> {
        match self {
            Self::Herd => 0..HERD,
            Self::Flock => HERD..HERD + FLOCK,
        }
    }
    fn group(self) -> Group {
        match self {
            Self::Herd => Group {
                radius: n(6),
                count: 8,
            },
            Self::Flock => Group {
                radius: n(8),
                count: 7,
            },
        }
    }
    fn shape(self, centre: V) -> Shape {
        let radius = match self {
            Self::Herd => herd_radius(),
            Self::Flock => N::ONE / n(4),
        };
        Shape::Sphere {
            center: centre,
            radius,
        }
    }
}

fn ground(level: &FixedLevel, at: V) -> N {
    let x = at.x.clamp(n(-47), n(47));
    let z = at.z.clamp(n(-47), n(47));
    level
        .ground_height(x, z, 1)
        .expect("inside the query domain")
        .unwrap_or(N::ZERO)
}

impl Job {
    /// Steer one member from committed state and its neighbour list. Writes only its own intent.
    fn steer(
        &mut self,
        kind: Kind,
        list: &[thrum_npc::Neighbour],
        movers: &[Mover],
        goals: Goals,
        level: &FixedLevel,
    ) {
        let tuning = self.tuning.expect("every member is tuned");
        let first = kind.slots().start;
        let neighbour = |slot: u32| movers[(slot - first) as usize];
        let places = list.iter().map(|e| neighbour(e.slot).position);
        let velocities = list.iter().map(|e| neighbour(e.slot).velocity);
        let [goal, apart, heading, together] = tuning.weights;
        let me = self.me;
        let (wanted, limits) = match kind {
            Kind::Herd => {
                let target = V::new(goals.herd.x, me.position.y, goals.herd.z);
                let terms = [
                    Weighted {
                        weight: goal,
                        velocity: arrive(me.position, target, tuning.speed, n(4), dt()),
                    },
                    Weighted {
                        weight: apart * n(2),
                        velocity: keep_apart(me.position, places.clone(), n(2), tuning.speed),
                    },
                    Weighted {
                        weight: heading / n(2),
                        velocity: match_heading(velocities),
                    },
                    Weighted {
                        weight: together / n(2),
                        velocity: keep_together(me.position, places, n(6), tuning.speed),
                    },
                ];
                let limits =
                    Limits::new(tuning.speed, n(6), N::ONE / n(2), dt()).expect("herd limits");
                (flat(combine(&terms)), limits)
            }
            Kind::Flock => {
                // The highest of the ground below and the ground one and two seconds ahead.
                let ahead = flat(me.velocity);
                let height = ground(level, me.position)
                    .max(ground(level, me.position + ahead))
                    .max(ground(level, me.position + ahead * n(2)));
                let target = V::new(goals.flock.x, me.position.y, goals.flock.z);
                let terms = [
                    Weighted {
                        weight: goal,
                        velocity: seek(me.position, target, tuning.speed),
                    },
                    Weighted {
                        weight: apart * n(2),
                        velocity: keep_apart(me.position, places.clone(), n(3), tuning.speed),
                    },
                    Weighted {
                        weight: heading / n(2),
                        velocity: match_heading(velocities),
                    },
                    Weighted {
                        weight: together / n(2),
                        velocity: keep_together(me.position, places, n(8), tuning.speed),
                    },
                    Weighted {
                        weight: n(4),
                        velocity: altitude_band(me.position, height, band(), tuning.speed),
                    },
                ];
                let limits =
                    Limits::new(tuning.speed, n(12), N::ONE / n(2), dt()).expect("flock limits");
                (combine(&terms), limits)
            }
        };
        let velocity = limits.apply(me.velocity, wanted);
        self.intent = Intent::new(velocity, self.facing);
    }
}

impl Walker {
    /// The reference package's movement rule: the herd by SIM-3D's kinematic move, the flock by
    /// integration.
    fn walk(&mut self, level: &FixedLevel) {
        let velocity = self.intent.velocity;
        if self.flyer {
            self.body = Body {
                position: self.body.position + velocity * dt(),
                velocity,
            };
            return;
        }
        let start = self.body.position;
        let result = move_shape(
            Kind::Herd.shape(start),
            velocity * dt(),
            velocity,
            MoveScene {
                fixed: Some((level, 1)),
                indexes: &[],
            },
            MoveSettings {
                step_height: N::ONE / n(2),
                snap_distance: N::ONE,
                ..MoveSettings::default()
            },
        )
        .expect("valid herd move");
        self.body = Body {
            position: result.end,
            velocity: flat(result.velocity),
        };
    }
}

impl Scene {
    fn permits(&self, kind: Kind) -> &Permits {
        match kind {
            Kind::Herd => &self.herd,
            Kind::Flock => &self.flock,
        }
    }

    fn steer(
        &self,
        kind: Kind,
        world: &WorldRead<'_>,
        executor: Executor,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        let permits = self.permits(kind);
        let bodies = world.column(&permits.body)?;
        let tunings = world.column(&permits.tuning)?;
        let intents = world.column(&permits.intent)?;
        candidate.members.clear();
        candidate.colliders.clear();
        candidate.movers.clear();
        candidate.jobs.clear();
        for slot in kind.slots() {
            let handle = world.live_at_slot(slot).expect("seeded member").handle();
            let body = *bodies.at_slot(slot).expect("member body");
            let me = Mover {
                position: body.position,
                velocity: body.velocity,
            };
            candidate.members.push((slot, body.position));
            candidate.colliders.push(Collider {
                slot,
                shape: kind.shape(body.position),
            });
            candidate.movers.push(me);
            candidate.jobs.push(Job {
                handle: Some(handle),
                slot,
                me,
                tuning: tunings.at_slot(slot).copied(),
                facing: intents.at_slot(slot).expect("member intent").facing,
                intent: Intent::default(),
            });
        }
        candidate
            .index
            .build(&candidate.colliders)
            .expect("group index");
        let counts = candidate
            .pass
            .gather_3d(kind.group(), &candidate.index, &candidate.members, executor)
            .expect("neighbour pass");
        let goals = self.goals;
        let (pass, movers, level) = (&candidate.pass, &candidate.movers, &self.level);
        let first = kind.slots().start;
        executor.for_each_query_row(&mut candidate.jobs, |job| {
            let list = pass.list((job.slot - first) as usize);
            job.steer(kind, list, movers, goals, level);
        });
        match kind {
            Kind::Herd => candidate.observations.herd_counts = counts,
            Kind::Flock => candidate.observations.flock_counts = counts,
        }
        candidate.intents.clear();
        candidate.intents.extend(
            candidate
                .jobs
                .iter()
                .map(|job| (job.handle.expect("member handle"), job.intent)),
        );
        edits.push(Edit::replace_batch(&permits.write, intents_batch));
        Ok(())
    }

    fn herd(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        _: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        self.steer(Kind::Herd, world, executor, candidate, edits)
    }

    fn flock(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        _: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        self.steer(Kind::Flock, world, executor, candidate, edits)
    }

    fn walk(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        _: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        let bodies = world.column(&self.walk_body)?;
        let intents = world.column(&self.walk_intent)?;
        candidate.walkers.clear();
        for slot in 0..HERD + FLOCK {
            candidate.walkers.push(Walker {
                handle: Some(world.live_at_slot(slot).expect("seeded member").handle()),
                body: *bodies.at_slot(slot).expect("member body"),
                intent: *intents.at_slot(slot).expect("member intent"),
                flyer: slot >= HERD,
            });
        }
        let level = &self.level;
        executor.for_each_query_row(&mut candidate.walkers, |walker| walker.walk(level));
        candidate.bodies.clear();
        candidate.bodies.extend(
            candidate
                .walkers
                .iter()
                .map(|w| (w.handle.expect("member handle"), w.body)),
        );
        self.observe(executor, candidate);
        edits.push(Edit::replace_batch(&self.walk_write, bodies_batch));
        Ok(())
    }

    fn observe(&self, executor: Executor, candidate: &mut Candidate) {
        let herd = &candidate.walkers[..HERD as usize];
        let sum = herd
            .iter()
            .fold(V::ZERO, |sum, w| sum + flat(w.body.position));
        let centre = sum / n(i32::try_from(HERD).expect("small herd"));
        let observations = &mut candidate.observations;
        observations.herd_centre = centre;
        observations.herd_spread = herd
            .iter()
            .map(|w| (flat(w.body.position) - centre).length())
            .fold(N::ZERO, N::max);
        observations.lowest = (n(1000), V::ZERO);
        for walker in &candidate.walkers[HERD as usize..] {
            let p = walker.body.position;
            let below = ground(&self.level, p);
            if p.y - below < observations.lowest.0 {
                observations.lowest = (p.y - below, p);
            }
            observations.below_ground += u32::from(p.y <= below);
            let over_ridge = (p.z - n(RIDGE_Z)).abs() < n(7);
            observations.over_ridge += u32::from(over_ridge);
            observations.below_floor_over_ridge +=
                u32::from(over_ridge && p.y - below < band().floor);
        }
        observations.parallel_jobs = if executor.mode()
            == thrum_core::sim::ExecutionMode::RayonForced
            && !cfg!(target_arch = "wasm32")
        {
            candidate.walkers.len()
        } else {
            0
        };
    }
}

impl TickGame for Scene {
    type Error = RegisteredWorldError;
    type Candidate = Candidate;
    type ParallelOutput = ();
    fn reset_candidate(&self, candidate: &mut Candidate) {
        candidate.intents.clear();
        candidate.bodies.clear();
        candidate.goals = self.goals;
        candidate.observations = Observations::default();
    }
    fn reset_parallel_output(&self, (): &mut ()) {}
    fn profile_resources<'a>(&self, candidate: &'a Candidate) -> Option<&'a dyn StateDecode> {
        Some(&candidate.goals)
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
        self.goals = candidate.goals;
    }
}

impl HistoryGame for Scene {
    type HistoryState = Goals;
    type HistoryRecord = Command;
    type TickRequest = Command;
    fn history_revision(&self) -> u64 {
        0
    }
    fn history_state(&self) -> &Goals {
        &self.goals
    }
    fn restore_history_state(&mut self, state: &Goals) {
        self.goals = *state;
    }
    fn new_history_record(&self) -> Command {
        Command::default()
    }
    fn record_history_tick(&self, request: &Command, record: &mut Command) {
        *record = *request;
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
        self.goals = Goals {
            herd: record.herd_goal,
            flock: record.flock_goal,
        };
        Ok(())
    }
}

pub(super) fn setup(command: Command) -> (GameRuntime<Scene>, Scene, Candidate) {
    let mut registry = ComponentRegistry::default();
    let body = registry
        .register_profile::<Body>(ComponentSchemaId(1))
        .expect("body schema");
    let tuning = registry
        .register_profile::<Tuning>(ComponentSchemaId(2))
        .expect("tuning schema");
    let intent = registry
        .register_profile::<Intent>(ComponentSchemaId(3))
        .expect("intent schema");
    let read = |key| Access {
        key: AccessKey::Component(key),
        mode: AccessMode::Read,
    };
    let write = |key| Access {
        key: AccessKey::Component(key),
        mode: AccessMode::Write,
    };
    let steer = |id, callback| {
        RegisteredSystem::new(
            SystemSpec {
                id,
                stage: Stage::Simulate,
                after: vec![],
                accesses: vec![read(body), read(tuning), write(intent)],
            },
            callback,
        )
    };
    let mut runtime = GameRuntime::new_published_with_rule_boundaries(
        WorldEpoch(1),
        usize::try_from(HERD + FLOCK).expect("small capacity"),
        registry,
        vec![
            steer(HERD_SYSTEM, Scene::herd),
            steer(FLOCK_SYSTEM, Scene::flock),
            RegisteredSystem::new(
                SystemSpec {
                    id: WALK_SYSTEM,
                    stage: Stage::Simulate,
                    after: vec![HERD_SYSTEM, FLOCK_SYSTEM],
                    accesses: vec![write(body), read(intent)],
                },
                Scene::walk,
            ),
        ],
    )
    .expect("herd runtime");
    let permits = |id| Permits {
        body: runtime.read_permit(id).expect("body read"),
        tuning: runtime.read_permit(id).expect("tuning read"),
        intent: runtime.read_permit(id).expect("intent read"),
        write: runtime.write_permit(id).expect("intent write"),
    };
    let mut game = Scene {
        herd: permits(HERD_SYSTEM),
        flock: permits(FLOCK_SYSTEM),
        walk_intent: runtime.read_permit(WALK_SYSTEM).expect("walk intent"),
        walk_body: runtime.read_permit(WALK_SYSTEM).expect("walk body"),
        walk_write: runtime.write_permit(WALK_SYSTEM).expect("walk body write"),
        level: level(),
        goals: Goals {
            herd: command.herd_goal,
            flock: command.flock_goal,
        },
    };
    for id in 0..HERD + FLOCK {
        let stable = u128::from(id) + 1;
        let (body, tuning) = if id < HERD {
            let (row, column) = (id / 8, id % 8);
            let x = n(-30) + n(i32::try_from(column).expect("small")) * (n(3) / n(2));
            let z = n(-25) + n(i32::try_from(row).expect("small")) * (n(3) / n(2));
            let y = ground(&game.level, V::new(x, N::ZERO, z)) + herd_radius() + n(3) / n(256);
            (
                Body {
                    position: V::new(x, y, z),
                    velocity: V::ZERO,
                },
                Tuning::drawn(stable, n(4), N::ONE),
            )
        } else {
            let i = id - HERD;
            let (row, column) = (i / 8, i % 8);
            let x = n(-20) + n(i32::try_from(column).expect("small")) * n(2);
            let z = n(-2) + n(i32::try_from(row).expect("small")) * n(2);
            let y = ground(&game.level, V::new(x, N::ZERO, z)) + n(8);
            (
                Body {
                    position: V::new(x, y, z),
                    velocity: v(6, 0, 0),
                },
                Tuning::drawn(stable, n(8), n(2)),
            )
        };
        runtime
            .seed(StableId(stable), |writer| {
                writer.add(body)?;
                writer.add(tuning)?;
                writer.add(Intent::new(body.velocity, V::AXES[0]))?;
                Ok(())
            })
            .expect("seed member");
    }
    let mut candidate = Candidate::default();
    runtime.publish_initial(&mut game, &mut candidate);
    (runtime, game, candidate)
}
