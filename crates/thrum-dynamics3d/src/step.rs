//! The 3D step: a soft-constraint solver with sub-steps in the portable rules profile.
//!
//! Each tick places every body's parts in `SIM-3D`'s derived `ColliderIndex`, wakes the sleeping
//! groups that something touched, finds the pairs of the bodies that move, and builds
//! feature-keyed four-point manifolds between them and against the `FixedLevel`. It solves those
//! contacts serially in canonical identity order, tests sensors by exact overlap, emits
//! partner-grouped events, and puts to sleep each group that has been still long enough. A tick
//! in which nothing moves ends as soon as it has seen that nothing changed.

mod cars;
mod events;
mod fast;
mod floor;
mod islands;
mod joints;
mod pairs;
mod seams;
mod solver;
mod touch;

use std::{fmt, ops::Range};

use thrum_core::{
    StableId,
    profile::{Number as N, StateEncode},
};
use thrum_sim3d::{Collider, ColliderIndex, FixedLevel, PartSlot, PlacedPart, Vector3, overlap};

pub use self::joints::JointBreak;
use self::{
    cars::Cars,
    events::{TouchingEntry, emit_partner_events, touching_entry},
    floor::{Floor, Loads},
    islands::End,
    joints::Joints,
    seams::Surface,
    solver::{Constraint, Motion, Rates, solve},
    touch::Given,
};
use crate::{
    Body, BodyKind, CarEntry, JointEntry, JointId,
    body::{Stillness, vec_is_finite},
    contacts::{
        ContactEntry, ContactEvent, ContactKey, Contacts, Pieces, Press, SensorOverlap,
        Surroundings,
    },
};

/// Overlap a resting contact is allowed.
const SLOP: N = N::literal(0.005);
/// Gap within which a pair keeps contact points before either moves.
const SPECULATIVE: N = N::literal(0.02);

/// Settings for one physics tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Tick duration in seconds.
    pub tick: N,
    /// Sub-steps per tick, from 1 to 64.
    pub substeps: u32,
    /// World gravity in metres per second squared.
    pub gravity: Vector3,
    /// Minimum summed normal impulse (N·s) required to emit a `Pressed` event.
    pub report_threshold: N,
    /// Declared maximum number of bodies admitted by a step.
    pub max_bodies: u32,
    /// Declared maximum number of active contact constraints admitted by a step.
    pub max_contact_pairs: u32,
    /// Declared maximum number of contact/sensor events emitted in one step.
    pub max_events: u32,
    /// A body is still while its furthest point keeps to within what this mean speed, in metres a
    /// second, covers in `sleep_delay`. A body that only rocks in place is still.
    pub sleep_speed: N,
    /// A group of touching bodies sleeps once every one has been still this many seconds.
    pub sleep_delay: N,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            tick: N::ONE / N::from_i32(60),
            substeps: 4,
            gravity: Vector3::new(N::ZERO, N::literal(-9.81), N::ZERO),
            report_threshold: N::literal(1.0e30),
            max_bodies: u32::MAX,
            max_contact_pairs: u32::MAX,
            max_events: u32::MAX,
            sleep_speed: N::literal(0.05),
            sleep_delay: N::literal(0.5),
        }
    }
}

impl Settings {
    /// Seconds in a sub-step.
    fn substep(&self) -> N {
        self.tick / N::from_i32(i32::try_from(self.substeps).expect("bounded substeps"))
    }
}

/// What a surface is to what touches it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// Friction coefficient, finite and non-negative.
    pub friction: N,
    /// Restitution coefficient, finite and in `[0, 1]`.
    pub restitution: N,
}

