//! A small world is played ahead of its host, and a match of sixteen fits its datagrams.
use thrum_core::{
    profile::{Digest, StateBytes},
    sim::{InputFrame, RuleSetIdentity},
};
use thrum_network::session::{
    Client, ClientState, Controls, Host, NoPrediction, PROTOCOL, PredictionEvent, RosterEvents,
    SLOTS, Settings, World,
};
use thrum_transport::{
    Link, Profile,
    memory::{Conditioner, Memory},
};

use crate::support::Codec;

/// Each player's place, which their stick moves, and the places of ticks that can be taken back.
struct Lanes {
    tick: u64,
    at: [i64; SLOTS],
    past: Vec<[i64; SLOTS]>,
    cost: Option<f64>,
}

impl Lanes {
    const fn new(cost: Option<f64>) -> Self {
        Self {
            tick: 0,
            at: [0; SLOTS],
            past: Vec::new(),
            cost,
        }
    }
}

impl World for Lanes {
    type Action = u16;
    type Error = ();

    fn identity(&self) -> RuleSetIdentity {
        RuleSetIdentity([9; 32])
    }

    fn tick(&self) -> u64 {
        self.tick
    }

    fn step(&mut self, frames: &[InputFrame<u16>; SLOTS], _: RosterEvents) -> Result<(), ()> {
        self.past.push(self.at);
        self.tick += 1;
        for (at, frame) in self.at.iter_mut().zip(frames) {
            *at += i64::from(frame.axes[0] > 0.0) - i64::from(frame.axes[0] < 0.0);
        }
        Ok(())
    }

    fn step_cost(&self) -> Option<f64> {
        self.cost
    }

    fn take_back(&mut self, ticks: u64) -> Result<(), ()> {
        for _ in 0..ticks {
            self.at = self.past.pop().ok_or(())?;
            self.tick -= 1;
        }
        Ok(())
    }

    fn keep(&mut self, _: u64) -> bool {
        true
    }

    fn digest(&self) -> u64 {
        let mut digest = Digest::default();
        digest.bytes(&self.tick.to_le_bytes());
        for at in self.at {
            digest.bytes(&at.to_le_bytes());
        }
        digest.finish()
    }

    fn image(&self, destination: &mut StateBytes) -> Result<(), ()> {
        for at in self.at {
            destination.append(&at.to_le_bytes());
        }
        Ok(())
    }

    fn restore(&mut self, tick: u64, image: &[u8]) -> Result<(), ()> {
        let (chunks, rest) = image.as_chunks::<8>();
        if !rest.is_empty() || chunks.len() != SLOTS {
            return Err(());
        }
        self.tick = tick;
        self.past.clear();
        for (at, bytes) in self.at.iter_mut().zip(chunks) {
            *at = i64::from_le_bytes(*bytes);
        }
        Ok(())
    }
}

struct Table {
    memory: Memory,
    host: Host<Lanes, Codec>,
    guests: Vec<Client<Lanes, Codec, NoPrediction>>,
    links: Vec<Link>,
    now: u64,
    replays: u64,
}

impl Table {
    fn new(guests: usize, condition: Conditioner, cost: Option<f64>) -> Self {
        let profile = Profile {
            stack_bytes: 16_384,
            ..Profile::default()
        };
        let mut table = Self {
            memory: Memory::new(profile, condition).expect("valid carrier"),
            host: Host::new(
                Lanes::new(None),
                Codec,
                Settings::default(),
                [5; 16],
                7,
                false,
                0,
            )
            .expect("valid host"),
            guests: Vec::new(),
            links: Vec::new(),
            now: 0,
            replays: 0,
        };
        for _ in 0..guests {
            let [link, authority] = table.memory.connect().expect("room for a guest");
            table
                .host
                .connect(authority.clone(), 0)
                .expect("the host takes it");
            table.links.push(authority);
            table.guests.push(Client::new(
                Lanes::new(cost),
                Codec,
                link,
                0,
                PROTOCOL,
                None,
            ));
        }
        table.host.start(0);
        table.run(3_000_000, |_, _| 0.0);
        for (seat, guest) in table.guests.iter().enumerate() {
            assert_eq!(guest.state(), &ClientState::Playing, "guest {seat}");
        }
        table
    }

    /// Go on for so many microseconds at a picture every tick, with each guest's stick as given.
    fn run(&mut self, time: u64, stick: impl Fn(usize, u64) -> f32) {
        let tick = u64::from(Settings::default().tick_us);
        let end = self.now + time;
        while self.now < end {
            self.now += tick;
            self.memory.advance(self.now / 1_000);
            self.host.advance(self.now, u64::MAX);
            self.memory.advance(self.now / 1_000);
            for (index, guest) in self.guests.iter_mut().enumerate() {
                let replays = &mut self.replays;
                guest
                    .advance_with_prediction_events(
                        self.now,
                        u8::MAX,
                        |tick| Controls::axes([stick(index, tick), 0.0, 0.0]),
                        |event| {
                            *replays +=
                                u64::from(matches!(event, PredictionEvent::Replayed { .. }));
                        },
                    )
                    .expect("valid controls");
                while guest.result().is_some() {}
            }
        }
    }

