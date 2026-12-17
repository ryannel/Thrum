//! The reference bank: a herd takes turns at three drinking spots on a river bank and a flock
//! takes turns at four perches on a stand of posts. Each animal's options are the scene's own,
//! scored through the engine's scored choice on its think cadence; each spot is a smart object's,
//! claimed and released through the engine's table.

use std::any::Any;

use thrum_core::{
    Handle, StableId, WorldEpoch,
    profile::{
        Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader, Vector,
        random,
    },
    sim::{
        Access, AccessKey, AccessMode, ComponentRegistry, ComponentSchemaId, Edit, EditWriter,
        ExecutionMode, Executor, GameRuntime, HistoryGame, ReadPermit, RegisteredSystem,
        RegisteredWorldError, Stage, SystemId, SystemSpec, TickGame, WorldRead, WritePermit,
    },
};
use thrum_npc::{
    About, AvoidRequest, AvoidSettings, AvoidancePass, Avoider, Cadence, Choice, ClaimEnd,
    ClaimEnded, ClaimRequests, Commitment, Curve, EdgeKind, EdgeList, Entity, Find, Group, Intent,
    Limits, Mind, Names, NeighbourPass, OptionId, Owner, Pose, Reason, Scoring, Spot, SpotRef,
    SpotTag, Spots, ThinkCounter, Why, arrive, think,
};
use thrum_sim3d::{Collider, ColliderIndex, Shape, Vector3 as V};

use crate::{
    level::{n, v},
    rules::Body,
};

/// Ground animals in the herd: slots 0 to 13.
pub const DEER: u32 = 14;
/// Birds in the flock: slots 14 to 23.
pub const BIRDS: u32 = 10;
const ANIMALS: u32 = DEER + BIRDS;
const SEED: u64 = 0x4241_4e4b;
const NEEDS: SystemId = SystemId(1);
const THINK: SystemId = SystemId(2);
const STEER: SystemId = SystemId(3);
const WALK: SystemId = SystemId(4);

/// What a spot is for.
const WATER: SpotTag = SpotTag::bit(0);
const PERCH_TAG: SpotTag = SpotTag::bit(1);
/// The three drinking places are pieces of the level, each with one spot; the posts are one
/// piece with four perches.
const DRINKING: [Owner; 3] = [Owner::Piece(0), Owner::Piece(1), Owner::Piece(2)];
const POSTS: Owner = Owner::Piece(3);
/// The drinking place the scene's rule closes while it is held.
const CLOSED: Owner = DRINKING[1];
/// The rule closes it at the first tick from this one that it is held, and opens it this many
/// ticks later.
const CLOSE_FROM: u64 = 300;
const CLOSED_FOR: u64 = 150;

/// The herd's options.
const GRAZE: OptionId = OptionId(0);
const GO: OptionId = OptionId(1);
const DRINK: OptionId = OptionId(2);
const WAIT: OptionId = OptionId(3);
/// The herd's option names, by option.
pub const HERD_OPTIONS: &[&str] = &["graze", "go to drink", "drink", "wait"];
/// The flock's options.
const CIRCLE: OptionId = OptionId(0);
const PERCH: OptionId = OptionId(1);
/// The flock's option names, by option.
pub const FLOCK_OPTIONS: &[&str] = &["circle", "perch"];
/// The events that mark an animal to think now.
const SPOT_CLOSED: u16 = 0;
const SPOT_TAKEN: u16 = 1;
const CALLED: u16 = 2;
const CAME_FREE: u16 = 3;
/// The names of the events, by number.
pub const EVENTS: &[&str] = &[
    "its spot closed",
    "its claim was refused",
    "called to the water",
    "a spot came free",
];

/// Think every five ticks, half a second, with a bonus of 0.15 and a minimum stay of four
/// seconds.
pub const CADENCE: u32 = 5;
/// The minimum stay, in ticks.
pub const STAY: u32 = 40;
fn mind() -> Mind<'static> {
    Mind {
        cadence: Cadence::every(CADENCE).expect("cadence"),
        commitment: Commitment {
            bonus: n(15) / n(100),
            stay: STAY,
        },
        events: EVENTS,
    }
}

pub(super) fn dt() -> N {
    N::ONE / n(10)
}
fn radius() -> N {
    N::ONE / n(2)
}
/// How near its spot an animal stands to be at it.
fn at_reach() -> N {
    N::ONE / n(4)
}
fn hundredths(value: i32) -> N {
    n(value) / n(100)
}

fn plane(value: V) -> Vector {
    Vector {
        x: value.x,
        y: value.z,
    }
}

fn flat(value: V) -> V {
    V::new(value.x, N::ZERO, value.z)
}