/// Fixed-level collision geometry and surface material supplied to [`BodyStep::step_with_level`].
#[derive(Clone, Copy)]
pub struct LevelInput<'a> {
    /// Immutable `SIM-3D` fixed level.
    pub level: &'a FixedLevel,
    /// Collision layer bitmask to visit.
    pub layers: u64,
    /// Surface friction coefficient (finite and non-negative).
    pub friction: N,
    /// Surface restitution coefficient (finite and in `[0, 1]`).
    pub restitution: N,
    /// Optional authoritative `u64` piece identities, one per `level.pieces()` entry and no two
    /// alike. Defaults to zero-based ordinals (`0, 1, 2, ...`) when `None`.
    ///
    /// Bodies asleep on a piece wake when its identity goes, and bodies near a new identity wake
    /// too. The step does not compare the pieces themselves, so a piece whose shape or place
    /// changes must take a new identity.
    ///
    /// With `None` the step sees only how many pieces there are. A change in their number wakes
    /// every sleeping body. Moving, reshaping, swapping or reordering pieces without changing
    /// their number is not noticed: a body asleep on one stays where it is, in mid-air if its
    /// floor has gone. Give identities to any level that changes while bodies stand on it.
    pub piece_ids: Option<&'a [u64]>,
    /// The material of each piece, one per `level.pieces()` entry. Every piece has the level's own
    /// `friction` and `restitution` when `None`. A piece whose material changes must take a new
    /// identity, as one whose shape does.
    pub materials: Option<&'a [Material]>,
}

impl LevelInput<'_> {
    /// Identity of the piece at a place in the level.
    fn piece_id(&self, piece: usize) -> u64 {
        self.piece_ids.map_or(piece as u64, |ids| ids[piece])
    }

    /// Material of the piece at a place in the level.
    fn material(&self, piece: usize) -> Material {
        let own = Material {
            friction: self.friction,
            restitution: self.restitution,
        };
        self.materials.map_or(own, |materials| materials[piece])
    }
}

/// One body paired with its stable identity.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyEntry {
    /// Stable identity governing solver order and contact keys.
    pub id: StableId,
    /// The body's state.
    pub body: Body,
}

/// The bodies of a world, the joints between them and the cars among them, as
/// [`BodyStep::step_joined`] moves them.
pub struct Joined<'a> {
    /// Every body, in any order.
    pub bodies: &'a mut [BodyEntry],
    /// Every joint, in any order.
    pub joints: &'a mut [JointEntry],
    /// Every car, in any order. One whose body is not there or not dynamic does nothing.
    pub cars: &'a mut [CarEntry],
}

/// A step refused before it changed anything.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StepError {
    /// Two bodies share a stable identity.
    Duplicate(StableId),
    /// A body is not finite, has an invalid pose/material, or has a placed part outside the domain.
    Body(StableId),
    /// Two joints share an identity, or a joint is one that cannot be: [`crate::Joint::check`]
    /// says why.
    Joint(JointId),
    /// Two cars share an identity, or a car is one that cannot be: [`crate::Car::check`] says why.
    Car(StableId),
    /// The tick, sub-steps, gravity, report threshold, sleep settings or level material is
    /// invalid, or the level's piece identities repeat or are not one for each piece.
    Settings,
    /// The body count exceeds the declared `Settings::max_bodies` capacity.
    BodyCapacity {
        /// Bodies supplied to the step.
        count: u32,
        /// Declared maximum allowed.
        limit: u32,
    },
    /// Active contact constraints exceed the declared `Settings::max_contact_pairs` capacity.
    ContactPairCapacity {
        /// Active contact constraints discovered in the step.
        count: u32,
        /// Declared maximum allowed.
        limit: u32,
    },
    /// Emitted events exceed the declared `Settings::max_events` capacity.
    EventCapacity {
        /// Events generated by the step.
        count: u32,
        /// Declared maximum allowed.
        limit: u32,
    },
}

impl fmt::Display for StepError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate(id) => write!(f, "duplicate body identity {}", id.0),
            Self::Body(id) => write!(f, "invalid body {}", id.0),
            Self::Joint(id) => write!(f, "invalid joint {} of {}", id.slot, id.owner.0),
            Self::Car(id) => write!(f, "invalid car {}", id.0),
            Self::Settings => f.write_str("invalid step settings"),
            Self::BodyCapacity { count, limit } => {
                write!(f, "body count {count} exceeds capacity limit {limit}")
            }
            Self::ContactPairCapacity { count, limit } => {
                write!(
                    f,
                    "contact pair count {count} exceeds capacity limit {limit}"
                )
            }
            Self::EventCapacity { count, limit } => {
                write!(f, "event count {count} exceeds capacity limit {limit}")
            }
        }
    }
}

