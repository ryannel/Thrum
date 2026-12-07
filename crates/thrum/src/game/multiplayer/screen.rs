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
    #[cfg(all(feature = "play", target_os = "macos"))]
    pub(in crate::game) ticket_copy: RefCell<Option<String>>,
    #[cfg(all(feature = "play", target_os = "macos"))]
    pub(in crate::game) ticket_copy_result: Option<bool>,
    #[cfg(feature = "play")]
    pub(in crate::game) identity: Option<thrum_core::sim::RuleSetIdentity>,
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
    #[cfg(all(feature = "play", target_os = "macos"))]
    pub(super) fn copy_ticket(&self, ticket: &str) {
        self.0.ticket_copy.borrow_mut().replace(ticket.to_owned());
    }

    #[cfg(all(feature = "play", target_os = "macos"))]
    pub(super) const fn ticket_copy_result(&self) -> Option<bool> {
        self.0.ticket_copy_result
    }

    /// Read the local screen's current connection state.
    ///
    /// ```
    /// fn inspect(session: thrum::Session<'_>) { let _ = session.state(); }
    /// ```
    pub fn state(&self) -> &SessionState {
        &self.0.state
    }

    /// Whether this screen can open a local listen host.
    ///
    /// ```
    /// fn check(session: thrum::Session<'_>) -> bool { session.can_host() }
    /// ```
    pub fn can_host(&self) -> bool {
        cfg!(target_os = "macos") && self.0.enabled && *self.state() == SessionState::Alone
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

    /// Ask to join using the complete ticket shared by a host.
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
        if let Some(ticket) = &self.0.last_ticket {
            self.join(ticket.clone());
        }
    }

    pub(super) fn can_retry(&self) -> bool {
        self.0.last_ticket.is_some()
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
