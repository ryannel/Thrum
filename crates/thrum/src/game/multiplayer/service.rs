//! The game's side of `MATCH-HOSTING`'s match service: what a lobby asks, how an
//! answer is read, the lobby's line for every outcome, invites and the kept stay.

use thrum_core::sim::RuleSetIdentity;
use thrum_network::session::PlayerToken;

/// The characters of an invite code, as the match service draws them.
const ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

/// The words the lobby shows for a match of another build of the game.
pub(crate) const BUILD_MISMATCH: &str =
    "This match runs a different version of the game. Update to the host's version to join.";

/// The words the lobby shows for a match that speaks another network protocol.
pub(crate) const PROTOCOL_MISMATCH: &str =
    "This match uses a different network protocol. Update the game to join.";

const TOO_LARGE: &str =
    "The game could not ask the match service (too_large). Update the game, or tell its makers.";
const NOT_UNDERSTOOD: &str = "The game could not ask the match service (not_understood). Update the game, or tell its makers.";

/// Whether asking again can change a closed lobby's outcome: not for another build of the game,
/// nor for a request the service cannot read, which this build will send again unchanged.
pub(crate) fn retry_helps(reason: &str) -> bool {
    ![
        BUILD_MISMATCH,
        PROTOCOL_MISMATCH,
        TOO_LARGE,
        NOT_UNDERSTOOD,
        UNTRUSTED,
    ]
    .contains(&reason)
}

/// The lobby's line for a request with no readable answer.
pub(crate) const UNREADABLE: &str = "The match service could not be reached. Try again shortly.";
pub(crate) const UNTRUSTED: &str =
    "This device does not trust the match service's certificate. Tell the game's makers.";

/// A match found through a match service: its code and the link that opens it.
///
/// ```
/// fn share(invite: &thrum::Invite) -> String {
///     invite.link().unwrap_or(invite.code()).to_owned()
/// }
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invite {
    code: String,
    link: Option<String>,
}

impl Invite {
    pub(crate) fn new(code: &str, page: Option<&str>) -> Self {
        Self {
            code: code.to_owned(),
            link: page.map(|page| format!("{page}#{code}")),
        }
    }

    /// The eight-character invite code.
    ///
    /// ```
    /// fn read(invite: &thrum::Invite) -> &str { invite.code() }
    /// ```
    pub fn code(&self) -> &str {
        &self.code
    }

    /// The game's page address with the code as its fragment, or `None` where the
    /// game names no page.
    ///
    /// ```
    /// fn read(invite: &thrum::Invite) -> Option<&str> { invite.link() }
    /// ```
    pub fn link(&self) -> Option<&str> {
        self.link.as_deref()
    }

    /// What the lobby's copy button copies: the link, or the code without a page.
    pub(crate) fn shared(&self) -> &str {
        self.link().unwrap_or(&self.code)
    }
}

/// The game's line naming a match service and its web page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Line {
    pub(crate) service: String,
    pub(crate) page: Option<String>,
}

impl Line {
    pub(crate) fn invite(&self, code: &str) -> Invite {
        Invite::new(code, self.page.as_deref())
    }
}

/// Check an address given to `Multiplayer::service` or `Multiplayer::page`.
pub(crate) fn check_address(what: &str, address: &str, page: bool) -> Result<(), String> {
    let rest = address
        .strip_prefix("https://")
        .or_else(|| address.strip_prefix("http://"))
        .ok_or_else(|| {
            format!(
                "{what} address {address:?} must be absolute, starting with https:// or http://"
            )
        })?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if host.is_empty() || host.contains(char::is_whitespace) {
        return Err(format!("{what} address {address:?} must name a host"));
    }
    if address.chars().any(char::is_whitespace) {
        return Err(format!(
            "{what} address {address:?} must not contain spaces"
        ));
    }
    if page && address.contains('#') {
        return Err(format!(
            "{what} address {address:?} must not carry a fragment; the invite code is added as one"
        ));
    }
    Ok(())
}

/// Read an invite code from typed or pasted text, or from an invite link.
pub(crate) fn code_in(text: &str) -> Option<String> {
    let text = text.trim();
    let text = text.rsplit_once('#').map_or(text, |(_, fragment)| fragment);
    let mut code = String::with_capacity(8);
    for byte in text.bytes().filter(|byte| !matches!(byte, b'-' | b' ')) {
        let byte = byte.to_ascii_uppercase();
        if !ALPHABET.contains(&byte) || code.len() == 8 {
            return None;
        }
        code.push(char::from(byte));
    }
    (code.len() == 8).then_some(code)
}

