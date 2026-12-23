//! The reference watch (NPC WP5): a herd grazes on a heightfield beside a ridge and a wall; a
//! walker on another layer comes over the ridge, passes behind the wall, makes a noise and leaves;
//! the herd's rules raise the group's alarm from a percept, flee from its place and return once
//! the percept is forgotten.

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
    Cadence, Entity, Group, HearingEntry, Intent, Limits, Memory, MemoryConfig, NeighbourPass,
    Noise, Observer3d, Proximity, Region, SenseKind, SensePass, SenseState, SenseTarget3d,
    SenseWorld3d, Senses, Sight, Weighted, arrive, combine, flee, keep_apart, keep_together,
    stay_inside,
};
use thrum_sim3d::{
    Collider, ColliderIndex, FixedLevel, Heightfield, MoveScene, MoveSettings, PieceBuilder, Shape,
    Vector3 as V, move_shape,
};

use crate::{
    level::{CELL, ORIGIN, SAMPLES, n, v},
    rules::Body,
};

/// Ground animals in the watch herd: slots 0 to 23.
pub const WATCH_HERD: u32 = 24;
/// Entity id of the walker on the second layer.
pub const WALKER_ENTITY: Entity = Entity(100);
/// Line-of-sight ray allowance per tick, deliberately below the herd's size.
pub const RAY_ALLOWANCE: usize = 8;

const WALL_LAYER: u64 = 1 << 0;
const WALKER_LAYER: u64 = 1 << 1;
const NOISE_SNAP: u16 = 1;

const SENSE_AND_STEER: SystemId = SystemId(1);
const WALK: SystemId = SystemId(2);

fn dt() -> N {
    N::ONE / n(10)
}

fn radius() -> N {
    N::ONE / n(2)
}

fn home() -> V {
    v(0, 0, -10)
}

fn watch_senses() -> Senses {
    // Room for the whole herd, the walker and a noise, so that a percept ages out instead of
    // giving way to a neighbour.
    Senses::new(MemoryConfig::new(32, 60))
        .with_sight(Sight::new(n(30), N::ZERO, WALKER_LAYER, WALL_LAYER).expect("sight"))
        .with_hearing(HearingEntry::new(NOISE_SNAP))
        .with_proximity(Proximity::new(n(5)).expect("proximity"))
        .with_interval(Cadence::every(1).expect("interval"))
}

fn watch_limits() -> Limits {
    Limits::new(n(6), n(12), N::ONE / n(2), dt()).expect("limits")
}

/// Heightfield with ridge plus a solid wall between the herd (z = -10) and the ridge (z = 20).
fn watch_level() -> FixedLevel {
    let bump = |height: i32, reach: i32, squared: N| -> N {
        let reach = n(reach * reach);
        if squared >= reach {
            N::ZERO
        } else {
            n(height) * (N::ONE - squared / reach)
        }
    };
    let heights = (0..SAMPLES * SAMPLES)
        .map(|i| {
            let x = ORIGIN + CELL * (i % SAMPLES);
            let z = ORIGIN + CELL * (i / SAMPLES);
            let ridge = bump(10, 24, n((z - 20) * (z - 20)));
            let hill = bump(4, 14, n(x * x + (z + 20) * (z + 20)));
            hill.max(ridge)
        })
        .collect();
    let terrain = Heightfield::new(SAMPLES, SAMPLES, n(CELL), v(ORIGIN, 0, ORIGIN), heights)
        .expect("watch terrain");
    let mut builder = PieceBuilder::default();
    let terrain_piece = builder.heightfield(0, terrain).expect("terrain piece");
    let wall_piece = builder
        .solid_box(
            0,
            v(0, 4, 0),
            [
                V::new(n(5), N::ZERO, N::ZERO),
                V::new(N::ZERO, n(5), N::ZERO),
                V::new(N::ZERO, N::ZERO, N::ONE / n(2)),
            ],
        )
        .expect("wall piece");
    FixedLevel::assemble(&[terrain_piece, wall_piece])
}

