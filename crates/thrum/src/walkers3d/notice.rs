//! The last part of the step: who sees whom, who hears what, and what each one remembers.
//!
//! Everybody's memory is brought up to date every tick. Looking is dear, as each look is two rays through
//! the level, so it is done ten times a second, and a tick has a fixed number of looks: those who have
//! waited longest come first.

use thrum_sim3d::Shape;

use crate::{
    Collider3d, Entity, Error, Family, Layer, Level3d, Num, Result, Seconds, Tick, Transform3d,
    Vec3,
    entity::family::Tree,
    num,
    space::Filter,
    space3d::{from_point, point},
    vec3,
};

use super::{
    Noises3d, Others, Senses3d, Walkers, Watchers,
    ground::{self, Rooms},
    senses::{How, Known, Noise},
    told::Event,
};

/// How high up a body the eyes are.
pub(super) const EYES: Num = num(0.9);
/// How near somebody is noticed wherever one looks.
const BESIDE: Num = num(1.5);
/// How long after he was lost somebody is still followed, so that a chase turns the corner. Whoever was
/// told of him knows the same as the one who cried.
const FOLLOWED: Seconds = Seconds::lit(0.5);
/// How often one looks round.
const EVERY: Seconds = Seconds::lit(0.1);
/// Looks a tick has: one is for one watcher and one body.
const LOOKS: usize = 64;
/// The most bodies one looks at in a tick, the nearest.
const LOOKS_AT: usize = 8;

/// Where an entity is in the world, whatever it is attached to.
pub(super) fn place(family: &Family<'_>, who: Entity, own: &Transform3d) -> Transform3d {
    match family.tree().parent(who) {
        Some(_) => family.world3d(who),
        None => *own,
    }
}

/// What an entity is a part of, which is itself unless it is attached to something.
fn whole(tree: &Tree, who: Entity) -> Entity {
    tree.ancestors(who).last().unwrap_or(who)
}

/// Somebody who can be seen.
#[derive(Clone, Copy)]
pub(super) struct Body {
    pub(super) who: Entity,
    /// What he is a part of.
    whole: Entity,
    layer: Layer,
    pub(super) feet: Vec3,
    eyes: Vec3,
    middle: Vec3,
}

/// What a crate or a door hides with.
pub(super) struct Hides {
    /// What it is a part of: nobody's own things hide him, or anything from him.
    whole: Entity,
    layer: Layer,
    shape: Shape,
}

/// Somebody who looks.
pub(super) struct Watcher {
    who: Entity,
    whole: Entity,
    pub(super) eyes: Vec3,
    pub(super) facing: Vec3,
}

/// How a body stands to somebody who looks out for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum View {
    Seen,
    TooFar,
    Aside,
    Hidden,
}

impl Body {
    /// Somebody who can be seen, by his collider, or nothing for what only senses others.
    pub(super) fn new(
        tree: &Tree,
        who: Entity,
        at: &Transform3d,
        collider: &Collider3d,
    ) -> Option<Self> {
        if collider.is_sensor() {
            return None;
        }
        let parts = collider.parts().iter();
        let bounds = parts.map(|part| {
            let (low, high) = part.placed(*at).bounds();
            (from_point(low), from_point(high))
        });
        let (low, high) = bounds.reduce(|(low, high), (lower, higher)| {
            let least =
                |one: Vec3, two: Vec3| vec3(one.x.min(two.x), one.y.min(two.y), one.z.min(two.z));
            let most =
                |one: Vec3, two: Vec3| vec3(one.x.max(two.x), one.y.max(two.y), one.z.max(two.z));
            (least(low, lower), most(high, higher))
        })?;
        let up = |share: Num| {
            vec3(
                (low.x + high.x) / 2,
                low.y + (high.y - low.y) * share,
                (low.z + high.z) / 2,
            )
        };
        // The rounding of a collider that stands on its entity's place is no height.
        let rounded = (low.y - at.position.y).abs() < num(0.01);
        let foot = if rounded { at.position.y } else { low.y };
        Some(Self {
            who,
            whole: whole(tree, who),
            layer: collider.layer(),
            feet: vec3(at.position.x, foot, at.position.z),
            eyes: up(EYES),
            middle: up(num(0.5)),
        })
    }
}

