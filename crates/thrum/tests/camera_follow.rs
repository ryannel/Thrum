//! A camera that follows shows what it follows in every picture (GAME-SDK WP103.1).
//!
//! Each game here starts its followed character 300 units from where the
//! scene's camera starts, at the origin, and walks it 3 units a tick at 10
//! ticks a second, 30 units in all.
use std::sync::{Arc, Mutex};

use thrum::{RulesModule, TestGame, prelude::*};

const MARK: SpriteAsset = SpriteAsset::new("looks/mark");
const DT: f64 = 0.1;

#[derive(Component)]
struct Walker;

/// What the rules do, tick by tick, so a recording replays it.
#[derive(Resource)]
struct Plan {
    ticks: u32,
    walk_until: u32,
    teleport_at: u32,
    replace_at: u32,
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            ticks: 0,
            walk_until: 10,
            teleport_at: 0,
            replace_at: 0,
        }
    }
}

mod rules {
    use super::*;

    #[expect(clippy::needless_pass_by_value, reason = "rule parameter")]
    pub(super) fn hero(plan: Res<'_, Plan>) -> impl Spawn + use<> {
        let at = if plan.ticks == 0 {
            Transform2d::at(300, 0)
        } else {
            Transform2d::at(-200, -60)
        };
        (at, Walker)
    }

    pub(super) fn walk(
        mut plan: ResMut<'_, Plan>,
        mut walkers: Query<'_, (Entity, &mut Transform2d), With<Walker>>,
        mut entities: Entities<'_>,
        mut players: PlayersMut<'_>,
    ) {
        plan.ticks += 1;
        let ticks = plan.ticks;
        for (entity, at) in &mut walkers {
            if ticks == plan.teleport_at {
                at.teleport(vec2(-500, 40));
            } else if ticks == plan.replace_at {
                entities.despawn(entity);
            } else if ticks <= plan.walk_until {
                at.position.x += num(3.0);
            }
        }
        if ticks == plan.replace_at {
            players.respawn(Player::FIRST);
        }
    }
}

/// What one picture showed, as its frame functions saw it.
#[derive(Clone, Copy, Debug)]
struct Seen {
    pose: [f32; 2],
    centre: [f32; 2],
}

type Log = Arc<Mutex<Vec<Seen>>>;

#[derive(Clone, Copy)]
enum Follow {
    Nothing,
    Character,
    Entity(Entity),
}

/// A frame function's edit of the rig, made in one chosen picture.
#[derive(Clone, Copy)]
enum Edit {
    None,
    CentreOn(Vec2),
    FollowOther,
}

fn game(follow: Follow, damping: f64, plan: Plan, log: &Log, edit: Edit) -> Game {
    let log = Arc::clone(log);
    Game::new("Follow")
        .add(RulesModule::declared(
            module_path!(),
            "crate::camera_follow::rules",
            Some("walk"),
            None,
            (None, None, "it", None),
        ))
        .tick_rate(10)
        .component::<Walker>()
        .component::<Transform2d>()
        .resource(plan)
        .scene(move |scene: &mut Scene| {
            let camera = Camera2d::fit_height(14.0).damping(seconds(damping));
            scene.camera(match follow {
                Follow::Nothing => camera,
                Follow::Character => camera.following_my_character(),
                Follow::Entity(entity) => camera.following(entity),
            });
            scene.players().spawn(rules::hero);
            scene.rules(rules::walk);
            let log = Arc::clone(&log);
            scene.each_frame(
                move |walkers: Query<'_, (&Walker, &Pose2d)>,
                      camera: Screen<'_, Camera2d>,
                      mut draw: Draw2d<'_>| {
                    let centre = camera.centre();
                    draw.sprite(MARK, vec2(num(centre[0]), num(centre[1])));
                    if let Some((_, pose)) = walkers.iter().next() {
                        log.lock().expect("picture log").push(Seen {
                            pose: pose.position,
                            centre,
                        });
                    }
                },
            );
            scene.each_frame(
                move |mut camera: Screen<'_, Camera2d>,
                      mut done: Screen<'_, bool>,
                      others: Query<'_, (Entity, &Pose2d)>,
                      players: Players<'_>| {
                    if *done {
                        return;
                    }
                    match edit {
                        Edit::None => return,
                        Edit::CentreOn(point) => *camera = camera.centered_on(point),
                        Edit::FollowOther => {
                            let mine = players.character(Player::FIRST);
                            let Some((other, _)) =
                                others.iter().find(|(entity, _)| Some(*entity) != mine)
                            else {
                                return;
                            };
                            camera.rig().follow(other);
                        }
                    }
                    *done = true;
                },
            );
        })
}

