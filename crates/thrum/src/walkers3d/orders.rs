//! What a walker is told, and the two orders that go from place to place by themselves: a round of marks
//! and a search round corners.

use crate::{
    Angle, Entity, Error, Goal3d, Level3d, Mark, Num, Random, Seconds, Vec3, num,
    space3d::{from_point, point},
    vec3,
};

use super::{
    Going, Walker3d, WalkersGround3d, ground::STEP, notice, senses::Senses3d, told::Line,
    walk::HELD,
};

/// How many searchers choose where to look next in one tick. Others stand and look about a tick longer.
pub(super) const CHOOSE: usize = 2;
/// How many places a searcher thinks of before he takes one.
const THINKS: usize = 12;
/// How long a searcher looks about at each place, walking and running.
const PAUSE: [Seconds; 2] = [Seconds::lit(1.8), Seconds::lit(0.9)];
/// How far he turns to either side as he looks about, in turns.
const TURNS: Num = num(0.18);
/// A new noise this near the place he searches is where he is already.
const SAME: Num = num(1.0);

/// What a walker is told.
#[derive(crate::Data, Copy)]
pub(super) enum Order {
    /// Go there and stand.
    Go(Goal3d),
    /// Go from one of these marks to the next, and rest at each.
    Round(Mark, Seconds),
    /// Go there, and then look round the corners within so many metres.
    Search(Goal3d, Num),
}

impl Order {
    /// Which memory it is for. There is no number zero.
    pub(super) const fn memory(&self) -> u32 {
        match self {
            Self::Go(Goal3d::Noticed(noticed)) | Self::Search(Goal3d::Noticed(noticed), _) => {
                noticed.memory
            }
            _ => 0,
        }
    }

    /// Whether it leads to somebody who is there, and so ends short of him.
    pub(super) const fn meets(&self) -> bool {
        match self {
            Self::Go(Goal3d::Noticed(noticed)) => noticed.seen,
            Self::Go(Goal3d::Entity(_)) => true,
            _ => false,
        }
    }

    /// Whom it leads to, if to anybody.
    pub(super) const fn whom(&self) -> Option<Entity> {
        match self {
            Self::Go(Goal3d::Noticed(noticed)) => noticed.who,
            Self::Go(Goal3d::Entity(who)) => Some(*who),
            _ => None,
        }
    }

    /// Whether another is this order still, with another goal at most.
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Go(one), Self::Go(two)) => match (one, two) {
                (Goal3d::Place(_), Goal3d::Place(_)) => true,
                (Goal3d::Entity(one), Goal3d::Entity(two)) => one == two,
                (Goal3d::Noticed(one), Goal3d::Noticed(two)) => one.who == two.who,
                _ => false,
            },
            (Self::Round(one, _), Self::Round(two, _)) => one == two,
            (Self::Search(..), Self::Search(..)) => true,
            _ => false,
        }
    }
}

/// Where a round or a search has come to.
#[derive(crate::Data, Copy)]
pub(super) struct Leg {
    /// Where he goes now: to a mark, or to a place in the circle he searches.
    to: Vec3,
    /// The way he faced when he came there.
    faced: Vec3,
    /// The marks of the last round he was sent on, and which of them he goes to.
    round: Option<Mark>,
    mark: u32,
    /// Where the order had him search when he began, and the middle of the circle, which is as near to
    /// that as he came.
    asked: Vec3,
    middle: Vec3,
    /// The last places he looked about from in this search, and how many there were.
    looked: [Vec3; 4],
    count: u32,
}

impl Leg {
    pub(super) const NONE: Self = Self {
        to: Vec3::ZERO,
        faced: Vec3::ZERO,
        round: None,
        mark: 0,
        asked: Vec3::ZERO,
        middle: Vec3::ZERO,
        looked: [Vec3::ZERO; 4],
        count: 0,
    };

    pub(super) const fn looks_round(&self) -> bool {
        self.count > 0
    }
}