impl std::error::Error for StepError {}

/// What the last step did, for tests, witnesses and costs. Not world state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepStats {
    /// Dynamic bodies the step moved.
    pub awake: usize,
    /// Dynamic bodies that slept through it.
    pub asleep: usize,
    /// Sleeping bodies it woke.
    pub woke: usize,
    /// Bodies that fell asleep at its end.
    pub slept: usize,
    /// Exact placed part shapes registered in the tick-start `ColliderIndex`.
    pub indexed_parts: usize,
    /// Pairs of parts and level primitives near enough to test.
    pub pairs: usize,
    /// Narrow-phase `contact_manifold` calls performed.
    pub manifold_tests: usize,
    /// Active contact constraints solved.
    pub active_constraints: usize,
    /// Contact points the solver solved.
    pub solved: usize,
    /// Joints solved.
    pub joints: usize,
    /// Cars driven.
    pub cars: usize,
    /// Partner-level contact and sensor events emitted.
    pub events: usize,
    /// The deepest overlap of any solved contact at the end of the step, in metres.
    pub deepest: N,
}

/// Reusable work for [`BodyStep::step`] and [`BodyStep::step_with_level`].
/// Holds nothing a later tick depends on.
#[derive(Default)]
pub struct BodyStep {
    /// Body indices in identity order. A body's place here is its rank.
    order: Vec<usize>,
    /// Identities, by rank.
    ids: Vec<StableId>,
    placed_scratch: Vec<PlacedPart>,
    placed_sensor_a: Vec<PlacedPart>,
    placed_sensor_b: Vec<PlacedPart>,
    index: ColliderIndex,
    placement: Placement,
    next_placement: Placement,
    /// When each body, by rank, began to move this tick: 0 for not at all, 1 from its start,
    /// 2 once another body struck it.
    waves: Vec<u8>,
    /// Whether each body, by rank, rests just as the last step left it.
    undisturbed: Vec<bool>,
    /// How many bodies the last step left at rest are gone, changed or replaced.
    disturbed: usize,
    /// Whether each body, by rank, is dynamic.
    dynamic: Vec<bool>,
    /// Whether each body, by rank, sleeps.
    asleep: Vec<bool>,
    /// How long each body, by rank, has been still.
    still: Vec<Option<Stillness>>,
    /// Island parents, by rank.
    parents: Vec<usize>,
    /// Least time still in each island, by root rank.
    least: Vec<N>,
    /// Ranks whose islands are to wake.
    stirred: Vec<usize>,
    surroundings: Surroundings,
    /// What each contact kept from the last tick joins, by its place in `Contacts`.
    ends: Vec<(Option<usize>, Option<End>)>,
    /// How far each body, by rank, can travel this tick, and once it is solved how far it went.
    margins: Vec<N>,
    /// Whether each body, by rank, went further than it was thought to.
    further: Vec<bool>,
    /// The middle of each part, by slot, and the radius of the largest ball about it in the part.
    hearts: Vec<(Vector3, N)>,
    /// Whether each body, by rank, starts the tick deep in something.
    sunk: Vec<bool>,
    /// Slots of two dynamic parts that may touch, the lesser first.
    pairs: Vec<(usize, usize)>,
    /// Slots of a dynamic part and a static or kinematic one that may touch, in that order.
    supports: Vec<(usize, usize)>,
    /// Ranks of a sensor and what it may overlap, the lesser first.
    sensor_pairs: Vec<(usize, usize)>,
    near: Vec<Surface>,
    constraints: Vec<Constraint>,
    motions: Vec<Motion>,
    /// The moving floor under each body, by rank, and what presses it down.
    floors: Vec<Option<Floor>>,
    loads: Vec<Loads>,
    joints: Joints,
    cars: Cars,
    next_entries: Vec<ContactEntry>,
    next_sensors: Vec<SensorOverlap>,
    next_left: Vec<BodyEntry>,
    touching_before: Vec<ContactKey>,
    touching_scratch: Vec<TouchingEntry>,
    pending_events: Vec<ContactEvent>,
    stats: StepStats,
}

