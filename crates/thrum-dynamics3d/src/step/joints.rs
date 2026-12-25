//! Joints: what is held is solved together, exactly, for each group of joined bodies.
//!
//! One joint after another, a chain of thirty links of a kilogram comes apart under a hundred. So
//! every sub-step writes the held rows of every joint where the bodies are now and solves them as
//! one matrix, after the contacts, in both passes. Before them come the loose rows, one by one:
//! the friction of a pin, and stops, springs and motors that do not hold.
mod matrix;
mod rows;

use std::ops::Range;

use thrum_core::profile::Number as N;
use thrum_sim3d::Vector3;

use self::{
    matrix::Matrix,
    rows::{ARRIVED, Live, Slot},
};
use super::{
    BodyEntry, BodyStep, Settings, StepError,
    islands::join,
    solver::{Constraint, Motion, Rates},
};
use crate::{BodyKind, Contacts, Joint, JointEntry, JointId, joint::Aim};

/// Most times a sub-step is solved again, for more bracing once and then without the motors and
/// stops that were asked for what they cannot give.
const AGAIN: usize = 4;
/// How much a turning push counts against a straight one where joints share a load between them.
const TURNING: N = N::literal(100.0);
/// How far a spare stop is from pressing before it lets go of its share.
const CLEAR: N = N::literal(0.001);
/// The share of the usual speeds at which a body sleeps whose joint still slides. At the usual ones
/// a hook stops in the air where its swing turns, and a sprung door before it is shut.
const PATIENT: N = N::literal(0.1);
/// The share of its speed below which a motor has stalled, and what it drives may sleep.
const STALLED: N = N::literal(0.1);

/// A joint that broke in a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointBreak {
    /// Which joint it was.
    pub id: JointId,
    /// Where it held its body, in the world.
    pub point: Vector3,
    /// The pull that it carried, in newtons. None if it lost a body.
    pub load: N,
    /// What it bore against turning, in newton metres.
    pub torque: N,
}

/// What a joint joins in this step.
#[derive(Clone, Copy)]
pub(super) struct Link {
    /// Where the joint is among those that were given.
    index: usize,
    /// Ranks of its bodies, `a` before `b`. The world is past the last.
    ranks: (usize, usize),
    /// Whether it holds: it is whole and has its bodies.
    holds: bool,
    /// Whether one of its bodies has gone since the last step.
    lost: bool,
}

/// The joints of a step.
#[derive(Default)]
pub(super) struct Joints {
    /// Every joint, in identity order.
    links: Vec<Link>,
    /// The joints at work, by their place in `links`, and as the step is to leave them.
    at: Vec<usize>,
    now: Vec<Joint>,
    live: Vec<Live>,
    matrix: Matrix,
    /// Bodies whose joints say that they do not meet, by rank, the lesser first.
    pub(super) apart: Vec<(usize, usize)>,
    /// Whether each body, by rank, is held by a joint at work. The world is past the last.
    joined: Vec<bool>,
    /// How much more each body, by rank, resists turning in this tick, and how much it should.
    braced: Vec<N>,
    needed: Vec<N>,
    /// Which bodies, by rank, were braced further in this solve.
    strained: Vec<bool>,
    /// The groups of joints that are still to be solved in this one.
    open: Vec<usize>,
    /// The share of the usual speeds at which each body, by rank, sleeps. Empty for all of them.
    patience: Vec<N>,
    /// Motions that start at rest, and what spare rows are to give, to share a load.
    still: Vec<Motion>,
    shift: Vec<[N; 6]>,
    next_kept: Vec<JointEntry>,
    pub(super) breaks: Vec<JointBreak>,
}

