//! People who play at one machine: who a pad belongs to, who joins, who leaves, and who is only
//! somebody that picked up another device.

use thrum::{TestGame, prelude::*};

#[derive(Component)]
struct Runner {
    at: Num,
    jumps: u32,
}

#[derive(Actions)]
struct Run {
    #[bind(Keys::A_D, Keys::LEFT_RIGHT, Pad::LEFT_STICK_X)]
    go: Axis,
    #[bind(Key::Space, Key::Enter, Pad::SOUTH)]
    jump: Button,
}

#[derive(LocalActions)]
struct Menu {
    #[bind(Key::Escape, Pad::START)]
    pause: Button,
}

#[derive(Event)]
struct Jumped {
    player: Player,
}

fn runner() -> impl Spawn {
    (Runner {
        at: num(0.0),
        jumps: 0,
    },)
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "an entity's own player is read by reference"
)]
fn run(runner: &mut Runner, run: &Run, me: &Player, mut jumped: Emit<'_, Jumped>) {
    runner.at += *run.go;
    if run.jump.pressed {
        runner.jumps += 1;
        jumped.send(Jumped { player: *me });
    }
}

#[derive(Default)]
struct Open(bool);

/// The game's own pause menu, opened by whoever presses Start.
#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK frame parameters are passed by value"
)]
fn menu(
    input: MyInput<'_, Menu>,
    mut open: Screen<'_, Open>,
    mut ui: Ui<'_>,
    seats: LocalSeats<'_>,
) {
    if input.pause.pressed {
        open.0 = !open.0;
    }
    if open.0 {
        ui.modal("Paused", |ui| {
            for here in seats.iter() {
                let who = here.player().index() + 1;
                if ui.button(format!("Player {who} goes home")).clicked() {
                    here.leave();
                }
            }
        })
        .pausing();
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK frame parameters are passed by value"
)]
fn shake(jumped: Events<'_, Jumped>, mut rumble: Rumble<'_>) {
    for jump in jumped.read() {
        rumble.of(jump.player).pulse(0.5, 0.1);
    }
}

fn yard(scene: &mut Scene) {
    scene.players().spawn(runner).control(run);
    scene.each_frame((menu, shake));
}

fn seats(players: LocalPlayers) -> Result<TestGame> {
    Game::new("Yard").local_players(players).scene(yard).test()
}

/// One tick and the picture after it.
fn tick(game: &mut TestGame) -> Result {
    game.step()?;
    game.screen().advance(seconds(0.016))
}

fn at(game: &TestGame, player: Player) -> Result<Num> {
    let character = game.character(player)?;
    Ok(game.get::<Runner>(character)?.at)
}

/// Plug in a pad and join with it.
fn join(game: &mut TestGame) -> Result<(PadId, Player)> {
    let before = game.players().count();
    let pad = game.plug_in_pad();
    for button in [Pad::START, Pad::SOUTH] {
        game.pad(pad).press(button);
        tick(game)?;
    }
    let players: Vec<_> = game.players().iter().collect();
    assert_eq!(players.len(), before + 1, "nobody joined");
    Ok((pad, players[before]))
}

#[test]
fn somebody_alone_at_the_keyboard_who_picks_up_a_pad_and_presses_start_to_pause_stays_one_person()
-> Result {
    let mut game = seats(LocalPlayers::up_to(2))?;
    let key = |game: &mut TestGame, down| game.screen().key(Key::D, down);
    key(&mut game, true);
    tick(&mut game)?;
    key(&mut game, false);
    tick(&mut game)?;
    let pad = game.plug_in_pad();
    game.pad(pad).press(Pad::START);
    tick(&mut game)?;
    assert!(game.screen().has_text("One more player?"));
    assert!(!game.screen().has_text("Paused"), "the card has the press");

    game.pad(pad).press(Pad::EAST);
    tick(&mut game)?;
    assert!(!game.screen().has_text("One more player?"));
    assert!(game.screen().has_text("Paused"), "Start does what it does");
    assert_eq!(game.players().count(), 1);

    // From here on the pad is theirs: the same button closes the menu, and nothing asks.
    game.pad(pad).press(Pad::START);
    tick(&mut game)?;
    tick(&mut game)?;
    assert!(!game.screen().has_text("Paused"));
    let before = at(&game, Player::FIRST)?;
    game.pad(pad).stick(Pad::LEFT_STICK, 1.0, 0.0);
    tick(&mut game)?;
    assert!(at(&game, Player::FIRST)? > before);
    assert_eq!(game.players().count(), 1);
    Ok(())
}

