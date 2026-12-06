use thrum_core::{
    ActorId, Origin, PeerId,
    profile::StateBytes,
    sim::{InputFrame, RuleSetIdentity},
};
use thrum_network::session::{RosterEvents, SLOTS, Settings as SessionSettings, World};

use super::super::world::{MatchWorld, Role};
use crate::{TestGame, prelude::*};

const IDENTITY: RuleSetIdentity = RuleSetIdentity([47; 32]);
const SLOT: Slot = Slot::new("checkpoint");

#[derive(Resource)]
struct Live(u32);

#[derive(Save)]
struct Checkpoint(u32);

#[derive(Scene, Default)]
struct Lobby;

#[derive(Scene)]
struct Arena;

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies rule parameters as value loans"
)]
fn capture(live: Res<'_, Live>) -> Checkpoint {
    Checkpoint(live.0)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies rule parameters as value loans"
)]
fn capture_rule(live: Res<'_, Live>, mut saving: Saving<'_>) {
    if live.0 == 40 {
        saving.request::<Checkpoint>(SLOT);
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters as value loans"
)]
fn screen(mut ui: Ui<'_>, saves: Saves<'_>, mut request: Request<'_>) {
    ui.top_left(|ui| {
        ui.text(if saves.can_save::<Checkpoint>() {
            "Can save"
        } else {
            "Cannot save"
        });
        if ui.button("Save").clicked() {
            saves.save::<Checkpoint>(SLOT);
        }
        if ui.button("Restore").clicked() {
            request.scene(Arena).restoring::<Checkpoint>(SLOT);
        }
    });
}

fn game() -> Game {
    Game::new("Match save authority")
        .max_entities(8)
        .multiplayer(Multiplayer::players(1..=4))
        .resource(Live(30))
        .save(capture)
        .scene(|scene: &mut Scene<Lobby>| {
            scene.accepts::<Arena>();
            scene.players().spawn(|| (Transform2d::at(0, 0),));
            scene.each_frame(screen);
            scene.rules(capture_rule);
        })
        .scene(|_: &mut Scene<Arena>| {})
}

fn limit() -> usize {
    SessionSettings::default().image_limit as usize
}

fn world(value: u32, role: Role) -> MatchWorld {
    let setup = game().test_setup().with_save(SLOT, Checkpoint(value));
    MatchWorld::new(setup.start().unwrap(), IDENTITY, limit(), role)
}

fn quiet_tick(world: &mut MatchWorld) {
    let tick = world.tick() + 1;
    let frames: [_; SLOTS] = std::array::from_fn(|seat| {
        let seat = seat as u64;
        InputFrame::new(
            Origin {
                peer: PeerId(seat),
                connection_epoch: 1,
                sequence: tick,
            },
            ActorId(seat),
            tick,
            [0.0; 3],
        )
    });
    world.step(&frames, RosterEvents::default()).unwrap();
}

fn slot(game: &TestGame) -> u32 {
    let Loaded::Ready(value) = game.slot::<Checkpoint>(SLOT) else {
        panic!("the checkpoint must still be readable")
    };
    value.0
}

#[test]
fn repairs_do_not_give_a_guest_the_hosts_saves_or_let_its_screen_restore() {
    let mut host = world(10, Role::Listen);
    let guest_role = Role::Replica {
        windowed_host: true,
    };
    let mut guest = world(20, guest_role);
    let mut control = world(20, guest_role);
    quiet_tick(&mut host);
    assert!(host.game.screen().has_text("Can save"));
    let mut bytes = StateBytes::new(limit());
    host.image(&mut bytes).unwrap();
    let bytes = bytes.into_bytes().unwrap();
    guest.restore(host.tick(), &bytes).unwrap();
    control.restore(host.tick(), &bytes).unwrap();
    assert_eq!(slot(&guest.game), 20);
    assert_eq!(guest.game.resource::<Live>().unwrap().0, 30);
    assert!(guest.game.screen().has_text("Cannot save"));
    for action in ["Save", "Restore"] {
        guest.game.screen().click(action).unwrap();
        let SaveStatus::Failed(reason) = guest.game.save_status(SLOT) else {
            panic!("a guest's {action} must be refused")
        };
        assert!(reason.contains("only the host's screen"), "{reason}");
        assert!(guest.game.screen.requested_scene.get_mut().is_none());
        assert!(guest.game.screen.requested_restore.get_mut().is_none());
        for world in [&mut host, &mut control, &mut guest] {
            quiet_tick(world);
            assert!(world.game.in_scene::<Lobby>());
        }
        assert_eq!(guest.digest(), control.digest());
        assert_eq!(host.digest(), control.digest());
        assert_eq!(slot(&host.game), 10);
        assert_eq!(slot(&guest.game), 20);
    }
    println!(
        "Guest save and restore refused, local and host slots held 20 and 10, all matched control"
    );
}

#[test]
fn a_windowless_host_has_no_solo_seat_but_rules_can_write_its_slot() {
    let mut world = super::headless(game(), IDENTITY, 0, limit()).unwrap();
    assert_eq!(world.game.players().count(), 0);
    assert_eq!(world.game.count::<With<Transform2d>>(), 0);
    assert!(world.game.screen().has_text("Cannot save"));
    world.game.screen().click("Restore").unwrap();
    let SaveStatus::Failed(reason) = world.game.save_status(SLOT) else {
        panic!("a host without a screen must refuse restoring")
    };
    assert!(reason.contains("continues"), "{reason}");
    world.game.set_resource(Live(40)).unwrap();
    let mut host = world.host(SessionSettings::default(), [6; 16], 0).unwrap();
    host.start(0);
    host.advance(u64::from(SessionSettings::default().tick_us), 1);
    assert_eq!(host.world().tick(), 1);
    assert_eq!(host.world().game.players().count(), 0);
    assert_eq!(slot(&host.world().game), 40);
    println!("Windowless screen restore refused, rule saved 40 without a local seat");
}

#[test]
fn a_replica_runs_the_saving_rule_without_writing_the_rule_request_to_disk() {
    let mut host = world(10, Role::Listen);
    let mut guest = world(
        20,
        Role::Replica {
            windowed_host: true,
        },
    );
    host.game.set_resource(Live(40)).unwrap();
    guest.game.set_resource(Live(40)).unwrap();
    quiet_tick(&mut host);
    quiet_tick(&mut guest);
    assert_eq!(host.digest(), guest.digest());
    assert_eq!(slot(&host.game), 40);
    assert_eq!(slot(&guest.game), 20);
}
