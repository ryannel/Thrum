// platform-only tests: only the Mac's shell replaces a link that dropped
#[cfg(all(feature = "play", target_os = "macos"))]
mod reconnecting {
    use thrum_core::sim::RuleSetIdentity;
    use thrum_network::session::{ClientState, Host, Settings};
    use thrum_transport::memory::{Conditioner, Memory};

    use super::super::super::{
        drive,
        live::Guest,
        prediction,
        world::{MatchWorld, Role},
    };
    use std::time::Duration;

    use thrum_test_support::Scratch;

    use super::super::seats::two_seats;
    use super::progress::{Own, counting, kept};
    use crate::{
        TestSetup,
        game::{
            multiplayer::{SessionState, live::RunningGame, screen::Intent},
            save::profile::Intake,
        },
        input::frame::session::Wire,
        prelude::*,
        save::Backend,
    };

    /// A host and one live guest on a simulated carrier that can be cut.
    struct Table {
        host: Host<MatchWorld, Wire>,
        guest: Guest,
        memory: Memory,
        now: u64,
    }

    impl Table {
        fn new(host: TestSetup, guest: TestSetup) -> Self {
            let world = |setup: TestSetup, role| {
                let identity = RuleSetIdentity([19; 32]);
                let mut game = setup.start().unwrap();
                game.save_session_home(identity).unwrap();
                MatchWorld::new(
                    game,
                    identity,
                    Settings::default().image_limit as usize,
                    role,
                )
            };
            let mut host = world(host, Role::Listen)
                .host(Settings::default(), [31; 16], 0)
                .unwrap();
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
            let replica = world(
                guest,
                Role::Replica {
                    windowed_host: true,
                },
            );
            Self {
                host,
                guest: Guest::new(prediction::connect(replica, peer, 0), memory.ticket()),
                memory,
                now: 0,
            }
        }

        fn pulse(&mut self) {
            self.now += u64::from(Settings::default().tick_us);
            let now = self.now;
            self.memory.advance(now / 1_000);
            self.host.advance(now, u64::MAX);
            self.memory.advance(now / 1_000);
            let (memory, host) = (&mut self.memory, &mut self.host);
            self.guest
                .advance_with_link(now, |ticket| {
                    let [peer, authority] =
                        memory.connect_ticket(ticket).map_err(drive::link_error)?;
                    host.connect(authority, now).map_err(drive::link_error)?;
                    Ok(peer)
                })
                .unwrap();
        }

        fn pulses(&mut self, count: u32) {
            for _ in 0..count {
                self.pulse();
            }
        }

        fn uploaded(&self) -> Option<usize> {
            let resources = &self.host.world().game.authority.state.resources;
            resources.get::<Intake>().unwrap().offset(1)
        }
    }

    #[test]
    fn the_live_guest_replaces_its_timed_out_link_and_reclaims_the_stay() {
        let mut table = Table::new(two_seats().test_setup(), two_seats().test_setup());
        table.pulses(60);
        let before = &table.guest.session().world().game;
        let player = before.my_player().unwrap();
        let character = before.my_character().unwrap();
        let offer = before.offer::<u8>(player).unwrap().offer;
        let token = table.guest.session().token().unwrap();

        table.memory.cut(true);
        table.pulses(15);
        assert!(matches!(
            table.host.world().game.players().status(player),
            PlayerStatus::Away { .. }
        ));
        table.memory.cut(false);
        table.pulses(100);

        assert_eq!(table.guest.session().state(), &ClientState::Playing);
        assert!(table.guest.session().token() == Some(token));
        let after = &table.guest.session().world().game;
        assert_eq!(after.my_player().unwrap(), player);
        assert_eq!(after.my_character().unwrap(), character);
        assert_eq!(after.offer::<u8>(player).unwrap().offer, offer);

        table.host.stop();
        table.pulses(60);
        let screen = &table.guest.session().world().game.screen;
        assert!(screen.outbox_closed);
        assert!(screen.outbox.borrow().is_empty());
        let game = &mut table.guest.session_mut().world_mut().game;
        game.screen().click("Send command").unwrap();
        assert!(game.screen().has_text("The host ended the match."));
        assert!(game.screen().has_text("Command closed"));
        assert!(game.screen.outbox.borrow().is_empty());
    }

    /// The link goes, and then the host does, so nobody tells the guest that the match is over.
    #[test]
    fn a_guest_nobody_answers_is_told_so_and_gives_up() {
        let joining = |table: &Table| match &table.guest.session().world().game.screen.session.state
        {
            SessionState::Joining { progress } => *progress,
            _ => "",
        };
        let mut table = Table::new(with_books(seconds(0.5)), with_books(seconds(0.5)));
        table.pulses(60);
        table.memory.cut(true);
        table.pulses(60);
        assert_eq!(
            joining(&table),
            "The connection was lost. Returning to the match"
        );
        table.pulses(10 * 60);
        assert!(joining(&table).starts_with("The host does not answer."));
        table.pulses(14 * 60);
        let state = &table.guest.session().world().game.screen.session.state;
        let SessionState::Closed { reason } = state else {
            panic!("still asks after 25 seconds: {state:?}")
        };
        assert!(reason.starts_with("The host did not answer."), "{reason}");
    }