fn close(a: [f32; 2], b: [f32; 2], within: f32) -> bool {
    (a[0] - b[0]).abs() <= within && (a[1] - b[1]).abs() <= within
}

fn last(log: &Log) -> Seen {
    *log.lock().expect("picture log").last().expect("a picture")
}

/// The entity `.following(entity)` names: worlds are deterministic, so the
/// character a fresh game spawns is the same entity in every run of it.
fn character_entity() -> Result<Entity> {
    let log = Log::default();
    let mut probe = game(Follow::Nothing, 0.0, Plan::default(), &log, Edit::None).test()?;
    probe.step()?;
    probe.character(Player::FIRST)
}

fn follows() -> Result<[Follow; 2]> {
    Ok([Follow::Entity(character_entity()?), Follow::Character])
}

/// Check a picture: the frame function's centre, the screen's centre and the
/// drawn sprite are this picture's centre, on the followed pose.
fn check_picture(game: &mut TestGame, log: &Log, within: f32) -> Seen {
    let seen = last(log);
    let centre = game.screen().camera2d().centre();
    assert_eq!(
        seen.centre, centre,
        "frame function read another picture's centre"
    );
    let drawn = game.screen().drawn_sprites();
    let at = drawn.last().expect("drawn centre").at;
    assert_eq!(at, vec2(num(centre[0]), num(centre[1])), "drawn sprite");
    assert!(
        close(seen.pose, centre, within),
        "centre {centre:?} is not on the followed pose {:?}",
        seen.pose
    );
    seen
}

#[test]
fn the_first_picture_is_on_the_followed_entity_whatever_the_damping() -> Result {
    for follow in follows()? {
        for damping in [0.0, 0.15, 0.3, 5.0] {
            let log = Log::default();
            let mut game = game(follow, damping, Plan::default(), &log, Edit::None).test()?;
            game.step()?;
            game.screen().picture(true)?;
            let seen = check_picture(&mut game, &log, 0.0);
            // A picture at the tick it spawned shows the character where it started.
            assert_eq!(seen.centre, [300.0, 0.0]);
        }
    }
    Ok(())
}

#[test]
fn an_undamped_camera_is_on_the_pose_between_ticks() -> Result {
    for follow in follows()? {
        let log = Log::default();
        let mut game = game(follow, 0.0, Plan::default(), &log, Edit::None).test()?;
        game.step()?;
        game.screen().advance(seconds(DT))?;
        let start = check_picture(&mut game, &log, 0.0).pose;
        for tick in 0..9u8 {
            game.step()?;
            for (fraction, interval) in [(0.25_f32, 0.25), (0.75, 0.5)] {
                game.screen().advance(seconds(DT * interval))?;
                let seen = check_picture(&mut game, &log, 0.0);
                // The pose is that fraction of the way between the two ticks.
                let x = 303.0 + 3.0 * (f32::from(tick) + fraction);
                assert!(close(seen.pose, [x, 0.0], 0.02), "{seen:?} at {x}");
            }
            game.screen().advance(seconds(DT * 0.25))?;
        }
        assert_eq!(last(&log).pose, [330.0, 0.0]);
        assert_eq!(start, [303.0, 0.0]);
    }
    Ok(())
}

#[test]
fn a_damped_camera_settles_on_the_pose_within_a_second() -> Result {
    for follow in follows()? {
        let log = Log::default();
        let mut game = game(follow, 0.15, Plan::default(), &log, Edit::None).test()?;
        game.step()?;
        game.screen().advance(seconds(DT))?;
        check_picture(&mut game, &log, 0.0);
        for _ in 0..10 {
            game.step()?;
            game.screen().advance(seconds(DT))?;
            let seen = last(&log);
            assert!(
                seen.centre[0] < seen.pose[0],
                "damping lags a moving target"
            );
        }
        game.screen().advance(seconds(1.0))?;
        let seen = check_picture(&mut game, &log, 0.01);
        assert_eq!(seen.pose, [330.0, 0.0]);
    }
    Ok(())
}

#[test]
fn a_teleport_and_a_replaced_character_show_their_new_place_at_once() -> Result {
    for follow in follows()? {
        let plan = Plan {
            teleport_at: 5,
            ..Plan::default()
        };
        let log = Log::default();
        let mut game = game(follow, 0.3, plan, &log, Edit::None).test()?;
        for _ in 0..5 {
            game.step()?;
            game.screen().advance(seconds(DT))?;
        }
        game.screen().advance(seconds(0.01))?;
        let seen = check_picture(&mut game, &log, 0.0);
        assert_eq!(seen.centre, [-500.0, 40.0]);
    }
    let plan = Plan {
        replace_at: 4,
        ..Plan::default()
    };
    let log = Log::default();
    let mut game = game(Follow::Character, 0.3, plan, &log, Edit::None).test()?;
    game.step()?;
    let first = game.character(Player::FIRST)?;
    game.screen().advance(seconds(DT))?;
    // Step through the replacement with a picture every tick, as a window does.
    loop {
        game.step()?;
        if game.character(Player::FIRST).is_ok_and(|now| now != first) {
            break;
        }
        game.screen().advance(seconds(DT))?;
    }
    // The first picture of the new character is on it, with no ease from
    // where the old one was.
    game.screen().advance(seconds(0.01))?;
    let seen = check_picture(&mut game, &log, 0.0);
    assert!(close(seen.centre, [-200.0, -60.0], 3.0), "{seen:?}");
    Ok(())
}

