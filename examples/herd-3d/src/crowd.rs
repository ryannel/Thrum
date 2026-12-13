//! The reference crowd: two herds of ground bodies walk through each other toward opposite
//! goals, then pass a line of wall edges through one gap, while a walker on another layer that
//! runs no avoidance crosses their way.

use std::any::Any;

use thrum_core::{
    Handle, StableId, WorldEpoch,
    profile::{
        Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader, Vector,
        folded_random,
    },
    sim::{
        Access, AccessKey, AccessMode, ComponentRegistry, ComponentSchemaId, Edit, EditWriter,
        Executor, GameRuntime, HistoryGame, ReadPermit, RegisteredSystem, RegisteredWorldError,
        Stage, SystemId, SystemSpec, TickGame, WorldRead, WritePermit,
    },
};
use thrum_npc::{
    AvoidCounts, AvoidRequest, AvoidSettings, AvoidancePass, Avoider, Edge, EdgeKind, EdgeList,
    Group, Intent, Limits, Mover, NeighbourPass, arrive, edge_distance,
};
use thrum_sim3d::{
    Collider, ColliderIndex, FixedLevel, Heightfield, MoveScene, MoveSettings, PieceBuilder, Shape,
    Vector3 as V, move_shape,
};

use crate::{
    level::{n, v},
    rules::Body,
};

/// Members of each herd.
pub(super) const MEMBERS: u32 = 50;
/// Slots: herd A, then herd B, then the walker.
pub(super) const WALKER: u32 = 2 * MEMBERS;
const SEED: u64 = 0x4352_4f57;
const STEER_A: SystemId = SystemId(1);
const STEER_B: SystemId = SystemId(2);
const WALK: SystemId = SystemId(3);
/// Half the gap's width: the gap is 3.6 units wide, narrower than four bodies.
const GAP_HALF: [i32; 2] = [9, 5];
/// Distance the run allows beyond the sums of radii or a radius from a wall edge.
pub(super) fn tolerance() -> N {
    N::ONE / n(1_000)
}
fn radius() -> N {
    N::ONE / n(2)
}
pub(super) fn dt() -> N {
    N::ONE / n(10)
}
fn gap_half() -> N {
    n(GAP_HALF[0]) / n(GAP_HALF[1])
}

/// The level: gentle ground swells under the herds' ways, on SIM-3D's heightfield.
fn level() -> FixedLevel {
    const SAMPLES: i32 = 25;
    let swell = |x: i32, z: i32| {
        let bump = |cx: i32, cz: i32, height: i32, reach: i32| {
            let squared = n((x - cx) * (x - cx) + (z - cz) * (z - cz));
            let reach = n(reach * reach);
            if squared >= reach {
                N::ZERO
            } else {
                n(height) * (N::ONE - squared / reach) / n(4)
            }
        };
        bump(0, -18, 3, 20) + bump(-24, 18, 2, 14) + bump(24, 18, 2, 14)
    };
    let heights = (0..SAMPLES * SAMPLES)
        .map(|i| swell(-48 + 4 * (i % SAMPLES), -48 + 4 * (i / SAMPLES)))
        .collect();
    let terrain =
        Heightfield::new(SAMPLES, SAMPLES, n(4), v(-48, 0, -48), heights).expect("crowd terrain");
    FixedLevel::assemble(&[PieceBuilder::default()
        .heightfield(0, terrain)
        .expect("terrain piece")])
}

fn ground(level: &FixedLevel, x: N, z: N) -> N {
    level
        .ground_height(x.clamp(n(-47), n(47)), z.clamp(n(-47), n(47)), 1)
        .expect("inside the query domain")
        .unwrap_or(N::ZERO)
}

/// The line of wall edges along z = 0, with its one gap about x = 0.
pub(super) fn walls() -> Vec<Edge> {
    let point = |x: N| Vector { x, y: N::ZERO };
    vec![
        Edge {
            a: point(n(-40)),
            b: point(-gap_half()),
        },
        Edge {
            a: point(gap_half()),
            b: point(n(40)),
        },
    ]
}

fn plane(value: V) -> Vector {
    Vector {
        x: value.x,
        y: value.z,
    }
}

