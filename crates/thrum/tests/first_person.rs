//! What a first-person screen shows its player: the things in their hands, and the kicks that sell a
//! shot. All of it is this screen's, and the world never knows.
use std::cell::Cell;

#[cfg(all(feature = "dev", feature = "ui"))]
use thrum::RulesModule;
use thrum::{TestGame, prelude::*};

const PICTURE: f64 = 1.0 / 60.0;
const PLACE: [f32; 3] = [0.2, -0.2, -0.6];

#[derive(Actions)]
struct Walk {
    #[bind(Mouse::look())]
    look: Aim,
}

#[derive(Component)]
pub(crate) struct Gun {
    owner: Player,
}

#[cfg(all(feature = "dev", feature = "ui"))]
pub(crate) mod rules {
    use super::*;

    pub(crate) fn lay_out(mut entities: Entities<'_>) {
        entities.spawn(gun(Player::FIRST));
    }

    pub(crate) fn grow(mut guns: Query<'_, &mut Transform3d, With<Gun>>) {
        for at in &mut guns {
            at.scale += num(0.01);
        }
    }
}

#[derive(Component)]
struct Part;

#[derive(Clone, Copy, Default)]
struct Plan {
    hold: bool,
    shoot: bool,
    kick_model: bool,
    nudge: f32,
}

thread_local! {
    /// What the frame functions do in the next picture.
    static PLAN: Cell<Plan> = Cell::default();
    /// Where the camera said it was and looked, inside a frame function.
    static SAID: Cell<([f32; 3], Vec3)> = Cell::default();
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are lent by value"
)]
fn show(
    me: Me,
    guns: Query<'_, (Entity, &Gun)>,
    mut shown: Shown<'_, Model>,
    mut camera: Screen<'_, Camera3d>,
) {
    let plan = PLAN.get();
    for (entity, gun) in &guns {
        if gun.owner != me.player() {
            continue;
        }
        if plan.hold {
            shown.of(entity).hold_at(PLACE).sway(0.0);
        }
        if plan.kick_model {
            shown.of(entity).kick(Kick::up(10.0).bounce(0.0));
        }
    }
    if plan.shoot {
        camera.kick(Kick::up(1.5).side_between(-0.6, 0.6).back(0.02));
    }
    camera.nudge(Kick::lift(plan.nudge));
    SAID.set((camera.eye(), camera.ray([640.0, 360.0]).direction));
}

/// The player's own gun, whose world place is far off and turned, with a light and a part on it.
fn gun(owner: Player) -> impl Spawn {
    (
        Transform3d::at(30, 0, 30).turned_y(Angle::degrees(70)),
        Model::cuboid(0.1, 0.1, 1),
        Light3d::cone(Color::WHITE, 20, Angle::degrees(40)),
        Sound::looping(SoundAsset::new("hum")),
        Gun { owner },
    )
}

fn range() -> Result<(TestGame, Entity, Entity)> {
    PLAN.set(Plan::default());
    let mut game = Game::new("Range")
        .component::<Part>()
        .scene(|scene: &mut Scene| {
            scene.camera(
                Camera3d::eyes_of_my_character()
                    .look(Walk::LOOK)
                    .height(1.6)
                    .fov(80.0),
            );
            scene
                .players()
                .spawn(|| (Transform3d::at(0, 0, 0),))
                .control(|_: &mut Transform3d, _: &Walk| {});
            scene.each_frame(show);
        })
        .test()?;
    let mine = game.spawn(gun(Player::FIRST))?;
    let sight = game.spawn((Transform3d::ORIGIN, Model::cuboid(0.02, 0.02, 0.02), Part))?;
    game.run(move |mut entities: Entities<'_>| {
        let mount = Transform3d::at(0, 0.1, 0.25);
        entities.attach(sight).to(mine).keep_local(mount);
    })?;
    game.step()?;
    Ok((game, mine, sight))
}

fn plan(change: impl FnOnce(&mut Plan)) {
    let mut plan = PLAN.get();
    change(&mut plan);
    PLAN.set(plan);
}

#[track_caller]
fn near(got: [f32; 3], want: [f32; 3]) {
    let close = got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-3);
    assert!(close, "{got:?}, not {want:?}");
}

