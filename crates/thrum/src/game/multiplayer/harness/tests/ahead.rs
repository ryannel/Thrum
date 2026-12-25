//! A whole small world played ahead of its host: what a hand does shows at once, whatever it does.
use super::super::{Link, Peer, TestMatch};
use crate::game::multiplayer::tests::fixture_game;
use crate::{TestGame, prelude::*};
use thrum_network::session::PredictionEvent;

#[derive(Actions)]
struct Hand {
    #[bind(Keys::WASD, Keys::ARROWS)]
    drive: Stick,
    #[bind(Key::Space)]
    throw: Button,
    #[bind(Key::E)]
    kick: Button,
}

#[derive(Component)]
struct Ball;

#[derive(Component)]
struct Thrown;

#[derive(Event)]
struct Threw {
    by: Player,
    at: Vec3,
}

/// What a screen heard of: as it happened there, and as the host confirmed it.
#[derive(Default)]
struct Heard {
    threw: [usize; 2],
    bumps: [usize; 2],
}

const GROUND: Layer = Layer::new("ground");

/// Two cars 6 m apart that face each other, with a ball before each.
fn yard(mut entities: Entities<'_>) {
    for z in [0, 20, 40, 60] {
        entities.spawn((
            Transform3d::at(2, 0.4, z),
            Body3d::dynamic().mass(0.5),
            Collider3d::sphere(0.4),
            Ball,
        ));
    }
}

fn car(joined: Joined) -> impl Spawn {
    let seat = joined.player.index();
    (
        Transform3d::at(0, 0.5, i32::try_from(seat).unwrap() * 20),
        Body3d::dynamic().mass(10).upright(),
        Collider3d::cuboid(1, 1, 2),
    )
}

/// Drives through a body, kicks another body and makes a new one: all that a rule for a character alone cannot.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    clippy::type_complexity,
    reason = "rule parameters"
)]
fn play(
    at: &Transform3d,
    body: &mut Body3d,
    player: &Player,
    hand: &Hand,
    mut balls: Query<'_, (&Transform3d, &mut Body3d), (With<Ball>, Without<Player>)>,
    mut entities: Entities<'_>,
    mut threw: Emit<'_, Threw>,
) {
    body.push(vec3(hand.drive.x, 0, -hand.drive.y) * 120);
    if hand.kick.pressed {
        for (ball, body) in &mut balls {
            if (ball.position - at.position).length() < 3 {
                body.impulse(vec3(3, 1, 0));
            }
        }
    }
    if hand.throw.pressed {
        let from = at.position + vec3(0, 1.4, 0);
        entities.spawn((
            Transform3d::at(from.x, from.y, from.z),
            Body3d::dynamic().mass(1).moving(vec3(6, 3, 0)),
            Collider3d::cuboid(0.4, 0.4, 0.4),
            Thrown,
        ));
        threw.send(Threw {
            by: *player,
            at: from,
        });
    }
}

#[expect(clippy::needless_pass_by_value, reason = "frame parameters")]
fn hear(
    threw: Events<'_, Threw>,
    contacts: Events<'_, Contact3d>,
    cars: Query<'_, Entity, With<Player>>,
    mut heard: Screen<'_, Heard>,
    mut ui: Ui<'_>,
) {
    let cars: Vec<Entity> = cars.iter().collect();
    let crash = |contact: &&Contact3d| {
        contact.kind == ContactKind::Began && cars.iter().all(|&car| contact.involves(car))
    };
    heard.threw[0] += threw.read().len();
    heard.threw[1] += threw.confirmed().len();
    if cars.len() == 2 {
        heard.bumps[0] += contacts.read().filter(crash).count();
        heard.bumps[1] += contacts.confirmed().filter(crash).count();
    }
    ui.text(format!("threw {:?} crashes {:?}", heard.threw, heard.bumps));
}

fn heard(game: &mut TestGame) -> String {
    let texts = game.screen().texts();
    let line = texts.iter().find(|line| line.text.starts_with("threw"));
    line.expect("what this screen heard").text.clone()
}

fn game() -> Game {
    Game::new("Yard")
        .max_entities(64)
        .component::<Thrown>()
        .multiplayer(Multiplayer::players(1..=4))
        .scene(|scene: &mut Scene| {
            scene.ground(Ground::flat().on(GROUND));
            scene.on_enter(yard);
            scene.players().spawn(car).control(play);
            scene.rules(physics3d::step);
            scene.each_frame(hear);
        })
}

