use thrum::{Device, prelude::*};

#[derive(Actions)]
struct ArenaControls {
    #[bind(Keys::WASD, Touch::stick())]
    walk: Stick,
    #[bind(Key::Space, Touch::button("Jump"))]
    jump: Button,
    #[bind(Key::F, Touch::button("Dash"))]
    dash: Button,
    #[bind(Mouse::look_x(), Touch::look_x())]
    look: Heading,
}

#[derive(Actions)]
struct RunnerControls {
    #[bind(Keys::A_D, Touch::stick_x())]
    run: Axis,
    #[bind(Key::Space, Touch::button("Jump"))]
    jump: Button,
}

#[derive(Resource, Default)]
struct Sampled {
    walk: Vec2,
    run: Num,
    jump_pressed: u32,
    jump_held: bool,
    jump_released: u32,
    dash_pressed: u32,
    heading: Angle,
    moved: Vec2,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rules receive Inputs and ResMut by value"
)]
fn record_arena(inputs: Inputs<'_, ArenaControls>, mut sampled: ResMut<'_, Sampled>) {
    let map = inputs.of(Player::FIRST);
    sampled.walk = Vec2::from(map.walk);
    if map.jump.pressed {
        sampled.jump_pressed += 1;
    }
    sampled.jump_held = map.jump.held;
    if map.jump.released {
        sampled.jump_released += 1;
    }
    if map.dash.pressed {
        sampled.dash_pressed += 1;
    }
    sampled.heading = map.look.angle();
    sampled.moved += map.walk * num(0.5);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rules receive Inputs and ResMut by value"
)]
fn record_runner(inputs: Inputs<'_, RunnerControls>, mut sampled: ResMut<'_, Sampled>) {
    let map = inputs.of(Player::FIRST);
    sampled.run = Num::from(map.run);
    if map.jump.pressed {
        sampled.jump_pressed += 1;
    }
    sampled.jump_held = map.jump.held;
}

fn arena_game() -> Game {
    Game::new("TouchArena")
        .resource(Sampled::default())
        .scene(|scene: &mut Scene| {
            scene.rules(record_arena);
        })
}

fn runner_game() -> Game {
    Game::new("TouchRunner")
        .resource(Sampled::default())
        .scene(|scene: &mut Scene| {
            scene.rules(record_runner);
        })
}

#[test]
fn thumb_places_stick_drags_to_edge_turns_with_second_finger_and_hides_on_lift() {
    let mut game = arena_game().test().unwrap();
    // Portrait iPhone viewport with status bar / dynamic island and home indicator safe areas.
    game.screen()
        .touch_viewport([393.0, 852.0], [0.0, 59.0, 0.0, 34.0]);
    assert_eq!(game.screen().touch_stick_position(), None);

    // 1. Thumb landing on the left half places the stick right there.
    let origin = [110.0_f32, 620.0_f32];
    game.screen().touch_down(1, origin[0], origin[1]);
    assert_eq!(game.screen().touch_stick_position(), Some(origin));

    let radius = game.screen().touch_stick_radius();
    assert!((44.0..=68.0).contains(&radius));

    // 2. Dragging halfway fills the stick partway; dragging past the edge clamps at unit length.
    game.screen()
        .touch_move(1, origin[0] + radius * 0.5, origin[1]);
    game.step().unwrap();
    let half = game.resource::<Sampled>().unwrap();
    assert!(half.walk.x > num(0.45) && half.walk.x < num(0.55));
    assert_eq!(half.walk.y, Num::ZERO);

    // Drag well beyond the stick's ring edge diagonally (right + up on screen => +X, +Y).
    game.screen()
        .touch_move(1, origin[0] + radius * 3.0, origin[1] - radius * 3.0);
    game.step().unwrap();
    let edge = game.resource::<Sampled>().unwrap();
    assert!(edge.walk.x > num(0.68) && edge.walk.x < num(0.73));
    assert!(edge.walk.y > num(0.68) && edge.walk.y < num(0.73));
    assert!(edge.walk.length_squared() <= Num::ONE + num(0.01));
    assert_eq!(edge.heading, Angle::ZERO);

    // 3. A second finger on the right half turns heading while the first still walks.
    game.screen().touch_down(2, 280.0, 420.0);
    game.screen().touch_move(2, 340.0, 420.0);
    game.step().unwrap();
    let turning = game.resource::<Sampled>().unwrap();
    assert!(turning.walk.x > num(0.68), "first finger must keep walking");
    assert!(turning.walk.y > num(0.68), "first finger must keep walking");
    assert_ne!(
        turning.heading,
        Angle::ZERO,
        "second finger must turn heading"
    );
    let turned_angle = turning.heading;

    // 4. Lifting the thumb releases and hides the stick while the second finger stays independent.
    game.screen().touch_up(1, origin[0] + radius, origin[1]);
    assert_eq!(game.screen().touch_stick_position(), None);
    game.step().unwrap();
    let lifted = game.resource::<Sampled>().unwrap();
    assert_eq!(lifted.walk, Vec2::ZERO);
    assert_eq!(lifted.heading, turned_angle);

    game.screen().touch_up(2, 340.0, 420.0);
}

