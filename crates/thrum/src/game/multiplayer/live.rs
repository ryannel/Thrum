//! Owns the match clock and carrier for a live shell. Rules remain in `MatchWorld`.

#[cfg(feature = "play")]
use std::collections::VecDeque;
#[cfg(target_os = "macos")]
use std::io::Write as _;
use std::{
    ops::{Deref, DerefMut},
    time::Duration,
};

use thrum_core::sim::RuleSetIdentity;
#[cfg(feature = "play")]
use thrum_network::session::Playout;
use thrum_network::session::Settings;
#[cfg(target_os = "macos")]
use thrum_network::session::{Host, World};
use thrum_transport::Profile;
#[cfg(feature = "play")]
use thrum_transport::Ticket;

use super::{
    Game, Result, drive, identity,
    world::{MatchWorld, Role},
};
use crate::{Error, TestGame, input::frame::session::Wire};

#[cfg(feature = "play")]
use crate::input::frame::session::Sample;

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
    #[cfg(target_os = "macos")]
    Listen(Box<Listen>),
    #[cfg(feature = "play")]
    Guest(Box<Guest>),
}

#[cfg(target_os = "macos")]
pub(in crate::game) struct Listen {
    session: Host<MatchWorld, Wire>,
    carrier: thrum_transport::native::Host,
    started: bool,
    ticket_announced: bool,
    windowed: bool,
}

#[cfg(feature = "play")]
pub(in crate::game) struct Guest {
    session: super::prediction::Replica,
    ordered: VecDeque<Sample>,
}

impl Deref for RunningGame {
    type Target = TestGame;

    fn deref(&self) -> &TestGame {
        match self {
            #[cfg(feature = "play")]
            Self::Solo(game) => game,
            #[cfg(target_os = "macos")]
            Self::Listen(host) => &host.session.world().game,
            #[cfg(feature = "play")]
            Self::Guest(peer) => &peer.session.world().game,
        }
    }
}

impl DerefMut for RunningGame {
    fn deref_mut(&mut self) -> &mut TestGame {
        match self {
            #[cfg(feature = "play")]
            Self::Solo(game) => game,
            #[cfg(target_os = "macos")]
            Self::Listen(host) => &mut host.session.world_mut().game,
            #[cfg(feature = "play")]
            Self::Guest(peer) => &mut peer.session.world_mut().game,
        }
    }
}

impl RunningGame {
    #[cfg(target_os = "macos")]
    pub(in crate::game) fn listen(
        game: TestGame,
        identity: RuleSetIdentity,
        address: std::net::SocketAddr,
        windowed: bool,
    ) -> Result<Self> {
        let carrier = thrum_transport::native::Host::start(address, Profile::default())
            .map_err(drive::link_error)?;
        let settings = Settings::default();
        let role = if windowed {
            Role::Listen
        } else {
            Role::Headless
        };
        let world = MatchWorld::new(
            game,
            mode_identity(identity, windowed),
            settings.image_limit as usize,
            role,
        );
        let mut id = [0; 16];
        getrandom::fill(&mut id).map_err(drive::link_error)?;
        let session = world.host(settings, id, 0)?;
        Ok(Self::Listen(Box::new(Listen {
            session,
            carrier,
            started: false,
            ticket_announced: false,
            windowed,
        })))
    }

    #[cfg(feature = "play")]
    pub(in crate::game) fn join(
        game: TestGame,
        identity: RuleSetIdentity,
        ticket: &MatchTicket,
    ) -> Result<Self> {
        #[cfg(target_arch = "wasm32")]
        use thrum_transport::browser::connect;
        #[cfg(target_os = "macos")]
        use thrum_transport::native::connect;
        let link = connect(&ticket.carrier, Profile::default()).map_err(drive::link_error)?;
        let world = MatchWorld::new(
            game,
            mode_identity(identity, ticket.windowed),
            Settings::default().image_limit as usize,
            Role::Replica {
                windowed_host: ticket.windowed,
            },
        );
        let session = super::prediction::connect(world, link, 0);
        Ok(Self::Guest(Box::new(Guest {
            session,
            ordered: VecDeque::new(),
        })))
    }

