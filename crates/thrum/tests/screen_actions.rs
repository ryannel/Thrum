use thrum::{__derive::FrameFunction, TestGame, prelude::*};

#[derive(Command)]
struct Press(u32);

#[derive(Resource, Default)]
struct Readback(List<u32, 8>);

fn read(mut commands: Commands<'_, Press>, mut received: ResMut<'_, Readback>) {
    for (sender, press) in commands.read() {
        assert_eq!(sender, Player::FIRST);
        assert!(received.0.push(press.0));
    }
}

#[derive(LocalActions)]
struct Keys {
    #[bind(Key::Escape)]
    escape: Button,
    #[bind(Key::Tab)]
    next: Button,
}

#[derive(Default)]
struct Local {
    modal: bool,
    speed: bool,
    presses: u32,
    last: u32,
}

#[derive(Params)]
#[params(frame)]
struct ScreenParts<'a> {
    ui: Ui<'a>,
    local: Screen<'a, Local>,
    out: Outbox<'a>,
}

fn pressed(local: &mut Local, out: &mut Outbox<'_>, value: u32) {
    local.presses += 1;
    local.last = value;
    assert_eq!(out.send(Press(value)), Delivery::Queued);
}

fn show_readback(ui: &mut Ui<'_>, local: &Local) {
    ui.text(format!("Presses {} Last {}", local.presses, local.last));
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "frame input is supplied by value"
)]
fn controls(mut parts: ScreenParts<'_>, keys: MyInput<'_, Keys>) {
    if keys.escape.pressed {
        parts.local.modal = true;
    }
    parts.ui.top_left(|ui| {
        for (label, value) in [("Open", 1), ("Behind", 2), ("Confirm", 3)] {
            if ui.button(label).clicked() {
                pressed(&mut parts.local, &mut parts.out, value);
                if value == 1 {
                    parts.local.modal = true;
                }
            }
        }
    });
    if parts.local.modal {
        parts.ui.modal("Menu", |ui| {
            if ui.button("Confirm").clicked() {
                pressed(&mut parts.local, &mut parts.out, 4);
            }
            if ui.button("Resume").clicked() {
                pressed(&mut parts.local, &mut parts.out, 5);
                parts.local.modal = false;
            }
        });
    }
    show_readback(&mut parts.ui, &parts.local);
}

fn game<M>(frame: impl FrameFunction<M>) -> Result<TestGame> {
    Game::new("Named screen actions")
        .max_entities(16)
        .resource(Readback::default())
        .scene(|scene: &mut Scene| {
            scene.each_frame(frame);
            scene.rules(read);
        })
        .test()
}

fn tap(game: &mut TestGame, key: Key) {
    game.screen().key(key, true);
    game.screen().key(key, false);
}

fn observed(game: &mut TestGame, count: u32, last: u32) {
    assert!(
        game.screen()
            .has_text(&format!("Presses {count} Last {last}"))
    );
}

fn received(game: &mut TestGame, expected: &[u32]) -> Result {
    // The frame already changed Screen. Only the deferred command needs a tick.
    game.step_ticks(2)?;
    assert!(
        game.resource::<Readback>()?
            .0
            .iter()
            .copied()
            .eq(expected.iter().copied())
    );
    Ok(())
}

fn refused(result: Result, target: &str, cause: &str) {
    let error = result.expect_err("the named action must fail").to_string();
    assert!(error.contains(target) && error.contains(cause), "{error}");
}

fn missing(result: Result, target: &str) {
    refused(result, target, "no such control");
}

#[test]
fn status_button_opens_a_modal_and_succeeds() -> Result {
    let mut game = game(controls)?;
    game.screen().click("Open")?;
    assert!(game.screen().has_text("Menu"));
    observed(&mut game, 1, 1);
    received(&mut game, &[1])
}

#[test]
fn modal_blocks_a_button_behind_it() -> Result {
    let mut game = game(controls)?;
    tap(&mut game, Key::Escape);
    refused(
        game.screen().click("Behind"),
        "Behind",
        "blocked by the modal",
    );
    assert!(game.screen().has_text("Menu"));
    observed(&mut game, 0, 0);
    received(&mut game, &[])
}

fn modal_lookup<const BACKGROUND: bool, const DISABLED: bool>(mut parts: ScreenParts<'_>) {
    if BACKGROUND {
        parts.ui.top_left(|ui| {
            if ui.button("Inventory").clicked() {
                pressed(&mut parts.local, &mut parts.out, 6);
            }
            if ui.card("A shield", "Upgrade").key("Shield").chosen() {
                pressed(&mut parts.local, &mut parts.out, 7);
            }
        });
    }
    parts.ui.modal("Pause", |ui| {
        if DISABLED {
            let _ = ui.button("Inventory").enabled(false).clicked();
            let _ = ui
                .card("Locked shield", "Upgrade")
                .key("Shield")
                .enabled(false)
                .chosen();
        }
    });
    show_readback(&mut parts.ui, &parts.local);
}

fn refuses_button_and_card(game: &mut TestGame, cause: &str) -> Result {
    refused(game.screen().click("Inventory"), "Inventory", cause);
    refused(game.screen().choose("Shield"), "Shield", cause);
    observed(game, 0, 0);
    received(game, &[])
}

