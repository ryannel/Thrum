use thrum::prelude::*;

#[derive(Command)]
struct Marked(u32);

#[derive(Command)]
struct Ordinary(u32);

#[derive(Command)]
struct TooBig([u32; 65]);

#[derive(Resource, Default)]
struct Readback {
    marked: List<(Player, u32, TickNumber), 4>,
    ordinary: List<(Player, u32, TickNumber), 4>,
    modal: bool,
}

#[derive(LocalActions)]
struct Local {
    #[bind(Key::A)]
    first: Button,
    #[bind(Key::B)]
    second: Button,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies these frame and rule parameters by value"
)]
fn view(mut ui: Ui<'_>, keys: MyInput<'_, Local>, mut out: Outbox<'_>, value: Res<'_, Readback>) {
    if keys.first.pressed {
        assert_eq!(out.send(Marked(7)), Delivery::Queued);
    }
    if keys.second.pressed {
        assert_eq!(out.send(Marked(13)), Delivery::Queued);
    }
    if value.modal {
        ui.modal("Pause", |ui| {
            if ui.button("Release").clicked() {
                assert_eq!(out.send(Ordinary(19)), Delivery::Queued);
                assert_eq!(out.send(Marked(23)), Delivery::Queued);
            }
        })
        .pausing();
    }
}

fn marked(mut commands: Commands<'_, Marked>, tick: Tick, mut value: ResMut<'_, Readback>) {
    for (sender, command) in commands.read() {
        assert!(value.marked.push((sender, command.0, tick.number())));
        if command.0 == 23 {
            value.modal = false;
        }
    }
    assert!(commands.read().next().is_none());
}

fn ordinary(mut commands: Commands<'_, Ordinary>, tick: Tick, mut value: ResMut<'_, Readback>) {
    for (sender, command) in commands.read() {
        assert!(value.ordinary.push((sender, command.0, tick.number())));
    }
    assert!(commands.read().next().is_none());
}

fn game(modal: bool) -> Result<thrum::TestGame> {
    Game::new("Commands")
        .resource(Readback {
            modal,
            ..Readback::default()
        })
        .scene(|scene: &mut Scene| {
            scene.each_frame(view);
            scene.rules((marked.even_when_paused(), ordinary));
        })
        .test()
}

#[test]
fn drawing_then_discarding_a_picture_does_not_discard_its_command() -> Result {
    let mut game = game(false)?;
    game.stall_input(3);
    game.screen().key(Key::A, true);
    game.screen().picture(false)?;
    game.screen().key(Key::B, true);
    game.screen().picture(true)?;
    assert!(game.resource::<Readback>()?.marked.is_empty());
    for _ in 0..3 {
        game.step()?;
        assert!(game.resource::<Readback>()?.marked.is_empty());
    }
    game.step()?;
    assert_eq!(game.resource::<Readback>()?.marked.len(), 1);
    game.step_ticks(2)?;
    assert_eq!(
        game.resource::<Readback>()?
            .marked
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        [
            (Player::FIRST, 7, Tick::test(4).number()),
            (Player::FIRST, 13, Tick::test(5).number()),
        ]
    );
    Ok(())
}

#[test]
fn a_pausing_modal_admits_the_marked_command_and_the_other_waits() -> Result {
    let mut game = game(true)?;
    game.step()?;
    game.screen().picture(true)?;
    game.step()?;
    game.screen().click("Release")?;
    game.step()?;
    assert!(game.resource::<Readback>()?.marked.is_empty());
    assert!(game.resource::<Readback>()?.ordinary.is_empty());
    game.screen().picture(true)?;
    game.screen().picture(true)?;
    let warnings = game.screen().diagnostics().to_vec();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    for phrase in ["Ordinary", "command is waiting", ".even_when_paused()"] {
        assert!(warnings[0].contains(phrase), "{warnings:?}");
    }
    game.step()?;
    game.screen().picture(true)?;
    assert!(!game.screen().has_text("Pause"));
    assert!(game.resource::<Readback>()?.ordinary.is_empty());
    game.step_ticks(2)?;
    let value = game.resource::<Readback>()?;
    assert_eq!(
        value.marked.iter().copied().collect::<Vec<_>>(),
        [(Player::FIRST, 23, Tick::test(1).number())]
    );
    assert_eq!(
        value.ordinary.iter().copied().collect::<Vec<_>>(),
        [(Player::FIRST, 19, Tick::test(2).number())]
    );
    Ok(())
}

#[test]
fn the_command_budget_is_checked_before_the_first_tick() {
    fn read(_: Commands<'_, TooBig>) {}
    let Err(error) = Game::new("Oversized")
        .scene(|scene: &mut Scene| scene.rules(read))
        .test()
    else {
        panic!("an oversized command was accepted")
    };
    let message = error.to_string();
    for phrase in ["TooBig", "260 bytes", "256-byte limit"] {
        assert!(message.contains(phrase), "{message}");
    }
}
