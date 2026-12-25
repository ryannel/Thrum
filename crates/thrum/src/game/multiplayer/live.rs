//! Owns the match clock and carrier for a live shell. Rules remain in `MatchWorld`.

#[cfg(feature = "play")]
use std::collections::VecDeque;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::io::Write as _;
use std::{
    ops::{Deref, DerefMut},
    time::Duration,
};

use thrum_core::sim::RuleSetIdentity;
#[cfg(feature = "play")]
use thrum_network::session::Playout;
use thrum_network::session::Settings;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use thrum_network::session::{Host, World};
use thrum_transport::Profile;
#[cfg(feature = "play")]
use thrum_transport::Ticket;

use super::{
    Game, Result, drive,
    world::{MatchWorld, Role},
};
#[cfg(any(target_os = "macos", target_os = "linux"))]
use crate::input::frame::session::Wire;
use crate::{Error, TestGame};

#[cfg(feature = "play")]
use crate::input::frame::session::Sample;

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod contract;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod peer;
#[cfg(feature = "play")]
mod screen;

#[cfg(feature = "play")]
pub(in crate::game) struct MatchTicket {
    carrier: Ticket,
    windowed: bool,
}

#[cfg(feature = "play")]
impl MatchTicket {
    pub(in crate::game) fn read(value: &str) -> Result<Self> {
        let (mode, ticket) = value.split_once('/').ok_or_else(|| {
            Error::invalid("match ticket", "expected the full ticket from the lobby")
        })?;
        let windowed = match mode {
            "listen" => true,
            "serve" => false,
            _ => return Err(Error::invalid("match ticket", "unknown match type")),
        };
        Ok(Self {
            carrier: ticket.parse().map_err(drive::link_error)?,
            windowed,
        })
    }
}

pub(in crate::game) enum RunningGame {
    #[cfg(feature = "play")]
    Solo(Box<TestGame>),
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    Listen(Box<Listen>),
    #[cfg(feature = "play")]
    Guest(Box<Guest>),
    #[cfg(feature = "play")]
    Switching,
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(in crate::game) struct Listen {
    pub(super) session: Host<MatchWorld, Wire>,
    #[cfg(feature = "dev")]
    conditioned: Vec<(u64, thrum_transport::conditioner::ConditionedLink)>,
    started: bool,
    ticket_announced: bool,
    windowed: bool,
    /// Under the launch contract: the rule-set identity the report gives with the ticket.
    report: Option<String>,
    /// Links handed to the session, until it lets each go.
    links: Vec<u64>,
    // Dropped last: a session that goes closes its links with the reason, which this carries.
    pub(super) carrier: thrum_transport::native::Host,
}

/// What a match needs from its machine before it takes the game over.
#[cfg(any(target_os = "macos", target_os = "linux"))]
struct Opening {
    carrier: thrum_transport::native::Host,
    id: [u8; 16],
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
impl Opening {
    /// # Errors
    /// The game's settings do not fit a match, or the machine cannot start one. A socket that does not open is
    /// known only later, in the carrier.
    fn new(game: &TestGame, address: std::net::SocketAddr) -> Result<Self> {
        let settings = match &game.multiplayer {
            Some(options) => options.settings(game.authority.program.rate())?,
            None => Settings::default(),
        };
        // The session answers everybody it has room to answer, so nobody hears less from the carrier.
        let profile = Profile {
            links: usize::from(settings.link_cap),
            ..Profile::default()
        };
        let mut id = [0; 16];
        getrandom::fill(&mut id).map_err(drive::link_error)?;
        let carrier =
            thrum_transport::native::Host::start(address, profile).map_err(drive::link_error)?;
        Ok(Self { carrier, id })
    }
}

#[cfg(feature = "play")]
pub(in crate::game) struct Guest {
    session: Option<super::prediction::Replica>,
    #[cfg(feature = "dev")]
    conditioned: Option<thrum_transport::conditioner::ConditionedLink>,
    ticket: Ticket,
    ordered: VecDeque<Sample>,
    returning: Option<thrum_network::session::PlayerToken>,
    retry_at: u64,
    /// When the link was lost, and how long the match keeps its seat.
    lost: Option<(u64, u64)>,
    /// The questions for that seat which nobody answered, in a row.
    unanswered: u32,
}

/// How long a lost player goes on asking a host that answers, after the match has given its seat up: a new
/// one may be free.
#[cfg(feature = "play")]
const ASK_ON_US: u64 = 30_000_000;

/// How long it asks one that never answers, unless that one would keep the seat for longer.
#[cfg(feature = "play")]
const UNANSWERED_US: u64 = 20_000_000;

impl Deref for RunningGame {
    type Target = TestGame;