#[test]
fn modal_lookup_distinguishes_blocked_and_absent_labels_and_keys() -> Result {
    let mut behind = game(modal_lookup::<true, false>)?;
    assert!(behind.screen().has_text("Inventory"));
    assert!(behind.screen().has_text("A shield"));
    refuses_button_and_card(&mut behind, "blocked by the modal")?;

    let mut absent = game(modal_lookup::<false, false>)?;
    assert!(!absent.screen().has_text("Inventory"));
    assert!(!absent.screen().has_text("A shield"));
    refuses_button_and_card(&mut absent, "no such control")
}

#[test]
fn a_disabled_modal_match_is_not_replaced_by_an_enabled_background_match() -> Result {
    let mut game = game(modal_lookup::<true, true>)?;
    refuses_button_and_card(&mut game, "the control is disabled")
}

#[test]
fn modal_wins_over_the_same_label_behind_it() -> Result {
    let mut game = game(controls)?;
    tap(&mut game, Key::Escape);
    game.screen().click("Confirm")?;
    observed(&mut game, 1, 4);
    received(&mut game, &[4])
}

#[test]
fn duplicates_in_one_group_press_neither_button() -> Result {
    fn duplicate(mut parts: ScreenParts<'_>) {
        parts.ui.top_left(|ui| {
            for value in [11, 12] {
                if ui.button("Duplicate").clicked() {
                    pressed(&mut parts.local, &mut parts.out, value);
                }
            }
        });
        show_readback(&mut parts.ui, &parts.local);
    }

    let mut game = game(duplicate)?;
    let error = game.screen().click("Duplicate").unwrap_err().to_string();
    assert!(
        error.contains("Duplicate") && error.contains("more than one"),
        "{error}"
    );
    observed(&mut game, 0, 0);
    received(&mut game, &[])
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "frame input is supplied by value"
)]
fn changing_choice<const KEYED: bool>(mut parts: ScreenParts<'_>, keys: MyInput<'_, Keys>) {
    let (label, value) = if parts.local.speed {
        ("Speed", 23)
    } else {
        ("Shield", 17)
    };
    let selected = if KEYED {
        parts.ui.card(label, "Upgrade").key(label).chosen()
    } else {
        parts.ui.button(label).clicked()
    };
    if selected {
        pressed(&mut parts.local, &mut parts.out, value);
    }
    if keys.next.pressed {
        parts.local.speed = true;
    }
    show_readback(&mut parts.ui, &parts.local);
}

#[test]
fn a_pending_key_can_remove_the_found_button_or_card_before_the_press() -> Result {
    for keyed in [false, true] {
        let mut game = if keyed {
            game(changing_choice::<true>)?
        } else {
            game(changing_choice::<false>)?
        };
        tap(&mut game, Key::Tab);
        let result = if keyed {
            game.screen().choose("Shield")
        } else {
            game.screen().click("Shield")
        };
        let error = result.expect_err("the named action must fail").to_string();
        assert!(
            error.contains("Shield") && error.contains("did not take the action"),
            "{error}"
        );
        assert!(game.screen().has_text("Speed"));
        observed(&mut game, 0, 0);
        received(&mut game, &[])?;
    }
    Ok(())
}

#[test]
fn escape_then_resume_needs_no_intervening_question() -> Result {
    let mut game = game(controls)?;
    tap(&mut game, Key::Escape);
    game.screen().click("Resume")?;
    assert!(!game.screen().has_text("Menu"));
    observed(&mut game, 1, 5);
    received(&mut game, &[5])
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "frame input is supplied by value"
)]
fn discard_cards(mut parts: ScreenParts<'_>, keys: MyInput<'_, Keys>) {
    parts.local.speed |= keys.next.pressed;
    parts.ui.top_right(|ui| {
        for (key, value) in [("A", 41), ("C", 43), ("B", 42)] {
            if (key != "C" || parts.local.speed) && ui.card(key, "Upgrade").key(key).chosen() {
                pressed(&mut parts.local, &mut parts.out, value);
            }
        }
    });
    show_readback(&mut parts.ui, &parts.local);
}

#[test]
fn discard_preserves_the_submitted_keyed_identity() -> Result {
    let mut game = game(discard_cards)?;
    game.screen().picture(true)?;
    tap(&mut game, Key::Tab);
    game.screen().picture(false)?;
    assert!(!game.screen().has_text("C"));
    game.screen().choose("B")?;
    observed(&mut game, 1, 42);
    received(&mut game, &[42])
}

#[test]
fn discard_does_not_make_a_new_button_searchable() -> Result {
    #[expect(
        clippy::needless_pass_by_value,
        reason = "frame input is supplied by value"
    )]
    fn buttons(mut parts: ScreenParts<'_>, keys: MyInput<'_, Keys>) {
        parts.local.speed |= keys.next.pressed;
        let label = if parts.local.speed { "B" } else { "A" };
        if parts.ui.button(label).clicked() {
            pressed(&mut parts.local, &mut parts.out, 31);
        }
        show_readback(&mut parts.ui, &parts.local);
    }

    let mut game = game(buttons)?;
    game.screen().picture(true)?;
    tap(&mut game, Key::Tab);
    game.screen().picture(false)?;
    missing(game.screen().click("B"), "B");
    assert!(!game.screen().has_text("B"));
    observed(&mut game, 0, 0);
    received(&mut game, &[])
}

#[test]
fn focused_enter_survives_a_missing_named_press() -> Result {
    let mut game = game(controls)?;
    tap(&mut game, Key::Escape);
    game.screen().picture(true)?;
    tap(&mut game, Key::Enter);
    missing(game.screen().click("Missing"), "Missing");
    observed(&mut game, 1, 4);
    received(&mut game, &[4])
}
