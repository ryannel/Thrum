//! Sixteen players in one match: what is kept for a seat past the fourth, and what each of them sees.
use super::super::{Link, Peer, TestMatch};
use crate::game::multiplayer::{ahead::Cost, tests::fixture_game};
use crate::{Error, TestGame, prelude::*};
use thrum_network::session::PredictionEvent;

#[derive(Actions)]
struct Hand {
    #[bind(Keys::WASD, Keys::ARROWS)]
    drive: Stick,
    #[bind(Key::E)]
    kick: Button,
}

#[derive(Component)]
struct Ball;

const GROUND: Layer = Layer::new("ground");

/// Every car stands 4 m from the next, with a ball before it.
fn place(seat: u32) -> Vec3 {
    let [column, row] = [seat % 4, seat / 4].map(|step| i32::try_from(step).unwrap() * 4);
    vec3(column, 0.5, row)
}

fn yard(mut entities: Entities<'_>) {
    for seat in 0..16 {
        entities.spawn((
            Transform3d::from(place(seat) + vec3(2, 0, 0)),
            Body3d::dynamic().mass(0.5),
            Collider3d::sphere(0.4),
            Ball,
        ));
    }
}

fn car(joined: Joined) -> impl Spawn {
    (
        Transform3d::from(place(joined.player.index())),
        Body3d::dynamic().mass(10).upright(),
        Collider3d::cuboid(1, 1, 1),
    )
}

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
    mut kicks: ResMut<'_, PerPlayer<u32>>,
) {
    body.push(vec3(hand.drive.x, 0, -hand.drive.y) * 120);
    if hand.kick.pressed {
        kicks[*player] += 1;
        for (ball, body) in &mut balls {
            if (ball.position - at.position).length() < 3 {
                body.impulse(vec3(1, 1, 0));
            }
        }
    }
}

fn game() -> Game {
    Game::new("Fair")
        .add(crate::RulesModule::declared(
            module_path!(),
            module_path!(),
            Some("fair-rehearsal"),
            None,
            (None, None, "fair", None),
        ))
        .max_entities(64)
        .resource(PerPlayer::<u32>::default())
        .multiplayer(Multiplayer::players(1..=16).grace(seconds(0.5)))
        .scene(|scene: &mut Scene| {
            scene.ground(Ground::flat().on(GROUND));
            scene.on_enter(yard);
            scene.players().spawn(car).control(play);
            scene.rules(physics3d::step);
        })
}

/// 100 ms there and back, shaken by 30 ms, with one datagram in twenty lost.
fn rough() -> Link {
    Link::delayed(seconds(0.05))
        .shaken(seconds(0.03))
        .losing(0.05)
}

/// Everybody drives about, each their own way, and turns twice a second.
fn drive(table: &mut TestMatch, peers: &[Peer], tick: usize) {
    const WAYS: [(i32, i32); 5] = [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1)];
    let way = |seat: usize| {
        let (x, y) = WAYS[((tick + seat * 13) / 30 + seat * 3) % WAYS.len()];
        vec2(x, y)
    };
    table.host().steer(Hand::DRIVE, way(0));
    for (seat, &peer) in peers.iter().enumerate() {
        table.peer(peer).steer(Hand::DRIVE, way(seat + 1));
    }
}

#[test]
fn sixteen_people_come_and_go_and_every_machine_and_a_replay_agree() -> Result {
    let mut table = TestMatch::setup(|| fixture_game(game()))
        .tick_cost(seconds(0.01))
        .start_match()?;
    #[cfg(feature = "dev")]
    table.host().start_recording()?;
    let mut peers = Vec::new();
    for _ in 0..14 {
        peers.push(table.join(Link::default())?);
    }
    for tick in 0..30 {
        drive(&mut table, &peers, tick);
        table.pulse()?;
    }
    // One comes to a match that is already on, and so starts from an image of it.
    peers.push(table.join(Link::default())?);
    table.step_for(seconds(0.5))?;
    let last = table.peer(peers[14]).my_player()?;
    assert_eq!(last.index(), 15);
    assert_eq!(
        table.host().players().name(last).as_str(),
        "Player 16",
        "a seat past the fourth has a name of its own"
    );
    let full = table.join(Link::default());
    assert!(
        full.is_err_and(|error| error.to_string().contains("full")),
        "a seventeenth is told so"
    );
    table.peer(peers[14]).press(Hand::KICK);
    // The twelfth goes for good, and the seat's next holder is somebody else with nothing kicked.
    let gone = table.peer(peers[10]).my_player()?;
    table.peer(peers[10]).press(Hand::KICK);
    table.step_for(seconds(0.5))?;
    let kicked = |game: &TestGame, player| {
        let kicks = game.resource::<PerPlayer<u32>>().unwrap();
        kicks.get(player).copied()
    };
    assert_eq!(kicked(table.host(), gone), Some(1));
    table.disconnect(peers[10]);
    table.step_for(seconds(1.5))?;
    assert_eq!(table.host().players().count(), 15);
    let back = table.join(Link::default())?;
    table.step_for(seconds(0.5))?;
    let new = table.peer(back).my_player()?;
    assert_eq!((new.index(), new == gone), (gone.index(), false));
    table.step_for(seconds(0.5))?;
    assert!(table.digests_agree());
    for peer in [peers[0], peers[14], back] {
        let game = table.peer(peer);
        assert_eq!(kicked(game, last), Some(1));
        assert_eq!(kicked(game, new), Some(0));
        assert_eq!(kicked(game, gone), None);
    }
    #[cfg(feature = "dev")]
    {
        let recording = table.host().finish_recording().expect("a recording");
        let replay = fixture_game(game()).play_run(recording)?;
        assert_eq!(replay.digest(), table.host().digest());
    }
    Ok::<(), Error>(())
}

