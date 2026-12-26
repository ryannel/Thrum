//! Which thing is which among those that a world played ahead makes.
//!
//! Things are numbered in the order they are made. So another player's shot that a guess did not have takes the number
//! of the player's own, and that one gets the next. The number is right in the world and wrong on the screen, which has
//! drawn the one and would go on as if it were the other. The screen therefore knows a thing by what made it: the rule,
//! the player it ran for, what it made, and about when and where. When a tick is played again and makes the thing
//! again, it keeps its name, and what the screen holds of it goes with it to its new number.
use std::{
    any::TypeId,
    collections::{HashMap, VecDeque},
};

use glam::Vec3;

use crate::{Entity, Player};

/// The rule that made something, and the player it ran for, if it runs once for each.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct Maker {
    pub(crate) rule: usize,
    pub(crate) player: Option<Player>,
}

/// What a rule made: a tuple of components of these types, or a prefab.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Bundle(TypeId),
    Prefab(Option<u128>),
}

/// Something that a tick made.
#[derive(Clone, Copy)]
pub(crate) struct Newborn {
    entity: Entity,
    maker: Maker,
    kind: Kind,
}

/// What the tick that is being stepped has made, on a machine that may have to step it again.
#[derive(Default)]
pub(crate) struct Newborns {
    /// The rule that runs.
    pub(crate) maker: Maker,
    all: Vec<Newborn>,
}

impl Newborns {
    pub(crate) fn push(&mut self, entity: Entity, kind: Kind) {
        let maker = self.maker;
        self.all.push(Newborn {
            entity,
            maker,
            kind,
        });
    }

    pub(crate) fn clear(&mut self) {
        self.all.clear();
    }

    /// Each of them with where it stands, as `place` says.
    pub(crate) fn placed(
        &self,
        place: impl Fn(Entity) -> Option<Vec3>,
    ) -> Vec<(Newborn, Option<Vec3>)> {
        let born = self.all.iter();
        born.map(|&born| (born, place(born.entity))).collect()
    }
}

struct Birth {
    tick: u64,
    born: Newborn,
    /// Which of those that its maker made in the tick, of its kind.
    nth: u32,
    /// Where it stood at the end of the tick, if it was still there.
    place: Option<Vec3>,
    name: u128,
    /// The ticks as they were last played made it too.
    stands: bool,
    /// Its number in the ticks that are being played again.
    was: Option<Entity>,
}

/// What two births have in common when one is just what the other was guessed to be.
type Exact = (u64, Maker, Kind, Option<[u32; 3]>, u32);

impl Birth {
    /// One hand makes its things in an order of its own, wherever it is. A rule that runs for everybody makes them in
    /// an order that anybody can change, and there the place says which is which.
    fn exactly(&self) -> Exact {
        let Newborn { maker, kind, .. } = self.born;
        if maker.player.is_some() {
            return (self.tick, maker, kind, None, self.nth);
        }
        let place = self.place.map(|at| at.to_array().map(f32::to_bits));
        (self.tick, maker, kind, place, 0)
    }

    /// How far apart two births are in place and in ticks, or `None` when they are not the same thing.
    fn apart(&self, other: &Self, near: u64, within: f32) -> Option<(f32, u64)> {
        let ticks = self.tick.abs_diff(other.tick);
        if self.born.maker != other.born.maker || self.born.kind != other.born.kind || ticks > near
        {
            return None;
        }
        if self.born.maker.player.is_some() {
            return (self.nth == other.nth).then_some((0.0, ticks));
        }
        let far = self.place?.distance(other.place?);
        (far <= within).then_some((far, ticks))
    }
}

/// What the screen calls each thing that a guess made, whatever its number is by now.
#[derive(Default)]
pub(crate) struct Names {
    /// Each with whether it was gone when last looked for.
    given: HashMap<Entity, (u128, bool)>,
    count: u128,
}

/// Names are far from every number: entities are counted from one. The low half of a name tells it apart, as that of a
/// number does.
const NAMED: u128 = 1 << 63;

impl Names {
    /// What the screen calls it: its number, unless a guess made it.
    pub(crate) fn of(&self, entity: Entity) -> u128 {
        let given = self.given.get(&entity);
        given.map_or(entity.0, |&(name, _)| name)
    }

