//! Every place an exploring player has been, and which to start the next attempt from.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap, HashMap, HashSet},
};

use serde::{Deserialize, Serialize};

use super::Dice;

/// How a player plays an attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Temper {
    /// One thing at a time, each long enough to see what it does.
    Careful,
    /// Everything at once, let go and pressed again within a few ticks.
    Reckless,
}

/// Where a play stands, as coarsely as the search tells one moment from another: what the game says
/// of itself, and the square or cube of the level its player is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Spot {
    /// The game's own words, as one number.
    pub state: u64,
    /// The level, as a number. Every state is of one.
    pub level: u64,
    /// The cell of the level, across, up and deep.
    pub place: [i32; 3],
}

impl Spot {
    /// The cells beside this one, across and deep.
    fn beside(self) -> [Self; 4] {
        [(1, 0), (-1, 0), (0, 1), (0, -1)].map(|(x, z)| {
            let mut next = self;
            next.place[0] += x;
            next.place[2] += z;
            next
        })
    }
}

/// A moment on somebody's way: what was played from the moment before it, and the world there.
#[derive(Clone, Debug)]
pub struct Node<H, W> {
    /// The moment it was played from. None for the start of a world.
    pub from: Option<usize>,
    /// What was played since `from`.
    pub hands: Vec<H>,
    /// The world's tick.
    pub tick: u64,
    /// The place it is in, as it was told apart when it was made.
    pub spot: Spot,
    /// The player's place, in the game's units.
    pub at: [f32; 3],
    /// Whether the player stood there.
    pub stands: bool,
    /// Whether every step of the way here was careful.
    pub careful: bool,
    /// The attempt that came here.
    pub attempt: u64,
    /// The world, while there is room for it.
    pub world: Option<W>,
}

/// A place somebody has been.
#[derive(Clone, Debug)]
pub struct Cell {
    /// Where it is.
    pub spot: Spot,
    /// The player's place there, in the game's units.
    pub at: [f32; 3],
    /// Whether the player stood there, and did not only pass through the air.
    pub stands: bool,
    /// The moment to go back to.
    pub node: usize,
    /// The moment to go back to for a player who has been careful all the way, if one came.
    pub careful: Option<usize>,
    /// Attempts begun here.
    pub tries: u32,
    /// Those of them that the game broke, which say nothing of where else they would have gone.
    pub broken: u32,
    /// Times somebody was seen here.
    pub visits: u64,
    /// The attempt that found it.
    pub found: u64,
    /// Sides of it nobody has been to.
    open: u8,
}

/// Something an attempt passed.
#[derive(Clone, Debug)]
pub struct Seen<H, W> {
    /// Where.
    pub spot: Spot,
    /// The player's place, in the game's units.
    pub at: [f32; 3],
    /// Whether the player stood.
    pub stands: bool,
    /// The world's tick.
    pub tick: u64,
    /// Whether the player did not come here from the place before, but was put here.
    pub jumped: bool,
    /// The world there with what was played since the last one kept, if it is worth keeping.
    pub kept: Option<(Vec<H>, W)>,
}

/// What came of an attempt, as far as the archive learns from it.
#[derive(Clone, Debug)]
pub struct Learned<H, W> {
    /// The attempt.
    pub attempt: Attempt,
    /// What it passed, in order. The first is where it began.
    pub seen: Vec<Seen<H, W>>,
}

/// An attempt to make: play on from a moment, in this temper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attempt {
    /// Counts attempts, and seeds the chances of this one.
    pub number: u64,
    /// The moment it begins at.
    pub node: usize,
    /// How it is played.
    pub temper: Temper,
}

/// A place of a level: the level and the cell in it.
type At = (u64, [i32; 3]);

/// How to get to a place from everywhere there is a known way from.
#[derive(Clone, Debug)]
pub struct Guide {
    to: At,
    /// From each place, how many ticks it is, and the moment whose hands lead on from there.
    next: HashMap<At, (u32, usize)>,
}

impl Guide {
    /// Whether this is the place.
    #[must_use]
    pub fn is_there(&self, spot: Spot) -> bool {
        self.to == (spot.level, spot.place)
    }

