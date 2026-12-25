use thrum_core::sim::RuleSetIdentity;
use thrum_network::session::{ClientState, Controls, Settings, World};
use thrum_transport::{
    Profile,
    memory::{Conditioner, Memory},
};

use super::super::world::{MatchWorld, Role};
use crate::{
    input::{command::Message, frame::session::Sample},
    prelude::*,
};

#[derive(Resource, Default)]
struct Run {
    ticks: u64,
    commands: u16,
    from: Option<Player>,
}

#[derive(Command)]
struct Ready;

#[derive(Command)]
struct Adjust;

#[derive(Resource, Default)]
struct Adjustments(u32);

fn adjust(
    mut commands: Commands<'_, Adjust>,
    mut count: ResMut<'_, Adjustments>,
    mut transforms: Query<'_, &mut Transform2d>,
) {
    for _ in commands.read() {
        count.0 += 1;
        for at in &mut transforms {
            at.position += vec2(3, 0);
        }
    }
}

fn spawn() -> impl Spawn {
    (Transform2d::at(0, 0),)
}

fn play(mut run: ResMut<'_, Run>, mut ready: Commands<'_, Ready>) {
    run.ticks += 1;
    for (player, _) in ready.read() {
        run.commands += 1;
        run.from = Some(player);
    }
}

fn game() -> Game {
    Game::new("Paused match")
        .max_entities(8)
        .add(crate::RulesModule::declared(
            module_path!(),
            module_path!(),
            Some("paused-match-rehearsal"),
            None,
            (None, None, "paused-match", None),
        ))
        .multiplayer(Multiplayer::players(1..=4).pause(Pausing::Anyone))
        .resource(Run::default())
        .resource(Adjustments::default())
        .scene(|scene: &mut Scene| {
            scene.players().spawn(spawn);
            scene.rules(play);
            scene.rules(adjust.even_when_paused());
        })
}

fn world(role: Role) -> MatchWorld {
    MatchWorld::new(
        game().test().unwrap(),
        RuleSetIdentity([123; 32]),
        Settings::default().image_limit as usize,
        role,
    )
}

#[test]
fn a_guest_pause_preserves_the_clock_and_reads_the_queued_command_once_after_resume() {
    let settings = Settings::default();
    let period = u64::from(settings.tick_us);
    let mut home = world(Role::Listen);
    home.game.start_recording().unwrap();
    let mut host = home.host(settings, [18; 16], 0).unwrap();
    let mut memory = Memory::new(Profile::default(), Conditioner::default()).unwrap();
    let [peer, authority] = memory.connect().unwrap();
    host.connect(authority, 0).unwrap();
    let mut client = super::client(
        world(Role::Replica {
            windowed_host: true,
        }),
        peer,
        0,
    );
    let mut endpoints = std::collections::BTreeMap::new();
    let mut paused_tick = None;
    let mut resumed_tick = None;
    let mut guest_paused = false;
    host.start(0);
    for tick in 1..=180 {
        let now = tick * period;
        memory.advance(now / 1_000);
        host.advance(now, tick);
        let world = host.world();
        let state = &world.game.authority.state;
        let run = world.game.resource::<Run>().unwrap();
        let by = state.pause.as_ref().and_then(|pause| pause.by);
        let endpoint = world.tick();
        endpoints.insert(endpoint, world.digest());
        if let Some(player) = by {
            let (frozen, since) = *paused_tick.get_or_insert((run.ticks, endpoint));
            assert_eq!(player.index(), 1);
            assert_eq!((run.ticks, run.commands), (frozen, 0));
            assert!(endpoint >= since);
        } else if let Some((frozen, since)) = paused_tick {
            let resumed = *resumed_tick.get_or_insert(endpoint);
            assert!(resumed - since >= 20);
            assert_eq!(run.ticks, frozen + endpoint - resumed + 1);
            assert_eq!(run.commands, 1);
            assert_eq!(run.from.unwrap().index(), 1);
        }
        memory.advance(now / 1_000);
        client.advance(now, |_| Controls::axes([0.0; 3])).unwrap();
        while client.result().is_some() {}
        if tick == 70 {
            assert_eq!(client.state(), &ClientState::Playing);
            client
                .command(&Sample::pause(crate::runtime::PauseAsk::Switch(true)))
                .unwrap();
        }
        if tick == 90 {
            let guest = &client.world().game;
            let pause = guest.authority.state.pause.as_ref().unwrap();
            assert_eq!(pause.by.unwrap().index(), 1);
            guest_paused = true;
            let ready = Message::new(Player::FIRST, Ready).unwrap();
            let action = Sample::command(&ready, &guest.authority.program).unwrap();
            client.command(&action).unwrap();
        }
        if tick == 110 {
            client
                .command(&Sample::pause(crate::runtime::PauseAsk::Switch(false)))
                .unwrap();
        }
    }
    assert!(guest_paused);
    let resumed = resumed_tick.expect("receive the unpause");
    client.settle();
    let guest = client.world();
    assert_eq!(endpoints.get(&guest.tick()), Some(&guest.digest()));
    assert_eq!(guest.game.resource::<Run>().unwrap().commands, 1);
    let recording = host.world().game.recording.as_ref().unwrap();
    assert_eq!(
        recording.digests().skip(1).collect::<Vec<_>>(),
        endpoints.into_iter().collect::<Vec<_>>()
    );
    let replay = game()
        .play_run(recording.copied_for_replay().unwrap())
        .unwrap();
    assert_eq!(replay.digest(), host.world().digest());
    assert_eq!(
        replay.resource::<Run>().unwrap(),
        host.world().game.resource::<Run>().unwrap()
    );
    println!(
        "guest paused at {}, resumed at {resumed}, and confirmed digest {:016x} at {}",
        paused_tick.unwrap().1,
        guest.digest(),
        guest.tick()
    );
}