impl Watcher {
    /// Somebody who looks from nine tenths of his height, or from where he is when he has no body.
    pub(super) fn new(
        tree: &Tree,
        who: Entity,
        at: &Transform3d,
        collider: Option<&Collider3d>,
    ) -> Self {
        let body = collider.and_then(|collider| Body::new(tree, who, at, collider));
        Self {
            who,
            whole: whole(tree, who),
            eyes: body.map_or(at.position, |body| body.eyes),
            facing: at.rotation.forward(),
        }
    }

    /// Whether something hides what is behind it from him.
    fn minds(&self, senses: &Senses3d, hide: &Hides) -> bool {
        let named = senses.walls;
        hide.whole != self.whole
            && !senses.of.contains(&Some(hide.layer))
            && named.is_none_or(|walls| walls.contains(&Some(hide.layer)))
    }

    /// What he sees of the scene at the height of his eyes, as corners round from where he is.
    #[cfg(all(feature = "dev", feature = "play"))]
    pub(super) fn cone(
        &self,
        senses: &Senses3d,
        hides: &[Hides],
        level: &Level3d<'_>,
    ) -> Vec<Vec3> {
        const PARTS: i32 = 40;
        let ahead = vec3(self.facing.x, 0, self.facing.z).normalized_or_zero();
        let side = vec3(ahead.z, 0, -ahead.x);
        let mut corners = vec![self.eyes];
        for part in 0..=PARTS {
            let turn = crate::Angle::turns(senses.half * (Num::from(part * 2) / PARTS - 1));
            let way = (ahead * turn.cos() + side * turn.sin()) * senses.reach;
            let mut far = nearest(level, senses, self.eyes, way);
            for hide in hides.iter().filter(|hide| self.minds(senses, hide)) {
                far = far.min(stops(hide.shape, self.eyes, way).unwrap_or(Num::ONE));
            }
            corners.push(self.eyes + way * far);
        }
        corners
    }

    /// Whether he sees somebody, and why not.
    pub(super) fn views(
        &self,
        senses: &Senses3d,
        body: &Body,
        hides: &[Hides],
        level: &Level3d<'_>,
    ) -> View {
        let near = senses.at.distance(body.feet) <= BESIDE;
        let edge = crate::Angle::turns(senses.half).cos();
        let mut best = View::TooFar;
        for to in [body.eyes, body.middle] {
            let way = to - self.eyes;
            let far = way.length();
            if senses.reach <= 0 || far > senses.reach {
                continue;
            }
            if !near && self.facing.dot(way) < edge * far {
                best = if best == View::Hidden {
                    best
                } else {
                    View::Aside
                };
                continue;
            }
            let mut others = hides
                .iter()
                .filter(|hide| hide.whole != body.whole && self.minds(senses, hide));
            if clear(level, Some(senses), self.eyes, to)
                && !others.any(|hide| stops(hide.shape, self.eyes, way).is_some())
            {
                return View::Seen;
            }
            best = View::Hidden;
        }
        best
    }
}

/// Whether nothing of the level that hides is between two points.
pub(super) fn clear(level: &Level3d<'_>, senses: Option<&Senses3d>, from: Vec3, to: Vec3) -> bool {
    let named = senses.and_then(|senses| senses.walls);
    let filter = named.map_or_else(Filter::default, |walls| ground::filter(&walls));
    let mut hidden = false;
    // A line that leaves the world meets nothing.
    let _outside = level.each_ray(point(from), point(to - from), &filter, |piece, _, _| {
        hidden |= named.is_some() || level.drawn(piece);
    });
    !hidden
}

