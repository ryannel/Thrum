use std::{collections::VecDeque, num::NonZeroUsize, sync::Arc};

use thrum_network::session::{ClientState, Host, PlayerToken, Refusal, Settings, World};
use thrum_transport::memory::{Conditioner, Memory};

use super::{
    Game, Result,
    ahead::Cost,
    drive,
    world::{MatchWorld, Role},
};
use crate::{
    ContentType, Error, Num, Resource, SaveType, SceneType, Seconds, Slot, TestGame, TestSetup,
    input::frame::session::{Sample, Wire},
    runtime::ValueRef,
};

/// One peer created by a match rehearsal.
///
/// ```
/// fn read(_: thrum::Peer) {}
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Peer(usize);

/// Simulated link conditions for one join, in both directions.
///
/// ```
/// let _link = thrum::Link::delayed(thrum::seconds(0.12));
/// ```
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct Link {
    delay_ms: u64,
    jitter_ms: u64,
    loss_ppm: u32,
    profiles: Vec<std::result::Result<crate::save::SlotBytes, String>>,
}

impl Link {
    /// Choose a constant one-way delay, without loss or jitter.
    ///
    /// ```
    /// let _link = thrum::Link::delayed(thrum::seconds(0.12));
    /// ```
    pub fn delayed(delay: Seconds) -> Self {
        Self {
            delay_ms: delay.ticks(1_000),
            jitter_ms: 0,
            loss_ppm: 0,
            profiles: Vec::new(),
        }
    }

    /// Put a profile in the joining test machine's own slot.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Save)] struct Best(u32);
    /// let _link = Link::default().with_profile(Best(3));
    /// ```
    #[expect(
        clippy::needless_pass_by_value,
        reason = "the fixture takes an owned save value"
    )]
    pub fn with_profile(mut self, value: impl SaveType) -> Self {
        self.profiles
            .push(crate::save::SlotBytes::encode(&value).map_err(|why| why.to_string()));
        self
    }

    /// Let each message take up to this much more or less time, so that they come unevenly and out of order.
    /// It can be no more than the delay.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let link = Link::delayed(seconds(0.05)).shaken(seconds(0.03));
    /// ```
    pub fn shaken(mut self, by: Seconds) -> Self {
        self.jitter_ms = by.ticks(1_000);
        self
    }

    /// Lose this share of all datagrams: 0.05 is one in twenty.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let link = Link::delayed(seconds(0.05)).losing(0.05);
    /// ```
    pub fn losing(mut self, share: impl Into<Num>) -> Self {
        let share = share.into().clamp(Num::ZERO, Num::ONE).float();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a share of a million"
        )]
        let ppm = (share * 1e6).round() as u32;
        self.loss_ppm = ppm;
        self
    }

    fn carrier(&self) -> Result<Memory> {
        Memory::new(
            thrum_transport::Profile::default(),
            Conditioner {
                delay_ms: self.delay_ms,
                jitter_ms: self.jitter_ms,
                loss_ppm: self.loss_ppm,
                ..Conditioner::default()
            },
        )
        .map_err(session_error)
    }
}

/// Host fixtures for a simulated match. Guests receive the shared content and world, not host slots.
///
/// ```
/// use thrum::prelude::*;
/// fn game() -> Game { Game::new("Room").scene(|_: &mut Scene| {}) }
/// let _setup: thrum::TestMatchSetup = TestMatch::setup(game).seed(17);
/// ```
#[must_use]
pub struct TestMatchSetup {
    factory: fn() -> Game,
    host: TestSetup,
    shared_fixtures: Vec<crate::content::Fixture>,
    scene: Option<ValueRef>,
    service: Option<TestService>,
    tick_cost: Seconds,
}

impl TestMatchSetup {
    /// Select the scene where the host begins.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Scene, Default)] struct Arena;
    /// fn game() -> Game { Game::new("Room").scene(|_: &mut Scene<Arena>| {}) }
    /// let _setup = TestMatch::setup(game).in_scene(Arena);
    /// ```
    pub fn in_scene(mut self, scene: impl SceneType) -> Self {
        self.scene = Some(Arc::new(scene));
        self
    }