fn words(value: V) -> [N; 3] {
    [value.x, value.y, value.z]
}

fn vector([x, y, z]: [N; 3]) -> V {
    V::new(x, y, z)
}

/// A member's own walking speed and its place in its herd's formation, drawn once.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Stride {
    speed: N,
    offset: [N; 2],
}

impl StateEncode for Stride {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.speed.encode(digest);
        self.offset.encode(digest);
    }
    fn is_finite(&self) -> bool {
        self.speed.is_finite() && self.offset.is_finite()
    }
}
impl StateDecode for Stride {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            speed: N::decode(reader)?,
            offset: <[N; 2]>::decode(reader)?,
        })
    }
}

/// Which leg of its way a member is on: through the other herd, through the gap, to its goal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Leg(u32);

impl StateEncode for Leg {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.0.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}
impl StateDecode for Leg {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self(u32::decode(reader)?))
    }
}

/// What the trace gives each tick: each herd's goal and the walker's velocity.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Command {
    pub tick: u64,
    pub goals: [V; 2],
    pub walker: V,
}

/// The game's resources: this tick's goals and walker velocity.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Orders {
    goals: [V; 2],
    walker: V,
}

impl StateEncode for Orders {
    fn encode(&self, digest: &mut Digest<'_>) {
        words(self.goals[0]).encode(digest);
        words(self.goals[1]).encode(digest);
        words(self.walker).encode(digest);
    }
    fn is_finite(&self) -> bool {
        words(self.goals[0]).is_finite()
            && words(self.goals[1]).is_finite()
            && words(self.walker).is_finite()
    }
}
impl StateDecode for Orders {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            goals: [
                vector(<[N; 3]>::decode(reader)?),
                vector(<[N; 3]>::decode(reader)?),
            ],
            walker: vector(<[N; 3]>::decode(reader)?),
        })
    }
}

/// What one tick showed, counted by the trace.
#[derive(Clone, Debug, Default)]
pub(super) struct Observations {
    /// Pairs of bodies, the walker among them, nearer than the sum of radii beyond the tolerance.
    pub overlaps: u32,
    /// Least gap between two discs this tick, and the slots of the pair.
    pub closest: N,
    pub closest_pair: [u32; 2],
    /// Bodies nearer a wall edge than their radius beyond the tolerance.
    pub wall_breaches: u32,
    /// Least distance from a body's centre to a wall edge less its radius.
    pub wall_closest: N,
    /// Queries each herd's pass made to each index it reads, its own first.
    pub queries: [[u64; 3]; 2],
    /// Neighbours, edges and solver steps each herd's avoidance read and took.
    pub work: [[u64; 3]; 2],
    /// Members of each herd beyond the wall on its goal's side, and on each leg.
    pub beyond: [u32; 2],
    /// Most a herd member's horizontal move differed from its avoidance velocity times the tick.
    pub slip: N,
    pub parallel_jobs: usize,
}

#[derive(Clone, Copy, Default)]
struct Job {
    handle: Option<Handle>,
    me: Mover,
    stride: Stride,
    leg: Leg,
    facing: V,
    request: AvoidRequest,
}

#[derive(Clone, Copy, Default)]
struct Walker {
    handle: Option<Handle>,
    body: Body,
    intent: Intent,
    trace: Option<V>,
    slip: N,
}

#[derive(Default)]
pub(super) struct Candidate {
    members: Vec<(u32, V)>,
    indexes: [ColliderIndex; 3],
    colliders: Vec<Collider>,
    avoiders: Vec<Avoider>,
    pass: NeighbourPass,
    avoidance: AvoidancePass,
    jobs: Vec<Job>,
    requests: Vec<AvoidRequest>,
    walkers: Vec<Walker>,
    intents: Vec<(Handle, Intent)>,
    legs: Vec<(Handle, Leg)>,
    bodies: Vec<(Handle, Body)>,
    orders: Orders,
    pub observations: Observations,
}

fn intents_batch(candidate: &Candidate) -> &dyn Any {
    &candidate.intents
}
fn legs_batch(candidate: &Candidate) -> &dyn Any {
    &candidate.legs
}
fn bodies_batch(candidate: &Candidate) -> &dyn Any {
    &candidate.bodies
}