    /// Every guest's confirmed world is one the host has had.
    fn agree(&mut self) {
        self.run(500_000, |_, _| 0.0);
        self.run(1_500_000, |_, _| 0.0);
        let host = self.host.world().at;
        for guest in &mut self.guests {
            guest.settle();
            assert_eq!(guest.world().at, host);
        }
    }
}

/// 100 ms there and back, shaken by 30 ms, with one datagram in twenty lost.
fn rough() -> Conditioner {
    Conditioner {
        delay_ms: 50,
        jitter_ms: 30,
        loss_ppm: 50_000,
        ..Conditioner::default()
    }
}

#[test]
fn a_cheap_world_is_at_its_players_own_input_and_ends_where_the_host_has_it() {
    let mut table = Table::new(2, rough(), Some(10.0));
    for guest in &table.guests {
        assert!(guest.played_ahead().is_some_and(|ahead| ahead.world));
        assert!(guest.world().tick() > table.host.world().tick());
    }
    let from = table.guests[0].world().at;
    let seat = table.guests[0].slot().expect("seated");
    table.run(16_000, |index, _| if index == 0 { 1.0 } else { 0.0 });
    assert_eq!(table.guests[0].world().at[seat], from[seat] + 1);
    // Both change their minds four times a second, so guesses about the other are wrong and put right.
    table.run(4_000_000, |index, tick| {
        if (tick / 15 + index as u64).is_multiple_of(2) {
            1.0
        } else {
            -1.0
        }
    });
    assert!(table.replays > 20, "{}", table.replays);
    table.agree();
}

#[test]
fn a_world_that_gets_dear_is_played_ahead_no_more_and_is_tried_again_later() {
    let mut table = Table::new(1, rough(), Some(10.0));
    let world = |table: &Table| table.guests[0].played_ahead().expect("a match").world;
    let dear = 4_000.0;
    table.guests[0].world_mut().cost = Some(dear);
    table.run(300_000, |_, _| 1.0);
    assert!(world(&table), "a stall of the machine is no reason");
    table.run(400_000, |_, _| 1.0);
    assert!(!world(&table));
    assert!(table.guests[0].world().tick() < table.host.world().tick());
    // It costs little again, and the client waits before it believes that.
    table.guests[0].world_mut().cost = Some(10.0);
    table.run(9_000_000, |_, _| 1.0);
    assert!(!world(&table));
    table.run(2_000_000, |_, _| 1.0);
    assert!(world(&table));
    // A second stop doubles the wait, and as long again without trouble takes that back.
    let waits = |table: &mut Table| {
        table.guests[0].world_mut().cost = Some(dear);
        table.run(700_000, |_, _| 1.0);
        assert!(!world(table));
        table.guests[0].world_mut().cost = Some(10.0);
        let mut seconds = 0;
        while !world(table) {
            table.run(1_000_000, |_, _| 1.0);
            seconds += 1;
        }
        seconds
    };
    assert!((19..=21).contains(&waits(&mut table)));
    table.run(41_000_000, |_, _| 1.0);
    let after = waits(&mut table);
    assert!((19..=21).contains(&after), "{after}");
    table.agree();
    // A world that cannot say what it costs cannot take a tick back.
    let mut table = Table::new(1, rough(), None);
    table.run(1_000_000, |_, _| 1.0);
    assert!(!table.guests[0].played_ahead().expect("a match").world);
}

/// What each guest gets and sends in a second, with everybody's stick moving all the time.
#[test]
fn sixteen_players_who_all_steer_fit_the_datagrams_of_a_rough_line() {
    for guests in [2, 4, 8, SLOTS] {
        let mut table = Table::new(guests, rough(), Some(10.0));
        // The bytes the host has sent each guest and had from them.
        let bytes = |table: &Table| {
            let lanes = |link: &Link| link.counters(table.now / 1_000).lanes;
            table
                .links
                .iter()
                .flat_map(lanes)
                .fold([0, 0], |[down, up], lane| {
                    [down + lane.sent_bytes, up + lane.received_bytes]
                })
        };
        let before = bytes(&table);
        let sets = |table: &Table| -> u64 {
            let stream = |link: &Link| table.host.stream(link.id()).expect("a guest").reliable_sets;
            table.links.iter().map(stream).sum()
        };
        let reliable = sets(&table);
        let start = table.host.world().tick();
        let stick =
            |index: usize, tick: u64| ((tick * 7 + index as u64 * 13) % 200) as f32 / 100.0 - 1.0;
        table.run(10_000_000, stick);
        let after = bytes(&table);
        let [down, up] =
            [0, 1].map(|way| (after[way] - before[way]) as f64 / 10_000.0 / guests as f64);
        let ticks = table.host.world().tick() - start;
        println!(
            "{guests} players: each guest gets {down:.1} kB/s and sends {up:.1} kB/s, {} replays each in {ticks} ticks",
            table.replays / guests as u64
        );
        assert_eq!(sets(&table), reliable, "a set went the slow way");
        assert!(down < 60.0 && up < 12.0);
        for guest in &table.guests {
            assert!(guest.world().tick() > table.host.world().tick());
        }
        table.agree();
    }
}
