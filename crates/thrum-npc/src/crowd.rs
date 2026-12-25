//! People on foot among each other: each steers by the time left until it would touch somebody, and
//! what still touches is pushed apart, by half each.
//!
//! The steering law is the one people were found to follow, an energy that grows with the inverse
//! square of the time to contact (Karamouzas, Skinner and Guy, 2014), with a cutoff in place of its
//! exponential. A walker reads only what was there before the pass, so the order they are worked
//! out in shows in nothing.

use thrum_core::profile::{Number, Vector, direction_turn, normalize_turn, rotate_vector};
use thrum_sim3d::Vector3;

use crate::plane::P;

const fn lit(value: f32) -> Number {
    Number::literal(value)
}

/// How far off a walker looks at others.
const LOOKS: Number = lit(4.0);
/// Contacts further away than this are not thought of.
const FORESEES: Number = lit(3.0);
/// Seconds a walker's velocity is behind the one it wants.
pub const EASE: Number = lit(0.45);
/// How strongly it keeps from contacts.
const CARE: Number = lit(1.5);
/// The most a walker speeds up, slows down or swerves.
const EFFORT: Number = lit(6.0);
/// A foot can be put this fast beside or behind the way one faces.
const SHUFFLE: Number = lit(0.5);
/// How fast somebody who stands steps out of the way.
const ASIDE: Number = lit(0.5);
/// The most who touch are moved apart in a second.
const GIVES: Number = lit(3.0);
/// The cells of the grid that finds who is near.
const CELL: Number = lit(2.0);

/// What a walker is doing, as others see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stance {
    /// It is on its way.
    Walking,
    /// It is on its way and held up by what does not give, this many people behind it: one for
    /// whoever stands right before it.
    Waiting(u8),
    /// It stands where it wants to be, and steps aside for others.
    Standing,
}

/// One who walks, as the last tick left it.
#[derive(Clone, Copy, Debug)]
pub struct Walker {
    /// Where its feet are.
    pub at: Vector3,
    /// How it moves across the ground.
    pub velocity: Vector3,
    /// The way it faces, one long and across the ground.
    pub facing: Vector3,
    /// How much it turned in the tick it last steered, in turns.
    pub turns: Number,
    /// The velocity it would have if it were alone.
    pub wants: Vector3,
    /// The way it looks whatever it does, or zero to look where it goes.
    pub looks: Vector3,
    /// Where it is going, or stands.
    pub goal: Vector3,
    /// Half the width of the body that touches others.
    pub radius: Number,
    /// How near its middle comes to what does not give.
    pub girth: Number,
    /// The room it likes round that body.
    pub room: Number,
    /// From its feet to the top of its head.
    pub height: Number,
    /// What it is doing.
    pub stance: Stance,
    /// From zero up to one: how long it has got nowhere. The nearer one, the less it minds touching
    /// others, so that whoever is hemmed in gets out.
    pub haste: Number,
    /// The way it goes on through a place a little ahead of it that is too narrow for two to pass, one
    /// long, or zero. Those who meet there take turns.
    pub through: Vector3,
}

/// Something walkers go round and never move: a player, a crate that slides, a cart.
#[derive(Clone, Copy, Debug)]
pub struct Obstacle {
    /// The middle of its underside.
    pub at: Vector3,
    /// How it moves across the ground.
    pub velocity: Vector3,
    /// The way its length lies, one long and across the ground.
    pub along: Vector3,
    /// Half its length and width before it is rounded by `radius`. Both are zero for something round.
    pub half: [Number; 2],
    /// How far it reaches beyond that.
    pub radius: Number,
    /// From its underside to its top.
    pub height: Number,
}

/// How much of a tick's work a walker gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Share {
    /// It steers, for the first time in this many ticks.
    Steers(u32),
    /// It goes on as it did when it last steered.
    Glides,
    /// It is there for others to see, and not moved.
    Rests,
}

