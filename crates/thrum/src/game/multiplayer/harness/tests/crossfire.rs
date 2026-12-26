//! Players who shoot in the same moment, each at the end of a line: every screen knows whose shot is whose.
//!
//! Things are numbered as they are made. A guest makes its own shot at once, and the host's shot of the same moment
//! comes a trip later and goes before it. So the guest's shot changes its number while it flies.
use super::super::{Link, Peer, TestMatch};
use crate::game::multiplayer::tests::fixture_game;
use crate::{DrawnLineKind3d, TestGame, prelude::*};

#[derive(Actions)]
struct Hand {
    #[bind(Keys::WASD, Keys::ARROWS)]
    walk: Stick,
    #[bind(Key::Space)]
    shoot: Button,
}

/// Whose shot it is. The engine is told of it nowhere.
#[derive(Component)]
struct Shot(Player);

#[derive(Event)]
struct Fired {
    shot: Entity,
}

/// How far one shooter's row is from the next one's.
const ROWS: i32 = 100;

fn row(player: Player) -> i32 {
    i32::try_from(player.index()).unwrap() * ROWS
}

fn shooter(joined: Joined) -> impl Spawn {
    (Transform2d::at(0, row(joined.player)),)
}

fn shot(player: Player, from: Transform2d) -> impl Spawn {
    let at = from.position;
    (Transform2d::at(at.x, at.y), Shot(player))
}

/// A rule that runs once for each player.
#[expect(clippy::trivially_copy_pass_by_ref, reason = "rule parameters")]
fn by_hand(
    at: &mut Transform2d,
    player: &Player,
    hand: &Hand,
    mut entities: Entities<'_>,
    mut fired: Emit<'_, Fired>,
) {
    at.position.x += hand.walk.x / 10;
    if hand.shoot.pressed {
        let shot = entities.spawn(shot(*player, *at));
        fired.send(Fired { shot });
    }
}

/// One rule that shoots for all of them.
#[expect(clippy::needless_pass_by_value, reason = "rule parameters")]
fn for_all(
    hands: Inputs<'_, Hand>,
    mut shooters: Query<'_, (&Player, &mut Transform2d)>,
    mut entities: Entities<'_>,
    mut fired: Emit<'_, Fired>,
) {
    for (player, at) in &mut shooters {
        let Some((_, hand)) = hands.iter().find(|(by, _)| by == player) else {
            continue;
        };
        at.position.x += hand.walk.x / 10;
        if hand.shoot.pressed {
            let shot = entities.spawn(shot(*player, *at));
            fired.send(Fired { shot });
        }
    }
}

fn fly(mut shots: Query<'_, (Entity, &Shot, &mut Transform2d)>, mut entities: Entities<'_>) {
    for (entity, _, at) in &mut shots {
        at.position.y += num(0.2);
        if at.position.y.to_i32() % ROWS > 15 {
            entities.despawn(entity);
        }
    }
}

/// The shots of each player that this screen heard: as they were fired there, and as the host confirmed them.
#[derive(Default)]
struct Heard([[usize; 2]; 3]);

#[expect(clippy::needless_pass_by_value, reason = "frame parameters")]
fn hear(
    fired: Events<'_, Fired>,
    shots: Query<'_, &Shot>,
    mut heard: Screen<'_, Heard>,
    mut ui: Ui<'_>,
) {
    let whose = |fired: &Fired| shots.get(fired.shot).expect("a shot that flies").0.index();
    for fired in fired.read() {
        heard.0[whose(fired) as usize][0] += 1;
    }
    for fired in fired.confirmed() {
        heard.0[whose(fired) as usize][1] += 1;
    }
    ui.text(format!("{:?}", heard.0));
}

fn game(shoot: fn(&mut Scene)) -> Game {
    let game = Game::new("Crossfire")
        .max_entities(256)
        .multiplayer(Multiplayer::players(1..=3));
    fixture_game(game.scene(move |scene: &mut Scene| {
        shoot(scene);
        scene.rules(fly);
        scene.each_frame(hear);
    }))
}

fn with_a_rule_for_each() -> Game {
    game(|scene| {
        scene.players().spawn(shooter).control(by_hand);
    })
}

fn with_a_rule_for_all() -> Game {
    game(|scene| {
        scene.players().spawn(shooter);
        scene.rules(for_all);
    })
}