/// 100 ms there and back, shaken by 30 ms, with one datagram in twenty lost.
fn rough() -> Link {
    Link::delayed(seconds(0.05))
        .shaken(seconds(0.03))
        .losing(0.05)
}

fn table(link: Link) -> Result<(TestMatch, Peer)> {
    let mut table = TestMatch::new(|| fixture_game(game()))?;
    table.step_for(seconds(0.2))?;
    let peer = table.join(link)?;
    table.step_for(seconds(2))?;
    table.peer(peer).screen().picture(true)?;
    Ok((table, peer))
}

/// How many pictures after the key something on the guest's screen passes, or `None` in the first thirty.
fn pictures(
    table: &mut TestMatch,
    peer: Peer,
    mut passes: impl FnMut(&mut TestGame) -> Result<bool>,
) -> Result<Option<u32>> {
    for picture in 1..=30 {
        table.pulse()?;
        let game = table.peer(peer);
        game.screen().picture(true)?;
        if passes(game)? {
            return Ok(Some(picture));
        }
    }
    Ok(None)
}

#[test]
fn a_car_a_kicked_ball_and_a_thrown_box_answer_within_two_pictures_over_a_rough_line() -> Result {
    let (mut table, peer) = table(rough())?;
    let car = table.peer(peer).my_character()?;
    let at = table.peer(peer).shown::<Pose3d>(car)?.position[0];
    table.peer(peer).steer(Hand::DRIVE, vec2(-1, 0));
    let drives = pictures(&mut table, peer, |game| {
        Ok(game.shown::<Pose3d>(car)?.position[0] < at - 0.001)
    })?;
    table.peer(peer).steer(Hand::DRIVE, Vec2::ZERO);

    let ball = table
        .peer(peer)
        .run(|balls: Query<'_, (Entity, &Transform3d), With<Ball>>| {
            balls.iter().find(|(_, at)| at.position.z == 20).unwrap().0
        })?;
    let lies = table.peer(peer).shown::<Pose3d>(ball)?.position[0];
    table.peer(peer).press(Hand::KICK);
    let kicks = pictures(&mut table, peer, |game| {
        Ok(game.shown::<Pose3d>(ball)?.position[0] > lies + 0.01)
    })?;

    table.peer(peer).press(Hand::THROW);
    let throws = pictures(&mut table, peer, |game| {
        let thrown = game.run(|thrown: Query<'_, Entity, With<Thrown>>| thrown.iter().next())?;
        Ok(thrown.is_some_and(|thrown| game.shown::<Pose3d>(thrown).is_ok()))
    })?;
    println!("pictures from the key: car {drives:?}, ball {kicks:?}, thrown box {throws:?}");
    for answer in [drives, kicks, throws] {
        assert!(answer.is_some_and(|pictures| pictures <= 2), "{answer:?}");
    }

    // The host saw the same, and each screen heard the throw once.
    table.step_for(seconds(1))?;
    assert!(table.digests_agree());
    let game = table.peer(peer);
    game.screen().picture(true)?;
    assert_eq!(heard(game), "threw [1, 1] crashes [0, 0]");
    Ok(())
}