/// What a walker does in a tick.
#[derive(Clone, Copy, Debug, Default)]
pub struct Moved {
    /// Its new velocity across the ground.
    pub velocity: Vector3,
    /// The way it faces now.
    pub facing: Vector3,
    /// How much it turned, in turns.
    pub turns: Number,
    /// Where it would stand, unless the ground ends before.
    pub to: Vector3,
    /// Who holds it up, if anything does.
    pub held: Held,
}

/// What stands in a walker's way, close enough to touch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Held {
    /// Nothing.
    #[default]
    Free,
    /// Somebody on his way to the same place, who is as much in his own way.
    Rival,
    /// Somebody who stands at the place it is going to.
    Arrived,
    /// Something that does not give, or somebody who waits for it, this many people away.
    Shut(u8),
}

/// The longest queue. People who hold up only each other count each other up to this, and go on.
const QUEUE: u8 = 60;

impl Held {
    /// The greater hindrance of two, and of two queues the shorter.
    fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::Shut(one), Self::Shut(two)) => Self::Shut(one.min(two)),
            _ => self.max(other),
        }
    }
}

/// Somebody or something near a walker, in the plane, from the walker.
#[derive(Clone, Copy)]
struct Near {
    /// From the walker to it, or to the nearest point of its side.
    away: P,
    velocity: P,
    /// How near the two middles come when they touch.
    touch: Number,
    who: Who,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Who {
    Walker(u32),
    Obstacle,
}

fn flat(point: Vector3) -> P {
    P::new(point.x, point.z)
}

fn upright(point: P, y: Number) -> Vector3 {
    Vector3::new(point.x, y, point.y)
}

/// The pass and its working memory, which carries nothing from one tick to the next.
#[derive(Default)]
pub struct Crowd {
    /// Walkers in the order of their cells, with the cell of each.
    order: Vec<([i32; 2], u32)>,
    /// Where each bucket of the grid begins in `order`.
    begins: Vec<u32>,
    /// Obstacles near walkers, in the order of the walkers.
    beside: Vec<(u32, u32)>,
    /// Who may touch, with where each walker's run ends.
    touching: Vec<Near>,
    ends: Vec<u32>,
    near: Vec<Near>,
    shifts: Vec<P>,
}

impl Crowd {
    /// Find out who is where, and which obstacles are near which walker, as pairs of their indices in
    /// the order of the walkers.
    pub fn look(
        &mut self,
        walkers: &[Walker],
        obstacles: &[Obstacle],
        dt: Number,
    ) -> &[(u32, u32)] {
        self.sort(walkers);
        self.find_obstacles(walkers, obstacles, dt);
        &self.beside
    }

    /// Work out one tick after a [`look`](Self::look) at the same walkers and obstacles, which may since
    /// want something else. Each walker gets as much work as `pace` says. `first` is the way those go first,
    /// from zero up to one turn, who meet others in a narrow place.
    pub fn step(
        &mut self,
        walkers: &[Walker],
        obstacles: &[Obstacle],
        [dt, first]: [Number; 2],
        pace: impl Fn(usize) -> Share,
        out: &mut Vec<Moved>,
    ) {
        let first = P::from(rotate_vector(
            first,
            Vector::from(P::new(Number::ONE, Number::ZERO)),
        ));
        out.clear();
        self.touching.clear();
        self.ends.clear();
        let mut beside = 0;
        for (index, walker) in walkers.iter().enumerate() {
            while self
                .beside
                .get(beside)
                .is_some_and(|&(who, _)| (who as usize) < index)
            {
                beside += 1;
            }
            let pace = pace(index);
            if let Share::Steers(ticks) = pace {
                self.gather(walkers, index);
                while let Some(&(who, what)) = self.beside.get(beside)
                    && who as usize == index
                {
                    beside += 1;
                    self.near.extend(meet(walker, &obstacles[what as usize]));
                }
                let ticks = Number::from_i32(i32::try_from(ticks).unwrap_or(1));
                out.push(self.steer(walkers, index, [dt, ticks], first));
                let reach = lit(0.25);
                let close = |near: &&Near| {
                    let limit = near.touch + reach;
                    near.away.abs_sq() < limit * limit
                };
                self.touching.extend(self.near.iter().filter(close));
            } else {
                let (velocity, turns) = match pace {
                    Share::Rests => (P::ZERO, Number::ZERO),
                    _ => (flat(walker.velocity), walker.turns),
                };
                let facing = turned(flat(walker.facing), turns);
                out.push(Moved {
                    velocity: upright(velocity, Number::ZERO),
                    facing: upright(facing, Number::ZERO),
                    turns,
                    to: walker.at + upright(velocity * dt, Number::ZERO),
                    held: match walker.stance {
                        Stance::Waiting(queue) => Held::Shut(queue),
                        _ => Held::Free,
                    },
                });
            }
            self.ends
                .push(u32::try_from(self.touching.len()).unwrap_or(u32::MAX));
        }
        self.part(walkers, dt, out);
    }