/// The scene's names for a record: its options and a label for each target.
pub fn names(deer: bool) -> Names<'static> {
    Names {
        options: if deer { HERD_OPTIONS } else { FLOCK_OPTIONS },
        about: &label,
    }
}

fn label(about: &About) -> String {
    match about {
        About::Spot(SpotRef {
            owner: Owner::Piece(3),
            index,
        }) => format!("at perch {index}"),
        About::Spot(SpotRef {
            owner: Owner::Piece(piece),
            ..
        }) => format!("at drinking spot {piece}"),
        About::Spot(spot) => format!("at {spot:?}"),
        About::Entity(entity) => format!("to animal {}", entity.0),
        About::Point { order, .. } => format!("to point {order}"),
        About::Percept { id, .. } => format!("percept {}", id.0),
        About::Nothing => String::new(),
    }
}

/// What an animal needs and how fast: a deer's thirst, a bird's tiredness, each from 0 to 1.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Need {
    pub level: N,
    pub rate: N,
    /// Times it finished drinking or perching.
    pub turns: u32,
}

impl StateEncode for Need {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.level.encode(digest);
        self.rate.encode(digest);
        self.turns.encode(digest);
    }
    fn is_finite(&self) -> bool {
        self.level.is_finite() && self.rate.is_finite()
    }
}
impl StateDecode for Need {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            level: N::decode(reader)?,
            rate: N::decode(reader)?,
            turns: u32::decode(reader)?,
        })
    }
}

/// What the trace gives each tick: the animal a call sends to the water, if any.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Command {
    pub tick: u64,
    pub call: Option<u32>,
}

/// The scene's resources, all world state: the spots, each group's think counter, the closing
/// rule's progress and this tick's call.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Shared {
    pub spots: Spots,
    counters: [ThinkCounter; 2],
    /// The tick the rule closed its drinking place, once it has.
    closed_at: Option<u64>,
    call: Option<u32>,
}

impl StateEncode for Shared {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.spots.encode(digest);
        self.counters.encode(digest);
        self.closed_at.is_some().encode(digest);
        self.closed_at.unwrap_or(0).encode(digest);
        self.call.is_some().encode(digest);
        self.call.unwrap_or(0).encode(digest);
    }
}
impl StateDecode for Shared {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let spots = Spots::decode(reader)?;
        let counters = <[ThinkCounter; 2]>::decode(reader)?;
        let closed = bool::decode(reader)?;
        let closed_at = u64::decode(reader)?;
        let called = bool::decode(reader)?;
        let call = u32::decode(reader)?;
        Ok(Self {
            spots,
            counters,
            closed_at: closed.then_some(closed_at),
            call: called.then_some(call),
        })
    }
}

/// What one tick showed, counted by the trace.
#[derive(Clone, Debug, Default)]
pub(super) struct Observations {
    /// Spots with two animals at them this tick.
    pub crowded: u32,
    /// Claims refused because an earlier animal took the spot.
    pub refused: u32,
    /// Animals that finished drinking or perching, by slot.
    pub finished: Vec<u32>,
    /// Holders told their spot closed.
    pub told_closed: Vec<u32>,
    /// Animals that chose again for that event.
    pub chose_after_closed: Vec<u32>,
    /// Claims granted on the spot of the claimer's winning candidate.
    pub claimed_target: u32,
    /// Claims granted this tick, by slot and spot.
    pub granted: Vec<(u32, SpotRef)>,
    /// Scorings that followed done inside what was the minimum stay.
    pub done_inside_stay: u32,
    /// Current options kept by the bonus, held by the stay, and changed on an event.
    pub kept_by_bonus: u32,
    pub held_by_stay: u32,
    pub changed_on_event: u32,
    /// Animals at their spot that moved.
    pub pushed: u32,
    /// Scorings this tick, with each record.
    pub whys: Vec<Why>,
    pub parallel_jobs: usize,
}

#[derive(Clone, Default)]
struct Job {
    handle: Option<Handle>,
    slot: u32,
    body: Body,
    need: Need,
    choice: Choice,
    /// The spot the animal holds when the pass starts.
    held: Option<SpotRef>,
    scored: bool,
    stood_before: u64,
    scoring: Scoring,
    why: Why,
    /// The claim this animal asked for in the pass, settled when the pass ends.
    requests: ClaimRequests,
    asked: Option<SpotRef>,
}

#[derive(Clone, Copy, Default)]
struct Mover {
    handle: Option<Handle>,
    body: Body,
    intent: Intent,
}

