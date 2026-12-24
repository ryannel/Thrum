//! Sleeping islands: what wakes a resting group, and when a group falls asleep.
//!
//! An island is a set of dynamic bodies joined through their contacts, their joints and the wheels
//! that stand on them. Static and kinematic bodies, level pieces and sensors join nothing, so two
//! stacks on one floor are two islands.
use thrum_core::profile::Number as N;
use thrum_sim3d::{Vector3, contact_manifold};

use super::{BodyEntry, BodyStep, Joined, LevelInput, Pieces, SPECULATIVE, Settings, StepError};
use crate::{
    BodyKind, CarEntry,
    body::Stillness,
    contacts::{ContactTarget, Contacts},
};

fn root(parents: &mut [usize], mut rank: usize) -> usize {
    while parents[rank] != rank {
        let parent = parents[rank];
        parents[rank] = parents[parent];
        rank = parent;
    }
    rank
}

/// Join two islands. The lesser rank is the root, so islands do not depend on the order
/// of joins.
pub(super) fn join(parents: &mut [usize], a: usize, b: usize) {
    let (a, b) = (root(parents, a), root(parents, b));
    if a != b {
        parents[a.max(b)] = a.min(b);
    }
}

/// How much faster than the mean a still body's furthest point may move for a moment. It keeps a
/// push that a rule has just given a still body from being lost to sleep.
const SLEEP_PEAK: N = N::literal(4.0);

impl BodyStep {
    fn separate(&mut self) {
        self.parents.clear();
        self.parents.extend(0..self.order.len());
    }

    /// Mark which bodies move this tick, waking each sleeping island that a rule touched or that
    /// rested on something changed or gone. Returns whether the tick has anything to do.
    pub(super) fn wake(
        &mut self,
        world: &Joined<'_>,
        level: Option<LevelInput<'_>>,
        contacts: &Contacts,
    ) -> bool {
        let bodies = &*world.bodies;
        self.asleep.clear();
        self.waves.clear();
        self.still.clear();
        let mut stirred = std::mem::take(&mut self.stirred);
        stirred.clear();
        for (rank, &index) in self.order.iter().enumerate() {
            let body = &bodies[index].body;
            let undisturbed = self.undisturbed[rank];
            let asleep = body.is_asleep();
            if asleep && !undisturbed {
                stirred.push(rank);
            }
            self.asleep.push(asleep);
            self.waves.push(u8::from(!asleep && !undisturbed));
            self.still.push(body.stillness());
        }
        if self.asleep.contains(&true) {
            self.wake_over_changed_ground(level, contacts, &mut stirred);
        }

        self.separate();
        self.find_ends(contacts);
        let mut parted = self.disturbed > 0;
        for &(a, b) in &self.ends {
            match (a, b) {
                (Some(a), Some(End::Body(b))) => {
                    if self.asleep[a] && self.asleep[b] {
                        join(&mut self.parents, a, b);
                    } else if self.asleep[a] && self.waves[b] != 0 {
                        stirred.push(a);
                    } else if self.asleep[b] && self.waves[a] != 0 {
                        stirred.push(b);
                    }
                }
                (Some(_), Some(End::Piece)) => {}
                (Some(left), None) | (None, Some(End::Body(left))) => {
                    parted = true;
                    if self.asleep[left] {
                        stirred.push(left);
                    }
                }
                (None, _) => parted = true,
            }
        }
        parted |= contacts.sensors.iter().any(|pair| {
            self.ids.binary_search(&pair.a).is_err() || self.ids.binary_search(&pair.b).is_err()
        });
        parted |= self.wake_joined(world.joints, contacts, &mut stirred);
        parted |= self.wake_cars(world.cars, contacts, &mut stirred);
        self.wake_islands(&stirred, 1);
        self.stirred = stirred;
        parted || self.waves.iter().any(|&wave| wave != 0)
    }