    /// The moment whose hands somebody played from here towards it.
    #[must_use]
    pub fn next(&self, spot: Spot) -> Option<usize> {
        let (_, node) = self.next.get(&(spot.level, spot.place))?;
        (*node != usize::MAX).then_some(*node)
    }
}

/// The places of one state of the game, or of one level.
#[derive(Clone, Debug, Default)]
struct Group {
    /// How many states were found before this one.
    index: usize,
    cells: Vec<u32>,
    tries: u32,
}

/// A place of a level, in whatever states of the game somebody was there.
#[derive(Clone, Debug)]
struct Place {
    cells: Vec<u32>,
    level: usize,
    tries: u32,
    visits: u64,
    open: u8,
    stands: bool,
    careful: bool,
}

/// Choose a group that was tried little for its size, one that was found late sooner.
fn weigh<'a>(
    groups: impl ExactSizeIterator<Item = &'a Group> + Clone,
    dice: &mut Dice,
) -> Option<usize> {
    let count = groups.len().max(1);
    dice.weighed(groups.enumerate().map(|(index, group)| {
        #[expect(clippy::cast_precision_loss, reason = "counts of places and states")]
        let cells = group.cells.len() as f64;
        let tried = f64::from(group.tries) / cells;
        newest(index, count) * cells.sqrt() / (1.0 + tried).sqrt()
    }))
}

/// How much more it is worth to go on from what was found late.
fn newest(index: usize, count: usize) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "counts of states")]
    let late = (index + 1) as f64 / count as f64;
    0.2 + late * late
}

/// How much a place is worth trying from: more where nobody has been beside it and where players
/// seldom come, less in the air. What everybody passes is easily passed again. The far side of a
/// jump that one in a thousand makes is where the way goes on.
fn worth(stands: bool, open: u8, tries: u32, visits: u64) -> f64 {
    let air = if stands { 1.0 } else { 0.3 };
    #[expect(clippy::cast_precision_loss, reason = "a count of looks")]
    let seen = (1 + visits) as f64;
    air * f64::from(1 + open) / (f64::from(1 + tries) * seen).sqrt()
}

/// Every place an exploring player has been.
#[derive(Clone, Debug)]
pub struct Archive<H, W> {
    nodes: Vec<Node<H, W>>,
    cells: Vec<Cell>,
    at: HashMap<Spot, u32>,
    states: BTreeMap<u64, Group>,
    /// States in the order they were found.
    order: Vec<u64>,
    /// Levels in the order they were found, each with its places.
    levels: Vec<(u64, Group)>,
    places: Vec<Place>,
    by_place: HashMap<At, u32>,
    steps: HashSet<(u32, u32)>,
    /// Times the player was put from one place to another.
    jumps: BTreeMap<(u32, u32), u64>,
    /// Places where the game changed for somebody, each with the moment after it did.
    changes: Vec<usize>,
    changed_at: HashSet<At>,
    /// Steps into each place: from where, the moment whose hands made it, and its ticks.
    into: HashMap<At, Vec<(At, usize, u32)>>,
    /// Worlds kept, oldest first, and how many there is room for.
    worlds: Vec<usize>,
    room: usize,
}

impl Cell {
    /// Attempts from here that were played to their end.
    #[must_use]
    pub const fn whole(&self) -> u32 {
        self.tries.saturating_sub(self.broken)
    }
}

impl<H: Clone, W> Archive<H, W> {
    /// An archive with room for this many worlds. A place whose world had to go is reached again by
    /// playing the way to it from the nearest world that was kept.
    #[must_use]
    pub fn new(room: usize) -> Self {
        Self {
            nodes: Vec::new(),
            cells: Vec::new(),
            at: HashMap::new(),
            states: BTreeMap::new(),
            order: Vec::new(),
            levels: Vec::new(),
            places: Vec::new(),
            by_place: HashMap::new(),
            steps: HashSet::new(),
            jumps: BTreeMap::new(),
            changes: Vec::new(),
            changed_at: HashSet::new(),
            into: HashMap::new(),
            worlds: Vec::new(),
            room: room.max(1),
        }
    }

    /// Every place, in the order they were found.
    #[must_use]
    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    /// A moment somebody's way led through.
    #[must_use]
    pub fn node(&self, index: usize) -> &Node<H, W> {
        &self.nodes[index]
    }

