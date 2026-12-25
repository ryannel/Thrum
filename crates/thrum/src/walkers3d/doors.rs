//! What a walker does at a door: he sees on his way which one he comes to, stops before it, opens it, goes
//! through and shuts it, or finds it locked and remembers that.

use thrum_core::profile::Number;
use thrum_npc::Obstacle;
use thrum_sim3d::Vector3;

use crate::{
    Door3d, DoorUse, DoorUsed3d, Emit, Entity, Num, Query, Seconds, Tick, Vec3,
    doors3d::Doorway,
    num,
    space3d::{from_point, point},
    vec3,
};

use super::{
    Walker3d,
    ground::{Barred, WalkersGround3d},
};

/// How far ahead on his way somebody looks for doors, in metres.
const AHEAD: Num = num(4.0);
/// How far before a leaf he stops, beyond his own half width.
const ARM: Num = num(0.25);
/// How near the place where he stops is there.
const THERE: Num = num(0.08);
/// He holds a door for himself from this far off.
const HOLDS: Num = num(1.6);
/// How far from a door he is through it, and shuts it.
const THROUGH: Num = num(0.8);
/// How long he goes by what he found out about a door before he tries it again.
const TRIED: Seconds = Seconds::lit(12.0);
/// How many of those he goes by at once.
const TRIES: usize = 8;
/// How often somebody beats on a door that he forces.
const BEATS: Num = num(0.5);
/// Half the depth of a doorway's own ground.
const GROUND: Num = num(0.1);
/// How near a shut leaf somebody's middle comes, beyond his half width.
const CLEAR: Num = num(0.03);

/// What somebody does with a shut door.
#[derive(crate::Data, Copy, Eq)]
pub(super) enum Does {
    Opens,
    Forces,
    /// He goes through as if none were there.
    Passes,
    /// It is a wall to him.
    Leaves,
}

/// How a walker is with doors, and the one he has to do with.
#[derive(crate::Data, Copy)]
pub(super) struct Hand {
    does: Does,
    /// How long he stands at a door before it opens.
    pause: Seconds,
    unlocks: bool,
    shuts: bool,
    /// The door he stands at, and for how long he has.
    at: Option<Entity>,
    stood: Seconds,
    /// The one he goes through and shuts after him.
    behind: Option<Entity>,
    /// Those he found shut for good, and until when he goes by that.
    tried: [Option<(Entity, u64)>; TRIES],
}

impl Hand {
    pub(super) const NEW: Self = Self {
        does: Does::Opens,
        pause: Seconds::lit(0.4),
        unlocks: false,
        shuts: false,
        at: None,
        stood: Seconds::ZERO,
        behind: None,
        tried: [None; TRIES],
    };

    pub(super) fn passes(&self) -> bool {
        self.does == Does::Passes
    }

    /// The door he stands at, and for how long he has.
    #[cfg(feature = "dev")]
    pub(super) const fn at(&self) -> Option<(Entity, Seconds)> {
        match self.at {
            Some(door) => Some((door, self.stood)),
            None => None,
        }
    }

    /// The doors he found shut and goes round.
    #[cfg(feature = "dev")]
    pub(super) fn tried(&self) -> impl Iterator<Item = Entity> {
        self.tried.iter().flatten().map(|(door, _)| *door)
    }

    /// Whether a door is of no use to him, however long he stands at it.
    fn gives_up(&self, door: &Door3d) -> bool {
        match self.does {
            Does::Passes => false,
            Does::Leaves => !door.is_open(),
            Does::Opens => {
                !door.is_open() && (door.is_locked() && !self.unlocks || door.is_jammed())
            }
            Does::Forces => !door.is_open() && door.is_jammed(),
        }
    }

    fn remember(&mut self, door: Entity, until: u64) {
        // While he goes from one shut door to the next he goes by them all, or he would never find that
        // none is left.
        for (_, held) in self.tried.iter_mut().flatten() {
            *held = until;
        }
        let free = self.tried.iter().position(Option::is_none);
        let index = free.unwrap_or_else(|| {
            // The one he found first gives way.
            self.tried.rotate_left(1);
            TRIES - 1
        });
        self.tried[index] = Some((door, until));
        self.at = None;
    }
}