/// Where an order sends somebody now.
#[derive(Clone, Copy)]
pub(super) struct Heads {
    pub(super) to: Vec3,
    /// Which mark that is, or whether it is where a search begins.
    mark: u32,
    begins: bool,
}

/// Somebody who looks for another place to look about from.
pub(super) struct Searcher<'a> {
    pub(super) entity: Entity,
    /// Where he stands, and on which ground.
    pub(super) spot: thrum_nav::Spot,
    pub(super) sort: usize,
    /// How high his eyes are.
    pub(super) eyes: Num,
    pub(super) senses: Option<&'a Senses3d>,
}

/// An order names a mark that is not set.
pub(super) struct NoMark(pub(super) Mark);

impl Walker3d {
    /// Walk from one of these marks to the next, in the order they were set, and rest at each for a time,
    /// looking about. It begins at the nearest, and later where it left off.
    /// ```
    /// use thrum::prelude::*;
    /// const POST: Mark = Mark::new("post");
    /// fn patrol(mut guards: Query<&mut Walker3d>) {
    ///     for walker in &mut guards { walker.walk_round(POST, seconds(2)); }
    /// }
    /// ```
    #[track_caller]
    pub fn walk_round(&mut self, marks: Mark, rest: Seconds) {
        let runs = std::mem::take(&mut self.hurries);
        self.obey(
            Order::Round(marks, rest),
            runs,
            std::panic::Location::caller(),
        );
    }

    /// Go to a place and look about there, and then round the corners that can be walked to within so
    /// many metres of it, until another order. It begins anew when the place moves farther off than that.
    /// ```
    /// use thrum::prelude::*;
    /// fn look_into(mut guards: Query<(&mut Walker3d, &Senses3d)>) {
    ///     for (walker, senses) in &mut guards {
    ///         if let Some(noise) = senses.heard() { walker.search(noise, 3); }
    ///     }
    /// }
    /// ```
    #[track_caller]
    pub fn search(&mut self, place: impl Into<Goal3d>, within: impl Into<Num>) {
        let runs = std::mem::take(&mut self.hurries);
        self.obey(
            Order::Search(place.into(), within.into().max(0)),
            runs,
            std::panic::Location::caller(),
        );
    }

    /// Take an order in.
    pub(super) fn obey(&mut self, order: Order, runs: bool, line: Line) {
        let short = self.nears.take().unwrap_or(super::SHORT);
        // One who stands short of somebody sets off again when he is to come nearer.
        if short < self.short && order.meets() && self.going == Going::Arrived {
            self.set_off();
        }
        self.short = short;
        let same = self.order.is_some_and(|old| old.same(&order));
        if same {
            // A person moves all the time, and the step says when he is far enough off to go after.
            let moved = match order {
                Order::Go(Goal3d::Place(place)) => self.goal.distance(place) > STEP,
                Order::Go(Goal3d::Noticed(to)) => !to.seen && self.goal.distance(to.place) > STEP,
                Order::Search(goal, within) => goal
                    .place()
                    .is_some_and(|place| place.distance(self.leg.asked) > within),
                _ => false,
            };
            if moved {
                self.set_off();
            }
        } else {
            self.given_up(line);
            self.face = None;
            self.fresh = true;
            self.leg.count = 0;
            self.set_off();
        }
        self.notes.note(|notes| notes.given = Some(line));
        if runs != self.runs_there {
            self.fresh = true;
        }
        self.runs_there = runs;
        self.order = Some(order);
    }

    /// Remember the order that ends now, for the tools.
    pub(super) fn given_up(&mut self, line: Line) {
        let (old, runs) = (self.order, self.runs_there);
        self.notes.note(|notes| notes.change(old, runs, line));
    }

    /// Whether his order goes from place to place by itself.
    const fn goes_on(&self) -> bool {
        matches!(self.order, Some(Order::Round(..) | Order::Search(..)))
    }

    /// Whether he looks round the corners of a search already.
    pub(super) const fn searches(&self) -> bool {
        matches!(self.order, Some(Order::Search(..))) && self.leg.looks_round()
    }