fn ground_at(level: &FixedLevel, x: N, z: N) -> N {
    level
        .ground_height(x.clamp(n(-47), n(47)), z.clamp(n(-47), n(47)), WALL_LAYER)
        .ok()
        .flatten()
        .unwrap_or(N::ZERO)
}

/// One tick's recorded input to the watch scene.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Command {
    /// Tick number.
    pub tick: u64,
    /// Walker's horizontal position `(x, z)`.
    pub walker_xz: (N, N),
    /// Optional noise emitted this tick: `(position, radius, maker)`.
    pub noise: Option<(V, N, Option<Entity>)>,
}

/// Shared world state of the watch scene: memories, sense pass cursor, walker pose, and group alarm.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct SharedState {
    pub memories: Vec<Memory>,
    pub sense_state: SenseState,
    pub walker_pos: V,
    pub alarm: Option<V>,
}

impl StateEncode for SharedState {
    fn encode(&self, digest: &mut Digest<'_>) {
        let len = u32::try_from(self.memories.len()).unwrap_or(u32::MAX);
        len.encode(digest);
        for mem in &self.memories {
            mem.encode(digest);
        }
        self.sense_state.encode(digest);
        [self.walker_pos.x, self.walker_pos.y, self.walker_pos.z].encode(digest);
        match self.alarm {
            Some(p) => {
                1_u8.encode(digest);
                [p.x, p.y, p.z].encode(digest);
            }
            None => 0_u8.encode(digest),
        }
    }
}

impl StateDecode for SharedState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let len = usize::try_from(u32::decode(reader)?).map_err(|_| StateDecodeError::Invalid)?;
        let mut memories = Vec::with_capacity(len);
        for _ in 0..len {
            memories.push(Memory::decode(reader)?);
        }
        let sense_state = SenseState::decode(reader)?;
        let [wx, wy, wz] = <[N; 3]>::decode(reader)?;
        let alarm = match u8::decode(reader)? {
            0 => None,
            1 => {
                let [ax, ay, az] = <[N; 3]>::decode(reader)?;
                Some(V::new(ax, ay, az))
            }
            _ => return Err(StateDecodeError::Invalid),
        };
        Ok(Self {
            memories,
            sense_state,
            walker_pos: V::new(wx, wy, wz),
            alarm,
        })
    }
}

/// Witness counts collected for one tick.
#[derive(Clone, Debug, Default)]
pub(super) struct Observations {
    pub sight_formed: u64,
    pub hearing_formed: u64,
    pub proximity_formed: u64,
    pub rays_cast: u64,
    pub rays_blocked: u64,
    pub rays_deferred: u64,
    pub renewed: u64,
    pub forgotten: u64,
    pub alarm_active: bool,
    pub herd_centre: V,
    pub parallel_jobs: usize,
    pub total_percepts_formed: u64,
}

#[derive(Default)]
pub(super) struct Candidate {
    pub shared: SharedState,
    pub intents: Vec<(Handle, Intent)>,
    pub bodies: Vec<(Handle, Body)>,
    pub observations: Observations,
}

pub(super) struct Scene {
    pub level: FixedLevel,
    pub senses: Senses,
    pub limits: Limits,
    pub shared: SharedState,
    pub command: Command,
    read_body: ReadPermit<Body>,
    write_intent: WritePermit<Intent>,
    walk_body: ReadPermit<Body>,
    walk_intent: ReadPermit<Intent>,
    walk_write: WritePermit<Body>,
}

fn intent_of(candidate: &Candidate, index: usize) -> &dyn Any {
    &candidate.intents[index].1
}

fn body_of(candidate: &Candidate, index: usize) -> &dyn Any {
    &candidate.bodies[index].1
}

