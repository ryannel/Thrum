use thrum::{TestGame, prelude::*};

#[derive(Data, Copy, Eq)]
enum Upgrade {
    Shield,
    Speed,
}

const CARDS: [Upgrade; 2] = [Upgrade::Shield, Upgrade::Speed];
type Award = (Player, OfferId, Upgrade, TickNumber);
type Hand = Option<(OfferId, Vec<Upgrade>)>;

#[derive(Phase)]
enum Stage {
    Intermission,
    Wave,
}

#[derive(Resource, Default)]
struct Ledger {
    id: OfferId,
    awards: List<Award, 4>,
    request_wave: bool,
    reader_ticks: u32,
}

#[derive(LocalActions)]
struct Keys {
    #[bind(Key::Escape)]
    resume: Button,
}

#[derive(Params)]
#[params(frame)]
struct ScreenParts<'a> {
    ui: Ui<'a>,
    offer: MyOffer<'a, Upgrade>,
    keys: MyInput<'a, Keys>,
    resumed: Screen<'a, bool>,
}

fn view(mut parts: ScreenParts<'_>) {
    *parts.resumed |= parts.keys.resume.pressed;
    if !*parts.resumed {
        parts
            .ui
            .modal("Pause", |ui| {
                if let Some(hand) = parts.offer.open() {
                    ui.text(format!("Offer {:?}", hand.offer));
                    for choice in hand.choices() {
                        let _ = ui.card(format!("Card {choice:?}"), "Upgrade");
                    }
                }
                ui.status(parts.offer.status());
            })
            .pausing();
    }
}

fn take_upgrades(mut offers: Offers<'_, Upgrade>, mut ledger: ResMut<'_, Ledger>, tick: Tick) {
    ledger.reader_ticks += 1;
    for answer in offers.accept() {
        assert!(
            ledger
                .awards
                .push((answer.player, answer.offer, answer.choice, tick.number()))
        );
    }
}

fn open_deadline<const N: u64>(mut offers: Offers<'_, Upgrade>, mut ledger: ResMut<'_, Ledger>) {
    ledger.id = offers.open(
        Offer::to(Player::FIRST)
            .choices([Upgrade::Shield])
            .expires(Tick::test(N).number()),
    );
}

fn open_phase_bound(mut offers: Offers<'_, Upgrade>, mut ledger: ResMut<'_, Ledger>) {
    ledger.id = offers.open(Offer::to_each_player().choices(CARDS).until_phase_ends());
}

fn open_default(mut offers: Offers<'_, Upgrade>, mut ledger: ResMut<'_, Ledger>) {
    ledger.id = offers.open(Offer::to_each_player().choices(CARDS));
}

fn open_and_request(
    mut phase: PhaseMut<'_, Stage>,
    offers: Offers<'_, Upgrade>,
    ledger: ResMut<'_, Ledger>,
) {
    open_phase_bound(offers, ledger);
    assert!(phase.go_to(Stage::Wave));
}

fn marked_transition(mut phase: PhaseMut<'_, Stage>, mut ledger: ResMut<'_, Ledger>) {
    if ledger.request_wave {
        ledger.request_wave = false;
        assert!(phase.go_to(Stage::Wave));
    }
}

fn tick(game: &mut TestGame, number: u64) -> Result {
    assert_eq!(
        game.run(|tick: Tick| tick.number())?,
        Tick::test(number).number()
    );
    Ok(())
}

fn pending(game: &mut TestGame, player: Player) -> Result<Hand> {
    game.run(move |offers: Offers<'_, Upgrade>| {
        offers
            .pending(player)
            .map(|hand| (hand.offer, hand.choices().to_vec()))
    })
}

fn check_screen(game: &mut TestGame, id: OfferId, cards: &[Upgrade], status: &str) {
    assert_eq!(
        game.screen().has_text(&format!("Offer {id:?}")),
        !cards.is_empty()
    );
    assert_eq!(
        game.screen().has_text("Card Shield"),
        cards.contains(&Upgrade::Shield)
    );
    assert_eq!(
        game.screen().has_text("Card Speed"),
        cards.contains(&Upgrade::Speed)
    );
    assert!(game.screen().has_text(status), "expected status {status}");
}

fn check_awards(game: &TestGame, expected: &[Award]) -> Result {
    assert_eq!(
        game.resource::<Ledger>()?
            .awards
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        expected
    );
    Ok(())
}

fn id(game: &TestGame) -> Result<OfferId> {
    Ok(game.resource::<Ledger>()?.id)
}

