use crate::game::multiplayer::tests::fixture_game;
use thrum_network::session::PredictionEvent;

use super::super::{Link, TestMatch};
use crate::prelude::*;

#[derive(Scene, Default)]
struct Field;

#[derive(Command)]
struct CallStorm;

#[derive(Actions)]
struct Fly {
    #[bind(Key::Space)]
    hold: Button,
}

#[derive(Resource)]
struct Stormy(bool);

fn kite(joined: Joined) -> impl Spawn {
    (Transform2d::at(joined.player.index(), 0),)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
fn blow(at: &mut Transform2d, fly: &Fly, weather: Res<'_, Weather>, tick: Tick) {
    if !fly.hold.held {
        let wind = weather.wind_at(vec3(at.position.x, 0, at.position.y));
        at.position += vec2(wind.x, wind.z) * tick.dt();
    }
}

fn mood(
    mut commands: Commands<'_, CallStorm>,
    mut stormy: ResMut<'_, Stormy>,
    mut weather: ResMut<'_, Weather>,
) {
    if commands.read().next().is_some() {
        stormy.0 = true;
    }
    if stormy.0 {
        weather.turn_to(Weather::storm().wind(vec3(9, 0, 5)), seconds(3));
    }
}

fn windy() -> Game {
    Game::new("Windy match")
        .max_entities(8)
        .resource(Stormy(false))
        .multiplayer(Multiplayer::players(1..=4))
        .lobby(Lobby::standard().starts(Field))
        .scene(|scene: &mut Scene<Field>| {
            scene.weather(Weather::fair());
            scene.rules(mood);
            scene.players().spawn(kite).control(blow);
        })
}

#[test]
fn a_late_joiner_flies_in_the_hosts_wind_through_a_turn_without_a_correction() -> Result {
    // The kite alone is played ahead, as in a crowd.
    let mut table = TestMatch::setup(|| fixture_game(windy()))
        .tick_cost(seconds(0.005))
        .start_match()?;
    table.host().start()?;
    table.step_for(seconds(1))?;
    let peer = table.join(Link::delayed(seconds(0.06)))?;
    table.step_for(seconds(1))?;
    let host = table.host().resource::<Weather>()?;
    assert_eq!(host.wind_now(), vec3(4, 0, 0));
    assert_eq!(table.host().send(CallStorm), Delivery::Queued);
    // Until the host's order arrives, the kite is predicted in the old wind.
    table.step_for(seconds(0.5))?;
    let (mut compared, mut corrected) = (0, 0);
    for _ in 0..90 {
        table.pulse()?;
        for event in &table.peers[peer.0].observations {
            match event {
                PredictionEvent::Compared { equal: true, .. } => compared += 1,
                PredictionEvent::Compared { .. }
                | PredictionEvent::Corrected(_)
                | PredictionEvent::Replayed { .. } => corrected += 1,
            }
        }
    }
    let turning = table.peer(peer).resource::<Weather>()?.wind_now();
    assert!(turning.x > 5 && turning.x < 9, "{turning:?}");
    assert!(compared > 40 && corrected == 0, "{compared} {corrected}");
    assert!(table.digests_agree());
    Ok(())
}
