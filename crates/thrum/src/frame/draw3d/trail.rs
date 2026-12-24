//! Ribbons behind what moves.
//!
//! A trail keeps the points where its way bent and nothing between them, so a straight one costs
//! two points however long it is. Its front is where the last picture had the spot, and its back
//! end is cut at the exact moment that it is as old as the trail lasts.
use std::{cell::RefCell, collections::VecDeque, panic::Location};

use glam::Vec3 as Point;

use crate::{
    Color, Entity, Seconds, Spot3d,
    frame::{particle::stream_id, spot::Spot},
};

use super::{
    Caller, Draw3d, Drawings, DrawnLineKind3d, Joint, Looks, Settling, drawings, finite, length,
    roof::{self, Sky},
};

/// The most points that the trails of a screen keep. The oldest gives way.
const MOST: usize = 2048;
/// A trail adds a point when its way has bent by this: the cosine of 3 degrees.
const BEND: f32 = 0.998_629_5;
/// Two places closer than this are one, in metres.
const STILL: f32 = 1e-4;

struct Asked {
    spot: Spot3d,
    width: f32,
    lasting: f64,
    color: Color,
    flat: bool,
    key: u64,
    caller: Caller,
}

#[derive(Clone, Copy)]
struct Passed {
    at: Point,
    /// The way to one edge, for a flat trail.
    side: Point,
    time: f64,
}

struct Trail {
    id: u64,
    /// Where it bent, the oldest first.
    points: VecDeque<Passed>,
    /// Where the last picture had it, and whether it stood still there.
    front: Passed,
    still: bool,
    width: f32,
    lasting: f64,
    color: Color,
    flat: bool,
    sky: Sky,
    /// It was asked for in this picture.
    asked: bool,
}

#[derive(Default)]
pub(super) struct Trails {
    asked: Vec<Asked>,
    all: Vec<Trail>,
    repeated: Vec<Caller>,
}

impl Draw3d<'_> {
    /// Leave a ribbon behind a moving place for as long as this is asked in each picture. It fades
    /// towards its end and glows with its colour, or lies on the ground with [`TrailDraw::flat`].
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Component)] struct Rocket;
    /// fn trails(rockets: Query<Entity, With<Rocket>>, mut draw: Draw3d) {
    ///     for rocket in &rockets {
    ///         draw.trail(Spot3d::on(rocket, [0.0, 0.0, 0.4])).width(0.12).lasting(seconds(0.6));
    ///     }
    /// }
    /// ```
    #[track_caller]
    pub fn trail(&mut self, at: impl Into<Spot3d>) -> TrailDraw<'_> {
        let mut all = drawings(self.looks);
        all.trails.asked.push(Asked {
            spot: at.into(),
            width: 0.05,
            lasting: 0.3,
            color: Color::WHITE,
            flat: false,
            key: 0,
            caller: Location::caller(),
        });
        TrailDraw {
            index: all.trails.asked.len() - 1,
            looks: self.looks,
        }
    }
}

/// A trail asked for in this picture of a 3D scene.
///
/// ```
/// use thrum::prelude::*;
/// fn skid(mut draw: Draw3d, car: Entity) {
///     for (key, x) in [(0, -0.7), (1, 0.7)] {
///         draw.trail(Spot3d::on(car, [x, 0.0, 1.2])).flat().key(key).width(0.2)
///             .color(Color::rgba(0.02, 0.02, 0.02, 0.8)).lasting(seconds(20));
///     }
/// }
/// ```
pub struct TrailDraw<'a> {
    looks: &'a RefCell<Looks>,
    index: usize,
}

