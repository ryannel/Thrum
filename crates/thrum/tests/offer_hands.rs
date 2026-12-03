use std::sync::atomic::{AtomicUsize, Ordering};

use thrum::prelude::*;

static DEALS_FOR_JOINERS: AtomicUsize = AtomicUsize::new(0);

#[derive(Scene, Default)]
struct First;

#[derive(Scene)]
struct Second;

fn weapons() -> [u32; 2] {
    [11, 12]
}
fn shields() -> [u32; 2] {
    [21, 22]
}
fn per_player(asked: Asked) -> [u32; 2] {
    DEALS_FOR_JOINERS.fetch_add(1, Ordering::Relaxed);
    [10 + asked.player.index(), 20 + asked.player.index()]
}

fn open(mut offers: Offers<'_, u32>) {
    offers.open(Offer::to(Player::FIRST).choices_with(weapons));
    offers.open(Offer::to(Player::FIRST).choices_with(shields));
}

fn receipts(mut offers: Offers<'_, u32>) {
    let _ = offers.accept().count();
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies these frame and rule parameters by value"
)]
fn cards(offers: Offers<'_, u32>) -> (OfferId, Vec<u32>) {
    let hand = offers.pending(Player::FIRST).expect("dealt hand");
    (hand.offer, hand.choices().to_vec())
}

#[test]
fn a_named_function_is_kept_with_each_queued_offer() -> Result {
    let mut game = Game::new("Two functions")
        .scene(|scene: &mut Scene| {
            scene.deals((weapons, shields));
            scene.on_enter(open);
            scene.rules(receipts);
        })
        .test()?;
    let (id, first) = game.run(cards)?;
    assert_eq!(first, [11, 12]);
    game.screen().reply(id, 12_u32);
    game.step()?;
    assert_eq!(game.run(cards)?.1, [21, 22]);
    Ok(())
}

#[test]
fn a_joiner_is_dealt_their_own_hand() -> Result {
    fn open_for_each(mut offers: Offers<'_, u32>) {
        offers.open(Offer::to_each_player().choices_with(per_player));
    }
    let mut game = Game::new("Late hand")
        .scene(|scene: &mut Scene| {
            scene.deals(per_player);
            scene.on_enter(open_for_each);
        })
        .test()?;
    let first = game.run(cards)?;
    assert_eq!(DEALS_FOR_JOINERS.load(Ordering::Relaxed), 1);
    let joining = game.join()?;
    game.step()?;
    let next = game.run(move |offers: Offers<'_, u32>| {
        let joining = offers.pending(joining).unwrap();
        (joining.offer, joining.choices().to_vec())
    })?;
    assert_eq!(next, (first.0, vec![11, 21]));
    assert_eq!(game.run(cards)?, first);
    assert_eq!(DEALS_FOR_JOINERS.load(Ordering::Relaxed), 2);
    Ok(())
}

mod rules {
    pub(super) fn private_hand() -> [u32; 1] {
        [3]
    }
}

fn must_refuse(game: Game, words: &[&str]) {
    let Err(error) = game.test() else {
        panic!("game started")
    };
    let message = error.to_string();
    for word in words {
        assert!(message.contains(word), "{message}");
    }
}

#[test]
fn startup_refuses_unnameable_foreign_and_path_colliding_dealers() {
    fn listed<S: thrum::SceneType>(scene: &mut Scene<S>, one: bool) {
        if one {
            fn same() -> [u32; 1] {
                [1]
            }
            scene.deals(same);
        } else {
            fn same() -> [u32; 1] {
                [2]
            }
            scene.deals(same);
        }
    }
    must_refuse(
        Game::new("Foreign")
            .add(rules_module!(crate::offer_hands::rules))
            .scene(|scene: &mut Scene| scene.deals(weapons)),
        &["weapons", "outside", "rules module"],
    );
    must_refuse(
        Game::new("Closure").scene(|scene: &mut Scene| scene.deals(|| [1_u32])),
        &["closure", "scene.deals", "named function"],
    );
    must_refuse(
        Game::new("Same path")
            .scene(|scene: &mut Scene<First>| listed(scene, true))
            .scene(|scene: &mut Scene<Second>| listed(scene, false)),
        &["::same", "full path", "another name"],
    );
    assert_eq!(rules::private_hand(), [3]);
}

#[test]
fn a_bad_choices_with_does_not_commit_its_tick() -> Result {
    fn unlisted(mut offers: Offers<'_, u32>) {
        offers.open(Offer::to(Player::FIRST).choices_with(shields));
    }
    fn closure(mut offers: Offers<'_, u32>) {
        offers.open(Offer::to(Player::FIRST).choices_with(|| [9_u32]));
    }
    for (use_closure, name, callable) in [
        (false, "unlisted", "shields"),
        (true, "closure", "{{closure}}"),
    ] {
        let mut game = Game::new("Bad hand")
            .scene(move |scene: &mut Scene| {
                scene.deals(weapons);
                if use_closure {
                    scene.rules(closure);
                } else {
                    scene.rules(unlisted);
                }
            })
            .test()?;
        let expected = game.digest();
        let error = game.step().unwrap_err().to_string();
        for word in [name, callable, "choices_with", "scene.deals"] {
            assert!(error.contains(word), "{error}");
        }
        assert_eq!(game.digest(), expected);
        assert_eq!(
            game.run(|tick: Tick| tick.number())?,
            Tick::test(0).number()
        );
    }
    Ok(())
}