#[test]
fn a_game_for_one_never_asks() -> Result {
    let mut game = Game::new("Yard").scene(yard).test()?;
    game.screen().key(Key::D, true);
    tick(&mut game)?;
    let pad = game.plug_in_pad();
    game.pad(pad).press(Pad::START);
    tick(&mut game)?;
    assert!(game.screen().has_text("Paused"));
    assert_eq!(game.players().count(), 1);
    Ok(())
}

#[test]
fn a_card_nobody_answers_goes_after_five_seconds() -> Result {
    let mut game = seats(LocalPlayers::up_to(2))?;
    game.screen().key(Key::D, true);
    tick(&mut game)?;
    let pad = game.plug_in_pad();
    game.pad(pad).press(Pad::START);
    tick(&mut game)?;
    game.screen().advance(seconds(4.9))?;
    assert!(game.screen().has_text("One more player?"));
    game.screen().advance(seconds(0.2))?;
    game.screen().advance(seconds(0.01))?;
    assert!(!game.screen().has_text("One more player?"));
    assert!(!game.screen().has_text("Paused"));
    Ok(())
}

#[test]
fn anything_else_on_a_free_pad_is_whoever_was_at_the_keyboard() -> Result {
    let mut game = seats(LocalPlayers::up_to(2))?;
    game.screen().key(Key::D, true);
    game.screen().key(Key::D, false);
    tick(&mut game)?;
    let pad = game.plug_in_pad();
    game.pad(pad).press(Pad::SOUTH);
    tick(&mut game)?;
    let character = game.character(Player::FIRST)?;
    assert_eq!(game.get::<Runner>(character)?.jumps, 1);
    assert_eq!(game.players().count(), 1);

    // Back at the keyboard the pad they tried is free again, and Start on it asks.
    game.screen().key(Key::D, true);
    tick(&mut game)?;
    game.pad(pad).press(Pad::START);
    tick(&mut game)?;
    assert!(game.screen().has_text("One more player?"));
    Ok(())
}

#[test]
fn a_second_player_joins_in_the_middle_and_leaves_again() -> Result {
    let mut game = seats(LocalPlayers::up_to(2))?;
    for _ in 0..30 {
        game.screen().key(Key::D, true);
        tick(&mut game)?;
    }
    let (pad, friend) = join(&mut game)?;
    let before = at(&game, Player::FIRST)?;
    game.pad(pad).stick(Pad::LEFT_STICK, -1.0, 0.0);
    for _ in 0..10 {
        tick(&mut game)?;
    }
    // The keyboard stays the first player's, and the pad moves nobody but its own.
    assert_eq!(at(&game, Player::FIRST)?, before + num(10.0));
    assert!(at(&game, friend)? < num(-9.0));

    // Either of them opens the menu, and there one goes home.
    game.pad(pad).press(Pad::START);
    tick(&mut game)?;
    game.screen().click("Player 2 goes home")?;
    game.screen().advance(seconds(0.016))?;
    game.screen().key(Key::Escape, true);
    for _ in 0..3 {
        tick(&mut game)?;
    }
    assert_eq!(game.players().count(), 1);
    assert!(game.character(friend).is_err(), "their character went too");

    // The pad is free, so it can ask again, and whoever comes is somebody new.
    game.pad(pad).stick(Pad::LEFT_STICK, 0.0, 0.0);
    for button in [Pad::START, Pad::SOUTH] {
        game.pad(pad).press(button);
        tick(&mut game)?;
    }
    let again = game.players().iter().nth(1).expect("a second player");
    assert_ne!(again, friend);
    assert_eq!(at(&game, again)?, num(0.0));
    Ok(())
}