/// A host and a guest push their cars into each other. Neither sees any car jump, and the guest hears each crash that
/// the host has, once.
#[test]
fn two_cars_that_touch_are_smooth_on_both_screens_and_each_crash_is_heard_once() -> Result {
    let (mut table, peer) = table(rough())?;
    let ahead = table.peers[peer.0].replica.played_ahead();
    assert!(ahead.is_some_and(|ahead| ahead.world));
    let cars = [
        table.host().my_character()?,
        table.peer(peer).my_character()?,
    ];
    let mut last = [[Vec3::ZERO; 2]; 2];
    let mut speeds = [[Vec3::ZERO; 2]; 2];
    let (mut changes, mut replays, mut gap) = ([0.0_f32; 2], 0, 0.0_f32);
    for tick in 0..300 {
        // They stand 20 m apart, go at each other, back off and go again.
        let on = if tick % 130 < 95 { 1 } else { -1 };
        table.host().steer(Hand::DRIVE, vec2(0, -on));
        table.peer(peer).steer(Hand::DRIVE, vec2(0, on));
        table.pulse()?;
        replays += table.peers[peer.0]
            .observations
            .iter()
            .filter(|event| matches!(event, PredictionEvent::Replayed { .. }))
            .count();
        for screen in 0..2 {
            let game = if screen == 0 {
                table.host()
            } else {
                table.peer(peer)
            };
            game.screen().picture(true)?;
            for (car, &entity) in cars.iter().enumerate() {
                let at = game.shown::<Pose3d>(entity)?.position.map(Num::from);
                let at = vec3(at[0], at[1], at[2]);
                let speed = (at - last[screen][car]) * 60;
                if tick > 1 {
                    let change = (speed - speeds[screen][car]).length().float();
                    changes[screen] = changes[screen].max(change);
                }
                last[screen][car] = at;
                speeds[screen][car] = speed;
            }
        }
        gap = gap.max((last[0][0] - last[1][0]).length().float());
    }
    table.step_for(seconds(1))?;
    assert!(table.digests_agree());
    let mut heard: Vec<String> = Vec::new();
    for screen in 0..2 {
        let game = if screen == 0 {
            table.host()
        } else {
            table.peer(peer)
        };
        game.screen().picture(true)?;
        heard.push(self::heard(game));
    }
    // What was put right is over, and the guest sees every car where it is.
    for car in cars {
        let host = table.host().shown::<Pose3d>(car)?.position;
        let guest = table.peer(peer).shown::<Pose3d>(car)?.position;
        assert_eq!(
            host.map(|at| (at * 100.0).round()),
            guest.map(|at| (at * 100.0).round())
        );
    }
    println!(
        "Two cars: {replays} replays; the most a speed changed from one picture to the next: {changes:?} m/s; the host's car {gap:.2} m from where the guest has it at most; heard {heard:?}"
    );
    // A stick that is held is no news. Only a turn of the other's, and a crash that comes of one, is guessed wrong.
    assert!((1..=12).contains(&replays), "{replays}");
    // The crash itself is the greatest change, and what puts a wrong guess right adds little to it.
    assert!(changes[1] < changes[0] * 1.3, "{changes:?}");
    assert_eq!(heard[0], "threw [0, 0] crashes [3, 3]");
    assert_eq!(heard[0], heard[1]);
    Ok(())
}

#[derive(Component)]
struct Hammer;

/// The hammer reached the anvil.
#[derive(Event)]
struct Struck;

/// How high a picture has the hammer, and how many blows and throws it has heard.
#[derive(Default)]
struct Seen(f32, usize, usize);

/// Let go it falls by one in each tick, and lands in the fourth.
#[expect(clippy::needless_pass_by_value, reason = "rule parameters")]
fn swing(
    hands: Inputs<'_, Hand>,
    mut hammers: Query<'_, &mut Transform2d, With<Hammer>>,
    mut threw: Emit<'_, Threw>,
    mut struck: Emit<'_, Struck>,
) {
    for at in &mut hammers {
        if let Some((by, _)) = hands.iter().find(|(_, hand)| hand.throw.pressed) {
            at.position.y = num(4.0);
            threw.send(Threw { by, at: Vec3::ZERO });
        } else if at.position.y > 0 {
            at.position.y -= 1;
            if at.position.y == 0 {
                struck.send(Struck);
            }
        }
    }
}

#[expect(clippy::needless_pass_by_value, reason = "frame parameters")]
fn watch(
    hammers: Query<'_, &Pose2d, With<Hammer>>,
    struck: Events<'_, Struck>,
    threw: Events<'_, Threw>,
    mut seen: Screen<'_, Seen>,
    mut ui: Ui<'_>,
) {
    seen.0 = hammers.iter().next().map_or(-1.0, |at| at.position[1]);
    seen.1 += struck.read().len();
    seen.2 += threw.read().len();
    ui.text(format!("{} {} {}", seen.0, seen.1, seen.2));
}

fn anvil(mut entities: Entities<'_>) {
    entities.spawn((Transform2d::ORIGIN, Hammer));
}

fn forge() -> Game {
    Game::new("Forge")
        .multiplayer(Multiplayer::players(1..=2))
        .scene(|scene: &mut Scene| {
            scene.on_enter(anvil);
            scene.rules(swing);
            scene.each_frame(watch);
        })
}