    #[derive(Save, Default)]
    struct Book {
        best: u16,
        pages: List<u64, 1024>,
    }

    fn with_books(grace: Seconds) -> TestSetup {
        Game::new("Books")
            .multiplayer(Multiplayer::players(1..=4).grace(grace))
            .profile::<Book>(Slot::new("book"))
            .scene(|_: &mut Scene| {})
            .test_setup()
    }

    /// The link drops with the upload part way: some pieces have landed and others were sent and lost.
    #[test]
    fn a_link_lost_during_a_profile_upload_still_seats_the_player() {
        // Back within the grace, and after it, when the host has given the seat up.
        for (grace, cut) in [(seconds(30), 15), (seconds(0.5), 90)] {
            let mut pages = List::new();
            for page in 0..1024 {
                assert!(pages.push(page));
            }
            let guest = with_books(grace).with_profile(Book { best: 9, pages });
            let mut table = Table::new(with_books(grace), guest);
            while table.uploaded().is_none_or(|bytes| bytes < 2_000) {
                assert!(table.now < 3_000_000, "the upload never began");
                table.pulse();
            }
            table.memory.cut(true);
            table.pulses(cut);
            assert_eq!(table.host.world().game.players().count(), 1);
            table.memory.cut(false);
            table.pulses(200);
            assert_eq!(table.guest.session().state(), &ClientState::Playing);
            let player = table.guest.session().world().game.my_player();
            let player = player.expect("the returning guest has a seat");
            for game in [
                &table.host.world().game,
                &table.guest.session().world().game,
            ] {
                assert_eq!(game.profile::<Book>(player).unwrap().best, 9);
                assert_eq!(game.profile::<Book>(player).unwrap().pages.len(), 1024);
            }
        }
    }

    /// A guest whose stay ended while it was away comes back as a new player.
    #[test]
    fn a_guest_back_after_its_seat_was_given_up_takes_a_new_one() {
        let mut table = Table::new(with_books(seconds(0.5)), with_books(seconds(0.5)));
        table.pulses(60);
        let first = table.guest.session().world().game.my_player().unwrap();
        table.memory.cut(true);
        table.pulses(90);
        assert_eq!(table.host.world().game.players().count(), 1);
        table.memory.cut(false);
        table.pulses(200);
        let game = &table.guest.session().world().game;
        assert_ne!(game.my_player().expect("a new seat"), first);
        assert_eq!(table.host.world().game.players().count(), 2);
    }

    /// The guest takes home what it earned, and none of the host's own progress.
    #[test]
    fn a_guest_who_leaves_keeps_the_progress_made_in_the_match() {
        let folder = Scratch::new("guest-progress");
        let mut guest = counting().test_setup();
        guest.game.description.save_setup.backend = Backend::native(folder.path().to_owned());
        let mut table = Table::new(counting().test_setup(), guest);
        table.pulses(80);
        let Table { guest, now, .. } = table;
        let mut game = RunningGame::Guest(Box::new(guest));
        let earned = kept(&game).1;
        assert!(earned > 5, "{earned}");
        *game.screen.session.intent.get_mut() = Some(Intent::Leave);
        game.advance_match(Duration::from_micros(now)).unwrap();
        assert!(!game.is_match());
        assert_eq!(kept(&game), (0, earned));
        assert_eq!(game.profile::<Own>(Player::FIRST).unwrap().0, earned);
        game.step().unwrap();
        assert_eq!(kept(&game), (1, earned + 1));
    }
}

// platform-only tests: they host from the solo game, as only the Mac's shell does
#[cfg(all(feature = "play", target_os = "macos"))]
mod hosting {
    use std::time::{Duration, Instant};

    use thrum_test_support::Scratch;

    use super::super::{fixture_game, seats::two_seats};
    use super::progress::{Own, Records, counting, kept};
    use crate::{
        game::multiplayer::{SessionState, live::RunningGame, screen::Intent},
        prelude::*,
        save::Backend,
    };

    fn reason(game: &RunningGame) -> Option<&str> {
        match &game.screen.session.state {
            SessionState::Closed { reason } => Some(reason),
            _ => None,
        }
    }

    /// The solo game is back, ticks, and can host again once its lobby is left.
    fn plays_on(game: &mut RunningGame) {
        assert!(matches!(game, RunningGame::Solo(_)));
        let tick = game.committed_tick();
        game.step().unwrap();
        assert_eq!(game.committed_tick(), tick + 1);
        game.screen().click("Return to lobby").unwrap();
        assert_eq!(game.advance_match(Duration::from_millis(1)).unwrap(), None);
        assert_eq!(game.screen.session.state, SessionState::Alone);
        assert!(game.screen().has_text("Host a match"));
    }