#[test]
fn a_windowless_recording_replays_without_creating_a_solo_player() {
    let settings = Settings::default();
    let mut world = super::headless(
        game(),
        RuleSetIdentity([123; 32]),
        0,
        settings.image_limit as usize,
    )
    .unwrap();
    world.game.start_recording().unwrap();
    let mut host = world.host(settings, [19; 16], 0).unwrap();
    host.start(0);
    host.advance(u64::from(settings.tick_us) * 2, 2);
    let record = host
        .world()
        .game
        .recording
        .as_ref()
        .unwrap()
        .copied_for_replay()
        .unwrap();
    let replay = game().play_run(record).unwrap();
    assert_eq!(replay.committed_tick(), 2);
    assert_eq!(replay.players().count(), 0);
    assert_eq!(replay.digest(), host.world().digest());
}

#[test]
fn a_marked_command_run_replays_solo_and_matches_live_play_after_empty_paused_ticks() {
    let mut solo = world(Role::Listen);
    solo.game.start_recording().unwrap();
    let mut endpoints = vec![(solo.tick(), solo.digest())];
    for tick in 1..=5 {
        match tick {
            2 => solo.game.pause(),
            3 => assert_eq!(solo.game.send(Adjust), Delivery::Queued),
            4 => solo.game.unpause(),
            _ => {}
        }
        solo.game.step().unwrap();
        endpoints.push((solo.tick(), solo.digest()));
    }
    let run = solo.game.recording.as_ref().unwrap();
    assert_eq!(run.digests().collect::<Vec<_>>(), endpoints);
    let mut replay = MatchWorld::new(
        game()
            .open_recording(run.copied_for_replay().unwrap())
            .unwrap(),
        solo.identity(),
        solo.limit,
        Role::Listen,
    );
    for (tick, digest) in endpoints {
        assert_eq!((replay.tick(), replay.digest()), (tick, digest));
        replay.game.replay_commit().unwrap();
    }
    assert!(replay.game.replay_finished);

    let settings = Settings::default();
    let period = u64::from(settings.tick_us);
    let mut host = world(Role::Listen).host(settings, [31; 16], 0).unwrap();
    let message = Message::new(Player::FIRST, Adjust).unwrap();
    let adjust = Sample::command(&message, &host.world().game.authority.program).unwrap();
    host.start(0);
    for tick in 1..=8 {
        let action = match tick {
            2 => Some(Sample::pause(crate::runtime::PauseAsk::Switch(true))),
            5 => Some(adjust.clone()),
            7 => Some(Sample::pause(crate::runtime::PauseAsk::Switch(false))),
            _ => None,
        };
        host.stage_local(tick, [0.0; 3], action).unwrap();
        host.advance(tick * period, tick);
        assert!(host.take_step_error().is_none());
        assert_eq!(host.world().tick(), tick);
        let game = &host.world().game;
        assert_eq!(game.authority.state.paused(), (2..7).contains(&tick));
        assert_eq!(
            game.resource::<Adjustments>().unwrap().0,
            u32::from(tick >= 5)
        );
    }
    let live = host.world();
    assert_eq!(live.tick(), solo.tick() + 3);
    assert_eq!(
        live.game.resource::<Run>().unwrap(),
        solo.game.resource::<Run>().unwrap()
    );
    for world in [&solo, &replay, live] {
        assert_eq!(world.game.resource::<Run>().unwrap().ticks, 3);
        assert_eq!(world.game.resource::<Adjustments>().unwrap().0, 1);
        let hero = world.game.character(Player::FIRST).unwrap();
        assert_eq!(
            world.game.get::<Transform2d>(hero).unwrap().position,
            vec2(3, 0)
        );
    }
    println!(
        "solo and replay agree at all six endpoints; live matches the solo rule count and transform at tick {} instead of {}",
        live.tick(),
        solo.tick()
    );
}