    /// The states of the game that were found, in order.
    #[must_use]
    pub fn states(&self) -> &[u64] {
        &self.order
    }

    /// Whether somebody has seen the game in this state.
    #[must_use]
    pub fn knows(&self, state: u64) -> bool {
        self.states.contains_key(&state)
    }

    /// The place with this spot.
    #[must_use]
    pub fn find(&self, spot: Spot) -> Option<usize> {
        self.at.get(&spot).map(|&cell| cell as usize)
    }

    /// How often the player was put from one place to another, which is no step: back to a start, or
    /// through a portal.
    #[must_use]
    pub const fn jumps(&self) -> &BTreeMap<(u32, u32), u64> {
        &self.jumps
    }

    /// Steps seen from one place to another.
    #[must_use]
    pub fn steps(&self) -> Vec<(u32, u32)> {
        let mut steps: Vec<_> = self.steps.iter().copied().collect();
        steps.sort_unstable();
        steps
    }

    /// Begin a world, and say which moment that is.
    pub fn root(&mut self, seen: Seen<H, W>) -> usize {
        let node = self.nodes.len();
        let world = seen.kept.map(|(_, world)| world);
        self.nodes.push(Node {
            from: None,
            hands: Vec::new(),
            tick: seen.tick,
            spot: seen.spot,
            at: seen.at,
            stands: seen.stands,
            careful: true,
            attempt: 0,
            world,
        });
        self.place(seen.spot, seen.at, seen.stands, node, true, 0);
        node
    }

    /// Whether the world at this spot is worth keeping: nobody has been there, or no careful player
    /// has, or the way to it was much longer.
    #[must_use]
    pub fn wants(&self, spot: Spot, tick: u64, careful: bool) -> bool {
        let Some(cell) = self.find(spot) else {
            return true;
        };
        let cell = &self.cells[cell];
        if careful && cell.careful.is_none() {
            return true;
        }
        let known = if careful {
            cell.careful.unwrap_or(cell.node)
        } else {
            cell.node
        };
        shorter(tick, self.nodes[known].tick)
    }

    /// Take in what an attempt passed. Says how many places nobody had been to.
    pub fn learn(&mut self, learned: Learned<H, W>) -> usize {
        let Learned { attempt, seen } = learned;
        let careful = self.nodes[attempt.node].careful && attempt.temper == Temper::Careful;
        let mut last = attempt.node;
        let (mut state, mut jumped) = (None, false);
        let (mut before, mut new) = (None::<u32>, 0);
        // A place that nobody kept may lie between, and being put there is no step either.
        let mut put = false;
        for seen in seen {
            jumped |= seen.jumped;
            put |= seen.jumped;
            if let Some((hands, world)) = seen.kept {
                let node = self.nodes.len();
                self.nodes.push(Node {
                    from: Some(last),
                    hands,
                    tick: seen.tick,
                    spot: seen.spot,
                    at: seen.at,
                    stands: seen.stands,
                    careful,
                    attempt: attempt.number,
                    world: Some(world),
                });
                self.worlds.push(node);
                if !std::mem::take(&mut jumped) {
                    self.step(last, node);
                }
                last = node;
                let place = (seen.spot.level, seen.spot.place);
                if state.is_some_and(|state| state != seen.spot.state)
                    && !seen.jumped
                    && self.changed_at.insert(place)
                {
                    self.changes.push(node);
                }
                let cells = self.cells.len();
                self.place(
                    seen.spot,
                    seen.at,
                    seen.stands,
                    node,
                    careful,
                    attempt.number,
                );
                new += self.cells.len() - cells;
            }
            state = Some(seen.spot.state);
            let Some(&here) = self.at.get(&seen.spot) else {
                continue;
            };
            let cell = &mut self.cells[here as usize];
            cell.visits += 1;
            let place = self.by_place[&(seen.spot.level, seen.spot.place)];
            let place = &mut self.places[place as usize];
            place.visits += 1;
            if seen.stands && !cell.stands {
                // Where it stood says more of the level than where it flew by.
                (cell.stands, cell.at) = (true, seen.at);
                place.stands = true;
            }
            if let Some(before) = before.filter(|before| *before != here) {
                if put {
                    *self.jumps.entry((before, here)).or_default() += 1;
                } else {
                    self.steps.insert((before, here));
                }
            }
            before = Some(here);
            put = false;
        }
        self.forget();
        new
    }

