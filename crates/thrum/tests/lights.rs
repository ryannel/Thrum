//! A scene made night with one line and a lamp with one component (RENDER-2D WP13). A rule
//! lights, changes and puts out a `Light2d`; a frame function flickers and hides it, draws a
//! light with no entity and sets the screen's ambient colour. The test screen reports each
//! picture's ambient colour and lights, at the poses that picture shows, and the world never
//! sees anything a frame function did.

use std::{
    cell::Cell,
    f32::consts::{FRAC_PI_2, TAU},
};

use thrum::prelude::*;
use thrum::{LightLook, TestGame};

const BODY: SpriteAsset = SpriteAsset::new("lights/body");
/// Ticks a second: one tick is 0.125 s, so pictures at 0.25 and 0.75 between two ticks are
/// exact on the screen's clock.
const RATE: u32 = 8;
/// How far the lamp walks each tick, in world units.
const STRIDE: f32 = 8.0;
const WARM: Color = Color::rgb(1.0, 0.8, 0.5);

/// The lamp the rule lights.
#[derive(Component)]
struct Lamp;

/// What the lamplighter rule does at the next tick.
#[derive(Resource, Default)]
enum Order {
    #[default]
    Wait,
    LightRound,
    LightCone,
    PutOut,
}

thread_local! {
    /// What the frame functions do in the next picture. The test sets it between pictures; it
    /// is neither world nor screen state, so the world digest never sees it.
    static PLAN: Cell<Plan> = Cell::default();
}

#[derive(Clone, Copy, Default)]
struct Plan {
    strength: Option<f32>,
    radius: Option<f32>,
    hide: bool,
    draw: bool,
    lasting: bool,
    extra: u32,
    ambient: Option<Color>,
}

fn walk(mut lamps: Query<'_, &mut Transform2d, With<Lamp>>) {
    for at in &mut lamps {
        at.position.x += num(STRIDE);
        at.turn = at.turn + Angle::degrees(90);
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies rule parameters by value"
)]
fn lamplighter(
    mut order: ResMut<'_, Order>,
    lamps: Query<'_, Entity, With<Lamp>>,
    mut entities: Entities<'_>,
) {
    for lamp in &lamps {
        match *order {
            Order::Wait => {}
            Order::LightRound => {
                entities.insert(lamp, Light2d::point(WARM, 4).inner(1));
            }
            Order::LightCone => entities.insert(
                lamp,
                Light2d::cone(Color::WHITE, 12, Angle::degrees(60)).strength(2),
            ),
            Order::PutOut => entities.remove::<Light2d>(lamp),
        }
    }
    *order = Order::Wait;
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]
fn flicker(lamps: Query<'_, Entity, With<Lamp>>, mut shown: Shown<'_, Light2d>) {
    let plan = PLAN.get();
    for lamp in &lamps {
        let mut light = shown.of(lamp);
        if let Some(strength) = plan.strength {
            light = light.strength(strength);
        }
        if let Some(radius) = plan.radius {
            light = light.radius(radius);
        }
        if plan.hide {
            light.hide();
        }
    }
}

fn flash(mut draw: Draw2d<'_>, mut lighting: Screen<'_, Lighting2d>) {
    let mut plan = PLAN.get();
    if plan.draw {
        let light = draw.light(Light2d::point(Color::WHITE, 30).strength(3), vec2(0, 10));
        if plan.lasting {
            light.lasting(seconds(0.4));
            plan.draw = false;
        }
    }
    for index in 0..plan.extra {
        let _ = draw.light(Light2d::point(WARM, 2), vec2(index, -5));
    }
    if let Some(ambient) = plan.ambient.take() {
        lighting.ambient = ambient;
    }
    PLAN.set(plan);
}

fn bodies(mut entities: Entities<'_>) {
    entities.spawn((Transform2d::at(0, 0), Lamp, Sprite::new(BODY)));
    entities.spawn((Transform2d::at(3, 0), Sprite::new(BODY).unlit()));
    entities.spawn((Transform2d::at(-3, 0), Sprite::new(BODY).glow(0.75).unlit()));
}