/// Draw a picture on every screen, and return how far from its shooter's row any shot is drawn.
fn furthest_astray(table: &mut TestMatch, peers: &[Peer]) -> Result<f32> {
    let mut furthest = 0.0_f32;
    let mut look = |game: &mut TestGame| {
        game.screen().picture(true)?;
        let shots = game.run(|shots: Query<'_, (Entity, &Shot)>| -> Vec<_> {
            shots.iter().map(|(shot, by)| (shot, by.0)).collect()
        })?;
        for (shot, by) in shots {
            // It flies to 15 above its row, and the row of the next is far from there.
            if let Ok(pose) = game.shown::<Pose2d>(shot) {
                #[expect(clippy::cast_precision_loss, reason = "a small number")]
                let up = pose.position[1] - row(by) as f32;
                furthest = furthest.max(-up).max(up - 16.0);
            }
        }
        Result::Ok(())
    };
    look(table.host())?;
    for &peer in peers {
        look(table.peer(peer))?;
    }
    Ok(furthest)
}

fn heard(game: &mut TestGame) -> String {
    game.screen().texts()[0].text.clone()
}

#[test]
fn two_shots_in_one_round_trip_fly_from_the_hands_that_fired_them() -> Result {
    for game in [with_a_rule_for_each, with_a_rule_for_all] {
        let mut table = TestMatch::new(game)?;
        let peer = table.join(Link::delayed(seconds(0.05)))?;
        table.step_for(seconds(2))?;
        for host_after in [0, 2, 4, 6, 8, 11] {
            table.peer(peer).press(Hand::SHOOT);
            for picture in 0..40 {
                if picture == host_after {
                    table.host().press(Hand::SHOOT);
                }
                table.pulse()?;
                let astray = furthest_astray(&mut table, &[peer])?;
                assert!(
                    astray < 0.5,
                    "a shot is {astray} from its row in picture {picture}, with the host {host_after} later"
                );
            }
        }
        assert!(table.digests_agree());
        assert_eq!(heard(table.host()), "[[6, 6], [6, 6], [0, 0]]");
        assert_eq!(heard(table.peer(peer)), "[[6, 6], [6, 6], [0, 0]]");
    }
    Ok(())
}

/// Three who walk and shoot some three times a second, two of them ahead of the host at the ends of rough lines.
#[test]
fn a_firefight_over_rough_lines_has_every_shot_where_it_was_fired_and_heard_once() -> Result {
    let rough = || {
        Link::delayed(seconds(0.05))
            .shaken(seconds(0.03))
            .losing(0.05)
    };
    for game in [with_a_rule_for_each, with_a_rule_for_all] {
        let mut table = TestMatch::new(game)?;
        let peers = [table.join(rough())?, table.join(rough())?];
        table.step_for(seconds(2))?;
        let mut astray = 0.0_f32;
        for tick in 0..300 {
            for shooter in 0..3 {
                let every = [23, 20, 17][shooter];
                let way = if (tick / 31 + shooter) % 2 == 0 {
                    1
                } else {
                    -1
                };
                let game = match shooter {
                    0 => table.host(),
                    guest => table.peer(peers[guest - 1]),
                };
                game.steer(Hand::WALK, vec2(way, 0));
                if tick < 260 && tick % every == 5 {
                    game.press(Hand::SHOOT);
                }
            }
            table.pulse()?;
            astray = astray.max(furthest_astray(&mut table, &peers)?);
        }
        assert!(table.digests_agree());
        let fired = "[[12, 12], [13, 13], [15, 15]]";
        assert_eq!(heard(table.host()), fired);
        for peer in peers {
            assert_eq!(heard(table.peer(peer)), fired);
        }
        assert!(astray < 0.5, "a shot is drawn {astray} from its row");
    }
    Ok(())
}

const HOLE: SpriteAsset = SpriteAsset::new("marks/hole");

fn rocketeer(joined: Joined) -> impl Spawn {
    (Transform3d::at(0, 1, row(joined.player)),)
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "rule parameters")]
fn launch(
    at: &Transform3d,
    player: &Player,
    hand: &Hand,
    mut entities: Entities<'_>,
    mut fired: Emit<'_, Fired>,
) {
    if hand.shoot.pressed {
        let shot = entities.spawn((*at, Model::sphere(0.2), Shot(*player)));
        fired.send(Fired { shot });
    }
}