#[derive(Default)]
pub(super) struct Candidate {
    jobs: Vec<Job>,
    requests: ClaimRequests,
    events: Vec<ClaimEnded>,
    choices: Vec<(Handle, Choice)>,
    needs: Vec<(Handle, Need)>,
    intents: Vec<(Handle, Intent)>,
    bodies: Vec<(Handle, Body)>,
    movers: Vec<Mover>,
    index: ColliderIndex,
    colliders: Vec<Collider>,
    members: Vec<(u32, V)>,
    avoiders: Vec<Avoider>,
    requests_avoid: Vec<AvoidRequest>,
    rows: Vec<u32>,
    pass: NeighbourPass,
    avoidance: AvoidancePass,
    pub shared: Shared,
    pub observations: Observations,
    /// Keep every scoring's record.
    pub record: bool,
}

fn choices_batch(candidate: &Candidate) -> &dyn Any {
    &candidate.choices
}
fn needs_batch(candidate: &Candidate) -> &dyn Any {
    &candidate.needs
}
fn intents_batch(candidate: &Candidate) -> &dyn Any {
    &candidate.intents
}
fn bodies_batch(candidate: &Candidate) -> &dyn Any {
    &candidate.bodies
}

pub(super) struct Scene {
    needs_read: (ReadPermit<Body>, ReadPermit<Need>, ReadPermit<Choice>),
    needs_write: (WritePermit<Need>, WritePermit<Choice>),
    think_read: (ReadPermit<Body>, ReadPermit<Need>, ReadPermit<Choice>),
    think_write: WritePermit<Choice>,
    steer_read: (ReadPermit<Body>, ReadPermit<Choice>, ReadPermit<Intent>),
    steer_write: WritePermit<Intent>,
    walk_read: (ReadPermit<Body>, ReadPermit<Intent>, ReadPermit<Choice>),
    walk_write: WritePermit<Body>,
    walls: EdgeList,
    pub shared: Shared,
    pub record: bool,
}

fn is_deer(slot: u32) -> bool {
    slot < DEER
}

/// Where a deer grazes: its own place in the meadow behind the bank.
fn meadow(slot: u32) -> V {
    let stable = u128::from(slot) + 1;
    let x = n(-12) + random(SEED, 0, stable, 3) * n(24);
    let z = n(10) + random(SEED, 0, stable, 4) * n(7);
    V::new(x, radius(), z)
}

/// Where a deer waits for a spot: back from the bank, along it.
fn waiting(slot: u32) -> V {
    let i = i32::try_from(slot).expect("few deer");
    V::new(n(-11) + n(17) * n(i) / n(10), radius(), n(6))
}

/// The flock circles over the posts.
fn orbit_centre() -> V {
    v(22, 10, 24)
}

fn orbit_radius() -> N {
    n(12)
}

/// Every spot of the scene: the three drinking spots, then the four perches.
fn every_spot() -> impl Iterator<Item = SpotRef> {
    DRINKING
        .into_iter()
        .map(|owner| SpotRef { owner, index: 0 })
        .chain((0..4).map(|index| SpotRef {
            owner: POSTS,
            index,
        }))
}

/// Spot places: drinking spots at the water's edge facing the river, perches on the posts.
fn place_spots(spots: &mut Spots) {
    for (i, owner) in DRINKING.into_iter().enumerate() {
        let x = n(6) * (n(i32::try_from(i).expect("three")) - N::ONE);
        let pose = Pose {
            place: V::new(x, radius(), N::ONE),
            facing: v(0, 0, -1),
        };
        spots
            .place(owner, pose, &[Spot::at(V::ZERO, WATER)])
            .expect("drinking place");
    }
    let perches: Vec<Spot> = [(-3, 4), (-1, 5), (1, 4), (3, 5)]
        .into_iter()
        .map(|(x, y)| Spot::at(v(x, y, 0), PERCH_TAG))
        .collect();
    spots
        .place(POSTS, Pose::at(v(22, 0, 20)), &perches)
        .expect("posts");
}