fn night(scene: &mut Scene) {
    scene.lighting(Lighting2d::ambient(Color::NIGHT).lights(4));
    scene.camera(Camera2d::exactly(32.0, 16.0));
    scene.resource(Order::Wait);
    scene.on_enter(bodies);
    scene.rules((lamplighter, walk));
    scene.each_frame(flicker);
    scene.each_frame(flash);
}

fn game(scene: fn(&mut Scene)) -> Result<TestGame> {
    PLAN.set(Plan::default());
    Game::new("Lights")
        .component::<Lamp>()
        .max_entities(16)
        .tick_rate(RATE)
        .scene(scene)
        .test()
}

/// Run the order at the next tick, then show a picture at the given fraction past it.
fn tick_to(game: &mut TestGame, order: Order, fraction: f64) -> Result {
    game.set_resource(order)?;
    game.step()?;
    game.screen().advance(seconds(fraction / f64::from(RATE)))?;
    Ok(())
}

fn lamp_light(game: &mut TestGame) -> Option<LightLook> {
    let lamp = game.single::<With<Lamp>>().ok()?;
    game.screen()
        .lights()
        .into_iter()
        .find(|light| light.entity == Some(lamp))
}

fn plan(plan: Plan) {
    PLAN.set(plan);
}

#[test]
fn a_rule_lights_changes_and_puts_out_a_lamp_reported_at_the_pose_each_picture_shows() -> Result {
    let mut game = game(night)?;
    let lamp = game.single::<With<Lamp>>()?;
    game.screen().picture(true)?;
    assert_eq!(game.screen().ambient(), Some(Color::NIGHT));
    assert_eq!(game.screen().lights(), []);

    // Lit by the rule at the first tick. Between the two ticks the lamp has walked from 0 to
    // 8: a quarter and three quarters of the way along.
    tick_to(&mut game, Order::LightRound, 0.25)?;
    let start = 0.0;
    let round = lamp_light(&mut game).expect("the lit lamp");
    assert_eq!(
        round,
        LightLook {
            entity: Some(lamp),
            at: [start + 2.0, 0.0],
            color: WARM,
            strength: 1.0,
            radius: 4.0,
            inner: 1.0,
            cone: None,
        }
    );
    game.screen().advance(seconds(0.0625))?;
    assert_eq!(
        lamp_light(&mut game).expect("the lit lamp").at,
        [start + 6.0, 0.0]
    );

    // Changed by the rule into a cone, which points along its entity's turn as this picture
    // shows it: the lamp turns a quarter each tick.
    // At the second tick it turns from a quarter to a half turn.
    tick_to(&mut game, Order::LightCone, 0.25)?;
    let cone = lamp_light(&mut game).expect("the cone");
    assert_eq!(cone.at, [STRIDE + 0.25 * STRIDE, 0.0]);
    let expected = FRAC_PI_2 + 0.25 * FRAC_PI_2;
    let found = cone.cone.expect("a cone").direction;
    let apart = (found - expected + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
    assert!(
        apart.abs() < 1e-5,
        "cone along {found}, the turn is {expected}"
    );
    assert!((cone.cone.expect("a cone").angle - TAU / 6.0).abs() < 1e-5);
    assert_eq!(
        (cone.strength, cone.radius, cone.color),
        (2.0, 12.0, Color::WHITE)
    );

    // Put out by the rule.
    tick_to(&mut game, Order::PutOut, 0.25)?;
    assert_eq!(lamp_light(&mut game), None);
    assert_eq!(game.screen().lights(), []);
    Ok(())
}

#[test]
fn a_frame_function_dresses_a_light_for_its_picture_then_the_light_shows_its_own() -> Result {
    let mut game = game(night)?;
    tick_to(&mut game, Order::LightRound, 0.5)?;
    plan(Plan {
        strength: Some(0.5),
        radius: Some(0.5),
        ..Plan::default()
    });
    game.screen().picture(true)?;
    let dressed = lamp_light(&mut game).expect("the lamp");
    assert_eq!(
        (dressed.strength, dressed.radius, dressed.inner),
        (0.5, 0.5, 0.5)
    );
    plan(Plan::default());
    game.screen().picture(true)?;
    let own = lamp_light(&mut game).expect("the lamp");
    assert_eq!((own.strength, own.radius, own.inner), (1.0, 4.0, 1.0));
    plan(Plan {
        hide: true,
        ..Plan::default()
    });
    game.screen().picture(true)?;
    assert_eq!(lamp_light(&mut game), None);
    plan(Plan::default());
    game.screen().picture(true)?;
    assert!(lamp_light(&mut game).is_some());
    // The world's light was never touched.
    let lamp = game.single::<With<Lamp>>()?;
    assert_eq!(game.get::<Light2d>(lamp)?, Light2d::point(WARM, 4).inner(1));
    Ok(())
}

#[test]
fn a_drawn_light_lasts_its_picture_or_its_time_from_its_first_submitted_picture() -> Result {
    let mut game = game(night)?;
    let drawn = |game: &mut TestGame| {
        game.screen()
            .lights()
            .into_iter()
            .filter(|light| light.entity.is_none() && light.radius > 29.0)
            .count()
    };
    plan(Plan {
        draw: true,
        ..Plan::default()
    });
    game.screen().picture(true)?;
    let light = game.screen().lights()[0];
    assert_eq!(
        light,
        LightLook {
            entity: None,
            at: [0.0, 10.0],
            color: Color::WHITE,
            strength: 3.0,
            radius: 30.0,
            inner: 0.0,
            cone: None,
        }
    );
    plan(Plan::default());
    game.screen().picture(true)?;
    assert_eq!(drawn(&mut game), 0);

    plan(Plan {
        draw: true,
        lasting: true,
        ..Plan::default()
    });
    // Drawn into a discarded picture: its time has not started.
    game.screen().picture(false)?;
    game.screen().advance(seconds(0.5))?;
    assert_eq!(drawn(&mut game), 1);
    // First submitted picture: 0.4 s of the screen's clock from here, through a pause.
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
        assert_eq!(drawn(&mut game), usize::from(shown), "after {step}");
        game.screen().picture(true)?;
    }
    Ok(())
}

