use std::cell::RefCell;

use crate::frame::{EventCursor, FrameArgument, FrameContext};

/// The connection state available to the local game screen.
///
/// ```
/// use thrum::SessionState;
/// assert!(matches!(SessionState::default(), SessionState::Alone));
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SessionState {
    /// There is no match.
    #[default]
    Alone,
    /// The local screen is hosting in its lobby.
    Hosting {
        /// Ticket to share after the carrier is ready.
        ticket: Option<String>,
        /// The invite of a match the game's match service started for this screen.
        invite: Option<super::Invite>,
        /// Number of occupied seats.
        players: usize,
    },
    /// Admission or restoration is in progress.
    Joining {
        /// Current admission step.
        progress: &'static str,
    },
    /// The local screen is playing in a match.
    Playing,
    /// The carrier or match has ended.
    Closed {
        /// Explanation suitable for a player.
        reason: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::game) enum Intent {
    Host,
    Join(String),
    Leave,
}

#[derive(Default)]
pub(crate) struct ScreenSession {
    pub(in crate::game) enabled: bool,
    pub(in crate::game) state: SessionState,
    pub(in crate::game) intent: RefCell<Option<Intent>>,
    pub(in crate::game) dropped_ticket: RefCell<Option<String>>,
    pub(in crate::game) last_ticket: Option<String>,
    /// The game's match service and the rule-set identity it is asked with.
    pub(in crate::game) service: Option<(super::service::Line, String)>,
    /// The invite of the match this screen found through the service.
    pub(in crate::game) invite: Option<super::Invite>,
    /// The service request a failed Host or Join asks again.
    pub(in crate::game) last_ask: Option<Intent>,
    /// Whether the service started this screen's match at its Host.
    pub(in crate::game) hosted: bool,
    /// The token of the stay last kept in this machine's storage.
    pub(in crate::game) kept_token: Option<[u8; 16]>,
    /// The request to the match service in flight for this screen.
    #[cfg(feature = "play")]
    pub(in crate::game) courier: Option<super::courier::Courier>,
    pub(in crate::game) ticket_copy: RefCell<Option<String>>,
    pub(in crate::game) ticket_copy_result: Option<bool>,
    #[cfg(feature = "play")]
    pub(in crate::game) home: Option<(u64, Vec<u8>)>,
}

/// Host or join a match from a frame function.
///
/// ```
/// fn lobby(mut session: thrum::Session<'_>) {
///     if session.can_host() { session.host(); }
/// }
/// ```
pub struct Session<'a>(&'a ScreenSession);

impl Session<'_> {
    pub(super) fn copy_ticket(&self, ticket: &str) {
        self.0.ticket_copy.borrow_mut().replace(ticket.to_owned());
    }

    pub(super) const fn ticket_copy_result(&self) -> Option<bool> {
        self.0.ticket_copy_result
    }

    /// The invite of the match this screen hosted or joined through the game's match service.
    ///
    /// ```
    /// fn code(session: thrum::Session<'_>) -> Option<String> {
    ///     session.invite().map(|invite| invite.code().to_owned())
    /// }
    /// ```
    pub fn invite(&self) -> Option<&super::Invite> {
        match self.state() {
            SessionState::Hosting {
                invite: Some(invite),
                ..
            } => Some(invite),
            SessionState::Hosting { .. } | SessionState::Playing => self.0.invite.as_ref(),
            _ => None,
        }
    }

    pub(super) fn has_service(&self) -> bool {
        self.0.service.is_some()
    }

    /// Read the local screen's current connection state.
    ///
    /// ```
    /// fn inspect(session: thrum::Session<'_>) { let _ = session.state(); }
    /// ```
    pub fn state(&self) -> &SessionState {
        &self.0.state
    }

    /// Whether this screen can host: a Mac opens a local listen host, and any
    /// target asks the game's match service when the game names one.
    ///
    /// ```
    /// fn check(session: thrum::Session<'_>) -> bool { session.can_host() }
    /// ```
    pub fn can_host(&self) -> bool {
        (cfg!(target_os = "macos") || self.0.service.is_some())
            && self.0.enabled
            && *self.state() == SessionState::Alone
    }

    /// Ask the platform to open the match.
    ///
    /// ```
    /// fn start(mut session: thrum::Session<'_>) { session.host(); }
    /// ```
    pub fn host(&mut self) {
        if self.can_host() {
            self.0.intent.borrow_mut().get_or_insert(Intent::Host);
        }
    }

    /// Ask to join using the complete ticket shared by a host, or an invite code or
    /// invite link when the game names a match service.
    ///
    /// ```
    /// fn connect(mut session: thrum::Session<'_>, ticket: &str) { session.join(ticket); }
    /// ```
    pub fn join(&mut self, ticket: impl Into<String>) {
        if self.can_join() {
            self.0
                .intent
                .borrow_mut()
                .get_or_insert_with(|| Intent::Join(ticket.into()));
        }
    }

    pub(super) fn can_join(&self) -> bool {
        self.0.enabled
            && matches!(
                self.state(),
                SessionState::Alone | SessionState::Closed { .. }
            )
    }

    /// Leave the current match and return to solo play.
    ///
    /// ```
    /// fn back(mut session: thrum::Session<'_>) { session.leave(); }
    /// ```
    pub fn leave(&mut self) {
        if self.0.enabled {
            self.0.intent.borrow_mut().get_or_insert(Intent::Leave);
        }
    }

    /// Take a ticket handed to this screen by the platform.
    ///
    /// ```
    /// fn receive(mut session: thrum::Session<'_>) {
    ///     if let Some(ticket) = session.dropped_ticket() { session.join(ticket); }
    /// }
    /// ```
    pub fn dropped_ticket(&mut self) -> Option<String> {
        self.0.dropped_ticket.borrow_mut().take()
    }

    pub(super) fn retry(&mut self) {
        match self.0.last_ask.clone() {
            Some(Intent::Host) if self.0.enabled => {
                self.0.intent.borrow_mut().get_or_insert(Intent::Host);
            }
            Some(Intent::Join(text)) => self.join(text),
            _ => {
                if let Some(ticket) = &self.0.last_ticket {
                    self.join(ticket.clone());
                }
            }
        }
    }

    /// The label of the lobby's button that asks again.
    pub(super) fn retry_label(&self) -> Option<&'static str> {
        match self.0.last_ask {
            Some(Intent::Host) => Some("Host again"),
            Some(Intent::Join(_)) => Some("Join again"),
            _ => self.0.last_ticket.is_some().then_some("Try again"),
        }
    }
}

impl FrameArgument for Session<'_> {
    type Scratch = ();
    type Item<'a> = Session<'a>;

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> crate::Result<Session<'a>> {
        Ok(Session(context.session))
    }
}
