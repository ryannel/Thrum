//! What the grass of a scene's ground is told: how it looks, what blows over it, what stands on it and
//! who has walked through it.
use std::collections::{BTreeMap, VecDeque};

use thrum_land_gpu::{Air, GrassLook, Piece, PieceShape, Walker};
use thrum_render::extract::SourceTick;

use crate::{
    Entity, Model, Num, Transform3d, Vec3, Weather,
    frame::model::Solid,
    game::{TestGame, models::ShownAs},
    level3d::{Grown, Placed, SoilAsset},
    weather,
};

/// The green of meadow grass, which a soil with no green of its own has too.
const GREEN: [f32; 3] = [0.115, 0.168, 0.037];
/// The wind of a scene with no weather, in metres a second along x and z: hardly any.
const STILL: [f32; 2] = [1.1, 0.5];
/// Seconds in which trodden grass stands up again.
const RISES: f64 = 1.8;
/// Metres and seconds between two of the places that somebody is remembered at.
const STEP: (f32, f64) = (0.3, 0.2);
/// Farther than this from one picture to the next nobody walks.
const LEAP: f32 = 4.0;
/// How many are followed, the nearest to the eye first.
const FOLLOWED: usize = 64;
/// Stretches of their ways that one picture's grass can part round.
const STRETCHES: usize = 64;
/// Farther from the eye than this no grass is seen to part.
const SEEN: f32 = 70.0;
/// Feet so high over the ground touch no grass.
const OVER: f32 = 1.2;
/// Whoever walks is followed before what never moved, though it stands so much nearer.
const FIRST: f32 = 30.0;
/// What never moved and is wider than this to either side is no person or barrel, but a house.
const WIDEST: f32 = 1.5;

/// How the grass on a soil looks.
pub(super) fn look(grown: Grown, soil: SoilAsset, far_colour: [f32; 3]) -> GrassLook {
    let [r, g, b] = far_colour;
    let green = soil != SoilAsset::GRASS && g > 1.05 * r && g > 1.2 * b;
    let (petals, flowers) = grown.flowers.unwrap_or(([0.0; 3], 0.0));
    GrassLook {
        height: grown.height,
        thick: grown.thick,
        dry: grown.dry,
        leaf: if green { far_colour } else { GREEN },
        flowers,
        petals,
    }
}

/// Seconds of the game that a picture shows. They stand still while the rules do.
fn seconds(game: &TestGame, source: SourceTick, alpha: f32) -> f64 {
    let state = &game.authority.state;
    let rate = f64::from(game.authority.program.rate().max(1));
    #[expect(clippy::cast_precision_loss, reason = "a tick count fits")]
    let ticks = state.tick_number(source.tick).saturating_sub(1) as f64;
    (ticks + f64::from(state.way_through(alpha))) / rate
}

/// The air over the ground in a picture, by the scene's weather.
pub(in super::super) fn air(game: &TestGame, source: SourceTick, alpha: f32) -> Air {
    let seconds = seconds(game, source, alpha);
    let state = &game.authority.state;
    let weather = state.resources.get::<Weather>();
    let (wind, travel) = weather.map_or_else(
        || (STILL, STILL.map(|axis| f64::from(axis) * seconds)),
        |weather| {
            let breeze = weather.breeze(f64::from(state.way_through(alpha)));
            (breeze.wind, breeze.travel)
        },
    );
    Air {
        wind,
        travel,
        seconds,
        gusts: weather::gusts(),
    }
}

/// A shape of the level, as the grass that keeps clear of it is told of it.
pub(super) fn piece(placed: &Placed) -> Piece {
    let turn = placed.pose.rotation;
    Piece {
        middle: placed.pose.position.f32(),
        half: placed.half.f32(),
        axes: [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| turn.rotate(axis).f32()),
        shape: match placed.solid {
            Solid::Cuboid | Solid::Asset(_) | Solid::Made(_) => PieceShape::Box,
            Solid::Sphere => PieceShape::Ball,
            // What of a cone or a capsule stands in the grass is as wide as it is.
            Solid::Capsule | Solid::Cylinder | Solid::Cone => PieceShape::Cylinder,
        },
    }
}