#[expect(
    clippy::return_self_not_must_use,
    reason = "the trail is asked for already, and each call only refines it"
)]
impl TrailDraw<'_> {
    fn edit(self, change: impl FnOnce(&mut Asked)) -> Self {
        change(&mut drawings(self.looks).trails.asked[self.index]);
        self
    }

    /// Its width in metres: 0.05 unless set.
    ///
    /// ```
    /// fn wide(trail: thrum::TrailDraw) { trail.width(0.3); }
    /// ```
    pub fn width(self, width: f32) -> Self {
        self.edit(|trail| trail.width = finite([width; 3])[0].max(0.0))
    }

    /// How long each part of it shows after the place has passed, 0.3 seconds unless set.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn long(trail: thrum::TrailDraw) { trail.lasting(seconds(2)); }
    /// ```
    pub fn lasting(self, time: Seconds) -> Self {
        self.edit(|trail| trail.lasting = length(time))
    }

    /// Its colour, white unless set. How opaque the colour is counts too.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn fiery(trail: thrum::TrailDraw) { trail.color(Color::rgb(1.0, 0.5, 0.1)); }
    /// ```
    pub fn color(self, color: Color) -> Self {
        self.edit(|trail| trail.color = color)
    }

    /// Lay it on the ground, lit as the ground is, in place of a glow that faces the camera: a skid
    /// mark, a snail's track. Its width runs along the entity's own right and left. Give it a spot
    /// at the foot of a wheel, and it follows the level within half a metre over or under that.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn slime(trail: thrum::TrailDraw) { trail.flat().lasting(seconds(30)); }
    /// ```
    pub fn flat(self) -> Self {
        self.edit(|trail| trail.flat = true)
    }

    /// Tell apart trails asked from one line of code on one entity, or on plain places.
    ///
    /// ```
    /// fn wheel(trail: thrum::TrailDraw, wheel: u64) { trail.key(wheel); }
    /// ```
    pub fn key(self, key: u64) -> Self {
        self.edit(|trail| trail.key = key)
    }
}

impl Trail {
    fn new(id: u64, front: Passed, asked: &Asked) -> Self {
        Self {
            id,
            points: VecDeque::from([front]),
            front,
            still: true,
            width: asked.width,
            lasting: asked.lasting,
            color: asked.color,
            flat: asked.flat,
            sky: Sky::default(),
            asked: true,
        }
    }

    /// Go on to where the spot is now.
    fn go_on(&mut self, to: Passed) {
        let front = self.front;
        if front.at.distance(to.at) < STILL {
            // Where it stands, only its newest point stays new.
            self.front.time = to.time;
            self.still = true;
            return;
        }
        let from = self.points.back().map_or(front.at, |last| last.at);
        let bent = |before: Point, after: Point| {
            let (before, after) = (before.try_normalize(), after.try_normalize());
            before
                .zip(after)
                .is_some_and(|(one, two)| one.dot(two) < BEND)
        };
        // One long straight part would fade from its two ends alone, so it has a point now and then.
        let old = self
            .points
            .back()
            .is_none_or(|last| front.time - last.time > self.lasting / 6.0);
        if self.still
            || old
            || bent(front.at - from, to.at - front.at)
            || self
                .points
                .back()
                .is_some_and(|last| self.flat && bent(last.side, to.side))
        {
            if front.at.distance(from) < STILL {
                // It stood there: what comes next starts from the moment it left.
                self.points.pop_back();
            }
            self.points.push_back(front);
        }
        self.still = false;
        self.front = to;
    }

    /// Its joints in this picture, from its end to its front.
    fn joints(&self, now: f64) -> impl Iterator<Item = Joint> + '_ {
        let gone = now - self.lasting;
        let front = std::iter::once(&self.front);
        let mut before: Option<&Passed> = None;
        let all: Vec<Joint> = self
            .points
            .iter()
            .chain(front)
            .flat_map(|point| {
                let start = before
                    .replace(point)
                    .filter(|before| before.time < gone && point.time > gone);
                #[expect(clippy::cast_possible_truncation, reason = "a share of a part")]
                let cut = start.map(|start| {
                    let part = ((gone - start.time) / (point.time - start.time)) as f32;
                    Passed {
                        at: start.at.lerp(point.at, part),
                        side: start.side.lerp(point.side, part).normalize_or(point.side),
                        time: gone,
                    }
                });
                let own = (point.time >= gone).then_some(*point);
                cut.into_iter().chain(own)
            })
            .map(|point| {
                #[expect(clippy::cast_possible_truncation, reason = "a share of its life")]
                let left = ((point.time - gone) / self.lasting.max(1e-6)) as f32;
                Joint {
                    at: point.at.to_array(),
                    side: self.flat.then(|| point.side.to_array()),
                    fade: left.clamp(0.0, 1.0),
                }
            })
            .collect();
        all.into_iter()
    }
}

