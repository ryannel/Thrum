//! What somebody has in mind, in words for the tools: his order and who gave it, how it goes, whom he
//! knows, why he does not see the others and what he did before.

use std::fmt::Write as _;

use serde_json::{Value, json};

use crate::{
    Collider3d, Entity, Goal3d, Level3d, Num, Seconds, Senses3d, Transform3d, Vec3,
    entity::family::Tree, vec3,
};

use super::{
    Going, Walker3d, WalkersGround3d,
    notice::{Body, Hides, View, Watcher},
    orders::Order,
    senses::{How, Known},
    told::{Event, Line},
    walk,
};

/// How many people he looks for and does not see are told of.
const UNSEEN: usize = 3;

/// Everything with a place in the scene that a mind can have to do with.
pub(crate) struct Around {
    pub(crate) things: Vec<Thing>,
    hides: Vec<Hides>,
}

/// Something in the scene, as the tools read it.
pub(crate) struct Thing {
    pub(crate) who: Entity,
    pub(crate) name: String,
    /// Where it is in the world.
    pub(crate) at: Transform3d,
    pub(crate) collider: Option<Collider3d>,
    pub(crate) walker: Option<Walker3d>,
    pub(crate) senses: Option<Senses3d>,
}

/// What a picture shows of somebody's senses.
#[cfg(feature = "play")]
pub(crate) struct Looks {
    /// The ground that he sees, round from where he stands.
    pub(crate) cone: Vec<thrum_sim3d::Vector3>,
    pub(crate) sees: bool,
    /// Where he remembers somebody, or a noise.
    pub(crate) remembers: Vec<(thrum_sim3d::Vector3, bool)>,
}

/// The world a mind is read in.
pub(crate) struct Stage<'a, 't> {
    pub(crate) around: &'a Around,
    pub(crate) level: Level3d<'t>,
    pub(crate) tree: &'a Tree,
    pub(crate) ground: Option<&'a WalkersGround3d>,
    pub(crate) tick: u64,
    pub(crate) rate: u32,
}

impl Around {
    pub(crate) fn new(things: Vec<Thing>, tree: &Tree) -> Self {
        let hides = things.iter().filter(|thing| thing.walker.is_none());
        let hides = hides.filter_map(|thing| Some((thing.who, thing.at, thing.collider.as_ref()?)));
        let hides = Hides::of(tree, hides);
        Self { things, hides }
    }

    fn name(&self, who: Entity) -> &str {
        let thing = self.things.iter().find(|thing| thing.who == who);
        thing.map_or("somebody who is gone", |thing| &thing.name)
    }
}

/// A length as it is read, to a tenth.
fn metres(length: Num) -> String {
    let tenths = (length.f32() * 10.0).round() / 10.0;
    format!("{}", tenths + 0.0)
}

fn place(at: Vec3) -> String {
    format!("({}, {}, {})", metres(at.x), metres(at.y), metres(at.z))
}

fn time(time: Seconds) -> String {
    format!("{} s", metres(time.num()))
}

fn line(line: Option<Line>) -> String {
    line.map_or_else(
        || "a line that a code reload has forgotten".to_owned(),
        |line| format!("{}:{}", line.file(), line.line()),
    )
}

#[cfg(feature = "play")]
impl Stage<'_, '_> {
    /// What somebody sees of the scene and remembers of it, if he has senses.
    pub(crate) fn looks_at(&self, thing: &Thing) -> Option<Looks> {
        let senses = thing.senses.as_ref()?;
        let watcher = Watcher::new(self.tree, thing.who, &thing.at, thing.collider.as_ref());
        let known = senses.known.iter().flatten();
        let lost = known.filter(|known| known.how != How::Seen);
        let places = lost.map(|known| (known.place, true));
        let places = places.chain(senses.noise.iter().map(|noise| (noise.place, false)));
        Some(Looks {
            cone: watcher
                .cone(senses, &self.around.hides, &self.level)
                .into_iter()
                .map(|to| crate::space3d::point(vec3(to.x, thing.at.position.y, to.z)))
                .collect(),
            sees: senses.sees().is_some(),
            remembers: places
                .map(|(at, somebody)| (crate::space3d::point(at), somebody))
                .collect(),
        })
    }
}