#[test]
fn the_ambient_colour_stays_until_set_again_and_is_the_scenes_own_when_entered_again() -> Result {
    let mut game = game(night)?;
    game.screen().picture(true)?;
    assert_eq!(game.screen().ambient(), Some(Color::NIGHT));
    plan(Plan {
        ambient: Some(Color::WHITE),
        ..Plan::default()
    });
    game.screen().picture(true)?;
    assert_eq!(game.screen().ambient(), Some(Color::WHITE));
    // No frame function sets it now: it stays.
    for _ in 0..3 {
        game.step()?;
        game.screen().picture(true)?;
        assert_eq!(game.screen().ambient(), Some(Color::WHITE));
    }
    let dusk = Color::rgb(0.3, 0.2, 0.4);
    plan(Plan {
        ambient: Some(dusk),
        ..Plan::default()
    });
    game.screen().picture(true)?;
    assert_eq!(game.screen().ambient(), Some(dusk));
    game.go_to(())?;
    game.screen().picture(true)?;
    assert_eq!(game.screen().ambient(), Some(Color::NIGHT));
    Ok(())
}

#[test]
fn a_light_past_the_scenes_count_is_dropped_and_named_while_the_others_stand() -> Result {
    let mut game = game(night)?;
    tick_to(&mut game, Order::LightRound, 0.5)?;
    let named = |game: &mut TestGame| {
        game.screen()
            .diagnostics()
            .iter()
            .filter(|message| message.contains("Light2d") && message.contains("count of 4"))
            .count()
    };
    // The lamp and three drawn lights fill the count of four; two more are dropped.
    plan(Plan {
        extra: 5,
        ..Plan::default()
    });
    game.screen().picture(true)?;
    let lights = game.screen().lights();
    assert_eq!(lights.len(), 4);
    assert!(lamp_light(&mut game).is_some());
    assert_eq!(
        lights[1..].iter().map(|light| light.at).collect::<Vec<_>>(),
        [[0.0, -5.0], [1.0, -5.0], [2.0, -5.0]]
    );
    assert_eq!(named(&mut game), 1, "{:?}", game.screen().diagnostics());
    // Named once for a run of pictures that drop lights, and again after one that drops none.
    game.screen().picture(true)?;
    assert_eq!(named(&mut game), 1);
    plan(Plan {
        extra: 3,
        ..Plan::default()
    });
    game.screen().picture(true)?;
    assert_eq!(game.screen().lights().len(), 4);
    plan(Plan {
        extra: 4,
        ..Plan::default()
    });
    game.screen().picture(true)?;
    assert_eq!(named(&mut game), 2);
    Ok(())
}

