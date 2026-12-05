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

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
fn offer_to_joiners(joined: Events<'_, PlayerJoined>, mut offers: Offers<'_, u8>) {
    for event in joined.read() {
        offers.open(Offer::to(event.player).choices([1, 2]));
    }
}

fn two_seats() -> Game {
    Game::new("Two seats")
        .multiplayer(Multiplayer::players(1..=2))
        .scene(|scene: &mut Scene| {
            scene
                .players()
                .spawn(|joined: Joined| (Transform2d::at(joined.player.index(), 1),));
            scene.rules(offer_to_joiners);
        })
}

fn world(role: Role) -> MatchWorld {
    MatchWorld::new(
        two_seats().test().unwrap(),
        two_seats,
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
}

impl Table {
    fn new() -> Self {
        let mut host = world(Role::Listen)
            .host(Settings::default(), [17; 16], 0)
            .unwrap();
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
        }
    }

    fn join(&mut self, token: Option<PlayerToken>) {
        let [peer, host] = self.memory.connect().unwrap();
        self.host.connect(host, self.now).unwrap();
        let mut client = super::client(
            world(Role::Replica {
                windowed_host: true,
            }),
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
    }
}

#[test]
fn a_two_seat_sdk_host_refuses_new_players_until_its_guest_returns() {
    let mut table = Table::new();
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
    println!(
        "two-seat SDK host returned Full while guest was here and away, then token returned {guest:?} to {hero:?} at tick {}",
        table.host.world().tick()
    );
}
