//! Caller-clocked deterministic matches over the message link.

mod client;
mod clock;
mod host;
mod prediction;
mod wire;

pub use client::{Client, ClientState, Controls};
pub use clock::{Playout, Skip, Stall};
pub use host::{Host, HostState, PeerDisconnect, PeerStream};
pub use prediction::{
    ControllerInput, ControllerView, Correction, CorrectionCause, NoPrediction,
    PredictedController, PredictionEvent,
};

use thrum_core::{
    ActorId, Origin, PeerId,
    profile::StateBytes,
    sim::{ControlBinding, InputFrame, RuleSetIdentity},
};

/// Number of player slots.
pub const SLOTS: usize = 16;
/// Application protocol negotiated inside the stable transport envelope.
pub const PROTOCOL: u16 = 5;

/// Bounds and pacing sent by the authority in its welcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Tick period in microseconds.
    pub tick_us: u32,
    /// Digest cadence in committed ticks.
    pub digest_interval: u16,
    /// Maximum authoring horizon in ticks.
    pub staging: u16,
    /// Maximum retained sets, on either side of the stream.
    pub backlog: u16,
    /// Backlog above which a playing client skips.
    pub behind: u16,
    /// Maximum ticks committed in one advance.
    pub catch_up: u8,
    /// Catch-up playout rate in thousandths of normal speed.
    pub playout_catch_up: u16,
    /// Slow-down playout rate in thousandths of normal speed.
    pub playout_slow_down: u16,
    /// Number of recent timed frames to repeat.
    pub repeats: u8,
    /// Maximum baseline image bytes.
    pub image_limit: u32,
    /// Negotiation and terminal response deadline in milliseconds.
    pub response_ms: u32,
    /// Baseline and catch-up deadline in milliseconds.
    pub join_ms: u32,
    /// Host ticks allowed above the playing backlog threshold.
    pub catch_up_deadline: u16,
    /// Ticks without a fresh timed frame before axes become neutral.
    pub held_expiry: u16,
    /// Ticks without a fresh timed frame before the link is closed.
    pub absence: u16,
    /// Ticks an away slot remains reserved for its token.
    pub grace: u16,
    /// Maximum repairs on one connection before `steady` ticks pass without one.
    pub repairs: u8,
    /// Ticks without a repair after which the earlier ones no longer count.
    pub steady: u16,
    /// Maximum admitted, uncommitted commands per peer.
    pub command_cap: u16,
    /// Maximum simultaneous transport connections, including pending handshakes.
    pub link_cap: u8,
    /// Number of digest endpoints retained for diagnosis.
    pub digest_history: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self::at(16_667)
    }
}

impl Settings {
    /// The usual settings for this tick period. Every bound counted in ticks lasts as long at one rate as at
    /// another, so the same link and the same pause are judged alike in every game.
    pub fn at(tick_us: u32) -> Self {
        let ticks = |ms: u32| {
            let period = u64::from(tick_us.max(1));
            u16::try_from((u64::from(ms) * 1_000 + period / 2) / period).unwrap_or(u16::MAX)
        };
        Self {
            tick_us,
            digest_interval: ticks(500).max(1),
            staging: ticks(2_000),
            backlog: ticks(60_000),
            behind: ticks(500),
            // A slow machine still catches up by several ticks for each picture it draws.
            catch_up: u8::try_from(ticks(133)).unwrap_or(u8::MAX).clamp(8, 32),
            playout_catch_up: 1_100,
            playout_slow_down: 850,
            repeats: 2,
            image_limit: 4 * 1024 * 1024,
            response_ms: 4_000,
            join_ms: 60_000,
            catch_up_deadline: ticks(10_000),
            held_expiry: ticks(500),
            absence: ticks(10_000),
            grace: ticks(30_000),
            repairs: 3,
            steady: ticks(60_000),
            command_cap: 256,
            link_cap: 32,
            digest_history: 128,
        }
    }

    /// The longest unconfirmed span of a predicted controller, in ticks: 64 at 60 ticks a second.
    pub fn prediction_ticks(self) -> usize {
        usize::try_from(1_066_688 / self.tick_us.max(1))
            .unwrap_or(usize::MAX)
            .max(1)
    }

    fn input_burst(self) -> u64 {
        u64::from(self.repeats) * 2 + u64::from(self.behind)
    }

    /// Whether a host accepts these settings.
    pub fn valid(self) -> bool {
        (1_000..=100_000).contains(&self.tick_us)
            && (1..=600).contains(&self.digest_interval)
            && (5..=2_000).contains(&self.staging)
            && self.backlog > self.behind
            && self.backlog <= 60_000
            && self.behind >= 4
            && (2..=32).contains(&self.catch_up)
            && self.playout_catch_up >= 1_000
            && (1..=1_000).contains(&self.playout_slow_down)
            && (1..=8).contains(&self.repeats)
            && (1..=32 * 1024 * 1024).contains(&self.image_limit)
            && (1..=60_000).contains(&self.response_ms)
            && (self.response_ms..=120_000).contains(&self.join_ms)
            && self.catch_up_deadline > 0
            && self.held_expiry > 0
            && self.absence > self.held_expiry
            && self.grace > 0
            && self.repairs > 0
            && self.steady > 0
            && (1..=1024).contains(&self.command_cap)
            && (1..=32).contains(&self.link_cap)
            && (1..=512).contains(&self.digest_history)
    }
}