impl Joints {
    fn ready(&mut self, motions: &[Motion], rates: &Rates, first: bool) {
        for (live, joint) in self.live.iter_mut().zip(&self.now) {
            live.ready(joint, motions, rates);
        }
        if first {
            let pushed = |rank: usize| motions[rank].is_pushed().then_some(rank);
            let ties = self.live.iter().map(|live| live.ranks);
            let ties = ties.map(|(a, b)| [pushed(a), pushed(b)]);
            self.matrix.plan(ties);
        }
        for group in 0..self.matrix.groups() {
            let places = self.matrix.places(group);
            self.matrix.factor(places, &mut self.live, motions);
        }
        if first {
            self.share(motions);
        }
    }

    /// The share of the usual speeds at which a body sleeps.
    pub(super) fn patience(&self, rank: usize) -> N {
        self.patience.get(rank).copied().unwrap_or(N::ONE)
    }

    /// Start a sub-step: write every row where the bodies are, and give again what each gave last.
    pub(super) fn start(&mut self, motions: &mut [Motion], rates: &Rates, tick: N, first: bool) {
        if self.live.is_empty() {
            return;
        }
        if first {
            for (live, joint) in self.live.iter_mut().zip(&self.now) {
                live.wind(joint, tick);
            }
        }
        self.ready(motions, rates, first);
        for (live, joint) in self.live.iter().zip(&self.now) {
            live.warm_start(joint, motions);
        }
    }

    /// Solve the joints once: the loose rows, then all that is held together.
    pub(super) fn solve(
        &mut self,
        motions: &mut [Motion],
        rates: &Rates,
        contacts: &mut [Constraint],
        bias: bool,
    ) {
        if self.live.is_empty() {
            return;
        }
        for (live, joint) in self.live.iter().zip(&mut self.now) {
            live.solve_loose(joint, motions, rates, bias);
        }
        let mut open = std::mem::take(&mut self.open);
        open.clear();
        open.extend(0..self.matrix.groups());
        for again in 0..=AGAIN {
            for &group in &open {
                self.solve_held(self.matrix.places(group), motions, rates, bias);
            }
            if again == AGAIN {
                break;
            }
            let strained = again == 0 && self.brace_further(motions, rates, contacts);
            open.retain(|&group| {
                let places = self.matrix.places(group);
                let changed = strained && self.ready_strained(places.clone(), motions, rates)
                    || self.let_go(places.clone(), motions);
                if changed {
                    self.matrix.factor(places, &mut self.live, motions);
                }
                changed
            });
        }
        self.open = open;
        for place in 0..self.live.len() {
            let at = self.matrix.joint(place);
            let (live, joint) = (&self.live[at], &mut self.now[at]);
            let most = live.most();
            for (&value, held) in self.matrix.values[place].iter().zip(live.held()) {
                let kept = held.slot.of(&mut joint.pushes);
                let was = *kept;
                *kept = was + value;
                if held.slot.is_stop() {
                    *kept = kept.max(N::ZERO);
                } else if held.slot == Slot::Drive {
                    *kept = kept.clamp(-most, most);
                }
                held.row.push(motions, live.ranks, *kept - was);
            }
        }
    }

    /// Solve what a group holds for how much more each of its rows is to push.
    fn solve_held(&mut self, places: Range<usize>, motions: &[Motion], rates: &Rates, bias: bool) {
        for place in places.clone() {
            let at = self.matrix.joint(place);
            let (live, joint) = (&self.live[at], &self.now[at]);
            for (value, held) in self.matrix.values[place].iter_mut().zip(live.held()) {
                *value = live.wants(held, joint, motions, rates, bias);
            }
        }
        self.matrix.solve(places, &self.live);
    }