struct Permits {
    body: ReadPermit<Body>,
    stride: ReadPermit<Stride>,
    leg: ReadPermit<Leg>,
    intent: ReadPermit<Intent>,
    write_intent: WritePermit<Intent>,
    write_leg: WritePermit<Leg>,
}

pub(super) struct Scene {
    herds: [Permits; 2],
    walk_intent: ReadPermit<Intent>,
    walk_body: ReadPermit<Body>,
    walk_write: WritePermit<Body>,
    level: FixedLevel,
    walls: EdgeList,
    pub orders: Orders,
}

/// Where each herd crosses to before it turns for the gap.
fn crossing(herd: usize) -> V {
    if herd == 0 {
        v(8, 0, -16)
    } else {
        v(-8, 0, -16)
    }
}

/// Just beyond the gap.
fn through() -> V {
    v(0, 0, 4)
}

fn herd_slots(herd: usize) -> std::ops::Range<u32> {
    let first = u32::try_from(herd).expect("two herds") * MEMBERS;
    first..first + MEMBERS
}

fn group() -> Group {
    Group {
        radius: n(6),
        count: 10,
    }
}

fn settings() -> AvoidSettings {
    AvoidSettings::new(n(2), N::ONE, dt()).expect("avoidance settings")
}

/// The leg a member of a herd is on after its committed place, and where it heads.
fn heading(herd: usize, p: V, leg: Leg, stride: Stride, orders: Orders) -> (Leg, V) {
    let mut leg = leg;
    let crossed = if herd == 0 { p.x >= n(3) } else { p.x <= n(-3) };
    if leg == Leg(0) && crossed {
        leg = Leg(1);
    }
    if leg == Leg(1) && p.z >= n(3) / n(2) {
        leg = Leg(2);
    }
    let offset = V::new(stride.offset[0], N::ZERO, stride.offset[1]);
    let target = match leg.0 {
        0 => crossing(herd) + offset,
        1 => through(),
        _ => orders.goals[herd] + offset,
    };
    (leg, target)
}

impl Job {
    /// The leg the member is on after this tick's committed place, and where it heads.
    fn target(&self, herd: usize, orders: Orders) -> (Leg, V) {
        heading(herd, self.me.position, self.leg, self.stride, orders)
    }

    /// Steer from committed state: arrive at the leg's target, within the member's limits.
    fn steer(&mut self, herd: usize, orders: Orders) {
        let (leg, target) = self.target(herd, orders);
        self.leg = leg;
        let me = self.me;
        let flat = V::new(target.x, me.position.y, target.z);
        let wanted = arrive(me.position, flat, self.stride.speed, n(2), dt());
        let limits =
            Limits::new(self.stride.speed, n(6), N::ONE / n(2), dt()).expect("crowd limits");
        let flat_velocity = V::new(me.velocity.x, N::ZERO, me.velocity.z);
        let velocity = limits.apply(flat_velocity, V::new(wanted.x, N::ZERO, wanted.z));
        self.request.wanted = plane(velocity);
        self.request.speed = limits.speed();
    }
}

