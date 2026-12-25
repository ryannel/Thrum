//! Somebody falls, lies still, gets up and walks on, and no picture between any two of those jumps.
use thrum::{TestGame, prelude::*};

use super::{
    Walk, Walker,
    rules::{Trip, hall},
    with_people,
};

/// The limbs of the third-person template's person, as its catalog has them.
pub(super) const LIMBS: &[[f32; 9]] = &[
    [
        0.0, 0.0, -0.054, 0.9115, 0.004, 0.054, 0.9115, 0.004, 0.1296,
    ],
    [1.0, 0.0, 0.0, 1.0315, 0.009, 0.0, 1.2015, 0.009, 0.1271],
    [2.0, 1.0, 0.0, 1.2015, 0.009, 0.0, 1.4365, 0.0058, 0.1519],
    [
        3.0, 2.0, 0.0, 1.4365, 0.0058, 0.0004, 1.6557, -0.0223, 0.1102,
    ],
    [
        4.0, 2.0, -0.175, 1.3566, 0.0086, -0.2104, 1.1044, 0.0219, 0.0504,
    ],
    [
        5.0, 4.0, -0.2104, 1.1044, 0.0219, -0.2243, 0.8073, -0.0476, 0.0415,
    ],
    [
        4.0, 2.0, 0.175, 1.3566, 0.0086, 0.2104, 1.1044, 0.0219, 0.0504,
    ],
    [
        5.0, 6.0, 0.2104, 1.1044, 0.0219, 0.2243, 0.8073, -0.0476, 0.0415,
    ],
    [
        6.0, 0.0, -0.09, 0.9115, 0.004, -0.0985, 0.4934, -0.0355, 0.126,
    ],
    [
        7.0, 8.0, -0.0985, 0.4934, -0.0355, -0.095, 0.085, 0.0, 0.061,
    ],
    [
        6.0, 0.0, 0.09, 0.9115, 0.004, 0.0985, 0.4934, -0.0355, 0.126,
    ],
    [7.0, 10.0, 0.0985, 0.4934, -0.0355, 0.095, 0.085, 0.0, 0.061],
];

const STILL: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const HEAD: Socket = Socket::new("person", "HEAD", [0.0, 1.55, -0.06], STILL);
const HAND: Socket = Socket::new("person", "RIGHT_HAND", [0.25, 0.75, -0.03], STILL);

struct Hall {
    game: TestGame,
    hero: Entity,
    parts: [Entity; 2],
}

type Place = [f32; 3];

fn apart(a: Place, b: Place) -> f32 {
    let squares = a.iter().zip(b).map(|(a, b)| (a - b) * (a - b));
    squares.sum::<f32>().sqrt()
}

/// How the head and a hand went from picture to picture.
#[derive(Debug)]
struct Went {
    ticks: u32,
    /// The fastest, in metres a second, and the most that changed by.
    fastest: f32,
    jerk: f32,
}

impl Hall {
    fn new() -> Result<Self> {
        let rules = with_people(super::module(), "crate::figures::rules");
        let mut game = Game::new("Hall").add(rules).scene(hall).test()?;
        let hero = game.single::<With<Walker>>()?;
        let parts = [HEAD, HAND].map(|socket| {
            let shown = Model::sphere(0.01).material(Color::RED);
            game.spawn((socket.place(), socket, shown)).expect("a part")
        });
        game.run(move |mut entities: Entities<'_>| {
            for (part, socket) in parts.into_iter().zip([HEAD, HAND]) {
                entities.attach(part).to(hero).keep_local(socket.place());
            }
        })?;
        Ok(Self { game, hero, parts })
    }

    fn body(&mut self) -> Result<Ragdoll> {
        self.game.get::<Ragdoll>(self.hero)
    }

    fn places(&mut self) -> [Place; 2] {
        self.parts.map(|part| {
            let pose = self.game.screen().model_pose(part);
            pose.expect("it is drawn").position
        })
    }

    /// How high the higher foot is. The hall's floor is at zero.
    fn feet(&mut self) -> f32 {
        let look = self.game.screen().figure(self.hero).expect("it is drawn");
        look.feet
            .iter()
            .map(|foot| foot.place[1])
            .fold(0.0, f32::max)
    }

    /// Go on until `done`, two pictures a tick.
    fn go(&mut self, stick: Vec2, most: u32, done: impl Fn(&Ragdoll) -> bool) -> Result<Went> {
        let (mut fastest, mut jerk) = (0.0_f32, 0.0_f32);
        let mut last = self.places();
        let mut went = [None; 2];
        for tick in 0..most {
            if done(&self.body()?) {
                return Ok(Went {
                    ticks: tick,
                    fastest,
                    jerk,
                });
            }
            self.game.steer(Walk::GO, stick);
            self.game.step()?;
            for _ in 0..2 {
                self.game.screen().advance(seconds(1.0 / 120.0))?;
                let now = self.places();
                for part in 0..2 {
                    let way: Place =
                        std::array::from_fn(|axis| (now[part][axis] - last[part][axis]) * 120.0);
                    fastest = fastest.max(apart(way, [0.0; 3]));
                    if let Some(before) = went[part].replace(way) {
                        jerk = jerk.max(apart(way, before));
                    }
                }
                last = now;
            }
        }
        Ok(Went {
            ticks: most,
            fastest,
            jerk,
        })
    }
}