/// How much of a look gets as far as what hides in the level.
#[cfg(all(feature = "dev", feature = "play"))]
fn nearest(level: &Level3d<'_>, senses: &Senses3d, from: Vec3, way: Vec3) -> Num {
    let named = senses.walls;
    let filter = named.map_or_else(Filter::default, |walls| ground::filter(&walls));
    let mut far = Num::ONE;
    let _outside = level.each_ray(point(from), point(way), &filter, |piece, _, hit| {
        if named.is_some() || level.drawn(piece) {
            far = far.min(hit.fraction);
        }
    });
    far
}

/// How much of a look is left when a solid stands in its way. One that holds the eyes does not.
fn stops(shape: Shape, from: Vec3, way: Vec3) -> Option<Num> {
    let hit = thrum_sim3d::ray(point(from), point(way), shape).ok()??;
    (hit.depth <= thrum_core::profile::Number::ZERO).then_some(Num(hit.fraction))
}

impl Hides {
    /// What of these hides besides the level, which is every solid that is no walker.
    pub(super) fn of<'a>(
        tree: &Tree,
        others: impl Iterator<Item = (Entity, Transform3d, &'a Collider3d)>,
    ) -> Vec<Self> {
        let solids = others.filter(|(_, _, collider)| !collider.is_sensor());
        solids
            .flat_map(|(who, at, collider)| {
                let whole = whole(tree, who);
                collider.parts().iter().map(move |part| Self {
                    whole,
                    layer: collider.layer(),
                    shape: part.placed(at),
                })
            })
            .collect()
    }
}

/// One who has senses, with what he knows as it will be after the tick.
struct Mind {
    watcher: Watcher,
    senses: Senses3d,
    /// The memory that does not fade in this tick.
    keeps: Option<u32>,
    /// He has fallen, and notices nothing.
    down: bool,
}