impl Scene {
    /// Needs grow and are met, finished turns say done, the call and the closing rule mark
    /// animals to think, and an arrival marks it too.
    fn needs(
        &self,
        world: &WorldRead<'_>,
        _: Executor,
        tick: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        let bodies = world.column(&self.needs_read.0)?;
        let needs = world.column(&self.needs_read.1)?;
        let choices = world.column(&self.needs_read.2)?;
        let shared = &mut candidate.shared;
        let observations = &mut candidate.observations;
        candidate.needs.clear();
        candidate.choices.clear();
        let mut mine: Vec<(Handle, Need, Choice, Body)> = (0..ANIMALS)
            .map(|slot| {
                (
                    world.live_at_slot(slot).expect("animal").handle(),
                    *needs.at_slot(slot).expect("need"),
                    *choices.at_slot(slot).expect("choice"),
                    *bodies.at_slot(slot).expect("body"),
                )
            })
            .collect();
        let mut freed = false;
        for (slot, (_, need, choice, body)) in (0..).zip(mine.iter_mut()) {
            let held = shared.spots.held_by(Entity(slot)).next();
            let at = held.and_then(|spot| {
                let (place, _) = shared.spots.pose(spot)?;
                ((place - body.position).length() <= at_reach()).then_some(spot)
            });
            let using = match (at, choice.option) {
                (Some(_), Some(option)) => {
                    (is_deer(slot) && option == DRINK) || (!is_deer(slot) && option == PERCH)
                }
                _ => false,
            };
            if using {
                need.level =
                    (need.level - need.rate * n(if is_deer(slot) { 40 } else { 8 })).max(N::ZERO);
                if need.level <= hundredths(5) {
                    // Finished: say the option is done. The animal gives the spot back once it
                    // has stepped off it, so the next never walks into it.
                    choice.done();
                    need.turns += 1;
                    observations.finished.push(slot);
                }
            } else {
                need.level = (need.level + need.rate).min(N::ONE);
                // A deer that walked to its spot and stands at it has done going to drink.
                if at.is_some()
                    && is_deer(slot)
                    && choice.option == Some(GO)
                    && choice.wake.is_none()
                {
                    choice.done();
                }
            }
            if shared.call == Some(slot) {
                need.level = N::ONE;
                choice.think_now(CALLED);
            }
        }
        // The rule closes one drinking place while it is held, and opens it again later.
        let mut events = std::mem::take(&mut candidate.events);
        events.clear();
        if shared.closed_at.is_none()
            && tick >= CLOSE_FROM
            && shared
                .spots
                .holder(SpotRef {
                    owner: CLOSED,
                    index: 0,
                })
                .is_some()
        {
            shared.spots.close(CLOSED, None, &mut events);
            shared.closed_at = Some(tick);
        }
        if shared.closed_at == Some(tick.wrapping_sub(CLOSED_FOR)) {
            shared.spots.open(CLOSED, None);
            freed = true;
        }
        for event in &events {
            let slot = event.holder.0;
            mine[slot as usize].2.think_now(SPOT_CLOSED);
            observations.told_closed.push(slot);
        }
        candidate.events = events;
        if freed {
            for (_, _, choice, _) in &mut mine {
                if choice.option == Some(WAIT) {
                    choice.think_now(CAME_FREE);
                }
            }
        }
        for (handle, need, choice, _) in &mine {
            candidate.needs.push((*handle, *need));
            candidate.choices.push((*handle, *choice));
        }
        edits.push(Edit::replace_batch(&self.needs_write.0, needs_batch));
        edits.push(Edit::replace_batch(&self.needs_write.1, choices_batch));
        Ok(())
    }

