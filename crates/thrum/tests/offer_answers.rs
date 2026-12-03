use thrum::prelude::*;

#[derive(Data, Copy, Eq)]
enum Card {
    First,
    Second,
}

#[derive(Phase)]
enum Wave {
    Build,
    Fight,
}

#[derive(Scene, Default)]
struct Arena;

#[derive(Resource, Default)]
struct Board {
    each: OfferId,
    only_me: OfferId,
    expires: OfferId,
    ends: OfferId,
    vote: OfferId,
    wins: List<(Player, OfferId, Card, TickNumber), 12>,
}

fn opened(mut offers: Offers<'_, Card>, mut board: ResMut<'_, Board>) {
    board.each = offers.open(Offer::to_each_player().choices([Card::First, Card::Second]));
    board.only_me = offers.open(Offer::to(Player::FIRST).choices([Card::First]));
    board.expires = offers.open(
        Offer::to(Player::FIRST)
            .choices([Card::First])
            .expires(Tick::test(5).number()),
    );
    board.ends = offers.open(
        Offer::to(Player::FIRST)
            .choices([Card::First])
            .until_phase_ends(),
    );
    board.vote = offers.open(Offer::to_all().choices([Card::First, Card::Second]));
}

fn advance(tick: Tick, mut wave: PhaseMut<'_, Wave>) {
    if tick.number() == Tick::test(2).number() {
        wave.go_to(Wave::Fight);
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies these frame and rule parameters by value"
)]
fn bot(tick: Tick, mut offers: Offers<'_, Card>, players: Players<'_>, board: Res<'_, Board>) {
    for player in players
        .iter()
        .filter(|&player| players.status(player) == PlayerStatus::Bot)
    {
        if tick.number() == Tick::test(3).number() {
            assert!(offers.answer_for(player, board.each, Card::Second));
            assert!(!offers.answer_for(player, board.each, Card::First));
        }
    }
}

fn award(mut offers: Offers<'_, Card>, mut board: ResMut<'_, Board>, tick: Tick) {
    for answer in offers.accept() {
        assert!(
            board
                .wins
                .push((answer.player, answer.offer, answer.choice, tick.number()))
        );
    }
}

fn arena(scene: &mut Scene<Arena>) {
    scene.phases(Wave::Build);
    let _ = scene.phase(Wave::Fight);
    scene.accepts::<Arena>();
    scene.resource(Board::default());
    scene.on_enter(opened);
    scene.rules((advance, bot, award));
}

#[test]
fn a_person_and_bot_land_in_seat_order_across_a_phase_and_invalid_replies_award_nothing() -> Result
{
    fn repeat(mut scenes: Scenes<'_>) {
        assert!(scenes.restart());
    }
    let mut game = Game::new("Offers").scene(arena).test()?;
    let ids = game.resource::<Board>()?.clone();
    let bot = game.add_bot()?;
    let guest = game.join()?;
    game.step()?;
    let guest_hand =
        game.run(move |offers: Offers<'_, Card>| offers.pending(guest).unwrap().offer)?;
    assert_eq!(guest_hand, ids.each);
    game.step()?;
    assert_eq!(game.phase::<Wave>()?, Wave::Fight);
    game.screen().reply(ids.each, Card::Second);
    game.screen().reply(ids.each, Card::First);
    game.screen().reply(ids.ends, Card::First);
    game.step()?;
    assert_eq!(
        game.resource::<Board>()?
            .wins
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        [
            (
                Player::FIRST,
                ids.each,
                Card::Second,
                Tick::test(3).number()
            ),
            (bot, ids.each, Card::Second, Tick::test(3).number()),
        ]
    );
    game.screen().reply(ids.only_me, Card::Second);
    game.screen().reply_for(guest, ids.only_me, Card::First);
    game.step()?;
    assert_eq!(game.resource::<Board>()?.wins.len(), 2);
    game.screen().reply(ids.only_me, Card::First);
    game.step()?;
    game.screen().reply(ids.expires, Card::First);
    game.step()?;
    assert_eq!(game.resource::<Board>()?.wins.len(), 3);
    assert_eq!(
        game.resource::<Board>()?.wins.iter().last().unwrap().1,
        ids.only_me
    );

    game.run(repeat)?;
    let next = game.resource::<Board>()?.each;
    assert_ne!(ids.each, next);
    game.screen().reply(ids.each, Card::First);
    game.step()?;
    assert!(game.resource::<Board>()?.wins.is_empty());
    assert_eq!(
        game.run(|offers: Offers<'_, Card>| offers.pending(Player::FIRST).unwrap().offer)?,
        next
    );
    Ok(())
}

#[test]
fn a_tied_vote_reports_the_first_listed_choice_and_the_waiting_seat() -> Result {
    fn open_vote(mut offers: Offers<'_, Card>, mut board: ResMut<'_, Board>) {
        board.vote = offers.open(Offer::to_all().choices([Card::First, Card::Second]));
    }
    let mut game = Game::new("Vote")
        .resource(Board::default())
        .scene(|scene: &mut Scene| {
            scene.on_enter(open_vote);
            scene.rules(award);
        })
        .test()?;
    let second = game.join()?;
    let waiting = game.join()?;
    game.step()?;
    let vote = game.resource::<Board>()?.vote;
    game.screen().reply(vote, Card::Second);
    game.screen().reply_for(second, vote, Card::First);
    game.step()?;
    let tally = game.run(move |offers: Offers<'_, Card>| offers.tally(vote))?;
    assert_eq!(tally.count(Card::First), 1);
    assert_eq!(tally.count(Card::Second), 1);
    assert_eq!(tally.leading(), Some(Card::First));
    assert_eq!(tally.waiting().collect::<Vec<_>>(), [waiting]);
    assert_eq!(tally.answered(), 2);
    assert!(!tally.everyone_answered());
    Ok(())
}

#[test]
fn expired_at_opening_neither_accepts_a_bot_answer_nor_blocks_the_next_hand() -> Result {
    fn offer_on_tick_three(
        tick: Tick,
        mut offers: Offers<'_, Card>,
        players: Players<'_>,
        mut board: ResMut<'_, Board>,
    ) {
        if tick.number() != Tick::test(3).number() {
            return;
        }
        let bot = players
            .iter()
            .find(|&player| players.status(player) == PlayerStatus::Bot)
            .expect("seated bot");
        for deadline in [Tick::test(2).number(), tick.number()] {
            let expired = offers.open(
                Offer::to_each_player()
                    .choices([Card::First])
                    .expires(deadline),
            );
            assert!(!offers.answer_for(bot, expired, Card::First));
            assert!(offers.pending(bot).is_none());
            assert!(offers.pending(Player::FIRST).is_none());
        }
        board.each = offers.open(
            Offer::to_each_player()
                .choices([Card::First, Card::Second])
                .expires(Tick::test(4).number()),
        );
        assert!(offers.answer_for(bot, board.each, Card::Second));
    }

    let mut game = Game::new("Offer deadline")
        .resource(Board::default())
        .scene(|scene: &mut Scene| {
            scene.rules((offer_on_tick_three, award));
        })
        .test()?;
    let bot = game.add_bot()?;
    game.step_ticks(3)?;
    let live = game.resource::<Board>()?.each;
    game.screen().reply(live, Card::First);
    game.step()?;
    assert_eq!(
        game.resource::<Board>()?.wins,
        List::from([(bot, live, Card::Second, Tick::test(3).number())])
    );
    Ok(())
}