    /// Work out how much more each body has to resist turning for what its joints and contacts
    /// push, or its joints are to push with the values just solved.
    ///
    /// A light link under a great pull swings faster than a sub-step can follow, and would soon
    /// throw its chain apart. Twice what keeps it in step is enough.
    fn need(&mut self, contacts: &[Constraint], rates: &Rates, solved: bool) {
        self.needed.clear();
        self.needed.resize(self.joined.len(), N::ZERO);
        let twice = rates.h * N::from_i32(2);
        for place in 0..self.live.len() {
            let at = if solved {
                self.matrix.joint(place)
            } else {
                place
            };
            let (live, joint) = (&self.live[at], &self.now[at]);
            let mut pushes = joint.pushes;
            if solved {
                for (&value, held) in self.matrix.values[place].iter().zip(live.held()) {
                    let push = held.slot.of(&mut pushes);
                    *push = *push + value;
                }
            }
            let turns = pushes.pull(joint.kind) * twice;
            for (rank, arm) in live.arms() {
                self.needed[rank] = self.needed[rank] + arm * turns;
            }
        }
        for contact in contacts {
            for (rank, turns) in contact.presses() {
                if self.joined[rank] {
                    self.needed[rank] = self.needed[rank] + turns * twice;
                }
            }
        }
    }

    /// Brace the bodies for what the last tick ended with.
    pub(super) fn brace(
        &mut self,
        motions: &mut [Motion],
        rates: &Rates,
        contacts: &mut [Constraint],
    ) {
        if self.live.is_empty() {
            return;
        }
        self.need(contacts, rates, false);
        std::mem::swap(&mut self.braced, &mut self.needed);
        for (motion, &braced) in motions.iter_mut().zip(&self.braced) {
            motion.brace(braced);
        }
        self.brace_contacts(motions, contacts);
    }

    /// Write the contacts of the joined bodies again for how they now resist turning.
    fn brace_contacts(&self, motions: &[Motion], contacts: &mut [Constraint]) {
        for contact in contacts {
            let (a, b) = contact.ranks();
            if self.joined[a] || self.joined[b] {
                contact.brace(motions);
            }
        }
    }

    /// Brace the bodies further if the joints are to pull so much harder than they did that one
    /// would swing out of step, as when a slack chain snaps taut. Returns whether it did, so that
    /// the rest has to be solved again.
    fn brace_further(
        &mut self,
        motions: &mut [Motion],
        rates: &Rates,
        contacts: &mut [Constraint],
    ) -> bool {
        self.need(contacts, rates, true);
        self.strained.clear();
        let bodies = motions.iter_mut().zip(&mut self.braced).zip(&self.needed);
        for ((motion, braced), &needed) in bodies {
            let strained = motion.outruns(needed - *braced);
            if strained {
                motion.brace_spinning(needed - *braced);
                *braced = needed;
            }
            self.strained.push(strained);
        }
        let any = self.strained.contains(&true);
        if any {
            self.brace_contacts(motions, contacts);
        }
        any
    }

    /// Write a group's rows again if one of its bodies was braced further, and say whether it was.
    fn ready_strained(&mut self, places: Range<usize>, motions: &[Motion], rates: &Rates) -> bool {
        let joints = places.map(|place| self.matrix.joint(place));
        let strained = joints.clone().any(|at| {
            let (a, b) = self.live[at].ranks;
            self.strained[a] || self.strained[b]
        });
        if strained {
            for at in joints {
                self.live[at].ready(&self.now[at], motions, rates);
            }
        }
        strained
    }

    /// Hold no more what is asked in a group for something it cannot give: a motor that is asked for
    /// more than it has gives all of it, and a stop that would have to pull gives nothing. Returns
    /// whether there was one, so that the rest has to be solved again.
    fn let_go(&mut self, places: Range<usize>, motions: &mut [Motion]) -> bool {
        let mut any = false;
        for place in places {
            let at = self.matrix.joint(place);
            let (live, joint) = (&mut self.live[at], &mut self.now[at]);
            let values = &self.matrix.values[place];
            // From the last, since those after one that goes move up.
            for row in (0..live.held().len()).rev() {
                let slot = live.held()[row].slot;
                let was = slot.push(joint.pushes);
                let asked = was + values[row];
                let now = match slot {
                    Slot::Drive => asked.clamp(-live.most(), live.most()),
                    _ if slot.is_stop() => asked.max(N::ZERO),
                    _ => break,
                };
                if now != asked {
                    let ranks = live.ranks;
                    live.let_go(row).push(motions, ranks, now - was);
                    *slot.of(&mut joint.pushes) = now;
                    any = true;
                }
            }
        }
        any
    }