    /// The think pass, over every animal on every worker; the claims it asks for are settled
    /// when it ends.
    fn think(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        tick: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        let bodies = world.column(&self.think_read.0)?;
        let needs = world.column(&self.think_read.1)?;
        let choices = world.column(&self.think_read.2)?;
        candidate.jobs.resize_with(ANIMALS as usize, Job::default);
        for (slot, job) in (0..).zip(candidate.jobs.iter_mut()) {
            job.handle = Some(world.live_at_slot(slot).expect("animal").handle());
            job.slot = slot;
            job.body = *bodies.at_slot(slot).expect("body");
            job.need = *needs.at_slot(slot).expect("need");
            job.choice = *choices.at_slot(slot).expect("choice");
            job.held = candidate.shared.spots.held_by(Entity(slot)).next();
            job.stood_before = tick.saturating_sub(job.choice.since);
        }
        let spots = &candidate.shared.spots;
        let mind = mind();
        executor.for_each_query_row(&mut candidate.jobs, |job| {
            let Job {
                slot,
                body,
                need,
                held,
                ..
            } = *job;
            job.scored = think(
                Entity(slot),
                &mut job.choice,
                tick,
                &mind,
                &mut job.scoring,
                |_, scoring| {
                    if is_deer(slot) {
                        score_deer(scoring, spots, slot, body, need.level, held);
                    } else {
                        score_bird(scoring, spots, slot, body, need.level, held);
                    }
                },
                Some(&mut job.why),
            );
            // A chosen spot the animal does not hold yet is claimed: a request, in this pass.
            job.asked = wanted(slot, &job.choice).filter(|&spot| held != Some(spot));
            if let Some(spot) = job.asked {
                job.requests.request(Entity(slot), spot);
            }
        });
        // Releases, then the claims asked for, settled in entity order, and their events.
        let observations = &mut candidate.observations;
        let shared = &mut candidate.shared;
        let mut freed = false;
        for job in &mut candidate.jobs {
            let off = |spot| {
                shared
                    .spots
                    .pose(spot)
                    .is_none_or(|(place, _)| (place - job.body.position).length() > N::ONE)
            };
            if let Some(held) = job.held
                && wanted(job.slot, &job.choice) != Some(held)
                && off(held)
            {
                shared.spots.release(held, Entity(job.slot));
                freed = true;
            }
            candidate.requests.append(&mut job.requests);
        }
        let mut events = std::mem::take(&mut candidate.events);
        events.clear();
        shared.spots.settle(&mut candidate.requests, &mut events);
        for job in &candidate.jobs {
            if let Some(spot) = job.asked
                && shared.spots.holder(spot) == Some(Entity(job.slot))
            {
                // The spot of its winning candidate.
                observations.claimed_target += 1;
                observations.granted.push((job.slot, spot));
            }
        }
        for event in &events {
            let job = &mut candidate.jobs[event.holder.0 as usize];
            if matches!(event.why, ClaimEnd::Settled | ClaimEnd::Taken) {
                observations.refused += 1;
            }
            job.choice.think_now(SPOT_TAKEN);
        }
        candidate.events = events;
        if freed {
            for job in &mut candidate.jobs {
                if job.choice.option == Some(WAIT) {
                    job.choice.think_now(CAME_FREE);
                }
            }
        }
        candidate.choices.clear();
        observations.whys.clear();
        for job in &candidate.jobs {
            candidate
                .choices
                .push((job.handle.expect("handle"), job.choice));
            if !job.scored {
                continue;
            }
            match job.why.reason {
                Some(Reason::Bonus) => observations.kept_by_bonus += 1,
                Some(Reason::Event(_)) if job.why.kept_by_bonus => {
                    observations.kept_by_bonus += 1;
                }
                Some(Reason::Stay) => observations.held_by_stay += 1,
                Some(Reason::Done) if job.stood_before < u64::from(STAY) => {
                    observations.done_inside_stay += 1;
                }
                _ => {}
            }
            if let Some(Reason::Event(event)) = job.why.reason {
                if job.choice.changed {
                    observations.changed_on_event += 1;
                }
                if event == EVENTS[usize::from(SPOT_CLOSED)] {
                    observations.chose_after_closed.push(job.slot);
                }
            }
            if candidate.record {
                observations.whys.push(job.why.clone());
            }
        }
        observations.parallel_jobs +=
            if executor.mode() == ExecutionMode::RayonForced && !cfg!(target_arch = "wasm32") {
                candidate.jobs.len()
            } else {
                0
            };
        edits.push(Edit::replace_batch(&self.think_write, choices_batch));
        Ok(())
    }

    /// Each animal's wanted velocity: to its spot, its waiting place, its grazing place or its
    /// circle, with avoidance among the herd. An animal at its spot holds still and avoids no one.
    fn steer(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        _: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        let bodies = world.column(&self.steer_read.0)?;
        let choices = world.column(&self.steer_read.1)?;
        let intents = world.column(&self.steer_read.2)?;
        let spots = &candidate.shared.spots;
        candidate.intents.clear();
        candidate.avoiders.clear();
        candidate.colliders.clear();
        candidate.members.clear();
        candidate.requests_avoid.clear();
        candidate.rows.clear();
        let limits = Limits::new(n(2), n(4), N::ONE / n(2), dt()).expect("deer limits");
        for slot in 0..ANIMALS {
            let body = *bodies.at_slot(slot).expect("body");
            let choice = *choices.at_slot(slot).expect("choice");
            let before = *intents.at_slot(slot).expect("intent");
            let handle = world.live_at_slot(slot).expect("animal").handle();
            let spot = match choice.about {
                About::Spot(spot) if spots.holder(spot) == Some(Entity(slot)) => spots.pose(spot),
                _ => None,
            };
            if !is_deer(slot) {
                candidate
                    .intents
                    .push((handle, fly(slot, body, choice, spot, before)));
                continue;
            }
            let (target, speed) = match (choice.option, spot) {
                (Some(GO | DRINK), Some((place, _))) => (place, n(2)),
                (Some(WAIT), _) => (waiting(slot), n(3) / n(2)),
                (Some(GRAZE), _) => (meadow(slot), N::ONE),
                _ => (body.position, N::ONE),
            };
            let at = spot.is_some_and(|(place, _)| (place - body.position).length() <= at_reach());
            let remaining = flat(target - body.position).length();
            candidate.avoiders.push(Avoider {
                position: plane(body.position),
                velocity: plane(body.velocity),
                radius: radius(),
                avoids: !at,
                priority: 0,
                order: slot,
                remaining,
            });
            candidate.colliders.push(Collider {
                slot,
                shape: Shape::Sphere {
                    center: body.position,
                    radius: radius(),
                },
            });
            if at {
                // At its spot: still, facing the water.
                let facing = spot.map_or(before.facing, |(_, facing)| facing);
                candidate.intents.push((
                    handle,
                    Intent {
                        velocity: V::ZERO,
                        facing,
                    },
                ));
                continue;
            }
            let wanted = arrive(
                body.position,
                flat(target) + V::new(N::ZERO, body.position.y, N::ZERO),
                speed,
                n(2),
                dt(),
            );
            let velocity = limits.apply(flat(body.velocity), flat(wanted));
            candidate.rows.push(slot);
            candidate.members.push((slot, body.position));
            candidate.requests_avoid.push(AvoidRequest {
                me: *candidate.avoiders.last().expect("this deer"),
                wanted: plane(velocity),
                speed: limits.speed(),
            });
            candidate
                .intents
                .push((handle, Intent::new(velocity, before.facing)));
        }
        candidate
            .index
            .build(&candidate.colliders)
            .expect("herd index");
        candidate
            .pass
            .gather_3d(
                Group {
                    radius: n(6),
                    count: 8,
                },
                &candidate.index,
                &candidate.members,
                executor,
            )
            .expect("neighbour pass");
        let avoiders = &candidate.avoiders;
        candidate
            .avoidance
            .solve(
                &candidate.requests_avoid,
                &candidate.pass,
                |entry| avoiders[entry.slot as usize],
                &self.walls,
                AvoidSettings::new(n(2), N::ONE, dt()).expect("avoidance settings"),
                executor,
            )
            .expect("avoidance");
        for (row, &slot) in candidate.rows.iter().enumerate() {
            let velocity = candidate.avoidance.answer(row).velocity;
            let (_, intent) = &mut candidate.intents[slot as usize];
            *intent = Intent::new(V::new(velocity.x, N::ZERO, velocity.y), intent.facing);
        }
        edits.push(Edit::replace_batch(&self.steer_write, intents_batch));
        Ok(())
    }