    /// Note the gravity and level this step runs under, and refuse a level that gives two pieces
    /// one identity.
    pub(super) fn note_surroundings(
        &mut self,
        settings: &Settings,
        level: Option<LevelInput<'_>>,
    ) -> Result<(), StepError> {
        let now = &mut self.surroundings;
        now.gravity = settings.gravity;
        now.friction = level.map_or(N::ZERO, |level| level.friction);
        now.restitution = level.map_or(N::ZERO, |level| level.restitution);
        now.layers = level.map_or(0, |level| level.layers);
        let Some(named) = level.and_then(|level| level.piece_ids) else {
            let count = level.map_or(0, |level| level.level.pieces().len());
            now.pieces = Pieces::Counted(count as u64);
            return Ok(());
        };
        let mut ids = match std::mem::take(&mut now.pieces) {
            Pieces::Named(ids) => ids,
            Pieces::Counted(_) => Vec::new(),
        };
        ids.clear();
        ids.extend_from_slice(named);
        ids.sort_unstable();
        let repeats = ids.windows(2).any(|pair| pair[0] == pair[1]);
        now.pieces = Pieces::Named(ids);
        if repeats {
            Err(StepError::Settings)
        } else {
            Ok(())
        }
    }

    /// Wake what the change in gravity or level since the last step reaches. A named piece that
    /// is gone wakes what rested on it, and a new one wakes what it touches. When the number of
    /// unnamed pieces changes any of them may be another, so everything wakes.
    fn wake_over_changed_ground(
        &self,
        level: Option<LevelInput<'_>>,
        contacts: &Contacts,
        stirred: &mut Vec<usize>,
    ) {
        let now = &self.surroundings;
        if contacts.surroundings.as_ref() == Some(now) {
            return;
        }
        let was = contacts.surroundings.as_ref().filter(|was| {
            (was.gravity, was.friction, was.restitution, was.layers)
                == (now.gravity, now.friction, now.restitution, now.layers)
                && matches!(
                    (&was.pieces, &now.pieces),
                    (Pieces::Named(_), Pieces::Named(_))
                )
        });
        let sleepers = (0..self.order.len()).filter(|&rank| self.asleep[rank]);
        let Some(was) = was else {
            stirred.extend(sleepers);
            return;
        };
        let Some(level) = level else {
            return;
        };
        let is_new = |piece: usize| !was.pieces.has(level.piece_id(piece));
        if !(0..level.level.pieces().len()).any(is_new) {
            return;
        }
        let near = Vector3::new(SPECULATIVE, SPECULATIVE, SPECULATIVE);
        for rank in sleepers {
            for part in &self.placement.colliders[self.part_range(rank)] {
                let (min, max) = part.shape.bounds();
                level
                    .level
                    .visit_primitives(min - near, max + near, level.layers, |id, _| {
                        if is_new(id.piece) {
                            stirred.push(rank);
                        }
                    });
            }
        }
    }

    /// Find what each kept contact joins: its bodies or level piece, if still in the world.
    fn find_ends(&mut self, contacts: &Contacts) {
        self.ends.clear();
        let (ids, pieces) = (&self.ids, &self.surroundings.pieces);
        // The contacts come in the order of their first body, as the bodies do.
        let mut rank = 0;
        self.ends.extend(contacts.entries.iter().map(|entry| {
            while ids.get(rank).is_some_and(|&id| id < entry.key.a) {
                rank += 1;
            }
            let a = (ids.get(rank) == Some(&entry.key.a)).then_some(rank);
            let b = match entry.key.target {
                ContactTarget::BodyPart { b, .. } => ids.binary_search(&b).ok().map(End::Body),
                ContactTarget::LevelPrimitive { piece, .. } => {
                    pieces.has(piece).then_some(End::Piece)
                }
            };
            (a, b)
        }));
    }

    /// Wake every sleeping body in the islands of `ranks`, to look for its pairs in `wave`.
    fn wake_islands(&mut self, ranks: &[usize], wave: u8) {
        if ranks.is_empty() {
            return;
        }
        let mut roots: Vec<usize> = ranks
            .iter()
            .map(|&rank| root(&mut self.parents, rank))
            .collect();
        roots.sort_unstable();
        roots.dedup();
        for rank in 0..self.order.len() {
            if self.asleep[rank] && roots.binary_search(&root(&mut self.parents, rank)).is_ok() {
                self.asleep[rank] = false;
                self.waves[rank] = wave;
                self.still[rank] = None;
                self.stats.woke += 1;
            }
        }
    }