    /// How many joints hold something this tick.
    pub(super) fn count(&self) -> usize {
        self.live.len()
    }

    /// The bodies of a joint, and what it pushed the second with over the tick, and the first the
    /// other way.
    pub(super) fn pull(&self, at: usize) -> ((usize, usize), Vector3) {
        let live = &self.live[at];
        (live.ranks, live.pulled())
    }

    /// End a sub-step: add what each joint gave in it to what it gave in the tick, and let the
    /// tethers out.
    pub(super) fn add_up(&mut self, rates: &Rates) {
        for (live, joint) in self.live.iter_mut().zip(&mut self.now) {
            live.add_up(joint);
            live.pay_out(joint, rates.h);
        }
    }

    /// What several joints hold twice, they share: move the kept pushes, without changing what
    /// they do to any body, toward the least that does the same. Left alone, two hinges on one
    /// door soon push against each other with millions of newtons.
    fn share(&mut self, motions: &[Motion]) {
        self.still.clear();
        self.shift.clear();
        for group in 0..self.matrix.groups() {
            let places = self.matrix.places(group);
            if self.matrix.has_spare(places.clone()) {
                if self.still.is_empty() {
                    self.still
                        .extend(motions.iter().map(|motion| motion.at_rest()));
                    self.shift.resize(self.live.len(), [N::ZERO; 6]);
                }
                self.share_among(places);
            }
        }
    }

    /// Share what one group holds twice. How far it can go at once is the group's own, or a gate
    /// that swings elsewhere would keep the hinges of a door from sharing its weight.
    fn share_among(&mut self, places: Range<usize>) {
        let weigh = |held: &rows::Held| if held.row.turns() { TURNING } else { N::ONE };
        let (matrix, live, still) = (&mut self.matrix, &self.live, &mut self.still);
        for place in places.clone() {
            let at = matrix.joint(place);
            let joint = &mut self.now[at];
            for (row, held) in live[at].held().iter().enumerate() {
                let spare = matrix.is_spare(place, row);
                let kept = held.slot.of(&mut joint.pushes);
                if spare && held.slot.is_stop() && held.off > CLEAR {
                    *kept = N::ZERO;
                }
                matrix.values[place][row] = if spare { N::ZERO } else { weigh(held) * *kept };
            }
        }
        matrix.solve(places.clone(), live);
        for place in places.clone() {
            let at = matrix.joint(place);
            for (held, &value) in live[at].held().iter().zip(&matrix.values[place]) {
                held.row.push(still, live[at].ranks, value);
            }
        }
        // How much less the pushes would weigh for a unit of each spare row.
        let mut gain = N::ZERO;
        for place in places.clone() {
            let at = matrix.joint(place);
            for (row, held) in live[at].held().iter().enumerate() {
                if matrix.is_spare(place, row) && held.slot != Slot::Drive {
                    let push = weigh(held) * held.slot.push(self.now[at].pushes);
                    let less = push - held.row.speed(still, live[at].ranks);
                    self.shift[place][row] = -less / weigh(held);
                    gain = gain + less * less / weigh(held);
                }
            }
        }
        if gain <= N::ZERO {
            return;
        }
        for place in places.clone() {
            for (rank, _) in live[matrix.joint(place)].arms() {
                still[rank] = still[rank].at_rest();
            }
        }
        for place in places.clone() {
            let at = matrix.joint(place);
            for (held, &shift) in live[at].held().iter().zip(&self.shift[place]) {
                held.row.push(still, live[at].ranks, shift);
            }
        }
        for place in places.clone() {
            let at = matrix.joint(place);
            for (row, held) in live[at].held().iter().enumerate() {
                matrix.values[place][row] = if matrix.is_spare(place, row) {
                    N::ZERO
                } else {
                    -held.row.speed(still, live[at].ranks)
                };
            }
        }
        matrix.solve(places.clone(), live);
        let mut size = N::ZERO;
        for place in places.clone() {
            let held = live[matrix.joint(place)].held();
            for (row, (held, shift)) in held.iter().zip(&mut self.shift[place]).enumerate() {
                if !matrix.is_spare(place, row) {
                    *shift = matrix.values[place][row];
                }
                size = size + weigh(held) * *shift * *shift;
            }
        }
        if size <= N::ZERO {
            return;
        }
        let mut share = gain / size;
        let rows = |at: usize, place: usize| live[at].held().iter().zip(self.shift[place]);
        for place in places.clone() {
            let at = matrix.joint(place);
            for (held, shift) in rows(at, place) {
                if held.slot.is_stop() && shift < N::ZERO {
                    share = share.min(-held.slot.push(self.now[at].pushes) / shift);
                }
            }
        }
        for place in places {
            let at = matrix.joint(place);
            for (held, shift) in rows(at, place) {
                let kept = held.slot.of(&mut self.now[at].pushes);
                *kept = *kept + shift * share;
            }
        }
    }
}

