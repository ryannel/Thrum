//! A match service that runs inside a test, and `TestMatch`'s Host and Join through it.

use std::sync::{Arc, Mutex};

use super::{Game, Guest, Link, Peer, Result, TestMatch, TestMatchSetup, session_error};
use crate::{
    Error, Slot, TestGame,
    game::multiplayer::{
        screen::Intent,
        service::{self, Ask, Word},
    },
};

/// A match service that runs inside a test. It keeps `MATCH-HOSTING`'s requests and
/// refusals, and starts the test match's windowless host at the first Host.
///
/// ```
/// let service = thrum::TestService::new();
/// service.refuse("busy").unwrap();
/// service.answer();
/// ```
#[derive(Clone, Default)]
pub struct TestService(Arc<Mutex<Served>>);

#[derive(Default)]
struct Served {
    mode: Mode,
    rule_set: String,
    code: Option<String>,
    drawn: u64,
    asked: u64,
}

#[derive(Clone, Copy, Default)]
enum Mode {
    #[default]
    Answers,
    Refuses(Word),
    Unreachable,
    Unreadable,
}

impl TestService {
    /// A service that answers every request.
    ///
    /// ```
    /// let _service = thrum::TestService::new();
    /// ```
    pub fn new() -> Self {
        Self::default()
    }

    /// Refuse every later request with one of the service's nine words, such as `"busy"`.
    ///
    /// # Errors
    /// The word is not one the match service refuses with.
    ///
    /// ```
    /// thrum::TestService::new().refuse("too_many_requests").unwrap();
    /// ```
    pub fn refuse(&self, word: &str) -> Result {
        let word = Word::read(word).ok_or_else(|| {
            Error::invalid(
                "test service",
                format!("{word:?} is not one of the match service's refusals"),
            )
        })?;
        self.set(Mode::Refuses(word));
        Ok(())
    }

    /// Make the service unreachable: no request gets an answer.
    ///
    /// ```
    /// thrum::TestService::new().unreachable();
    /// ```
    pub fn unreachable(&self) {
        self.set(Mode::Unreachable);
    }

    /// Answer with a page that is not the service's JSON, as a proxy's error page is.
    ///
    /// ```
    /// thrum::TestService::new().answer_unreadably();
    /// ```
    pub fn answer_unreadably(&self) {
        self.set(Mode::Unreadable);
    }

    /// Answer every later request again.
    ///
    /// ```
    /// thrum::TestService::new().answer();
    /// ```
    pub fn answer(&self) {
        self.set(Mode::Answers);
    }

    /// How many requests reached the service.
    ///
    /// ```
    /// assert_eq!(thrum::TestService::new().requests(), 0);
    /// ```
    pub fn requests(&self) -> u64 {
        self.served().asked
    }

    fn served(&self) -> std::sync::MutexGuard<'_, Served> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn set(&self, mode: Mode) {
        self.served().mode = mode;
    }

    fn open(&self, rule_set: String) {
        let mut served = self.served();
        served.rule_set = rule_set;
        served.code = None;
    }

    /// One request, as the HTTP status and body the real service would send.
    fn call(&self, asking: &service::Asking) -> Option<(u16, Vec<u8>)> {
        let mut served = self.served();
        served.asked += 1;
        let refusal = |word: Word| {
            Some((
                word.status(),
                format!("{{\"reason\":\"{}\"}}", word.word()).into_bytes(),
            ))
        };
        match served.mode {
            Mode::Unreachable => return None,
            Mode::Unreadable => {
                return Some((502, b"<html><body>Bad gateway</body></html>".to_vec()));
            }
            Mode::Refuses(word) => return refusal(word),
            Mode::Answers => {}
        }
        let body: serde_json::Value = serde_json::from_str(&asking.body).ok()?;
        let rule_set = body["rule_set"].as_str().unwrap_or_default();
        let ticket = format!("thrum1@127.0.0.1:47000@{}", "0".repeat(64));
        match &asking.ask {
            Ask::Create => {
                if served.code.is_some() {
                    return refusal(Word::Full);
                }
                if rule_set != served.rule_set {
                    // The host the service started reports another identity.
                    return refusal(Word::OtherBuild);
                }
                served.drawn += 1;
                let code = draw(served.drawn);
                served.code = Some(code.clone());
                Some((
                    200,
                    serde_json::json!({ "code": code, "ticket": ticket })
                        .to_string()
                        .into_bytes(),
                ))
            }
            Ask::Resolve(code) => {
                if served.code.as_deref() != Some(code.as_str()) {
                    return refusal(Word::NoSuchMatch);
                }
                if rule_set != served.rule_set {
                    return refusal(Word::OtherBuild);
                }
                Some((
                    200,
                    serde_json::json!({ "ticket": ticket })
                        .to_string()
                        .into_bytes(),
                ))
            }
        }
    }
}

