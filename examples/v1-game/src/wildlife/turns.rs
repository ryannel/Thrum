//! NPC WP4's turns at the bank: once the herd stands on the riverbank its
//! members take turns at three drinking spots at the water's edge, and the
//! flock takes turns at perches on the stand's western posts.
//!
//! Each spot belongs to a smart object of `thrum-npc`, a level piece of the
//! bank or a post, and an animal holds a spot by claiming it. What each
//! animal does is its scored choice on its think cadence: a deer grazes at
//! its place, goes to drink at a free spot, drinks there or waits; a bird
//! circles with the flock or perches. A deer's thirst and a bird's tiredness
//! grow at rates drawn from the keyed random function, so turns spread out.

use thrum_core::profile::{Digest, Number, StateEncode, folded_random};
use thrum_npc::{
    About, Cadence, Choice, Commitment, Curve, Entity, Find, Mind, OptionId, Owner, Pose, Scoring,
    Spot, SpotRef, SpotTag, Spots, ThinkCounter, think,
};
use thrum_sim3d::Vector3;

use super::{Errand, Flock, Herd, across, n, num};

const WATER: SpotTag = SpotTag::bit(0);
const PERCH_TAG: SpotTag = SpotTag::bit(1);
/// The place a deer waits for a drinking spot, a little way back from it.
const QUEUE: SpotTag = SpotTag::bit(2);
/// How far beside a drinking spot's approach, along the bank, a deer waits for its turn: out of
/// the leaver's way up, and a step from the spot.
const QUEUE_BESIDE: [f32; 4] = [1.5, -1.5, 2.0, -2.0];
/// How far inland of the approach the waiting place may lie, where the mesh does not reach
/// level with it.
const QUEUE_INLAND: [f32; 3] = [0.0, 0.5, 1.0];
/// The first post owner: drinking spots are pieces 0 to 2.
const FIRST_PERCH: u32 = 3;

const GRAZE: OptionId = OptionId(0);
const GO: OptionId = OptionId(1);
const DRINK: OptionId = OptionId(2);
const WAIT: OptionId = OptionId(3);
const CIRCLE: OptionId = OptionId(0);
const PERCH: OptionId = OptionId(1);

const SPOT_TAKEN: u16 = 0;
const CAME_FREE: u16 = 1;
const BLOCKED: u16 = 2;
const EVENTS: &[&str] = &[
    "its claim was refused",
    "a spot came free",
    "its way to the spot was blocked",
];

/// Scorings a second: the world lane runs at 60 ticks a second.
const CADENCE: u32 = 12;
/// Two seconds' minimum stay.
const STAY: u32 = 120;
/// How near its spot, across the ground, a deer stands to be at it.
const AT_SPOT: f32 = 0.45;
/// A spot is given back once its holder has stepped this far off it.
const STEPPED_OFF: f32 = 1.0;
/// A deer that comes no nearer its spot, and walks on no farther than `WALKED_ON`, for this many
/// ticks gives it up.
const NO_HEADWAY: u64 = 300;
/// How far a deer walks on its way, nearer its spot or not, to count as making headway.
const WALKED_ON: f32 = 2.0;
/// And does not go back to that spot for this many ticks.
const SHUNNED: u64 = 600;
/// How far a deer goes to drink.
const DRINK_REACH: i32 = 30;
/// How much farther than its nearest drinking spot a deer walks to another: one farther still
/// is not worth crossing the herd for, and the deer waits for its own instead.
const FARTHER: i32 = 8;
/// Thirst quenched per tick. An undisturbed deer takes small sips. When
/// the next deer reaches the waiting place it finishes in a few seconds.
/// Even if the other never arrives, it finishes and leaves on its own.
const SIP: f32 = 0.000_25;
const GULP: f32 = 0.003;
const NEAR_QUEUE: f32 = 1.5;
/// Seeds for thirst and tiredness.
const SEED: u64 = 0x5455_524e_0004;

fn hundredths(value: i32) -> Number {
    n(value) / n(100)
}