    /// The scene's movement rule: each animal moves by its own intent alone.
    fn walk(
        &self,
        world: &WorldRead<'_>,
        _: Executor,
        _: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        let bodies = world.column(&self.walk_read.0)?;
        let intents = world.column(&self.walk_read.1)?;
        let choices = world.column(&self.walk_read.2)?;
        candidate.movers.clear();
        for slot in 0..ANIMALS {
            candidate.movers.push(Mover {
                handle: Some(world.live_at_slot(slot).expect("animal").handle()),
                body: *bodies.at_slot(slot).expect("body"),
                intent: *intents.at_slot(slot).expect("intent"),
            });
        }
        let spots = &candidate.shared.spots;
        let observations = &mut candidate.observations;
        candidate.bodies.clear();
        let mut users: Vec<(SpotRef, u32)> = Vec::new();
        for (slot, mover) in (0..).zip(&candidate.movers) {
            let start = mover.body.position;
            let mut end = start + mover.intent.velocity * dt();
            if is_deer(slot) {
                end = V::new(end.x, radius(), end.z);
            }
            // An animal using its spot, drinking or perched, is moved by nothing but its own
            // intent, which is still.
            let choice = choices.at_slot(slot).expect("choice");
            let using = matches!(choice.option, Some(DRINK | PERCH))
                && wanted(slot, choice).is_some_and(|spot| {
                    spots.holder(spot) == Some(Entity(slot))
                        && spots
                            .pose(spot)
                            .is_some_and(|(place, _)| (place - start).length() <= at_reach())
                });
            if using {
                observations.pushed += u32::from(end != start);
            }
            // Every animal standing at a spot, holder or not.
            for spot in every_spot() {
                if let Some((place, _)) = spots.pose(spot)
                    && (place - end).length() <= at_reach()
                {
                    users.push((spot, slot));
                }
            }
            candidate.bodies.push((
                mover.handle.expect("handle"),
                Body {
                    position: end,
                    velocity: mover.intent.velocity,
                },
            ));
        }
        users.sort_unstable();
        observations.crowded = u32::try_from(
            users
                .windows(2)
                .filter(|pair| pair[0].0 == pair[1].0)
                .count(),
        )
        .expect("few spots");
        edits.push(Edit::replace_batch(&self.walk_write, bodies_batch));
        Ok(())
    }
}

/// The spot an animal's choice is about and wants to hold: a deer going to drink or drinking, a
/// bird perching.
fn wanted(slot: u32, choice: &Choice) -> Option<SpotRef> {
    match (choice.option, choice.about) {
        (Some(GO | DRINK), About::Spot(spot)) if is_deer(slot) => Some(spot),
        (Some(PERCH), About::Spot(spot)) if !is_deer(slot) => Some(spot),
        _ => None,
    }
}