pub(super) fn step(
    walkers: &mut Walkers<'_, '_, '_, '_, '_, '_>,
    others: &Others<'_, '_, '_, '_>,
    watchers: &mut Watchers<'_, '_, '_, '_>,
    noises: &mut Noises3d,
    (level, family, down, rooms): (&Level3d<'_>, &Family<'_>, &[Entity], Option<&Rooms<'_>>),
    tick: Tick,
) -> Result {
    let tree = family.tree();
    let passed = Seconds::lit(1.0) * tick.dt();
    let mut minds = Vec::new();
    for (who, walker, at, collider, _, senses) in walkers.iter_mut() {
        let Some(senses) = senses else { continue };
        minds.push(Mind {
            watcher: Watcher::new(tree, who, at, Some(collider)),
            keeps: walker.keeps(passed),
            down: down.binary_search(&who).is_ok(),
            senses: placed(who, senses, at)?,
        });
    }
    let walking = minds.len();
    for (who, own, senses, collider) in watchers.iter() {
        let at = place(family, who, own);
        minds.push(Mind {
            watcher: Watcher::new(tree, who, &at, collider),
            keeps: None,
            down: down.binary_search(&who).is_ok(),
            senses: placed(who, senses, &at)?,
        });
    }
    if minds.is_empty() {
        noises.0.clear();
        return Ok(());
    }
    let body = |who: Entity| {
        let walker = walkers
            .get(who)
            .map(|(_, _, at, collider, ..)| (*at, collider));
        let other = || {
            let (_, own, collider, _) = others.get(who)?;
            Some((place(family, who, own), collider))
        };
        let (at, collider) = walker.or_else(other)?;
        Body::new(tree, who, &at, collider)
    };
    // What was told is a tick older too, or it would be news to whoever knows it already.
    for (.., ago) in noises.0.iter_mut().filter_map(|noise| noise.tells.as_mut()) {
        *ago += passed;
    }
    for mind in &mut minds {
        mind.remember(passed, tick, &body);
        if !mind.down {
            mind.listen(&noises.0, rooms, tick, &body);
        }
    }
    noises.0.clear();
    look(&mut minds, walkers, others, (level, family), tick);
    let mut minds = minds.into_iter();
    let sensing = walkers.iter_mut().filter_map(|(.., senses)| senses);
    for (senses, mind) in sensing.zip(minds.by_ref().take(walking)) {
        *senses = mind.senses;
    }
    for ((_, _, senses, _), mind) in watchers.iter_mut().zip(minds) {
        *senses = mind.senses;
    }
    Ok(())
}

/// Somebody's senses where he is now, or what is wrong with them.
fn placed(who: Entity, senses: &Senses3d, at: &Transform3d) -> Result<Senses3d> {
    if senses.crowded {
        return Err(Error::refused(
            "T0628",
            format!("walkers3d::step, entity {who}"),
            "a Senses3d names more than four layers in of or in walls",
            "Name up to four layers in each. Several kinds of people can share one.",
        ));
    }
    let mut senses = *senses;
    senses.at = at.position;
    Ok(senses)
}

/// Have those who have waited longest look round.
fn look(
    minds: &mut [Mind],
    walkers: &Walkers<'_, '_, '_, '_, '_, '_>,
    others: &Others<'_, '_, '_, '_>,
    (level, family): (&Level3d<'_>, &Family<'_>),
    tick: Tick,
) {
    let tree = family.tree();
    let now = tick.number().0;
    let every = EVERY.ticks(tick.rate).max(1);
    // Whoever sees 0 metres far needs no look to see nobody.
    let blind = |mind: &Mind| mind.senses.reach <= 0 || mind.down;
    for mind in minds.iter_mut().filter(|mind| blind(mind)) {
        mind.senses.see(&[], tick);
    }
    let mut due: Vec<(Option<u64>, usize)> = minds
        .iter()
        .enumerate()
        .filter(|(_, mind)| !blind(mind))
        .filter(|(_, mind)| {
            let looked = mind.senses.looked;
            // A tick that is still to come is from before a save was loaded.
            looked.is_none_or(|looked| looked > now || now - looked >= every)
        })
        .map(|(index, mind)| (mind.senses.looked.filter(|&looked| looked <= now), index))
        .collect();
    due.sort_unstable();
    due.truncate(LOOKS);
    if due.is_empty() {
        return;
    }
    let watched = |collider: &Collider3d| {
        let mut watchers = due.iter().map(|&(_, index)| &minds[index].senses);
        watchers.any(|senses| senses.of.contains(&Some(collider.layer())))
    };
    let people = walkers.iter();
    let people = people.map(|(who, _, at, collider, ..)| (who, at, collider));
    let people = people.filter(|(_, _, collider)| watched(collider));
    let mut bodies: Vec<Body> = people
        .filter_map(|(who, at, collider)| Body::new(tree, who, at, collider))
        .collect();
    let people = others
        .iter()
        .filter(|(_, _, collider, _)| watched(collider));
    bodies.extend(people.filter_map(|(who, own, collider, _)| {
        Body::new(tree, who, &place(family, who, own), collider)
    }));
    let mut solids: Option<Vec<Hides>> = None;
    let mut left = LOOKS;
    for (last, index) in due {
        if left == 0 {
            break;
        }
        let Mind {
            watcher, senses, ..
        } = &mut minds[index];
        let near = candidates(watcher, senses, &bodies);
        left = left.saturating_sub(near.len().max(1));
        let hides = match &solids {
            _ if near.is_empty() => &[][..],
            Some(solids) => solids,
            None => {
                let others = others.iter();
                let others =
                    others.map(|(who, own, collider, _)| (who, place(family, who, own), collider));
                solids.insert(Hides::of(tree, others))
            }
        };
        let seen = near.into_iter();
        let seen = seen.filter(|body| watcher.views(senses, body, hides, level) == View::Seen);
        let seen: Vec<Body> = seen.copied().collect();
        senses.see(&seen, tick);
        // Those who begin in one tick are spread over the ticks from their second look on.
        let spread = index as u64 % every;
        senses.looked = Some(if last.is_none() {
            now.saturating_sub(spread)
        } else {
            now
        });
    }
}

/// The bodies that are worth a ray: whom he sees already, and the nearest that he could see.
fn candidates<'a>(watcher: &Watcher, senses: &Senses3d, bodies: &'a [Body]) -> Vec<&'a Body> {
    let near = bodies.iter().filter(|body| {
        body.who != watcher.who
            && senses.watches(body)
            && body.feet.distance(senses.at) <= senses.reach + 3
    });
    let known = |body: &Body| {
        let mut seen = senses.known.iter().flatten();
        seen.any(|known| known.who == Some(body.who) && known.how == How::Seen)
    };
    let mut near: Vec<_> = near
        .map(|body| (!known(body), body.feet.distance(senses.at), body.who, body))
        .collect();
    near.sort_by(|one, two| {
        let by = |it: &(bool, Num, Entity, &Body)| (it.0, it.1.0.to_bits(), it.2);
        by(one).cmp(&by(two))
    });
    near.truncate(LOOKS_AT);
    near.into_iter().map(|(.., body)| body).collect()
}