    /// Add a content record available to each world in the match.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Content)] struct Enemy { speed: Num }
    /// fn game() -> Game { Game::new("Room").scene(|_: &mut Scene| {}) }
    /// # fn main() {
    /// let _setup = TestMatch::setup(game).with_content("bat", Enemy { speed: num(4.0) });
    /// # }
    /// ```
    pub fn with_content<T: ContentType>(mut self, name: impl Into<String>, value: T) -> Self {
        self.shared_fixtures
            .push(crate::content::Fixture::of(name.into(), value));
        self
    }

    /// Choose the shared random seed.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn game() -> Game { Game::new("Room").scene(|_: &mut Scene| {}) }
    /// let _setup = TestMatch::setup(game).seed(17);
    /// ```
    pub fn seed(mut self, seed: u64) -> Self {
        self.host = self.host.seed(seed);
        self
    }

    /// Retain the specified number of rewind endpoints per world.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn game() -> Game { Game::new("Room").scene(|_: &mut Scene| {}) }
    /// let _setup = TestMatch::setup(game).history_ticks(std::num::NonZeroUsize::new(8).unwrap());
    /// ```
    pub fn history_ticks(mut self, count: NonZeroUsize) -> Self {
        self.host = self.host.history_ticks(count);
        self
    }

    /// Put a checkpoint in the host's named test slot.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Save)] struct Checkpoint(u32);
    /// fn game() -> Game { Game::new("Room").scene(|_: &mut Scene| {}) }
    /// let _setup = TestMatch::setup(game).with_save(Slot::AUTO, Checkpoint(2));
    /// ```
    pub fn with_save(mut self, slot: Slot, value: impl SaveType) -> Self {
        self.host = self.host.with_save(slot, value);
        self
    }

    /// Supply the host's fixture for its saved resource.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Save)] struct Progress(u32);
    /// fn game() -> Game { Game::new("Room").scene(|_: &mut Scene| {}) }
    /// let _setup = TestMatch::setup(game).with_saved(Progress(2));
    /// ```
    pub fn with_saved(mut self, value: impl SaveType) -> Self {
        self.host = self.host.with_saved(value);
        self
    }

    /// Supply the host's fixture for its local profile.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Save)] struct Best(u32);
    /// fn game() -> Game { Game::new("Room").scene(|_: &mut Scene| {}) }
    /// let _setup = TestMatch::setup(game).with_profile(Best(2));
    /// ```
    pub fn with_profile(mut self, value: impl SaveType) -> Self {
        self.host = self.host.with_profile(value);
        self
    }

    /// Say what a tick of this world costs each guest's machine, by which its match chooses what is played ahead.
    /// Without this it costs nothing, and all of the world is.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn game() -> Game { Game::new("Crowd").scene(|_: &mut Scene| {}) }
    /// let _setup = TestMatch::setup(game).tick_cost(seconds(0.005));
    /// ```
    pub fn tick_cost(mut self, cost: Seconds) -> Self {
        self.tick_cost = cost;
        self
    }

    /// Start a simulated listen host with seat zero.
    ///
    /// # Errors
    /// The game or its initial scene is invalid for match play.
    ///
    /// ```standalone_crate
    /// use thrum::prelude::*;
    /// mod rules {}
    /// fn game() -> Game { Game::new("Room").add(rules_module!(crate::rules)).multiplayer(Multiplayer::players(1..=4)).scene(|_: &mut Scene| {}) }
    /// # fn main() {
    /// let _table = TestMatch::setup(game).start_match().unwrap();
    /// # }
    /// ```
    pub fn start_match(self) -> Result<TestMatch> {
        self.boot(false)
    }

    /// Start a host without a local screen or player seat.
    ///
    /// # Errors
    /// The game or its initial scene is invalid for match play.
    ///
    /// ```standalone_crate
    /// use thrum::prelude::*;
    /// mod rules {}
    /// fn game() -> Game { Game::new("Room").add(rules_module!(crate::rules)).multiplayer(Multiplayer::players(1..=4)).scene(|_: &mut Scene| {}) }
    /// # fn main() {
    /// let _table = TestMatch::setup(game).start_match_with_no_window().unwrap();
    /// # }
    /// ```
    pub fn start_match_with_no_window(self) -> Result<TestMatch> {
        self.boot(true)
    }