    fn deref(&self) -> &TestGame {
        match self {
            #[cfg(feature = "play")]
            Self::Solo(game) => game,
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            Self::Listen(host) => &host.session.world().game,
            #[cfg(feature = "play")]
            Self::Guest(peer) => &peer.session().world().game,
            #[cfg(feature = "play")]
            Self::Switching => unreachable!("match role is being replaced"),
        }
    }
}

impl DerefMut for RunningGame {
    fn deref_mut(&mut self) -> &mut TestGame {
        match self {
            #[cfg(feature = "play")]
            Self::Solo(game) => game,
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            Self::Listen(host) => &mut host.session.world_mut().game,
            #[cfg(feature = "play")]
            Self::Guest(peer) => &mut peer.session_mut().world_mut().game,
            #[cfg(feature = "play")]
            Self::Switching => unreachable!("match role is being replaced"),
        }
    }
}

impl RunningGame {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub(in crate::game) fn listen(
        mut game: TestGame,
        identity: RuleSetIdentity,
        address: std::net::SocketAddr,
        windowed: bool,
    ) -> Result<Self> {
        #[cfg(feature = "play")]
        if windowed && game.screen.session.home.is_none() {
            game.save_session_home(mode_identity(identity, true))?;
        }
        let _ = &mut game;
        let opening = Opening::new(&game, address)?;
        Self::listen_on(opening, game, identity, windowed)
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn listen_on(
        Opening { carrier, id }: Opening,
        game: TestGame,
        identity: RuleSetIdentity,
        windowed: bool,
    ) -> Result<Self> {
        let role = if windowed {
            Role::Listen
        } else {
            Role::Headless
        };
        let world = MatchWorld::new(
            game,
            mode_identity(identity, windowed),
            Settings::default().image_limit as usize,
            role,
        );
        let settings = world.settings()?;
        let session = world.host(settings, id, 0)?;
        Ok(Self::Listen(Box::new(Listen {
            session,
            #[cfg(feature = "dev")]
            conditioned: Vec::new(),
            started: false,
            ticket_announced: false,
            windowed,
            report: None,
            links: Vec::new(),
            carrier,
        })))
    }

    #[cfg(feature = "play")]
    #[cfg_attr(
        target_os = "ios",
        expect(
            dead_code,
            reason = "the simulator joins from its lobby, not at launch"
        )
    )]
    pub(in crate::game) fn join(
        mut game: TestGame,
        identity: RuleSetIdentity,
        ticket: &MatchTicket,
    ) -> Result<Self> {
        let link = guest_link(&ticket.carrier)?;
        game.save_session_home(mode_identity(identity, ticket.windowed))?;
        Ok(Self::join_link(game, identity, ticket, link, 0))
    }

    #[cfg(feature = "play")]
    fn join_link(
        mut game: TestGame,
        identity: RuleSetIdentity,
        ticket: &MatchTicket,
        link: thrum_transport::Link,
        now: u64,
    ) -> Self {
        let mode = if ticket.windowed { "listen" } else { "serve" };
        game.screen.session.last_ticket = Some(format!("{mode}/{}", ticket.carrier));
        let world = MatchWorld::new(
            game,
            mode_identity(identity, ticket.windowed),
            Settings::default().image_limit as usize,
            Role::Replica {
                windowed_host: ticket.windowed,
            },
        );
        #[cfg(feature = "dev")]
        let (link, conditioned) = {
            let zero = thrum_transport::memory::Conditioner {
                delay_ms: 0,
                jitter_ms: 0,
                loss_ppm: 0,
                ..thrum_transport::memory::Conditioner::default()
            };
            let (outer, driver) = thrum_transport::conditioner::ConditionedLink::wrap(link, zero)
                .expect("zero conditioner is valid");
            (outer, Some(driver))
        };
        let session = super::prediction::connect(world, link, now);
        #[cfg(feature = "dev")]
        {
            Self::Guest(Box::new(Guest::new_conditioned(
                session,
                conditioned,
                ticket.carrier.clone(),
            )))
        }
        #[cfg(not(feature = "dev"))]
        {
            Self::Guest(Box::new(Guest::new(session, ticket.carrier.clone())))
        }
    }