/// How far the feet of a model are under its place, in metres at the scale it is made in.
fn under(model: &Model) -> f32 {
    match model.solid {
        Solid::Asset(_) => 0.0,
        _ if model.stance.standing => 0.0,
        _ => 0.5 * model.size.y.float(),
    }
}

/// What of somebody presses the grass aside.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Body {
    /// How far to either side of them, in metres.
    wide: f32,
    /// From their middle along x and z to the end of a body that is longer than it is wide, as a
    /// horse and a car are.
    long: [f32; 2],
}

impl Body {
    /// Nothing where a house stands that never moved.
    fn of(shown: &ShownAs, walks: bool) -> Option<Self> {
        let model = &shown.model;
        let size = model.size.f32();
        let [x, z] = [0, 2].map(|axis| (size[axis] * shown.scale[axis]).abs());
        let round = match model.solid {
            // Somebody may spread their arms in the box that a file tells.
            Solid::Asset(_) => (0.5 * x.min(z)).max(0.4),
            _ => 0.5 * x.min(z) + 0.15,
        };
        let ahead = model.facing().rotate(Vec3::Z);
        let [east, _, south] = shown.pose.rotation.rotate(ahead).f32();
        let long = 0.5 * (z - x).max(0.0);
        (walks || round < WIDEST).then(|| Self {
            wide: round.clamp(0.15, 3.0),
            long: [east * long, south * long],
        })
    }
}

/// Where somebody was in the last seconds.
#[derive(Clone, Debug, Default)]
struct Trail {
    body: Body,
    /// Where they were, and when: the oldest first.
    steps: VecDeque<([f32; 3], f64)>,
    /// Where they are.
    at: [f32; 3],
    /// They have moved since they are followed.
    walks: bool,
}

/// Somebody who stands somewhere in a tick.
#[derive(Clone, Copy, Debug)]
struct Stands {
    entity: Entity,
    /// Where their feet are.
    at: Vec3,
    moved: bool,
}

/// Who stands in the grass, and who has walked where.
#[derive(Clone, Debug, Default)]
pub(super) struct Trodden {
    /// There is grass to stand in.
    grass: bool,
    /// The eye of the last picture.
    eye: Option<[f32; 3]>,
    /// Everybody near it in the last tick.
    here: Vec<Stands>,
    trails: BTreeMap<Entity, Trail>,
}

fn between(a: [f32; 3], b: [f32; 3]) -> f32 {
    let [x, y, z] = [0, 1, 2].map(|axis| a[axis] - b[axis]);
    x.hypot(y).hypot(z)
}

impl Trodden {
    /// Begin a tick's list of who stands near an eye.
    pub(super) fn ask(&mut self, grass: bool, eye: Option<[f32; 3]>) {
        (self.grass, self.eye) = (grass, eye);
        self.here.clear();
    }

    /// Somebody shows this model here, and may have moved in the tick.
    pub(super) fn stands(&mut self, entity: Entity, model: &Model, at: Transform3d, moved: bool) {
        // The eye may have come nearer by the time of the picture.
        let near = |eye| between(at.position.f32(), eye) < 1.5 * SEEN;
        if self.grass && self.eye.is_none_or(near) {
            let under = Num::from(under(model)) * at.scale;
            let at = at.position - Vec3::UP * under;
            self.here.push(Stands { entity, at, moved });
        }
    }