impl Walker {
    /// The reference package's movement rule: a member by SIM-3D's kinematic move over the
    /// heightfield, stepping and snapping to the ground; the walker by the trace's velocity, held
    /// to the ground.
    fn walk(&mut self, level: &FixedLevel) {
        let start = self.body.position;
        if let Some(velocity) = self.trace {
            let x = start.x + velocity.x * dt();
            let z = start.z + velocity.z * dt();
            self.body = Body {
                position: V::new(x, ground(level, x, z) + radius(), z),
                velocity,
            };
            return;
        }
        let velocity = self.intent.velocity;
        let result = move_shape(
            Shape::Sphere {
                center: start,
                radius: radius(),
            },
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
        .expect("valid crowd move");
        let moved = result.end - start;
        let slip = V::new(
            moved.x - velocity.x * dt(),
            N::ZERO,
            moved.z - velocity.z * dt(),
        );
        self.slip = slip.length();
        self.body = Body {
            position: result.end,
            velocity: V::new(velocity.x, N::ZERO, velocity.z),
        };
    }
}

impl Candidate {
    /// Write the pass's answers as intents, with each member's leg, and count its work.
    fn record(&mut self, herd: usize, counts: AvoidCounts) {
        let queries = self.pass.layer_queries();
        self.observations.queries[herd] = [queries[0], queries[1], queries[2]];
        self.observations.work[herd] = [counts.neighbours, counts.edges, counts.steps];
        self.intents.clear();
        self.legs.clear();
        for (row, job) in self.jobs.iter().enumerate() {
            let velocity = self.avoidance.answer(row).velocity;
            let handle = job.handle.expect("member handle");
            self.intents.push((
                handle,
                Intent::new(V::new(velocity.x, N::ZERO, velocity.y), job.facing),
            ));
            self.legs.push((handle, job.leg));
        }
    }
}

impl Scene {
    fn steer(
        &self,
        herd: usize,
        world: &WorldRead<'_>,
        executor: Executor,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        let permits = &self.herds[herd];
        let bodies = world.column(&permits.body)?;
        let strides = world.column(&permits.stride)?;
        let legs = world.column(&permits.leg)?;
        let intents = world.column(&permits.intent)?;
        // Every body's committed state, by slot, as avoidance reads a neighbour.
        candidate.avoiders.clear();
        for slot in 0..=WALKER {
            let body = *bodies.at_slot(slot).expect("body");
            // How far a member has left to the place it heads for; the walker heads for none.
            let remaining = if slot == WALKER {
                N::ZERO
            } else {
                let herd = usize::try_from(slot / MEMBERS).expect("two herds");
                let stride = *strides.at_slot(slot).expect("stride");
                let leg = *legs.at_slot(slot).expect("leg");
                let (_, target) = heading(herd, body.position, leg, stride, self.orders);
                let left = plane(target - body.position);
                (left.x * left.x + left.y * left.y).sqrt()
            };
            candidate.avoiders.push(Avoider {
                position: plane(body.position),
                velocity: plane(body.velocity),
                radius: radius(),
                avoids: slot != WALKER,
                priority: 0,
                order: slot,
                remaining,
            });
        }
        // One index for this herd, one for the other herd and one for the walker's layer.
        let other = 1 - herd;
        let layers = [herd_slots(herd), herd_slots(other), WALKER..WALKER + 1];
        for (index, slots) in candidate.indexes.iter_mut().zip(layers) {
            candidate.colliders.clear();
            candidate.colliders.extend(slots.map(|slot| Collider {
                slot,
                shape: Shape::Sphere {
                    center: bodies.at_slot(slot).expect("body").position,
                    radius: radius(),
                },
            }));
            index.build(&candidate.colliders).expect("crowd index");
        }
        candidate.members.clear();
        candidate.jobs.clear();
        for slot in herd_slots(herd) {
            let body = *bodies.at_slot(slot).expect("member body");
            let me = Mover {
                position: body.position,
                velocity: body.velocity,
            };
            candidate.members.push((slot, body.position));
            candidate.jobs.push(Job {
                handle: Some(world.live_at_slot(slot).expect("member").handle()),
                me,
                stride: *strides.at_slot(slot).expect("stride"),
                leg: *legs.at_slot(slot).expect("leg"),
                facing: intents.at_slot(slot).expect("intent").facing,
                request: AvoidRequest {
                    me: candidate.avoiders[slot as usize],
                    ..AvoidRequest::default()
                },
            });
        }
        let [own, first, second] = &candidate.indexes;
        candidate
            .pass
            .gather_3d_layers(group(), own, &[first, second], &candidate.members, executor)
            .expect("neighbour pass");
        let orders = self.orders;
        executor.for_each_query_row(&mut candidate.jobs, |job| job.steer(herd, orders));
        candidate.requests.clear();
        candidate
            .requests
            .extend(candidate.jobs.iter().map(|job| job.request));
        let avoiders = &candidate.avoiders;
        let counts = candidate
            .avoidance
            .solve(
                &candidate.requests,
                &candidate.pass,
                |entry| avoiders[entry.slot as usize],
                &self.walls,
                settings(),
                executor,
            )
            .expect("avoidance");
        candidate.record(herd, counts);
        edits.push(Edit::replace_batch(&permits.write_intent, intents_batch));
        edits.push(Edit::replace_batch(&permits.write_leg, legs_batch));
        Ok(())
    }