impl Stage<'_, '_> {
    /// What one has in mind: his order, how it goes, whom he knows, how he looks and what was before.
    pub(crate) fn words(&self, thing: &Thing) -> Value {
        let mut words = json!({
            "entity": format!("{:032x}", thing.who.0),
            "name": thing.name,
        });
        if let Some(walker) = &thing.walker {
            words["order"] = self.orders(walker).into();
            words["going"] = self.going(thing, walker).into();
        }
        if let Some(senses) = &thing.senses {
            words["knows"] = self.knows(thing, senses).into();
            words["looks"] = self.looks(thing, senses).into();
        }
        if let Some(before) = thing
            .walker
            .as_ref()
            .and_then(|walker| walker.notes.before())
        {
            let order = self.order(before.order.as_ref(), before.runs);
            let mut said = format!("{order}, {}", line(before.given));
            if let Some((tick, why)) = before.ended {
                let why = why.map(|event| format!("it {} and ", self.event(event)));
                let why = why.unwrap_or_default();
                let _ = write!(said, ", until {why}a rule gave another at tick {tick}");
            }
            words["before"] = said.into();
        }
        words
    }

    fn orders(&self, walker: &Walker3d) -> String {
        let mut said = self.order(walker.order.as_ref(), walker.runs_there);
        if walker.order.is_some() {
            let ticks = self.tick.saturating_sub(walker.since);
            let _ = write!(
                said,
                ", for {}",
                time(Seconds::from_ticks(ticks, self.rate))
            );
        }
        if walker.notes.given().is_some() || walker.order.is_some() {
            let _ = write!(said, ", last given at {}", line(walker.notes.given()));
        }
        said
    }

    fn order(&self, order: Option<&Order>, runs: bool) -> String {
        let goal = |goal: &Goal3d| match goal {
            Goal3d::Place(at) => place(*at),
            Goal3d::Entity(who) => self.around.name(*who).to_owned(),
            Goal3d::Noticed(noticed) if noticed.seen => {
                let who = noticed.who.map_or("", |who| self.around.name(who));
                format!("{who} at {}", place(noticed.place))
            }
            Goal3d::Noticed(noticed) => place(noticed.place),
        };
        match order {
            None => "stands, with no order".to_owned(),
            Some(Order::Go(to)) => {
                format!("{} {}", if runs { "run_to" } else { "walk_to" }, goal(to))
            }
            Some(Order::Round(mark, rest)) => {
                let runs = if runs { "running " } else { "" };
                format!("{runs}walk_round {mark:?}, resting {}", time(*rest))
            }
            Some(Order::Search(to, within)) => {
                let runs = if runs { "running " } else { "" };
                format!("{runs}search {} within {}", goal(to), metres(*within))
            }
        }
    }

    fn going(&self, thing: &Thing, walker: &Walker3d) -> String {
        let mut said = match walker.going {
            Going::AtDoor(door) => {
                let stood = walker.doors.at().map_or(Seconds::ZERO, |(_, stood)| stood);
                format!("AtDoor {}, for {}", self.around.name(door), time(stood))
            }
            going => format!("{going:?}"),
        };
        let left = walker.goal - thing.at.position;
        if walker.order.is_some() {
            let far = metres(left.length());
            let _ = match walker.going {
                Going::Arrived => write!(said, " at {}", place(thing.at.position)),
                _ => write!(said, ", {far} m to go in a line to {}", place(walker.goal)),
            };
        }
        if walker.stood > Seconds::ZERO {
            let _ = write!(said, ", stands there for {}", time(walker.stood));
        }
        if walker.going == Going::NoWay
            && let Some(why) = self.no_way(thing, walker)
        {
            let _ = write!(said, ": {why}");
        }
        let shut: Vec<&str> = walker
            .doors
            .tried()
            .map(|door| self.around.name(door))
            .collect();
        if !shut.is_empty() {
            let _ = write!(said, ", found that {} stays shut", shut.join(" and "));
        }
        if walker.slow > 0 && !walker.stands() {
            let held = Seconds::from_ticks(u64::from(walker.slow), self.rate);
            let _ = write!(said, ", held up for {}", time(held));
            if let Some(by) = self.held_by(thing, left) {
                let _ = write!(said, " by {by}");
            }
        }
        said
    }

