use thrum_core::sim::RuleSetIdentity;
use thrum_network::session::{
    Client, ClientState, Controls, Host, PlayerToken, Refusal, Settings, World,
};
use thrum_transport::{
    Link,
    memory::{Conditioner, Memory},
};

use super::super::world::{MatchWorld, Role};
use crate::{input::frame::session::Wire, prelude::*};

const IDENTITY: RuleSetIdentity = RuleSetIdentity([91; 32]);

#[derive(Resource, Default)]
pub(in crate::game::multiplayer) struct Arrivals(pub(in crate::game::multiplayer) u32);

#[derive(Command)]
struct DeliveryProbe;

fn delivery_probe(
    mut ui: Ui<'_>,
    mut session: Session<'_>,
    mut outbox: Outbox<'_>,
    mut refused: Screen<'_, bool>,
) {
    if let SessionState::Closed { reason } = session.state() {
        ui.text(reason.as_str());
        if ui.button("Return to lobby").clicked() {
            session.leave();
        }
    } else if let Some(ticket) = session.dropped_ticket() {
        session.join(ticket);
    } else if session.can_host() && ui.button("Host a match").clicked() {
        session.host();
    }
    if ui.button("Send command").clicked() {
        *refused = outbox.send(DeliveryProbe) == Delivery::Closed;
    }
    if *refused {
        ui.text("Command closed");
    }
}

#[derive(Resource, Default)]
pub(in crate::game::multiplayer) struct Award(pub(in crate::game::multiplayer) u32);

fn award_offers(mut offers: Offers<'_, u8>, mut award: ResMut<'_, Award>) {
    for reply in offers.accept() {
        award.0 += u32::from(reply.choice);
    }
}