    /// The walkers whom one that steered in the last step could touch, and how near their middles come
    /// when they do.
    pub fn touching(&self, walker: usize) -> impl Iterator<Item = (usize, Number)> {
        let first = walker.checked_sub(1).map_or(0, |before| self.ends[before]);
        let near = &self.touching[first as usize..self.ends[walker] as usize];
        near.iter().filter_map(|near| match near.who {
            Who::Walker(who) => Some((who as usize, near.touch)),
            Who::Obstacle => None,
        })
    }

    fn sort(&mut self, walkers: &[Walker]) {
        let room = walkers.len().next_power_of_two().max(16);
        self.begins.clear();
        self.begins.resize(room + 1, 0);
        for walker in walkers {
            self.begins[bucket(cell(walker.at), room) + 1] += 1;
        }
        for index in 0..room {
            self.begins[index + 1] += self.begins[index];
        }
        let mut next: Vec<u32> = self.begins[..room].to_vec();
        self.order.clear();
        self.order.resize(walkers.len(), ([0; 2], 0));
        for (index, walker) in walkers.iter().enumerate() {
            let cell = cell(walker.at);
            let slot = &mut next[bucket(cell, room)];
            self.order[*slot as usize] = (cell, u32::try_from(index).unwrap_or(u32::MAX));
            *slot += 1;
        }
    }

    /// Visit every walker within a square of cells, in an order that depends only on where they are
    /// and how they are numbered.
    fn each_in(&self, low: [i32; 2], high: [i32; 2], mut visit: impl FnMut(u32)) {
        let room = self.begins.len() - 1;
        for x in low[0]..=high[0] {
            for z in low[1]..=high[1] {
                let bucket = bucket([x, z], room);
                let run = self.begins[bucket] as usize..self.begins[bucket + 1] as usize;
                for &(cell, who) in &self.order[run] {
                    if cell == [x, z] {
                        visit(who);
                    }
                }
            }
        }
    }

    fn find_obstacles(&mut self, walkers: &[Walker], obstacles: &[Obstacle], dt: Number) {
        let mut beside = std::mem::take(&mut self.beside);
        beside.clear();
        for (what, obstacle) in obstacles.iter().enumerate() {
            let reach = LOOKS
                + obstacle.radius
                + obstacle.half[0]
                + obstacle.half[1]
                + flat(obstacle.velocity).length() * dt;
            let corner = Vector3::new(reach, Number::ZERO, reach);
            let [low, high] = [cell(obstacle.at - corner), cell(obstacle.at + corner)];
            let what = u32::try_from(what).unwrap_or(u32::MAX);
            let cells = i64::from(high[0] - low[0] + 1) * i64::from(high[1] - low[1] + 1);
            // What hangs over somebody, or lies under his floor, is in nobody's way.
            let mut near = |who: u32| {
                let walker = &walkers[who as usize];
                if level(walker.at.y, walker.height, obstacle.at.y, obstacle.height) {
                    beside.push((who, what));
                }
            };
            if cells > i64::try_from(walkers.len()).unwrap_or(i64::MAX) {
                (0..u32::try_from(walkers.len()).unwrap_or(0)).for_each(near);
            } else {
                self.each_in(low, high, &mut near);
            }
        }
        beside.sort_unstable();
        self.beside = beside;
    }