impl Mind {
    /// Let a tick go by: follow whoever is in sight, and forget what is long past.
    fn remember(&mut self, passed: Seconds, tick: Tick, body: &impl Fn(Entity) -> Option<Body>) {
        let keeps = self.keeps;
        let mut forgotten = None;
        let senses = &mut self.senses;
        let fades = |known: &mut Known| {
            known.since += passed;
            if keeps != Some(known.memory) {
                known.left -= passed;
            }
            known.left == Seconds::ZERO
        };
        for slot in &mut senses.known {
            let Some(known) = slot else { continue };
            let there = known.who.and_then(body);
            if known.how == How::Seen {
                known.since += passed;
                if let Some(there) = there {
                    known.place = there.feet;
                }
                continue;
            }
            if let Some(there) = there
                && known.since < FOLLOWED
            {
                known.place = there.feet;
            }
            if fades(known) {
                forgotten = Some(known.who);
                *slot = None;
            }
        }
        if senses.noise.as_mut().is_some_and(fades) {
            senses.noise = None;
            forgotten = Some(None);
        }
        if let Some(who) = forgotten {
            senses.notice(Event::Forgot(who), tick);
        }
    }

    /// Take in the noises that he hears.
    fn listen(
        &mut self,
        noises: &[Noise],
        rooms: Option<&Rooms<'_>>,
        tick: Tick,
        body: &impl Fn(Entity) -> Option<Body>,
    ) {
        let senses = &mut self.senses;
        let mut loudest: Option<(Num, Vec3, Seconds)> = None;
        for noise in noises {
            let off = noise.place - senses.at;
            let louder = noise.carries * senses.hears - off.length();
            // Nobody hears himself. Whoever cries out stands where the cry is.
            let here = || vec3(off.x, 0, off.z).length() < 0.5 && off.y.abs() < 2.5;
            let own = noise.by == Some(self.watcher.who) || noise.tells.is_some() && here();
            if senses.hears == 0 || louder < 0 || own {
                continue;
            }
            // A shut door takes half of it.
            let muffled = rooms.is_some_and(|rooms| rooms.part(noise.place, senses.at));
            let louder = if muffled {
                louder - noise.carries * senses.hears / 2
            } else {
                louder
            };
            if louder < 0 {
                continue;
            }
            let mut heard = (noise.place, Seconds::ZERO);
            if let Some((who, place, ago)) = noise.tells {
                match who.and_then(body) {
                    Some(told) if senses.watches(&told) => {
                        if told.who != self.watcher.who {
                            senses.hear_of(told.who, place, ago, tick);
                        }
                        continue;
                    }
                    None if who.is_none() => {
                        if !senses.is_news(senses.noise.as_ref(), ago) {
                            continue;
                        }
                        heard = (place, ago);
                    }
                    _ => {}
                }
            }
            if loudest.is_none_or(|(least, ..)| louder > least) {
                loudest = Some((louder, heard.0, heard.1));
            }
        }
        if let Some((_, place, since)) = loudest {
            let memory = senses.another();
            senses.noise = Some(Known {
                who: None,
                place,
                how: How::Told,
                since,
                left: senses.remembers - since,
                memory,
            });
            senses.notice(Event::Heard, tick);
        }
    }
}