    pub(in crate::game) fn advance_match(&mut self, now: Duration) -> Result<Option<u32>> {
        let now = micros(now);
        let before = self.committed_tick();
        match self {
            #[cfg(feature = "play")]
            Self::Solo(_) => return Ok(None),
            #[cfg(target_os = "macos")]
            Self::Listen(host) => host.advance(now)?,
            #[cfg(feature = "play")]
            Self::Guest(peer) => {
                drive::advance_replica(
                    &mut peer.session,
                    &mut peer.ordered,
                    now,
                    Settings::default().catch_up,
                    |_| {},
                )?;
            }
        }
        Ok(Some(
            u32::try_from(self.committed_tick().saturating_sub(before)).unwrap_or(u32::MAX),
        ))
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
            #[cfg(target_os = "macos")]
            Self::Listen(host) => Some(host.session.playout(now)),
            Self::Guest(peer) => peer.session.playout(now),
        }
    }
}

#[cfg(target_os = "macos")]
impl Listen {
    fn advance(&mut self, now: u64) -> Result {
        if self.carrier.failed() {
            return Err(drive::link_error("the Mac could not open the match socket"));
        }
        if !self.ticket_announced
            && let Some(ticket) = self.carrier.ticket()
        {
            let mode = if self.windowed { "listen" } else { "serve" };
            let ticket = format!("{mode}/{ticket}");
            writeln!(std::io::stdout().lock(), "Match ticket {ticket}")
                .map_err(drive::link_error)?;
            self.session.world_mut().game.lobby_ticket(ticket);
            self.ticket_announced = true;
        }
        if !self.started {
            self.session.start(now);
            self.started = true;
        }
        while let Some(link) = self.carrier.accept() {
            if self.session.connect(link.clone(), now).is_err() {
                link.close(0);
            }
        }
        for _ in 0..Settings::default().catch_up {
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
        Ok(())
    }
}

impl Game {
    pub(in crate::game) fn match_identity(&self) -> Result<RuleSetIdentity> {
        self.check_multiplayer()?;
        if self.description.multiplayer.is_none() {
            return Err(Error::invalid(
                "match",
                "declare Multiplayer::players before starting a match",
            ));
        }
        identity::describe(self)
    }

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
                test_content: None,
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

#[cfg(target_os = "macos")]
pub(in crate::game) fn native_saves(
    package: &str,
    folder: Option<std::path::PathBuf>,
) -> crate::save::Backend {
    let folder = folder.or_else(|| {
        std::env::home_dir()
            .map(|home| home.join("Library/Application Support/Thrum").join(package))
    });
    folder.map_or(crate::save::Backend::Memory, crate::save::Backend::Native)
}

#[cfg(all(target_os = "macos", not(feature = "play")))]
impl Game {
    /// Run this game's windowless match. A match ticket is printed once the carrier opens.
    /// Enable the `multiplayer` feature and disable the game's renderer feature for this binary.
    ///
    /// # Errors
    /// The rules were not checked, the match could not open, or an authority tick was refused.
    ///
    /// ```
    /// let sketch = thrum::Game::new("Room").scene(|_: &mut thrum::Scene| {});
    /// assert!(sketch.run().is_err());
    /// ```
    pub fn run(mut self) -> Result {
        self.__require_rules_pass()?;
        let identity = self.match_identity()?;
        let package = self
            .description
            .rules_module
            .ok_or_else(|| Error::invalid("match host", "the game has no checked rules module"))?
            .package();
        let options = ServeOptions::from_args(std::env::args_os().skip(1))?;
        self.description.save_setup.backend = native_saves(package, options.slots);
        let address = options.address;
        let game = self.start_live_match(false, true)?;
        let mut running = RunningGame::listen(game, identity, address, false)?;
        let mut trace = options
            .trace
            .map(std::fs::File::create)
            .transpose()
            .map_err(drive::link_error)?;
        let started = std::time::Instant::now();
        loop {
            if running
                .advance_match(started.elapsed())?
                .is_some_and(|count| count > 0)
                && let Some(trace) = &mut trace
                && let Some(row) = running.match_witness()
            {
                writeln!(trace, "{row}").map_err(drive::link_error)?;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

#[cfg(all(target_os = "macos", not(feature = "play")))]
struct ServeOptions {
    address: std::net::SocketAddr,
    slots: Option<std::path::PathBuf>,
    trace: Option<std::path::PathBuf>,
}

#[cfg(all(target_os = "macos", not(feature = "play")))]
impl ServeOptions {
    fn from_args(mut args: impl Iterator<Item = std::ffi::OsString>) -> Result<Self> {
        let mut options = Self {
            address: std::net::SocketAddr::from(([127, 0, 0, 1], 0)),
            slots: None,
            trace: None,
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