    /// Where his order sends him now. `resolve` says where a goal is.
    pub(super) fn heads(
        &self,
        at: Vec3,
        level: &Level3d<'_>,
        resolve: impl Fn(Goal3d) -> Vec3,
    ) -> Result<Option<Heads>, NoMark> {
        let Some(order) = self.order else {
            return Ok(None);
        };
        let heads = match order {
            Order::Go(goal) => Heads {
                to: resolve(goal),
                mark: self.leg.mark,
                begins: false,
            },
            Order::Round(marks, rest) => self.next_mark(at, marks, rest, level)?,
            Order::Search(goal, within) => {
                let place = resolve(goal);
                let moved = place.distance(self.leg.asked);
                let news = order.memory() != self.mind.memory && moved > SAME;
                let begins = !self.leg.looks_round() || moved > within || news;
                Heads {
                    to: if begins { place } else { self.leg.to },
                    mark: self.leg.mark,
                    begins,
                }
            }
        };
        Ok(Some(heads))
    }

    /// The mark he goes to, which is the next one once he has rested.
    fn next_mark(
        &self,
        at: Vec3,
        marks: Mark,
        rest: Seconds,
        level: &Level3d<'_>,
    ) -> Result<Heads, NoMark> {
        let places = || level.marks(marks).zip(0_u32..);
        let count = places().count();
        let count = u32::try_from(count).unwrap_or(u32::MAX);
        let rested = self.stood > Seconds::ZERO && self.stood >= rest;
        let next = (self.leg.round == Some(marks)).then(|| {
            let on = u32::from(rested);
            (self.leg.mark % count.max(1) + on) % count.max(1)
        });
        let near = |best: (Vec3, u32), next: (Vec3, u32)| {
            if next.0.distance(at) < best.0.distance(at) {
                next
            } else {
                best
            }
        };
        let found = match next {
            Some(next) => places().find(|&(_, index)| index == next),
            None => places().reduce(near),
        };
        let (to, mark) = found.ok_or(NoMark(marks))?;
        Ok(Heads {
            to,
            mark,
            begins: false,
        })
    }

    /// Go where the order sends him, and remember which way he faces when he stands there.
    pub(super) fn head(&mut self, heads: Heads, facing: Vec3) {
        if !self.goes_on() {
            return;
        }
        if let Some(Order::Round(marks, _)) = self.order {
            self.leg.round = Some(marks);
        }
        if heads.begins {
            self.leg.count = 0;
            self.leg.asked = heads.to;
        }
        let moves = self.goal.distance(heads.to) > STEP;
        if moves || heads.mark != self.leg.mark {
            self.set_off();
        }
        self.leg.mark = heads.mark;
        self.leg.to = heads.to;
        if !self.stands() {
            self.leg.faced = Vec3::ZERO;
        } else if self.leg.faced == Vec3::ZERO {
            self.leg.faced = facing;
        }
    }

    /// Which way he looks while he stands on a round or a search: ahead, to the left, to the right and
    /// ahead again.
    pub(super) fn looks_about(&self) -> Option<Vec3> {
        if !self.goes_on() || !self.stands() || self.leg.faced == Vec3::ZERO {
            return None;
        }
        let pace = if self.runs_there { 2 } else { 1 };
        let time = self.stood.num() * pace;
        let time = time - (time / 6).floor() * 6;
        let turn = if time < 0.2 || time > 3 {
            Num::ZERO
        } else if time < 1.2 {
            TURNS
        } else {
            -TURNS
        };
        let turn = Angle::turns(turn);
        let ahead = self.leg.faced;
        let left = vec3(ahead.z, 0, -ahead.x);
        Some(ahead * turn.cos() + left * turn.sin())
    }

    /// Whether he has looked about long enough where he stands to look round another corner.
    pub(super) fn looks_on(&self) -> bool {
        matches!(self.order, Some(Order::Search(..)))
            && self.going != Going::Falling
            && self.stood >= PAUSE[usize::from(self.runs_there)]
    }