/// A need grown by a tick. It grows past 1, where every curve is already at its end, so that of
/// two animals kept waiting the one kept longer is the needier and asks first.
fn grown(need: &Need) -> Number {
    (need.level + need.rate).min(n(3) / n(2))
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

/// A deer's thirst or a bird's tiredness, from 0 to 1, and how fast it grows each tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Need {
    /// How thirsty or tired: 1 and above is as thirsty or tired as it gets.
    pub level: Number,
    /// Growth each tick.
    pub rate: Number,
    /// Times it finished drinking or perching.
    pub turns: u32,
}

/// One animal's mind: its need, its choice once it has joined, how near it has come to the
/// spot it is going to and when, and a spot it gave up and until when it keeps away.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Member {
    need: Need,
    choice: Option<Choice>,
    /// The nearest it has come to its spot, where it stood then, and when.
    nearest: Option<(Number, Vector3, u64)>,
    shunned: Option<(Owner, u64)>,
}

/// What the turns have seen over the run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TurnCounts {
    /// Claims refused because an earlier claimer took the spot.
    pub refused: u64,
    /// Ticks in which a spot had two animals at it.
    pub crowded: u64,
    /// Ticks in which an animal using its spot moved.
    pub pushed: u64,
    /// Claims granted to deer.
    pub granted: u64,
    /// Claims granted to birds.
    pub perches_granted: u64,
    /// Deer that gave up a spot their way to which stayed blocked.
    pub gave_up: u64,
}

/// The turns at the bank's drinking spots and the stand's perches.
pub struct Turns {
    spots: Spots,
    counter: ThinkCounter,
    deer: Vec<Member>,
    birds: Vec<Member>,
    drinking: Vec<Errand>,
    queues: Vec<Errand>,
    perches: Vec<Errand>,
    /// Where each deer using its spot stood last tick.
    using: Vec<Option<Vector3>>,
    scoring: Scoring,
    ticks: u64,
    counts: TurnCounts,
}