    /// Wake each sleeping island that a moving body reaches this tick, and find its own pairs.
    pub(super) fn wake_struck(
        &mut self,
        settings: &Settings,
        bodies: &[BodyEntry],
        cars: &[CarEntry],
    ) {
        let mut struck = std::mem::take(&mut self.stirred);
        struck.clear();
        self.find_run_over(settings, bodies, cars, &mut struck);
        for &(a, b) in self.pairs.iter().chain(&self.supports) {
            let ranks = [self.placement.slot_ranks[a], self.placement.slot_ranks[b]];
            let Some(sleeper) = ranks.into_iter().find(|&rank| self.asleep[rank]) else {
                continue;
            };
            let margin = SPECULATIVE + self.margins[ranks[0]] + self.margins[ranks[1]];
            if contact_manifold(
                self.placement.colliders[a].shape,
                self.placement.colliders[b].shape,
                margin,
            )
            .is_ok_and(|manifold| !manifold.is_empty())
            {
                struck.push(sleeper);
            }
        }
        if !struck.is_empty() {
            self.wake_islands(&struck, 2);
            self.find_pairs(bodies, 2);
        }
        self.stirred = struck;
        // What was only near a sleeper that stays asleep has nothing to solve.
        let (slot_ranks, asleep) = (&self.placement.slot_ranks, &self.asleep);
        let moves = |&(a, b): &(usize, usize)| !asleep[slot_ranks[a]] && !asleep[slot_ranks[b]];
        self.pairs.retain(moves);
        self.supports.retain(moves);
    }

    /// Count each awake body's time still, and choose the islands whose every body has been
    /// still long enough to sleep.
    ///
    /// What counts is how far a body gets, not its speed at each tick. A box that rocks by a
    /// hair between two points of rough ground would otherwise stay awake for good.
    pub(super) fn sleep(&mut self, settings: &Settings, bodies: &[BodyEntry]) {
        let delay = settings.sleep_delay.max(settings.tick);
        let near = settings.sleep_speed * delay;
        self.note_unfinished();
        for (rank, &index) in self.order.iter().enumerate() {
            let body = &bodies[index].body;
            if self.waves[rank] == 0 || body.kind() != BodyKind::Dynamic {
                continue;
            }
            let motion = &self.motions[rank];
            let reach = body.shape().max_reach_from(body.local_centre());
            let now = Stillness {
                seconds: N::ZERO,
                centre: body.centre() + motion.moved,
                turn: motion.turn,
            };
            let speed = motion.linear.length() + reach * motion.angular.length();
            let share = self.joints.patience(rank);
            let still = self.still[rank].filter(|since| {
                // The distance between two unit turns is half the angle between them.
                let turned = now.turn.distance(since.turn) * N::from_i32(2);
                (now.centre - since.centre).length() + reach * turned <= near * share
                    && speed <= settings.sleep_speed * SLEEP_PEAK * share
            });
            self.still[rank] = Some(still.map_or(now, |since| Stillness {
                seconds: (since.seconds + settings.tick).min(delay),
                ..since
            }));
        }
        self.separate();
        for contact in &self.constraints {
            let (a, b) = contact.ranks;
            if b == self.order.len() {
                continue;
            }
            let kind = |rank: usize| bodies[self.order[rank]].body.kind();
            // A moving kinematic body keeps awake what it touches.
            match (kind(a), kind(b)) {
                (BodyKind::Dynamic, BodyKind::Dynamic) => join(&mut self.parents, a, b),
                (BodyKind::Kinematic, _) if self.waves[a] != 0 => self.still[b] = None,
                (_, BodyKind::Kinematic) if self.waves[b] != 0 => self.still[a] = None,
                _ => {}
            }
        }
        self.join_joined();
        self.join_driven();
        let moves = |step: &Self, rank: usize| {
            step.waves[rank] != 0 && bodies[step.order[rank]].body.kind() == BodyKind::Dynamic
        };
        self.least.clear();
        self.least.resize(self.order.len(), delay);
        for rank in 0..self.order.len() {
            if moves(self, rank) {
                let root = root(&mut self.parents, rank);
                let seconds = self.still[rank].map_or(N::ZERO, |since| since.seconds);
                self.least[root] = self.least[root].min(seconds);
            }
        }
        for rank in 0..self.order.len() {
            if moves(self, rank) {
                let root = root(&mut self.parents, rank);
                if self.least[root] >= delay {
                    self.asleep[rank] = true;
                    self.stats.slept += 1;
                }
            }
        }
    }
}

/// The far side of a kept contact.
#[derive(Clone, Copy)]
pub(super) enum End {
    Body(usize),
    Piece,
}