    /// Remember that the game broke an attempt that began at this moment.
    pub fn broke(&mut self, node: usize) {
        if let Some(cell) = self.find(self.nodes[node].spot) {
            self.cells[cell].broken += 1;
        }
    }

    fn place(
        &mut self,
        spot: Spot,
        at: [f32; 3],
        stands: bool,
        node: usize,
        careful: bool,
        attempt: u64,
    ) {
        if careful && let Some(&place) = self.by_place.get(&(spot.level, spot.place)) {
            self.places[place as usize].careful = true;
        }
        if let Some(&known) = self.at.get(&spot) {
            let tick = self.nodes[node].tick;
            let (first, kept) = {
                let cell = &self.cells[known as usize];
                (cell.node, cell.careful)
            };
            if careful && kept.is_none_or(|kept| shorter(tick, self.nodes[kept].tick)) {
                self.cells[known as usize].careful = Some(node);
            }
            if shorter(tick, self.nodes[first].tick) {
                self.cells[known as usize].node = node;
            }
            return;
        }
        let index = u32::try_from(self.cells.len()).expect("fewer places than an index holds");
        let mut open = 4;
        for beside in spot.beside() {
            if let Some(&near) = self.at.get(&beside) {
                open -= 1;
                let near = &mut self.cells[near as usize];
                near.open = near.open.saturating_sub(1);
            }
        }
        self.cells.push(Cell {
            spot,
            at,
            stands,
            node,
            careful: careful.then_some(node),
            tries: 0,
            broken: 0,
            visits: 0,
            found: attempt,
            open,
        });
        self.at.insert(spot, index);
        self.put(spot, index, stands, careful);
        let known = self.order.len();
        let state = self.states.entry(spot.state).or_insert_with(|| {
            self.order.push(spot.state);
            Group {
                index: known,
                ..Group::default()
            }
        });
        state.cells.push(index);
    }

    /// Remember that somebody went from one moment to the next, for those who want to go there too.
    fn step(&mut self, from: usize, to: usize) {
        let (from, spot) = (&self.nodes[from], self.nodes[to].spot);
        let (here, there) = ((from.spot.level, from.spot.place), (spot.level, spot.place));
        let took = u32::try_from(self.nodes[to].tick - from.tick).unwrap_or(u32::MAX);
        if here == there {
            return;
        }
        let careful = self.nodes[to].careful;
        let steps = self.into.entry(there).or_default();
        // The quickest of both tempers, so that a careful player finds a way for itself.
        let same = |step: &(At, usize, u32), nodes: &[Node<H, W>]| {
            step.0 == here && nodes[step.1].careful == careful
        };
        match steps.iter_mut().find(|step| same(step, &self.nodes)) {
            Some(known) if known.2 <= took => {}
            Some(known) => *known = (here, to, took),
            None => steps.push((here, to, took)),
        }
    }

    /// Put a new cell with the others at its place of the level.
    fn put(&mut self, spot: Spot, cell: u32, stands: bool, careful: bool) {
        let key = (spot.level, spot.place);
        if let Some(&place) = self.by_place.get(&key) {
            let place = &mut self.places[place as usize];
            place.cells.push(cell);
            place.stands |= stands;
            place.careful |= careful;
            return;
        }
        let known = self
            .levels
            .iter()
            .position(|(level, _)| *level == spot.level);
        let level = known.unwrap_or_else(|| {
            self.levels.push((spot.level, Group::default()));
            self.levels.len() - 1
        });
        let index = u32::try_from(self.places.len()).expect("fewer places than an index holds");
        let mut open = 4;
        for beside in spot.beside() {
            if let Some(&near) = self.by_place.get(&(beside.level, beside.place)) {
                open -= 1;
                let near = &mut self.places[near as usize];
                near.open = near.open.saturating_sub(1);
            }
        }
        self.levels[level].1.cells.push(index);
        self.places.push(Place {
            cells: vec![cell],
            level,
            tries: 0,
            visits: 0,
            open,
            stands,
            careful,
        });
        self.by_place.insert(key, index);
    }