    #[test]
    fn a_port_already_taken_leaves_the_solo_game_with_the_reason() {
        let taken = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut game = fixture_game(two_seats()).test().unwrap();
        game.step().unwrap();
        let identity = game.match_identity().unwrap();
        let mut game =
            RunningGame::listen(game, identity, taken.local_addr().unwrap(), true).unwrap();
        let started = Instant::now();
        while game.is_match() {
            assert!(started.elapsed() < Duration::from_secs(5));
            game.advance_match(Duration::ZERO).unwrap();
            std::thread::yield_now();
        }
        let why = reason(&game).unwrap();
        assert!(why.contains("could not open"), "{why}");
        plays_on(&mut game);
    }

    #[test]
    fn a_match_that_cannot_be_set_up_never_takes_the_solo_game() {
        // Longer than a match can keep a seat, which `thrum check` refuses.
        let too_long = Multiplayer::players(1..=2).grace(seconds(3_600));
        let game = fixture_game(two_seats().multiplayer(too_long))
            .test()
            .unwrap();
        let mut game = RunningGame::Solo(Box::new(game));
        *game.screen.session.intent.get_mut() = Some(Intent::Host);
        assert_eq!(game.advance_match(Duration::ZERO).unwrap(), None);
        let why = reason(&game).unwrap();
        assert!(why.contains("grace"), "{why}");
        plays_on(&mut game);
    }

    /// The host takes home the shared progress and their own, also when no write of it reached the disk before.
    #[test]
    fn a_host_who_leaves_keeps_the_progress_made_in_the_match() {
        for blocked in [false, true] {
            let place = Scratch::new("host-progress");
            let folder = place.join("saves");
            if blocked {
                // Nothing can be written below a plain file.
                std::fs::write(&folder, "").unwrap();
            }
            let mut game = fixture_game(counting());
            game.description.save_setup.backend = Backend::native(folder.clone());
            let mut game = game.test().unwrap();
            game.step().unwrap();
            let mut game = RunningGame::Solo(Box::new(game));
            *game.screen.session.intent.get_mut() = Some(Intent::Host);
            let mut now = Duration::ZERO;
            for _ in 0..40 {
                game.advance_match(now).unwrap();
                now += Duration::from_millis(17);
            }
            assert!(game.is_match());
            let earned = game.saved::<Records>().unwrap().0;
            assert!(earned > 5, "{earned}");
            *game.screen.session.intent.get_mut() = Some(Intent::Leave);
            game.advance_match(now).unwrap();
            assert!(!game.is_match());
            assert_eq!(game.saved::<Records>().unwrap().0, earned);
            assert_eq!(game.profile::<Own>(Player::FIRST).unwrap().0, earned);
            if blocked {
                std::fs::remove_file(&folder).unwrap();
            } else {
                assert_eq!(kept(&game), (earned, earned));
            }
            game.step().unwrap();
            drop(game);
            let mut again = fixture_game(counting());
            again.description.save_setup.backend = Backend::native(folder);
            let again = again.test().unwrap();
            assert_eq!(again.saved::<Records>().unwrap().0, earned + 1);
            assert_eq!(again.profile::<Own>(Player::FIRST).unwrap().0, earned + 1);
        }
    }
}

#[cfg(all(feature = "play", target_os = "macos"))]
mod progress {
    use crate::{TestGame, prelude::*};

    #[derive(Save, Default)]
    pub(super) struct Records(pub(super) u32);
    #[derive(Save, Default)]
    pub(super) struct Own(pub(super) u32);

    fn earn(
        mut records: ResMut<'_, Records>,
        mut own: ResMut<'_, PerPlayer<Own>>,
        players: Players<'_>,
    ) {
        records.0 += 1;
        for player in players.iter() {
            if let Some(own) = own.get_mut(player) {
                own.0 += 1;
            }
        }
    }

    /// A game whose every tick earns something, for the world and for each player.
    pub(super) fn counting() -> Game {
        Game::new("Counting")
            .multiplayer(Multiplayer::players(1..=2))
            .saved::<Records>(Slot::new("records"))
            .profile::<Own>(Slot::new("own"))
            .scene(|scene: &mut Scene| scene.rules(earn))
    }

    /// What the two slots of this machine hold.
    pub(super) fn kept(game: &TestGame) -> (u32, u32) {
        let records = match game.slot::<Records>(Slot::new("records")) {
            Loaded::Ready(Records(records)) => records,
            other => {
                assert_eq!(other, Loaded::Missing);
                0
            }
        };
        let Loaded::Ready(Own(own)) = game.slot::<Own>(Slot::new("own")) else {
            panic!("no profile is kept");
        };
        (records, own)
    }
}