    fn boot(self, headless: bool) -> Result<TestMatch> {
        // The service's hosts have no window.
        let headless = headless || self.service.is_some();
        let mut game = self.host.game;
        game.require_multiplayer()?;
        game.require_rules_module()?;
        let shared_fixtures = self.shared_fixtures;
        game.description
            .fixtures
            .extend(shared_fixtures.iter().cloned());
        let rate = game.description.rate;
        let value = self.scene.unwrap_or_else(game.first);
        let game = game.start_with_entry(
            value,
            self.host.seed,
            self.host.history_ticks,
            &crate::game::restart::Entry::Match {
                headless,
                startup_slot: true,
            },
        )?;
        let identity = game.match_identity()?;
        if let Some(service) = &self.service {
            served::open(service, identity);
        }
        let world = MatchWorld::new(
            game,
            identity,
            Settings::default().image_limit as usize,
            if headless {
                Role::Headless
            } else {
                Role::Listen
            },
        );
        let settings = world.settings()?;
        let mut host = world.host(settings, [1; 16], 0)?;
        host.start(0);
        Ok(TestMatch {
            factory: self.factory,
            host,
            peers: Vec::new(),
            rate,
            now: 0,
            period: u64::from((1_000_000 + rate / 2) / rate),
            headless,
            shared_fixtures,
            history_ticks: self.host.history_ticks,
            endpoints: VecDeque::new(),
            refused: None,
            service: self.service,
            attempt: None,
            tick_cost: self.tick_cost,
        })
    }
}

/// A match over SESSION links driven by simulated time in one process.
///
/// ```standalone_crate
/// use thrum::prelude::*;
/// mod rules {}
/// fn game() -> Game { Game::new("Room").add(rules_module!(crate::rules)).multiplayer(Multiplayer::players(1..=2)).scene(|_: &mut Scene| {}) }
/// # fn main() {
/// let mut match_test = TestMatch::new(game).unwrap();
/// let _peer = match_test.join(Link::default()).unwrap();
/// # }
/// ```
pub struct TestMatch {
    factory: fn() -> Game,
    host: Host<MatchWorld, Wire>,
    peers: Vec<Guest>,
    rate: u32,
    period: u64,
    now: u64,
    headless: bool,
    shared_fixtures: Vec<crate::content::Fixture>,
    history_ticks: NonZeroUsize,
    endpoints: VecDeque<(u64, u64)>,
    refused: Option<Guest>,
    service: Option<TestService>,
    attempt: Option<served::Attempt>,
    tick_cost: Seconds,
}

type Replica = super::prediction::Replica;

struct Guest {
    factory: fn() -> Game,
    replica: Replica,
    link: thrum_transport::Link,
    carrier: Memory,
    connected: bool,
    conditions: Link,
    ordered: VecDeque<Sample>,
    observations: Vec<thrum_network::session::PredictionEvent<super::prediction::Snapshot>>,
    authored: Option<u64>,
}

impl TestMatch {
    /// Start a host with no fixtures, registering fresh callbacks for each peer that joins.
    ///
    /// # Errors
    /// The game or its initial scene is invalid for match play.
    ///
    /// ```standalone_crate
    /// use thrum::prelude::*;
    /// mod rules {}
    /// fn game() -> Game { Game::new("Room").add(rules_module!(crate::rules)).multiplayer(Multiplayer::players(1..=4)).scene(|_: &mut Scene| {}) }
    /// # fn main() {
    /// let _table = TestMatch::new(game).unwrap();
    /// # }
    /// ```
    pub fn new(factory: fn() -> Game) -> Result<Self> {
        Self::setup(factory).start_match()
    }

    /// Prepare a match with fixtures for its host.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn game() -> Game { Game::new("Room").scene(|_: &mut Scene| {}) }
    /// let _setup = TestMatch::setup(game);
    /// ```
    pub fn setup(factory: fn() -> Game) -> TestMatchSetup {
        TestMatchSetup {
            factory,
            host: factory().test_setup(),
            shared_fixtures: Vec::new(),
            scene: None,
            service: None,
            tick_cost: Seconds::ZERO,
        }
    }