#[test]
fn when_the_first_goes_home_the_next_has_the_window() -> Result {
    let mut game = seats(LocalPlayers::up_to(3))?;
    game.screen().key(Key::D, true);
    tick(&mut game)?;
    let (_, second) = join(&mut game)?;
    let (_, third) = join(&mut game)?;
    game.screen().key(Key::Escape, true);
    game.screen().key(Key::Escape, false);
    tick(&mut game)?;
    game.screen().click("Player 1 goes home")?;
    game.screen().advance(seconds(0.016))?;
    game.screen().key(Key::Escape, true);
    for _ in 0..3 {
        tick(&mut game)?;
    }
    let here: Vec<_> = game.players().iter().collect();
    assert_eq!(here, [second, third]);
    game.screen().key(Key::A, true);
    tick(&mut game)?;
    assert_eq!(at(&game, second)?, num(-1.0), "the keyboard went to them");
    assert_eq!(at(&game, third)?, num(0.0));
    Ok(())
}

/// Send the first of two home from the menu, and play on.
fn first_goes_home(game: &mut TestGame) -> Result {
    let escape = |game: &mut TestGame| {
        game.screen().key(Key::Escape, true);
        game.screen().key(Key::Escape, false);
    };
    escape(game);
    tick(game)?;
    game.screen().click("Player 1 goes home")?;
    game.screen().advance(seconds(0.016))?;
    escape(game);
    for _ in 0..3 {
        tick(game)?;
    }
    Ok(())
}

#[test]
fn a_rewind_leaves_whoever_is_here_somebody_to_play() -> Result {
    let mut game = seats(LocalPlayers::up_to(2))?;
    game.screen().key(Key::D, true);
    tick(&mut game)?;
    game.screen().key(Key::D, false);
    tick(&mut game)?;
    let (pad, second) = join(&mut game)?;
    first_goes_home(&mut game)?;
    assert_eq!(game.players().iter().collect::<Vec<_>>(), [second]);

    // Before the second joined, only the first is in the world, and the pad is theirs.
    while game.character(second).is_ok() || game.players().count() > 1 {
        game.rewind(1)?;
    }
    assert_eq!(game.players().iter().collect::<Vec<_>>(), [Player::FIRST]);
    let before = at(&game, Player::FIRST)?;
    game.pad(pad).stick(Pad::LEFT_STICK, 1.0, 0.0);
    tick(&mut game)?;
    assert_eq!(at(&game, Player::FIRST)?, before + num(1.0));
    game.pad(pad).stick(Pad::LEFT_STICK, 0.0, 0.0);
    game.screen().key(Key::A, true);
    tick(&mut game)?;
    assert_eq!(at(&game, Player::FIRST)?, before);
    Ok(())
}

#[test]
fn a_new_pad_takes_up_somebody_whom_a_rewind_brought_back() -> Result {
    let mut game = seats(LocalPlayers::up_to(2))?;
    game.screen().key(Key::D, true);
    tick(&mut game)?;
    game.screen().key(Key::D, false);
    let (_, second) = join(&mut game)?;
    first_goes_home(&mut game)?;
    while game.players().count() < 2 {
        game.rewind(1)?;
    }
    let (first, seat) = (at(&game, Player::FIRST)?, at(&game, second)?);
    let pad = game.plug_in_pad();
    for button in [Pad::START, Pad::SOUTH] {
        game.pad(pad).press(button);
        tick(&mut game)?;
    }
    assert_eq!(game.players().count(), 2, "nobody new came");
    game.pad(pad).stick(Pad::LEFT_STICK, 1.0, 0.0);
    tick(&mut game)?;
    assert_eq!(at(&game, Player::FIRST)?, first + num(1.0));
    assert_eq!(at(&game, second)?, seat);
    Ok(())
}