    fn next(&mut self) -> u128 {
        self.count += 1;
        NAMED | self.count
    }
}

/// The things that the ticks not yet confirmed have made.
#[derive(Default)]
pub(crate) struct Births {
    known: Vec<Birth>,
    /// Made in ticks just played, and not yet held against what is known.
    fresh: Vec<Birth>,
    pub(crate) names: Names,
    /// How far from where it was guessed a thing that a rule for everybody made can be the same thing.
    within: f32,
}

/// The numbers that a guess gave, with what they are now that its ticks were played again.
pub(crate) struct Renumbered {
    now: HashMap<Entity, Option<Entity>>,
    /// The numbers that were another thing's.
    taken: Vec<Entity>,
}

impl Renumbered {
    /// The first of each pair is the second now. `made` are all the numbers that the ticks just played gave.
    pub(crate) fn new(now: HashMap<Entity, Option<Entity>>, made: &[Entity]) -> Self {
        let another = |entity: &&Entity| now.get(entity).is_some_and(|now| *now != Some(**entity));
        let taken = made.iter().filter(another).copied().collect();
        Self { now, taken }
    }

    /// Whether every number is still the same thing's.
    pub(crate) fn is_empty(&self) -> bool {
        self.now.iter().all(|(&was, &now)| now == Some(was))
    }

    /// The number that a thing has now, or `None` when it did not come to be.
    pub(crate) fn of(&self, entity: Entity) -> Option<Entity> {
        self.now.get(&entity).copied().unwrap_or(Some(entity))
    }

    /// The same values, each held by its thing's number now.
    pub(crate) fn keys<Held, V>(&self, held: &mut Held)
    where
        Held: Default + IntoIterator<Item = (Entity, V)> + Extend<(Entity, V)>,
    {
        let all = std::mem::take(held).into_iter();
        held.extend(all.filter_map(|(entity, value)| Some((self.of(entity)?, value))));
    }

    /// The numbers that now name something else than the last picture had by them.
    pub(crate) fn taken(&self) -> impl Iterator<Item = Entity> + '_ {
        self.taken.iter().copied()
    }
}

impl Births {
    /// Every tick after this one is about to be played again.
    pub(crate) fn play_again(&mut self, after: u64, within: f32) {
        self.within = within;
        for birth in self.known.iter_mut().filter(|birth| birth.tick > after) {
            if std::mem::take(&mut birth.stands) {
                birth.was = Some(birth.born.entity);
                self.names.given.remove(&birth.born.entity);
            }
        }
    }

    /// A tick made these, which stand where they are given.
    pub(crate) fn note(&mut self, tick: u64, born: Vec<(Newborn, Option<Vec3>)>) {
        let mut counts: HashMap<(Maker, Kind), u32> = HashMap::new();
        for (born, place) in born {
            let count = counts.entry((born.maker, born.kind)).or_default();
            let nth = *count;
            *count += 1;
            self.fresh.push(Birth {
                tick,
                born,
                nth,
                place,
                name: 0,
                stands: true,
                was: None,
            });
        }
    }

    /// Find which of the things just made are ones the screen knows, and name the others.
    pub(crate) fn recognize(&mut self, near: u64) -> Renumbered {
        let fresh = std::mem::take(&mut self.fresh);
        let same = self.pair(&fresh, near);
        let mut now = HashMap::new();
        let made: Vec<Entity> = fresh.iter().map(|birth| birth.born.entity).collect();
        for (mut birth, same) in fresh.into_iter().zip(same) {
            let known = same.map(|index| &mut self.known[index]);
            birth.name = known
                .as_ref()
                .map_or_else(|| self.names.next(), |known| known.name);
            let entity = birth.born.entity;
            self.names.given.insert(entity, (birth.name, false));
            if let Some(known) = known {
                if let Some(was) = known.was {
                    now.insert(was, Some(entity));
                }
                *known = birth;
            } else {
                self.known.push(birth);
            }
        }
        for birth in self.known.iter_mut().filter(|birth| !birth.stands) {
            if let Some(was) = birth.was.take() {
                now.insert(was, None);
            }
        }
        Renumbered::new(now, &made)
    }