    pub(in crate::game) fn advance_match(&mut self, now: Duration) -> Result<Option<u32>> {
        let now = micros(now);
        #[cfg(feature = "play")]
        self.apply_screen_request(now)?;
        let before = self.committed_tick();
        match self {
            #[cfg(feature = "play")]
            Self::Solo(_) => return Ok(None),
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            Self::Listen(host) => {
                if host.carrier.failed() {
                    #[cfg(all(feature = "play", target_os = "macos"))]
                    if host.windowed {
                        self.carrier_failed()?;
                        return Ok(None);
                    }
                    return Err(Error::invalid(
                        "match link",
                        "the match socket could not open, or it closed",
                    ));
                }
                if let Err(error) = host.advance(now) {
                    // The window closes with this error, so the guests hear of it first.
                    if host.windowed {
                        host.tell_the_guests(now);
                    }
                    return Err(error);
                }
            }
            #[cfg(feature = "play")]
            Self::Guest(peer) => peer.advance(now)?,
            #[cfg(feature = "play")]
            Self::Switching => unreachable!("match role is being replaced"),
        }
        Ok(Some(
            u32::try_from(self.committed_tick().saturating_sub(before)).unwrap_or(u32::MAX),
        ))
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn has_ended(&self) -> bool {
        matches!(self, Self::Listen(host)
            if matches!(host.session.state(), thrum_network::session::HostState::Ended(_)))
    }

    #[cfg(feature = "play")]
    pub(in crate::game) fn is_match(&self) -> bool {
        !matches!(self, Self::Solo(_))
    }

    #[cfg(feature = "play")]
    pub(in crate::game) fn playout(&self, now: Duration) -> Option<Playout> {
        let now = micros(now);
        match self {
            Self::Solo(_) => None,
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            Self::Listen(host) => Some(host.session.playout(now)),
            Self::Guest(peer) => peer.session().playout(now),
            Self::Switching => unreachable!("match role is being replaced"),
        }
    }
}

#[cfg(feature = "play")]
fn guest_link(ticket: &Ticket) -> Result<thrum_transport::Link> {
    #[cfg(target_arch = "wasm32")]
    use thrum_transport::browser::connect;
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    use thrum_transport::native::connect;
    connect(ticket, Profile::default()).map_err(drive::link_error)
}

#[cfg(feature = "play")]
impl Guest {
    #[cfg(not(feature = "dev"))]
    pub(super) fn new(session: super::prediction::Replica, ticket: Ticket) -> Self {
        Self {
            session: Some(session),
            ticket,
            ordered: VecDeque::new(),
            returning: None,
            retry_at: 0,
            lost: None,
            unanswered: 0,
        }
    }

    #[cfg(all(feature = "dev", test))]
    pub(super) fn new(session: super::prediction::Replica, ticket: Ticket) -> Self {
        Self::new_conditioned(session, None, ticket)
    }

    #[cfg(feature = "dev")]
    pub(super) fn new_conditioned(
        session: super::prediction::Replica,
        conditioned: Option<thrum_transport::conditioner::ConditionedLink>,
        ticket: Ticket,
    ) -> Self {
        Self {
            session: Some(session),
            conditioned,
            ticket,
            ordered: VecDeque::new(),
            returning: None,
            retry_at: 0,
            lost: None,
            unanswered: 0,
        }
    }

    /// Ask for the seat of a stay this machine kept from an earlier run.
    pub(super) fn return_with(&mut self, token: thrum_network::session::PlayerToken) {
        let session = self.session.take().expect("guest session");
        self.session = Some(session.with_token(token));
    }

    pub(super) fn session(&self) -> &super::prediction::Replica {
        self.session.as_ref().expect("guest session")
    }

    pub(super) fn session_mut(&mut self) -> &mut super::prediction::Replica {
        self.session.as_mut().expect("guest session")
    }

    fn advance(&mut self, now: u64) -> Result {
        self.advance_with_link(now, guest_link)
    }