    fn gather(&mut self, walkers: &[Walker], index: usize) {
        let walker = &walkers[index];
        let mut near = std::mem::take(&mut self.near);
        near.clear();
        let corner = Vector3::new(LOOKS, Number::ZERO, LOOKS);
        self.each_in(cell(walker.at - corner), cell(walker.at + corner), |who| {
            let other = &walkers[who as usize];
            let away = flat(other.at - walker.at);
            if who as usize == index
                || away.abs_sq() > LOOKS * LOOKS
                || !level(walker.at.y, walker.height, other.at.y, other.height)
            {
                return;
            }
            near.push(Near {
                away,
                velocity: flat(other.velocity),
                touch: walker.radius + other.radius,
                who: Who::Walker(who),
            });
        });
        self.near = near;
    }

    fn steer(&self, walkers: &[Walker], index: usize, [dt, ticks]: [Number; 2], first: P) -> Moved {
        let walker = &walkers[index];
        let velocity = flat(walker.velocity);
        let wants = flat(walker.wants);
        let facing = flat(walker.facing);
        let mut force = P::ZERO;
        let mut held = Held::Free;
        let ahead = wants.unit();
        let calm = Number::ONE - walker.haste;
        let mut aside = P::ZERO;
        let mut opposed = None;
        // Two streams that meet in a narrow place take turns by the way they go through it.
        let through = flat(walker.through);
        let jams = through.dot(first) < Number::ZERO;
        for near in &self.near {
            let room = near.touch + walker.room * calm;
            let mut met = *near;
            if near.velocity.dot(velocity) < Number::ZERO {
                // Two who come face to face both keep to the right.
                met.away = met.away - facing.left() * lit(0.1);
            }
            force = force + avoid(velocity, &met, room, dt * ticks) * calm.max(lit(0.1));
            if let Some(ahead) = ahead {
                held = held.or(hold(walker, ahead, near, walkers));
            }
            if let Who::Walker(who) = near.who
                && walkers[who as usize].stance == Stance::Walking
            {
                let theirs = flat(walkers[who as usize].wants);
                if let Some(ahead) = ahead {
                    if theirs.dot(ahead) < Number::ZERO && near.away.dot(ahead) > Number::ZERO {
                        if faces(near, ahead) {
                            aside = aside + ahead.left();
                        }
                        if jams && near.away.abs_sq() < lit(9.0) {
                            let give = yields(near, theirs, lit(2.0));
                            opposed = Some(opposed.unwrap_or(P::ZERO) + give);
                        }
                    }
                } else {
                    aside = aside + yields(near, theirs, near.touch + lit(0.4));
                }
            }
        }
        let stopped = matches!(held, Held::Arrived | Held::Shut(_));
        let wanted = if stopped {
            P::ZERO
        } else if let Some(give) = opposed {
            give.clamp_length(ASIDE)
        } else {
            wants + aside.clamp_length(ASIDE)
        };
        let pull = (wanted - velocity) * (Number::ONE / EASE);
        let effort = (pull + force).clamp_length(EFFORT);
        let mut next = velocity + effort * (dt * ticks);
        let standing = walker.stance == Stance::Standing || stopped;
        // Nobody who stands shuffles for a touch he hardly feels.
        if standing && next.abs_sq() < lit(0.01) {
            next = P::ZERO;
        }
        let looks = flat(walker.looks).unit();
        let turns = if let Some(looks) = looks {
            turn(facing, looks, Number::ONE, dt)
        } else if standing {
            Number::ZERO
        } else {
            // He faces between the way he moves and the way he wants to go, nearer that the slower he is
            // held to. Where one takes the other back he has hardly a reason to turn, and hardly does.
            let short = (wants.length() - next.length()).max(Number::ZERO);
            let both = next + ahead.unwrap_or(P::ZERO) * short;
            let sure = both.length() / (both.length() + Number::ONE);
            turn(facing, both, sure, dt)
        };
        let facing = turned(facing, turns);
        // One who keeps his eyes on something steps sideways and back as fast as he likes.
        let shuffle = if looks.is_some() { EFFORT } else { SHUFFLE };
        let along = next.dot(facing).max(-shuffle);
        let side = facing.left();
        let across = next.dot(side).clamp(-shuffle, shuffle);
        let next = facing * along + side * across;
        Moved {
            velocity: upright(next, Number::ZERO),
            facing: upright(facing, Number::ZERO),
            turns,
            to: walker.at + upright(next * dt, Number::ZERO),
            held,
        }
    }