    /// Work with the host's game and, for a listen host, its local screen.
    ///
    /// ```
    /// fn digest(table: &mut thrum::TestMatch) -> u64 { table.host().digest() }
    /// ```
    pub fn host(&mut self) -> &mut TestGame {
        self.host.world_changed();
        &mut self.host.world_mut().game
    }

    /// Work with the replica and its own screen. Use a peer from this table.
    ///
    /// ```
    /// fn digest(table: &mut thrum::TestMatch, peer: thrum::Peer) -> u64 { table.peer(peer).digest() }
    /// ```
    pub fn peer(&mut self, peer: Peer) -> &mut TestGame {
        &mut self.peers[peer.0].replica.world_mut().game
    }

    /// Connect a new replica, waiting for the host to accept or refuse Hello in simulated time.
    ///
    /// # Errors
    /// Negotiation was refused, the link closed, or the match could not advance.
    ///
    /// ```
    /// fn join(table: &mut thrum::TestMatch) -> thrum::Result<thrum::Peer> { table.join(thrum::Link::default()) }
    /// ```
    pub fn join(&mut self, link: Link) -> Result<Peer> {
        let new = self.connect(self.factory, link, None, Vec::new())?;
        let peer = Peer(self.peers.len());
        self.peers.push(new);
        self.refused = None;
        if let Err(error) = self.hello(peer) {
            self.refused = self.peers.pop();
            return Err(error);
        }
        Ok(peer)
    }

    /// Drop the carrier without giving up the seat's token.
    ///
    /// ```
    /// fn drop_link(table: &mut thrum::TestMatch, peer: thrum::Peer) { table.disconnect(peer); }
    /// ```
    pub fn disconnect(&mut self, peer: Peer) {
        let guest = &mut self.peers[peer.0];
        guest.link.close(0);
        guest.connected = false;
    }

    /// Bring back a peer on a new link using its last token, if it received one.
    ///
    /// # Errors
    /// Negotiation failed or a tick could not commit.
    ///
    /// ```
    /// fn reconnect(table: &mut thrum::TestMatch, peer: thrum::Peer) -> thrum::Result { table.reconnect(peer) }
    /// ```
    pub fn reconnect(&mut self, peer: Peer) -> Result {
        self.disconnect(peer);
        let guest = &self.peers[peer.0];
        let held = guest.replica.world().game.storage.local_profile_fixtures();
        let new = self.connect(
            guest.factory,
            guest.conditions.clone(),
            guest.replica.token(),
            held,
        )?;
        self.peers[peer.0] = new;
        self.hello(peer)
    }

    /// Commit the number of authority ticks in this duration, driving every replica in parallel.
    ///
    /// # Errors
    /// A rule refused a tick or a local frame was invalid.
    ///
    /// ```
    /// fn advance(table: &mut thrum::TestMatch) -> thrum::Result { table.step_for(thrum::seconds(1)) }
    /// ```
    pub fn step_for(&mut self, duration: Seconds) -> Result {
        for _ in 0..duration.ticks(self.rate) {
            self.pulse()?;
        }
        Ok(())
    }

    /// Compare all connected worlds at the most recent endpoint retained by each.
    ///
    /// ```
    /// fn agrees(table: &thrum::TestMatch) -> bool { table.digests_agree() }
    /// ```
    pub fn digests_agree(&self) -> bool {
        let active = || self.peers.iter().filter(|guest| guest.connected);
        let Some(tick) = active().map(|guest| guest.replica.stepped()).min() else {
            return true;
        };
        let at = |endpoints: &VecDeque<(u64, u64)>| {
            endpoints
                .iter()
                .rev()
                .find(|&&(known, _)| known == tick)
                .copied()
        };
        let host = at(&self.endpoints);
        host.is_some()
            && active().all(|guest| {
                let endpoints = &guest.replica.world().guesses.endpoints;
                endpoints.as_ref().is_some_and(|known| at(known) == host)
            })
    }

