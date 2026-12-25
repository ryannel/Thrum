//! A scripted player's game for the launch contract's process tests.
//!
//! A replica restores only a world of its own build: schema identifiers name each type's module.
//! So the process tests run the host's own program a second time as the player, and drive it
//! with one command per input line, each answered by one line of JSON.

use std::{
    collections::VecDeque,
    io::{self, BufRead as _, Write as _},
    sync::mpsc,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use thrum_core::sim::RuleSetIdentity;
use thrum_network::session::{ClientState, PlayerToken, Settings, World as _};
use thrum_transport::{Link, Profile, Ticket};

use super::super::{
    Game, drive,
    lobby::LobbyCheckpoint,
    prediction::{self, Replica},
    world::{MatchWorld, Role},
};
use crate::{Error, Result, TestGame, input::frame::session::Sample};

/// The longest any one command waits for what it asks.
const WAIT: Duration = Duration::from_secs(10);

struct Joined {
    replica: Replica,
    link: Link,
    ordered: VecDeque<Sample>,
}

impl Game {
    /// Play a windowless host's match as a scripted player, for the launch contract's process
    /// tests. Commands arrive one per line on standard input: `join TICKET RULE_SET [TOKEN]`,
    /// `seated`, `refused`, `offers`, `start`, `probe`, `stopped MILLISECONDS` and `drop`. Each is
    /// answered by one line of JSON, which carries `probe`'s reading of the game where it helps.
    ///
    /// # Errors
    /// The game is not a match game or its input could not be read.
    ///
    /// ```no_run
    /// # fn describe() -> thrum::Game { unimplemented!() }
    /// thrum::Game::__contract_peer(describe, |_| String::new())?;
    /// # Ok::<(), thrum::Error>(())
    /// ```
    #[doc(hidden)]
    pub fn __contract_peer(describe: fn() -> Self, probe: fn(&TestGame) -> String) -> Result {
        describe().require_multiplayer()?;
        let (send, commands) = mpsc::channel();
        std::thread::spawn(move || {
            for line in io::stdin()
                .lock()
                .lines()
                .map_while(std::result::Result::ok)
            {
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        let clock = Instant::now();
        let mut joined: Option<Joined> = None;
        loop {
            match commands.try_recv() {
                Ok(command) => {
                    let answer = command_answer(describe, &command, &mut joined, clock, probe)
                        .unwrap_or_else(|error| json!({"error": error.to_string()}));
                    let mut stdout = io::stdout().lock();
                    writeln!(stdout, "{answer}").map_err(drive::link_error)?;
                    stdout.flush().map_err(drive::link_error)?;
                }
                Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
                Err(mpsc::TryRecvError::Empty) => {
                    if let Some(joined) = &mut joined {
                        joined.pump(clock)?;
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
        }
    }
}

fn command_answer(
    describe: fn() -> Game,
    command: &str,
    joined: &mut Option<Joined>,
    clock: Instant,
    probe: fn(&TestGame) -> String,
) -> Result<Value> {
    let words: Vec<_> = command.split_whitespace().collect();
    if let ["join", ticket, rule_set, token @ ..] = words.as_slice() {
        let token = token.first().map(|token| parse_token(token)).transpose()?;
        *joined = Some(join(describe(), ticket, rule_set, token, clock)?);
        return Ok(json!({"joined": true}));
    }
    let peer = joined
        .as_mut()
        .ok_or_else(|| Error::invalid(command, "no player has joined"))?;
    let answer = match words.as_slice() {
        ["seated"] => {
            // Seated means given a seat and synchronized with the match.
            peer.until(clock, WAIT, |peer| {
                peer.replica.slot().is_some()
                    && matches!(peer.replica.state(), ClientState::Playing)
            })?;
            json!({"seat": peer.replica.slot(), "lobby": peer.game().in_scene::<crate::Lobby>()})
        }
        ["refused"] => {
            peer.until(clock, WAIT, |peer| {
                matches!(peer.replica.state(), ClientState::Refused(_))
            })?;
            json!({"refused": format!("{:?}", peer.replica.state())})
        }
        ["offers"] => {
            let game = peer.game();
            let continues = game
                .resource::<LobbyCheckpoint>()
                .is_ok_and(|save| save.held());
            json!({"continue": continues})
        }
        ["start"] => {
            // The lobby's picture is drawn on the player's own frames.
            peer.until(clock, WAIT, |peer| peer.game().start().is_ok())?;
            peer.until(clock, WAIT, |peer| !peer.game().in_scene::<crate::Lobby>())?;
            // One more tick, so the first scene's entry has been committed and seen.
            let tick = peer.replica.world().tick();
            peer.until(clock, WAIT, |peer| peer.replica.world().tick() > tick)?;
            json!({"probe": probe(peer.game())})
        }
        ["probe"] => json!({"probe": probe(peer.game())}),
        ["stopped", millis] => {
            let millis = millis
                .parse()
                .map_err(|_| Error::invalid(command, "expected milliseconds"))?;
            peer.until(clock, Duration::from_millis(millis), |peer| {
                matches!(peer.replica.state(), ClientState::Ended(..))
            })?;
            json!({"ended": format!("{:?}", peer.replica.state())})
        }
        ["drop"] => {
            let peer = joined.take().expect("checked player");
            peer.link.close(0);
            let token = peer.replica.token().map(|token| {
                token
                    .to_bytes()
                    .iter()
                    .fold(String::new(), |mut text, byte| {
                        use std::fmt::Write as _;
                        let _ = write!(text, "{byte:02x}");
                        text
                    })
            });
            json!({"token": token})
        }
        _ => return Err(Error::invalid(command, "unknown peer command")),
    };
    Ok(answer)
}

fn join(
    game: Game,
    ticket: &str,
    rule_set: &str,
    token: Option<PlayerToken>,
    clock: Instant,
) -> Result<Joined> {
    let ticket: Ticket = ticket.parse().map_err(drive::link_error)?;
    let identity = RuleSetIdentity(parse_hex(rule_set)?);
    game.require_rules_module()?;
    let value = (game.first)();
    let game = game.start_with_entry(
        value,
        0,
        crate::game::DEFAULT_HISTORY,
        &crate::game::restart::Entry::Match {
            headless: true,
            startup_slot: false,
        },
    )?;
    let world = MatchWorld::new(
        game,
        identity,
        Settings::default().image_limit as usize,
        Role::Replica {
            windowed_host: false,
        },
    );
    let link =
        thrum_transport::native::connect(&ticket, Profile::default()).map_err(drive::link_error)?;
    let mut replica = prediction::connect(world, link.clone(), micros(clock));
    if let Some(token) = token {
        replica = replica.with_token(token);
    }
    Ok(Joined {
        replica,
        link,
        ordered: VecDeque::new(),
    })
}

impl Joined {
    fn game(&mut self) -> &mut TestGame {
        &mut self.replica.world_mut().game
    }

    fn pump(&mut self, clock: Instant) -> Result {
        let budget = self.replica.settings().unwrap_or_default().catch_up;
        drive::advance_replica(
            &mut self.replica,
            &mut self.ordered,
            micros(clock),
            budget,
            |_| {},
        )
        .map(drop)
    }

    fn until(
        &mut self,
        clock: Instant,
        wait: Duration,
        mut done: impl FnMut(&mut Self) -> bool,
    ) -> Result {
        let deadline = Instant::now() + wait;
        loop {
            self.pump(clock)?;
            if done(self) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(Error::invalid(
                    "contract peer",
                    format!("timed out; the player is {:?}", self.replica.state()),
                ));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

fn parse_hex<const N: usize>(text: &str) -> Result<[u8; N]> {
    let invalid = || Error::invalid(text, format!("expected {} hex digits", N * 2));
    if text.len() != N * 2 {
        return Err(invalid());
    }
    let mut bytes = [0; N];
    for (byte, pair) in bytes.iter_mut().zip(text.as_bytes().chunks(2)) {
        let pair = std::str::from_utf8(pair).map_err(|_| invalid())?;
        *byte = u8::from_str_radix(pair, 16).map_err(|_| invalid())?;
    }
    Ok(bytes)
}

fn parse_token(text: &str) -> Result<PlayerToken> {
    PlayerToken::from_bytes(parse_hex(text)?).ok_or_else(|| Error::invalid(text, "an empty token"))
}

fn micros(clock: Instant) -> u64 {
    u64::try_from(clock.elapsed().as_micros()).unwrap_or(u64::MAX)
}