/// A code in the service's alphabet, distinct for each draw.
fn draw(seed: u64) -> String {
    const ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
    let mut bits = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 24;
    (0..8)
        .map(|_| {
            let index = usize::try_from(bits & 31).expect("five bits");
            bits >>= 5;
            char::from(ALPHABET[index])
        })
        .collect()
}

/// A machine left at its lobby by a request that found no match.
pub(super) struct Attempt {
    machine: TestGame,
    factory: fn() -> Game,
    conditions: Link,
}

impl TestMatchSetup {
    /// Find this match through a match service that runs inside the test. The match's
    /// host has no window and is started by the service at a peer's Host.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn game() -> Game { Game::new("Room").scene(|_: &mut Scene| {}) }
    /// let _setup = TestMatch::setup(game).service(&TestService::new());
    /// ```
    pub fn service(mut self, service: &TestService) -> Self {
        self.service = Some(service.clone());
        self
    }
}

impl TestMatch {
    /// Press Host in a new machine's lobby. The game's match service starts this
    /// match and the machine joins it as its lowest seat.
    ///
    /// # Errors
    /// The match has no service, the service found no match and the machine's lobby
    /// shows why (see [`TestMatch::attempt`]), or the host refused the join.
    ///
    /// ```
    /// fn host(table: &mut thrum::TestMatch) -> thrum::Result<thrum::Peer> {
    ///     table.host_by_service(thrum::Link::default())
    /// }
    /// ```
    pub fn host_by_service(&mut self, link: Link) -> Result<Peer> {
        let factory = self.factory;
        let mut machine = self.machine(factory, Vec::new())?;
        machine.screen().click("Host")?;
        self.ask(machine, factory, link)
    }

    /// Open an invite code or link on a new machine, which asks the game's match
    /// service for its ticket and joins.
    ///
    /// # Errors
    /// As [`TestMatch::host_by_service`].
    ///
    /// ```
    /// fn join(table: &mut thrum::TestMatch, code: &str) -> thrum::Result<thrum::Peer> {
    ///     table.join_by_code(code, thrum::Link::default())
    /// }
    /// ```
    pub fn join_by_code(&mut self, code: &str, link: Link) -> Result<Peer> {
        self.join_by_code_with(self.factory, code, link)
    }

    /// Open an invite on a new machine running another description of the game, such
    /// as another build with a different rule-set identity.
    ///
    /// # Errors
    /// As [`TestMatch::host_by_service`].
    ///
    /// ```
    /// fn join(table: &mut thrum::TestMatch, other: fn() -> thrum::Game) -> thrum::Result<thrum::Peer> {
    ///     table.join_by_code_with(other, "K7QW3M9X", thrum::Link::default())
    /// }
    /// ```
    pub fn join_by_code_with(
        &mut self,
        factory: fn() -> Game,
        code: &str,
        link: Link,
    ) -> Result<Peer> {
        let mut machine = self.machine(factory, Vec::new())?;
        drop_text(&mut machine, code)?;
        self.ask(machine, factory, link)
    }

    /// Restart a peer's game: its link drops without a goodbye, the host sees it go,
    /// and the new game,
    /// holding what the old one kept in its storage, opens the same invite code.
    ///
    /// # Errors
    /// The peer found no match through the service, or the host refused it.
    ///
    /// ```
    /// fn restart(table: &mut thrum::TestMatch, peer: thrum::Peer) -> thrum::Result {
    ///     table.restart(peer)
    /// }
    /// ```
    pub fn restart(&mut self, peer: Peer) -> Result {
        let player = self.peer(peer).my_player().ok();
        self.disconnect(peer);
        // A game takes time to start again. The host has seen the link drop by then.
        let deadline = self.now.saturating_add(5_000_000);
        while let Some(player) = player
            && self.now < deadline
            && self.host().players().iter().any(|seated| seated == player)
            && !matches!(
                self.host().players().status(player),
                crate::PlayerStatus::Away { .. }
            )
        {
            self.pulse()?;
        }
        let guest = &self.peers[peer.0];
        let game = &guest.replica.world().game;
        let code = game
            .screen
            .session
            .invite
            .as_ref()
            .map(|invite| invite.code().to_owned())
            .ok_or_else(|| session_error("the peer did not find its match by code"))?;
        let mut held = game.storage.local_profile_fixtures();
        if let Ok(Some(stay)) = game.storage.slot_bytes(service::STAY_SLOT) {
            held.push((service::STAY_SLOT, stay));
        }
        let (factory, conditions) = (guest.factory, guest.conditions.clone());
        let mut machine = self.machine(factory, held)?;
        drop_text(&mut machine, &code)?;
        let guest = self.reach(machine, factory, conditions)?;
        self.peers[peer.0] = guest;
        self.hello(peer)
    }