    /// Change a resource between ticks on every connected machine.
    ///
    /// # Errors
    /// The resource is unknown or invalid in a participating world.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Resource)] struct Score(u32);
    /// fn change(table: &mut TestMatch) -> thrum::Result { table.set_resource(Score(4)) }
    /// ```
    #[expect(
        clippy::needless_pass_by_value,
        reason = "the fixture is owned like TestGame::set_resource"
    )]
    pub fn set_resource<T: Resource>(&mut self, value: T) -> Result {
        self.edit_table(|game| game.set_resource(value.clone()))
    }

    /// Spawn the same bundle on the host and every connected peer between ticks.
    ///
    /// # Errors
    /// A peer cannot reach the edit tick, or the bundle is invalid.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn add(table: &mut TestMatch) -> Result<Entity> {
    ///     table.spawn((Transform2d::at(1, 2),))
    /// }
    /// ```
    #[expect(clippy::needless_pass_by_value, reason = "matches TestGame::spawn")]
    pub fn spawn(&mut self, bundle: impl crate::Spawn + Clone) -> Result<crate::Entity> {
        self.edit_table(|game| game.spawn(bundle.clone()))
    }

    /// Write a component on every connected machine between the same two ticks.
    ///
    /// # Errors
    /// A peer cannot reach the edit tick, or the component is invalid or absent.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn place(table: &mut TestMatch, entity: Entity) -> Result {
    ///     table.set(entity, Transform2d::at(2, 3))
    /// }
    /// ```
    pub fn set<T: crate::data::WritableComponent>(
        &mut self,
        entity: crate::Entity,
        value: T,
    ) -> Result {
        self.edit_table(|game| game.set(entity, value))
    }

    /// Run a copy of the same rule on every connected machine between ticks.
    ///
    /// # Errors
    /// A peer cannot reach the edit tick, or a world refuses the rule.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn apply(table: &mut TestMatch) -> Result<u32> { table.run(|| 3) }
    /// ```
    #[expect(clippy::needless_pass_by_value, reason = "matches TestGame::run")]
    pub fn run<M, O: Send + 'static>(
        &mut self,
        rule: impl crate::rule::RuleFunction<M, O> + Clone,
    ) -> Result<O> {
        self.edit_table(|game| game.run(rule.clone()))
    }

    fn edit_table<T>(&mut self, mut edit: impl FnMut(&mut TestGame) -> Result<T>) -> Result<T> {
        self.align_for_edit()?;
        for guest in self.peers.iter_mut().filter(|guest| guest.connected) {
            guest.replica.settle();
        }
        let expected = self.host.world().digest();
        if self
            .peers
            .iter()
            .any(|guest| guest.connected && guest.replica.world().digest() != expected)
        {
            return Err(session_error("the worlds disagree at the shared edit tick"));
        }
        let output = edit(self.host())?;
        for guest in self.peers.iter_mut().filter(|guest| guest.connected) {
            edit(&mut guest.replica.world_mut().game)?;
        }
        Ok(output)
    }

    fn align_for_edit(&mut self) -> Result {
        let tick = self.host.world().tick();
        let deadline = self.now.saturating_add(5_000_000);
        while self
            .peers
            .iter()
            .any(|guest| guest.connected && guest.replica.stepped() != tick)
        {
            if self.now >= deadline {
                return Err(session_error("a peer did not reach the shared edit tick"));
            }
            self.now += self.period;
            let millis = self.now / 1_000;
            for guest in self.peers.iter_mut().filter(|guest| guest.connected) {
                guest.carrier.advance(millis);
            }
            self.host.advance(self.now, tick);
            for guest in self.peers.iter_mut().filter(|guest| guest.connected) {
                guest.carrier.advance(millis);
                guest.advance(self.now, self.period)?;
            }
        }
        Ok(())
    }

    fn connect(
        &mut self,
        factory: fn() -> Game,
        conditions: Link,
        token: Option<PlayerToken>,
        held: Vec<(Slot, crate::save::SlotBytes)>,
    ) -> Result<Guest> {
        let mut setup = factory().test_setup();
        for bytes in &conditions.profiles {
            setup.add_profile_fixture(
                bytes
                    .clone()
                    .map_err(|why| Error::invalid("guest profile fixture", why)),
                None,
            );
        }
        for (slot, crate::save::SlotBytes(bytes)) in held {
            setup = setup.with_save_bytes(slot, bytes);
        }
        let mut game = setup.game;
        game.require_multiplayer()?;
        game.require_rules_module()?;
        let value = (game.first)();
        game.description
            .fixtures
            .extend(self.shared_fixtures.iter().cloned());
        let game = game.start_with_entry(
            value,
            0,
            self.history_ticks,
            &crate::game::restart::Entry::Match {
                headless: true,
                startup_slot: false,
            },
        )?;
        let identity = game.match_identity()?;
        let mut world = MatchWorld::new(
            game,
            identity,
            self.host.world().limit,
            Role::Replica {
                windowed_host: !self.headless,
            },
        );
        world.guesses.cost = Cost::said(self.tick_cost);
        world.guesses.endpoints = Some(VecDeque::new());
        let mut carrier = conditions.carrier()?;
        carrier.advance(self.now / 1_000);
        let [link, host_link] = carrier.connect().map_err(session_error)?;
        self.host
            .connect(host_link, self.now)
            .map_err(session_error)?;
        let mut replica = super::prediction::connect(world, link.clone(), self.now);
        if let Some(token) = token {
            replica = replica.with_token(token);
        }
        Ok(Guest {
            factory,
            replica,
            link,
            carrier,
            connected: true,
            conditions,
            ordered: VecDeque::new(),
            observations: Vec::new(),
            authored: None,
        })
    }

    fn hello(&mut self, peer: Peer) -> Result {
        let wait = self.peers[peer.0]
            .conditions
            .delay_ms
            .saturating_mul(2)
            .saturating_add(5_000);
        let deadline = self.now.saturating_add(wait.saturating_mul(1_000));
        while self.now < deadline {
            let client = &self.peers[peer.0].replica;
            match client.state() {
                ClientState::Refused(reason) => {
                    let reason = *reason;
                    self.peer(peer).lobby_refused(reason);
                    return Err(refusal(reason));
                }
                ClientState::Closed(_) | ClientState::Ended(..) => {
                    return Err(session_error("the link closed during Hello"));
                }
                _ if client.slot().is_some() => return Ok(()),
                _ => self.pulse()?,
            }
        }
        Err(session_error(
            "the host did not answer Hello before its deadline",
        ))
    }

    fn pulse(&mut self) -> Result {
        self.now += self.period;
        let millis = self.now / 1_000;
        for guest in &mut self.peers {
            guest.carrier.advance(millis);
        }
        let tick = self.host.world().tick() + 1;
        if !self.headless {
            drive::stage(&mut self.host, tick)?;
        }
        self.host.advance(self.now, tick);
        if let Some(error) = self.host.take_step_error() {
            return Err(error);
        }
        retain(&mut self.endpoints, self.host.world());
        for guest in &mut self.peers {
            guest.carrier.advance(millis);
            if guest.connected {
                guest.advance(self.now, self.period)?;
            }
        }
        Ok(())
    }
}