impl BodyStep {
    /// Put the joints in identity order, find their bodies and refuse one that cannot be.
    pub(super) fn order_joints(&mut self, joints: &[JointEntry]) -> Result<(), StepError> {
        let links = &mut self.joints.links;
        links.clear();
        self.joints.breaks.clear();
        self.joints.apart.clear();
        let world = self.ids.len();
        for (index, JointEntry { id, joint }) in joints.iter().enumerate() {
            joint.check().map_err(|_| StepError::Joint(*id))?;
            let a = joint.a.map_or(Ok(world), |a| self.ids.binary_search(&a));
            let b = self.ids.binary_search(&joint.b);
            let ranks = a.ok().zip(b.ok());
            links.push(Link {
                index,
                ranks: ranks.unwrap_or((world, world)),
                holds: ranks.is_some() && !joint.is_broken(),
                lost: ranks.is_none() && !joint.is_broken(),
            });
        }
        links.sort_unstable_by_key(|link| joints[link.index].id);
        for pair in links.windows(2) {
            let [first, second] = [pair[0], pair[1]].map(|link| joints[link.index].id);
            if first == second {
                return Err(StepError::Joint(first));
            }
        }
        for link in self.joints.links.iter().filter(|link| link.holds) {
            let (a, b) = link.ranks;
            if a != world && !joints[link.index].joint.touching {
                self.joints.apart.push((a.min(b), a.max(b)));
            }
        }
        self.joints.apart.sort_unstable();
        Ok(())
    }

    /// Join the sleeping bodies that joints hold together, and find those to wake: a joint is new,
    /// changed or gone, or what it holds on to moves. Returns whether any joint is not as the last
    /// step left it, so that the step has something to do.
    pub(super) fn wake_joined(
        &mut self,
        joints: &[JointEntry],
        contacts: &Contacts,
        stirred: &mut Vec<usize>,
    ) -> bool {
        let mut changed = false;
        let mut kept = contacts.joints.iter().peekable();
        let gone = |entry: &JointEntry, stirred: &mut Vec<usize>| {
            for id in entry.joint.a.into_iter().chain([entry.joint.b]) {
                if let Ok(rank) = self.ids.binary_search(&id)
                    && self.asleep[rank]
                {
                    stirred.push(rank);
                }
            }
        };
        for link in &self.joints.links {
            let entry = &joints[link.index];
            while let Some(entry) = kept.next_if(|kept| kept.id < entry.id) {
                gone(entry, stirred);
                changed = true;
            }
            let was = kept.next_if(|kept| kept.id == entry.id);
            changed |= link.lost;
            let as_left = link.holds && was == Some(entry);
            if let Some(was) = was
                && !as_left
            {
                gone(was, stirred);
                changed = true;
            }
            if !link.holds {
                continue;
            }
            let (a, b) = link.ranks;
            let asleep = |rank: usize| self.asleep.get(rank) == Some(&true);
            let moves = |rank: usize| self.waves.get(rank).is_some_and(|&wave| wave != 0);
            if !as_left && !self.has_work(a) && !self.has_work(b) {
                gone(entry, stirred);
                changed = true;
            }
            match (asleep(a), asleep(b)) {
                (true, true) => join(&mut self.parents, a, b),
                (true, false) if moves(b) => stirred.push(a),
                (false, true) if moves(a) => stirred.push(b),
                _ => {}
            }
        }
        for entry in kept {
            gone(entry, stirred);
            changed = true;
        }
        changed
    }