/// A point of the world in the axes of the camera's own view: to its right, up and back.
fn from_the_eye(point: [f32; 3]) -> [f32; 3] {
    let (eye, ahead) = SAID.get();
    let ahead = ahead.f32();
    let level = ahead[0].hypot(ahead[2]);
    let right = [-ahead[2] / level, 0.0, ahead[0] / level];
    let up = [
        right[1] * ahead[2] - right[2] * ahead[1],
        right[2] * ahead[0] - right[0] * ahead[2],
        right[0] * ahead[1] - right[1] * ahead[0],
    ];
    let away: [f32; 3] = std::array::from_fn(|axis| point[axis] - eye[axis]);
    let along = |axis: [f32; 3]| axis.iter().zip(away).map(|(a, b)| a * b).sum::<f32>();
    [along(right), along(up), -along(ahead)]
}

#[test]
fn what_i_hold_stands_before_my_eye_with_all_that_is_on_it() -> Result {
    let (mut game, mine, sight) = range()?;
    game.screen().pointer_captured(true);
    game.screen().move_pointer(700.0, -250.0);
    plan(|plan| plan.hold = true);
    game.screen().advance(seconds(PICTURE))?;

    let screen = game.screen();
    let pose = screen.model_pose(mine).expect("a gun in the hand");
    near(from_the_eye(pose.position), PLACE);
    near(pose.rotation.forward().f32(), SAID.get().1.f32());
    let on_it = screen.model_pose(sight).expect("the sight on it");
    near(from_the_eye(on_it.position), [0.2, -0.1, -0.35]);

    // Its lamp shines from the hand, so close that no wall is between them, and the way it points.
    let lights = screen.lights3d();
    let light = lights
        .iter()
        .find(|light| light.entity == Some(mine))
        .expect("its lamp");
    let [across, up, back] = from_the_eye(light.at);
    assert!(across > 0.0 && up < 0.0 && back < 0.0, "{light:?}");
    assert!(
        (across.powi(2) + up.powi(2) + back.powi(2)).sqrt() < 0.301,
        "{light:?}"
    );
    near(light.toward.expect("a cone"), SAID.get().1.f32());
    let sounds = game.screen().sounding();
    let heard = sounds
        .iter()
        .find(|sound| sound.entity == mine)
        .expect("its hum");
    near(from_the_eye(heard.at3d.expect("a place").f32()), PLACE);
    assert_eq!(heard.muffle.to_bits(), 0);

    // Whatever holds it no more has it back in the world.
    plan(|plan| plan.hold = false);
    game.screen().advance(seconds(PICTURE))?;
    near(
        game.screen().model_pose(mine).expect("a gun").position,
        [30.0, 0.0, 30.0],
    );
    Ok(())
}

#[test]
fn a_held_thing_does_not_move_in_its_first_picture_however_the_view_turned_before() -> Result {
    #[expect(
        clippy::needless_pass_by_value,
        reason = "frame parameters are lent by value"
    )]
    fn still(me: Me, guns: Query<'_, (Entity, &Gun)>, mut shown: Shown<'_, Model>) {
        for (entity, gun) in &guns {
            if gun.owner == me.player() && PLAN.get().hold {
                shown.of(entity).hold_at(PLACE);
            }
        }
    }
    PLAN.set(Plan::default());
    let mut game = Game::new("First picture")
        .scene(|scene: &mut Scene| {
            scene.camera(Camera3d::looking_at([0.0, 2.0, 0.0], [0.0, 2.0, -5.0]));
            scene.each_frame(still);
        })
        .test()?;
    let mine = game.spawn(gun(Player::FIRST))?;
    game.step()?;
    plan(|plan| plan.hold = true);
    game.screen().advance(seconds(PICTURE))?;
    let pose = game.screen().model_pose(mine).expect("a gun");
    near(pose.position, [0.2, 1.8, -0.6]);
    near(pose.rotation.forward().f32(), [0.0, 0.0, -1.0]);
    Ok(())
}

#[test]
fn a_kick_is_seen_and_never_aimed_and_climbs_alike_at_any_picture_rate() -> Result {
    // Ten shots in a second at two picture rates, and the shown view at every tenth, where both
    // have a picture.
    let film = |rate: u16| -> Result<Vec<Camera3d>> {
        let (mut game, _, _) = range()?;
        let mut views = Vec::new();
        for _ in 0..10 {
            for left in (0..rate / 10).rev() {
                plan(|plan| plan.shoot = left == 0);
                game.screen().advance(seconds(1.0 / f64::from(rate)))?;
                // Inside a frame function the view has no kick, however hard the last one was.
                near(SAID.get().0, [0.0, 1.6, 0.0]);
                near(SAID.get().1.f32(), [0.0, 0.0, -1.0]);
            }
            views.push(game.screen().camera3d());
        }
        Ok(views)
    };
    let (slow, fast) = (film(30)?, film(120)?);
    let mut most = 0.0_f32;
    for (slow, fast) in slow.iter().zip(&fast) {
        near(slow.eye(), fast.eye());
        let (slow, fast) = (slow.direction(), fast.direction());
        // A thousandth of a degree.
        let apart = slow
            .iter()
            .zip(fast)
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f32>()
            .sqrt();
        assert!(apart.to_degrees() < 0.001, "{slow:?} and {fast:?}");
        most = most.max(slow[1]);
    }
    assert!(most > 0.005, "the view climbs: {most}");
    Ok(())
}