#[test]
fn a_scene_that_is_not_lit_reports_no_light_and_names_the_first_light2d_once() -> Result {
    fn plain(scene: &mut Scene) {
        scene.camera(Camera2d::exactly(32.0, 16.0));
        scene.resource(Order::Wait);
        scene.on_enter(bodies);
        scene.rules((lamplighter, walk));
        scene.each_frame(flicker);
        scene.each_frame(flash);
    }
    let mut game = game(plain)?;
    let named = |game: &mut TestGame| {
        game.screen()
            .diagnostics()
            .iter()
            .filter(|message| message.contains("Light2d") && message.contains("not lit"))
            .count()
    };
    game.screen().picture(true)?;
    assert_eq!(named(&mut game), 0);
    plan(Plan {
        draw: true,
        ambient: Some(Color::WHITE),
        ..Plan::default()
    });
    tick_to(&mut game, Order::LightRound, 0.5)?;
    assert_eq!(game.screen().ambient(), None);
    assert_eq!(game.screen().lights(), []);
    assert_eq!(named(&mut game), 1, "{:?}", game.screen().diagnostics());
    let message = game
        .screen()
        .diagnostics()
        .iter()
        .find(|message| message.contains("not lit"))
        .cloned()
        .unwrap_or_default();
    assert!(message.contains("scene.lighting"), "{message}");
    for order in [Order::LightCone, Order::Wait] {
        tick_to(&mut game, order, 0.5)?;
        assert_eq!(game.screen().lights(), []);
    }
    assert_eq!(named(&mut game), 1);
    Ok(())
}

#[test]
fn sprites_marked_unlit_and_given_a_glow_say_so_and_a_glow_is_clamped() -> Result {
    let mut game = game(night)?;
    game.screen().picture(true)?;
    let mut looks = game
        .find::<With<Sprite>>()
        .into_iter()
        .map(|entity| {
            let look = game.screen().sprite_look(entity).expect("a sprite");
            (look.unlit, look.glow)
        })
        .collect::<Vec<_>>();
    looks.sort_by(|a, b| a.partial_cmp(b).expect("ordered"));
    assert_eq!(looks, [(false, 0.0), (true, 0.0), (true, 0.75)]);
    assert_eq!(Sprite::new(BODY).glow(1.5), Sprite::new(BODY).glow(1.0));
    assert_eq!(Sprite::new(BODY).glow(-1.0), Sprite::new(BODY));
    Ok(())
}

#[test]
fn the_world_after_120_ticks_is_the_same_without_the_frame_functions_and_not_when_unlit() -> Result
{
    fn bare(scene: &mut Scene) {
        scene.lighting(Lighting2d::ambient(Color::NIGHT).lights(4));
        scene.camera(Camera2d::exactly(32.0, 16.0));
        scene.resource(Order::Wait);
        scene.on_enter(bodies);
        scene.rules((lamplighter, walk));
    }
    let mut dressed = game(night)?;
    let mut plain = game(bare)?;
    let mut dark = game(bare)?;
    plan(Plan {
        strength: Some(0.3),
        radius: Some(2.0),
        draw: true,
        extra: 6,
        ambient: Some(Color::WHITE),
        ..Plan::default()
    });
    for tick in 0..120 {
        let order = || {
            if tick == 10 {
                Order::LightRound
            } else {
                Order::Wait
            }
        };
        dressed.set_resource(order())?;
        plain.set_resource(order())?;
        dressed.step()?;
        dressed.screen().advance(seconds(1.0 / 60.0))?;
        dressed.screen().picture(true)?;
        plain.step()?;
        dark.step()?;
    }
    assert_ne!(dressed.screen().lights(), []);
    assert_eq!(dressed.digest(), plain.digest());
    assert_ne!(dressed.digest(), dark.digest());
    Ok(())
}