fn steer_herd(
    bodies: &[Body],
    np: &NeighbourPass,
    alarm: Option<V>,
    limits: Limits,
    executor: Executor,
) -> Vec<V> {
    let bounds = Region {
        low: v(-38, -20, -38),
        high: v(38, 30, -2),
    };
    let mut wants = vec![V::ZERO; bodies.len()];
    let mut jobs: Vec<(usize, &mut V)> = wants.iter_mut().enumerate().collect();
    executor.for_each_query_row(&mut jobs, |(i, want)| {
        let b = bodies[*i];
        let peers: Vec<V> = np
            .list(*i)
            .iter()
            .filter_map(|nb| bodies.get(nb.slot as usize).map(|other| other.position))
            .collect();

        let primary = if let Some(threat) = alarm {
            flee(b.position, threat, limits.speed())
        } else {
            arrive(b.position, home(), limits.speed(), n(4), dt())
        };
        let apart = keep_apart(b.position, peers.iter().copied(), n(2), limits.speed());
        let together = keep_together(b.position, peers.iter().copied(), n(8), limits.speed());
        let inside = stay_inside(b.position, bounds, n(2), limits.speed());

        let terms = [
            Weighted {
                weight: n(3),
                velocity: primary,
            },
            Weighted {
                weight: n(2),
                velocity: apart,
            },
            Weighted {
                weight: N::ONE,
                velocity: together,
            },
            Weighted {
                weight: n(4),
                velocity: inside,
            },
        ];
        let desired = combine(&terms);
        let flat = V::new(desired.x, N::ZERO, desired.z);
        **want = limits.apply(V::new(b.velocity.x, N::ZERO, b.velocity.z), flat);
    });
    wants
}