    /// For each of these the known thing that it is.
    fn pair(&self, fresh: &[Birth], near: u64) -> Vec<Option<usize>> {
        let mut same = vec![None; fresh.len()];
        let gone = |index: &usize| !self.known[*index].stands;
        let mut waiting: Vec<usize> = (0..self.known.len()).filter(gone).collect();
        if waiting.is_empty() {
            return same;
        }
        // What came out just as it was guessed is that, whoever else made something meanwhile.
        let mut exact: HashMap<Exact, VecDeque<usize>> = HashMap::new();
        for &index in &waiting {
            let known = exact.entry(self.known[index].exactly()).or_default();
            known.push_back(index);
        }
        for (same, birth) in same.iter_mut().zip(fresh) {
            let known = exact.get_mut(&birth.exactly());
            *same = known.and_then(VecDeque::pop_front);
        }
        // Then what came a little sooner or later, or a little way off, the nearest first.
        let mut found = vec![false; self.known.len()];
        for &known in same.iter().flatten() {
            found[known] = true;
        }
        waiting.retain(|&known| !found[known]);
        let mut alike: HashMap<(Maker, Kind), Vec<usize>> = HashMap::new();
        for known in waiting {
            let Newborn { maker, kind, .. } = self.known[known].born;
            alike.entry((maker, kind)).or_default().push(known);
        }
        let mut pairs = Vec::new();
        for (at, birth) in fresh.iter().enumerate() {
            let Some(alike) = alike.get(&(birth.born.maker, birth.born.kind)) else {
                continue;
            };
            if same[at].is_some() {
                continue;
            }
            let apart = |&known: &usize| {
                let (far, ticks) = birth.apart(&self.known[known], near, self.within)?;
                Some((far, ticks, at, known))
            };
            // A rule that makes a hail of things has a few that each could be, and the rest are not looked at.
            let mut close: Vec<_> = alike.iter().filter_map(apart).collect();
            if close.len() > CLOSE {
                close.select_nth_unstable_by(CLOSE, nearer);
                close.truncate(CLOSE);
            }
            pairs.extend(close);
        }
        pairs.sort_unstable_by(nearer);
        for (.., birth, known) in pairs {
            if same[birth].is_none() && !std::mem::replace(&mut found[known], true) {
                same[birth] = Some(known);
            }
        }
        same
    }

    /// The match has said all it will about the ticks up to this one.
    pub(crate) fn settle(&mut self, confirmed: u64, near: u64, lives: impl Fn(Entity) -> bool) {
        self.known.retain(|birth| {
            birth.tick > confirmed || !birth.stands && birth.tick + near >= confirmed
        });
        // What is gone twice in so long a time is in no tick that can be played again.
        if confirmed.is_multiple_of(LOOKS_AFTER) {
            self.names.given.retain(|&entity, (_, gone)| {
                let was_gone = std::mem::replace(gone, !lives(entity));
                !(was_gone && *gone)
            });
        }
    }

    /// Nothing that the world holds now will be made again.
    pub(crate) fn forget(&mut self) {
        self.known.clear();
        self.fresh.clear();
    }
}

/// How far apart two births are in place and in ticks, and which they are.
type Pair = (f32, u64, usize, usize);

fn nearer(a: &Pair, b: &Pair) -> std::cmp::Ordering {
    let far = a.0.total_cmp(&b.0);
    far.then_with(|| (a.1, a.2, a.3).cmp(&(b.1, b.2, b.3)))
}

/// The most things that one that was just made is held against.
const CLOSE: usize = 4;

/// How many ticks lie between two looks for names that nothing has any more: more than a match is ever ahead.
const LOOKS_AFTER: u64 = 256;

#[cfg(test)]
mod tests {
    use super::*;

    const SHOT: Kind = Kind::Bundle(TypeId::of::<u8>());
    const RULE: Maker = Maker {
        rule: 4,
        player: None,
    };
    const HAND: Maker = Maker {
        rule: 4,
        player: Some(Player::FIRST),
    };