fn resume(game: &mut TestGame) -> Result {
    // Closing the pausing modal ends its hold; `TestGame::pause`'s switch is turned off
    // on its own (GAME-SDK WP114).
    game.unpause();
    game.screen().key(Key::Escape, true);
    game.screen().key(Key::Escape, false);
    game.screen().picture(true)?;
    game.step()?;
    tick(game, 1)
}

fn deadline<const N: u64>() -> Result<TestGame> {
    Game::new("Deadline")
        .max_entities(16)
        .resource(Ledger::default())
        .scene(|scene: &mut Scene| {
            scene.on_enter(open_deadline::<N>);
            scene.each_frame(view);
            scene.rules(take_upgrades);
        })
        .test()
}

#[test]
fn an_answer_admitted_under_pause_is_awarded_once_on_resume_at_or_before_its_deadline() -> Result {
    for build in [deadline::<1>, deadline::<2>] {
        let mut game = build()?;
        let offer = id(&game)?;
        game.screen().picture(true)?;
        game.screen().reply(offer, Upgrade::Shield);
        game.step()?;
        tick(&mut game, 0)?;
        check_screen(&mut game, offer, &[Upgrade::Shield], "Sending");
        check_awards(&game, &[])?;
        resume(&mut game)?;
        let award = [(
            Player::FIRST,
            offer,
            Upgrade::Shield,
            Tick::test(1).number(),
        )];
        check_awards(&game, &award)?;
        assert!(pending(&mut game, Player::FIRST)?.is_none());
        game.step()?;
        tick(&mut game, 2)?;
        check_awards(&game, &award)?;
    }
    Ok(())
}

#[derive(PartialEq)]
enum Reader {
    Scene,
    Phase,
    During,
}

fn phased(reader: Reader, default_duration: bool, entry_transition: bool) -> Result<TestGame> {
    Game::new("Phase boundary")
        .max_entities(16)
        .resource(Ledger::default())
        .scene(move |scene: &mut Scene| {
            scene.phases(Stage::Intermission);
            if entry_transition {
                scene.phase(Stage::Intermission).on_enter(open_and_request);
            }
            if reader == Reader::Phase {
                scene.phase(Stage::Intermission).rules(take_upgrades);
            }
            let _ = scene.phase(Stage::Wave);
            if !entry_transition {
                if default_duration {
                    scene.on_enter(open_default);
                } else {
                    scene.on_enter(open_phase_bound);
                }
                scene.rules(marked_transition.even_when_paused());
            }
            match reader {
                Reader::Scene => scene.rules(take_upgrades),
                Reader::During => scene.rules(take_upgrades.during(Stage::Intermission)),
                Reader::Phase => {}
            }
            scene.each_frame(view);
        })
        .test()
}