fn soar(mut shots: Query<'_, &mut Transform3d, With<Shot>>) {
    for at in &mut shots {
        at.position.x += num(0.2);
    }
}

/// Each rocket flashes as it is fired, wears a mark and a cord from then on, and leaves smoke behind.
#[expect(clippy::needless_pass_by_value, reason = "frame parameters")]
fn dress(
    fired: Events<'_, Fired>,
    rockets: Query<'_, Entity, With<Shot>>,
    mut models: Shown<'_, Model>,
    mut draw: Draw3d<'_>,
) {
    for &Fired { shot } in fired.read() {
        let nose = Spot3d::on(shot, [0.2, 0.0, 0.0]);
        models.of(shot).flash(seconds(5));
        draw.decal(HOLE, nose, [1.0, 0.0, 0.0]).on(shot);
        draw.line(nose, Spot3d::on(shot, [-1.0, 0.0, 0.0]))
            .lasting(seconds(5));
    }
    for rocket in &rockets {
        draw.trail(Spot3d::on(rocket, [0.0; 3])).lasting(seconds(5));
    }
}

fn range() -> Game {
    let game = Game::new("Range")
        .max_entities(64)
        .multiplayer(Multiplayer::players(1..=2));
    fixture_game(game.scene(|scene: &mut Scene| {
        scene.camera(Camera3d::default());
        scene.players().spawn(rocketeer).control(launch);
        scene.rules(soar);
        scene.each_frame(dress);
    }))
}

#[test]
fn what_a_screen_drew_on_a_shot_stays_on_it_when_its_number_changes() -> Result {
    let mut table = TestMatch::new(range)?;
    let peer = table.join(Link::delayed(seconds(0.05)))?;
    table.step_for(seconds(2))?;
    table.host().press(Hand::SHOOT);
    table.peer(peer).press(Hand::SHOOT);
    let mut own = Vec::new();
    for picture in 0..40 {
        table.pulse()?;
        let game = table.peer(peer);
        game.screen().picture(true)?;
        let rockets = game.run(|rockets: Query<'_, (Entity, &Shot)>| -> Vec<_> {
            rockets.iter().map(|(rocket, by)| (rocket, by.0)).collect()
        })?;
        own.extend(
            rockets
                .iter()
                .filter(|(_, by)| by.index() == 1)
                .map(|(own, _)| own.0),
        );
        let screen = game.screen();
        for &(rocket, _) in &rockets {
            let look = screen.model_look(rocket).expect("a rocket");
            let plain = Model::sphere(0.2).material;
            assert_ne!(look.material, plain, "no flash in picture {picture}");
        }
        let marks = screen.decals();
        assert_eq!(marks.len(), rockets.len(), "in picture {picture}");
        for mark in marks {
            let (_, by) = rockets
                .iter()
                .find(|(rocket, _)| Some(*rocket) == mark.on)
                .unwrap();
            assert_eq!(mark.at[2].round(), row(*by) as f32, "in picture {picture}");
        }
        // The smoke and the cord of each go along its own row, and nothing goes across.
        let lines = screen.lines3d();
        for line in &lines {
            let across: Vec<f32> = line.points.iter().map(|point| point[2]).collect();
            assert!(
                across.iter().all(|z| (z - across[0]).abs() < 0.1),
                "{picture}: {across:?}"
            );
        }
        let count = |kind| lines.iter().filter(|line| line.kind == kind).count();
        assert_eq!(
            count(DrawnLineKind3d::Line),
            rockets.len(),
            "in picture {picture}"
        );
        assert!(
            count(DrawnLineKind3d::Trail) <= rockets.len(),
            "in picture {picture}"
        );
        if picture == 39 {
            let long = lines
                .iter()
                .map(|line| line.points[0][0] - line.points.last().unwrap()[0]);
            println!("{:?} {:?}", rockets.len(), long.collect::<Vec<_>>());
            assert_eq!(count(DrawnLineKind3d::Trail), 2);
        }
    }
    own.dedup();
    assert_eq!(own.len(), 2, "the guest's shot had to make room: {own:?}");
    Ok(())
}