#[test]
fn a_model_is_kicked_alone_and_a_nudge_lasts_its_picture() -> Result {
    let (mut game, mine, _) = range()?;
    plan(|plan| {
        plan.kick_model = true;
        plan.nudge = 0.01;
    });
    game.screen().advance(seconds(PICTURE))?;
    near(game.screen().camera3d().eye(), [0.0, 1.61, 0.0]);
    plan(|plan| *plan = Plan::default());
    let before = game.screen().model_pose(mine).expect("a gun").rotation;
    let mut most = 0.0_f32;
    for _ in 0..40 {
        game.screen().advance(seconds(PICTURE))?;
        near(game.screen().camera3d().eye(), [0.0, 1.6, 0.0]);
        let ahead = game.screen().model_pose(mine).expect("a gun").rotation;
        most = most.max(ahead.forward().f32()[1].asin().to_degrees());
    }
    assert!((most - 10.0).abs() < 0.2, "its front rose by {most}");
    let after = game.screen().model_pose(mine).expect("a gun").rotation;
    near(after.forward().f32(), before.forward().f32());
    Ok(())
}

#[test]
fn a_gun_a_hand_and_the_world_stay_the_same_with_and_without_what_is_seen() -> Result {
    let run = |seen: bool| -> Result<_> {
        let (mut game, _, _) = range()?;
        plan(|plan| {
            plan.hold = seen;
            plan.shoot = seen;
        });
        for _ in 0..5 {
            game.step()?;
            game.screen().advance(seconds(PICTURE))?;
        }
        Ok(game.digest())
    };
    assert_eq!(run(true)?, run(false)?);
    Ok(())
}

#[test]
fn going_back_in_time_leaves_no_kick() -> Result {
    let (mut game, _, _) = range()?;
    game.step()?;
    game.step()?;
    plan(|plan| plan.shoot = true);
    game.screen().advance(seconds(PICTURE))?;
    plan(|plan| plan.shoot = false);
    game.rewind(1)?;
    game.screen().advance(seconds(0.05))?;
    near(game.screen().camera3d().eye(), [0.0, 1.6, 0.0]);
    near(game.screen().camera3d().direction(), [0.0, 0.0, -1.0]);
    Ok(())
}

#[cfg(all(feature = "dev", feature = "ui"))]
#[test]
fn a_trace_says_what_is_held_and_the_box_it_has_on_the_screen() -> Result {
    let desk = || {
        Game::new("Desk")
            .add(RulesModule::declared(
                module_path!(),
                "crate::first_person::rules",
                Some("grow"),
                None,
                (None, None, "it", None),
            ))
            .component::<Gun>()
            .scene(|scene: &mut Scene| {
                scene.camera(Camera3d::looking_at([0.0, 2.0, 5.0], [0.0, 2.0, 0.0]).fov(90.0));
                scene.on_enter(rules::lay_out);
                scene.rules(rules::grow);
                scene.each_frame(show);
            })
    };
    PLAN.set(Plan {
        hold: true,
        ..Plan::default()
    });
    let mut game = desk().test()?;
    game.start_recording()?;
    game.step_ticks(6)?;
    let run = game.finish_recording().expect("a recording");
    let report = desk().trace_input(run, 3, None, [720, 720])?;
    let report: serde_json::Value = serde_json::from_str(&report).expect("a JSON trace");
    let changes = report["screen"]["changes"].as_array().expect("changes");
    let held = changes.iter().map(|change| &change["after"]);
    let held = held
        .clone()
        .find(|after| after["held"] == true)
        .expect("the gun");
    // At its own 50 degrees its middle is 0.2 m of the 0.28 m that half the picture shows there.
    let bounds = held["bounds"].as_array().expect("a box on the screen");
    let edge = |index: usize| bounds[index].as_f64().expect("a number");
    let half = 0.6 * 25.0_f64.to_radians().tan();
    let middle = 360.0 + 360.0 * 0.2 / half;
    assert!(
        edge(0) < middle && edge(0) + edge(2) > middle,
        "{bounds:?}, about {middle}"
    );
    Ok(())
}