fn marked_boundary(game: &mut TestGame, two_players: bool) -> Result<Option<Player>> {
    let second = if two_players {
        Some(game.join()?)
    } else {
        None
    };
    game.screen().picture(true)?;
    game.step()?;
    tick(game, 0)?;
    let offer = id(game)?;
    if let Some(second) = second {
        assert_eq!(pending(game, second)?, Some((offer, CARDS.to_vec())));
        game.screen().__view_as(second);
        check_screen(game, offer, &CARDS, "Waiting");
        game.screen().__view_as(Player::FIRST);
    }
    game.screen().reply(offer, Upgrade::Speed);
    // The reply is admitted while Intermission is still the active phase.
    game.step()?;
    tick(game, 0)?;
    assert_eq!(game.phase::<Stage>()?, Stage::Intermission);
    check_screen(game, offer, &CARDS, "Sending");
    game.run(|mut ledger: ResMut<'_, Ledger>| ledger.request_wave = true)?;
    // A pause request gives marked rules a turn without advancing game time.
    game.pause();
    game.step()?;
    tick(game, 0)?;
    assert_eq!(game.phase::<Stage>()?, Stage::Wave);
    check_screen(game, offer, &CARDS, "Sending");
    assert_eq!(pending(game, Player::FIRST)?, Some((offer, CARDS.to_vec())));
    Ok(second)
}

#[test]
fn a_paused_phase_boundary_only_holds_the_player_who_answered() -> Result {
    let mut game = phased(Reader::Scene, false, false)?;
    let second = marked_boundary(&mut game, true)?.expect("second player");
    let offer = id(&game)?;
    assert!(pending(&mut game, second)?.is_none());
    game.screen().__view_as(second);
    check_screen(&mut game, offer, &[], "Taken");
    game.screen().__view_as(Player::FIRST);
    game.screen().reply_for(second, offer, Upgrade::Shield);
    game.step()?;
    tick(&mut game, 0)?;
    resume(&mut game)?;
    game.step()?;
    tick(&mut game, 2)?;
    check_awards(
        &game,
        &[(Player::FIRST, offer, Upgrade::Speed, Tick::test(1).number())],
    )
}

#[test]
fn an_unfiltered_reader_gets_the_held_phase_answer_once_on_resume() -> Result {
    let mut game = phased(Reader::Scene, false, false)?;
    marked_boundary(&mut game, true)?;
    let offer = id(&game)?;
    resume(&mut game)?;
    let award = [(Player::FIRST, offer, Upgrade::Speed, Tick::test(1).number())];
    check_awards(&game, &award)?;
    assert!(pending(&mut game, Player::FIRST)?.is_none());
    game.step()?;
    tick(&mut game, 2)?;
    check_awards(&game, &award)
}

fn losses(game: &mut TestGame, count: usize) {
    let losses: Vec<_> = game
        .screen()
        .diagnostics()
        .iter()
        .filter(|message| message.contains("lost unread"))
        .cloned()
        .collect();
    assert_eq!(losses.len(), count, "{losses:?}");
    if let Some(message) = losses.first() {
        for words in [
            "Upgrade",
            "Call accept",
            "unfiltered scene rule on resume",
            "eligible rule marked .even_when_paused() on admission",
            "Phase blocks, during, every and when still apply with .even_when_paused()",
        ] {
            assert!(message.contains(words), "{message}");
        }
    }
}

#[test]
fn a_reader_in_the_ended_phase_misses_the_due_tick_and_reports_the_loss_once() -> Result {
    let mut game = phased(Reader::Phase, false, false)?;
    marked_boundary(&mut game, true)?;
    resume(&mut game)?;
    assert!(pending(&mut game, Player::FIRST)?.is_none());
    check_awards(&game, &[])?;
    losses(&mut game, 1);
    game.go_to_phase(Stage::Intermission)?;
    game.step()?;
    assert_eq!(game.resource::<Ledger>()?.reader_ticks, 1);
    check_awards(&game, &[])?;
    losses(&mut game, 1);
    Ok(())
}

#[test]
fn a_still_open_default_hand_keeps_the_reply_for_the_next_reader_tick() -> Result {
    let mut game = phased(Reader::Phase, true, false)?;
    marked_boundary(&mut game, true)?;
    let offer = id(&game)?;
    resume(&mut game)?;
    assert_eq!(
        pending(&mut game, Player::FIRST)?,
        Some((offer, CARDS.to_vec()))
    );
    check_awards(&game, &[])?;
    losses(&mut game, 0);
    game.go_to_phase(Stage::Intermission)?;
    game.step()?;
    let award = [(Player::FIRST, offer, Upgrade::Speed, Tick::test(2).number())];
    check_awards(&game, &award)?;
    assert!(pending(&mut game, Player::FIRST)?.is_none());
    game.step()?;
    assert_eq!(game.resource::<Ledger>()?.reader_ticks, 2);
    check_awards(&game, &award)?;
    losses(&mut game, 0);
    Ok(())
}

#[test]
fn a_held_entry_request_closes_unread_when_the_during_filter_skips_wave() -> Result {
    let mut game = phased(Reader::During, false, true)?;
    let offer = id(&game)?;
    assert_eq!(game.phase::<Stage>()?, Stage::Intermission);
    game.screen().picture(true)?;
    game.screen().reply(offer, Upgrade::Speed);
    game.step()?;
    tick(&mut game, 0)?;
    assert_eq!(game.phase::<Stage>()?, Stage::Wave);
    assert_eq!(
        pending(&mut game, Player::FIRST)?,
        Some((offer, CARDS.to_vec()))
    );
    check_screen(&mut game, offer, &CARDS, "Sending");
    resume(&mut game)?;
    assert_eq!(game.resource::<Ledger>()?.reader_ticks, 0);
    assert!(pending(&mut game, Player::FIRST)?.is_none());
    check_awards(&game, &[])?;
    losses(&mut game, 1);
    Ok(())
}

#[test]
fn first_replies_at_or_after_deadline_or_after_phase_end_never_award() -> Result {
    fn rejects(game: &mut TestGame, at: u64) -> Result {
        let offer = id(game)?;
        game.screen().reply(offer, Upgrade::Shield);
        game.step()?;
        tick(game, at)?;
        check_awards(game, &[])?;
        game.step()?;
        tick(game, at + 1)?;
        check_awards(game, &[])?;
        losses(game, 0);
        Ok(())
    }

    rejects(&mut deadline::<1>()?, 1)?;
    let mut late = deadline::<1>()?;
    late.step()?;
    rejects(&mut late, 2)?;
    let mut ended = phased(Reader::Scene, false, false)?;
    ended.go_to_phase(Stage::Wave)?;
    rejects(&mut ended, 1)
}

#[test]
fn unmarked_phase_entry_runs_without_taking_a_paused_answer() -> Result {
    let mut game = Game::new("Paused phase entry")
        .max_entities(16)
        .resource(Ledger::default())
        .scene(|scene: &mut Scene| {
            scene.phases(Stage::Intermission);
            scene.phase(Stage::Intermission).on_enter(open_and_request);
            scene.phase(Stage::Wave).on_enter(take_upgrades);
            scene.rules(take_upgrades);
            scene.each_frame(view);
        })
        .test()?;
    let offer = id(&game)?;
    game.screen().picture(true)?;
    game.screen().reply(offer, Upgrade::Speed);
    game.step()?;
    tick(&mut game, 0)?;
    assert_eq!(game.phase::<Stage>()?, Stage::Wave);
    assert_eq!(game.resource::<Ledger>()?.reader_ticks, 1);
    check_awards(&game, &[])?;
    check_screen(&mut game, offer, &CARDS, "Sending");

    resume(&mut game)?;
    let award = [(Player::FIRST, offer, Upgrade::Speed, Tick::test(1).number())];
    check_awards(&game, &award)?;
    game.step()?;
    check_awards(&game, &award)
}

#[test]
fn a_marked_reader_cannot_take_a_reply_from_a_previous_paused_tick() -> Result {
    let mut game = Game::new("Later marked reader")
        .max_entities(16)
        .resource(Ledger::default())
        .scene(|scene: &mut Scene| {
            scene.phases(Stage::Intermission);
            scene.phase(Stage::Intermission).on_enter(open_and_request);
            scene
                .phase(Stage::Wave)
                .rules(take_upgrades.even_when_paused());
            scene.rules(take_upgrades);
            scene.each_frame(view);
        })
        .test()?;
    let offer = id(&game)?;
    game.screen().picture(true)?;
    game.screen().reply(offer, Upgrade::Speed);
    game.step()?;
    assert_eq!(game.phase::<Stage>()?, Stage::Wave);
    check_awards(&game, &[])?;

    game.pause();
    // A duplicate must not make the older answer fresh.
    game.screen().reply(offer, Upgrade::Shield);
    game.step()?;
    tick(&mut game, 0)?;
    assert_eq!(game.resource::<Ledger>()?.reader_ticks, 1);
    check_awards(&game, &[])?;
    check_screen(&mut game, offer, &CARDS, "Sending");

    resume(&mut game)?;
    check_awards(
        &game,
        &[(Player::FIRST, offer, Upgrade::Speed, Tick::test(1).number())],
    )
}

#[test]
fn a_marked_reader_gets_only_the_fresh_answer_when_old_and_new_are_pending() -> Result {
    let mut game = Game::new("Mixed admission")
        .max_entities(16)
        .resource(Ledger::default())
        .scene(|scene: &mut Scene| {
            scene.phases(Stage::Intermission);
            scene
                .phase(Stage::Wave)
                .rules(take_upgrades.even_when_paused());
            scene.on_enter(open_default);
            scene.rules((marked_transition.even_when_paused(), take_upgrades));
            scene.each_frame(view);
        })
        .test()?;
    let second = game.join()?;
    let offer = id(&game)?;
    game.screen().picture(true)?;
    game.screen().reply(offer, Upgrade::Speed);
    game.run(|mut ledger: ResMut<'_, Ledger>| ledger.request_wave = true)?;
    game.step()?;
    assert_eq!(game.phase::<Stage>()?, Stage::Wave);
    check_awards(&game, &[])?;

    game.screen().reply_for(second, offer, Upgrade::Shield);
    game.step()?;
    tick(&mut game, 0)?;
    let fresh_award = (second, offer, Upgrade::Shield, Tick::test(0).number());
    check_awards(&game, &[fresh_award])?;
    assert_eq!(
        pending(&mut game, Player::FIRST)?,
        Some((offer, CARDS.to_vec()))
    );
    assert!(pending(&mut game, second)?.is_none());
    assert_eq!(wait_notices(&mut game), 1);

    resume(&mut game)?;
    check_awards(
        &game,
        &[
            fresh_award,
            (Player::FIRST, offer, Upgrade::Speed, Tick::test(1).number()),
        ],
    )
}

fn wait_notices(game: &mut TestGame) -> usize {
    game.screen()
        .diagnostics()
        .iter()
        .filter(|message| message.contains("Upgrade") && message.contains("answer is waiting"))
        .count()
}

#[test]
fn a_registered_reader_that_does_not_take_the_reply_cannot_hide_its_notice() -> Result {
    fn not_yet() -> bool {
        false
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "rule parameters are supplied by value"
    )]
    fn observe_only(offers: Offers<'_, Upgrade>) {
        // This marked rule actually runs but only looks at the hand.
        assert!(offers.pending(Player::FIRST).is_some());
    }

    for config in [0, 1, 2, 3] {
        let mut game = Game::new("Uncollected answer")
            .max_entities(16)
            .resource(Ledger::default())
            .scene(move |scene: &mut Scene| {
                scene.phases(Stage::Intermission);
                let _ = scene.phase(Stage::Wave);
                scene.on_enter(open_default);
                match config {
                    0 => scene.rules(take_upgrades.during(Stage::Wave).even_when_paused()),
                    1 => scene.rules(take_upgrades.when(not_yet).even_when_paused()),
                    2 => scene.rules(take_upgrades.every(seconds(1)).even_when_paused()),
                    _ => scene.rules(observe_only.even_when_paused()),
                }
                scene.each_frame(view);
            })
            .test()?;
        let offer = id(&game)?;
        game.screen().picture(true)?;
        game.screen().reply(offer, Upgrade::Speed);
        game.step()?;
        check_awards(&game, &[])?;
        check_screen(&mut game, offer, &CARDS, "Sending");
        game.screen().picture(true)?;
        game.step()?;
        game.screen().picture(true)?;
        assert_eq!(wait_notices(&mut game), 1, "reader configuration {config}");
    }
    Ok(())
}

#[test]
fn the_successor_hand_is_dealt_in_the_tick_the_unread_front_closes() -> Result {
    fn next_hand(_: Asked) -> [Upgrade; 1] {
        [Upgrade::Speed]
    }

    fn open_queue(
        mut offers: Offers<'_, Upgrade>,
        mut ledger: ResMut<'_, Ledger>,
        mut phase: PhaseMut<'_, Stage>,
    ) {
        ledger.id = offers.open(
            Offer::to(Player::FIRST)
                .choices([Upgrade::Shield])
                .until_phase_ends(),
        );
        offers.open(Offer::to(Player::FIRST).choices_with(next_hand));
        assert!(phase.go_to(Stage::Wave));
    }

    // Render the live hand even after dismissing the modal.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "frame parameters are supplied by value"
    )]
    fn show_hand(mut ui: Ui<'_>, hand: MyOffer<'_, Upgrade>) {
        if let Some(hand) = hand.open() {
            for card in hand.choices() {
                ui.text(format!("Visible {card:?}"));
            }
        }
    }

    let mut game = Game::new("Deal at loss")
        .max_entities(16)
        .resource(Ledger::default())
        .scene(|scene: &mut Scene| {
            scene.deals(next_hand);
            scene.phases(Stage::Intermission);
            scene.phase(Stage::Intermission).on_enter(open_queue);
            let _ = scene.phase(Stage::Wave);
            scene.rules(take_upgrades.during(Stage::Intermission));
            scene.each_frame(view);
            scene.each_frame(show_hand);
        })
        .test()?;
    let offer = id(&game)?;
    game.screen().picture(true)?;
    game.screen().reply(offer, Upgrade::Shield);
    game.step()?;
    check_screen(&mut game, offer, &[Upgrade::Shield], "Sending");
    assert!(!game.screen().has_text("Visible Speed"));

    game.screen().key(Key::Escape, true);
    game.screen().key(Key::Escape, false);
    game.screen().picture(true)?;
    game.step()?;
    // Observe the first picture after resume, before any manual operation
    // or a further tick could make up for a late deal.
    assert!(game.screen().has_text("Visible Speed"));
    assert!(!game.screen().has_text("Visible Shield"));
    losses(&mut game, 1);
    tick(&mut game, 1)?;
    check_awards(&game, &[])
}
