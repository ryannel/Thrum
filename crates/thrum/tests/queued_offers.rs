use std::sync::atomic::{AtomicUsize, Ordering};

use thrum::prelude::*;

static DEALS: AtomicUsize = AtomicUsize::new(0);

#[derive(Data, Copy, Eq)]
enum Upgrade {
    Sword,
    Shield,
    Heart,
}

#[derive(Resource, Default)]
struct Build {
    won: List<Upgrade, 3>,
}

fn open(mut offers: Offers<'_, Upgrade>) {
    for _ in 0..3 {
        offers.open(Offer::to(Player::FIRST).choices_with(hand_for));
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies these frame and rule parameters by value"
)]
fn hand_for(_: Asked, build: Res<'_, Build>) -> List<Upgrade, 3> {
    DEALS.fetch_add(1, Ordering::Relaxed);
    let mut hand = List::new();
    for upgrade in [Upgrade::Sword, Upgrade::Shield, Upgrade::Heart] {
        if !build.won.iter().any(|won| *won == upgrade) {
            assert!(hand.push(upgrade));
        }
    }
    hand
}

fn award(mut offers: Offers<'_, Upgrade>, mut build: ResMut<'_, Build>) {
    for answer in offers.accept() {
        assert!(build.won.push(answer.choice));
    }
    assert!(offers.accept().next().is_none());
}

fn cards(mut ui: Ui<'_>, mut offer: MyOffer<'_, Upgrade>) {
    if let Some(hand) = offer.open() {
        ui.modal("Choose an upgrade", |ui| {
            for upgrade in hand.choices() {
                if ui
                    .card(format!("{upgrade:?}"), "Keep this upgrade")
                    .key(upgrade)
                    .chosen()
                {
                    offer.choose(*upgrade);
                }
            }
            ui.status(offer.status());
        });
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies these frame and rule parameters by value"
)]
fn hand(offers: Offers<'_, Upgrade>) -> Vec<Upgrade> {
    offers
        .pending(Player::FIRST)
        .map_or_else(Vec::new, |hand| hand.choices().to_vec())
}

#[test]
fn hands_deal_against_prior_awards_and_rewind_with_the_world() -> Result {
    let mut game = Game::new("Queued hands")
        .resource(Build::default())
        .scene(|scene: &mut Scene| {
            scene.deals(hand_for);
            scene.on_enter(open);
            scene.rules(award);
            scene.each_frame(cards);
        })
        .test()?;
    assert_eq!(
        game.run(hand)?,
        [Upgrade::Sword, Upgrade::Shield, Upgrade::Heart]
    );
    assert_eq!(DEALS.load(Ordering::Relaxed), 1);
    game.away(Player::FIRST);
    game.step()?;
    game.back(Player::FIRST);
    game.step()?;
    assert_eq!(DEALS.load(Ordering::Relaxed), 1);
    let at_front = game.digest();
    let mut digests = Vec::new();
    for rewind in [false, true] {
        if rewind {
            game.rewind(3)?;
            assert_eq!(game.digest(), at_front);
        }
        for (index, upgrade) in [Upgrade::Sword, Upgrade::Shield, Upgrade::Heart]
            .into_iter()
            .enumerate()
        {
            game.screen().picture(true)?;
            let previous = game.run(hand)?;
            assert_eq!(
                previous,
                [Upgrade::Sword, Upgrade::Shield, Upgrade::Heart][index..]
            );
            game.screen().choose(upgrade)?;
            assert!(game.screen().has_text("Sending"));
            game.step()?;
            if rewind {
                assert_eq!(game.digest(), digests[index]);
            } else {
                digests.push(game.digest());
            }
        }
        assert_eq!(
            game.resource::<Build>()?
                .won
                .iter()
                .copied()
                .collect::<Vec<_>>(),
            [Upgrade::Sword, Upgrade::Shield, Upgrade::Heart]
        );
        assert_eq!(game.run(hand)?, []);
        assert_eq!(DEALS.load(Ordering::Relaxed), if rewind { 5 } else { 3 });
    }
    Ok(())
}