    fn herd_a(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        _: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        self.steer(0, world, executor, candidate, edits)
    }

    fn herd_b(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        _: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        self.steer(1, world, executor, candidate, edits)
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
        for slot in 0..=WALKER {
            candidate.walkers.push(Walker {
                handle: Some(world.live_at_slot(slot).expect("seeded body").handle()),
                body: *bodies.at_slot(slot).expect("body"),
                intent: intents.at_slot(slot).copied().unwrap_or_default(),
                trace: (slot == WALKER).then_some(self.orders.walker),
                slip: N::ZERO,
            });
        }
        let level = &self.level;
        executor.for_each_query_row(&mut candidate.walkers, |walker| walker.walk(level));
        candidate.bodies.clear();
        candidate.bodies.extend(
            candidate
                .walkers
                .iter()
                .map(|w| (w.handle.expect("handle"), w.body)),
        );
        self.observe(executor, candidate);
        edits.push(Edit::replace_batch(&self.walk_write, bodies_batch));
        Ok(())
    }

    fn observe(&self, executor: Executor, candidate: &mut Candidate) {
        let walkers = &candidate.walkers;
        let observations = &mut candidate.observations;
        observations.closest = n(1000);
        observations.wall_closest = n(1000);
        observations.overlaps = 0;
        observations.wall_breaches = 0;
        observations.beyond = [0; 2];
        observations.slip = walkers.iter().map(|w| w.slip).fold(N::ZERO, N::max);
        for (a, first) in walkers.iter().enumerate() {
            let p = plane(first.body.position);
            for (b, second) in walkers.iter().enumerate().skip(a + 1) {
                let q = plane(second.body.position);
                let (dx, dy) = (q.x - p.x, q.y - p.y);
                let gap = (dx * dx + dy * dy).sqrt() - radius() - radius();
                if gap < observations.closest {
                    observations.closest = gap;
                    let slot = |i: usize| u32::try_from(i).expect("few bodies");
                    observations.closest_pair = [slot(a), slot(b)];
                }
                observations.overlaps += u32::from(gap < -tolerance());
            }
            if first.trace.is_some() {
                continue;
            }
            for edge in self.walls.edges() {
                let distance = edge_distance(p, *edge) - radius();
                observations.wall_closest = observations.wall_closest.min(distance);
                observations.wall_breaches += u32::from(distance < -tolerance());
            }
            let herd = a / MEMBERS as usize;
            let goal = self.orders.goals[herd];
            let goal_side = (goal.z > N::ZERO) == (p.y > N::ZERO);
            observations.beyond[herd] += u32::from(goal_side && p.y.abs() > radius());
        }
        observations.parallel_jobs = if executor.mode()
            == thrum_core::sim::ExecutionMode::RayonForced
            && !cfg!(target_arch = "wasm32")
        {
            walkers.len()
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
        candidate.legs.clear();
        candidate.bodies.clear();
        candidate.orders = self.orders;
        candidate.observations = Observations::default();
    }
    fn reset_parallel_output(&self, (): &mut ()) {}
    fn profile_resources<'a>(&self, candidate: &'a Candidate) -> Option<&'a dyn StateDecode> {
        Some(&candidate.orders)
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
        self.orders = candidate.orders;
    }
}

impl HistoryGame for Scene {
    type HistoryState = Orders;
    type HistoryRecord = Command;
    type TickRequest = Command;
    fn history_revision(&self) -> u64 {
        0
    }
    fn history_state(&self) -> &Orders {
        &self.orders
    }
    fn restore_history_state(&mut self, state: &Orders) {
        self.orders = *state;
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
        self.orders = Orders {
            goals: record.goals,
            walker: record.walker,
        };
        Ok(())
    }
}

/// Where the walker starts.
pub(super) fn walker_start() -> V {
    v(-30, 0, 9)
}