/// Rejoin credential issued by the authority. An absent token uses the zero wire value.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PlayerToken(pub(crate) [u8; 16]);

impl PlayerToken {
    /// Restore a previously saved rejoin credential. All zeroes represent no token.
    pub const fn from_bytes(bytes: [u8; 16]) -> Option<Self> {
        if u128::from_le_bytes(bytes) == 0 {
            None
        } else {
            Some(Self(bytes))
        }
    }

    /// Save this rejoin credential for use by a future connection.
    pub const fn to_bytes(self) -> [u8; 16] {
        self.0
    }
}

/// Roster transitions committed together with the slot frames at one tick.
/// Each mask uses one bit per player slot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RosterEvents {
    /// A new player enters the match.
    pub joined: u16,
    /// A player's link was lost and its controls become neutral.
    pub away: u16,
    /// The same player returns to its slot.
    pub back: u16,
    /// A slot's character leaves the match.
    pub left: u16,
}

/// Current committed or baseline roster, by slot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Roster {
    /// Slots with a character in the world.
    pub occupied: u16,
    /// Occupied slots whose players are away.
    pub away: u16,
}

impl Roster {
    fn apply(&mut self, events: RosterEvents) {
        self.occupied = (self.occupied | events.joined) & !events.left;
        self.away = (self.away | events.away) & !(events.back | events.left);
    }
}

/// Component or resource diagnostic at a committed endpoint.
pub type DigestPart = (u128, u64);

/// A replica's report and the authority comparison retained for diagnosis.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Divergence {
    /// Transport link identifier.
    pub link: u64,
    /// Player slot on that link.
    pub slot: usize,
    /// Endpoint the client refused or found unequal.
    pub tick: u64,
    /// Authority digest, when still retained.
    pub expected: Option<u64>,
    /// Replica digest. Absent when the replica could not step.
    pub actual: Option<u64>,
    /// Component or resource identifiers with different partial digests.
    pub parts: Vec<u128>,
}

/// Why a session closed its link: the code the other end reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Close {
    /// A message broke the session's rules.
    Protocol = 1,
    /// The exchange is complete: the client has read its refusal or reached the final tick.
    Complete = 2,
    /// The other end did not answer within its deadline.
    Silent = 3,
    /// No baseline or reliable delivery progress by its deadline.
    Synchronization = 4,
    /// Playing backlog exceeded the catch-up deadline.
    UnableToKeepUp = 5,
    /// No new authored timed input by the absence limit.
    Absent = 6,
    /// The connection needed more repairs in a row than it may.
    RepairLimit = 7,
    /// The host ended the match.
    Ended = 8,
    /// The player left, so nobody comes back for the seat.
    Left = 9,
    /// The host serves as many links as it may.
    Full = 10,
    /// The same player came back on a newer link.
    Replaced = 11,
}

impl Close {
    /// The reason a link's close code stands for.
    pub const fn from_code(code: u32) -> Option<Self> {
        Some(match code {
            1 => Self::Protocol,
            2 => Self::Complete,
            3 => Self::Silent,
            4 => Self::Synchronization,
            5 => Self::UnableToKeepUp,
            6 => Self::Absent,
            7 => Self::RepairLimit,
            8 => Self::Ended,
            9 => Self::Left,
            10 => Self::Full,
            11 => Self::Replaced,
            _ => return None,
        })
    }
}

/// What a client plays ahead of the host, and what it goes by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayedAhead {
    /// All of the world, or only what its [`PredictedController`] runs.
    pub world: bool,
    /// Ticks from the last one the host confirmed to the one this player's newest input is for.
    pub ticks: u64,
    /// What one tick of this world costs here, in microseconds. `None` for one that cannot be taken back.
    pub tick_cost: Option<f64>,
    /// The most that a set may cost, in microseconds, that says something else than was guessed: its tick
    /// and every guess after it.
    pub allowance: f64,
}

/// Rule-owned world. All ticks come through the same host and replica boundary.
pub trait World {
    /// An action from the game's registered wire schema.
    type Action: Clone + PartialEq;
    /// Local authority or replica failure.
    type Error;