impl Scene {
    fn sense_and_steer(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        tick: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        let body_col = world.column(&self.read_body)?;
        let count = WATCH_HERD as usize;
        let mut handles = Vec::with_capacity(count);
        let mut bodies = Vec::with_capacity(count);
        for slot in 0..WATCH_HERD {
            let handle = world.live_at_slot(slot).expect("deer handle").handle();
            let body = *body_col.at_slot(slot).expect("deer body");
            handles.push(handle);
            bodies.push(body);
        }

        let mut shared = self.shared.clone();
        let (wx, wz) = self.command.walker_xz;
        let wy = ground_at(&self.level, wx, wz) + N::ONE;
        shared.walker_pos = V::new(wx, wy, wz);

        // Build herd collider index for neighbour pass + observer index.
        let herd_colliders: Vec<Collider> = bodies
            .iter()
            .enumerate()
            .map(|(i, b)| Collider {
                slot: u32::try_from(i).expect("slot"),
                shape: Shape::Sphere {
                    center: b.position + V::new(N::ZERO, N::ONE, N::ZERO),
                    radius: radius(),
                },
            })
            .collect();
        let mut herd_index = ColliderIndex::default();
        herd_index.build(&herd_colliders).expect("herd index");

        let members: Vec<(u32, V)> = bodies
            .iter()
            .enumerate()
            .map(|(i, b)| {
                (
                    u32::try_from(i).expect("slot"),
                    b.position + V::new(N::ZERO, N::ONE, N::ZERO),
                )
            })
            .collect();
        let mut np = NeighbourPass::default();
        np.gather_3d(
            Group {
                radius: n(8),
                count: 8,
            },
            &herd_index,
            &members,
            executor,
        )
        .expect("neighbour gather");

        let targets = [SenseTarget3d {
            entity: WALKER_ENTITY,
            position: shared.walker_pos,
            layer: WALKER_LAYER,
            visibility: N::ONE,
        }];
        let mut target_index = ColliderIndex::default();
        target_index
            .build(&[Collider {
                slot: 0,
                shape: Shape::Sphere {
                    center: shared.walker_pos,
                    radius: radius(),
                },
            }])
            .expect("target index");

        let noises: Vec<Noise> = self
            .command
            .noise
            .into_iter()
            .map(|(pos, rad, maker)| Noise::new(pos, rad, NOISE_SNAP, maker).expect("noise"))
            .collect();

        let observers: Vec<Observer3d<'_>> = bodies
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let facing = if b.velocity.length() > N::ONE / n(10) {
                    V::new(b.velocity.x, N::ZERO, b.velocity.z)
                } else {
                    v(0, 0, 1)
                };
                Observer3d {
                    entity: Entity(u32::try_from(i).expect("slot")),
                    position: b.position + V::new(N::ZERO, N::ONE, N::ZERO),
                    facing,
                    look: None,
                    number: u32::try_from(i).expect("slot"),
                    senses: &self.senses,
                    neighbours: np.list(i),
                }
            })
            .collect();

        let resolve = |nb: thrum_npc::Neighbour| -> Option<(Entity, V, u64)> {
            bodies.get(nb.slot as usize).map(|b| {
                (
                    Entity(nb.slot),
                    b.position + V::new(N::ZERO, N::ONE, N::ZERO),
                    1 << nb.layer,
                )
            })
        };

        let sense_world = SenseWorld3d {
            tick,
            think_cadence: Cadence::every(1).expect("cadence"),
            ray_allowance: RAY_ALLOWANCE,
            fixed: &self.level,
            target_index: &target_index,
            targets: &targets,
            observer_index: Some(&herd_index),
            noises: &noises,
            resolve_neighbour: Some(&resolve),
            custom_test: None,
        };

        let mut sense_pass = SensePass::new();
        let counts = sense_pass
            .step_3d(
                &sense_world,
                &mut shared.sense_state,
                &observers,
                &mut shared.memories,
                &mut [],
                executor,
            )
            .expect("sense pass");

        // Herd alarm rule: raise alarm from any percept of the walker or an unattributed noise;
        // clear once forgotten.
        let mut freshest: Option<(u64, V)> = None;
        for mem in &shared.memories {
            for p in mem.percepts() {
                let is_threat =
                    p.subject == Some(WALKER_ENTITY) || matches!(p.sense, SenseKind::Noise(_));
                if is_threat {
                    match freshest {
                        None => freshest = Some((p.tick, p.place)),
                        Some((best_t, _)) if p.tick > best_t => freshest = Some((p.tick, p.place)),
                        _ => {}
                    }
                }
            }
        }
        shared.alarm = freshest.map(|(_, place)| place);

        let wants = steer_herd(&bodies, &np, shared.alarm, self.limits, executor);

        candidate.observations.sight_formed = counts.sight_formed;
        candidate.observations.hearing_formed = counts.hearing_formed;
        candidate.observations.proximity_formed = counts.proximity_formed;
        candidate.observations.rays_cast = counts.rays_cast;
        candidate.observations.rays_blocked = counts.rays_blocked;
        candidate.observations.rays_deferred = counts.rays_deferred;
        candidate.observations.renewed = counts.renewed;
        candidate.observations.forgotten = counts.forgotten;
        candidate.observations.alarm_active = shared.alarm.is_some();
        candidate.observations.total_percepts_formed =
            counts.sight_formed + counts.hearing_formed + counts.proximity_formed;
        if executor.mode() == thrum_core::sim::ExecutionMode::RayonForced
            && !cfg!(target_arch = "wasm32")
        {
            candidate.observations.parallel_jobs += count;
        }

        candidate.shared = shared;
        candidate.intents.clear();
        for (i, (&handle, &want)) in handles.iter().zip(&wants).enumerate() {
            let facing = if want.length() > N::ONE / n(10) {
                want
            } else {
                v(0, 0, 1)
            };
            candidate.intents.push((handle, Intent::new(want, facing)));
            edits.push(Edit::replace(&self.write_intent, handle, i, intent_of));
        }
        Ok(())
    }

    fn walk(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        _tick: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        let bodies = world.column(&self.walk_body)?;
        let intents = world.column(&self.walk_intent)?;
        let count = WATCH_HERD as usize;
        let mut next: Vec<(Handle, Body, V)> = (0..WATCH_HERD)
            .map(|slot| {
                (
                    world.live_at_slot(slot).expect("deer handle").handle(),
                    *bodies.at_slot(slot).expect("deer body"),
                    intents.at_slot(slot).expect("deer intent").velocity,
                )
            })
            .collect();

        let level = &self.level;
        executor.for_each_query_row(&mut next, |(_, body, velocity)| {
            let start = body.position;
            let result = move_shape(
                Shape::Sphere {
                    center: start,
                    radius: radius(),
                },
                *velocity * dt(),
                *velocity,
                MoveScene {
                    fixed: Some((level, WALL_LAYER)),
                    indexes: &[],
                },
                MoveSettings {
                    step_height: N::ONE / n(2),
                    snap_distance: N::ONE,
                    ..MoveSettings::default()
                },
            )
            .expect("valid watch move");
            body.position = result.end;
            body.velocity = V::new(velocity.x, N::ZERO, velocity.z);
        });

        let mut sum = V::ZERO;
        candidate.bodies.clear();
        for (i, (handle, body, _)) in next.into_iter().enumerate() {
            sum = sum + body.position;
            candidate.bodies.push((handle, body));
            edits.push(Edit::replace(&self.walk_write, handle, i, body_of));
        }
        candidate.observations.herd_centre = sum / n(i32::try_from(count).expect("count"));
        Ok(())
    }
}