/// The guest's own press is told of at once, and the blow that comes of it in the picture that lands it.
#[test]
fn a_blow_that_is_guessed_is_heard_where_the_picture_has_it() -> Result {
    for delay in [0.05, 0.043, 0.037] {
        let mut table = TestMatch::new(|| fixture_game(forge()))?;
        let peer = table.join(Link::delayed(seconds(delay)))?;
        table.step_for(seconds(2))?;
        table.peer(peer).press(Hand::THROW);
        let mut seen = Vec::new();
        for _ in 0..12 {
            table.pulse()?;
            let game = table.peer(peer);
            game.screen().picture(true)?;
            let line = game.screen().texts()[0].text.clone();
            let said: Vec<f32> = line.split(' ').map(|word| word.parse().unwrap()).collect();
            seen.push((said[0], said[1], said[2]));
        }
        let blow = seen.iter().position(|&(_, blows, _)| blows > 0.0).unwrap();
        let throw = seen.iter().position(|&(.., throws)| throws > 0.0).unwrap();
        assert!(throw < 2 && blow > throw, "{seen:?}");
        assert!(seen[blow].0.abs() < 0.03, "{seen:?}");
        assert!(seen[blow - 1].0 > 0.0, "{seen:?}");
        assert_eq!((seen[11].1, seen[11].2), (1.0, 1.0), "{seen:?}");
    }
    Ok(())
}

#[derive(crate::Scene, Default)]
struct Shift;

#[derive(crate::Scene, Default)]
struct Rest;

#[derive(Resource, Default)]
struct Worked(bool);

/// The shift ends in the tick after a throw.
#[expect(clippy::needless_pass_by_value, reason = "rule parameters")]
fn work(
    hands: Inputs<'_, Hand>,
    mut worked: ResMut<'_, Worked>,
    mut threw: Emit<'_, Threw>,
    mut struck: Emit<'_, Struck>,
    mut scenes: Scenes<'_>,
) {
    if worked.0 {
        worked.0 = false;
        scenes.go_to(Rest);
    } else if let Some((by, _)) = hands.iter().find(|(_, hand)| hand.throw.pressed) {
        worked.0 = true;
        threw.send(Threw { by, at: Vec3::ZERO });
    }
    if worked.0 {
        struck.send(Struck);
    }
}

#[derive(Default)]
struct Last([usize; 4]);

#[expect(clippy::needless_pass_by_value, reason = "frame parameters")]
fn count(
    threw: Events<'_, Threw>,
    struck: Events<'_, Struck>,
    mut last: Screen<'_, Last>,
    mut ui: Ui<'_>,
) {
    let now = [
        threw.read().len(),
        threw.confirmed().len(),
        struck.read().len(),
        struck.confirmed().len(),
    ];
    for (all, now) in last.0.iter_mut().zip(now) {
        *all += now;
    }
    ui.text(format!("shift {:?}", last.0));
}

#[expect(clippy::needless_pass_by_value, reason = "frame parameters")]
fn after(last: Screen<'_, Last>, mut ui: Ui<'_>) {
    ui.text(format!("rest {:?}", last.0));
}

fn shift() -> Game {
    Game::new("Shift")
        .multiplayer(Multiplayer::players(1..=2))
        .resource(Worked::default())
        .scene(|scene: &mut Scene<Shift>| {
            scene.rules(work);
            scene.each_frame(count);
        })
        .scene(|scene: &mut Scene<Rest>| scene.each_frame(after))
}

/// The scene that ends hears what its last tick told, as it was guessed and as the host confirmed it, on both screens.
#[test]
fn a_scene_that_ends_with_a_guess_hears_its_last_tick_once() -> Result {
    // Wherever its few pictures fall between the tick that is told of and the one that ends the scene.
    for phase in 0..4 {
        let mut table = TestMatch::new(|| fixture_game(shift()))?;
        let peer = table.join(Link::delayed(seconds(0.05)))?;
        table.step_for(seconds(1))?;
        for pulse in 0..40 {
            if pulse == phase + 4 {
                table.peer(peer).press(Hand::THROW);
            }
            table.pulse()?;
            if pulse % 4 == 0 {
                table.host().screen().picture(true)?;
                table.peer(peer).screen().picture(true)?;
            }
        }
        assert!(table.digests_agree());
        let said = |game: &mut TestGame| game.screen().texts()[0].text.clone();
        let said = [said(table.host()), said(table.peer(peer))];
        assert_eq!(said, ["rest [1, 1, 1, 1]"; 2], "{phase}");
    }
    Ok(())
}
