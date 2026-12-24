//! What a run of the square looks like, in numbers: how near people come, who is held up and for how
//! long, and whether anybody shivers, spins or slides.

use std::collections::{BTreeMap, BTreeSet};

use thrum::prelude::*;

use crate::{rehearsal::Run, rules::SHOP_DOOR};

/// What was true of one person when he was last looked at.
#[derive(Clone, Copy)]
struct Seen {
    at: Vec3,
    velocity: Vec3,
    facing: Vec3,
    /// The place he has not come away from, and for how many ticks: those he has to answer for, and
    /// those he spent in the queue of a player who fills a door.
    anchor: Vec3,
    held: u32,
    queued: u32,
    /// How far he has turned one way without walking on, in turns.
    turned: Num,
    /// How far he has turned one way since he last turned back, in turns, and how many ticks ago each
    /// of his last four swings to and fro ended.
    swing: Num,
    swings: [u32; 4],
}

/// Turning back after less than this, in turns, shows on nobody: two degrees.
const SWING: Num = num(2.0 / 360.0);

/// The worst that a run showed.
#[derive(Clone, Copy, Debug)]
pub struct Judgement {
    /// The nearest that two middles came, in metres.
    pub nearest: Num,
    /// The longest that somebody on his way stayed within half a metre, in ticks.
    pub held: u32,
    /// The same within five metres of the shop's door while the player stands in it, and until the last
    /// of those who then waited there is away.
    pub queued: u32,
    /// The most people who waited at the door at once.
    pub queue: u32,
    /// How many ticks after he left the last of them had got away.
    pub cleared: u32,
    /// Steps taken by people walking, and those of them backward from one tick to the next.
    pub steps: u32,
    /// Steps that reversed the one before.
    pub reversed: u32,
    /// Steps more than a sixth of a turn away from where he looks.
    pub sideways: u32,
    /// The most anybody turned on one spot, in turns.
    pub spun: Num,
    /// Ticks at which somebody had turned to and fro four times in the last second, by two degrees or
    /// more each time, summed over the people.
    pub shivers: u32,
    /// People inside a wall, summed over the ticks looked at.
    pub in_walls: u32,
}

/// Judges a run tick by tick.
pub struct Judge {
    seen: BTreeMap<Entity, Seen>,
    /// Who waited at the door in the last tick the player stood in it.
    queue: BTreeSet<Entity>,
    open_since: u32,
    /// What it has seen so far.
    pub worst: Judgement,
}

impl Default for Judge {
    fn default() -> Self {
        Self {
            seen: BTreeMap::new(),
            queue: BTreeSet::new(),
            open_since: 0,
            worst: Judgement {
                nearest: num(100.0),
                held: 0,
                queued: 0,
                queue: 0,
                cleared: 0,
                steps: 0,
                reversed: 0,
                sideways: 0,
                spun: Num::ZERO,
                shivers: 0,
                in_walls: 0,
            },
        }
    }
}

impl Judge {
    /// Look at everybody after a tick.
    ///
    /// # Errors
    /// A rule that only looks was refused.
    pub fn look(&mut self, run: &mut Run) -> Result {
        let mut people = run
            .game
            .run(|people: Query<'_, (Entity, &Walker3d, &Transform3d)>| {
                people
                    .iter()
                    .map(|(who, walker, at)| (who, *walker, *at))
                    .collect::<Vec<_>>()
            })?;
        let across = |at: &Transform3d| at.position.x;
        people.sort_by(|(.., a), (.., b)| {
            let order = across(a).partial_cmp(&across(b));
            order.unwrap_or(std::cmp::Ordering::Equal)
        });
        for (index, (_, _, at)) in people.iter().enumerate() {
            for (_, _, other) in &people[index + 1..] {
                let apart = other.position - at.position;
                if apart.x > self.worst.nearest {
                    break;
                }
                if apart.y.abs() < 1 {
                    let apart = vec3(apart.x, 0, apart.z).length();
                    self.worst.nearest = self.worst.nearest.min(apart);
                }
            }
        }
        if run.ticks < 60 {
            // People put on one another's feet have come apart in a second.
            self.worst.nearest = num(100.0);
        }
        if run.door_is_shut() {
            self.open_since = run.ticks;
            self.queue.clear();
        }
        let since = run.ticks - self.open_since;
        let queues = since == 0 || !self.queue.is_empty();
        for (who, walker, at) in people {
            let near_door = at.position.distance(SHOP_DOOR) < 12;
            if since == 0 && near_door && walker.going() == Going::Waiting {
                self.queue.insert(who);
            }
            let away = at.position.distance(SHOP_DOOR) > 5 || walker.arrived();
            if away && self.queue.remove(&who) {
                self.worst.cleared = self.worst.cleared.max(since);
            }
            let queues = queues && at.position.distance(SHOP_DOOR) < 5;
            self.person(who, &walker, &at, queues);
        }
        let queue = u32::try_from(self.queue.len()).unwrap_or(u32::MAX);
        self.worst.queue = self.worst.queue.max(queue);
        if run.ticks.is_multiple_of(30) {
            self.worst.in_walls += run.in_walls()?;
        }
        Ok(())
    }

    fn person(&mut self, who: Entity, walker: &Walker3d, at: &Transform3d, queues: bool) {
        let now = Seen {
            at: at.position,
            velocity: walker.velocity(),
            facing: at.rotation.forward(),
            anchor: at.position,
            held: 0,
            queued: 0,
            turned: Num::ZERO,
            swing: Num::ZERO,
            swings: [u32::MAX; 4],
        };
        let Some(seen) = self.seen.get_mut(&who) else {
            self.seen.insert(who, now);
            return;
        };
        let was = std::mem::replace(seen, now);
        if walker.arrived() || was.anchor.distance(now.at) > 0.5 {
            seen.anchor = now.at;
        } else {
            seen.anchor = was.anchor;
            seen.held = was.held + u32::from(!queues);
            seen.queued = was.queued + u32::from(queues);
            self.worst.held = self.worst.held.max(seen.held);
            self.worst.queued = self.worst.queued.max(seen.queued);
        }
        // Small angles are their sines, and 6.283 of them make a turn.
        let turn = was.facing.x * now.facing.z - was.facing.z * now.facing.x;
        let turn = turn / num(std::f32::consts::TAU);
        seen.swings = was.swings.map(|ago| ago.saturating_add(1));
        if was.swing * turn >= 0 {
            seen.swing = was.swing + turn;
        } else {
            seen.swing = turn;
            if was.swing.abs() > SWING {
                seen.swings.rotate_right(1);
                seen.swings[0] = 0;
            }
        }
        self.worst.shivers += u32::from(seen.swings[3] < 60);
        if now.velocity.length() < 0.3 && turn != 0 {
            let same = was.turned * turn >= 0;
            seen.turned = if same { was.turned + turn } else { turn };
            self.worst.spun = self.worst.spun.max(seen.turned.abs());
        }
        let speed = now.velocity.length();
        if speed > 0.2 {
            self.worst.steps += 1;
            let back = now.velocity.dot(was.velocity) < 0;
            self.worst.reversed += u32::from(back && was.velocity.length() > 0.2);
            let ahead = now.velocity.dot(now.facing);
            self.worst.sideways += u32::from(speed > 0.6 && ahead < speed / 2);
        }
    }
}