impl TickGame for Scene {
    type Error = RegisteredWorldError;
    type Candidate = Candidate;
    type ParallelOutput = ();

    fn reset_candidate(&self, candidate: &mut Candidate) {
        candidate.shared = self.shared.clone();
        candidate.intents.clear();
        candidate.bodies.clear();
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

/// Build the registered runtime, initial watch scene and candidate buffer.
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
        WATCH_HERD as usize,
        registry,
        vec![
            RegisteredSystem::new(
                SystemSpec {
                    id: SENSE_AND_STEER,
                    stage: Stage::Simulate,
                    after: vec![],
                    accesses: vec![read(body), write(intent)],
                },
                Scene::sense_and_steer,
            ),
            RegisteredSystem::new(
                SystemSpec {
                    id: WALK,
                    stage: Stage::Simulate,
                    after: vec![SENSE_AND_STEER],
                    accesses: vec![write(body), read(intent)],
                },
                Scene::walk,
            ),
        ],
    )
    .expect("watch runtime");

    let level = watch_level();
    let (wx, wz) = initial.walker_xz;
    let wy = ground_at(&level, wx, wz) + N::ONE;

    let mut scene = Scene {
        level,
        senses: watch_senses(),
        limits: watch_limits(),
        shared: SharedState {
            memories: vec![Memory::new(); WATCH_HERD as usize],
            sense_state: SenseState::new(),
            walker_pos: V::new(wx, wy, wz),
            alarm: None,
        },
        command: initial,
        read_body: runtime.read_permit(SENSE_AND_STEER).expect("body read"),
        write_intent: runtime.write_permit(SENSE_AND_STEER).expect("intent write"),
        walk_body: runtime.read_permit(WALK).expect("walk body read"),
        walk_intent: runtime.read_permit(WALK).expect("walk intent read"),
        walk_write: runtime.write_permit(WALK).expect("walk body write"),
    };

    for i in 0..WATCH_HERD {
        let col = i32::try_from(i % 6).expect("col") - 2;
        let row = i32::try_from(i / 6).expect("row");
        let x = n(col * 2);
        let z = n(-10 - row * 2);
        let y = ground_at(&scene.level, x, z) + radius() + n(3) / n(256);
        let stable = u128::from(i) + 1;
        runtime
            .seed(StableId(stable), |writer| {
                writer.add(Body {
                    position: V::new(x, y, z),
                    velocity: V::ZERO,
                })?;
                writer.add(Intent::new(V::ZERO, v(0, 0, 1)))?;
                Ok(())
            })
            .expect("seed deer");
    }

    let mut candidate = Candidate::default();
    runtime.publish_initial(&mut scene, &mut candidate);
    (runtime, scene, candidate)
}