/// Seed both herds in blocks facing each other, and the walker.
fn seed(runtime: &mut GameRuntime<Scene>, game: &Scene, command: Command) {
    let spacing = n(8) / n(5);
    for id in 0..=WALKER {
        let stable = u128::from(id) + 1;
        if id == WALKER {
            let start = walker_start();
            let body = Body {
                position: V::new(
                    start.x,
                    ground(&game.level, start.x, start.z) + radius(),
                    start.z,
                ),
                velocity: command.walker,
            };
            runtime
                .seed(StableId(stable), |writer| {
                    writer.add(body)?;
                    Ok(())
                })
                .expect("seed walker");
            continue;
        }
        let herd = usize::try_from(id / MEMBERS).expect("two herds");
        let i = id % MEMBERS;
        let (row, column) = (
            n(i32::try_from(i / 10).expect("small")),
            n(i32::try_from(i % 10).expect("small")),
        );
        // A block of ten across and five deep, facing the other herd.
        let side = if herd == 0 { -N::ONE } else { N::ONE };
        let x = side * (n(14) + row * spacing);
        let z = n(-16) + (column - n(9) / n(2)) * spacing;
        let draw = |stream: u32| folded_random(SEED, 0, stable, stream) - N::ONE / n(2);
        let stride = Stride {
            speed: n(3) + draw(0) / n(2),
            offset: [-side * row * spacing, (column - n(9) / n(2)) * spacing],
        };
        let body = Body {
            position: V::new(x, ground(&game.level, x, z) + radius() + n(3) / n(256), z),
            velocity: V::ZERO,
        };
        let facing = V::new(-side, N::ZERO, N::ZERO);
        runtime
            .seed(StableId(stable), |writer| {
                writer.add(body)?;
                writer.add(stride)?;
                writer.add(Leg(0))?;
                writer.add(Intent::new(V::ZERO, facing))?;
                Ok(())
            })
            .expect("seed member");
    }
}

pub(super) fn setup(command: Command) -> (GameRuntime<Scene>, Scene, Candidate) {
    let mut registry = ComponentRegistry::default();
    let body = registry
        .register_profile::<Body>(ComponentSchemaId(1))
        .expect("body schema");
    let intent = registry
        .register_profile::<Intent>(ComponentSchemaId(3))
        .expect("intent schema");
    let stride = registry
        .register_profile::<Stride>(ComponentSchemaId(4))
        .expect("stride schema");
    let leg = registry
        .register_profile::<Leg>(ComponentSchemaId(5))
        .expect("leg schema");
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
                accesses: vec![read(body), read(stride), write(leg), write(intent)],
            },
            callback,
        )
    };
    let mut runtime = GameRuntime::new_published_with_rule_boundaries(
        WorldEpoch(1),
        usize::try_from(WALKER + 1).expect("small capacity"),
        registry,
        vec![
            steer(STEER_A, Scene::herd_a),
            steer(STEER_B, Scene::herd_b),
            RegisteredSystem::new(
                SystemSpec {
                    id: WALK,
                    stage: Stage::Simulate,
                    after: vec![STEER_A, STEER_B],
                    accesses: vec![write(body), read(intent)],
                },
                Scene::walk,
            ),
        ],
    )
    .expect("crowd runtime");
    let permits = |id| Permits {
        body: runtime.read_permit(id).expect("body read"),
        stride: runtime.read_permit(id).expect("stride read"),
        leg: runtime.read_permit(id).expect("leg read"),
        intent: runtime.read_permit(id).expect("intent read"),
        write_intent: runtime.write_permit(id).expect("intent write"),
        write_leg: runtime.write_permit(id).expect("leg write"),
    };
    let mut game = Scene {
        herds: [permits(STEER_A), permits(STEER_B)],
        walk_intent: runtime.read_permit(WALK).expect("walk intent"),
        walk_body: runtime.read_permit(WALK).expect("walk body"),
        walk_write: runtime.write_permit(WALK).expect("walk body write"),
        level: level(),
        walls: EdgeList::new(EdgeKind::Wall, walls()),
        orders: Orders {
            goals: command.goals,
            walker: command.walker,
        },
    };
    seed(&mut runtime, &game, command);
    let mut candidate = Candidate::default();
    runtime.publish_initial(&mut game, &mut candidate);
    (runtime, game, candidate)
}