impl Senses3d {
    /// Whether he looks out for such a body.
    pub(super) fn watches(&self, body: &Body) -> bool {
        self.of.contains(&Some(body.layer))
    }

    fn notice(&mut self, event: Event, tick: Tick) {
        self.notes
            .note(|last| *last = Some((event, tick.number().0)));
    }

    /// The number of a new memory.
    const fn another(&mut self) -> u32 {
        self.memories = self.memories.wrapping_add(1);
        if self.memories == 0 {
            self.memories = 1;
        }
        self.memories
    }

    /// Where to keep somebody: where he is kept, or where nobody is, or in place of whom he lost longest
    /// ago. Those he sees are kept.
    fn slot(&mut self, who: Entity) -> Option<&mut Option<Known>> {
        let known = |slot: &Option<Known>| slot.is_some_and(|known| known.who == Some(who));
        let index = self.known.iter().position(known);
        let index = index.or_else(|| self.known.iter().position(Option::is_none));
        let index = index.or_else(|| {
            let lost = self.known.iter().enumerate();
            let lost = lost.filter_map(|(index, slot)| {
                let known = slot.filter(|known| known.how != How::Seen)?;
                Some((known.since, index))
            });
            lost.max().map(|(_, index)| index)
        });
        self.known.get_mut(index?)
    }

    /// Whether what somebody says was so long ago is later than what he knows of it himself. What he would
    /// have forgotten by now is no news either, or two who tell each other all they know never forget.
    fn is_news(&self, known: Option<&Known>, ago: Seconds) -> bool {
        ago < self.remembers
            && known.is_none_or(|known| known.how != How::Seen && ago < known.since)
    }

    /// Somebody else says where one of those is whom he watches for.
    fn hear_of(&mut self, who: Entity, place: Vec3, ago: Seconds, tick: Tick) {
        let mut known = self.known.iter().flatten();
        let known = known.find(|known| known.who == Some(who));
        if !self.is_news(known, ago) {
            return;
        }
        let (memory, left) = (self.another(), self.remembers - ago);
        if let Some(slot) = self.slot(who) {
            let new = slot.is_none_or(|known| known.who != Some(who));
            *slot = Some(Known {
                who: Some(who),
                place,
                how: How::Told,
                since: ago,
                left,
                memory,
            });
            if new {
                self.notice(Event::WasTold(who), tick);
            }
        }
    }

    /// Take in whom he sees now, who is nobody else.
    fn see(&mut self, seen: &[Body], tick: Tick) {
        for index in 0..self.known.len() {
            let Some(known) = self.known[index] else {
                continue;
            };
            let still = seen.iter().any(|body| known.who == Some(body.who));
            if let (How::Seen, false, Some(who)) = (known.how, still, known.who) {
                let memory = self.another();
                self.known[index] = Some(Known {
                    how: How::Lost,
                    since: Seconds::ZERO,
                    left: self.remembers,
                    memory,
                    ..known
                });
                self.notice(Event::Lost(who), tick);
            }
        }
        for body in seen {
            let known = self.known.iter().flatten();
            let mut known = known.filter(|known| known.who == Some(body.who));
            if known.any(|known| known.how == How::Seen) {
                continue;
            }
            let (memory, left) = (self.another(), self.remembers);
            if let Some(slot) = self.slot(body.who) {
                *slot = Some(Known {
                    who: Some(body.who),
                    place: body.feet,
                    how: How::Seen,
                    since: Seconds::ZERO,
                    left,
                    memory,
                });
                self.notice(Event::Saw(body.who), tick);
            }
        }
    }
}