    /// Whether a body that can be pushed moves in this tick.
    fn has_work(&self, rank: usize) -> bool {
        self.dynamic.get(rank) == Some(&true) && self.waves[rank] != 0
    }

    /// Keep only the pairs whose bodies no joint holds apart from each other's shapes.
    pub(super) fn drop_joined(&mut self) {
        let apart = &self.joints.apart;
        if apart.is_empty() {
            return;
        }
        let meets = |a: usize, b: usize| apart.binary_search(&(a.min(b), a.max(b))).is_err();
        let of = &self.placement.slot_ranks;
        self.pairs.retain(|&(a, b)| meets(of[a], of[b]));
        self.supports.retain(|&(a, b)| meets(of[a], of[b]));
        self.sensor_pairs.retain(|&(a, b)| meets(a, b));
    }

    /// Set to work every joint that holds a body that moves.
    pub(super) fn start_joints(&mut self, bodies: &[BodyEntry], joints: &[JointEntry]) {
        let mut work = std::mem::take(&mut self.joints);
        work.at.clear();
        work.now.clear();
        work.live.clear();
        work.joined.clear();
        work.joined.resize(self.order.len() + 1, false);
        for (at, link) in work.links.iter().enumerate() {
            let (a, b) = link.ranks;
            if !link.holds || !(self.has_work(a) || self.has_work(b)) {
                continue;
            }
            let joint = joints[link.index].joint;
            let body = |rank: usize| self.order.get(rank).map(|&index| &bodies[index].body);
            let sides = [body(a), body(b)];
            work.live
                .push(Live::new(&joint, link.ranks, sides, &self.motions));
            work.now.push(joint);
            work.at.push(at);
            (work.joined[a], work.joined[b]) = (true, true);
        }
        self.stats.joints = work.live.len();
        self.joints = work;
    }

    /// Read what each joint did, and break those that carried too much or lost a body.
    pub(super) fn read_joints(
        &mut self,
        settings: &Settings,
        bodies: &[BodyEntry],
        joints: &[JointEntry],
    ) {
        let work = &mut self.joints;
        for ((live, joint), &at) in work.live.iter().zip(&mut work.now).zip(&work.at) {
            live.read(joint, &self.motions, settings.tick);
            let reading = joint.reading();
            let breaks = |most: Option<N>, carried| most.is_some_and(|most| carried > most);
            if breaks(joint.breaks_at, reading.load)
                || breaks(joint.breaks_at_torque, reading.torque)
            {
                let link = work.links[at];
                let body = &bodies[self.order[link.ranks.1]].body;
                let motion = &self.motions[link.ranks.1];
                let turn = if motion.stands {
                    body.turn
                } else {
                    motion.turn
                };
                let arm = turn.rotate(joint.frames[1].at - body.local_centre());
                work.breaks.push(JointBreak {
                    id: joints[link.index].id,
                    point: body.centre() + motion.moved + arm,
                    load: reading.load,
                    torque: reading.torque,
                });
                joint.break_apart();
            }
        }
        for link in work.links.iter().filter(|link| link.lost) {
            let JointEntry { id, joint } = &joints[link.index];
            let left = [(Some(joint.b), 1), (joint.a, 0)];
            let point = left.into_iter().find_map(|(id, side)| {
                let rank = self.ids.binary_search(&id?).ok()?;
                let body = &bodies[self.order[rank]].body;
                Some(body.position + body.turn.rotate(joint.frames[side].at))
            });
            work.breaks.push(JointBreak {
                id: *id,
                point: point.unwrap_or(Vector3::ZERO),
                load: N::ZERO,
                torque: N::ZERO,
            });
        }
        work.breaks.sort_unstable_by_key(|broke| broke.id);
    }

