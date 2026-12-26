use crate::game::multiplayer::tests::fixture_game;
use crate::{TestGame, prelude::*};

use super::super::{Link, TestMatch};

const SLOT: Slot = Slot::new("book");

#[derive(Save, Default)]
#[save(validate = check)]
struct Book {
    best: u16,
    pages: List<u64, 1536>,
}

fn check(book: &Book) -> Result {
    if book.best >= 1000 {
        return Err(Error::invalid("Book.best", "best is outside its range"));
    }
    Ok(())
}

#[derive(Resource, Default)]
struct Greetings([u16; 4], [u16; 4]);

#[derive(Command)]
struct Raise(Player, u16);

#[derive(Command)]
struct AddBot;

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are value loans"
)]
fn greet(
    events: Events<'_, PlayerJoined>,
    profiles: Res<'_, PerPlayer<Book>>,
    mut heard: ResMut<'_, Greetings>,
) {
    for entry in events.read() {
        let seat = entry.player.seat();
        let profile = profiles.get(entry.player).unwrap();
        heard.0[seat] = profile.best;
        heard.1[seat] = u16::try_from(profile.pages.len()).unwrap();
    }
}

fn raise(mut edits: Commands<'_, Raise>, mut profiles: ResMut<'_, PerPlayer<Book>>) {
    for (_, request) in edits.read() {
        if let Some(book) = profiles.get_mut(request.0) {
            book.best = request.1;
        }
    }
}

fn add_bot(mut edits: Commands<'_, AddBot>, mut players: PlayersMut<'_>) {
    if edits.read().next().is_some() {
        players.add_bot();
    }
}

fn character() -> impl Spawn {
    (Transform2d::at(0, 0),)
}

fn lobby() -> Game {
    Game::new("A player's book")
        .max_entities(8)
        .multiplayer(Multiplayer::players(1..=4).grace(seconds(1.5)))
        .profile::<Book>(SLOT)
        .resource(Greetings::default())
        .scene(|scene: &mut Scene| {
            scene.players().spawn(character);
            scene.rules((greet, raise, add_bot));
        })
}

fn book(best: u16) -> Book {
    let mut pages = List::new();
    for index in 0..1536 {
        assert!(pages.push(index));
    }
    Book { best, pages }
}

fn expect_slot(game: &TestGame, best: u16) {
    let Loaded::Ready(book) = game.slot::<Book>(SLOT) else {
        panic!("this machine has not retained its own book");
    };
    assert_eq!(book.best, best);
}

#[test]
fn the_profile_lands_before_join_with_or_without_a_datagram_gap() {
    for gap in [false, true] {
        let mut table = TestMatch::new(|| fixture_game(lobby())).unwrap();
        let fixture = book(7);
        let bytes = crate::save::SlotBytes::encode(&fixture).unwrap().0.len();
        assert!((12 * 1024..12 * 1024 + 128).contains(&bytes));
        let peer = table.join(Link::default().with_profile(fixture)).unwrap();
        let deadline = table.now + 3_000_000;
        loop {
            let progress = table
                .host()
                .resource::<crate::game::save::profile::Intake>()
                .unwrap()
                .offset(1);
            if progress.is_some_and(|offset| offset > 0) {
                break;
            }
            assert!(
                table.now < deadline,
                "the guest never began their ordered transfer"
            );
            table.pulse().unwrap();
        }
        assert_eq!(table.host().players().count(), 1);
        assert!(table.peer(peer).my_player().is_err());
        assert_eq!(table.host().resource::<Greetings>().unwrap().0[1], 0);
        if gap {
            super::lose_datagrams(&mut table, peer, true);
            table.step_for(seconds(1)).unwrap();
            super::lose_datagrams(&mut table, peer, false);
        }
        table.step_for(seconds(2)).unwrap();
        let player = table.peer(peer).my_player().unwrap();
        for heard in [
            table.host().resource::<Greetings>(),
            table.peer(peer).resource::<Greetings>(),
        ] {
            let heard = heard.unwrap();
            assert_eq!(heard.0[player.seat()], 7);
            assert_eq!(heard.1[player.seat()], 1536);
        }
        assert!(table.digests_agree());
        println!("Profile of {bytes} bytes was read by PlayerJoined with datagram gap={gap}");
    }
}