impl Drawings {
    pub(super) fn settle_trails(&mut self, picture: &Settling<'_>) {
        let mut trails = std::mem::take(&mut self.trails);
        for asked in std::mem::take(&mut trails.asked) {
            let Some(place) = picture.place(asked.spot) else {
                self.lost("trail", asked.spot, asked.caller);
                continue;
            };
            let entity = match asked.spot.0 {
                Spot::At(_) => None,
                Spot::On(entity, _) => Some(entity),
            };
            let id = trail_id(&asked, entity);
            let mut at = Point::from_array(place.at);
            // A car stands on four wheels and the ground between them is no plane, so its marks
            // take the ground itself.
            let ground = asked
                .flat
                .then(|| roof::ground(picture.level, at))
                .flatten();
            if let Some((on, _)) = ground {
                at = on;
            }
            let known = trails.all.iter_mut().find(|trail| trail.id == id);
            let side = match (place.turn, &known) {
                (Some(turn), _) => turn * Point::X,
                (None, Some(trail)) => (at - trail.front.at)
                    .cross(Point::Y)
                    .try_normalize()
                    .unwrap_or(trail.front.side),
                (None, None) => Point::X,
            };
            let side = ground.map_or(side, |(_, out)| {
                side.reject_from_normalized(out).normalize_or(side)
            });
            let to = Passed {
                at,
                side,
                time: picture.now,
            };
            let Some(trail) = known else {
                trails.all.push(Trail::new(id, to, &asked));
                continue;
            };
            if trail.asked {
                if !trails.repeated.contains(&asked.caller) {
                    trails.repeated.push(asked.caller);
                    self.notices.push(format!(
                        "Draw3d::trail at {}:{}: one trail was asked for twice in this picture, and only the first ask counts. Give each trail of one call its own .key(..).",
                        asked.caller.file(),
                        asked.caller.line()
                    ));
                }
                continue;
            }
            trail.asked = true;
            (trail.width, trail.color, trail.flat) = (asked.width, asked.color, asked.flat);
            trail.lasting = asked.lasting;
            trail.go_on(to);
        }
        trails.settle(picture.now);
        for trail in &mut trails.all {
            let before = self.ribbons.len();
            self.add_ribbon(
                DrawnLineKind3d::Trail,
                trail.joints(picture.now),
                trail.width,
                trail.color,
                trail.flat,
            );
            if trail.flat
                && let Some(ribbon) = self.ribbons.get_mut(before)
            {
                let at = trail.front.at.to_array();
                trail.sky.follow(at, picture.dt, picture.roofs.as_ref());
                ribbon.open = trail.sky.open;
            }
        }
        self.trails = trails;
    }
}

/// The same trail in the next picture. Zero is for one that has ended.
fn trail_id(asked: &Asked, entity: Option<Entity>) -> u64 {
    stream_id(asked.caller, 0, asked.key, entity).max(1)
}

impl Trails {
    fn settle(&mut self, now: f64) {
        for trail in &mut self.all {
            if !std::mem::take(&mut trail.asked) {
                // Asked for again it starts afresh, and this part lives out its life.
                trail.id = 0;
            }
            while trail.points.len() > 1 && trail.points[1].time <= now - trail.lasting {
                trail.points.pop_front();
            }
        }
        self.all
            .retain(|trail| trail.id != 0 || trail.front.time > now - trail.lasting);
        let mut kept: usize = self.all.iter().map(|trail| trail.points.len()).sum();
        while kept > MOST {
            let first = |trail: &Trail| trail.points.front().map_or(f64::INFINITY, |p| p.time);
            let oldest = self
                .all
                .iter_mut()
                .min_by(|a, b| first(a).total_cmp(&first(b)));
            let Some(points) = oldest.map(|trail| &mut trail.points) else {
                break;
            };
            // A point goes at a time only when it is the last of its trail: past the limit many do.
            let gone = (kept - MOST)
                .min(points.len().saturating_sub(1))
                .clamp(1, 16);
            points.drain(..gone.min(points.len()));
            kept -= gone;
        }
        self.all
            .retain(|trail| trail.id != 0 || !trail.points.is_empty());
    }
}