/// What one guest sees of a match in which everybody drives into each other.
struct Seen {
    /// The pictures from the key until the guest's own car and their ball move.
    answers: [Option<u32>; 2],
    /// How often in a second the guest's world was mended.
    mended: f32,
    /// How far a car was at most from where its last two pictures pointed, in cm: on the host's screen, where only a
    /// crash turns a car at once, and on the guest's.
    strays: [f32; 2],
}

fn see(players: usize, link: &Link) -> Result<Seen> {
    let mut table = TestMatch::setup(|| fixture_game(game()))
        .tick_cost(seconds(0.01))
        .start_match()?;
    // Only the first is looked at. The others join over a quick line, and do not play ahead: sixteen worlds that do
    // take one machine long.
    let guest = table.join(link.clone())?;
    let mut peers = vec![guest];
    for _ in 2..players {
        peers.push(table.join(Link::default())?);
    }
    table.peers[guest.0].replica.world_mut().guesses.cost = Cost::said(Seconds::ZERO);
    table.step_for(seconds(0.5))?;
    let own = table.peer(guest).my_character()?;
    let near = place(table.peer(guest).my_player()?.index()) + vec3(2, 0, 0);
    let ball = table.peer(guest).run(
        move |balls: Query<'_, (Entity, &Transform3d), With<Ball>>| {
            let from = |at: &Transform3d| (at.position - near).length();
            balls
                .iter()
                .find(|(_, at)| from(at) < 1)
                .expect("the guest's ball lies where it was put")
                .0
        },
    )?;
    let mut answers = [None; 2];
    let mut from = [0.0; 2];
    for (from, thing) in from.iter_mut().zip([own, ball]) {
        *from = table.peer(guest).shown::<Pose3d>(thing)?.position[0];
    }
    table.peer(guest).steer(Hand::DRIVE, vec2(-1, 0));
    table.peer(guest).press(Hand::KICK);
    for picture in 1..=5 {
        table.pulse()?;
        table.peer(guest).screen().picture(true)?;
        for (answer, (thing, from)) in answers.iter_mut().zip([own, ball].into_iter().zip(from)) {
            let at = table.peer(guest).shown::<Pose3d>(thing)?.position[0];
            if answer.is_none() && (at - from).abs() > 0.001 {
                *answer = Some(picture);
            }
        }
    }

    let cars: Vec<Entity> = table.host().find::<With<Player>>();
    let mut last = [vec![[0.0; 3]; players], vec![[0.0; 3]; players]];
    let mut steps = last.clone();
    let (mut strays, mut mended) = ([0.0_f32; 2], 0);
    let ticks = 60;
    for tick in 0..ticks {
        drive(&mut table, &peers, tick);
        table.pulse()?;
        let events = &table.peers[guest.0].observations;
        let replay = |event: &&_| matches!(event, PredictionEvent::Replayed { .. });
        mended += events.iter().filter(replay).count();
        for screen in 0..2 {
            let game = if screen == 0 {
                table.host()
            } else {
                table.peer(guest)
            };
            game.screen().picture(true)?;
            for (car, &entity) in cars.iter().enumerate() {
                let at = game.shown::<Pose3d>(entity)?.position;
                let step = [0, 1, 2].map(|axis| (at[axis] - last[screen][car][axis]) * 100.0);
                let was = steps[screen][car];
                if tick > 1 {
                    let stray = [0, 1, 2].map(|axis| (step[axis] - was[axis]).powi(2));
                    strays[screen] = strays[screen].max(stray.iter().sum::<f32>().sqrt());
                }
                last[screen][car] = at;
                steps[screen][car] = step;
            }
        }
    }
    table.step_for(seconds(0.5))?;
    assert!(table.digests_agree());
    Ok(Seen {
        answers,
        mended: mended as f32 * 60.0 / ticks as f32,
        strays,
    })
}

#[test]
fn a_hand_shows_as_soon_among_sixteen_as_among_two() -> Result {
    for players in [2, 16] {
        let Seen {
            answers,
            mended,
            strays: [host, guest],
        } = see(players, &rough())?;
        println!(
            "{players} players: the guest's car after {:?} pictures, their ball after {:?}; the guest's world is mended {mended:.0} times a second; a car strays {host:.1} cm in a picture at most on the host's screen and {guest:.1} on the guest's",
            answers[0], answers[1]
        );
        for answer in answers {
            assert!(answer.is_some_and(|pictures| pictures <= 2), "{answer:?}");
        }
        assert!(guest < 12.0, "{host} {guest}");
    }
    Ok(())
}