/// Every body's parts where they stand, as the index holds them.
#[derive(Default)]
struct Placement {
    colliders: Vec<Collider>,
    slots: Vec<PartSlot>,
    /// Rank of the body that owns each slot.
    slot_ranks: Vec<usize>,
    /// First slot of each body, by rank, and past the last.
    starts: Vec<usize>,
}

impl BodyStep {
    /// Empty work buffers; they grow to the largest world stepped.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// What the last step did.
    pub fn stats(&self) -> StepStats {
        self.stats
    }

    /// Where the bodies that the last step moved pressed something, in a tick this long.
    pub fn presses(&self, tick: N) -> impl Iterator<Item = Press> + '_ {
        let contacts = self.constraints.iter();
        contacts.flat_map(move |contact| contact.pressed(&self.motions, tick))
    }

    /// The joints that broke in the last step, in identity order.
    pub fn breaks(&self) -> &[JointBreak] {
        &self.joints.breaks
    }

    /// The derived `SIM-3D` [`ColliderIndex`] containing every body's exact placed part shapes.
    pub fn index(&self) -> &ColliderIndex {
        &self.index
    }

    /// Map a `ColliderIndex` slot back to its owning `(body_id, part_id)`.
    pub fn resolve_slot(&self, slot: u32) -> Option<PartSlot> {
        self.placement.slots.get(slot as usize).copied()
    }

    /// All indexed part slot mappings in ascending slot order.
    pub fn slots(&self) -> &[PartSlot] {
        &self.placement.slots
    }

    /// Rebuild the derived `ColliderIndex` from the current body poses without stepping time.
    ///
    /// Preserves the previous index on refusal.
    ///
    /// # Errors
    /// Refuses duplicate identities, invalid bodies, or placed parts outside the query domain.
    ///
    /// # Panics
    /// More than `u32::MAX` placed parts.
    pub fn rebuild_index(&mut self, bodies: &[BodyEntry]) -> Result<(), StepError> {
        self.order_bodies(bodies)?;
        self.undisturbed.clear();
        self.undisturbed.resize(bodies.len(), false);
        self.refuse_invalid(bodies)?;
        self.place(bodies)
    }

    fn part_range(&self, rank: usize) -> Range<usize> {
        self.placement.starts[rank]..self.placement.starts[rank + 1]
    }

    /// Put the bodies in identity order and refuse a repeated one.
    fn order_bodies(&mut self, bodies: &[BodyEntry]) -> Result<(), StepError> {
        self.order.clear();
        self.order.extend(0..bodies.len());
        self.order.sort_unstable_by_key(|&index| bodies[index].id);
        self.ids.clear();
        self.ids
            .extend(self.order.iter().map(|&index| bodies[index].id));
        self.note_kinds(bodies);
        for pair in self.ids.windows(2) {
            if pair[0] == pair[1] {
                return Err(StepError::Duplicate(pair[0]));
            }
        }
        Ok(())
    }

    /// Find which bodies rest as the last step left them. A body says nothing of this itself: one
    /// that a step left at rest elsewhere, or under another identity, is new here.
    fn compare_with_last(&mut self, bodies: &[BodyEntry], contacts: &Contacts) {
        self.undisturbed.clear();
        let mut left = contacts.left.iter().peekable();
        for &index in &self.order {
            let entry = &bodies[index];
            while left.next_if(|left| left.id < entry.id).is_some() {}
            let as_left = left.next_if(|left| left.id == entry.id) == Some(entry);
            self.undisturbed.push(as_left && entry.body.rests());
        }
        let still = self.undisturbed.iter().filter(|&&still| still).count();
        self.disturbed = contacts.left.len() - still;
    }

    fn refuse_invalid(&self, bodies: &[BodyEntry]) -> Result<(), StepError> {
        for (&index, &undisturbed) in self.order.iter().zip(&self.undisturbed) {
            let entry = &bodies[index];
            // What rests as a step left it was valid then.
            if !undisturbed && !entry.body.is_valid() {
                return Err(StepError::Body(entry.id));
            }
        }
        Ok(())
    }

    /// Place every body's parts, and rebuild the index if any stands elsewhere than it holds.
    fn place(&mut self, bodies: &[BodyEntry]) -> Result<(), StepError> {
        let next = &mut self.next_placement;
        next.colliders.clear();
        next.slots.clear();
        next.slot_ranks.clear();
        next.starts.clear();
        for (rank, &index) in self.order.iter().enumerate() {
            let entry = &bodies[index];
            let body = &entry.body;
            self.placed_scratch.clear();
            body.shape()
                .place_parts(body.position, body.turn, &mut self.placed_scratch)
                .map_err(|_| StepError::Body(entry.id))?;
            next.starts.push(next.colliders.len());
            for &part in &self.placed_scratch {
                let slot = u32::try_from(next.colliders.len()).expect("placed part count fits u32");
                next.colliders.push(Collider {
                    slot,
                    shape: part.shape,
                });
                next.slots.push(PartSlot {
                    body_id: entry.id,
                    part_id: part.part_id,
                });
                next.slot_ranks.push(rank);
            }
        }
        next.starts.push(next.colliders.len());
        if next.colliders != self.placement.colliders {
            self.index
                .build(&next.colliders)
                .map_err(|error| match error {
                    thrum_sim3d::BuildError::SlotOrder(slot)
                    | thrum_sim3d::BuildError::Triangle(slot)
                    | thrum_sim3d::BuildError::InvalidShape(slot, _) => {
                        StepError::Body(next.slots[slot as usize].body_id)
                    }
                })?;
        }
        std::mem::swap(&mut self.placement, &mut self.next_placement);
        Ok(())
    }

    /// Advance every body one tick with no `FixedLevel` and discarding events.
    ///
    /// # Errors
    /// Same as [`Self::step_with_level`]. Nothing is changed on refusal.
    pub fn step(
        &mut self,
        settings: &Settings,
        bodies: &mut [BodyEntry],
        contacts: &mut Contacts,
    ) -> Result<(), StepError> {
        let mut ignored_events = Vec::new();
        self.step_with_level(0, settings, bodies, None, contacts, &mut ignored_events)
    }

    /// Advance every body one tick against optional `FixedLevel` geometry, update `contacts`,
    /// and append partner-grouped contact and sensor events to `events`.
    ///
    /// # Errors
    /// Invalid settings or level material, capacity overflow, a duplicate identity, or an
    /// invalid/out-of-domain body. Nothing is changed on refusal.
    ///
    /// # Panics
    /// More than `u32::MAX` bodies or placed parts.
    pub fn step_with_level(
        &mut self,
        tick: u64,
        settings: &Settings,
        bodies: &mut [BodyEntry],
        level: Option<LevelInput<'_>>,
        contacts: &mut Contacts,
        events: &mut Vec<ContactEvent>,
    ) -> Result<(), StepError> {
        let world = Joined {
            bodies,
            joints: &mut [],
            cars: &mut [],
        };
        self.step_joined(tick, settings, world, level, contacts, events)
    }

    /// Advance bodies, the joints between them and the cars among them one tick, as
    /// [`Self::step_with_level`] does bodies alone. A joint whose body is gone breaks, and so does
    /// one that carries more than it can: [`Self::breaks`] says which. A car uses up its wish.
    ///
    /// # Errors
    /// Same as [`Self::step_with_level`], and a joint or a car that cannot be. Nothing is changed
    /// on refusal.
    ///
    /// # Panics
    /// More than `u32::MAX` bodies or placed parts.
    pub fn step_joined(
        &mut self,
        tick: u64,
        settings: &Settings,
        world: Joined<'_>,
        level: Option<LevelInput<'_>>,
        contacts: &mut Contacts,
        events: &mut Vec<ContactEvent>,
    ) -> Result<(), StepError> {
        let Joined {
            bodies,
            joints,
            cars,
        } = world;
        Self::validate_inputs(settings, bodies, level)?;
        self.order_bodies(bodies)?;
        self.compare_with_last(bodies, contacts);
        self.refuse_invalid(bodies)?;
        self.order_joints(joints)?;
        self.order_cars(cars)?;
        self.note_surroundings(settings, level)?;
        self.place(bodies)?;
        self.stats = StepStats {
            indexed_parts: self.placement.slots.len(),
            ..StepStats::default()
        };
        let world = Joined {
            bodies,
            joints,
            cars,
        };
        if !self.wake(&world, level, contacts) {
            self.stats.asleep = self.asleep.iter().filter(|&&asleep| asleep).count();
            self.keep_surroundings(contacts);
            return Ok(());
        }

        self.measure_travel(settings, bodies);
        self.pairs.clear();
        self.supports.clear();
        self.sensor_pairs.clear();
        self.find_pairs(bodies, 1);
        self.wake_struck(settings, bodies, cars);
        self.start_motions(bodies);
        let rates = Rates::new(settings);
        self.start_joints(bodies, joints);
        self.start_cars(settings, bodies, cars, level);
        let given = Given {
            settings,
            rates: &rates,
            bodies,
            level,
        };
        self.find_contacts(&given, contacts)?;
        self.ride(settings, bodies);
        let (order, waves) = (&self.order, &self.waves);
        let movers = (0..order.len())
            .filter(|&rank| waves[rank] != 0)
            .map(|rank| (rank, &bodies[order[rank]].body))
            .filter(|(_, body)| body.kind() != BodyKind::Static);
        solve(
            settings,
            &rates,
            &movers,
            &mut self.motions,
            &mut self.constraints,
            &mut self.joints,
            &mut self.cars,
        );
        self.hold_carried(bodies);
        self.hold_hearts(&given);
        self.read_joints(settings, bodies, joints);
        self.read_cars(settings);
        self.evaluate_sensors(bodies, contacts)?;
        self.collect(tick, settings, contacts);

        let event_count = u32::try_from(self.pending_events.len()).expect("events fit u32");
        if event_count > settings.max_events {
            return Err(StepError::EventCapacity {
                count: event_count,
                limit: settings.max_events,
            });
        }
        self.sleep(settings, bodies);

        // Commit all mutations atomically now that every refusal check has passed.
        self.commit(bodies, contacts);
        self.commit_joints(joints, contacts);
        self.commit_cars(cars, contacts);
        events.extend_from_slice(&self.pending_events);
        Ok(())
    }

    fn start_motions(&mut self, bodies: &[BodyEntry]) {
        self.motions.clear();
        for (rank, &index) in self.order.iter().enumerate() {
            let body = &bodies[index].body;
            let moves = self.waves[rank] != 0 && body.kind() != BodyKind::Static;
            self.motions.push(if moves {
                Motion::new(body)
            } else {
                Motion::FIXED
            });
        }
        // Every level piece shares one rank, past the last body's.
        self.motions.push(Motion::FIXED);
    }

    fn commit(&mut self, bodies: &mut [BodyEntry], contacts: &mut Contacts) {
        std::mem::swap(&mut contacts.entries, &mut self.next_entries);
        std::mem::swap(&mut contacts.sensors, &mut self.next_sensors);
        for (rank, &index) in self.order.iter().enumerate() {
            let body = &mut bodies[index].body;
            let dynamic = body.kind() == BodyKind::Dynamic;
            if self.waves[rank] == 0 {
                self.stats.asleep += usize::from(self.asleep[rank]);
                continue;
            }
            if body.kind() != BodyKind::Static {
                let motion = &self.motions[rank];
                let (position, turn) = motion.place(body);
                body.position = position;
                body.turn = turn;
                body.linear = motion.linear;
                body.angular = motion.angular;
            }
            body.clear_applied();
            if dynamic {
                self.stats.awake += 1;
                body.wake();
                body.rides = self.rides(rank);
                body.set_stillness(self.still[rank]);
                if self.asleep[rank] {
                    body.fall_asleep();
                }
            }
        }
        self.keep_left(bodies, contacts);
        self.keep_surroundings(contacts);
        self.stats.active_constraints = self.constraints.len();
        self.stats.solved = self.constraints.iter().map(|c| c.points().len()).sum();
        self.stats.events = self.pending_events.len();
    }

    /// Record how this step leaves each body that sleeps or is not dynamic.
    fn keep_left(&mut self, bodies: &[BodyEntry], contacts: &mut Contacts) {
        let moved = |rank: usize| {
            let kind = bodies[self.order[rank]].body.kind();
            self.waves[rank] != 0 && kind != BodyKind::Dynamic
        };
        let same = (self.disturbed, self.stats.woke, self.stats.slept) == (0, 0, 0);
        if same && !(0..self.order.len()).any(moved) {
            return;
        }
        self.next_left.clear();
        let mut before = contacts.left.drain(..).peekable();
        for (rank, &index) in self.order.iter().enumerate() {
            let entry = &bodies[index];
            while before.next_if(|left| left.id < entry.id).is_some() {}
            let left = before.next_if(|left| left.id == entry.id);
            if self.waves[rank] == 0 {
                self.next_left.extend(left);
            } else if entry.body.kind() != BodyKind::Dynamic || self.asleep[rank] {
                self.next_left.push(entry.clone());
            }
        }
        drop(before);
        std::mem::swap(&mut contacts.left, &mut self.next_left);
    }

    /// Record what this step's sleepers rest in.
    fn keep_surroundings(&self, contacts: &mut Contacts) {
        if !self.asleep.contains(&true) {
            contacts.surroundings = None;
        } else if contacts.surroundings.as_ref() != Some(&self.surroundings) {
            contacts
                .surroundings
                .get_or_insert_default()
                .clone_from(&self.surroundings);
        }
    }

    fn validate_inputs(
        settings: &Settings,
        bodies: &[BodyEntry],
        level: Option<LevelInput<'_>>,
    ) -> Result<(), StepError> {
        let valid = settings.tick.is_finite()
            && settings.tick > N::ZERO
            && settings.substeps > 0
            && settings.substeps <= 64
            && vec_is_finite(settings.gravity)
            && settings.report_threshold.is_finite()
            && settings.report_threshold >= N::ZERO
            && settings.sleep_speed.is_finite()
            && settings.sleep_speed >= N::ZERO
            && settings.sleep_delay.is_finite()
            && settings.sleep_delay >= N::ZERO;
        if !valid {
            return Err(StepError::Settings);
        }
        if let Some(lv) = level {
            let own = Material {
                friction: lv.friction,
                restitution: lv.restitution,
            };
            let sound = |made: &Material| {
                made.friction.is_finite()
                    && made.friction >= N::ZERO
                    && made.restitution.is_finite()
                    && made.restitution >= N::ZERO
                    && made.restitution <= N::ONE
            };
            let lv_valid = sound(&own)
                && lv.materials.is_none_or(|made| {
                    made.len() == lv.level.pieces().len() && made.iter().all(sound)
                })
                && lv
                    .piece_ids
                    .is_none_or(|ids| ids.len() == lv.level.pieces().len());
            if !lv_valid {
                return Err(StepError::Settings);
            }
        }
        let body_count = u32::try_from(bodies.len()).expect("body count fits u32");
        if body_count > settings.max_bodies {
            return Err(StepError::BodyCapacity {
                count: body_count,
                limit: settings.max_bodies,
            });
        }
        Ok(())
    }

    fn evaluate_sensors(
        &mut self,
        bodies: &[BodyEntry],
        contacts: &Contacts,
    ) -> Result<(), StepError> {
        let mut next = std::mem::take(&mut self.next_sensors);
        next.clear();
        let rank = |id| self.ids.binary_search(&id).ok();
        next.extend(
            contacts
                .sensors
                .iter()
                .filter(|pair| rests(&self.waves, rank(pair.a), rank(pair.b).map(End::Body))),
        );
        for at in 0..self.sensor_pairs.len() {
            let (a, b) = self.sensor_pairs[at];
            let mut placed_a = std::mem::take(&mut self.placed_sensor_a);
            let mut placed_b = std::mem::take(&mut self.placed_sensor_b);
            self.place_after(bodies, a, &mut placed_a)?;
            self.place_after(bodies, b, &mut placed_b)?;
            let overlaps = placed_a.iter().any(|pa| {
                placed_b
                    .iter()
                    .any(|pb| overlap(pa.shape, pb.shape).unwrap_or(false))
            });
            if overlaps {
                next.push(SensorOverlap {
                    a: self.ids[a],
                    b: self.ids[b],
                });
            }
            self.placed_sensor_a = placed_a;
            self.placed_sensor_b = placed_b;
        }
        next.sort_unstable();
        next.dedup();
        self.next_sensors = next;
        Ok(())
    }

    /// Place a body's parts where the tick leaves it.
    fn place_after(
        &self,
        bodies: &[BodyEntry],
        rank: usize,
        out: &mut Vec<PlacedPart>,
    ) -> Result<(), StepError> {
        let entry = &bodies[self.order[rank]];
        let body = &entry.body;
        let (position, turn) = if self.waves[rank] == 0 || body.kind() == BodyKind::Static {
            (body.position, body.turn)
        } else {
            self.motions[rank].place(body)
        };
        out.clear();
        body.shape()
            .place_parts(position, turn, out)
            .map_err(|_| StepError::Body(entry.id))
    }

    /// Work out what touched, what to keep for the next tick and which events that makes.
    fn collect(&mut self, tick: u64, settings: &Settings, before: &Contacts) {
        self.next_entries.clear();
        self.touching_scratch.clear();
        self.touching_before.clear();
        let (waves, touching_before) = (&self.waves, &mut self.touching_before);
        let mut old = before.entries.iter().zip(&self.ends).peekable();
        // Contacts of a pair that does not move are kept as they were, and say nothing.
        let mut keep_until = |key: Option<ContactKey>, next: &mut Vec<ContactEntry>| {
            while let Some((entry, &(a, b))) =
                old.next_if(|(entry, _)| key.is_none_or(|key| entry.key <= key))
            {
                if rests(waves, a, b) {
                    next.push(*entry);
                } else if entry.touching {
                    touching_before.push(entry.key);
                }
            }
        };
        for contact in &self.constraints {
            keep_until(Some(contact.key), &mut self.next_entries);
            let entry = contact.kept();
            if entry.touching {
                self.touching_scratch.push(touching_entry(contact, &entry));
            }
            self.next_entries.push(entry);
            self.stats.deepest = self.stats.deepest.max(contact.overlap(&self.motions));
        }
        keep_until(None, &mut self.next_entries);

        emit_partner_events(
            tick,
            settings.report_threshold,
            &self.touching_before,
            &before.sensors,
            &self.touching_scratch,
            &self.next_sensors,
            &mut self.pending_events,
        );
    }
}

/// Whether neither end of a kept pair moves this tick, by `waves`, so that what is known about
/// the pair still holds.
fn rests(waves: &[u8], a: Option<usize>, b: Option<End>) -> bool {
    let still = |rank: usize| waves[rank] == 0;
    match (a, b) {
        (Some(a), Some(End::Body(b))) => still(a) && still(b),
        (Some(a), Some(End::Piece)) => still(a),
        _ => false,
    }
}
