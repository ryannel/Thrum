//! What the grass of a scene's ground is told: how it looks, what blows over it and who has walked
//! through it.
use std::collections::{BTreeMap, VecDeque};

use thrum_land_gpu::{Air, GrassLook, Walker};
use thrum_render::extract::SourceTick;

use crate::{
    Entity, Model, Weather,
    frame::model::Solid,
    game::TestGame,
    level3d::{Grown, SoilAsset},
    weather,
};

/// The green of meadow grass, which a soil with no green of its own has too.
const GREEN: [f32; 3] = [0.115, 0.168, 0.037];
/// The wind of a scene with no weather, in metres a second along x and z: hardly any.
const STILL: [f32; 2] = [1.1, 0.5];
/// Seconds in which trodden grass stands up again.
const RISES: f64 = 1.8;
/// Metres between two of the places that somebody is remembered at.
const STEP: f32 = 0.3;
/// Farther than this in one picture nobody walks.
const LEAP: f32 = 4.0;
/// Walkers that are followed, those that moved last.
const FOLLOWED: usize = 64;
/// Stretches of their ways that one picture's grass can part round.
const STRETCHES: usize = 32;
/// Farther from the eye than this no grass is seen to part.
const SEEN: f32 = 70.0;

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

/// The air over the grass in a picture, by the scene's weather.
pub(super) fn air(game: &TestGame, source: SourceTick, alpha: f32) -> Air {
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

/// Somebody who moved, and where they were in the last seconds.
#[derive(Clone, Debug)]
struct Trail {
    /// How far to either side of them grass is pressed aside, in metres.
    wide: f32,
    /// How far their feet are under their place.
    foot: f32,
    /// When they last moved, by the count of such moves.
    moved: u64,
    /// Where they were, and when: the oldest first.
    steps: VecDeque<([f32; 3], f64)>,
    /// Where they are.
    at: [f32; 3],
}

/// Who has walked where.
#[derive(Clone, Debug, Default)]
pub(super) struct Trodden {
    trails: BTreeMap<Entity, Trail>,
    moves: u64,
}

impl Trodden {
    /// Follow somebody who moved in this tick.
    pub(super) fn note(&mut self, entity: Entity, model: &Model) {
        self.moves += 1;
        let size = model.size.f32();
        // An asset's box holds its arms and its bags, and its size may be told by its file.
        let (wide, foot) = match model.solid {
            Solid::Asset(_) => (0.5, 0.0),
            _ if model.standing => (0.5 * size[0].max(size[2]) + 0.15, 0.0),
            _ => (0.5 * size[0].max(size[2]) + 0.15, 0.5 * size[1]),
        };
        let trail = self.trails.entry(entity).or_insert_with(|| Trail {
            wide,
            foot,
            moved: 0,
            steps: VecDeque::new(),
            at: [0.0; 3],
        });
        (trail.wide, trail.foot) = (wide.clamp(0.15, 3.0), foot);
        trail.moved = self.moves;
        if self.trails.len() > FOLLOWED {
            let oldest = self.trails.iter().min_by_key(|(_, trail)| trail.moved);
            if let Some(entity) = oldest.map(|(entity, _)| *entity) {
                self.trails.remove(&entity);
            }
        }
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
        let mut found = Vec::new();
        self.trails.retain(|&entity, trail| {
            let Some(shown) = game.shown_model(showing, entity) else {
                return false;
            };
            let [x, y, z] = shown.pose.position;
            trail.walk([x, y - trail.foot, z], now);
            let away = eye.map_or(0.0, |eye| (x - eye[0]).hypot(z - eye[2]));
            if away < SEEN && !shown.hidden {
                trail.stretches(now, |walker, age| found.push((away + 6.0 * age, walker)));
            }
            true
        });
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
        let broken = |&(from, when): &([f32; 3], f64)| when > now || apart(from) > LEAP;
        if self.steps.back().is_some_and(broken) {
            self.steps.clear();
        }
        while self.steps.len() > 1 && self.steps[1].1 < now - RISES {
            self.steps.pop_front();
        }
        if self
            .steps
            .back()
            .is_none_or(|&(from, _)| apart(from) >= STEP)
        {
            self.steps.push_back((at, now));
        }
        self.at = at;
    }

    /// Each stretch of the way, and how many seconds ago they left it.
    fn stretches(&self, now: f64, mut each: impl FnMut(Walker, f32)) {
        let ends = self.steps.iter().copied().skip(1).chain([(self.at, now)]);
        for (&(from, _), (to, when)) in self.steps.iter().zip(ends) {
            #[expect(clippy::cast_possible_truncation, reason = "a second or two")]
            let age = (now - when) as f32;
            #[expect(clippy::cast_possible_truncation, reason = "a second or two")]
            let gone = (age / RISES as f32).clamp(0.0, 1.0);
            let walker = Walker {
                from: [from[0], from[2]],
                to: [to[0], to[2]],
                height: to[1],
                wide: self.wide,
                left: 1.0 - gone * gone * (3.0 - 2.0 * gone),
                padding: 0.0,
            };
            each(walker, age);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Game, Num, Scene, vec3};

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

    fn trail() -> Trail {
        Trail {
            wide: 0.4,
            foot: 0.0,
            moved: 0,
            steps: VecDeque::new(),
            at: [0.0; 3],
        }
    }

    fn stretches(trail: &Trail, now: f64) -> Vec<Walker> {
        let mut found = Vec::new();
        trail.stretches(now, |walker, _| found.push(walker));
        found
    }

    #[test]
    fn trodden_grass_stands_up_again_behind_a_walker() {
        let mut trail = trail();
        for tick in 0..240_u8 {
            let now = f64::from(tick) / 60.0;
            trail.walk([f32::from(tick) * 0.05, 0.0, 0.0], now);
        }
        let last = f64::from(239_u8) / 60.0;
        let found = stretches(&trail, last);
        // Three metres a second for a little under two seconds.
        assert!((15..=22).contains(&found.len()), "{}", found.len());
        let here = found.last().expect("one");
        assert!((here.to[0] - 11.95).abs() < 1e-3 && here.left > 0.99);
        assert!(found[0].left < 0.05, "{:?}", found[0]);
        assert!(found.windows(2).all(|pair| pair[0].left <= pair[1].left));
        let joined =
            |pair: &[Walker]| pair[0].to.map(f32::to_bits) == pair[1].from.map(f32::to_bits);
        assert!(found.windows(2).all(joined));

        // Somebody who stands still keeps down only what is under them.
        for tick in 0..240_u8 {
            trail.walk([11.95, 0.0, 0.0], last + f64::from(tick) / 60.0);
        }
        let stood = stretches(&trail, last + 4.0);
        assert_eq!(stood.len(), 1);
        assert!(stood[0].left > 0.99);
    }

    #[test]
    fn nobody_treads_the_way_of_a_jump_or_of_a_rewind() {
        let mut trail = trail();
        trail.walk([0.0; 3], 1.0);
        trail.walk([0.5, 0.0, 0.0], 1.1);
        assert_eq!(stretches(&trail, 1.1).len(), 2);
        trail.walk([90.0, 0.0, 0.0], 1.2);
        assert_eq!(stretches(&trail, 1.2).len(), 1);
        trail.walk([90.4, 0.0, 0.0], 0.4);
        assert_eq!(stretches(&trail, 0.4).len(), 1);
    }
}
