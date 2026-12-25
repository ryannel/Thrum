use crate::game::multiplayer::tests::fixture_game;
use thrum_network::session::{CorrectionCause, PredictionEvent};

use super::super::{Link, Peer, TestMatch};
use crate::prelude::*;

#[derive(Scene, Default)]
struct Arena;

#[derive(Phase)]
enum Stage {
    Playing,
}

#[derive(Settings)]
struct Feel {
    #[toggle]
    extra_dust: bool,
}

#[derive(Command)]
enum Change {
    Dust,
    ResetPhase,
}

#[derive(Actions)]
struct Walk {
    #[bind(Keys::WASD)]
    direction: Stick,
    #[bind(Key::Space)]
    dust: Button,
}

#[derive(Event)]
struct Dust {
    player: Player,
    at: Vec2,
    extra: bool,
}

const WALL: Layer = Layer::new("wall");

fn change(
    mut commands: Commands<'_, Change>,
    mut feel: ResMut<'_, Feel>,
    mut phase: PhaseMut<'_, Stage>,
) {
    for (_, order) in commands.read() {
        match order {
            Change::Dust => feel.extra_dust = true,
            Change::ResetPhase => {
                phase.go_to(Stage::Playing);
            }
        }
    }
}

#[derive(Component)]
struct Roll(u32);

fn hero(joined: Joined) -> impl Spawn {
    (Transform2d::at(0, joined.player.index()), Roll(0))
}

fn wall(mut level: LevelMut2d<'_>) {
    level.add_rect(Rect::new(vec2(7, -1), vec2(8, 4)), WALL);
}