impl Turns {
    /// The herd's drinking spots and a perch on each of the stand's westernmost posts, as smart
    /// objects, and each animal's need drawn.
    ///
    /// # Panics
    /// If the herd has no drinking spots or the spots cannot be placed.
    #[must_use]
    pub fn new(herd: &Herd, flock: &Flock, posts: &[crate::navigation::SolidBox]) -> Self {
        assert!(
            !herd.drinking_spots().is_empty(),
            "the herd's plan has drinking spots"
        );
        let mut spots = Spots::new();
        let drinking = herd.drinking_spots().to_vec();
        let mut queues = Vec::new();
        for (k, spot) in (0..).zip(&drinking) {
            // Its waiting place, beside the approach on the mesh.
            let approach = spot.approach.unwrap_or(spot.at);
            let along = Vector3::new(-spot.facing.z, Number::ZERO, spot.facing.x);
            let queue = QUEUE_INLAND
                .iter()
                .flat_map(|&inland| QUEUE_BESIDE.iter().map(move |&beside| (inland, beside)))
                .find_map(|(inland, beside)| {
                    let wanted = approach + along * num(beside) - spot.facing * num(inland);
                    herd.mesh()
                        .nearest_point(wanted)
                        .map(|p| p.at)
                        .filter(|&at| across(at, wanted) <= num(0.1))
                })
                .expect("a waiting place on the mesh beside each drinking spot's approach");
            queues.push(Errand {
                at: queue,
                facing: spot.facing,
                approach: None,
            });
            spots
                .place(
                    Owner::Piece(k),
                    Pose::at(spot.at),
                    &[
                        Spot::at(Vector3::ZERO, WATER).facing(spot.facing),
                        Spot::at(queue - spot.at, QUEUE).facing(spot.facing),
                    ],
                )
                .expect("a drinking spot");
        }
        // The stand's western column of posts, facing the river: one perch on each top.
        let west = posts
            .iter()
            .map(|p| p.center.x)
            .fold(n(10_000), Number::min);
        let mut column: Vec<Errand> = posts
            .iter()
            .filter(|p| p.center.x < west + n(1))
            .map(|p| Errand {
                at: p.center
                    + Vector3::new(
                        Number::ZERO,
                        p.half_edges[1].length() + num(0.1),
                        Number::ZERO,
                    ),
                facing: Vector3::new(-Number::ONE, Number::ZERO, Number::ZERO),
                approach: None,
            })
            .collect();
        column.sort_by(|a, b| {
            a.at.z
                .partial_cmp(&b.at.z)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        for (k, perch) in (FIRST_PERCH..).zip(&column) {
            spots
                .place(
                    Owner::Piece(k),
                    Pose::at(perch.at),
                    &[Spot::at(Vector3::ZERO, PERCH_TAG).facing(perch.facing)],
                )
                .expect("a perch");
        }
        let need = |id: u128, base: f32, start: f32| {
            let draw = |stream: u32| folded_random(SEED, 0, id, stream);
            Need {
                level: draw(0) * num(start),
                rate: num(base) * (Number::ONE + draw(1)),
                turns: 0,
            }
        };
        let deer: Vec<Member> = herd
            .animals()
            .iter()
            .map(|a| Member {
                need: Need {
                    level: num(0.25) + need(a.id.0, 0.000_03, 0.6).level,
                    ..need(a.id.0, 0.000_03, 0.6)
                },
                choice: None,
                nearest: None,
                shunned: None,
            })
            .collect();
        let mut counter = ThinkCounter::default();
        let birds = flock
            .birds()
            .iter()
            .map(|b| Member {
                need: need(b.id.0, 0.000_1, 0.8),
                choice: Some(counter.join(0)),
                nearest: None,
                shunned: None,
            })
            .collect();
        Self {
            spots,
            counter,
            using: vec![None; deer.len()],
            deer,
            birds,
            drinking,
            queues,
            perches: column,
            scoring: Scoring::default(),
            ticks: 0,
            counts: TurnCounts::default(),
        }
    }

    fn deer_entity(i: usize) -> Entity {
        Entity(u32::try_from(i).expect("a small herd"))
    }

    fn bird_entity(&self, j: usize) -> Entity {
        Entity(u32::try_from(self.deer.len() + j).expect("a small flock"))
    }

    /// One tick, after the herd's and the flock's: needs, the think pass, then claims and
    /// releases, which the herd and the flock act on from the next tick.
    ///
    /// # Panics
    /// On more animals than `u32` counts.
    pub fn tick(&mut self, herd: &mut Herd, flock: &mut Flock) {
        self.ticks += 1;
        let tick = self.ticks;
        self.needs(herd, flock, tick);
        let mind = mind();
        for i in 0..self.deer.len() {
            let Some(mut choice) = self.deer[i].choice else {
                continue;
            };
            let animal = herd.animals()[i];
            let thirst = self.deer[i].need.level;
            let at = self
                .spots
                .held_by(Self::deer_entity(i))
                .find(|&spot| self.spots.tags(spot).is_some_and(|t| t.carries(WATER)))
                .filter(|_| animal.standing && animal.errand.is_some());
            let shunned = self.deer[i].shunned.filter(|&(_, until)| tick < until);
            let spots = &self.spots;
            think(
                Self::deer_entity(i),
                &mut choice,
                tick,
                &mind,
                &mut self.scoring,
                |_, scoring| score_deer(scoring, spots, i, animal.foot, thirst, at, shunned),
                None,
            );
            self.deer[i].choice = Some(choice);
        }
        for j in 0..self.birds.len() {
            let Some(mut choice) = self.birds[j].choice else {
                continue;
            };
            let bird = flock.birds()[j];
            let tired = self.birds[j].need.level;
            let me = self.bird_entity(j);
            let held = self.spots.held_by(me).next();
            let spots = &self.spots;
            think(
                me,
                &mut choice,
                tick,
                &mind,
                &mut self.scoring,
                |_, scoring| {
                    score_bird(scoring, spots, me, bird.position, bird.perched, tired, held);
                },
                None,
            );
            self.birds[j].choice = Some(choice);
        }
        self.headway(herd, tick);
        self.act(herd, flock);
        self.witness(herd, flock);
    }

    /// Needs grow, or fall while an animal uses its spot; a deer that walked to its spot has done
    /// going to drink, and one that has drunk its fill has done drinking.
    fn needs(&mut self, herd: &Herd, flock: &Flock, tick: u64) {
        for (i, member) in self.deer.iter_mut().enumerate() {
            let animal = &herd.animals()[i];
            if member.choice.is_none()
                && animal.on_bank
                && animal.standing
                && animal.errand.is_none()
            {
                member.choice = Some(self.counter.join(tick));
            }
            let held = self
                .spots
                .held_by(Self::deer_entity(i))
                .find(|&spot| self.spots.tags(spot).is_some_and(|t| t.carries(WATER)));
            let at = held.is_some_and(|spot| {
                animal.standing
                    && animal.errand.is_some()
                    && self
                        .spots
                        .pose(spot)
                        .is_some_and(|(place, _)| across(place, animal.foot) <= num(AT_SPOT))
            });
            let need = &mut member.need;
            match member.choice.as_mut() {
                Some(choice) if at && choice.option == Some(DRINK) => {
                    let waiting = held.is_some_and(|spot| {
                        self.spots
                            .holder(SpotRef {
                                owner: spot.owner,
                                index: 1,
                            })
                            .is_some_and(|next| {
                                let other = &herd.animals()[next.0 as usize];
                                other
                                    .errand
                                    .is_some_and(|e| across(other.foot, e.at) <= num(NEAR_QUEUE))
                            })
                    });
                    let sip = num(if waiting { GULP } else { SIP });
                    need.level = (need.level - sip).max(Number::ZERO);
                    if need.level <= hundredths(4) {
                        choice.done();
                        need.turns += 1;
                    }
                }
                Some(choice) if at && choice.option == Some(GO) && choice.wake.is_none() => {
                    need.level = grown(need);
                    choice.done();
                }
                _ => need.level = grown(need),
            }
        }
        for (j, member) in self.birds.iter_mut().enumerate() {
            let bird = &flock.birds()[j];
            let need = &mut member.need;
            match member.choice.as_mut() {
                Some(choice) if bird.perched && choice.option == Some(PERCH) => {
                    need.level = (need.level - need.rate * n(10)).max(Number::ZERO);
                    if need.level <= hundredths(4) {
                        choice.done();
                        need.turns += 1;
                    }
                }
                _ => need.level = grown(need),
            }
        }
    }

    /// A deer going to its spot that has come no nearer for a while gives it up, and keeps away
    /// from that spot for a while.
    fn headway(&mut self, herd: &Herd, tick: u64) {
        let counts = &mut self.counts;
        for (i, member) in self.deer.iter_mut().enumerate() {
            let animal = &herd.animals()[i];
            let going = member
                .choice
                .is_some_and(|c| matches!(c.option, Some(GO | WAIT)));
            let Some(errand) = animal.errand.filter(|_| going && !animal.standing) else {
                member.nearest = None;
                continue;
            };
            let distance = across(errand.at, animal.foot);
            match member.nearest {
                // Headway is coming nearer, or walking on: a route round the bank can lead away
                // from the spot for a while.
                Some((best, from, _))
                    if distance < best - num(0.25)
                        || across(from, animal.foot) > num(WALKED_ON) =>
                {
                    member.nearest = Some((distance.min(best), animal.foot, tick));
                }
                Some((_, _, since)) if tick - since > NO_HEADWAY => {
                    member.nearest = None;
                    if let Some(choice) = member.choice.as_mut()
                        && let About::Spot(spot) = choice.about
                    {
                        member.shunned = Some((spot.owner, tick + SHUNNED));
                        counts.gave_up += 1;
                        choice.think_now(BLOCKED);
                        // Its choice is no longer that spot once it scores: drop the choice's
                        // target now, so the claim is given back.
                        choice.about = About::Nothing;
                    }
                }
                Some(_) => {}
                None => member.nearest = Some((distance, animal.foot, tick)),
            }
        }
    }

    /// Releases, then claims in order of need, the neediest first; the herd and the flock are
    /// told where each animal goes.
    fn act(&mut self, herd: &mut Herd, flock: &mut Flock) {
        let mut freed = false;
        let mut wants: Vec<(Number, Entity, SpotRef)> = Vec::new();
        for (i, member) in self.deer.iter().enumerate() {
            let Some(choice) = member.choice else {
                continue;
            };
            let me = Self::deer_entity(i);
            let wanted = match (choice.option, choice.about) {
                (Some(GO | DRINK | WAIT), About::Spot(spot)) => Some(spot),
                _ => None,
            };
            if wanted.is_none() {
                herd.send_back(i);
            }
            let held: Vec<SpotRef> = self.spots.held_by(me).collect();
            let animal = &herd.animals()[i];
            for &spot in held.iter().filter(|&&spot| Some(spot) != wanted) {
                // Keep the claim through the climb. Otherwise the next deer
                // leaves its waiting place and walks into the leaver's lane.
                if animal.backing.is_none()
                    && self
                        .spots
                        .pose(spot)
                        .is_none_or(|(place, _)| across(place, animal.foot) > num(STEPPED_OFF))
                {
                    self.spots.release(spot, me);
                    // A freed waiting place wakes those waiting too, so the thirstiest takes it
                    // rather than whoever passes.
                    freed |= self
                        .spots
                        .tags(spot)
                        .is_some_and(|t| t.carries(WATER) || t.carries(QUEUE));
                }
            }
            if let Some(spot) = wanted
                && !held.contains(&spot)
            {
                wants.push((member.need.level, me, spot));
            }
        }
        for (j, member) in self.birds.iter().enumerate() {
            let Some(choice) = member.choice else {
                continue;
            };
            let me = self.bird_entity(j);
            let held = self.spots.held_by(me).next();
            let wanted = match (choice.option, choice.about) {
                (Some(PERCH), About::Spot(spot)) => Some(spot),
                _ => None,
            };
            if let Some(spot) = held
                && wanted != Some(spot)
            {
                flock.send_back(j);
                let at = flock.birds()[j].position;
                if self
                    .spots
                    .pose(spot)
                    .is_none_or(|(place, _)| (place - at).length() > num(STEPPED_OFF))
                {
                    self.spots.release(spot, me);
                    freed = true;
                }
            }
            if let Some(spot) = wanted
                && held != Some(spot)
            {
                wants.push((member.need.level, me, spot));
            }
        }
        // The neediest asks first; equal needs in entity order.
        wants.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.1.cmp(&b.1))
        });
        let deer = self.deer.len();
        for (_, me, spot) in wants {
            let k = me.0 as usize;
            if self.spots.claim(spot, me).is_ok() {
                let (at, facing) = self.spots.pose(spot).expect("a placed spot");
                // A drinking spot comes with its approach on the mesh.
                let errand = match spot.owner {
                    Owner::Piece(k) if spot.index == 0 && (k as usize) < self.drinking.len() => {
                        self.drinking[k as usize]
                    }
                    _ => Errand {
                        at,
                        facing,
                        approach: None,
                    },
                };
                if k < deer {
                    // A new destination starts a fresh headway measurement.
                    self.deer[k].nearest = None;
                    self.counts.granted += 1;
                    herd.send(k, errand);
                } else {
                    self.counts.perches_granted += 1;
                    flock.send(k - deer, errand);
                }
            } else {
                self.counts.refused += 1;
                let member = if k < deer {
                    &mut self.deer[k]
                } else {
                    &mut self.birds[k - deer]
                };
                if let Some(choice) = member.choice.as_mut() {
                    choice.think_now(SPOT_TAKEN);
                }
            }
        }
        if freed {
            for member in self.deer.iter_mut().chain(self.birds.iter_mut()) {
                if let Some(choice) = member.choice.as_mut()
                    && (choice.option == Some(WAIT)
                        || (choice.option == Some(CIRCLE) && member.need.level > hundredths(30)))
                    && choice.wake.is_none()
                {
                    choice.think_now(CAME_FREE);
                }
            }
        }
    }

    /// Count two animals at one spot, and any animal moved while it uses its spot.
    fn witness(&mut self, herd: &Herd, flock: &Flock) {
        let mut crowded = false;
        for spot in &self.drinking {
            let at = herd
                .animals()
                .iter()
                .filter(|a| across(a.foot, spot.at) < herd.radius())
                .count();
            crowded |= at > 1;
        }
        for perch in &self.perches {
            let at = flock
                .birds()
                .iter()
                .filter(|b| (b.position - perch.at).length() < num(0.3))
                .count();
            crowded |= at > 1;
        }
        self.counts.crowded += u64::from(crowded);
        for (i, member) in self.deer.iter().enumerate() {
            let animal = &herd.animals()[i];
            let using = member.choice.is_some_and(|c| c.option == Some(DRINK))
                && animal.standing
                && animal.errand.is_some();
            if let (true, Some(before)) = (using, self.using[i]) {
                self.counts.pushed += u64::from(before != animal.foot);
            }
            self.using[i] = using.then_some(animal.foot);
        }
    }

    /// Each deer's need.
    pub fn thirst(&self) -> impl Iterator<Item = Need> + '_ {
        self.deer.iter().map(|m| m.need)
    }

    /// Each bird's need.
    pub fn tiredness(&self) -> impl Iterator<Item = Need> + '_ {
        self.birds.iter().map(|m| m.need)
    }

    /// The drinking spots.
    #[must_use]
    pub fn drinking(&self) -> &[Errand] {
        &self.drinking
    }

    /// Where a deer waits for each drinking spot.
    #[must_use]
    pub fn waiting_places(&self) -> &[Errand] {
        &self.queues
    }

    /// The perches.
    #[must_use]
    pub fn perches(&self) -> &[Errand] {
        &self.perches
    }

    /// The smart objects' spots and who holds each.
    #[must_use]
    pub fn spots(&self) -> &Spots {
        &self.spots
    }

    /// Each deer's current option, by name, if it has joined.
    pub fn deer_options(&self) -> impl Iterator<Item = Option<&'static str>> + '_ {
        const NAMES: [&str; 4] = ["graze", "go to drink", "drink", "wait"];
        self.deer.iter().map(|m| {
            m.choice
                .and_then(|c| c.option)
                .map(|o| NAMES[usize::from(o.0)])
        })
    }

    /// What the run has seen.
    #[must_use]
    pub fn counts(&self) -> TurnCounts {
        self.counts
    }
}

