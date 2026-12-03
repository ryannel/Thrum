use thrum::{PointerCapture, prelude::*};

#[derive(Actions)]
struct Walk {
    #[bind(Keys::WASD)]
    direction: Stick,
    #[bind(Mouse::look_x())]
    heading: Heading,
}

#[derive(LocalActions)]
struct Menu {
    #[bind(Key::Escape)]
    toggle: Button,
    #[bind(Key::E)]
    choose: Button,
}

#[derive(Data, Copy, Eq)]
struct Card(u32);

#[derive(Resource, Default)]
struct Award(u32, u32);

fn open(mut offers: Offers<'_, Card>) {
    offers.open(Offer::to(Player::FIRST).choices([Card(1), Card(2), Card(3)]));
}

fn take(mut offers: Offers<'_, Card>, mut awarded: ResMut<'_, Award>) {
    for answer in offers.accept() {
        awarded.0 = answer.choice.0;
        awarded.1 += 1;
    }
}

fn spawn() -> impl Spawn {
    (Transform2d::at(0, 0),)
}

fn walk(at: &mut Transform2d, actions: &Walk) {
    at.position += *actions.direction;
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies these frame and rule parameters by value"
)]
fn show(
    mut ui: Ui<'_>,
    keys: MyInput<'_, Menu>,
    mut menu: Screen<'_, bool>,
    mut offer: MyOffer<'_, Card>,
) {
    if keys.toggle.pressed {
        *menu = !*menu;
    }
    if *menu {
        ui.modal("Pause", |ui| {
            if ui.button("Resume").clicked() {
                *menu = false;
            }
            if ui.button("Choose 2").clicked() {
                offer.choose(Card(2));
            }
        })
        .pausing();
    } else {
        ui.bottom_center(|ui| {
            if ui
                .card("Choose 1", "No pause")
                .pressed_by(Menu::CHOOSE)
                .chosen()
            {
                offer.choose(Card(1));
            }
        });
    }
}

fn game() -> Result<thrum::TestGame> {
    Game::new("Modal input")
        .resource(Award::default())
        .scene(|scene: &mut Scene| {
            scene.on_enter(open);
            scene.rules(take);
            scene.players().spawn(spawn).control(walk);
            scene.each_frame(show);
        })
        .test()
}

fn press(game: &mut thrum::TestGame, key: Key) -> Result {
    game.screen().key(key, true);
    game.screen().key(key, false);
    game.screen().picture(true)
}

#[test]
fn a_modal_takes_navigation_and_releases_then_restores_the_play_context() -> Result {
    let mut game = game()?;
    assert_eq!(
        game.screen().pointer_capture(),
        Some(PointerCapture::Acquire)
    );
    game.screen().pointer_captured(true);
    press(&mut game, Key::Escape)?;
    assert_eq!(
        game.screen().pointer_capture(),
        Some(PointerCapture::Release)
    );
    game.screen().pointer_captured(false);
    game.step()?;
    let player = game.character(Player::FIRST)?;
    let position = game.get::<Transform2d>(player)?.position;
    press(&mut game, Key::Down)?;
    press(&mut game, Key::Enter)?;
    game.step()?;
    game.screen().picture(true)?;
    game.screen().picture(true)?;
    let warnings = game.screen().diagnostics().to_vec();
    assert_eq!(warnings.len(), 1);
    for text in ["Card", "waiting", "even_when_paused"] {
        assert!(warnings[0].contains(text), "{warnings:?}");
    }
    assert_eq!(game.resource::<Award>()?, Award(0, 0));
    assert_eq!(game.get::<Transform2d>(player)?.position, position);
    press(&mut game, Key::Escape)?;
    assert_eq!(
        game.screen().pointer_capture(),
        Some(PointerCapture::Acquire)
    );
    game.step_ticks(2)?;
    assert_eq!(game.resource::<Award>()?, Award(2, 1));
    Ok(())
}

#[test]
fn a_context_free_choice_does_not_take_the_player_walk_stick() -> Result {
    let mut game = game()?;
    game.screen().key(Key::D, true);
    press(&mut game, Key::E)?;
    game.step()?;
    assert_eq!(game.resource::<Award>()?, Award(1, 1));
    let player = game.character(Player::FIRST)?;
    assert_eq!(game.get::<Transform2d>(player)?.position, vec2(1, 0));
    Ok(())
}

#[test]
fn directional_keys_hold_the_focus_at_both_ends_of_a_modal() -> Result {
    let mut top = game()?;
    press(&mut top, Key::Escape)?;
    press(&mut top, Key::Up)?;
    press(&mut top, Key::Left)?;
    press(&mut top, Key::Right)?;
    press(&mut top, Key::Enter)?;
    top.screen().picture(true)?;
    assert!(!top.screen().has_text("Pause"));
    top.step_ticks(2)?;
    assert_eq!(top.resource::<Award>()?, Award(0, 0));

    let mut bottom = game()?;
    press(&mut bottom, Key::Escape)?;
    press(&mut bottom, Key::Down)?;
    press(&mut bottom, Key::Down)?;
    press(&mut bottom, Key::Enter)?;
    assert!(bottom.screen().has_text("Pause"));
    bottom.step()?;
    press(&mut bottom, Key::Escape)?;
    bottom.step()?;
    assert_eq!(bottom.resource::<Award>()?, Award(2, 1));
    Ok(())
}