#[derive(Params)]
struct Reads<'a> {
    tick: Tick,
    phase: Phase<'a, Stage>,
    level: Level2d<'a>,
    feel: Res<'a, Feel>,
    random: Random,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "the control borrows the character Player component"
)]
fn steer(
    at: &mut Transform2d,
    player: &Player,
    walk: &Walk,
    reads: Reads<'_>,
    roll: &mut Roll,
    mut dust: Emit<'_, Dust>,
) {
    let Reads {
        tick,
        phase,
        level,
        feel,
        mut random,
    } = reads;
    roll.0 = random.below(u32::MAX);
    if tick.in_scene() >= seconds(2) && phase.is(Stage::Playing) {
        let next = level
            .move_shape(
                at.position,
                &Collider2d::circle(0.25),
                walk.direction * tick.dt(),
            )
            .on(WALL);
        at.follow(&next);
    }
    if walk.dust.pressed {
        dust.send(Dust {
            player: *player,
            at: at.position,
            extra: false,
        });
        if feel.extra_dust {
            dust.send(Dust {
                player: *player,
                at: at.position,
                extra: true,
            });
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are value loans"
)]
fn picture(events: Events<'_, Dust>, mut observed: Screen<'_, Vec<(Player, Vec2, bool)>>) {
    observed.extend(
        events
            .read()
            .map(|event| (event.player, event.at, event.extra)),
    );
}

fn game() -> Game {
    Game::new("Prediction")
        .max_entities(8)
        .settings::<Feel>()
        .multiplayer(Multiplayer::players(1..=4))
        .lobby(Lobby::standard().starts(Arena))
        .scene(|scene: &mut Scene<Arena>| {
            scene.phases(Stage::Playing);
            scene.on_enter(wall);
            scene.rules(change);
            scene.players().spawn(hero).control(steer);
            scene.each_frame(picture);
        })
}

/// A match whose world costs too much to play ahead, so that each player's own character alone is.
fn crowded() -> Result<TestMatch> {
    TestMatch::setup(|| fixture_game(game()))
        .tick_cost(seconds(0.005))
        .start_match()
}

fn dust_on(table: &mut TestMatch, peer: Peer) -> Vec<(Player, Vec2, bool)> {
    let game = table.peer(peer);
    game.screen().picture(true).unwrap();
    game.screen.setting_clone().unwrap_or_default()
}

#[test]
fn late_join_uses_host_clocks_and_corrects_held_input_resource_and_same_phase() -> Result {
    let mut table = crowded()?;
    table.step_for(seconds(0.25))?;
    table.host().start()?;
    table.step_for(seconds(0.25))?;
    let entered = table.host().authority.state.scene_entered;
    assert!(entered > 0);
    let peer = table.join(Link::delayed(seconds(0.06)))?;
    table.step_for(seconds(0.8))?;
    let hero = table.peer(peer).my_character()?;
    table.peer(peer).steer(Walk::DIRECTION, vec2(1, 0));
    // Advance to the exact authority tick at which the scene reaches 2 s.
    let release = entered + seconds(2).ticks(table.host().authority.program.rate());
    let mut equal = 0;
    while table.host().committed_tick() < release {
        assert_eq!(table.host().get::<Transform2d>(hero)?.position.x, Num::ZERO);
        table.pulse()?;
        equal += table.peers[peer.0]
            .observations
            .iter()
            .filter(|event| {
                matches!(
                    event,
                    PredictionEvent::Compared {
                        admitted: true,
                        equal: true,
                        ..
                    }
                )
            })
            .count();
    }
    assert!(equal > 5);
    let first = table.host().my_character()?;
    assert_ne!(
        table.host().get::<Roll>(first)?.0,
        table.host().get::<Roll>(hero)?.0
    );
    assert!(table.host().get::<Transform2d>(hero)?.position.x > Num::ZERO);
    println!(
        "Scene entered at {entered}, movement unlocked at host tick {release}; {equal} admitted predictions agree exactly"
    );

    table.peers[peer.0].carrier.cut(true);
    table.peer(peer).steer(Walk::DIRECTION, vec2(-1, 0));
    table.step_for(seconds(0.28))?;
    table.peers[peer.0].carrier.cut(false);
    let mut held = None;
    for _ in 0..90 {
        table.pulse()?;
        for event in &table.peers[peer.0].observations {
            if let PredictionEvent::Corrected(correction) = event
                && correction.cause == CorrectionCause::HeldFrame
            {
                held = Some(correction.tick);
            }
        }
        if held.is_some() {
            break;
        }
    }
    println!("Held frame correction at {held:?}");
    assert!(held.is_some());

    table.peer(peer).steer(Walk::DIRECTION, Vec2::ZERO);
    table.step_for(seconds(0.75))?;
    let stationary = table.host().get::<Transform2d>(hero)?;
    for order in [Change::Dust, Change::ResetPhase] {
        let resource = matches!(order, Change::Dust);
        assert_eq!(table.host().send(order), Delivery::Queued);
        let mut corrected = false;
        let mut equal_after = false;
        for _ in 0..80 {
            table.pulse()?;
            for event in &table.peers[peer.0].observations {
                match event {
                    PredictionEvent::Corrected(correction) => {
                        let same = correction.before.columns.get::<Transform2d>()
                            == Some(&stationary)
                            && correction.after.columns.get::<Transform2d>() == Some(&stationary);
                        let changed = if resource {
                            correction
                                .before
                                .resources
                                .get::<Feel>()
                                .is_some_and(|feel| !feel.extra_dust)
                                && correction
                                    .after
                                    .resources
                                    .get::<Feel>()
                                    .is_some_and(|feel| feel.extra_dust)
                        } else {
                            correction.before.state.phase == correction.after.state.phase
                                && correction.before.state.phase_clock.elapsed
                                    > correction.after.state.phase_clock.elapsed
                        };
                        if same && changed {
                            corrected = true;
                            println!(
                                "Stationary {} correction at tick {}",
                                if resource { "setting" } else { "same phase" },
                                correction.tick
                            );
                        }
                    }
                    PredictionEvent::Compared {
                        admitted: true,
                        equal: true,
                        ..
                    } if corrected => equal_after = true,
                    PredictionEvent::Compared { .. } | PredictionEvent::Replayed { .. } => {}
                }
            }
            if equal_after {
                break;
            }
        }
        assert!(corrected && equal_after);
    }
    assert!(table.digests_agree());
    Ok(())
}

#[test]
fn two_players_predict_own_dust_and_only_unseen_emissions_confirm() -> Result {
    let mut table = crowded()?;
    table.host().start()?;
    table.step_for(seconds(0.2))?;
    let a = table.join(Link::delayed(seconds(0.06)))?;
    let b = table.join(Link::delayed(seconds(0.06)))?;
    table.step_for(seconds(2))?;
    let player_a = table.peer(a).my_player()?;
    let player_b = table.peer(b).my_player()?;
    let at_a = vec2(0, player_a.index());
    let at_b = vec2(0, player_b.index());
    // Change the resource through an ordered command. The first speculative
    // picture of the same input tick still reads the old value.
    assert_eq!(table.host().send(Change::Dust), Delivery::Queued);
    table.peer(a).press(Walk::DUST);
    table.peer(b).press(Walk::DUST);
    table.pulse()?;
    let authored_a = table.peers[a.0].authored.unwrap();
    let authored_b = table.peers[b.0].authored.unwrap();
    assert_eq!(authored_a, authored_b);
    assert!(table.peer(a).committed_tick() < authored_a);
    assert!(table.peer(b).committed_tick() < authored_b);
    assert_eq!(dust_on(&mut table, a), [(player_a, at_a, false)]);
    assert_eq!(dust_on(&mut table, b), [(player_b, at_b, false)]);
    table.step_for(seconds(0.75))?;
    for (peer, local, other) in [
        (a, (player_a, at_a), (player_b, at_b)),
        (b, (player_b, at_b), (player_a, at_a)),
    ] {
        let delivered = dust_on(&mut table, peer);
        assert_eq!(delivered.len(), 4, "{delivered:?}");
        assert_eq!(delivered[0], (local.0, local.1, false));
        for expected in [
            (local.0, local.1, true),
            (other.0, other.1, false),
            (other.0, other.1, true),
        ] {
            assert!(delivered[1..].contains(&expected), "{delivered:?}");
        }
        assert_eq!(dust_on(&mut table, peer), delivered);
    }
    println!(
        "Both players predicted their own dust at tick {authored_a}; correction and confirmation add only the unseen ordinals and the other player's dust"
    );
    Ok(())
}