impl Guest {
    /// Take the guest's machine to `now`, a tick of `period` after it last was there.
    #[expect(
        clippy::cast_precision_loss,
        reason = "a tick is a few thousand microseconds"
    )]
    fn advance(&mut self, now: u64, period: u64) -> Result {
        self.observations.clear();
        self.authored =
            drive::advance_replica(&mut self.replica, &mut self.ordered, now, 1, |event| {
                self.observations.push(event);
            })?;
        let screen = &mut self.replica.world_mut().game.screen;
        screen.prediction.pass(period as f32 / 1_000_000.0);
        Ok(())
    }
}

fn retain(endpoints: &mut VecDeque<(u64, u64)>, world: &MatchWorld) {
    let tick = world.tick();
    if endpoints.back().is_some_and(|last| last.0 == tick) {
        return;
    }
    if endpoints.len() >= 512 {
        endpoints.pop_front();
    }
    endpoints.push_back((tick, world.digest()));
}

fn session_error(error: impl std::fmt::Display) -> Error {
    Error::invalid("match rehearsal", error.to_string())
}

fn refusal(reason: Refusal) -> Error {
    let (code, cause) = match reason {
        Refusal::Full => ("T0801", "the match is full"),
        Refusal::Ended => ("T0805", "the match has ended"),
        Refusal::RuleSet => ("T0802", "the game uses a different rule set"),
        Refusal::Protocol => ("T0803", "the match uses a different protocol"),
    };
    Error::refused(
        code,
        "join match",
        cause,
        "Return to the lobby and try another match.",
    )
}

mod served;
pub use served::TestService;

#[cfg(test)]
mod tests;