/// Strike whoever it is from behind, as it goes north.
fn strike(hall: &mut Hall) -> Result {
    let push = Some(vec3(0, 0, -70));
    hall.game.set(hall.hero, Trip { push, rise: false })
}

#[test]
fn a_walker_hit_from_behind_falls_lies_still_gets_up_and_walks_on() -> Result {
    let mut hall = Hall::new()?;
    let hero = hall.hero;
    let north = vec2(0, num(0.3));
    hall.game.step()?;
    hall.game.screen().picture(true)?;
    hall.go(north, 60, |_| false)?;
    let from = hall.game.get::<Transform3d>(hero)?.position;
    strike(&mut hall)?;
    // Nothing goes faster than what drops from a standing head, and the blow and the ground change
    // how fast a head goes and nothing else does.
    let falls = hall.go(north, 400, Ragdoll::is_still)?;
    assert!(
        falls.ticks < 300 && falls.fastest < 8.0 && falls.jerk < 6.0,
        "{falls:?}"
    );
    let lies = hall.game.get::<Transform3d>(hero)?.position;
    // It went on the way it walked, and its entity is on the ground under it.
    assert!(
        lies.z < from.z && (lies - from).length() < 2,
        "{from:?} {lies:?}"
    );
    let [head, _] = hall.places();
    assert!(
        head[1] - lies.y.f32() < 0.6 && head[2] < lies.z.f32() - 0.3,
        "{head:?} {lies:?}"
    );
    let still = hall.go(north, 30, |_| false)?;
    assert!(still.fastest < 1e-3, "{still:?}");
    hall.game.set(
        hero,
        Trip {
            push: None,
            rise: true,
        },
    )?;
    let rises = hall.go(Vec2::ZERO, 400, Ragdoll::is_up)?;
    assert!(rises.fastest < 4.5 && rises.jerk < 1.5, "{rises:?}");
    assert!((142..=146).contains(&rises.ticks), "{rises:?}");
    let stood = hall.game.get::<Transform3d>(hero)?.position;
    assert!(hall.places()[0][1] - stood.y.f32() > 1.4);
    let on = hall.go(north, 60, |_| false)?;
    assert!(on.fastest < 4.5, "{on:?}");
    assert!(hall.game.get::<Transform3d>(hero)?.position.z < stood.z - 1);
    Ok(())
}

/// Struck from the side it lies across the way it went, and stands up another way. It gathers itself
/// on the ground, and does not swing round over it.
#[test]
fn one_who_lies_across_gets_up_from_the_ground() -> Result {
    let mut hall = Hall::new()?;
    let hero = hall.hero;
    hall.game.step()?;
    hall.game.screen().picture(true)?;
    let push = Some(vec3(90, 0, 10));
    hall.game.set(hero, Trip { push, rise: false })?;
    hall.go(Vec2::ZERO, 400, Ragdoll::is_still)?;
    let turn = |hall: &mut Hall| -> Result<Num> {
        let ahead = hall.game.get::<Transform3d>(hero)?.rotation.forward();
        Ok(ahead.dot(vec3(0, 0, -1)))
    };
    assert!(turn(&mut hall)? > num(0.9), "{:?}", turn(&mut hall)?);
    let lay = hall.feet();
    hall.game.set(
        hero,
        Trip {
            push: None,
            rise: true,
        },
    )?;
    for part in 0..10 {
        let begins = hall.go(Vec2::ZERO, 4, |_| false)?;
        assert!(
            begins.fastest < 3.0 && begins.jerk < 0.6,
            "{part}: {begins:?}"
        );
        let feet = hall.feet();
        assert!(feet < lay + 0.03, "{part}: {feet}, and lay at {lay}");
    }
    assert!(turn(&mut hall)? < num(0.5), "{:?}", turn(&mut hall)?);
    Ok(())
}

#[test]
fn a_fall_is_the_same_again_and_whatever_is_drawn_of_it() -> Result {
    let fall = |pictures: bool| -> Result<Vec<u64>> {
        let mut hall = Hall::new()?;
        strike(&mut hall)?;
        let mut digests = Vec::new();
        for tick in 0..120 {
            hall.game.step()?;
            if pictures {
                hall.game.screen().picture(true)?;
            }
            digests.push(hall.game.digest());
            if tick == 59 && pictures {
                hall.game.rewind(30)?;
                assert_eq!(hall.game.digest(), digests[29]);
                for was in &digests[30..] {
                    hall.game.step()?;
                    assert_eq!(hall.game.digest(), *was);
                }
            }
        }
        Ok(digests)
    };
    assert_eq!(fall(false)?, fall(true)?);
    Ok(())
}

#[test]
fn the_limbs_are_those_of_the_template() {
    let art = include_str!("../../templates/3d/src/art.rs");
    let bare = |text: &str| text.replace(char::is_whitespace, "").replace(",]", "]");
    let rows: Vec<String> = LIMBS.iter().map(|row| bare(&format!("{row:?}"))).collect();
    assert!(bare(art).contains(&rows.join(",")), "{rows:?}");
}