    /// Let go of the oldest worlds there is no room for, but never a start.
    fn forget(&mut self) {
        if self.worlds.len() > self.room {
            // Some at a time, because each time moves the rest.
            let gone = self.worlds.len() - self.room + self.room / 8;
            for node in self.worlds.drain(..gone.min(self.worlds.len())) {
                self.nodes[node].world = None;
            }
        }
    }

    /// Choose where the next attempt begins. Half the time that is a state of the game, and in it a
    /// place with sides nobody has been to. The other half it is a place of a level, whatever the
    /// game says there: a game that counts something has a new state for every step of the count,
    /// and a search that went by states alone would count and get nowhere.
    pub fn choose(&mut self, number: u64, temper: Temper, dice: &mut Dice) -> Option<Attempt> {
        let cell = if dice.chance(0.5) {
            self.of_state(temper, dice)
        } else {
            self.of_level(temper, dice)
        };
        // No careful player has been there, so a reckless one tries it.
        let Some(cell) = cell else {
            return match temper {
                Temper::Careful => self.choose(number, Temper::Reckless, dice),
                Temper::Reckless => None,
            };
        };
        Some(self.begin(number, cell, temper))
    }

    fn of_state(&self, temper: Temper, dice: &mut Dice) -> Option<usize> {
        let groups = self.order.iter().map(|state| &self.states[state]);
        let state = self.order[weigh(groups, dice)?];
        let cells = &self.states[&state].cells;
        let weights = cells.iter().map(|&cell| {
            let cell = &self.cells[cell as usize];
            if temper == Temper::Careful && cell.careful.is_none() {
                return 0.0;
            }
            worth(cell.stands, cell.open, cell.tries, cell.visits)
        });
        Some(cells[dice.weighed(weights)?] as usize)
    }

    fn of_level(&self, temper: Temper, dice: &mut Dice) -> Option<usize> {
        let level = weigh(self.levels.iter().map(|(_, level)| level), dice)?;
        let places = &self.levels[level].1.cells;
        let weights = places.iter().map(|&place| {
            let place = &self.places[place as usize];
            if temper == Temper::Careful && !place.careful {
                return 0.0;
            }
            worth(place.stands, place.open, place.tries, place.visits)
        });
        let place = &self.places[places[dice.weighed(weights)?] as usize];
        let weights = place.cells.iter().map(|&cell| {
            let cell = &self.cells[cell as usize];
            if temper == Temper::Careful && cell.careful.is_none() {
                return 0.0;
            }
            // Whatever is new there may as well be found by somebody who has got far in the game.
            let state = &self.states[&cell.spot.state];
            newest(state.index, self.order.len()) / f64::from(1 + cell.tries)
        });
        Some(place.cells[dice.weighed(weights)?] as usize)
    }

    /// An attempt that goes to a place on purpose, and the guide to it.
    ///
    /// Somebody who took one key of three has found the way to a door, and somebody else the way to
    /// another. This picks a state and a place where the game changed for somebody else and where
    /// nobody has been in that state, and begins in that state wherever the way there is known and
    /// short.
    pub fn aim(
        &mut self,
        number: u64,
        temper: Temper,
        dice: &mut Dice,
    ) -> Option<(Attempt, Guide)> {
        /// Places tried before giving up.
        const LOOKS: usize = 12;
        let groups = self.order.iter().map(|state| &self.states[state]);
        let state = self.order[weigh(groups, dice)?];
        for _ in 0..LOOKS {
            let node = *self.changes.get(dice.below(self.changes.len().max(1)))?;
            let there = Spot {
                state,
                ..self.nodes[node].spot
            };
            if self.at.contains_key(&there) {
                continue;
            }
            let guide = self.guide(there, temper);
            // Nearer is surer. A far one is right now and then, where the near one leads astray.
            let weights = self.states[&state].cells.iter().map(|&cell| {
                let cell = &self.cells[cell as usize];
                if temper == Temper::Careful && cell.careful.is_none() {
                    return 0.0;
                }
                let far = guide.next.get(&(cell.spot.level, cell.spot.place));
                far.map_or(0.0, |(ticks, _)| {
                    let near = 1.0 / (30.0 + f64::from(*ticks));
                    near * near / f64::from(1 + cell.tries).sqrt()
                })
            });
            if let Some(cell) = dice.weighed(weights) {
                let cell = self.states[&state].cells[cell] as usize;
                return Some((self.begin(number, cell, temper), guide));
            }
        }
        None
    }