    fn make(births: &mut Births, tick: u64, made: &[(u128, Maker, f32)]) -> Renumbered {
        let made = made.iter().map(|&(entity, maker, at)| {
            let born = Newborn {
                entity: Entity(entity),
                maker,
                kind: SHOT,
            };
            (born, Some(Vec3::X * at))
        });
        births.note(tick, made.collect());
        births.recognize(7)
    }

    #[test]
    fn a_thing_keeps_its_name_when_another_takes_its_number() {
        for maker in [HAND, RULE] {
            let mut births = Births::default();
            make(&mut births, 20, &[(3, maker, 5.0)]);
            let name = births.names.of(Entity(3));
            assert_ne!(name, 3);
            births.play_again(10, 0.5);
            let another = Maker { rule: 2, ..RULE };
            let near = if maker == HAND { another } else { RULE };
            let renumbered = make(&mut births, 20, &[(3, near, 90.0), (4, maker, 5.0)]);
            assert_eq!(renumbered.of(Entity(3)), Some(Entity(4)));
            assert_eq!(renumbered.of(Entity(2)), Some(Entity(2)));
            assert_eq!(renumbered.taken().collect::<Vec<_>>(), [Entity(3)]);
            assert_eq!(births.names.of(Entity(4)), name);
            assert_ne!(births.names.of(Entity(3)), name);
        }
    }

    #[test]
    fn what_a_hand_makes_is_known_anywhere_and_what_a_rule_for_all_makes_only_near_by() {
        for (maker, far, same) in [(HAND, 40.0, true), (RULE, 0.4, true), (RULE, 40.0, false)] {
            let mut births = Births::default();
            make(&mut births, 20, &[(3, maker, 0.0)]);
            let name = births.names.of(Entity(3));
            births.play_again(10, 0.5);
            // It comes two ticks later than it was guessed.
            let renumbered = make(&mut births, 22, &[(3, maker, far)]);
            assert_eq!(renumbered.is_empty(), same);
            assert_eq!(births.names.of(Entity(3)) == name, same);
        }
    }

    #[test]
    fn the_nearest_is_the_same_thing_and_not_the_first() {
        let mut births = Births::default();
        make(&mut births, 20, &[(3, RULE, 0.0), (4, RULE, 3.0)]);
        births.play_again(10, 4.0);
        let made = [(3, RULE, 2.9), (4, RULE, 0.2), (5, RULE, 1.0)];
        let renumbered = make(&mut births, 20, &made);
        assert_eq!(renumbered.of(Entity(3)), Some(Entity(4)));
        assert_eq!(renumbered.of(Entity(4)), Some(Entity(3)));
    }

    #[test]
    fn each_thing_of_a_hail_is_known_again() {
        let at = |x: u8| f32::from(x);
        let mut births = Births::default();
        let hail: Vec<_> = (0..20).map(|n| (3 + u128::from(n), RULE, at(n))).collect();
        make(&mut births, 20, &hail);
        births.play_again(10, 6.0);
        // Another's comes first, and all of them stand a little further on.
        let mut again = vec![(3, RULE, 90.0)];
        again.extend((0..20).map(|n| (4 + u128::from(n), RULE, at(n) + 0.2)));
        let renumbered = make(&mut births, 20, &again);
        assert!((3..23).all(|was| renumbered.of(Entity(was)) == Some(Entity(was + 1))));
    }

    #[test]
    fn a_thing_that_did_not_come_to_be_is_no_number() {
        let mut births = Births::default();
        make(&mut births, 20, &[(3, HAND, 0.0)]);
        births.play_again(10, 1.0);
        assert_eq!(make(&mut births, 20, &[]).of(Entity(3)), None);
        // It is still known when it comes after all, and forgotten when the match is long past it.
        births.settle(22, 7, |_| true);
        let name = births.known[0].name;
        make(&mut births, 25, &[(3, HAND, 0.0)]);
        assert_eq!(births.names.of(Entity(3)), name);
        births.settle(25, 7, |_| true);
        assert!(births.known.is_empty());
        assert_eq!(births.names.of(Entity(3)), name);
        for tick in [LOOKS_AFTER, 2 * LOOKS_AFTER] {
            assert_eq!(births.names.of(Entity(3)), name);
            births.settle(tick, 7, |_| false);
        }
        assert_eq!(births.names.of(Entity(3)), 3);
    }
}