impl Walker3d {
    /// Set how long it stands at a shut door before it opens it, which is 0.4 seconds without this. A
    /// locked one it tries, and then it looks for another way.
    /// ```
    /// use thrum::prelude::*;
    /// let _careful = Walker3d::new().opens_doors(seconds(1.5));
    /// ```
    #[must_use]
    pub const fn opens_doors(mut self, pause: Seconds) -> Self {
        self.doors.does = Does::Opens;
        self.doors.pause = pause;
        self
    }

    /// Have it force its way: it beats on a shut door for so long, and then the door flies open, locked or
    /// not. A rule changes this as the mood does, as in `*walker = walker.forces_doors(seconds(1.5))`.
    /// ```
    /// use thrum::prelude::*;
    /// let _brute = Walker3d::new().runs(5).forces_doors(seconds(1.5));
    /// ```
    #[must_use]
    pub const fn forces_doors(mut self, beats_for: Seconds) -> Self {
        self.doors.does = Does::Forces;
        self.doors.pause = beats_for;
        self
    }

    /// Have it go through shut doors as if they were not there.
    /// ```
    /// use thrum::prelude::*;
    /// let _ghost = Walker3d::new().passes_doors();
    /// ```
    #[must_use]
    pub const fn passes_doors(mut self) -> Self {
        self.doors.does = Does::Passes;
        self
    }

    /// Have it open no door, as an animal does. A shut one is a wall to it.
    /// ```
    /// use thrum::prelude::*;
    /// let _dog = Walker3d::new().leaves_doors();
    /// ```
    #[must_use]
    pub const fn leaves_doors(mut self) -> Self {
        self.doors.does = Does::Leaves;
        self
    }

    /// Give it the key to every lock. It unlocks a door as it opens it.
    /// ```
    /// use thrum::prelude::*;
    /// let _warden = Walker3d::new().unlocks_doors();
    /// ```
    #[must_use]
    pub const fn unlocks_doors(mut self) -> Self {
        self.doors.unlocks = true;
        self
    }

    /// Have it shut doors behind it, unless somebody comes after it.
    /// ```
    /// use thrum::prelude::*;
    /// let _butler = Walker3d::new().shuts_doors();
    /// ```
    #[must_use]
    pub const fn shuts_doors(mut self) -> Self {
        self.doors.shuts = true;
        self
    }
}

/// One door of the tick, as walkers have to do with it.
pub(super) struct Gate {
    pub(super) entity: Entity,
    pub(super) door: Door3d,
    way: Doorway,
    /// The number its ground has.
    number: u16,
}

/// The doors of the tick, by entity.
#[derive(Default)]
pub(super) struct Gates(Vec<Gate>);