    /// How to go to this place from everywhere somebody went on from, by the steps that took the
    /// fewest ticks.
    fn guide(&self, to: Spot, temper: Temper) -> Guide {
        let place = |spot: Spot| (spot.level, spot.place);
        let mut guide = Guide {
            to: place(to),
            next: HashMap::new(),
        };
        let mut open = BinaryHeap::from([Reverse((0_u32, place(to), usize::MAX))]);
        while let Some(Reverse((ticks, here, node))) = open.pop() {
            if guide.next.contains_key(&here) {
                continue;
            }
            guide.next.insert(here, (ticks, node));
            for &(from, node, took) in self.into.get(&here).into_iter().flatten() {
                let known = guide.next.contains_key(&from);
                if !known && (temper == Temper::Reckless || self.nodes[node].careful) {
                    open.push(Reverse((ticks + took, from, node)));
                }
            }
        }
        guide
    }

    /// An attempt from this place.
    pub fn begin(&mut self, number: u64, cell: usize, temper: Temper) -> Attempt {
        let cell = &mut self.cells[cell];
        cell.tries += 1;
        if let Some(state) = self.states.get_mut(&cell.spot.state) {
            state.tries += 1;
        }
        let place = self.by_place[&(cell.spot.level, cell.spot.place)] as usize;
        self.places[place].tries += 1;
        self.levels[self.places[place].level].1.tries += 1;
        let node = match temper {
            Temper::Careful => cell.careful.unwrap_or(cell.node),
            Temper::Reckless => cell.node,
        };
        Attempt {
            number,
            node,
            temper,
        }
    }

    /// The moments from a kept world to this one, the first with its world. A start's world is
    /// always kept.
    #[must_use]
    pub fn way_from_world(&self, node: usize) -> Vec<usize> {
        self.way(node, |node| self.nodes[node].world.is_some())
    }

    /// The moments from the start of the world to this one.
    #[must_use]
    pub fn way_from_start(&self, node: usize) -> Vec<usize> {
        self.way(node, |_| false)
    }

    fn way(&self, node: usize, enough: impl Fn(usize) -> bool) -> Vec<usize> {
        let mut way = vec![node];
        let mut at = node;
        while !enough(at)
            && let Some(from) = self.nodes[at].from
        {
            way.push(from);
            at = from;
        }
        way.reverse();
        way
    }

    /// Tell states apart anew, once some of the game's words turned out to say nothing of where a
    /// play stands. `state` gives the new number of an old one. Places that fall together keep the
    /// first way that was found.
    #[must_use]
    pub fn told_apart_by(mut self, state: impl Fn(u64) -> u64) -> Self {
        let mut to = Vec::with_capacity(self.cells.len());
        let cells = std::mem::take(&mut self.cells);
        self.at.clear();
        self.states.clear();
        self.order.clear();
        self.levels.clear();
        self.places.clear();
        self.by_place.clear();
        for cell in cells {
            let spot = Spot {
                state: state(cell.spot.state),
                ..cell.spot
            };
            self.place(spot, cell.at, cell.stands, cell.node, false, cell.found);
            let index = self.at[&spot];
            let kept = &mut self.cells[index as usize];
            kept.stands |= cell.stands;
            kept.tries += cell.tries;
            kept.broken += cell.broken;
            kept.visits += cell.visits;
            kept.careful = kept.careful.or(cell.careful);
            if let Some(state) = self.states.get_mut(&spot.state) {
                state.tries += cell.tries;
            }
            let place = self.by_place[&(spot.level, spot.place)] as usize;
            let known = &mut self.places[place];
            known.tries += cell.tries;
            known.visits += cell.visits;
            known.stands |= cell.stands;
            known.careful |= cell.careful.is_some();
            self.levels[known.level].1.tries += cell.tries;
            to.push(index);
        }
        self.steps = self
            .steps
            .iter()
            .map(|&(a, b)| (to[a as usize], to[b as usize]))
            .filter(|(a, b)| a != b)
            .collect();
        for ((a, b), times) in std::mem::take(&mut self.jumps) {
            let jump = (to[a as usize], to[b as usize]);
            *self.jumps.entry(jump).or_default() += times;
        }
        self
    }
}