    /// Keep awake what a joint still moves, and note how patient each body is to be.
    pub(super) fn note_unfinished(&mut self) {
        let work = &mut self.joints;
        let patience = &mut work.patience;
        patience.clear();
        if work.live.is_empty() {
            return;
        }
        patience.resize(self.order.len(), N::ONE);
        let still = &mut self.still;
        let mut wake = |rank: usize| {
            if let Some(still) = still.get_mut(rank) {
                *still = None;
            }
        };
        for ((live, joint), &at) in work.live.iter().zip(&work.now).zip(&work.at) {
            let (a, b) = work.links[at].ranks;
            let reading = joint.reading();
            let aim = joint.motor.and_then(|motor| motor.aim);
            let asked = match aim {
                _ if joint.is_broken() => {
                    wake(a);
                    wake(b);
                    continue;
                }
                Some(Aim::Speed(speed)) => speed.abs(),
                Some(Aim::Place { at, speed }) => {
                    if joint.off(at, reading.place).abs() > ARRIVED {
                        speed.abs()
                    } else {
                        N::ZERO
                    }
                }
                None => {
                    if live.slides(joint) {
                        for rank in [a, b] {
                            if let Some(share) = patience.get_mut(rank) {
                                *share = PATIENT;
                            }
                        }
                    }
                    N::ZERO
                }
            };
            // A motor that turns slower than sleep looks for is still at work, unless it stalls, and
            // so is a winch.
            if live.is_wound() || asked > N::ZERO && reading.speed.abs() > asked * STALLED {
                wake(a);
                wake(b);
            }
        }
    }

    /// Join the islands of the bodies that joints hold together, and keep awake what is joined to
    /// a kinematic body that moves.
    pub(super) fn join_joined(&mut self) {
        let Self {
            joints,
            dynamic,
            waves,
            still,
            parents,
            ..
        } = self;
        for (joint, &at) in joints.now.iter().zip(&joints.at) {
            let (a, b) = joints.links[at].ranks;
            if joint.is_broken() || a == dynamic.len() {
                continue;
            }
            match (dynamic[a], dynamic[b]) {
                (true, true) => join(parents, a, b),
                (false, true) if waves[a] != 0 => still[b] = None,
                (true, false) if waves[b] != 0 => still[a] = None,
                _ => {}
            }
        }
    }

    /// Give back the joints as the step leaves them, with a copy of each that rests.
    pub(super) fn commit_joints(&mut self, joints: &mut [JointEntry], contacts: &mut Contacts) {
        let mut work = std::mem::take(&mut self.joints);
        for (joint, &at) in work.now.iter().zip(&work.at) {
            joints[work.links[at].index].joint = *joint;
        }
        work.next_kept.clear();
        for link in &work.links {
            let entry = &mut joints[link.index];
            if link.lost {
                entry.joint.break_apart();
            }
            let awake = |rank: usize| self.has_work(rank) && !self.asleep[rank];
            let rests = !awake(link.ranks.0) && !awake(link.ranks.1);
            if rests && !entry.joint.is_broken() {
                work.next_kept.push(*entry);
            }
        }
        std::mem::swap(&mut contacts.joints, &mut work.next_kept);
        self.joints = work;
    }

    /// Note which bodies can be pushed.
    pub(super) fn note_kinds(&mut self, bodies: &[BodyEntry]) {
        self.dynamic.clear();
        let kinds = self.order.iter().map(|&index| bodies[index].body.kind());
        self.dynamic
            .extend(kinds.map(|kind| kind == BodyKind::Dynamic));
    }
}