/// The identity a service compares, as 64 lowercase hexadecimal digits.
pub(in crate::game) fn rule_set_hex(identity: RuleSetIdentity) -> String {
    hex(&identity.0)
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}

/// A request to the match service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Ask {
    Create,
    Resolve(String),
}

impl Ask {
    pub(crate) const fn path(&self) -> &'static str {
        match self {
            Self::Create => "/create",
            Self::Resolve(_) => "/resolve",
        }
    }

    pub(crate) fn body(&self, rule_set: &str) -> String {
        match self {
            Self::Create => serde_json::json!({ "rule_set": rule_set }).to_string(),
            Self::Resolve(code) => {
                serde_json::json!({ "code": code, "rule_set": rule_set }).to_string()
            }
        }
    }
}

/// One of the nine words the match service refuses with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Word {
    Full,
    TooManyRequests,
    HostDidNotStart,
    OtherBuild,
    NoSuchMatch,
    TooLarge,
    TooSlow,
    NotUnderstood,
    Busy,
}

impl Word {
    pub(crate) const ALL: [Self; 9] = [
        Self::Full,
        Self::TooManyRequests,
        Self::HostDidNotStart,
        Self::OtherBuild,
        Self::NoSuchMatch,
        Self::TooLarge,
        Self::TooSlow,
        Self::NotUnderstood,
        Self::Busy,
    ];

    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::TooManyRequests => "too_many_requests",
            Self::HostDidNotStart => "host_did_not_start",
            Self::OtherBuild => "other_build",
            Self::NoSuchMatch => "no_such_match",
            Self::TooLarge => "too_large",
            Self::TooSlow => "too_slow",
            Self::NotUnderstood => "not_understood",
            Self::Busy => "busy",
        }
    }

    pub(crate) fn read(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|known| known.word() == word)
    }

    /// The HTTP status the service sends with this word.
    pub(crate) const fn status(self) -> u16 {
        match self {
            Self::Full | Self::HostDidNotStart | Self::Busy => 503,
            Self::TooManyRequests => 429,
            Self::OtherBuild => 409,
            Self::NoSuchMatch => 404,
            Self::TooLarge => 413,
            Self::TooSlow => 408,
            Self::NotUnderstood => 400,
        }
    }

    /// The standard lobby's line for this refusal.
    pub(crate) const fn line(self) -> &'static str {
        match self {
            Self::Full => "The match service has no room for another match. Try again later.",
            Self::TooManyRequests => {
                "Too many requests reached the match service. Try again shortly."
            }
            Self::HostDidNotStart => {
                "The match service could not start a match. Try again shortly."
            }
            Self::OtherBuild => BUILD_MISMATCH,
            Self::NoSuchMatch => "No match has that code. Check the code and try again.",
            Self::TooLarge => TOO_LARGE,
            Self::TooSlow => {
                "The request was too slow to reach the match service. Try again shortly."
            }
            Self::NotUnderstood => NOT_UNDERSTOOD,
            Self::Busy => "The match service is busy. Try again shortly.",
        }
    }
}

/// Why a request to the service came back with nothing to read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unanswered {
    /// No connection, no answer in time, or an answer cut short.
    Unreachable,
    /// The `https` service showed a certificate this device does not trust.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(dead_code, reason = "a browser's fetch does not say why it failed")
    )]
    Untrusted,
}

/// What a request to the service came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Created { code: String, ticket: String },
    Resolved { ticket: String },
    Refused(Word),
    Unreadable,
    Untrusted,
}

impl Answer {
    /// Read what came back, or why nothing did.
    pub(crate) fn read(ask: &Ask, reply: Result<(u16, &[u8]), Unanswered>) -> Self {
        let (status, body) = match reply {
            Ok(reply) => reply,
            Err(Unanswered::Unreachable) => return Self::Unreadable,
            Err(Unanswered::Untrusted) => return Self::Untrusted,
        };
        let Ok(serde_json::Value::Object(fields)) = serde_json::from_slice(body) else {
            return Self::Unreadable;
        };
        let text = |name: &str| fields.get(name).and_then(serde_json::Value::as_str);
        if status != 200 {
            return text("reason")
                .and_then(Word::read)
                .filter(|word| word.status() == status)
                .map_or(Self::Unreadable, Self::Refused);
        }
        let ticket =
            text("ticket").filter(|ticket| ticket.parse::<thrum_transport::Ticket>().is_ok());
        match (ask, ticket) {
            (Ask::Create, Some(ticket)) => text("code")
                .and_then(code_in)
                .filter(|code| text("code") == Some(code.as_str()))
                .map_or(Self::Unreadable, |code| Self::Created {
                    code,
                    ticket: ticket.to_owned(),
                }),
            (Ask::Resolve(_), Some(ticket)) => Self::Resolved {
                ticket: ticket.to_owned(),
            },
            _ => Self::Unreadable,
        }
    }