/// Whether a way is so much shorter that it is worth another. A tick less is not.
const fn shorter(tick: u64, known: u64) -> bool {
    tick + tick / 4 + 30 < known
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A corridor of 24 cells with a key at one end and a door at the other, that walks one cell in
    /// a random direction.
    fn explore(seed: u64, room: usize) -> Archive<i32, (i32, bool)> {
        let mut archive = Archive::new(room);
        let spot = |(at, key): (i32, bool)| Spot {
            state: u64::from(key) + 2 * u64::from(key && at == 23),
            level: 0,
            place: [at, 0, 0],
        };
        let seen = |world: (i32, bool), tick, hands| Seen {
            spot: spot(world),
            at: [0.0; 3],
            stands: true,
            tick,
            jumped: false,
            kept: Some((hands, world)),
        };
        archive.root(seen((12, false), 0, Vec::new()));
        for round in 0..60 {
            let attempts: Vec<_> = (0..4)
                .filter_map(|slot| {
                    let mut dice = Dice::of(&[seed, round, slot]);
                    let temper = if slot % 2 == 0 {
                        Temper::Careful
                    } else {
                        Temper::Reckless
                    };
                    archive.choose(round * 4 + slot, temper, &mut dice)
                })
                .collect();
            for attempt in attempts {
                let way = archive.way_from_world(attempt.node);
                let mut world = archive.node(way[0]).world.expect("a kept world");
                let walk = |world: &mut (i32, bool), step: i32| {
                    world.0 = (world.0 + step).clamp(0, 23);
                    world.1 |= world.0 == 0;
                };
                for node in &way[1..] {
                    for step in &archive.node(*node).hands {
                        walk(&mut world, *step);
                    }
                }
                let mut dice = Dice::of(&[seed, attempt.number]);
                let mut tick = archive.node(attempt.node).tick;
                let mut passed = vec![Seen {
                    kept: None,
                    ..seen(world, tick, Vec::new())
                }];
                let mut since = Vec::new();
                for _ in 0..6 {
                    let step = if dice.chance(0.5) { 1 } else { -1 };
                    walk(&mut world, step);
                    since.push(step);
                    tick += 1;
                    let mut now = seen(world, tick, Vec::new());
                    now.kept = archive
                        .wants(now.spot, tick, attempt.temper == Temper::Careful)
                        .then(|| (std::mem::take(&mut since), world));
                    passed.push(now);
                }
                archive.learn(Learned {
                    attempt,
                    seen: passed,
                });
            }
        }
        archive
    }

    #[test]
    fn a_search_finds_the_key_and_then_the_door_and_repeats() {
        let archive = explore(3, 1000);
        // Both ways along the corridor, and the door with the key in hand.
        assert_eq!(archive.states().len(), 3, "{:?}", archive.states());
        let door = Spot {
            state: 3,
            level: 0,
            place: [23, 0, 0],
        };
        let door = &archive.cells()[archive.find(door).expect("the door")];
        // The way to it plays from the start to the door, through the key.
        let mut at = (12, false);
        for node in archive.way_from_start(door.node) {
            for step in &archive.node(node).hands {
                at.0 = (at.0 + step).clamp(0, 23);
                at.1 |= at.0 == 0;
            }
        }
        assert_eq!(at, (23, true));
        let spots = |archive: &Archive<i32, (i32, bool)>| {
            archive.cells().iter().map(|c| c.spot).collect::<Vec<_>>()
        };
        assert_eq!(spots(&explore(3, 1000)), spots(&archive));
        // Room for a few worlds changes how a place is returned to and nothing else.
        assert_eq!(spots(&explore(3, 4)), spots(&archive));
    }

    #[test]
    fn states_that_turn_out_to_be_one_are_joined_with_their_steps() {
        let archive = explore(3, 1000);
        let places: HashSet<_> = archive.cells().iter().map(|c| c.spot.place).collect();
        let joined = archive.told_apart_by(|_| 0);
        assert_eq!(joined.cells().len(), places.len());
        assert_eq!(joined.states(), [0]);
        let steps = joined.steps();
        assert!(steps.iter().all(|(a, b)| a != b));
        assert!(steps.len() <= 2 * (places.len() - 1));
    }
}