    /// Choose the next place to look about from: one that the last ones do not show, if there is one.
    pub(super) fn look_round(
        &mut self,
        searcher: &Searcher<'_>,
        ground: &WalkersGround3d,
        level: &Level3d<'_>,
        random: &Random,
    ) -> Vec3 {
        let Some(Order::Search(_, within)) = self.order else {
            return self.goal;
        };
        let here = from_point(searcher.spot.at);
        let leg = &mut self.leg;
        if leg.count == 0 {
            leg.middle = here;
        }
        leg.looked[leg.count as usize % 4] = here;
        leg.count = leg.count.saturating_add(1);
        let looked = &leg.looked[..(leg.count as usize).min(4)];
        let mut random = random.for_entity(searcher.entity);
        let mut draw = || random.between(Num::ZERO, Num::ONE).0;
        let land = ground.ground(searcher.sort);
        let around = land.around(searcher.spot, point(leg.middle), within.0);
        let up = vec3(0, searcher.eyes, 0);
        let mut best: Option<(bool, Num, Vec3)> = None;
        for _ in 0..THINKS {
            let Some(place) = land.pick(&around, &mut draw).map(from_point) else {
                break;
            };
            let off = |other: Vec3| place.distance(other);
            let off = looked.iter().map(|&other| off(other)).reduce(Num::min);
            let off = off.unwrap_or(Num::ZERO);
            // Rays are dear, so only a place that is worth going to is looked at.
            let worth = off > within / 4 && off > 1;
            let hidden = worth
                && looked
                    .iter()
                    .all(|&other| !notice::clear(level, searcher.senses, place + up, other + up));
            let better = best.is_none_or(|(shown, least, _)| (hidden, off) > (shown, least));
            if better {
                best = Some((hidden, off, place));
            }
            if hidden {
                break;
            }
        }
        let to = best.map_or(here, |(.., place)| place);
        leg.to = to;
        leg.faced = Vec3::ZERO;
        self.set_off();
        to
    }

    /// What to say when an order names a mark that is not set.
    pub(super) fn no_mark(&self, entity: Entity, NoMark(mark): &NoMark) -> Error {
        Error::refused(
            "T0630",
            format!("walkers3d::step, entity {entity}"),
            format!(
                "{}walk_round names the mark {mark:?}, and the level has none",
                self.notes.line()
            ),
            "Set it with LevelMut3d::set_mark in an on_enter rule, once for each place.",
        )
    }
}

/// What a walker has in mind as he goes: a memory that waits until he has been there.
#[derive(crate::Data, Copy, Eq)]
pub(super) struct Mind {
    /// Which memory his order is for.
    pub(super) memory: u32,
    /// Whether he has stood since it was, where he was sent or as near as he can get.
    reached: bool,
    /// How long he has been on his way for it.
    gone: Seconds,
}

/// The longest that a memory waits for whoever is on his way.
const WAITS: Seconds = Seconds::lit(60.0);

impl Mind {
    pub(super) const NONE: Self = Self {
        memory: 0,
        reached: false,
        gone: Seconds::ZERO,
    };
}

impl Walker3d {
    /// Which memory is not to fade in this tick, as he is on his way to look into it.
    pub(super) fn keeps(&mut self, tick: Seconds) -> Option<u32> {
        let memory = self.order.map_or(0, |order| order.memory());
        if memory != self.mind.memory {
            self.mind = Mind {
                memory,
                ..Mind::NONE
            };
        }
        if memory == 0 {
            return None;
        }
        self.mind.reached |= self.stands() || self.searches() || self.slow >= HELD;
        self.mind.gone += tick;
        (!self.mind.reached && self.mind.gone < WAITS).then_some(memory)
    }

    /// The memory that waits for him to get there.
    #[cfg(feature = "dev")]
    pub(super) fn kept(&self) -> Option<u32> {
        let waits = !self.mind.reached && self.mind.gone < WAITS;
        (waits && self.mind.memory != 0).then_some(self.mind.memory)
    }
}