/// A deer's candidates: graze, go to drink at each free drinking spot, drink at the spot it holds
/// and stands at, and wait when every spot is taken.
fn score_deer(
    scoring: &mut Scoring,
    spots: &Spots,
    slot: u32,
    body: Body,
    thirst: N,
    held: Option<SpotRef>,
) {
    let _ = scoring
        .score(GRAZE)
        .by(
            "thirst",
            thirst,
            Curve::falling(hundredths(30), hundredths(90)),
        )
        .by("grass", hundredths(70), Curve::plain());
    let mut free = 0;
    for owner in DRINKING {
        let question = Find::nearest(Entity(slot), WATER, body.position, n(80)).of(owner);
        if let Some(found) = spots.find(&question, |_| false) {
            free += 1;
            let distance = flat(found.place - body.position).length();
            let _ = scoring
                .score(GO)
                .about(About::Spot(found.spot))
                .by(
                    "thirst",
                    thirst,
                    Curve::rising(hundredths(30), hundredths(90)),
                )
                .by("distance", distance, Curve::falling(N::ZERO, n(40)));
        }
    }
    if let Some(spot) = held
        && let Some((place, _)) = spots.pose(spot)
        && (place - body.position).length() <= at_reach()
    {
        let _ = scoring.score(DRINK).about(About::Spot(spot)).by(
            "still thirsty",
            thirst,
            Curve::rising(N::ZERO, hundredths(6)),
        );
    }
    let taken = if free == 0 { N::ONE } else { N::ZERO };
    let _ = scoring
        .score(WAIT)
        .by(
            "thirst",
            thirst,
            Curve::rising(hundredths(40), hundredths(90)),
        )
        .by("all spots taken", taken, Curve::plain());
}

/// A bird's candidates: circle, or perch on the nearest free perch or the one it holds.
fn score_bird(
    scoring: &mut Scoring,
    spots: &Spots,
    slot: u32,
    body: Body,
    tiredness: N,
    held: Option<SpotRef>,
) {
    let _ = scoring
        .score(CIRCLE)
        .by(
            "tired",
            tiredness,
            Curve::falling(hundredths(20), hundredths(90)),
        )
        .by("open sky", hundredths(80), Curve::plain());
    let question = Find::nearest(Entity(slot), PERCH_TAG, body.position, n(80));
    let perch = match held {
        Some(spot) => spots.pose(spot).map(|(place, _)| (spot, place)),
        None => spots
            .find(&question, |_| false)
            .map(|found| (found.spot, found.place)),
    };
    if let Some((spot, place)) = perch {
        let distance = (place - body.position).length();
        if distance <= at_reach() {
            // On its perch it rests until rested.
            let _ = scoring.score(PERCH).about(About::Spot(spot)).by(
                "still tired",
                tiredness,
                Curve::rising(N::ZERO, hundredths(6)),
            );
        } else {
            let _ = scoring
                .score(PERCH)
                .about(About::Spot(spot))
                .by(
                    "tired",
                    tiredness,
                    Curve::rising(hundredths(30), hundredths(90)),
                )
                .by("distance", distance, Curve::falling(N::ZERO, n(80)));
        }
    }
}

/// A bird flies its circle, or to its perch and sits there facing out.
fn fly(slot: u32, body: Body, choice: Choice, spot: Option<(V, V)>, before: Intent) -> Intent {
    let limits = Limits::new(n(6), n(8), N::ONE, dt()).expect("bird limits");
    if let (Some(PERCH), Some((place, facing))) = (choice.option, spot) {
        if (place - body.position).length() <= at_reach() {
            return Intent {
                velocity: V::ZERO,
                facing,
            };
        }
        let wanted = arrive(body.position, place, n(5), n(4), dt());
        return Intent::new(limits.apply(body.velocity, wanted), before.facing);
    }
    // Circle: aim a quarter of a radian ahead of the bird's place on its own height of circle.
    let centre =
        orbit_centre() + V::new(N::ZERO, n(i32::try_from(slot % 3).expect("small")), N::ZERO);
    let from = flat(body.position - centre);
    let length = from.length();
    let around = if length > N::ZERO {
        from / length
    } else {
        v(1, 0, 0)
    };
    let along = V::new(-around.z, N::ZERO, around.x);
    let aim = centre + around * orbit_radius() + along * n(4);
    let wanted = arrive(body.position, aim, n(5), n(4), dt());
    Intent::new(limits.apply(body.velocity, wanted), before.facing)
}

impl TickGame for Scene {
    type Error = RegisteredWorldError;
    type Candidate = Candidate;
    type ParallelOutput = ();
    fn reset_candidate(&self, candidate: &mut Candidate) {
        candidate.shared.clone_from(&self.shared);
        candidate.record = self.record;
        candidate.choices.clear();
        candidate.needs.clear();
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
        self.shared.clone_from(&candidate.shared);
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
        self.shared.clone_from(state);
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
        self.shared.call = record.call;
        Ok(())
    }
}