#[test]
fn a_pad_that_goes_pauses_the_game_until_its_player_has_another() -> Result {
    let mut game = seats(LocalPlayers::up_to(2))?;
    game.screen().key(Key::D, true);
    tick(&mut game)?;
    game.screen().key(Key::D, false);
    let (pad, friend) = join(&mut game)?;
    game.unplug(pad);
    for _ in 0..3 {
        tick(&mut game)?;
    }
    assert!(game.screen().has_text("Player 2 has no pad"));
    assert_eq!(game.players().count(), 2, "the seat is kept");
    let before = game.digest();
    game.screen().key(Key::D, true);
    let held = at(&game, Player::FIRST)?;
    tick(&mut game)?;
    assert_eq!(at(&game, Player::FIRST)?, held, "play waits");
    assert_ne!(game.digest(), before, "ticks go on under a pause");
    game.screen().key(Key::D, false);

    let other = game.plug_in_pad();
    game.pad(other).press(Pad::SOUTH);
    for _ in 0..3 {
        tick(&mut game)?;
    }
    assert!(!game.screen().has_text("Player 2 has no pad"));
    let character = game.character(friend)?;
    assert_eq!(
        game.get::<Runner>(character)?.jumps,
        0,
        "that press was spent"
    );
    game.pad(other).press(Pad::SOUTH);
    tick(&mut game)?;
    assert_eq!(game.get::<Runner>(character)?.jumps, 1);
    Ok(())
}

#[test]
fn each_feels_only_their_own_pad() -> Result {
    let mut game = seats(LocalPlayers::up_to(2))?;
    let first = game.plug_in_pad();
    game.pad(first).press(Pad::SOUTH);
    tick(&mut game)?;
    let (second, _) = join(&mut game)?;
    drop((game.pad(first).rumbles(), game.pad(second).rumbles()));
    game.pad(second).press(Pad::SOUTH);
    tick(&mut game)?;
    assert_eq!(game.pad(first).rumbles(), []);
    assert_eq!(game.pad(second).rumbles().len(), 1);
    Ok(())
}

#[test]
fn a_full_machine_says_so() -> Result {
    let mut game = seats(LocalPlayers::up_to(2))?;
    game.screen().key(Key::D, true);
    tick(&mut game)?;
    join(&mut game)?;
    let third = game.plug_in_pad();
    game.pad(third).press(Pad::START);
    tick(&mut game)?;
    assert!(
        game.screen()
            .has_text("This game seats 2 at one screen, and they are here.")
    );
    game.pad(third).press(Pad::SOUTH);
    tick(&mut game)?;
    assert_eq!(game.players().count(), 2);
    Ok(())
}

#[test]
fn a_screen_that_asks_for_itself_has_no_card() -> Result {
    fn lobby(mut seats: LocalSeats<'_>, mut ui: Ui<'_>) {
        ui.top_left(|ui| ui.text(format!("{} here", seats.iter().count())));
        if let Some(pad) = seats.waiting() {
            seats.join(pad);
        }
    }
    let mut game = Game::new("Own")
        .local_players(LocalPlayers::up_to(4))
        .scene(|scene: &mut Scene| {
            scene.players().spawn(runner).control(run);
            scene.each_frame(lobby);
        })
        .test()?;
    game.screen().key(Key::D, true);
    tick(&mut game)?;
    let pad = game.plug_in_pad();
    game.pad(pad).press(Pad::START);
    game.screen().advance(seconds(0.016))?;
    assert!(!game.screen().has_text("One more player?"));
    for _ in 0..2 {
        tick(&mut game)?;
    }
    assert_eq!(game.players().count(), 2);
    assert!(game.screen().has_text("2 here"));
    Ok(())
}

#[test]
fn two_people_share_one_keyboard() -> Result {
    let mut game = seats(LocalPlayers::up_to(2).halves_of_the_keyboard())?;
    let press = |game: &mut TestGame, key| {
        game.screen().key(key, true);
        game.screen().key(key, false);
    };
    press(&mut game, Key::Space);
    tick(&mut game)?;
    press(&mut game, Key::Enter);
    tick(&mut game)?;
    assert!(game.screen().has_text("One more player?"));
    press(&mut game, Key::Enter);
    tick(&mut game)?;
    let friend = game.players().iter().nth(1).expect("a second player");
    game.screen().key(Key::Right, true);
    game.screen().key(Key::A, true);
    tick(&mut game)?;
    assert_eq!(at(&game, Player::FIRST)?, num(-1.0));
    assert_eq!(at(&game, friend)?, num(1.0));

    // A pad that one of them picks up is the second's, who had the smaller half.
    let pad = game.plug_in_pad();
    game.pad(pad).press(Pad::SOUTH);
    tick(&mut game)?;
    assert_eq!(game.players().count(), 2);
    let character = game.character(friend)?;
    assert_eq!(game.get::<Runner>(character)?.jumps, 1);
    Ok(())
}