    /// Those whom a picture's grass parts round, the nearest to the eye first. Nobody takes a place
    /// who is too far off to be seen or too high over the ground.
    fn nearest(
        &self,
        eye: Option<[f32; 3]>,
        ground: impl Fn(Vec3) -> Option<Num>,
    ) -> Vec<(Entity, bool)> {
        let mut near: Vec<_> = self
            .here
            .iter()
            .filter_map(|stands| {
                let away = eye.map_or(0.0, |eye| between(stands.at.f32(), eye));
                let trail = self.trails.get(&stands.entity);
                let walks = stands.moved || trail.is_some_and(|trail| trail.walks);
                let behind = if walks { 0.0 } else { FIRST };
                (away < SEEN).then_some((away + behind, stands, walks))
            })
            .collect();
        near.sort_by(|(a, ..), (b, ..)| a.total_cmp(b));
        let low = |at: Vec3| ground(at).is_some_and(|ground| (at.y - ground).abs() < OVER);
        near.into_iter()
            .filter(|(_, stands, _)| low(stands.at))
            .take(FOLLOWED)
            .map(|(_, stands, walks)| (stands.entity, walks))
            .collect()
    }

    /// The stretches that the grass of a picture parts round, the nearest to the eye first.
    pub(super) fn walkers(
        &mut self,
        game: &TestGame,
        source: SourceTick,
        alpha: f32,
    ) -> Vec<Walker> {
        let Some(page) = game
            .runtime
            .latest()
            .filter(|page| page.id().tick == source.tick && page.timeline() == source.timeline)
        else {
            return Vec::new();
        };
        let now = seconds(game, source, alpha);
        let looks = game.screen.looks.borrow();
        let showing = game.standing(&page).showing(alpha, Some(&looks));
        let eye = game.screen.view3d.map(|view| view.eye);
        let land = game.authority.state.level3d.land();
        let ground = |at: Vec3| Some(Num(land?.land().surface(at.x.0, at.z.0)?));
        let nearest = self.nearest(eye, ground);
        let mut before = std::mem::take(&mut self.trails);
        let mut found = Vec::new();
        for (entity, walks) in nearest {
            let shown = game.shown_model(showing, entity);
            let Some((shown, body)) =
                shown.and_then(|shown| Body::of(&shown, walks).map(|body| (shown, body)))
            else {
                continue;
            };
            let [x, y, z] = shown.pose.position;
            let mut trail = before.remove(&entity).unwrap_or_default();
            (trail.body, trail.walks) = (body, walks);
            trail.walk([x, y - under(&shown.model) * shown.scale[1], z], now);
            if !shown.hidden {
                let away = eye.map_or(0.0, |eye| between(trail.at, eye));
                trail.stretches(now, |walker, age| found.push((away + 6.0 * age, walker)));
            }
            self.trails.insert(entity, trail);
        }
        found.sort_by(|(a, _), (b, _)| a.total_cmp(b));
        found.truncate(STRETCHES);
        found.into_iter().map(|(_, walker)| walker).collect()
    }
}

impl Trail {
    /// Go on to where they are now.
    fn walk(&mut self, at: [f32; 3], now: f64) {
        let apart = |from: [f32; 3]| (at[0] - from[0]).hypot(at[2] - from[2]);
        // A rewind goes back in time, and somebody who was put elsewhere trod nothing on the way.
        let back = self.steps.back().is_some_and(|&(_, when)| when > now);
        if back || apart(self.at) > LEAP {
            self.steps.clear();
        }
        while self.steps.len() > 1 && self.steps[1].1 < now - RISES {
            self.steps.pop_front();
        }
        let (far, long) = STEP;
        let goes = |&(from, when): &([f32; 3], f64)| apart(from) >= far && now - when >= long;
        if self.steps.back().is_none_or(goes) {
            self.steps.push_back((at, now));
        }
        self.at = at;
    }

