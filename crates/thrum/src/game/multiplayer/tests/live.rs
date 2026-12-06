#[cfg(all(feature = "play", target_os = "macos"))]
#[test]
fn the_live_guest_replaces_its_timed_out_link_and_reclaims_the_stay() {
    use thrum_core::sim::RuleSetIdentity;
    use thrum_network::session::{ClientState, Host, Settings};
    use thrum_transport::memory::{Conditioner, Memory};

    use super::super::{
        drive,
        live::Guest,
        prediction,
        world::{MatchWorld, Role},
    };
    use super::seats::two_seats;
    use crate::{input::frame::session::Wire, prelude::*};

    let identity = RuleSetIdentity([19; 32]);
    let settings = Settings::default();
    let world = |role| {
        MatchWorld::new(
            two_seats().test().unwrap(),
            identity,
            settings.image_limit as usize,
            role,
        )
    };
    let mut host = world(Role::Listen).host(settings, [31; 16], 0).unwrap();
    host.start(0);
    let mut memory = Memory::new(
        thrum_transport::Profile {
            idle_ms: 150,
            ..thrum_transport::Profile::default()
        },
        Conditioner {
            delay_ms: 0,
            jitter_ms: 0,
            loss_ppm: 0,
            ..Conditioner::default()
        },
    )
    .unwrap();
    let [peer, authority] = memory.connect().unwrap();
    host.connect(authority, 0).unwrap();
    let mut guest = Guest::new(
        prediction::connect(
            world(Role::Replica {
                windowed_host: true,
            }),
            peer,
            0,
        ),
        memory.ticket(),
    );
    let mut now = 0;
    let mut pulse = |guest: &mut Guest, host: &mut Host<MatchWorld, Wire>, memory: &mut Memory| {
        now += u64::from(settings.tick_us);
        memory.advance(now / 1_000);
        host.advance(now, u64::MAX);
        memory.advance(now / 1_000);
        guest
            .advance_with_link(now, |ticket| {
                let [peer, authority] = memory.connect_ticket(ticket).map_err(drive::link_error)?;
                host.connect(authority, now).map_err(drive::link_error)?;
                Ok(peer)
            })
            .unwrap();
    };
    for _ in 0..60 {
        pulse(&mut guest, &mut host, &mut memory);
    }
    let before = &guest.session().world().game;
    let player = before.my_player().unwrap();
    let character = before.my_character().unwrap();
    let offer = before.offer::<u8>(player).unwrap().offer;
    let token = guest.session().token().unwrap();

    memory.cut(true);
    for _ in 0..15 {
        pulse(&mut guest, &mut host, &mut memory);
    }
    assert!(matches!(
        host.world().game.players().status(player),
        PlayerStatus::Away { .. }
    ));
    memory.cut(false);
    for _ in 0..100 {
        pulse(&mut guest, &mut host, &mut memory);
    }

    assert_eq!(guest.session().state(), &ClientState::Playing);
    assert!(guest.session().token() == Some(token));
    let after = &guest.session().world().game;
    assert_eq!(after.my_player().unwrap(), player);
    assert_eq!(after.my_character().unwrap(), character);
    assert_eq!(after.offer::<u8>(player).unwrap().offer, offer);

    host.stop();
    for _ in 0..60 {
        pulse(&mut guest, &mut host, &mut memory);
    }
    let screen = &guest.session().world().game.screen;
    assert!(screen.outbox_closed);
    assert!(screen.outbox.borrow().is_empty());
    let game = &mut guest.session_mut().world_mut().game;
    game.screen().click("Send command").unwrap();
    assert!(game.screen().has_text("The host ended the match."));
    assert!(game.screen().has_text("Command closed"));
    assert!(game.screen.outbox.borrow().is_empty());
}