#[test]
fn one_person_keeps_the_whole_keyboard_when_they_say_so() -> Result {
    let mut game = seats(LocalPlayers::up_to(2).halves_of_the_keyboard())?;
    for key in [Key::Enter, Key::Escape, Key::Enter] {
        game.screen().key(key, true);
        game.screen().key(key, false);
        tick(&mut game)?;
    }
    assert_eq!(game.players().count(), 1);
    assert!(!game.screen().has_text("One more player?"));
    let character = game.character(Player::FIRST)?;
    assert_eq!(game.get::<Runner>(character)?.jumps, 1, "Enter jumps again");
    Ok(())
}

#[test]
fn everybody_at_the_machine_is_in_the_replay() -> Result {
    let play = |game: &mut TestGame| -> Result {
        let (pad, _) = join(game)?;
        for beat in 0..240_u8 {
            let push = if beat % 40 < 20 { 1.0 } else { -1.0 };
            game.pad(pad).stick(Pad::LEFT_STICK, push, 0.0);
            game.screen().key(Key::D, beat % 30 < 10);
            tick(game)?;
        }
        game.pad(pad).press(Pad::START);
        tick(game)?;
        game.screen().click("Player 2 goes home")?;
        game.screen().advance(seconds(0.016))?;
        game.screen().key(Key::Escape, true);
        for _ in 0..30 {
            tick(game)?;
        }
        Ok(())
    };
    let mut game = seats(LocalPlayers::up_to(2))?;
    game.screen().key(Key::D, true);
    tick(&mut game)?;
    play(&mut game)?;
    let ended = game.digest();
    let first = at(&game, Player::FIRST)?;
    assert_eq!(game.players().count(), 1);

    // The world alone is taken back and played again from its admitted inputs.
    let mut before = Vec::new();
    for _ in 0..200 {
        game.rewind(1)?;
        before.push(game.players().count());
    }
    assert!(
        before.contains(&2),
        "the friend is back in the ticks they played"
    );
    while game.replay_next()? {}
    assert_eq!(game.digest(), ended);
    assert_eq!(at(&game, Player::FIRST)?, first);
    Ok(())
}

#[test]
fn controls_that_one_of_them_changes_are_everybodys() -> Result {
    fn remap(mut bindings: Bindings<'_>, mut listens: Screen<'_, bool>) {
        if let Some(Binding::Pad(pad)) = bindings.listen() {
            if *listens {
                bindings.rebind(Run::JUMP, pad);
            }
            *listens = pad == Pad::SELECT;
        }
    }
    let mut game = Game::new("Remap")
        .local_players(LocalPlayers::up_to(2))
        .scene(|scene: &mut Scene| {
            scene.players().spawn(runner).control(run);
            scene.each_frame(remap);
        })
        .test()?;
    let first = game.plug_in_pad();
    game.pad(first).press(Pad::WEST);
    tick(&mut game)?;
    let (second, friend) = join(&mut game)?;
    // The second chooses a button for jumping, and it is the first's too.
    for button in [Pad::SELECT, Pad::NORTH, Pad::NORTH] {
        game.pad(second).press(button);
        tick(&mut game)?;
    }
    game.pad(first).press(Pad::NORTH);
    tick(&mut game)?;
    for player in [Player::FIRST, friend] {
        let character = game.character(player)?;
        assert_eq!(game.get::<Runner>(character)?.jumps, 1, "{player:?}");
    }
    Ok(())
}