/// The scene's doors as the step has them.
pub(super) type Doors<'t> = Query<'t, (Entity, &'t mut Door3d)>;

impl Gates {
    /// Take in the doors, and see to the ground in their doorways.
    pub(super) fn gather(
        doors: &Doors<'_>,
        ground: &mut WalkersGround3d,
        level: &crate::Level3d<'_>,
    ) -> Self {
        let mut gates: Vec<Gate> = doors
            .iter()
            .filter_map(|(entity, door)| {
                Some(Gate {
                    entity,
                    door: *door,
                    way: *door.doorway()?,
                    number: 0,
                })
            })
            .collect();
        gates.sort_by_key(|gate| gate.entity);
        let boxes: Vec<(Entity, [Vec3; 2])> = gates
            .iter()
            .map(|gate| (gate.entity, gate.corners()))
            .collect();
        ground.settle_doors(level, &boxes);
        for gate in &mut gates {
            gate.number = ground.door(gate.entity).unwrap_or(0);
        }
        Self(gates)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn has(&self, entity: Entity) -> bool {
        self.get(entity).is_some()
    }

    fn get(&self, entity: Entity) -> Option<&Gate> {
        let index = self.0.binary_search_by_key(&entity, |gate| gate.entity);
        index.ok().map(|index| &self.0[index])
    }

    /// The doors that are walls to somebody, forgetting what he found out about the others.
    pub(super) fn barred(&self, hand: &mut Hand, now: u64) -> Barred {
        if hand.does == Does::Leaves {
            let shut = self.0.iter().filter(|gate| !gate.door.is_open());
            return sorted(shut.map(|gate| gate.number));
        }
        let mut barred = Vec::new();
        for index in 0..hand.tried.len() {
            let Some((door, until)) = hand.tried[index] else {
                continue;
            };
            let gate = self.get(door).filter(|gate| hand.gives_up(&gate.door));
            // A tick that is long past or far ahead is from before a save was loaded.
            let holds = now < until && until - now <= 10_000;
            if let Some(gate) = gate.filter(|_| holds) {
                barred.push(gate.number);
            } else {
                hand.tried[index] = None;
            }
        }
        sorted(barred.into_iter())
    }

    /// The numbers of all the doors that are shut.
    pub(super) fn shut(&self) -> Barred {
        let shut = self.0.iter().filter(|gate| gate.door.is_shut());
        sorted(shut.map(|gate| gate.number))
    }

    /// Whether a door stands near enough to matter to somebody on his way.
    pub(super) fn near(&self, at: Vector3) -> bool {
        let at = from_point(at);
        self.0
            .iter()
            .any(|gate| gate.way.sill.distance(at) < AHEAD + gate.way.half + 1)
    }

    /// The first door on a way that is given by its corners, and how far off along it that is.
    pub(super) fn first(&self, corners: &[Vector3]) -> Option<Crossed> {
        let mut gone = Num::ZERO;
        for pair in corners.windows(2) {
            let [from, to] = [from_point(pair[0]), from_point(pair[1])];
            let long = level(to - from).length();
            let crossed = self.0.iter().filter_map(|gate| {
                let part = gate.crosses(from, to)?;
                Some((part, gate.entity))
            });
            if let Some((part, entity)) =
                crossed.reduce(|best, next| if next.0 < best.0 { next } else { best })
            {
                let far = gone + long * part;
                return (far < AHEAD).then_some(Crossed { entity, far });
            }
            gone += long;
            if gone > AHEAD {
                break;
            }
        }
        None
    }

    /// The first door on a way of those that are walls to somebody.
    pub(super) fn first_barred(&self, corners: &[Vector3], barred: &Barred) -> Option<Entity> {
        let shut = || self.0.iter().filter(|gate| barred.contains(&gate.number));
        corners.windows(2).find_map(|pair| {
            let [from, to] = [from_point(pair[0]), from_point(pair[1])];
            let crossed = shut().filter_map(|gate| Some((gate.crosses(from, to)?, gate.entity)));
            let first = crossed.reduce(|best, next| if next.0 < best.0 { next } else { best });
            first.map(|(_, door)| door)
        })
    }

    /// Whether a leaf that is not open lies between two places.
    pub(super) fn part(&self, from: Vec3, to: Vec3) -> bool {
        let mut shut = self.0.iter().filter(|gate| !gate.door.is_open());
        shut.any(|gate| gate.crosses(from, to).is_some())
    }

    /// Where somebody comes to who would go from one place to another, as he goes through no leaf that is
    /// not open. Nothing where none is in his way.
    pub(super) fn stops(&self, girth: Num, from: Vector3, to: Vector3) -> Option<Vector3> {
        let mut at = from_point(to);
        let mut stopped = false;
        for gate in self.0.iter().filter(|gate| !gate.door.is_open()) {
            let faces = gate.way.faces();
            let before = level(from_point(from) - gate.way.sill);
            let now = level(at - gate.way.sill);
            let up = from_point(to).y - gate.way.sill.y;
            let aside = now.dot(gate.way.along).abs();
            if aside > gate.way.half + girth || up.abs() > gate.way.height.min(num(1.5)) {
                continue;
            }
            // Whoever is nearer already comes no nearer.
            let was = before.dot(faces);
            let keeps = (girth + CLEAR).min(was.abs());
            let side = if was < 0 { -Num::ONE } else { Num::ONE };
            let is = now.dot(faces) * side;
            if is < keeps {
                at += faces * (side * (keeps - is));
                stopped = true;
            }
        }
        stopped.then(|| point(at))
    }

    /// The leaves that stand open, as somebody goes round them where he has room.
    pub(super) fn leaves(&self) -> impl Iterator<Item = (Entity, Obstacle)> {
        let open = self.0.iter().filter(|gate| gate.door.is_open());
        open.filter_map(|gate| {
            let hinge = gate.door.hinge()?;
            let leaf = gate.way.leaf;
            let along = level(leaf - hinge).normalized_or_zero();
            let at = leaf - Vec3::UP * (gate.way.height / 2);
            Some((
                gate.entity,
                Obstacle {
                    at: point(at),
                    velocity: Vector3::ZERO,
                    along: point(along),
                    half: [gate.way.half.0, Number::literal(0.03)],
                    radius: Number::literal(0.02),
                    height: gate.way.height.0,
                },
            ))
        })
    }
}

/// A door on somebody's way.
#[derive(Clone, Copy)]
pub(super) struct Crossed {
    pub(super) entity: Entity,
    pub(super) far: Num,
}

/// Where somebody is held who has a door to open first.
#[derive(Clone, Copy)]
pub(super) struct Halt {
    pub(super) door: Entity,
    /// Where he goes to, until it is open.
    pub(super) to: Vector3,
    /// The middle of its doorway, which he looks at when he stands there.
    pub(super) faces: Vec3,
    /// Whether he stands at it.
    pub(super) there: bool,
}

/// Somebody on his way to a door.
pub(super) struct Comer<'a> {
    pub(super) who: Entity,
    pub(super) at: Vec3,
    pub(super) girth: Num,
    pub(super) corners: &'a [Vector3],
    pub(super) crossed: Option<Crossed>,
    /// How long it is since he last had a turn.
    pub(super) passed: Seconds,
}

impl Gates {
    /// Have somebody do what he does at the door on his way, and shut the one behind him. `wanted` are
    /// the doors that anybody goes to. Says where he is held, if he is.
    pub(super) fn meet(
        &self,
        hand: &mut Hand,
        comer: &Comer<'_>,
        wanted: &[Entity],
        doors: &mut Doors<'_>,
        used: &mut Emit<'_, DoorUsed3d>,
        tick: Tick,
    ) -> Option<Halt> {
        if hand.does == Does::Passes {
            return None;
        }
        self.leave(hand, comer, wanted, doors);
        let Some((crossed, gate)) = comer
            .crossed
            .and_then(|crossed| Some((crossed, self.get(crossed.entity)?)))
        else {
            hand.at = None;
            return None;
        };
        let (_, door) = doors.get_mut(gate.entity)?;
        let mut say = |how| {
            used.send(DoorUsed3d {
                door: gate.entity,
                by: Some(comer.who),
                place: gate.door.place(),
                how,
            });
        };
        if gate.door.is_open() {
            hand.at = None;
            if crossed.far < HOLDS {
                if door.opens() {
                    door.hold();
                } else {
                    door.opened_by(comer.who, comer.at, false);
                }
                if hand.shuts {
                    hand.behind = Some(gate.entity);
                }
            }
            return None;
        }
        let stop = gate.stop(comer.at, comer.girth);
        let left = crossed.far - stop;
        if left > THERE {
            if left > THERE * 4 {
                hand.at = None;
            }
            return Some(Halt {
                door: gate.entity,
                to: along(comer.corners, left),
                faces: gate.way.sill,
                there: false,
            });
        }
        let halt = Halt {
            door: gate.entity,
            // Whoever stands where the leaf will come steps back from it.
            to: if left < -THERE {
                let away = level(comer.at - gate.way.sill);
                let faces = gate.way.faces();
                let away = if away.dot(faces) < 0 { -faces } else { faces };
                point(comer.at - away * left)
            } else {
                point(comer.at)
            },
            faces: gate.way.sill,
            there: true,
        };
        let opens = door.opens();
        if hand.at != Some(gate.entity) {
            hand.at = Some(gate.entity);
            hand.stood = Seconds::ZERO;
            if !opens && hand.does != Does::Leaves {
                say(DoorUse::Reached);
            }
        }
        let before = hand.stood;
        hand.stood += comer.passed;
        let until = tick.number().0 + TRIED.ticks(tick.rate);
        if opens {
            if gate.door.is_jammed() {
                hand.remember(gate.entity, until);
            }
            return Some(halt);
        }
        let beats = |time: Seconds| ((time.num() + BEATS / 2) / BEATS).floor();
        match hand.does {
            Does::Passes | Does::Leaves => {}
            Does::Forces if hand.stood >= hand.pause => {
                door.opened_by(comer.who, comer.at, true);
            }
            Does::Forces => {
                if beats(hand.stood) > beats(before) {
                    say(DoorUse::Struck);
                }
            }
            Does::Opens if hand.stood < hand.pause => {}
            Does::Opens if door.is_locked() && !hand.unlocks => {
                say(DoorUse::Locked);
                hand.remember(gate.entity, until);
            }
            Does::Opens => {
                if door.is_locked() {
                    door.unlock();
                }
                door.opened_by(comer.who, comer.at, false);
            }
        }
        Some(halt)
    }

    /// Shut the door that somebody has come through, unless another comes to it.
    fn leave(&self, hand: &mut Hand, comer: &Comer<'_>, wanted: &[Entity], doors: &mut Doors<'_>) {
        let Some(behind) = hand.behind else { return };
        let gate = self.get(behind);
        let off = gate.map(|gate| level(comer.at - gate.way.sill).length());
        if off.is_some_and(|off| off < THROUGH) || wanted.contains(&behind) {
            return;
        }
        hand.behind = None;
        if let Some((_, door)) = doors.get_mut(behind)
            && door.opens()
        {
            door.shut_by(comer.who);
        }
    }
}

impl Gate {
    /// The box whose ground is the doorway's own.
    fn corners(&self) -> [Vec3; 2] {
        let way = &self.way;
        let across = way.along * way.half;
        let deep = way.faces() * GROUND;
        let reach = vec3(
            across.x.abs() + deep.x.abs(),
            0,
            across.z.abs() + deep.z.abs(),
        );
        [
            way.sill - reach - Vec3::UP * num(0.05),
            way.sill + reach + Vec3::UP * way.height,
        ]
    }

    /// How far before the leaf somebody stops: at arm's length, or where it does not reach him when it
    /// comes his way. The doorway of a door in a slanted wall has a deeper ground.
    fn stop(&self, at: Vec3, girth: Num) -> Num {
        let near = girth + ARM;
        if self.door.comes_to(at) {
            return (self.way.half * 2 + girth + num(0.1)).max(near);
        }
        let faces = self.way.faces();
        let slants = self.way.half * faces.x.abs().min(faces.z.abs());
        near.max(slants * 2 + GROUND + num(0.2))
    }

    /// How much of a line is gone where it crosses the shut leaf, if it does.
    fn crosses(&self, from: Vec3, to: Vec3) -> Option<Num> {
        self.way.crossed(from, to, [num(0.1), Num::ONE])
    }
}

fn level(at: Vec3) -> Vec3 {
    vec3(at.x, 0, at.z)
}

/// The place so far along a way.
fn along(corners: &[Vector3], far: Num) -> Vector3 {
    let mut left = far;
    for pair in corners.windows(2) {
        let [from, to] = [from_point(pair[0]), from_point(pair[1])];
        let long = level(to - from).length();
        if left <= long {
            return point(from + (to - from) * (left / long.max(num(0.001))));
        }
        left -= long;
    }
    corners.last().copied().unwrap_or(Vector3::ZERO)
}

fn sorted(numbers: impl Iterator<Item = u16>) -> Barred {
    let mut numbers: Barred = numbers.collect();
    numbers.sort_unstable();
    numbers.dedup();
    numbers
}