/// A deer's candidates: graze, go to drink at each free drinking spot, drink at the spot it holds
/// and stands at, and wait when every spot is taken.
fn score_deer(
    scoring: &mut Scoring,
    spots: &Spots,
    i: usize,
    foot: Vector3,
    thirst: Number,
    at: Option<SpotRef>,
    shunned: Option<(Owner, u64)>,
) {
    let me = Turns::deer_entity(i);
    let _ = scoring
        .score(GRAZE)
        .by(
            "thirst",
            thirst,
            Curve::falling(hundredths(30), hundredths(90)),
        )
        .by("grass", hundredths(70), Curve::plain());
    let nearest = (0..FIRST_PERCH)
        .filter_map(|k| {
            spots.pose(SpotRef {
                owner: Owner::Piece(k),
                index: 0,
            })
        })
        .map(|(place, _)| across(place, foot))
        .fold(n(DRINK_REACH), Number::min);
    // At its spot it drinks rather than goes to it.
    let there = at.filter(|&spot| {
        spots
            .pose(spot)
            .is_some_and(|(place, _)| across(place, foot) <= num(AT_SPOT))
    });
    let reach = n(FARTHER);
    // Compare distances when choosing a spot. Once in line, follow that
    // reservation even if the route passes nearer another spot.
    let reserved = spots
        .held_by(me)
        .find(|s| shunned.is_none_or(|(away, _)| away != s.owner));
    let mut free = 0;
    for k in 0..FIRST_PERCH {
        let question = Find::nearest(me, WATER, foot, n(DRINK_REACH)).of(Owner::Piece(k));
        // A deer waiting at a spot's waiting place has the next turn there,
        // unless another already holds the spot.
        let refuse = |owner| {
            let holds = spots.holder(SpotRef { owner, index: 0 }) == Some(me);
            shunned.is_some_and(|(away, _)| away == owner)
                || reserved.is_some_and(|s| s.owner != owner)
                || (!holds
                    && spots
                        .holder(SpotRef { owner, index: 1 })
                        .is_some_and(|holder| holder != me))
        };
        if let Some(found) = spots
            .find(&question, refuse)
            .filter(|found| Some(found.spot) != there)
        {
            let farther = if reserved.is_some() {
                Number::ZERO
            } else {
                across(found.place, foot) - nearest
            };
            free += u32::from(farther < reach);
            let _ = scoring
                .score(GO)
                .about(About::Spot(found.spot))
                .by(
                    "thirst",
                    thirst,
                    Curve::rising(hundredths(30), hundredths(90)),
                )
                .by(
                    "extra distance for an unreserved spot",
                    farther,
                    Curve::falling(Number::ZERO, reach),
                );
        }
    }
    if let Some(spot) = there {
        let _ = scoring.score(DRINK).about(About::Spot(spot)).by(
            "still thirsty",
            thirst,
            Curve::rising(Number::ZERO, hundredths(6)),
        );
    }
    // It waits at the nearest free waiting place, or where it stands.
    let taken = if free == 0 { Number::ONE } else { Number::ZERO };
    // It keeps the waiting place it holds, unless it has given that spot up for a while.
    let mine = spots.held_by(me).find(|&spot| {
        spots.tags(spot).is_some_and(|t| t.carries(QUEUE))
            && shunned.is_none_or(|(away, _)| away != spot.owner)
    });
    let queue = mine.or_else(|| {
        spots
            .find(&Find::nearest(me, QUEUE, foot, nearest + reach), |owner| {
                shunned.is_some_and(|(away, _)| away == owner)
            })
            .map(|found| found.spot)
    });
    let wait = scoring.score(WAIT);
    let wait = match queue {
        Some(spot) => wait.about(About::Spot(spot)),
        None => wait,
    };
    let _ = wait
        .by(
            "thirst",
            thirst,
            Curve::rising(hundredths(40), hundredths(90)),
        )
        .by("near spots taken", taken, Curve::plain());
}