    fn no_way(&self, thing: &Thing, walker: &Walker3d) -> Option<String> {
        let ground = self.ground?;
        let (radius, height) = walk::size(walker, thing.collider.as_ref()?, &thing.at).ok()?;
        let sort = ground.known(radius, height, &walker.on)?;
        Some(walk::no_way(ground, sort, walker.goal, thing.at.position))
    }

    /// Who stands in somebody's way, close enough to touch.
    fn held_by(&self, thing: &Thing, way: Vec3) -> Option<&str> {
        let way = vec3(way.x, 0, way.z).normalized_or_zero();
        let mine = Body::new(self.tree, thing.who, &thing.at, thing.collider.as_ref()?)?;
        let others = self
            .around
            .things
            .iter()
            .filter(|other| other.who != thing.who);
        let near = others.filter_map(|other| {
            let body = Body::new(self.tree, other.who, &other.at, other.collider.as_ref()?)?;
            let to = vec3(body.feet.x - mine.feet.x, 0, body.feet.z - mine.feet.z);
            let far = to.length();
            (far < 1.5 && to.dot(way) > 0).then_some((far, other))
        });
        let near = near.reduce(|best, next| if next.0 < best.0 { next } else { best });
        near.map(|(_, other)| other.name.as_str())
    }

    fn knows(&self, thing: &Thing, senses: &Senses3d) -> Vec<String> {
        let kept = thing.walker.as_ref().and_then(Walker3d::kept);
        let mut known: Vec<&Known> = senses.known.iter().flatten().collect();
        known.sort_by_key(|known| (known.how != How::Seen, known.since));
        let known = known.into_iter().chain(&senses.noise);
        let known = known.map(|known| {
            let who = known.who.map_or("a noise", |who| self.around.name(who));
            let ago = time(known.since);
            let mut said = match (known.how, known.who) {
                (How::Seen, _) => format!("{who}, seen for {ago}"),
                (How::Lost, _) => format!("{who}, lost {ago} ago"),
                (How::Told, Some(_)) => format!("{who}, told of {ago} ago"),
                (How::Told, None) => format!("{who}, heard {ago} ago"),
            };
            let _ = write!(said, " at {}", place(known.place));
            if known.how != How::Seen {
                let left = time(known.left);
                let _ = if kept == Some(known.memory) {
                    write!(said, ", forgets {left} after getting there")
                } else {
                    write!(said, ", forgets in {left}")
                };
            }
            said
        });
        known.collect()
    }

    /// How he looks, and why he does not see the nearest of those he looks for.
    fn looks(&self, thing: &Thing, senses: &Senses3d) -> String {
        let degrees = (senses.half.f32() * 720.0).round();
        let reach = metres(senses.reach);
        let mut said = format!("{reach} m far in {degrees} degrees");
        let watcher = Watcher::new(self.tree, thing.who, &thing.at, thing.collider.as_ref());
        let others = self
            .around
            .things
            .iter()
            .filter(|other| other.who != thing.who);
        let mut watched: Vec<(Num, &str, Body)> = others
            .filter_map(|other| {
                let body = Body::new(self.tree, other.who, &other.at, other.collider.as_ref()?)?;
                senses.watches(&body).then(|| {
                    (
                        body.feet.distance(thing.at.position),
                        other.name.as_str(),
                        body,
                    )
                })
            })
            .collect();
        if watched.is_empty() {
            said += ", and nothing in the scene has a collider on the layers it looks for";
            return said;
        }
        watched.sort_by_key(|(far, ..)| far.0.to_bits());
        let mut unseen = 0;
        for (far, name, body) in watched {
            let why = match watcher.views(senses, &body, &self.around.hides, &self.level) {
                View::Seen => continue,
                View::TooFar => "is too far off",
                View::Aside => "is outside its cone",
                View::Hidden => "is hidden",
            };
            let _ = write!(said, ", {name} {} m off {why}", metres(far));
            unseen += 1;
            if unseen == UNSEEN {
                break;
            }
        }
        said
    }

    fn event(&self, event: Event) -> String {
        let name = |who| self.around.name(who);
        match event {
            Event::Saw(who) => format!("saw {}", name(who)),
            Event::Lost(who) => format!("lost {}", name(who)),
            Event::WasTold(who) => format!("was told of {}", name(who)),
            Event::Heard => "heard a noise".to_owned(),
            Event::Forgot(Some(who)) => format!("forgot {}", name(who)),
            Event::Forgot(None) => "forgot a noise".to_owned(),
        }
    }
}