    /// Tick at the committed endpoint.
    fn tick(&self) -> u64;
    /// Configured deterministic rule-set identity.
    fn identity(&self) -> RuleSetIdentity;
    /// Commit one tick, atomically on error. Slot frames carry held axes even
    /// when the player supplied no timed frame. Events apply at this same tick.
    ///
    /// # Errors
    /// The world refused the candidate without committing it.
    fn step(
        &mut self,
        frames: &[InputFrame<Self::Action>; SLOTS],
        events: RosterEvents,
    ) -> Result<(), Self::Error>;
    /// What stepping one tick costs this machine, in microseconds, for a world that can take its last ticks
    /// back. A client plays such a world ahead of the host while that is cheap. `None` for any other.
    fn step_cost(&self) -> Option<f64> {
        None
    }
    /// Step once on a guess of what the host will admit. The same frames must give the same world as
    /// [`step`](Self::step) gives, and what a rule asks of the machine must wait: the tick is taken back,
    /// or [kept](Self::keep).
    ///
    /// # Errors
    /// The world refused the candidate without committing it.
    fn guess(&mut self, frames: &[InputFrame<Self::Action>; SLOTS]) -> Result<(), Self::Error> {
        self.step(frames, RosterEvents::default())
    }
    /// Whether a player who goes on as they were does this again at every tick: the state of a hand, and not
    /// something done once. A frame that repeats the last such action must step the world as one with no action does.
    fn goes_on(_action: &Self::Action) -> bool {
        false
    }
    /// Take back the latest ticks, every one a guess.
    ///
    /// # Errors
    /// The world cannot go back that far, and stands where it did.
    ///
    /// # Panics
    /// Never for a world with no [`step_cost`](Self::step_cost), which is not asked to.
    fn take_back(&mut self, ticks: u64) -> Result<(), Self::Error> {
        unreachable!("a world with a step cost takes back its {ticks} guesses")
    }
    /// The host admitted just what the oldest guess was made from. Return true to count it as committed, or
    /// false to have it taken back and stepped.
    fn keep(&mut self, _tick: u64) -> bool {
        false
    }
    /// Current world digest.
    fn digest(&self) -> u64;
    /// Sample the digest and optional partials together at this endpoint.
    fn digest_with_parts(&self, _partial: &mut dyn FnMut(DigestPart)) -> u64 {
        self.digest()
    }
    /// Write the current committed world image into the match's bounded storage.
    ///
    /// # Errors
    /// The authority world was not encodable.
    fn image(&self, destination: &mut StateBytes) -> Result<(), Self::Error>;
    /// Install an image atomically, checking the expected tick before publication.
    ///
    /// # Errors
    /// The image was incompatible, invalid, or belonged to a different tick.
    fn restore(&mut self, tick: u64, image: &[u8]) -> Result<(), Self::Error>;
    /// Observe the authority's pre-tick barrier for instrumentation.
    fn barrier(&mut self, _tick: u64) {}
    /// Observe the last send attempt of a tick whose set entered a link.
    fn set_offered(&mut self, _tick: u64) {}
}

/// Final authority reason sent after all earlier sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum EndReason {
    /// The runtime refused the authority step.
    AuthorityStep = 1,
    /// The host deliberately ended the match.
    Stopped = 2,
}

/// Negotiation refusal suitable for presentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Refusal {
    /// Protocol differs.
    Protocol = 1,
    /// Rule-set identity differs.
    RuleSet = 2,
    /// Every seat is taken or kept, or the host serves as many links as it may.
    Full = 3,
    /// The match has ended.
    Ended = 4,
}

impl Refusal {
    const fn from_byte(byte: u8) -> Option<Self> {
        Some(match byte {
            1 => Self::Protocol,
            2 => Self::RuleSet,
            3 => Self::Full,
            4 => Self::Ended,
            _ => return None,
        })
    }
}

/// Identity of an authored input, scoped to a connection and lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// Timed frame sequence.
    Frame(u64),
    /// Ordered command sequence.
    Command(u64),
}

/// Result learned from a committed set or a terminal message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disposition {
    /// Included in this committed authority tick.
    Committed(u64),
    /// The authority held this frame's target tick or committed another frame.
    Refused,
    /// The authority ended the match before including this input.
    NotCommitted,
    /// The link closed or resynchronized before the result was observed.
    Uncertain,
}

/// One resolved local input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResultEvent {
    /// Authored input.
    pub input: Input,
    /// Authority disposition.
    pub disposition: Disposition,
}

/// Invalid session settings or local input backpressure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionError {
    /// Match bounds are invalid.
    Settings,
    /// Connection, pending input, or result storage is full.
    Full,
    /// Input cannot be encoded in its declared schema and lane.
    Input,
    /// The session no longer accepts input or connections.
    Closed,
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Settings => "the match's settings cannot work together",
            Self::Full => "the match has no room for more",
            Self::Input => "the input does not fit its message",
            Self::Closed => "the match has ended",
        })
    }
}

impl std::error::Error for SessionError {}

fn binding(slot: usize, epoch: u64) -> ControlBinding {
    let slot = slot as u64;
    ControlBinding {
        peer: PeerId(slot),
        actor: ActorId(slot),
        connection_epoch: epoch,
    }
}

fn frame<A>(slot: usize, epoch: u64, seq: u64, tick: u64, axes: [f32; 3]) -> InputFrame<A> {
    let owner = binding(slot, epoch);
    InputFrame::new(
        Origin {
            peer: owner.peer,
            connection_epoch: epoch,
            sequence: seq,
        },
        owner.actor,
        tick,
        axes,
    )
}

const MAX_PENDING: usize = 8_192;
const CHUNK: usize = 32_768;
const MATCH_EPOCH: u64 = 1;

const MAX_DIGEST_PARTS: usize = 256;