    /// Push apart whoever would touch, by half each, a few times over. What does not give comes first,
    /// so that whoever a player shoves through a door does not end up inside the one before him.
    fn part(&mut self, walkers: &[Walker], dt: Number, out: &mut [Moved]) {
        self.shifts.clear();
        self.shifts.resize(walkers.len(), P::ZERO);
        let most = GIVES * dt;
        for round in 0..8 {
            let shifted =
                |index: usize| flat(out[index].to) - flat(walkers[index].at) + self.shifts[index];
            let mut next = self.shifts.clone();
            let mut first = 0;
            for index in 0..walkers.len() {
                let last = self.ends[index] as usize;
                let mut sum = P::ZERO;
                for near in &self.touching[first..last] {
                    let (gone, share) = match near.who {
                        Who::Walker(who) => (shifted(who as usize), lit(0.5)),
                        Who::Obstacle if round < 6 => (near.velocity * dt, Number::ONE),
                        Who::Obstacle => continue,
                    };
                    let away = near.away + gone - shifted(index);
                    let distance = away.length();
                    let over = near.touch - distance;
                    if over > Number::ZERO {
                        let way = away.unit().unwrap_or(P::new(Number::ONE, Number::ZERO));
                        sum = sum - way * (over * share);
                    }
                }
                next[index] = (next[index] + sum * lit(0.8)).clamp_length(most);
                first = last;
            }
            self.shifts = next;
        }
        for (moved, shift) in out.iter_mut().zip(&self.shifts) {
            moved.to = moved.to + upright(*shift, Number::ZERO);
        }
    }
}

fn cell(at: Vector3) -> [i32; 2] {
    [at.x, at.z].map(|axis| (axis / CELL).floor().to_i32())
}

fn bucket([x, z]: [i32; 2], room: usize) -> usize {
    let mixed = x
        .cast_unsigned()
        .wrapping_mul(0x9e37_79b1)
        .wrapping_add(z.cast_unsigned().wrapping_mul(0x85eb_ca77));
    (mixed ^ (mixed >> 15)) as usize & (room - 1)
}

/// Whether two of these heights stand beside each other and not one above the other.
fn level(low: Number, height: Number, other: Number, tall: Number) -> bool {
    low < other + tall && other < low + height
}

/// The nearest point of an obstacle's side to a walker, unless it is out of reach.
fn meet(walker: &Walker, obstacle: &Obstacle) -> Option<Near> {
    let to = flat(walker.at - obstacle.at);
    let along = flat(obstacle.along);
    let side = along.left();
    let on = |axis: P, half: Number| axis * to.dot(axis).clamp(-half, half);
    let away = on(along, obstacle.half[0]) + on(side, obstacle.half[1]) - to;
    (away.abs_sq() <= LOOKS * LOOKS).then_some(Near {
        away,
        velocity: flat(obstacle.velocity),
        touch: walker.girth + obstacle.radius,
        who: Who::Obstacle,
    })
}

/// How a walker speeds up to keep clear of somebody it would touch, were both to go on as they do. It
/// steers again after a span of time.
fn avoid(velocity: P, near: &Near, room: Number, span: Number) -> P {
    let closing = velocity - near.velocity;
    let speed = closing.abs_sq();
    let toward = near.away.dot(closing);
    if toward <= Number::ZERO || speed < lit(0.0001) {
        return P::ZERO;
    }
    // Somebody already in the room it likes is kept from only where he is.
    let distance = near.away.abs_sq();
    let room = (room * room).min(distance * lit(0.98));
    let under = toward * toward - speed * (distance - room);
    if under <= Number::ZERO {
        return P::ZERO;
    }
    let root = under.sqrt();
    let time = ((toward - root) / speed).max(lit(0.05));
    if time >= FORESEES {
        return P::ZERO;
    }
    let fade = Number::ONE - time / FORESEES;
    let strength = CARE * fade * fade * (lit(2.0) / time + lit(2.0) / (FORESEES * fade))
        / (speed * time * time);
    let away = (closing * toward - near.away * speed) * (Number::ONE / root) - closing;
    // Nor does he give way so hard that by the time he next steers he goes back, or he shakes.
    let most = toward / distance.sqrt() * lit(0.35) / span;
    (away * strength).clamp_length(most.min(lit(12.0)))
}

/// Whether somebody near stands right in the way.
fn faces(near: &Near, ahead: P) -> bool {
    let reach = near.touch + lit(0.3);
    near.away.dot(ahead) > Number::ZERO
        && near.away.abs_sq() < reach * reach
        && near.away.det(ahead).abs() < near.touch
}

/// How somebody who stands steps aside for one who wants to come past.
fn yields(near: &Near, wants: P, reach: Number) -> P {
    let Some(way) = wants.unit() else {
        return P::ZERO;
    };
    let ahead = -near.away.dot(way);
    let off = -near.away.dot(way.left());
    let clear = near.touch + lit(0.1);
    if ahead <= Number::ZERO || near.away.abs_sq() > reach * reach || off.abs() >= clear {
        return P::ZERO;
    }
    let side = if off < Number::ZERO {
        -way.left()
    } else {
        way.left()
    };
    side * ASIDE
}

/// Whether somebody near stands in the way so close that a step ahead would touch him, and will not
/// give.
fn hold(walker: &Walker, ahead: P, near: &Near, walkers: &[Walker]) -> Held {
    let forward = near.away.dot(ahead);
    let aside = near.away.det(ahead).abs();
    let reach = near.touch + walker.room + lit(0.1);
    if forward <= Number::ZERO
        || near.away.abs_sq() > reach * reach
        || aside > near.touch * lit(0.8)
    {
        return Held::Free;
    }
    match near.who {
        Who::Obstacle if near.velocity.abs_sq() < lit(0.1) => Held::Shut(1),
        Who::Obstacle => Held::Free,
        Who::Walker(who) => {
            let other = &walkers[who as usize];
            let apart = flat(other.goal - walker.goal);
            match (other.stance, apart.abs_sq() < Number::ONE) {
                (Stance::Waiting(queue), _)
                    if queue < QUEUE && flat(other.wants).dot(ahead) > Number::ZERO =>
                {
                    Held::Shut(queue + 1)
                }
                (Stance::Standing, true) => Held::Arrived,
                (_, true) => Held::Rival,
                _ => Held::Free,
            }
        }
    }
}

/// How much to turn one direction toward another, in turns: gently at the end and never faster than once
/// round in a second. One who is less than sure turns the more slowly.
fn turn(from: P, to: P, sure: Number, dt: Number) -> Number {
    let half = lit(0.5);
    let apart = direction_turn(Vector {
        x: from.dot(to),
        y: from.det(to),
    });
    let apart = if apart > half {
        apart - Number::ONE
    } else {
        apart
    };
    (apart * (lit(5.0) * sure * dt)).clamp(-dt, dt)
}

/// A direction turned by so many turns.
fn turned(from: P, turns: Number) -> P {
    if turns == Number::ZERO {
        return from;
    }
    rotate_vector(normalize_turn(turns), Vector::from(from)).into()
}