    /// The token of a seat this machine lost its link to, while the match may still give it back.
    fn seat_to_ask_for(&mut self, now: u64) -> Option<thrum_network::session::PlayerToken> {
        use thrum_network::session::{ClientState, Close, Refusal};
        use thrum_transport::CloseReason;

        let lost = match self.session().state() {
            ClientState::Closed(CloseReason::TimedOut | CloseReason::Transport) => true,
            ClientState::Closed(CloseReason::Peer(code)) => matches!(
                Close::from_code(*code),
                Some(Close::Absent | Close::Synchronization | Close::Silent)
            ),
            // The host may still count the link this machine has lost, until it times out there too.
            ClientState::Closed(CloseReason::Refused) | ClientState::Refused(Refusal::Full) => {
                self.returning.is_some()
            }
            _ => false,
        };
        let token = self.session().token().or(self.returning)?;
        if !lost {
            return None;
        }
        let seat = self
            .session()
            .settings()
            .map(|settings| u64::from(settings.grace) * u64::from(settings.tick_us));
        let (lost_at, seat) = *self.lost.get_or_insert((now, seat.unwrap_or(0)));
        let ask_until = lost_at.saturating_add(if self.unanswered > 0 {
            seat.max(UNANSWERED_US)
        } else {
            seat.saturating_add(ASK_ON_US)
        });
        (now < ask_until).then_some(token)
    }

