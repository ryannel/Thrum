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
