//! A host and its guests on real sockets, with a relay between them that takes 40 ms each way.

use std::{
    collections::{HashMap, VecDeque},
    net::{SocketAddr, UdpSocket},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use thrum_test_support::wait::until;

use super::{fixture_game, seats::two_seats};
use crate::{
    game::multiplayer::{
        SessionState,
        live::{MatchTicket, RunningGame},
        screen::Intent,
    },
    prelude::*,
};

const DELAY: Duration = Duration::from_millis(40);
const LONG: Duration = Duration::from_secs(8);

/// Forwards every player's packets to one host and back, each after `DELAY`.
struct Relay {
    address: SocketAddr,
    stop: Arc<AtomicBool>,
}

impl Relay {
    fn to(host: SocketAddr) -> Self {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let address = socket.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        std::thread::spawn(move || {
            let mut players = HashMap::<SocketAddr, UdpSocket>::new();
            let mut held = VecDeque::<(Instant, SocketAddr, bool, Vec<u8>)>::new();
            let mut bytes = vec![0; 65_536];
            while !stopped.load(Ordering::Relaxed) {
                while let Ok((size, from)) = socket.recv_from(&mut bytes) {
                    held.push_back((Instant::now(), from, true, bytes[..size].to_vec()));
                }
                for (player, upstream) in &players {
                    while let Ok(size) = upstream.recv(&mut bytes) {
                        held.push_back((Instant::now(), *player, false, bytes[..size].to_vec()));
                    }
                }
                while held.front().is_some_and(|(at, ..)| at.elapsed() >= DELAY) {
                    let (_, player, onward, bytes) = held.pop_front().expect("checked front");
                    let upstream = players.entry(player).or_insert_with(|| {
                        let upstream = UdpSocket::bind("127.0.0.1:0").unwrap();
                        upstream.connect(host).unwrap();
                        upstream.set_nonblocking(true).unwrap();
                        upstream
                    });
                    if onward {
                        drop(upstream.send(&bytes));
                    } else {
                        drop(socket.send_to(&bytes, player));
                    }
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        Self { address, stop }
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

struct Table {
    host: Option<RunningGame>,
    guests: Vec<RunningGame>,
    game: fn() -> Game,
    ticket: String,
    _relay: Relay,
    clock: Instant,
}

impl Table {
    fn new(game: fn() -> Game, windowed: bool) -> Self {
        let clock = Instant::now();
        let host = if windowed {
            fixture_game(game()).test().unwrap()
        } else {
            fixture_game(game()).start_live_match(false, true).unwrap()
        };
        let identity = host.match_identity().unwrap();
        let address = "127.0.0.1:0".parse().unwrap();
        let mut host = RunningGame::listen(host, identity, address, windowed).unwrap();
        let text = until("a ticket", LONG, || {
            host.advance_match(clock.elapsed()).unwrap();
            match &host.screen.session.state {
                SessionState::Hosting { ticket, .. } => ticket.clone(),
                _ => None,
            }
        });
        let (mode, carrier) = text.split_once('/').unwrap();
        let carrier: thrum_transport::Ticket = carrier.parse().unwrap();
        let relay = Relay::to(carrier.address.parse().unwrap());
        Self {
            host: Some(host),
            guests: Vec::new(),
            game,
            ticket: format!("{mode}/{}", carrier.readdress(relay.address)),
            _relay: relay,
            clock,
        }
    }

    fn join(&mut self) -> usize {
        let game = fixture_game((self.game)()).test().unwrap();
        let identity = game.match_identity().unwrap();
        let ticket = MatchTicket::read(&self.ticket).unwrap();
        self.guests
            .push(RunningGame::join(game, identity, &ticket).unwrap());
        self.guests.len() - 1
    }

    fn step(&mut self) {
        let now = self.clock.elapsed();
        if let Some(host) = &mut self.host {
            host.advance_match(now).unwrap();
        }
        for guest in &mut self.guests {
            guest.advance_match(now).unwrap();
        }
    }

    fn until(&mut self, what: &str, mut ready: impl FnMut(&mut Self) -> bool) {
        until(what, LONG, || {
            self.step();
            ready(self).then_some(())
        });
    }

    fn seated(&mut self, guest: usize) {
        self.until("the guest is seated", |table| {
            table.guests[guest].screen.session.state == SessionState::Playing
                && table.guests[guest].my_player().is_ok()
        });
    }

    fn at_table(&self) -> usize {
        self.host.as_ref().unwrap().players().count()
    }

    /// What the guest's lobby says once its match is over.
    fn told(&mut self, guest: usize) -> String {
        let mut told = String::new();
        self.until("the guest is told", |table| {
            if let SessionState::Closed { reason } = &table.guests[guest].screen.session.state {
                told.clone_from(reason);
            }
            !told.is_empty()
        });
        told
    }

    fn leaves(game: &mut RunningGame) {
        *game.screen.session.intent.get_mut() = Some(Intent::Leave);
    }
}

fn four_seats() -> Game {
    two_seats().multiplayer(Multiplayer::players(1..=4))
}

#[test]
fn a_host_who_leaves_its_window_ends_the_match_for_everybody() {
    let mut table = Table::new(four_seats, true);
    for _ in 0..2 {
        let guest = table.join();
        table.seated(guest);
    }
    Table::leaves(table.host.as_mut().unwrap());
    table.step();
    assert!(!table.host.as_ref().unwrap().is_match());
    assert_eq!(table.told(0), "The host ended the match.");
    assert_eq!(table.told(1), "The host ended the match.");
}

#[test]
fn a_host_that_quits_ends_the_match_for_its_guest() {
    let mut table = Table::new(two_seats, true);
    let guest = table.join();
    table.seated(guest);
    drop(table.host.take());
    assert_eq!(table.told(guest), "The host ended the match.");
}

#[derive(Command)]
struct Break;

fn breaks(mut commands: Commands<'_, Break>) -> Result {
    if commands.read().next().is_some() {
        return Err(Error::invalid("the rule", "it was asked to fail"));
    }
    Ok(())
}

fn breakable() -> Game {
    Game::new("Breakable")
        .multiplayer(Multiplayer::players(1..=2))
        .scene(|scene: &mut Scene| {
            scene.rules(breaks);
            scene.each_frame(|mut ui: Ui<'_>, mut outbox: Outbox<'_>| {
                if ui.button("Break").clicked() {
                    let _sent = outbox.send(Break);
                }
            });
        })
}

/// The host's window closes on the error, and its guests are told before it goes.
#[test]
fn a_rule_that_fails_in_a_host_with_a_window_is_no_ending_by_the_host() {
    let mut table = Table::new(breakable, true);
    let guest = table.join();
    table.seated(guest);
    let mut host = table.host.take().unwrap();
    host.screen().click("Break").unwrap();
    let clock = table.clock;
    // The guest plays on another thread than the host's window, as on a machine of its own.
    let told = std::thread::scope(|scope| {
        scope.spawn(move || {
            until("the rule fails", LONG, || {
                host.advance_match(clock.elapsed()).err()
            });
        });
        table.told(guest)
    });
    assert!(
        told.starts_with("The host's game stopped with an error"),
        "{told}"
    );
}

#[test]
fn a_guest_who_leaves_frees_the_seat_at_once() {
    let mut table = Table::new(two_seats, true);
    let guest = table.join();
    table.seated(guest);
    table.until("the host sees the guest", |table| table.at_table() == 2);
    Table::leaves(&mut table.guests[guest]);
    let left = Instant::now();
    table.until("the seat is free", |table| table.at_table() == 1);
    assert!(!table.guests[guest].is_match());
    // Far inside the four seconds a lost link takes to show.
    assert!(left.elapsed() < Duration::from_secs(3), "{left:?}");
}

#[test]
fn a_cancelled_join_leaves_no_link_or_seat_behind() {
    let mut table = Table::new(two_seats, true);
    let guest = table.join();
    table.until("the host greets the guest", |table| {
        let RunningGame::Listen(host) = table.host.as_mut().unwrap() else {
            unreachable!("a listen host")
        };
        host.session.joining() == 1
    });
    Table::leaves(&mut table.guests[guest]);
    let left = Instant::now();
    table.until("the seat and the link go", |table| {
        let RunningGame::Listen(host) = table.host.as_mut().unwrap() else {
            unreachable!("a listen host")
        };
        host.session.joining() == 0 && host.carrier.counters().active == 0
    });
    assert!(left.elapsed() < Duration::from_secs(3), "{left:?}");
}

#[test]
fn a_windowless_match_seats_four_and_tells_a_fifth_that_it_is_full() {
    let mut table = Table::new(four_seats, false);
    for _ in 0..4 {
        let guest = table.join();
        table.seated(guest);
    }
    let fifth = table.join();
    assert_eq!(
        table.told(fifth),
        "The match is full. Try again when a seat is free."
    );
    table.until("four are at the table", |table| table.at_table() == 4);
}

#[test]
fn what_a_guest_is_told_never_names_a_value_of_the_code() {
    let mut table = Table::new(two_seats, false);
    // Nothing listens at this port of the relay's machine any more.
    let gone = UdpSocket::bind("127.0.0.1:0").unwrap();
    let address = gone.local_addr().unwrap();
    let (mode, carrier) = table.ticket.split_once('/').unwrap();
    let carrier: thrum_transport::Ticket = carrier.parse().unwrap();
    table.ticket = format!("{mode}/{}", carrier.readdress(address));
    let guest = table.join();
    let told = table.told(guest);
    assert!(told.starts_with("The host did not answer."), "{told}");
    let screen = &table.guests[guest];
    assert!(!screen.is_match() || screen.my_player().is_err());
}
