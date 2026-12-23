//! A frame function turns, squashes, mirrors and fades a sprite, and draws sprites that are
//! no entity, with one call each (RENDER-2D WP9). The test screen reports each for the picture
//! that made it, and the world never sees any of it.

use std::{
    cell::Cell,
    f32::consts::FRAC_PI_2,
    sync::{Arc, Mutex},
};

use thrum::prelude::*;
use thrum::{DrawnSprite, SpriteLook, TestGame};

const BODY: SpriteAsset = SpriteAsset::new("looks/body");
const MARK: SpriteAsset = SpriteAsset::new("looks/mark");

#[derive(Component)]
struct Dressed;

#[derive(Component)]
struct Ghost;

thread_local! {
    /// What the frame functions do in the next picture. The test sets it between pictures;
    /// it is neither world nor screen state, so the world digest never sees it.
    static PLAN: Cell<Plan> = Cell::default();
}

/// What the frame functions do in the next picture.
#[derive(Clone, Copy, Default)]
struct Plan {
    dress: bool,
    alpha: Option<f32>,
    draws: u32,
    lasting: bool,
}

fn walk(mut bodies: Query<'_, &mut Transform2d, With<Dressed>>) {
    for at in &mut bodies {
        at.position.x += num(0.25);
        at.turn = at.turn + Angle::degrees(3);
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]
fn dress(
    bodies: Query<'_, Entity, With<Dressed>>,
    ghosts: Query<'_, Entity, With<Ghost>>,
    mut shown: Shown<'_, Sprite>,
) {
    let plan = PLAN.get();
    for entity in &bodies {
        let mut sprite = shown.of(entity);
        if plan.dress {
            sprite.turn(FRAC_PI_2);
            sprite.scale_xy(2.0, 0.5);
            sprite.flip_x(true);
            sprite.flip_y(true);
            sprite.alpha(0.5);
        }
        if let Some(alpha) = plan.alpha {
            sprite.alpha(alpha);
        }
    }
    if let Some(alpha) = plan.alpha {
        for entity in &ghosts {
            shown.of(entity).alpha(alpha);
        }
    }
}

fn draw(mut draw: Draw2d<'_>) {
    let mut plan = PLAN.get();
    for index in 0..plan.draws {
        let sprite = draw
            .sprite(MARK, vec2(index, 1))
            .turn(FRAC_PI_2)
            .scale_xy(2.0, 0.5)
            .flip_x(true)
            .flip_y(true)
            .tint(Color::rgb(1.0, 0.5, 0.25))
            .alpha(0.5)
            .layer(-1);
        if plan.lasting {
            sprite.lasting(seconds(0.4));
        }
    }
    if plan.lasting {
        plan.draws = 0;
        PLAN.set(plan);
    }
}

fn bodies(mut entities: Entities<'_>) {
    entities.spawn((Transform2d::at(1, 2), Sprite::new(BODY).layer(3), Dressed));
    entities.spawn((
        Transform2d::at(-1, 2),
        Sprite::new(BODY).tint(Color::rgba(1.0, 1.0, 1.0, 0.5)),
        Ghost,
    ));
}

fn scene(scene: &mut Scene) {
    scene.camera(Camera2d::exactly(8.0, 4.0));
    scene.on_enter(bodies);
    scene.rules(walk);
    scene.each_frame(dress);
    scene.each_frame(draw);
}

fn game(capacity: u32) -> Result<TestGame> {
    PLAN.set(Plan::default());
    Game::new("Sprite looks")
        .component::<Ghost>()
        .max_entities(capacity)
        .scene(scene)
        .test()
}

fn plan(_: &mut TestGame, plan: Plan) {
    PLAN.set(plan);
}

fn own(alpha: f32) -> SpriteLook {
    SpriteLook {
        asset: BODY,
        turn: 0.0,
        scale: [1.0; 2],
        flip_x: false,
        flip_y: false,
        tint: Color::rgba(1.0, 1.0, 1.0, alpha),
        alpha,
        layer: 0,
        unlit: false,
        glow: 0.0,
    }
}

#[test]
fn a_dressed_sprite_reports_every_value_for_its_picture_and_its_own_after() -> Result {
    let mut game = game(16)?;
    let body = game.single::<With<Dressed>>()?;
    let ghost = game.single::<With<Ghost>>()?;
    plan(
        &mut game,
        Plan {
            dress: true,
            ..Plan::default()
        },
    );
    game.screen().picture(true)?;
    let dressed = game.screen().sprite_look(body).expect("a sprite");
    assert_eq!(
        dressed,
        SpriteLook {
            turn: FRAC_PI_2,
            scale: [2.0, 0.5],
            flip_x: true,
            flip_y: true,
            alpha: 0.5,
            layer: 3,
            ..own(1.0)
        }
    );
    assert_eq!(game.screen().sprite_look(ghost), Some(own(0.5)));

    plan(&mut game, Plan::default());
    game.screen().picture(true)?;
    assert_eq!(
        game.screen().sprite_look(body),
        Some(SpriteLook {
            layer: 3,
            ..own(1.0)
        })
    );
    assert_eq!(game.screen().sprite_look(ghost), Some(own(0.5)));
    Ok(())
}

#[test]
fn a_drawn_sprite_reports_every_value_and_lasts_one_picture() -> Result {
    let mut game = game(16)?;
    plan(
        &mut game,
        Plan {
            draws: 2,
            ..Plan::default()
        },
    );
    game.screen().picture(true)?;
    let drawn = game.screen().drawn_sprites();
    let look = SpriteLook {
        asset: MARK,
        turn: FRAC_PI_2,
        scale: [2.0, 0.5],
        flip_x: true,
        flip_y: true,
        tint: Color::rgb(1.0, 0.5, 0.25),
        alpha: 0.5,
        layer: -1,
        unlit: false,
        glow: 0.0,
    };
    let at = |x: i32| DrawnSprite {
        at: vec2(x, 1),
        look,
    };
    assert_eq!(drawn, [at(0), at(1)]);

    plan(&mut game, Plan::default());
    game.screen().picture(true)?;
    assert_eq!(game.screen().drawn_sprites(), []);
    // A discarded picture's draw is not carried into the next one.
    plan(
        &mut game,
        Plan {
            draws: 1,
            ..Plan::default()
        },
    );
    game.screen().picture(false)?;
    plan(&mut game, Plan::default());
    game.screen().picture(true)?;
    assert_eq!(game.screen().drawn_sprites(), []);
    Ok(())
}

#[test]
fn a_lasting_drawn_sprite_runs_from_its_first_submitted_picture_through_a_pause() -> Result {
    let mut game = game(16)?;
    plan(
        &mut game,
        Plan {
            draws: 1,
            lasting: true,
            ..Plan::default()
        },
    );
    // Drawn into a picture that is discarded: its time has not started.
    game.screen().picture(false)?;
    assert_eq!(game.screen().drawn_sprites().len(), 1);
    game.screen().advance(seconds(0.5))?;
    assert_eq!(game.screen().drawn_sprites().len(), 1);
    // First submitted picture: 0.4 s of the screen's clock from here.
    game.screen().picture(true)?;
    game.pause();
    game.step()?;
    for (step, shown) in [
        (0.1, true),
        (0.2, true),
        (0.09, true),
        (0.02, false),
        (0.5, false),
    ] {
        game.screen().advance(seconds(step))?;
        assert_eq!(
            game.screen().drawn_sprites().len(),
            usize::from(shown),
            "after {step}"
        );
        game.screen().picture(true)?;
        assert_eq!(
            game.screen().drawn_sprites().len(),
            usize::from(shown),
            "after {step}"
        );
    }
    Ok(())
}

#[test]
fn the_alpha_a_frame_function_sets_multiplies_the_entity_colour_and_is_clamped() -> Result {
    let mut game = game(16)?;
    let body = game.single::<With<Dressed>>()?;
    let ghost = game.single::<With<Ghost>>()?;
    for (alpha, body_alpha, ghost_alpha) in [
        (0.5, 0.5, 0.25),
        (1.5, 1.0, 0.5),
        (-1.0, 0.0, 0.0),
        (f32::NAN, 1.0, 0.5),
    ] {
        plan(
            &mut game,
            Plan {
                alpha: Some(alpha),
                ..Plan::default()
            },
        );
        game.screen().picture(true)?;
        let mut shown = |entity| game.screen().sprite_look(entity).expect("a sprite").alpha;
        let pair = (shown(body), shown(ghost));
        assert_eq!(pair, (body_alpha, ghost_alpha), "alpha {alpha}");
    }
    // A colour's own opacity is clamped too.
    assert_eq!(Color::rgba(1.0, 1.0, 1.0, 1.5), Color::WHITE);
    assert_eq!(
        Color::rgba(1.0, 1.0, 1.0, -1.0),
        Color::rgba(1.0, 1.0, 1.0, 0.0)
    );
    Ok(())
}

#[test]
fn a_draw_past_the_scene_limit_is_dropped_and_named_while_the_others_stand() -> Result {
    let mut game = game(4)?;
    plan(
        &mut game,
        Plan {
            draws: 6,
            ..Plan::default()
        },
    );
    game.screen().picture(true)?;
    let drawn = game.screen().drawn_sprites();
    assert_eq!(
        drawn.iter().map(|sprite| sprite.at).collect::<Vec<_>>(),
        (0..4).map(|x| vec2(x, 1)).collect::<Vec<_>>()
    );
    let named = |game: &mut TestGame| {
        game.screen()
            .diagnostics()
            .iter()
            .filter(|message| message.contains("Draw2d::sprite") && message.contains("limit of 4"))
            .count()
    };
    assert_eq!(named(&mut game), 1, "{:?}", game.screen().diagnostics());
    // Named once for a run of refusals, and again after a picture that refused none.
    game.screen().picture(true)?;
    assert_eq!(named(&mut game), 1);
    plan(
        &mut game,
        Plan {
            draws: 4,
            ..Plan::default()
        },
    );
    game.screen().picture(true)?;
    assert_eq!(game.screen().drawn_sprites().len(), 4);
    plan(
        &mut game,
        Plan {
            draws: 5,
            ..Plan::default()
        },
    );
    game.screen().picture(true)?;
    assert_eq!(named(&mut game), 2);
    Ok(())
}

#[test]
fn the_world_after_120_ticks_is_the_same_without_the_frame_functions() -> Result {
    fn plain(scene: &mut Scene) {
        scene.camera(Camera2d::exactly(8.0, 4.0));
        scene.on_enter(bodies);
        scene.rules(walk);
    }
    let mut dressed = game(16)?;
    let mut bare = Game::new("Sprite looks")
        .component::<Ghost>()
        .max_entities(16)
        .scene(plain)
        .test()?;
    plan(
        &mut dressed,
        Plan {
            dress: true,
            alpha: Some(0.3),
            draws: 3,
            lasting: false,
        },
    );
    for _ in 0..120 {
        dressed.step()?;
        dressed.screen().advance(seconds(1.0 / 60.0))?;
        dressed.screen().picture(true)?;
        bare.step()?;
    }
    assert_eq!(dressed.screen().drawn_sprites().len(), 3);
    assert_eq!(dressed.digest(), bare.digest());
    Ok(())
}

/// Between ticks a badge goes round with the body it is attached to, moves as a frame function
/// moves the body and is where its `Pose2d` says.
#[test]
fn an_attached_sprite_goes_with_its_parent() -> Result {
    fn spin(mut bodies: Query<'_, &mut Transform2d, With<Dressed>>) {
        for at in &mut bodies {
            at.position.x += num(1.0);
            at.turn = at.turn + Angle::degrees(90);
        }
    }

    let undressed = Arc::new(Mutex::new([0.0; 2]));
    let kept = Arc::clone(&undressed);
    let see = move |badges: Query<'_, &Pose2d, With<Ghost>>| {
        for badge in &badges {
            *kept.lock().expect("a pose") = badge.position;
        }
    };
    let lift = |bodies: Query<'_, Entity, With<Dressed>>, mut shown: Shown<'_, Sprite>| {
        for body in &bodies {
            shown.of(body).offset([0.0, 3.0]);
        }
    };
    let mut game = Game::new("badge")
        .component::<Dressed>()
        .component::<Ghost>()
        .tick_rate(10)
        .scene(|scene: &mut Scene| {
            scene.rules(spin);
            scene.each_frame((see, lift));
        })
        .test()?;
    let body = game.spawn((Transform2d::ORIGIN, Sprite::new(BODY), Dressed))?;
    let badge = game.run(move |mut entities: Entities<'_>| {
        let badge = entities.spawn((Transform2d::ORIGIN, Sprite::new(MARK), Ghost));
        let out = Transform2d::at(2, 0);
        entities.attach(badge).to(body).keep_local(out);
        badge
    })?;
    game.step_ticks(2)?;
    for _ in 0..4 {
        game.screen().advance(seconds(0.025))?;
        let screen = game.screen();
        let [x, y] = screen.sprite_pose(body).expect("a body").position;
        let badge = screen.sprite_pose(badge).expect("a badge").position;
        let out = (badge[0] - x).hypot(badge[1] - y);
        assert!((out - 2.0).abs() < 1e-3, "{out} from the body");
        let undressed = *undressed.lock().expect("a pose");
        assert!(
            (undressed[0] - badge[0]).abs() < 1e-3,
            "{undressed:?} {badge:?}"
        );
        assert!(
            (undressed[1] + 3.0 - badge[1]).abs() < 1e-3,
            "{undressed:?} {badge:?}"
        );
    }
    Ok(())
}