#[test]
fn each_is_asked_in_turn_in_the_picture_they_share() -> Result {
    fn offer(mut offers: Offers<'_, u32>, players: Players<'_>, tick: Tick) {
        if tick.number() == Tick::test(20).number() {
            for player in players.iter() {
                offers.open(Offer::to(player).choices([10 + player.index(), 20]));
            }
        }
    }
    fn taken(mut offers: Offers<'_, u32>, mut got: ResMut<'_, Got>) {
        for answer in offers.accept() {
            got.0 = got.0 * 1000 + answer.player.index() * 100 + answer.choice;
        }
    }
    fn cards(mut ui: Ui<'_>, mut mine: MyOffer<'_, u32>) {
        let Some(hand) = mine.open() else { return };
        let who = mine.player().index() + 1;
        ui.modal(format!("Player {who}, choose"), |ui| {
            for choice in hand.choices() {
                if ui.button(format!("Take {choice}")).clicked() {
                    mine.choose(*choice);
                }
            }
        });
    }
    #[derive(Resource, Default)]
    struct Got(u32);

    let mut game = Game::new("Cards")
        .local_players(LocalPlayers::up_to(2))
        .scene(|scene: &mut Scene| {
            scene.resource(Got::default());
            scene.players().spawn(runner).control(run);
            scene.rules((offer, taken));
            scene.each_frame(cards);
        })
        .test()?;
    game.screen().key(Key::D, true);
    tick(&mut game)?;
    join(&mut game)?;
    for _ in 0..20 {
        tick(&mut game)?;
    }
    for (who, choice) in [
        ("Player 1, choose", "Take 10"),
        ("Player 2, choose", "Take 11"),
    ] {
        assert!(game.screen().has_text(who), "{who}");
        game.screen().click(choice)?;
        for _ in 0..3 {
            game.screen().advance(seconds(0.016))?;
            game.step()?;
        }
        game.screen().advance(seconds(0.016))?;
    }
    assert_eq!(
        game.resource::<Got>()?.0,
        10_111,
        "10 for the first and then 11 for the second"
    );
    Ok(())
}

fn refused(code: &str, says: &[&str], game: Game) {
    let error = game.test().err().expect("the game was not refused");
    let text = error.to_string();
    assert_eq!(error.code(), code, "{text}");
    for part in says {
        assert!(text.contains(part), "{part:?} is not in: {text}");
    }
}

#[test]
fn a_game_that_seats_people_wrongly_is_refused() {
    #[derive(Actions)]
    struct LeftOnly {
        #[bind(Keys::A_D, Pad::LEFT_STICK_X)]
        go: Axis,
    }
    #[derive(Actions)]
    struct Looks {
        #[bind(Mouse::look_x())]
        look: Heading,
    }
    let two = LocalPlayers::up_to(2);
    let title = |scene: &mut Scene| scene.each_frame(|| {});
    refused(
        "T0223",
        &["asks to seat 5", "from 1 to 4"],
        Game::new("Many")
            .local_players(LocalPlayers::up_to(5))
            .scene(yard),
    );
    refused(
        "T0223",
        &["no scene says what a player is", "scene.players()"],
        Game::new("Nobody").local_players(two).scene(title),
    );
    refused(
        "T0223",
        &["share its picture", "local_players"],
        Game::new("Alone").scene(|scene: &mut Scene| {
            yard(scene);
            scene.split(Split::shared());
        }),
    );
    refused(
        "T0224",
        &["LeftOnly::GO", "right half"],
        Game::new("Left")
            .local_players(two.halves_of_the_keyboard())
            .scene(|scene: &mut Scene| {
                scene
                    .players()
                    .spawn(runner)
                    .control(|runner: &mut Runner, left: &LeftOnly| {
                        runner.at += *left.go;
                    });
            }),
    );
    refused(
        "T0224",
        &["Looks::LOOK", "a look turns with the mouse"],
        Game::new("Looks")
            .local_players(two.halves_of_the_keyboard())
            .scene(|scene: &mut Scene| {
                scene
                    .players()
                    .spawn(runner)
                    .control(|runner: &mut Runner, looks: &Looks| {
                        runner.at += looks.look.angle().sin();
                    });
            }),
    );
}

/// Where a player stands in a scene that has a picture.
#[derive(Actions)]
struct Fly {
    #[bind(Keys::A_D, Pad::LEFT_STICK_X)]
    go: Axis,
}