#[test]
fn a_frame_function_that_moves_the_camera_changes_its_own_picture() -> Result {
    let log = Log::default();
    let mut game = game(
        Follow::Character,
        0.3,
        Plan::default(),
        &log,
        Edit::CentreOn(vec2(7, -9)),
    )
    .test()?;
    game.step()?;
    game.screen().picture(true)?;
    assert_eq!(game.screen().camera2d().centre(), [7.0, -9.0]);

    let log = Log::default();
    let mut game = self::game(
        Follow::Character,
        0.3,
        Plan::default(),
        &log,
        Edit::FollowOther,
    )
    .test()?;
    let other = game.spawn((Transform2d::at(-40, 25),))?;
    game.step()?;
    game.screen().picture(true)?;
    assert_eq!(game.screen().camera2d().centre(), [-40.0, 25.0]);
    assert_ne!(Some(other), game.character(Player::FIRST).ok());
    Ok(())
}

#[test]
fn a_replayed_recording_shows_the_camera_on_the_character_either_side_of_tick_200() -> Result {
    for follow in follows()? {
        let log = Log::default();
        let mut game = game(follow, 0.3, Plan::default(), &log, Edit::None).test()?;
        game.start_recording()?;
        for _ in 0..205 {
            game.step()?;
            game.screen().advance(seconds(DT))?;
        }
        let run = game.finish_recording().expect("recording");
        let replay_log = Log::default();
        let mut replay =
            self::game(follow, 0.3, Plan::default(), &replay_log, Edit::None).play_run(run)?;
        assert_eq!(replay.committed_tick(), 205);
        replay.rewind(6)?;
        assert_eq!(replay.committed_tick(), 199);
        replay.screen().picture(true)?;
        let before = check_picture(&mut replay, &replay_log, 0.0);
        assert!(replay.replay_next()?);
        assert_eq!(replay.committed_tick(), 200);
        replay.screen().advance(seconds(DT))?;
        let after = check_picture(&mut replay, &replay_log, 0.01);
        assert_eq!(before.pose, [330.0, 0.0]);
        assert_eq!(after.pose, [330.0, 0.0]);
    }
    Ok(())
}

#[cfg(all(feature = "dev", feature = "ui"))]
#[test]
fn a_trace_at_tick_200_reports_the_camera_on_the_character_before_and_after() -> Result {
    for follow in follows()? {
        let log = Log::default();
        let walking = || Plan {
            walk_until: 300,
            ..Plan::default()
        };
        let mut game = game(follow, 0.3, walking(), &log, Edit::None).test()?;
        game.start_recording()?;
        game.step_ticks(205)?;
        let run = game.finish_recording().expect("recording");
        let report = self::game(follow, 0.3, walking(), &Log::default(), Edit::None).trace_input(
            run,
            200,
            None,
            [640, 480],
        )?;
        let report: serde_json::Value = serde_json::from_str(&report).expect("JSON trace");
        let camera = report["screen"]["changes"]
            .as_array()
            .expect("changes")
            .iter()
            .find(|change| change["path"] == "camera")
            .expect("the camera moved with the character")
            .clone();
        // The character walks 3 units a tick from x = 300: it is at 897 at
        // tick 199 and at 900 at tick 200, and each picture is centred on it.
        assert_eq!(camera["before"]["centre"], serde_json::json!([897.0, 0.0]));
        assert_eq!(camera["after"]["centre"], serde_json::json!([900.0, 0.0]));
    }
    Ok(())
}

#[test]
fn a_following_camera_leaves_the_world_as_it_was() -> Result {
    let digest = |follow| -> Result<u64> {
        let log = Log::default();
        let mut game = game(follow, 0.15, Plan::default(), &log, Edit::None).test()?;
        for _ in 0..120 {
            game.step()?;
            game.screen().advance(seconds(DT))?;
        }
        Ok(game.digest())
    };
    let still = digest(Follow::Nothing)?;
    for follow in follows()? {
        assert_eq!(digest(follow)?, still);
    }
    Ok(())
}