#[test]
fn confirmed_progress_is_written_for_its_stay_and_invalid_profiles_default() {
    let mut table = TestMatch::setup(|| fixture_game(lobby()))
        .with_profile(Book {
            best: 111,
            ..Book::default()
        })
        .start_match()
        .unwrap();
    let peer = table.join(Link::default().with_profile(book(7))).unwrap();
    table.step_for(seconds(2)).unwrap();
    let player = table.peer(peer).my_player().unwrap();
    assert_eq!(table.host().profile::<Book>(player).unwrap().best, 7);
    table.disconnect(peer);
    table.step_for(seconds(0.25)).unwrap();
    assert_eq!(table.host().send(Raise(player, 19)), Delivery::Queued);
    table.step_for(seconds(0.25)).unwrap();
    table.reconnect(peer).unwrap();
    table.step_for(seconds(0.45)).unwrap();
    assert_eq!(table.peer(peer).my_player().unwrap(), player);
    expect_slot(table.peer(peer), 19);
    expect_slot(table.host(), 111);

    table.disconnect(peer);
    table.step_for(seconds(0.25)).unwrap();
    assert_eq!(table.host().send(Raise(player, 23)), Delivery::Queued);
    table.step_for(seconds(2)).unwrap();
    table.reconnect(peer).unwrap();
    table.step_for(seconds(2)).unwrap();
    let new_stay = table.peer(peer).my_player().unwrap();
    assert_eq!(new_stay.index(), player.index());
    assert_ne!(new_stay, player);
    assert_eq!(table.host().profile::<Book>(new_stay).unwrap().best, 19);
    assert_eq!(table.peer(peer).profile::<Book>(new_stay).unwrap().best, 19);
    assert_eq!(table.host().send(AddBot), Delivery::Queued);
    table.step_for(seconds(0.25)).unwrap();
    let players = table.host().players();
    let bot = players
        .iter()
        .find(|&p| players.status(p) == PlayerStatus::Bot)
        .unwrap();
    assert_eq!(table.host().profile::<Book>(bot).unwrap().best, 0);
    assert_eq!(table.host().send(Raise(bot, 24)), Delivery::Queued);
    table.step_for(seconds(0.25)).unwrap();
    expect_slot(table.peer(peer), 19);
    expect_slot(table.host(), 111);
    let invalid = table
        .join(Link::default().with_profile(book(9999)))
        .unwrap();
    table.step_for(seconds(2)).unwrap();
    let rejected = table.peer(invalid).my_player().unwrap();
    assert_eq!(table.host().profile::<Book>(rejected).unwrap().best, 0);
    assert_eq!(table.peer(peer).profile::<Book>(rejected).unwrap().best, 0);
    assert_eq!(
        table.peer(invalid).profile::<Book>(rejected).unwrap().best,
        0
    );
    assert_eq!(
        table.host().resource::<Greetings>().unwrap().0[rejected.seat()],
        0
    );
    assert!(table.digests_agree());
    println!(
        "Returning stay received 19, new stay brought 19 instead of 23, and invalid profile landed as default"
    );
}

#[derive(Save, Default)]
struct Patience(u32);

const WAITED: Slot = Slot::new("waited");

fn wait(tick: Tick, players: Players<'_>, mut waited: ResMut<'_, PerPlayer<Patience>>) {
    for player in players.iter().filter(|_| tick.every(seconds(1))) {
        waited.get_mut(player).expect("a player's own").0 += 1;
    }
}

/// Only a tick with progress in it that is not yet saved is stepped again after it was guessed right.
#[test]
fn a_right_guess_is_kept_in_a_game_that_saves_progress() -> Result {
    let mut table = TestMatch::new(|| {
        fixture_game(
            Game::new("Patience")
                .multiplayer(Multiplayer::players(1..=2))
                .profile::<Patience>(WAITED)
                .scene(|scene: &mut Scene| {
                    scene.players().spawn(character);
                    scene.rules(wait);
                }),
        )
    })?;
    let peer = table.join(Link::delayed(seconds(0.05)))?;
    table.step_for(seconds(2))?;
    let retaken = |table: &mut TestMatch| table.peer(peer).screen.prediction.whole.retaken();
    let before = retaken(&mut table);
    table.step_for(seconds(4))?;
    let times = retaken(&mut table) - before;
    assert!((4..=24).contains(&times), "{times} times in 240 ticks");
    let player = table.peer(peer).my_player()?;
    let confirmed = table.host().profile::<Patience>(player)?.0;
    let Loaded::Ready(Patience(saved)) = table.peer(peer).slot::<Patience>(WAITED) else {
        panic!("this machine has not saved its own");
    };
    assert!(
        saved >= 4 && confirmed - saved <= 1,
        "{saved} of {confirmed}"
    );
    assert!(table.digests_agree());
    Ok(())
}