    pub(crate) fn line(&self) -> Option<&'static str> {
        match self {
            Self::Refused(word) => Some(word.line()),
            Self::Unreadable => Some(UNREADABLE),
            Self::Untrusted => Some(UNTRUSTED),
            Self::Created { .. } | Self::Resolved { .. } => None,
        }
    }
}

/// The stay this machine last held in a match found by code, kept in its storage so
/// a reloaded page or a restarted game returns to its seat within the grace.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Stay {
    pub(crate) code: String,
    pub(crate) ticket: String,
    pub(crate) token: PlayerToken,
}

impl std::fmt::Debug for Stay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The token lets its holder take the seat, so it is never printed.
        f.debug_struct("Stay")
            .field("code", &self.code)
            .finish_non_exhaustive()
    }
}

pub(crate) const STAY_SLOT: crate::Slot = crate::Slot::new("thrum-match-stay");

impl Stay {
    pub(crate) fn encode(&self) -> Vec<u8> {
        serde_json::json!({
            "code": self.code,
            "ticket": self.ticket,
            "token": hex(&self.token.to_bytes()),
        })
        .to_string()
        .into_bytes()
    }

    pub(crate) fn decode(bytes: &[u8]) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
        let hex = value.get("token")?.as_str()?;
        if hex.len() != 32 {
            return None;
        }
        let mut token = [0; 16];
        for (index, byte) in token.iter_mut().enumerate() {
            *byte = u8::from_str_radix(hex.get(index * 2..index * 2 + 2)?, 16).ok()?;
        }
        Some(Self {
            code: value.get("code")?.as_str()?.to_owned(),
            ticket: value.get("ticket")?.as_str()?.to_owned(),
            token: PlayerToken::from_bytes(token)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_read_from_text_and_links() {
        assert_eq!(code_in("k7qw-3m9x").as_deref(), Some("K7QW3M9X"));
        assert_eq!(
            code_in("https://play.example.org/games/swarm/#K7QW3M9X").as_deref(),
            Some("K7QW3M9X")
        );
        assert_eq!(code_in("K7QW3M9"), None);
        assert_eq!(code_in("K7QW3M9X2"), None);
        assert_eq!(code_in("serve/thrum1@127.0.0.1:4000@aa"), None);
        assert_eq!(code_in("K7QW3M90"), None, "0 is not in the alphabet");
    }

    #[test]
    fn links_keep_the_page_path_and_none_without_a_page() {
        let line = Line {
            service: "https://matches.example.org".into(),
            page: Some("https://play.example.org/games/swarm/".into()),
        };
        let invite = line.invite("K7QW3M9X");
        assert_eq!(
            invite.link(),
            Some("https://play.example.org/games/swarm/#K7QW3M9X")
        );
        assert_eq!(invite.shared(), invite.link().unwrap());
        let bare = Line { page: None, ..line }.invite("K7QW3M9X");
        assert_eq!(bare.link(), None);
        assert_eq!(bare.shared(), "K7QW3M9X");
    }

    #[test]
    fn addresses_must_be_absolute_and_pages_carry_no_fragment() {
        assert!(check_address("service", "https://matches.example.org", false).is_ok());
        assert!(check_address("page", "http://127.0.0.1:8080/games/a/", true).is_ok());
        assert!(check_address("service", "matches.example.org", false).is_err());
        assert!(check_address("page", "/games/swarm/", true).is_err());
        assert!(check_address("page", "https:///x", true).is_err());
        let error = check_address("page", "https://play.example.org/#lobby", true).unwrap_err();
        assert!(error.contains("fragment"), "{error}");
    }

    #[test]
    fn every_word_reads_with_its_status_and_has_its_own_line() {
        let mut lines = std::collections::BTreeSet::new();
        for word in Word::ALL {
            let body = format!("{{\"reason\":\"{}\"}}", word.word());
            let answer = Answer::read(&Ask::Create, Ok((word.status(), body.as_bytes())));
            assert_eq!(answer, Answer::Refused(word));
            assert!(lines.insert(word.line()), "{word:?} shares a line");
        }
        assert!(!lines.contains(UNREADABLE));
        for (status, body) in [
            (200, &b"<html>proxy error</html>"[..]),
            (503, b"{\"reason\":\"melted\"}"),
            (404, b"{\"reason\":\"busy\"}"),
            (200, b"{\"code\":\"K7QW3M9X\"}"),
        ] {
            assert_eq!(
                Answer::read(&Ask::Create, Ok((status, body))),
                Answer::Unreadable
            );
        }
        assert_eq!(
            Answer::read(&Ask::Create, Err(Unanswered::Unreachable)),
            Answer::Unreadable
        );
        assert_eq!(
            Answer::read(&Ask::Create, Err(Unanswered::Untrusted)).line(),
            Some(UNTRUSTED)
        );
        assert!(!retry_helps(UNTRUSTED));
    }

    #[test]
    fn a_stay_survives_its_bytes() {
        let stay = Stay {
            code: "K7QW3M9X".into(),
            ticket: "thrum1@127.0.0.1:4000@x".into(),
            token: PlayerToken::from_bytes([7; 16]).unwrap(),
        };
        assert_eq!(Stay::decode(&stay.encode()), Some(stay));
        assert_eq!(Stay::decode(b"{}"), None);
    }
}

/// A Host or Join the screen asked of the match service, waiting for its answer.
#[derive(Clone, Debug)]
pub(crate) struct Asking {
    pub(crate) ask: Ask,
    pub(crate) url: String,
    pub(crate) body: String,
}

/// A match the service found, to join by its ticket.
pub(crate) struct Found {
    /// The full ticket the lobby joins by, as `serve/thrum1@...`.
    pub(crate) ticket: String,
    /// The kept stay's token, when this machine held a seat in the match.
    pub(crate) token: Option<PlayerToken>,
}

impl crate::TestGame {
    /// The service request a screen's Host or Join needs. `None` leaves the intent
    /// to the platform: a game with no service, a ticket, or text that is no code.
    pub(in crate::game) fn service_asking(
        &mut self,
        intent: &super::screen::Intent,
    ) -> Option<Asking> {
        use super::screen::Intent;
        let (line, rule_set) = self.screen.session.service.as_ref()?;
        let ask = match intent {
            Intent::Host => Ask::Create,
            Intent::Join(text) => Ask::Resolve(code_in(text)?),
            Intent::Leave => return None,
        };
        let asking = Asking {
            url: format!("{}{}", line.service, ask.path()),
            body: ask.body(rule_set),
            ask,
        };
        let session = &mut self.screen.session;
        session.last_ask = Some(intent.clone());
        session.last_ticket = None;
        session.invite = None;
        session.hosted = false;
        session.state = super::SessionState::Joining {
            progress: "Asking the match service…",
        };
        Some(asking)
    }

    /// Read the service's reply. A match found is returned to join; anything else
    /// leaves the lobby showing its line, with the press that asks again.
    pub(in crate::game) fn service_answered(
        &mut self,
        asking: &Asking,
        reply: Result<(u16, &[u8]), Unanswered>,
    ) -> Option<Found> {
        let answer = Answer::read(&asking.ask, reply);
        let (code, ticket, hosted) = match (answer, &asking.ask) {
            (Answer::Created { code, ticket }, Ask::Create) => (code, ticket, true),
            (Answer::Resolved { ticket }, Ask::Resolve(code)) => (code.clone(), ticket, false),
            (answer, _) => {
                let line = answer.line().unwrap_or(UNREADABLE);
                self.screen.session.state = super::SessionState::Closed {
                    reason: line.into(),
                };
                return None;
            }
        };
        let (line, _) = self.screen.session.service.as_ref()?;
        let invite = line.invite(&code);
        let token = self
            .kept_stay()
            .filter(|stay| stay.code == code)
            .map(|stay| stay.token);
        let session = &mut self.screen.session;
        session.invite = Some(invite);
        session.hosted = hosted;
        session.last_ask = None;
        Some(Found {
            ticket: format!("serve/{ticket}"),
            token,
        })
    }

    /// The stay this machine last kept in its storage.
    pub(in crate::game) fn kept_stay(&self) -> Option<Stay> {
        self.storage
            .slot_bytes(STAY_SLOT)
            .ok()
            .flatten()
            .and_then(|bytes| Stay::decode(&bytes.0))
    }

    /// Keep the token of a stay in a match found by code, once it is issued.
    pub(in crate::game) fn keep_stay(&mut self, token: Option<PlayerToken>) {
        let session = &self.screen.session;
        let (Some(token), Some(invite), Some(ticket)) =
            (token, &session.invite, &session.last_ticket)
        else {
            return;
        };
        if session.kept_token == Some(token.to_bytes()) {
            return;
        }
        let stay = Stay {
            code: invite.code().to_owned(),
            ticket: ticket.clone(),
            token,
        };
        self.storage.keep_bytes(STAY_SLOT, stay.encode());
        self.screen.session.kept_token = Some(token.to_bytes());
    }
}