#[test]
fn second_finger_on_the_stick_half_never_turns_heading() {
    let mut game = arena_game().test().unwrap();
    game.screen()
        .touch_viewport([393.0, 852.0], [0.0, 59.0, 0.0, 34.0]);
    let origin = [110.0_f32, 620.0_f32];
    game.screen().touch_down(1, origin[0], origin[1]);
    let radius = game.screen().touch_stick_radius();
    game.screen()
        .touch_move(1, origin[0] + radius * 0.5, origin[1]);
    game.step().unwrap();

    // A palm brush on the stick's own (left) half while the thumb walks,
    // dragged far sideways, neither turns the heading nor moves the stick.
    game.screen().touch_down(2, 60.0, 400.0);
    game.screen().touch_move(2, 180.0, 400.0);
    game.step().unwrap();
    let brushed = game.resource::<Sampled>().unwrap();
    assert_eq!(
        brushed.heading,
        Angle::ZERO,
        "stick-half contact turned heading"
    );
    assert!(brushed.walk.x > num(0.45) && brushed.walk.x < num(0.55));
    assert_eq!(game.screen().touch_stick_position(), Some(origin));
    game.screen().touch_up(2, 180.0, 400.0);

    // The other half still turns the heading.
    game.screen().touch_down(3, 280.0, 420.0);
    game.screen().touch_move(3, 340.0, 420.0);
    game.step().unwrap();
    assert_ne!(game.resource::<Sampled>().unwrap().heading, Angle::ZERO);
}

#[test]
fn stick_x_axis_scales_with_horizontal_thumb_drag_and_resets_on_lift() {
    let mut game = runner_game().test().unwrap();
    game.screen()
        .touch_viewport([393.0, 852.0], [0.0, 59.0, 0.0, 34.0]);

    let origin = [100.0_f32, 620.0_f32];
    game.screen().touch_down(1, origin[0], origin[1]);
    assert_eq!(game.screen().touch_stick_position(), Some(origin));
    let radius = game.screen().touch_stick_radius();

    // Drag left by half radius -> ~ -0.5.
    game.screen()
        .touch_move(1, origin[0] - radius * 0.5, origin[1]);
    game.step().unwrap();
    let left_half = game.resource::<Sampled>().unwrap();
    assert!(left_half.run < num(-0.45) && left_half.run > num(-0.55));

    // Drag right past edge -> clamped to +1.0.
    game.screen()
        .touch_move(1, origin[0] + radius * 3.0, origin[1]);
    game.step().unwrap();
    let right_full = game.resource::<Sampled>().unwrap();
    assert_eq!(right_full.run, Num::ONE);

    // Lift thumb -> hidden and back to 0.
    game.screen()
        .touch_up(1, origin[0] + radius * 3.0, origin[1]);
    assert_eq!(game.screen().touch_stick_position(), None);
    game.step().unwrap();
    assert_eq!(game.resource::<Sampled>().unwrap().run, Num::ZERO);
}

#[test]
fn drawn_button_presses_action_without_leaking_to_stick_or_look() {
    let mut game = arena_game().test().unwrap();
    game.screen()
        .touch_viewport([393.0, 852.0], [0.0, 59.0, 0.0, 34.0]);

    let jump = game
        .screen()
        .touch_button_center("Jump")
        .expect("Jump touch button");
    let dash = game
        .screen()
        .touch_button_center("Dash")
        .expect("Dash touch button");
    assert_ne!(jump, dash);

    // Press Jump and drag horizontally across it: must fire Jump and NOT turn heading or spawn stick.
    game.screen().touch_down(10, jump[0], jump[1]);
    game.screen().touch_move(10, jump[0] + 60.0, jump[1]);
    game.step().unwrap();
    let down = game.resource::<Sampled>().unwrap();
    assert_eq!(down.jump_pressed, 1);
    assert!(down.jump_held);
    assert_eq!(down.dash_pressed, 0);
    assert_eq!(
        down.heading,
        Angle::ZERO,
        "button drag must not leak to look"
    );
    assert_eq!(down.walk, Vec2::ZERO, "button touch must not leak to stick");
    assert_eq!(game.screen().touch_stick_position(), None);

    // Release Jump.
    game.screen().touch_up(10, jump[0] + 60.0, jump[1]);
    game.step().unwrap();
    let up = game.resource::<Sampled>().unwrap();
    assert!(!up.jump_held);
    assert_eq!(up.jump_released, 1);
    assert_eq!(up.heading, Angle::ZERO);

    // Press Dash while walking with the stick.
    game.screen().touch_down(1, 100.0, 600.0);
    game.screen().touch_move(1, 180.0, 600.0);
    game.screen().touch_down(11, dash[0], dash[1]);
    game.step().unwrap();
    let combo = game.resource::<Sampled>().unwrap();
    assert_eq!(combo.dash_pressed, 1);
    assert!(combo.walk.x > num(0.9));
    assert_eq!(combo.heading, Angle::ZERO);
}