    /// Each stretch of the way and what they stand on, and how many seconds ago they left it.
    fn stretches(&self, now: f64, mut each: impl FnMut(Walker, f32)) {
        let mut press = |[(from, left), (to, right)]: [([f32; 3], f64); 2], age| {
            #[expect(clippy::cast_possible_truncation, reason = "a second or two")]
            let left = [left, right].map(|when| {
                let gone = ((now - when) / RISES).clamp(0.0, 1.0) as f32;
                1.0 - gone * gone * (3.0 - 2.0 * gone)
            });
            let walker = Walker {
                from: [from[0], from[2]],
                to: [to[0], to[2]],
                height: to[1],
                wide: self.body.wide,
                left,
            };
            each(walker, age);
        };
        let [x, y, z] = self.at;
        let [east, south] = self.body.long;
        let ends = [[x - east, y, z - south], [x + east, y, z + south]];
        press(ends.map(|end| (end, now)), 0.0);
        let ways = self.steps.iter().copied();
        for (from, to) in ways.clone().zip(ways.skip(1).chain([(self.at, now)])) {
            #[expect(clippy::cast_possible_truncation, reason = "a second or two")]
            let age = (now - to.1) as f32;
            press([from, to], age);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Game, Scene, vec3};

    #[test]
    fn the_grass_leans_in_the_wind_that_rules_read() {
        let sky = |scene: &mut Scene| scene.weather(Weather::storm().wind(vec3(11, 0, -7)));
        let mut game = Game::new("Gale").scene(sky).test().expect("a game");
        for _ in 0..500 {
            game.step().expect("a tick");
        }
        let weather = game.resource::<Weather>().expect("weather");
        let breeze = weather.breeze(1.0);
        let air = Air {
            wind: breeze.wind,
            travel: breeze.travel,
            seconds: 0.0,
            gusts: weather::gusts(),
        };
        for step in 0..1_000 {
            let at = vec3(step * 37 % 4_001 - 2_000, 5, step * 91 % 3_989 - 1_990);
            let [east, south] = air.wind.map(f64::from);
            let gust = air.gust([at.x, at.z].map(|axis| f64::from(axis.float())));
            let ruled = weather.wind_at(at);
            let apart = |axis: Num, own: f64| (f64::from(axis.float()) - own * gust).abs();
            let most = apart(ruled.x, east).max(apart(ruled.z, south));
            assert!(most < 0.01, "{most} m/s apart at {at:?}");
        }
    }

    /// The wind, its way and the grass that stands up again wait with the rules, and go on from there.
    #[test]
    fn a_blow_holds_the_grass_too() {
        #[derive(crate::Resource, Default)]
        struct Ran(u32);
        fn strike(mut ran: crate::ResMut<'_, Ran>, mut stop: crate::HitStop<'_>) {
            ran.0 += 1;
            if ran.0 == 20 {
                stop.hold(crate::seconds(0.1));
            }
        }
        for windy in [true, false] {
            let mut game = Game::new("Gale")
                .resource(Ran::default())
                .scene(move |scene: &mut Scene| {
                    if windy {
                        scene.weather(Weather::storm().wind(vec3(11, 0, -7)));
                    }
                    scene.rules(strike);
                })
                .test()
                .expect("a game");
            let mut seen: Option<(u32, Air)> = None;
            let mut held = 0;
            for tick in 1..=30 {
                let before = game.resource::<Ran>().expect("a count").0;
                game.step().expect("a tick");
                let ran = game.resource::<Ran>().expect("a count").0;
                let source = SourceTick {
                    epoch: 0,
                    tick,
                    timeline: 0,
                };
                for alpha in [0.0, 0.5, 1.0] {
                    let now = air(&game, source, alpha);
                    if let Some((_, last)) = seen {
                        let far = now.travel[0] - last.travel[0];
                        let time = now.seconds - last.seconds;
                        let most = if ran == before { 0.0 } else { 0.51 / 60.0 };
                        assert!((-1e-9..=most + 1e-9).contains(&time), "{time} s in {tick}");
                        assert!(
                            (-1e-9..=most * 11.0 + 1e-9).contains(&far),
                            "{far} m in {tick}"
                        );
                    }
                    seen = Some((ran, now));
                }
                held += u32::from(ran == before);
            }
            assert_eq!(held, 6);
        }
    }

    /// The stretches of a trail: what they stand on, and their way with the oldest first.
    fn stretches(trail: &Trail, now: f64) -> (Walker, Vec<Walker>) {
        let mut found = Vec::new();
        trail.stretches(now, |walker, _| found.push(walker));
        let here = found.remove(0);
        (here, found)
    }

    #[test]
    fn trodden_grass_stands_up_again_behind_a_walker() {
        let mut trail = Trail::default();
        for tick in 0..240_u8 {
            let now = f64::from(tick) / 60.0;
            trail.walk([f32::from(tick) * 0.05, 0.0, 0.0], now);
        }
        let last = f64::from(239_u8) / 60.0;
        let (here, way) = stretches(&trail, last);
        assert!((here.from[0] - 11.95).abs() < 1e-3 && here.left[1] > 0.99);
        // Three metres a second for a little under two seconds, by fifths of one.
        assert!((8..=11).contains(&way.len()), "{}", way.len());
        let end = way.last().expect("one");
        assert!((end.to[0] - 11.95).abs() < 1e-3 && end.left[1] > 0.99);
        assert!(way[0].left[0] < 0.05, "{:?}", way[0]);
        assert!(way.iter().all(|walker| walker.left[0] < walker.left[1]));
        // One begins where the one before it ends, with as much left.
        let of = |walker: &Walker, at: [f32; 2], left: f32| [at[0], walker.height, left];
        for pair in way.windows(2) {
            let [ends, begins] = [
                of(&pair[0], pair[0].to, pair[0].left[1]),
                of(&pair[1], pair[1].from, pair[1].left[0]),
            ];
            assert_eq!(ends.map(f32::to_bits), begins.map(f32::to_bits));
        }

        // Somebody who stands still keeps down only what is under them.
        for tick in 0..240_u8 {
            trail.walk([11.95, 0.0, 0.0], last + f64::from(tick) / 60.0);
        }
        let (here, way) = stretches(&trail, last + 4.0);
        assert!(here.left[0] > 0.99);
        let gone =
            |walker: &Walker| walker.left[0] < 0.01 && walker.to[0] - walker.from[0] < STEP.0;
        assert!(way.iter().all(gone), "{way:?}");
    }

    #[test]
    fn nobody_treads_the_way_of_a_jump_or_of_a_rewind() {
        let mut trail = Trail::default();
        trail.walk([0.0; 3], 1.0);
        trail.walk([0.5, 0.0, 0.0], 1.3);
        assert_eq!(stretches(&trail, 1.3).1.len(), 2);
        trail.walk([90.0, 0.0, 0.0], 1.4);
        assert_eq!(stretches(&trail, 1.4).1.len(), 1);
        trail.walk([90.4, 0.0, 0.0], 0.4);
        assert_eq!(stretches(&trail, 0.4).1.len(), 1);
    }

    /// What a model presses aside where it stands and is not turned.
    fn body(model: &Model, walks: bool) -> Option<Body> {
        let stall = |scene: &mut Scene| {
            scene.camera(crate::Camera3d::default());
        };
        let mut game = Game::new("Stall").scene(stall).test().expect("a game");
        let one = game.spawn((Transform3d::ORIGIN, *model)).expect("one");
        game.step().expect("a tick");
        let page = game.runtime.latest().expect("a page");
        let shown = game.shown_model(game.standing(&page).showing(1.0, None), one);
        Body::of(&shown.expect("a model"), walks)
    }

    #[test]
    fn a_model_parts_the_grass_as_wide_and_as_long_as_it_is() {
        let man = body(&Model::capsule(0.35, 1.8).standing(), true).expect("a man");
        assert_eq!((man.wide, man.long), (0.5, [0.0; 2]));
        // Half a metre at the least, for all that a file says of arms.
        let file = |x, y, z| Model::new(crate::ModelAsset::new("it", [0.0; 3], [x, y, z]));
        let arms = body(&file(1.7, 1.8, 0.3), true).expect("a man");
        assert_eq!((arms.wide, arms.long), (0.4, [0.0; 2]));
        let car = body(&file(1.8, 1.4, 4.4), true).expect("a car");
        assert!((car.wide - 0.9).abs() < 1e-5 && (car.long[1] - 1.3).abs() < 1e-5);
        // A house that never moved parts none, or its middle would lie in a crater.
        assert_eq!(body(&Model::cuboid(8, 3, 8), false), None);
        assert!(body(&Model::cuboid(1, 1, 1), false).is_some());
    }
}