/// Two people who run apart at a unit a tick, each to their own side.
fn parted(camera: impl FnOnce(&mut Scene) + 'static) -> Result<(TestGame, PadId)> {
    let mut game = Game::new("Apart")
        .local_players(LocalPlayers::up_to(2))
        .scene(|scene: &mut Scene| {
            camera(scene);
            scene.split(Split::shared());
        })
        .test()?;
    game.screen().window(1200.0, 700.0);
    game.screen().key(Key::D, true);
    game.screen().key(Key::D, false);
    tick(&mut game)?;
    let (pad, _) = join(&mut game)?;
    Ok((game, pad))
}

/// Run both, and let the view come to rest.
fn run_for(game: &mut TestGame, pad: PadId, ticks: u32, first: Key, second: f32) -> Result {
    game.screen().key(first, true);
    game.pad(pad).stick(Pad::LEFT_STICK, second, 0.0);
    for _ in 0..ticks {
        tick(game)?;
    }
    game.screen().key(first, false);
    game.pad(pad).stick(Pad::LEFT_STICK, 0.0, 0.0);
    for _ in 0..400 {
        tick(game)?;
    }
    Ok(())
}

#[test]
fn a_shared_2d_picture_keeps_everybody_in_view_as_far_as_it_may() -> Result {
    fn fly(body: &mut Transform2d, fly: &Fly) {
        body.position.x += *fly.go;
    }
    let (mut game, pad) = parted(|scene| {
        scene.camera(Camera2d::fit(24.0, 14.0).keeping_us_in_view(40.0));
        scene
            .players()
            .spawn(|| (Transform2d::at(0, 0),))
            .control(fly);
    })?;
    let at = |game: &TestGame, player| -> Result<Num> {
        Ok(game.get::<Transform2d>(game.character(player)?)?.position.x)
    };
    let view = |game: &mut TestGame| {
        let view = game.screen().camera2d().view();
        (view.min.x.f32().round(), view.max.x.f32().round())
    };
    let friend = game.players().iter().nth(1).expect("a second player");
    assert_eq!(
        view(&mut game),
        (-12.0, 12.0),
        "together they fill the picture as one does"
    );

    run_for(&mut game, pad, 12, Key::A, 1.0)?;
    let (low, high) = view(&mut game);
    assert!(at(&game, Player::FIRST)? > num(low) && at(&game, friend)? < num(high));
    assert!(high - low > 28.0 && high - low < 40.0, "{low} to {high}");

    run_for(&mut game, pad, 30, Key::A, 1.0)?;
    assert_eq!(view(&mut game), (-20.0, 20.0), "40 units and no further");

    run_for(&mut game, pad, 42, Key::D, -1.0)?;
    assert_eq!(view(&mut game), (-12.0, 12.0), "and it draws in again");
    Ok(())
}

#[test]
fn a_shared_3d_picture_stands_back_from_people_who_part() -> Result {
    fn fly(body: &mut Transform3d, fly: &Fly) {
        body.position.x += *fly.go;
    }
    let (mut game, pad) = parted(|scene| {
        let camera = Camera3d::looking_at([0.0, 8.0, 6.0], [0.0, 0.0, 0.0]);
        scene.camera(camera.keeping_us_in_view(40.0));
        scene
            .players()
            .spawn(|| (Transform3d::at(0, 0, 0),))
            .control(fly);
    })?;
    let eye = |game: &mut TestGame| game.screen().camera3d().eye().map(f32::round);
    assert_eq!(eye(&mut game), [0.0, 8.0, 6.0]);
    run_for(&mut game, pad, 10, Key::A, 1.0)?;
    let [across, up, back] = eye(&mut game);
    assert_eq!(across, 0.0, "it stands between them");
    assert!(
        up > 10.0 && back > 7.0,
        "it stands further back: {up} {back}"
    );
    run_for(&mut game, pad, 60, Key::A, 1.0)?;
    let furthest = eye(&mut game);
    run_for(&mut game, pad, 60, Key::A, 1.0)?;
    assert_eq!(
        eye(&mut game),
        furthest,
        "as far as 40 metres across and no further"
    );
    run_for(&mut game, pad, 130, Key::D, -1.0)?;
    assert_eq!(eye(&mut game), [0.0, 8.0, 6.0]);
    Ok(())
}