fn seed(runtime: &mut GameRuntime<Scene>, scene: &mut Scene) {
    for slot in 0..ANIMALS {
        let stable = u128::from(slot) + 1;
        let draw = |stream: u32| random(SEED, 0, stable, stream);
        let deer = is_deer(slot);
        let group = usize::from(!deer);
        let choice = scene.shared.counters[group].join(0);
        let (position, need) = if deer {
            (
                meadow(slot),
                Need {
                    level: hundredths(20) + draw(1) * hundredths(50),
                    // Thirst grows at 0.008 to 0.016 a second.
                    rate: hundredths(8) / n(100) * (N::ONE + draw(2)),
                    turns: 0,
                },
            )
        } else {
            let k = i32::try_from(slot - DEER).expect("few birds");
            let around = thrum_core::profile::rotate_vector(
                n(k) / n(10),
                Vector {
                    x: N::ONE,
                    y: N::ZERO,
                },
            );
            (
                orbit_centre() + V::new(around.x, N::ZERO, around.y) * orbit_radius(),
                Need {
                    level: draw(1) * hundredths(60),
                    // Tiredness grows at 0.02 to 0.04 a second.
                    rate: hundredths(2) / n(10) * (N::ONE + draw(2)),
                    turns: 0,
                },
            )
        };
        let body = Body {
            position,
            velocity: V::ZERO,
        };
        runtime
            .seed(StableId(stable), |writer| {
                writer.add(body)?;
                writer.add(need)?;
                writer.add(choice)?;
                writer.add(Intent::new(V::ZERO, v(0, 0, -1)))?;
                Ok(())
            })
            .expect("seed animal");
    }
}

pub(super) fn setup(record: bool) -> (GameRuntime<Scene>, Scene, Candidate) {
    let mut registry = ComponentRegistry::default();
    let body = registry
        .register_profile::<Body>(ComponentSchemaId(1))
        .expect("body schema");
    let need = registry
        .register_profile::<Need>(ComponentSchemaId(6))
        .expect("need schema");
    let choice = registry
        .register_profile::<Choice>(ComponentSchemaId(7))
        .expect("choice schema");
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
    let mut runtime = GameRuntime::new_published_with_rule_boundaries(
        WorldEpoch(1),
        ANIMALS as usize,
        registry,
        vec![
            rule(
                NEEDS,
                vec![],
                vec![read(body), write(need), write(choice)],
                Scene::needs,
            ),
            rule(
                THINK,
                vec![NEEDS],
                vec![read(body), read(need), write(choice)],
                Scene::think,
            ),
            rule(
                STEER,
                vec![THINK],
                vec![read(body), read(choice), write(intent)],
                Scene::steer,
            ),
            rule(
                WALK,
                vec![STEER],
                vec![write(body), read(intent), read(choice)],
                Scene::walk,
            ),
        ],
    )
    .expect("bank runtime");
    let mut shared = Shared::default();
    place_spots(&mut shared.spots);
    let mut scene = Scene {
        needs_read: (
            runtime.read_permit(NEEDS).expect("needs body"),
            runtime.read_permit(NEEDS).expect("needs need"),
            runtime.read_permit(NEEDS).expect("needs choice"),
        ),
        needs_write: (
            runtime.write_permit(NEEDS).expect("needs write need"),
            runtime.write_permit(NEEDS).expect("needs write choice"),
        ),
        think_read: (
            runtime.read_permit(THINK).expect("think body"),
            runtime.read_permit(THINK).expect("think need"),
            runtime.read_permit(THINK).expect("think choice"),
        ),
        think_write: runtime.write_permit(THINK).expect("think write"),
        steer_read: (
            runtime.read_permit(STEER).expect("steer body"),
            runtime.read_permit(STEER).expect("steer choice"),
            runtime.read_permit(STEER).expect("steer intent"),
        ),
        steer_write: runtime.write_permit(STEER).expect("steer write"),
        walk_read: (
            runtime.read_permit(WALK).expect("walk body"),
            runtime.read_permit(WALK).expect("walk intent"),
            runtime.read_permit(WALK).expect("walk choice"),
        ),
        walk_write: runtime.write_permit(WALK).expect("walk write"),
        walls: EdgeList::new(EdgeKind::Wall, Vec::new()),
        shared,
        record,
    };
    seed(&mut runtime, &mut scene);
    let mut candidate = Candidate::default();
    runtime.publish_initial(&mut scene, &mut candidate);
    (runtime, scene, candidate)
}
