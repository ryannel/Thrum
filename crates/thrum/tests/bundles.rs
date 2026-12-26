//! Structs of parameters, for rules and for frame functions, and functions that several scenes share.

use thrum::prelude::*;

#[derive(Resource)]
struct Score(u32);

#[derive(Resource, Default)]
struct Seen(u32);

/// How often the shared rule has seen the walk.
#[derive(Resource)]
struct Steps(u32);

#[derive(Component)]
struct Held;

#[derive(Phase)]
enum Hours {
    Walking,
    Caught,
}

#[derive(Scene, Default)]
struct Night;

#[derive(Scene)]
struct Title;

/// Everything here reads alone, so a rule and a frame function take the same struct.
#[derive(Params)]
struct Held3d<'t> {
    held: Query<'t, Entity, With<Held>>,
    score: Option<Res<'t, Score>>,
    hours: Option<Phase<'t, Hours>>,
    tick: Tick,
}

/// Something of the screen is in it, so it is a frame function's.
#[derive(Params)]
struct Hand<'t> {
    me: Me,
    camera: Screen<'t, Camera3d>,
    shown: Shown<'t, Model>,
    held: Single<'t, Entity, With<Held>>,
    places: Query<'t, &'t Pose3d>,
    hours: Option<Phase<'t, Hours>>,
}

/// And this one says so itself, because its only field is such a struct.
#[derive(Params)]
#[params(frame)]
struct Both<'t> {
    hand: Hand<'t>,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies parameters by value"
)]
fn look(mut both: Both<'_>, all: Held3d<'_>) {
    let hand = &mut both.hand;
    assert_eq!(hand.me.player(), Player::FIRST);
    assert_eq!(*hand.held, all.held.iter().next().expect("one thing"));
    let caught = hand
        .hours
        .as_ref()
        .is_some_and(|hours| hours.is(Hours::Caught));
    hand.camera.roll = if caught { 20.0 } else { 0.0 };
    assert_eq!(hand.places.iter().count(), 1);
    hand.shown.of(*hand.held).scale(2.0);
}

#[test]
fn a_struct_of_parameters_and_what_a_scene_may_lack() -> Result {
    let share = |all: Held3d<'_>, mut seen: ResMut<'_, Seen>, steps: Option<ResMut<'_, Steps>>| {
        if let Some(mut steps) = steps {
            steps.0 += 1;
        }
        let score = all.score.as_ref().map_or(0, |score| score.0);
        let walking = all
            .hours
            .as_ref()
            .is_some_and(|hours| hours.is(Hours::Walking));
        assert!(all.held.iter().count() == 1 && all.tick.dt() > 0);
        seen.0 = score + u32::from(walking);
    };
    let spawn = |mut entities: Entities<'_>| {
        entities.spawn((Transform3d::ORIGIN, Model::sphere(1), Held));
    };
    let mut game = Game::new("Bundles")
        .resource(Seen::default())
        .scene(move |scene: &mut Scene<Night>| {
            scene.resource(Score(4));
            scene.resource(Steps(0));
            scene.phases(Hours::Walking);
            scene.on_enter(spawn);
            scene.camera(Camera3d::looking_at([0.0, 1.0, 5.0], [0.0; 3]));
            scene.rules(share);
            scene.each_frame(look);
        })
        .scene(move |scene: &mut Scene<Title>| {
            scene.on_enter(spawn);
            scene.rules(share);
            scene.each_frame(look);
            scene.camera(Camera3d::looking_at([0.0, 1.0, 5.0], [0.0; 3]));
        })
        .test()?;
    game.step()?;
    game.screen().picture(true)?;
    assert_eq!(game.resource::<Seen>()?.0, 5);
    assert_eq!(game.resource::<Steps>()?.0, 1);
    game.step()?;
    assert_eq!(game.resource::<Steps>()?.0, 2);
    game.go_to(Title)?;
    game.step()?;
    game.screen().picture(true)?;
    assert_eq!(game.resource::<Seen>()?.0, 0);
    Ok(())
}