fn show_offers(mut ui: Ui<'_>, mut offer: MyOffer<'_, u8>) {
    if let Some(hand) = offer.open() {
        ui.modal("Pick one", |ui| {
            for choice in hand.choices() {
                if ui
                    .card(format!("Card {choice}"), "Select")
                    .key(choice)
                    .chosen()
                {
                    offer.choose(*choice);
                }
            }
        });
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
fn offer_to_joiners(
    joined: Events<'_, PlayerJoined>,
    mut offers: Offers<'_, u8>,
    mut arrivals: ResMut<'_, Arrivals>,
) {
    for event in joined.read() {
        arrivals.0 += 1;
        offers.open(Offer::to(event.player).choices([1, 2]));
    }
}

pub(in crate::game::multiplayer) fn two_seats() -> Game {
    Game::new("Two seats")
        .max_entities(4)
        .multiplayer(Multiplayer::players(1..=2))
        .resource(Arrivals::default())
        .scene(|scene: &mut Scene| {
            scene
                .players()
                .spawn(|joined: Joined| (Transform2d::at(joined.player.index(), 1),));
            scene.rules(offer_to_joiners);
            scene.each_frame(delivery_probe);
        })
}

pub(in crate::game::multiplayer) fn add_two_seat_rules<S: crate::SceneType>(game: Game) -> Game {
    game.resource(Arrivals::default())
        .resource(Award::default())
        .scene(|scene: &mut Scene<S>| {
            scene
                .players()
                .spawn(|joined: Joined| (Transform2d::at(joined.player.index(), 1),));
            scene.rules((offer_to_joiners, award_offers));
            scene.each_frame(show_offers);
        })
}

fn world(game: Game, role: Role) -> MatchWorld {
    MatchWorld::new(
        game.test().unwrap(),
        IDENTITY,
        Settings::default().image_limit as usize,
        role,
    )
}

struct Table {
    host: Host<MatchWorld, Wire>,
    clients: Vec<(Client<MatchWorld, Wire>, Link)>,
    memory: Memory,
    now: u64,
    game: fn() -> Game,
}

impl Table {
    fn new(game: fn() -> Game, record: bool) -> Self {
        let mut home = world(game(), Role::Listen);
        if record {
            home.game.start_recording().unwrap();
        }
        let mut host = home.host(Settings::default(), [17; 16], 0).unwrap();
        host.start(0);
        let memory = Memory::new(
            thrum_transport::Profile::default(),
            Conditioner {
                delay_ms: 0,
                jitter_ms: 0,
                loss_ppm: 0,
                ..Conditioner::default()
            },
        )
        .unwrap();
        Self {
            host,
            clients: Vec::new(),
            memory,
            now: 0,
            game,
        }
    }

    fn join(&mut self, token: Option<PlayerToken>) {
        let [peer, host] = self.memory.connect().unwrap();
        self.host.connect(host, self.now).unwrap();
        let mut client = super::client(
            world(
                (self.game)(),
                Role::Replica {
                    windowed_host: true,
                },
            ),
            peer.clone(),
            self.now,
        );
        if let Some(token) = token {
            client = client.with_token(token);
        }
        self.clients.push((client, peer));
    }

    fn until(&mut self, ready: impl Fn(&Self) -> bool) {
        for _ in 0..180 {
            if ready(self) {
                return;
            }
            self.now += u64::from(Settings::default().tick_us);
            self.memory.advance(self.now / 1_000);
            self.host.advance(self.now, u64::MAX);
            self.memory.advance(self.now / 1_000);
            for (client, link) in &mut self.clients {
                if link.is_open() || matches!(client.state(), ClientState::Connecting) {
                    client
                        .advance(self.now, |_| Controls::axes([0.0; 3]))
                        .unwrap();
                    while client.result().is_some() {}
                }
            }
            if let Some(error) = self.host.take_step_error() {
                panic!("{error}");
            }
        }
        assert!(ready(self), "condition did not hold within 180 ticks");
    }

    fn assert_full(&mut self, peer: usize) {
        self.join(None);
        self.until(|table| table.clients[peer].0.state() == &ClientState::Refused(Refusal::Full));
        let newcomer = &self.clients[peer].0;
        assert_eq!(newcomer.slot(), None);
        assert!(newcomer.token().is_none());
        assert_eq!(newcomer.world().tick(), 0);
        assert_eq!(self.host.roster().occupied, 0b0011);
        let game = &self.host.world().game;
        assert_eq!(game.players().count(), 2);
        assert_eq!(game.count::<With<Transform2d>>(), 2);
        assert_eq!(game.resource::<Arrivals>().unwrap().0, 2);
    }
}

#[test]
fn a_two_seat_sdk_host_refuses_new_players_until_its_guest_returns() {
    let mut table = Table::new(two_seats, false);
    table.join(None);
    table.until(|table| table.host.roster().occupied == 0b0011);
    assert_eq!(table.clients[0].0.slot(), Some(1));
    let token = table.clients[0].0.token().unwrap();
    let game = &table.host.world().game;
    let guest = game
        .players()
        .iter()
        .find(|player| *player != Player::FIRST)
        .unwrap();
    let hero = game.character(guest).unwrap();
    let offer = game.offer::<u8>(guest).unwrap();

    table.assert_full(1);
    table.clients[0].1.close(90);
    table.until(|table| table.host.roster().away == 0b0010);
    table.assert_full(2);
    assert_eq!(table.host.roster().away, 0b0010);

    table.join(Some(token));
    table.until(|table| table.host.roster().away == 0);
    assert_eq!(table.clients[3].0.slot(), Some(1));
    assert!(table.clients[3].0.token() == Some(token));
    let game = &table.host.world().game;
    assert_eq!(game.players().status(guest), PlayerStatus::Here);
    assert_eq!(game.character(guest).unwrap(), hero);
    assert_eq!(game.offer::<u8>(guest).unwrap().offer, offer.offer);
    assert_eq!(game.offer::<u8>(guest).unwrap().choices(), offer.choices());
    assert_eq!(game.resource::<Arrivals>().unwrap().0, 2);
    println!(
        "two-seat SDK host returned Full while guest was here and away, then token returned {guest:?} to {hero:?} at tick {}",
        table.host.world().tick()
    );
}

#[derive(Component)]
struct ShotBy(Player);

#[derive(Resource, Default)]
struct Filled(bool);

fn populate(
    mut filled: ResMut<'_, Filled>,
    mut players: PlayersMut<'_>,
    mut entities: Entities<'_>,
) {
    if filled.0 {
        return;
    }
    filled.0 = true;
    while let Some(bot) = players.add_bot() {
        entities.spawn((ShotBy(bot),));
    }
}

fn spawn(joined: Joined) -> impl Spawn {
    (Transform2d::at(joined.player.index(), 1),)
}

fn with_bots<const LIMIT: usize>() -> Game {
    Game::new("Bot stays")
        .add(crate::RulesModule::declared(
            module_path!(),
            module_path!(),
            Some("bot-stays-rehearsal"),
            None,
            (None, None, "bot-stays", None),
        ))
        .max_entities(8)
        .multiplayer(Multiplayer::players(1..=LIMIT))
        .component::<ShotBy>()
        .resource(Filled::default())
        .scene(|scene: &mut Scene| {
            scene.rules(populate);
            scene.players().spawn(spawn);
        })
}

#[test]
fn a_person_replaces_the_lowest_bot_on_the_host_replica_and_replay() {
    check_bot_replacement::<2>();
    check_bot_replacement::<4>();
}

fn check_bot_replacement<const LIMIT: usize>() {
    let mut table = Table::new(with_bots::<LIMIT>, true);
    let limit = u32::try_from(LIMIT).unwrap();
    table.until(|table| table.host.world().game.count::<With<Transform2d>>() == limit);
    let game = &table.host.world().game;
    assert_eq!(game.players().count(), LIMIT);
    assert!(game.players().iter().all(|player| player.index() < limit));
    let bot = game.players().iter().nth(1).unwrap();
    assert_eq!(game.players().status(bot), PlayerStatus::Bot);
    let retired = game.character(bot).unwrap();
    let shot = game
        .find::<With<ShotBy>>()
        .into_iter()
        .find(|&shot| game.get::<ShotBy>(shot).unwrap().0 == bot)
        .unwrap();

    table.join(None);
    table.until(|table| {
        let client = &table.clients[0].0;
        client.state() == &ClientState::Playing
            && client.world().game.players().status(bot) == PlayerStatus::Gone
    });
    let client = &table.clients[0].0;
    assert_eq!(client.slot(), Some(1));
    let host = table.host.world();
    let guest = client.world();
    let recording = host.game.recording.as_ref().unwrap();
    assert_eq!(
        recording.digests().find(|&(tick, _)| tick == guest.tick()),
        Some((guest.tick(), guest.digest()))
    );
    let replay = with_bots::<LIMIT>()
        .play_run(recording.copied_for_replay().unwrap())
        .unwrap();
    assert_eq!(replay.digest(), host.digest());
    let roster = |game: &crate::TestGame| {
        game.players()
            .iter()
            .map(|player| {
                (
                    player,
                    game.players().status(player),
                    game.character(player).unwrap(),
                )
            })
            .collect::<Vec<_>>()
    };
    let expected = roster(&host.game);
    assert_eq!(expected.len(), LIMIT);
    assert_eq!(expected[1].0.index(), 1);
    assert_ne!(expected[1].0, bot);
    assert_ne!(expected[1].2, retired);
    assert_eq!(expected[1].1, PlayerStatus::Here);
    for game in [&host.game, &guest.game, &replay] {
        assert_eq!(roster(game), expected);
        assert!(!game.alive(retired));
        let old_shooter = game.get::<ShotBy>(shot).unwrap().0;
        assert_eq!(old_shooter, bot);
        assert_eq!(game.players().status(old_shooter), PlayerStatus::Gone);
        assert!(game.players().character(old_shooter).is_none());
    }
    println!(
        "seat 1 changed from {bot:?} to {:?}, confirmed tick {} digest {:016x}, replay tick {} digest {:016x}",
        expected[1].0,
        guest.tick(),
        guest.digest(),
        host.tick(),
        host.digest()
    );
}