    /// The machine whose last Host or Join found no match, at its lobby.
    ///
    /// ```
    /// fn shown(table: &mut thrum::TestMatch) -> bool {
    ///     table.attempt().is_some_and(|game| game.screen().has_text("busy"))
    /// }
    /// ```
    pub fn attempt(&mut self) -> Option<&mut TestGame> {
        self.attempt.as_mut().map(|attempt| &mut attempt.machine)
    }

    /// Press the lobby's button that asks the service again on the machine of
    /// [`TestMatch::attempt`].
    ///
    /// # Errors
    /// There is no such machine, or the request failed again.
    ///
    /// ```
    /// fn again(table: &mut thrum::TestMatch) -> thrum::Result<thrum::Peer> { table.ask_again() }
    /// ```
    pub fn ask_again(&mut self) -> Result<Peer> {
        let Attempt {
            mut machine,
            factory,
            conditions,
        } = self
            .attempt
            .take()
            .ok_or_else(|| session_error("no machine is waiting at its lobby"))?;
        let label = if matches!(machine.screen.session.last_ask, Some(Intent::Host)) {
            "Host again"
        } else {
            "Join again"
        };
        machine.screen().click(label)?;
        self.ask(machine, factory, conditions)
    }

    fn machine(
        &self,
        factory: fn() -> Game,
        held: Vec<(Slot, crate::save::SlotBytes)>,
    ) -> Result<TestGame> {
        if self.service.is_none() {
            return Err(session_error(
                "this match has no service; use TestMatch::setup(game).service(..)",
            ));
        }
        let mut setup = factory().test_setup();
        for (slot, crate::save::SlotBytes(bytes)) in held {
            setup = setup.with_save_bytes(slot, bytes);
        }
        let mut game = setup.game;
        game.description
            .fixtures
            .extend(self.shared_fixtures.iter().cloned());
        let machine = game.test()?;
        if machine.screen.session.service.is_none() {
            return Err(session_error("the game names no match service"));
        }
        Ok(machine)
    }

    fn ask(&mut self, machine: TestGame, factory: fn() -> Game, conditions: Link) -> Result<Peer> {
        let guest = self.reach(machine, factory, conditions)?;
        let peer = Peer(self.peers.len());
        self.peers.push(guest);
        self.refused = None;
        if let Err(error) = self.hello(peer) {
            self.refused = self.peers.pop();
            return Err(error);
        }
        Ok(peer)
    }

    /// Ask the service what the machine's lobby asked, and connect by its answer.
    fn reach(
        &mut self,
        mut machine: TestGame,
        factory: fn() -> Game,
        conditions: Link,
    ) -> Result<Guest> {
        let intent = machine
            .screen
            .session
            .intent
            .get_mut()
            .take()
            .ok_or_else(|| session_error("the lobby asked nothing of the service"))?;
        let asking = machine
            .service_asking(&intent)
            .ok_or_else(|| session_error("the lobby's request needs no service"))?;
        let service = self.service.as_ref().expect("checked by machine()");
        let reply = service.call(&asking);
        let Some(found) = machine.service_answered(
            &asking,
            reply
                .as_ref()
                .map(|(s, b)| (*s, b.as_slice()))
                .ok_or(service::Unanswered::Unreachable),
        ) else {
            let line = match &machine.screen.session.state {
                crate::SessionState::Closed { reason } => reason.clone(),
                _ => service::UNREADABLE.to_owned(),
            };
            self.attempt = Some(Attempt {
                machine,
                factory,
                conditions,
            });
            return Err(Error::refused(
                "T0804",
                "match service",
                line,
                "Press the lobby's button to ask again.",
            ));
        };
        self.attempt = None;
        let mut held = machine.storage.local_profile_fixtures();
        if let Ok(Some(stay)) = machine.storage.slot_bytes(service::STAY_SLOT) {
            held.push((service::STAY_SLOT, stay));
        }
        let mut guest = self.connect(factory, conditions, found.token, held)?;
        let game = &mut guest.replica.world_mut().game;
        let from = &mut machine.screen.session;
        let session = &mut game.screen.session;
        session.invite = from.invite.take();
        session.hosted = from.hosted;
        session.last_ticket = Some(found.ticket);
        session.kept_token = from.kept_token;
        Ok(guest)
    }
}

/// Hand text to the lobby as a paste or an opened link does, and let it ask.
fn drop_text(machine: &mut TestGame, text: &str) -> Result {
    *machine.screen.session.dropped_ticket.get_mut() = Some(text.to_owned());
    // Drawing the lobby takes the dropped text and asks to join by it.
    let _ = machine.screen().has_text("Lobby");
    if machine.screen.session.intent.get_mut().is_none() {
        return Err(session_error("the lobby did not take the invite"));
    }
    Ok(())
}

pub(super) fn open(service: &TestService, identity: thrum_core::sim::RuleSetIdentity) {
    service.open(service::rule_set_hex(identity));
}