/// A bird's candidates: circle, or perch on the nearest free perch or the one it holds.
fn score_bird(
    scoring: &mut Scoring,
    spots: &Spots,
    me: Entity,
    at: Vector3,
    perched: bool,
    tired: Number,
    held: Option<SpotRef>,
) {
    let _ = scoring
        .score(CIRCLE)
        .by(
            "tired",
            tired,
            Curve::falling(hundredths(20), hundredths(90)),
        )
        .by("open sky", hundredths(80), Curve::plain());
    let perch = match held {
        Some(spot) => spots.pose(spot).map(|(place, _)| (spot, place)),
        None => spots
            .find(&Find::nearest(me, PERCH_TAG, at, n(200)), |_| false)
            .map(|found| (found.spot, found.place)),
    };
    if let Some((spot, place)) = perch {
        if perched {
            let _ = scoring.score(PERCH).about(About::Spot(spot)).by(
                "still tired",
                tired,
                Curve::rising(Number::ZERO, hundredths(6)),
            );
        } else {
            let _ = scoring
                .score(PERCH)
                .about(About::Spot(spot))
                .by(
                    "tired",
                    tired,
                    Curve::rising(hundredths(30), hundredths(90)),
                )
                .by(
                    "distance",
                    (place - at).length(),
                    Curve::falling(Number::ZERO, n(120)),
                );
        }
    }
}

impl StateEncode for Turns {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.ticks.encode(digest);
        self.spots.encode(digest);
        self.counter.encode(digest);
        for member in self.deer.iter().chain(&self.birds) {
            [member.need.level, member.need.rate].encode(digest);
            member.need.turns.encode(digest);
            member.choice.is_some().encode(digest);
            if let Some(choice) = &member.choice {
                choice.encode(digest);
            }
            let (best, from, since) = member.nearest.unwrap_or((-Number::ONE, Vector3::ZERO, 0));
            best.encode(digest);
            [from.x, from.y, from.z].encode(digest);
            since.encode(digest);
            if let Some((owner, until)) = member.shunned {
                owner.encode(digest);
                until.encode(digest);
            }
        }
    }
}