    pub(super) fn advance_with_link(
        &mut self,
        now: u64,
        connect: impl FnOnce(&Ticket) -> Result<thrum_transport::Link>,
    ) -> Result {
        if let Some(token) = self.seat_to_ask_for(now)
            && now >= self.retry_at
        {
            self.retry_at = now.saturating_add(500_000);
            let unheard = matches!(
                self.session().state(),
                thrum_network::session::ClientState::Closed(thrum_transport::CloseReason::TimedOut)
            );
            // The link that was lost asked nothing. Each one since then did.
            self.unanswered = if unheard && self.returning.is_some() {
                self.unanswered + 1
            } else {
                0
            };
            if let Ok(link) = connect(&self.ticket) {
                let mut world = self.session.take().expect("guest session").into_world();
                world.relink();
                #[cfg(feature = "dev")]
                let link = {
                    let net = &world.game.match_network;
                    let cond = thrum_transport::memory::Conditioner {
                        delay_ms: net.delay_ms,
                        jitter_ms: net.jitter_ms,
                        loss_ppm: net.loss_ppm,
                        ..thrum_transport::memory::Conditioner::default()
                    };
                    let (outer, driver) =
                        thrum_transport::conditioner::ConditionedLink::wrap(link, cond)
                            .expect("validated conditioner");
                    self.conditioned = Some(driver);
                    outer
                };
                self.session = Some(super::prediction::connect(world, link, now).with_token(token));
                self.returning = Some(token);
            }
        }
        #[cfg(feature = "dev")]
        {
            let millis = now / 1_000;
            if let Some((_, cond)) = self
                .session_mut()
                .world_mut()
                .game
                .match_network
                .pending_recondition
                .take()
                && let Some(driver) = &mut self.conditioned
            {
                let _ = driver.recondition(cond);
            }
            if let Some(driver) = &mut self.conditioned {
                driver.pump(millis);
            }
        }
        let budget = self.session().settings().unwrap_or_default().catch_up;
        drive::advance_replica(
            self.session.as_mut().expect("guest session"),
            &mut self.ordered,
            now,
            budget,
            |_| {},
        )?;
        #[cfg(feature = "dev")]
        {
            let millis = now / 1_000;
            if let Some((_, cond)) = self
                .session_mut()
                .world_mut()
                .game
                .match_network
                .pending_recondition
                .take()
                && let Some(driver) = &mut self.conditioned
            {
                let _ = driver.recondition(cond);
            }
            if let Some(driver) = &mut self.conditioned {
                driver.pump(millis);
                let rtt_ms = driver
                    .measured_rtt_us(millis)
                    .map_or(0.0, |us| us as f64 / 1_000.0);
                let (lost, sent) = driver.loss_counts(millis);
                let loss_rate = if sent == 0 {
                    0.0
                } else {
                    (lost as f64 / sent as f64).clamp(0.0, 1.0)
                };
                let net = &mut self.session_mut().world_mut().game.match_network;
                net.rtt_ms = rtt_ms;
                net.loss_rate = loss_rate;
            }
        }
        let asking = self.seat_to_ask_for(now).is_some();
        if self.session().token().is_some() && !asking {
            self.returning = None;
            self.lost = None;
            self.unanswered = 0;
        }
        let returning = self.returning.is_some();
        let progress = if self.unanswered > 1 {
            super::closing::UNANSWERED
        } else {
            super::closing::RETURNING
        };
        let state = &mut self.session_mut().world_mut().game.screen.session.state;
        if asking || (returning && matches!(state, super::SessionState::Joining { .. })) {
            *state = super::SessionState::Joining { progress };
        }
        Ok(())
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
impl Listen {
    fn advance(&mut self, now: u64) -> Result {
        if !self.ticket_announced
            && let Some(ticket) = self.carrier.ticket()
        {
            if let Some(rule_set) = &self.report {
                contract::report(&ticket, rule_set);
            }
            let mode = if self.windowed { "listen" } else { "serve" };
            let ticket = format!("{mode}/{ticket}");
            if self.report.is_none() {
                writeln!(std::io::stdout().lock(), "Match ticket {ticket}")
                    .map_err(drive::link_error)?;
            }
            self.session.world_mut().game.screen.session.state = super::SessionState::Hosting {
                ticket: Some(ticket),
                invite: None,
                players: self.session.world().game.players().count(),
            };
            self.ticket_announced = true;
        }
        if !self.started {
            self.session.start(now);
            self.started = true;
        }
        while let Some(link) = self.carrier.accept() {
            #[cfg(feature = "dev")]
            let (link, driver) = {
                let net = &self.session.world().game.match_network;
                let cond = thrum_transport::memory::Conditioner {
                    delay_ms: net.delay_ms,
                    jitter_ms: net.jitter_ms,
                    loss_ppm: net.loss_ppm,
                    ..thrum_transport::memory::Conditioner::default()
                };
                thrum_transport::conditioner::ConditionedLink::wrap(link, cond)
                    .expect("validated conditioner")
            };
            let id = link.id();
            // The session tells a link it does not take why, and its driver carries that too.
            if self.session.connect(link, now).is_ok() {
                self.links.push(id);
            }
            #[cfg(feature = "dev")]
            self.conditioned.push((id, driver));
        }
        #[cfg(feature = "dev")]
        self.pump_conditioned(now / 1_000);
        for _ in 0..self.session.settings().catch_up {
            if self.session.next_tick_at().is_none_or(|due| now < due) {
                break;
            }
            let target = self.session.world().tick() + 1;
            if self.windowed {
                drive::stage(&mut self.session, target)?;
            }
            self.session.advance(now, target);
            if let Some(error) = self.session.take_step_error() {
                return Err(error);
            }
        }
        self.session.advance(now, self.session.world().tick());
        self.links
            .retain(|link| self.session.stream(*link).is_some());
        #[cfg(feature = "dev")]
        self.pump_conditioned(now / 1_000);
        let players = self.session.world().game.players().count();
        if let super::SessionState::Hosting { players: count, .. } =
            &mut self.session.world_mut().game.screen.session.state
        {
            *count = players;
        }
        Ok(())
    }

    /// Give the guests of a match that has ended a moment to hear why.
    fn tell_the_guests(&mut self, now: u64) {
        let ended = matches!(
            self.session.state(),
            thrum_network::session::HostState::Ended(_)
        );
        let since = std::time::Instant::now();
        while ended && !self.links.is_empty() && since.elapsed() < Duration::from_secs(1) {
            std::thread::sleep(Duration::from_millis(2));
            // It steps no rule any more, so nothing here can fail but the words themselves.
            if self
                .advance(now.saturating_add(micros(since.elapsed())))
                .is_err()
            {
                return;
            }
        }
    }

    /// How long a windowless loop may sleep: to just before the next tick, for the sleep may last longer.
    fn rest(&self, now: u64) -> Duration {
        let millisecond = Duration::from_millis(1);
        let due = self.session.next_tick_at().unwrap_or(now);
        Duration::from_micros(due.saturating_sub(now))
            .saturating_sub(millisecond)
            .max(millisecond)
    }

    #[cfg(feature = "dev")]
    fn pump_conditioned(&mut self, millis: u64) {
        if let Some((target_seat, cond)) = self
            .session
            .world_mut()
            .game
            .match_network
            .pending_recondition
            .take()
        {
            for (index, (_, driver)) in self.conditioned.iter_mut().enumerate() {
                let seat = if self.windowed { index + 1 } else { index };
                if target_seat.is_none() || target_seat == Some(seat) {
                    let _ = driver.recondition(cond);
                }
            }
        }
        let mut peers = Vec::with_capacity(self.conditioned.len());
        let mut max_rtt_ms = 0.0_f64;
        let mut max_loss_rate = 0.0_f64;
        for (index, (link_id, driver)) in self.conditioned.iter_mut().enumerate() {
            driver.pump(millis);
            let rtt_ms = driver
                .measured_rtt_us(millis)
                .map_or(0.0, |us| us as f64 / 1_000.0);
            let (lost, sent) = driver.loss_counts(millis);
            let loss_rate = if sent == 0 {
                0.0
            } else {
                (lost as f64 / sent as f64).clamp(0.0, 1.0)
            };
            max_rtt_ms = max_rtt_ms.max(rtt_ms);
            max_loss_rate = max_loss_rate.max(loss_rate);
            let cond = driver.conditions();
            let seat = Some(if self.windowed { index + 1 } else { index });
            peers.push(crate::game::dev::PeerNetworkSnapshot {
                seat,
                link_id: *link_id,
                rtt_ms,
                loss_rate,
                delay_ms: cond.delay_ms,
                jitter_ms: cond.jitter_ms,
                loss_ppm: cond.loss_ppm,
            });
        }
        self.conditioned
            .retain(|(_, driver)| driver.outer().is_open() || driver.inner().is_open());
        let net = &mut self.session.world_mut().game.match_network;
        net.rtt_ms = max_rtt_ms;
        net.loss_rate = max_loss_rate;
        net.peers = peers;
    }
}

impl Game {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub(in crate::game) fn start_live_match(
        self,
        local: bool,
        authority: bool,
    ) -> Result<TestGame> {
        let value = (self.first)();
        self.start_with_entry(
            value,
            0,
            super::super::DEFAULT_HISTORY,
            &super::super::restart::Entry::Match {
                headless: !local,
                startup_slot: authority,
            },
        )
    }
}

fn mode_identity(mut identity: RuleSetIdentity, windowed: bool) -> RuleSetIdentity {
    identity.0[0] ^= u8::from(windowed);
    identity
}

fn micros(now: Duration) -> u64 {
    u64::try_from(now.as_micros()).unwrap_or(u64::MAX)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn native_saves(package: &str, folder: Option<std::path::PathBuf>) -> crate::save::Backend {
    // The platform's place for an application's data: Application Support on the Mac, and on
    // Linux the XDG data folder.
    let data = if cfg!(target_os = "macos") {
        "Library/Application Support/Thrum"
    } else {
        ".local/share/thrum"
    };
    let folder = folder.or_else(|| std::env::home_dir().map(|home| home.join(data).join(package)));
    folder.map_or(crate::save::Backend::Memory, crate::save::Backend::native)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
impl Game {
    /// Run this game's windowless match. A match ticket is printed once the carrier opens.
    ///
    /// # Errors
    /// The rules were not checked, the match could not open, or an authority tick was refused.
    ///
    /// ```
    /// let sketch = thrum::Game::new("Room").scene(|_: &mut thrum::Scene| {});
    /// assert!(sketch.run().is_err());
    /// ```
    #[cfg(not(feature = "play"))]
    pub fn run(self) -> Result {
        self.serve()
    }

    /// Run a windowless match, which `--thrum-serve` asks a build that can also draw for.
    ///
    /// Started by a match service with `THRUM_HOST_BIND`, `THRUM_HOST_EMPTY_SECONDS` and
    /// `THRUM_HOST_LONGEST_SECONDS`, which `thrum serve` and an exported host's launcher pass on as
    /// launch options, it keeps the launch contract instead: it binds that address,
    /// reports its ticket and rule-set identity as its first line of JSON, keeps its saves in
    /// memory, and ends itself when its input closes, after the empty time and at the longest time.
    ///
    /// Ctrl-C and a request to end the process stop either kind of match, once its players have been told.
    pub(in crate::game) fn serve(mut self) -> Result {
        self.__require_rules_pass()?;
        self.require_multiplayer()?;
        let package = self
            .description
            .rules_module
            .ok_or_else(|| Error::invalid("match host", "the game has no checked rules module"))?
            .package();
        let options = ServeOptions::from_args(std::env::args_os().skip(1))?;
        let contract = contract::LaunchContract::read(|name| options.contract.get(name).cloned())?;
        // A contract host reads no slot and writes none: its saves end with its process.
        self.description.save_setup.backend = if contract.is_some() {
            crate::save::Backend::Memory
        } else {
            native_saves(package, options.slots)
        };
        let address = contract
            .as_ref()
            .map_or(options.address, |contract| contract.bind);
        // Nor is its lobby handed a save, and so it prints no line about one before its report.
        let game = self.start_live_match(false, contract.is_none())?;
        let mut watch = contract::Watch::start(contract);
        let identity = game.match_identity()?;
        let mut running = RunningGame::listen(game, identity, address, false)?;
        if watch.serves_a_contract()
            && let RunningGame::Listen(host) = &mut running
        {
            host.report = Some(super::service::rule_set_hex(mode_identity(identity, false)));
        }
        let mut trace = options
            .trace
            .map(std::fs::File::create)
            .transpose()
            .map_err(drive::link_error)?;
        let started = std::time::Instant::now();
        let mut failed = None;
        loop {
            let advanced = match running.advance_match(started.elapsed()) {
                Ok(advanced) => advanced,
                // The rules refused a tick: the match has ended, and its players hear that before the process goes.
                Err(error) if failed.is_none() && running.has_ended() => {
                    failed = Some(error);
                    None
                }
                Err(error) => return Err(error),
            };
            if advanced.is_some_and(|count| count > 0)
                && let Some(trace) = &mut trace
                && let Some(row) = running.match_witness()
            {
                writeln!(trace, "{row}").map_err(drive::link_error)?;
            }
            // A replica that found its world unequal to the host's: kept in the trace, as the
            // repair that follows hides it from the digests.
            if let Some(trace) = &mut trace
                && let RunningGame::Listen(host) = &mut running
            {
                while let Some(divergence) = host.session.take_divergence() {
                    let parts = divergence.parts.iter().map(|part| format!("{part:032x}"));
                    let row = serde_json::json!({"divergence": {
                        "slot": divergence.slot, "tick": divergence.tick,
                        "expected": divergence.expected.map(|digest| format!("{digest:016x}")),
                        "actual": divergence.actual.map(|digest| format!("{digest:016x}")),
                        "parts": parts.collect::<Vec<_>>(),
                    }});
                    writeln!(trace, "{row}").map_err(drive::link_error)?;
                }
            }
            let RunningGame::Listen(host) = &mut running else {
                unreachable!("a windowless match hosts until it ends")
            };
            if watch.exit(host, started.elapsed()) {
                return failed.map_or(Ok(()), Err);
            }
            std::thread::sleep(host.rest(micros(started.elapsed())));
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
struct ServeOptions {
    address: std::net::SocketAddr,
    slots: Option<std::path::PathBuf>,
    trace: Option<std::path::PathBuf>,
    /// The launch contract's values, by option name.
    contract: std::collections::HashMap<&'static str, std::ffi::OsString>,
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
impl ServeOptions {
    fn from_args(mut args: impl Iterator<Item = std::ffi::OsString>) -> Result<Self> {
        let mut options = Self {
            address: std::net::SocketAddr::from(([127, 0, 0, 1], 0)),
            slots: None,
            trace: None,
            contract: std::collections::HashMap::new(),
        };
        while let Some(flag) = args.next() {
            let flag = flag.to_string_lossy();
            let value = args
                .next()
                .ok_or_else(|| Error::invalid(flag.as_ref(), "expected a value"))?;
            match flag.as_ref() {
                "--thrum-serve" => {
                    options.address = value.to_string_lossy().parse().map_err(drive::link_error)?;
                }
                "--thrum-slot-directory" => options.slots = Some(value.into()),
                "--thrum-match-trace" => options.trace = Some(value.into()),
                "--thrum-log" => crate::logging::listen(&value.to_string_lossy())?,
                name @ (contract::BIND | contract::EMPTY | contract::LONGEST) => {
                    let name = [contract::BIND, contract::EMPTY, contract::LONGEST]
                        .into_iter()
                        .find(|known| *known == name)
                        .expect("a contract option");
                    options.contract.insert(name, value);
                }
                _ => {
                    return Err(Error::invalid(
                        flag.as_ref(),
                        "unknown windowless launch option",
                    ));
                }
            }
        }
        Ok(options)
    }
}