#[test]
fn touch_controls_stay_clear_of_safe_areas_across_rotations() {
    let mut game = arena_game().test().unwrap();

    // Portrait iPhone safe areas: top 59pt (dynamic island), bottom 34pt (home indicator).
    let portrait = [393.0_f32, 852.0_f32];
    let portrait_insets = [0.0_f32, 59.0, 0.0, 34.0];
    game.screen().touch_viewport(portrait, portrait_insets);
    let r_p = game.screen().touch_stick_radius();
    // Touch right at the bottom-left edge inside the home-indicator zone: stick ring clamps clear!
    game.screen().touch_down(1, 5.0, portrait[1] - 5.0);
    let stick_p = game.screen().touch_stick_position().unwrap();
    assert!(stick_p[0] - r_p >= portrait_insets[0]);
    assert!(stick_p[1] + r_p <= portrait[1] - portrait_insets[3]);
    game.screen().touch_up(1, 5.0, portrait[1] - 5.0);

    let jump_p = game.screen().touch_button_center("Jump").unwrap();
    assert!(jump_p[0] <= portrait[0] - portrait_insets[2]);
    assert!(jump_p[1] <= portrait[1] - portrait_insets[3]);

    // Landscape iPhone safe areas: left 59pt, right 59pt, bottom 21pt.
    let landscape = [852.0_f32, 393.0_f32];
    let landscape_insets = [59.0_f32, 0.0, 59.0, 21.0];
    game.screen().touch_viewport(landscape, landscape_insets);
    let r_l = game.screen().touch_stick_radius();
    game.screen().touch_down(2, 10.0, landscape[1] - 5.0);
    let stick_l = game.screen().touch_stick_position().unwrap();
    assert!(stick_l[0] - r_l >= landscape_insets[0]);
    assert!(stick_l[1] + r_l <= landscape[1] - landscape_insets[3]);
    game.screen().touch_up(2, 10.0, landscape[1] - 5.0);

    let jump_l = game.screen().touch_button_center("Jump").unwrap();
    assert!(jump_l[0] <= landscape[0] - landscape_insets[2]);
    assert!(jump_l[1] <= landscape[1] - landscape_insets[3]);
}

/// A phone has no keys to press, so a hint names the button on the glass before the first touch.
#[test]
fn a_touch_screen_hints_at_touch_before_the_first_touch() -> Result {
    let hint = |mut ui: Ui<'_>| {
        ui.bottom_center(|ui| {
            ui.prompt(RunnerControls::JUMP).caption("Jump");
        });
    };
    let mut game = Game::new("Hint")
        .scene(move |scene: &mut Scene| {
            scene.each_frame(hint);
        })
        .test()?;
    game.screen().picture(true)?;
    assert_eq!(
        game.screen().prompts(),
        [(Device::Keys, "Space".to_owned())]
    );
    game.screen().touch_screen();
    game.screen().picture(true)?;
    let touch = [(Device::Touch, "Jump".to_owned())];
    assert_eq!(game.screen().prompts(), touch);
    // A keyboard with the tablet takes the hints over, and a touch takes them back.
    game.screen().key(Key::Space, true);
    game.screen().picture(true)?;
    assert_eq!(
        game.screen().prompts(),
        [(Device::Keys, "Space".to_owned())]
    );
    // The screen goes on being one to touch, which a player at the keys does not hear of again.
    game.screen().touch_screen();
    game.screen().picture(true)?;
    assert_eq!(game.screen().prompts()[0].0, Device::Keys);
    game.screen().touch_down(1, 20.0, 20.0);
    game.screen().picture(true)?;
    assert_eq!(game.screen().prompts(), touch);
    Ok(())
}
