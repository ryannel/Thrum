use crate::game::multiplayer::tests::fixture_game;

use super::super::{Link, TestMatch};
use crate::prelude::*;

#[derive(Scene, Default)]
struct Arena;

#[derive(Actions)]
struct Swing {
    #[bind(Key::Space)]
    hit: Button,
}

#[derive(Event)]
struct Hit;

const WHACK: SoundAsset = SoundAsset::new("sounds/whack");

fn swing(_: &Transform2d, swing: &Swing, mut hits: Emit<'_, Hit>) {
    if swing.hit.pressed {
        hits.send(Hit);
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are value loans"
)]
fn whack(hits: Events<'_, Hit>, mut audio: Audio<'_>) {
    for _ in hits.read() {
        audio.play(WHACK);
    }
}

fn fighter(_: Joined) -> impl Spawn {
    (Transform2d::ORIGIN,)
}

fn game() -> Game {
    Game::new("Whack")
        .max_entities(4)
        .multiplayer(Multiplayer::players(1..=2))
        .lobby(Lobby::standard().starts(Arena))
        .scene(|scene: &mut Scene<Arena>| {
            scene.players().spawn(fighter).control(swing);
            scene.each_frame(whack);
        })
}

#[test]
fn a_predicted_hit_sound_plays_once_through_confirmation() -> Result {
    let mut table = TestMatch::new(|| fixture_game(game()))?;
    table.host().start()?;
    table.step_for(seconds(0.2))?;
    let peer = table.join(Link::delayed(seconds(0.06)))?;
    table.step_for(seconds(2))?;
    table.peer(peer).screen().picture(true)?;
    drop(table.peer(peer).screen().sounds());
    table.peer(peer).press(Swing::HIT);
    table.pulse()?;
    let authored = table.peers[peer.0].authored.unwrap();
    assert!(
        table.peer(peer).committed_tick() < authored,
        "the hit is predicted"
    );
    table.peer(peer).screen().picture(true)?;
    assert_eq!(
        table.peer(peer).screen().sounds().len(),
        1,
        "the predicted hit sounds"
    );
    table.step_for(seconds(0.75))?;
    assert!(
        table.peer(peer).committed_tick() >= authored,
        "the host confirmed the hit"
    );
    table.peer(peer).screen().picture(true)?;
    assert!(
        table.peer(peer).screen().sounds().is_empty(),
        "confirmation does not play the hit again"
    );
    println!("predicted hit sound played once at tick {authored}, confirmed without a replay");
    Ok(())
}
