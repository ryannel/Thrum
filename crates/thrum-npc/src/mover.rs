//! Single authority for who moves a character's body on each tick.
//!
//! Every body has one [`BodyMover`] at a time, decided solely by [`decide_mover`]. Steering,
//! local avoidance, and the report to the host all read that one decision:
//! - [`BodyMover::EngineWalk`] — steering and avoidance write an [`Intent`], and the host walks
//!   the body by it.
//! - [`BodyMover::Game`] — neither steering nor avoidance writes an intent, the host leaves the
//!   body's place alone, and passing neighbours take the whole responsibility.
//! - [`BodyMover::ControlFunction`] — the host does not walk the body; if it has a steering want,
//!   steering and avoidance compute its [`SteeringAnswer`] for the control function to read.
//! - [`BodyMover::Holder`] — the body's own movers stand aside; the holder says whether it stays
//!   still, rides attached to the holder, or is walked by a steering want the holder gives it.

use thrum_core::profile::{
    Digest, Number, StateDecode, StateDecodeError, StateEncode, StateReader,
};
use thrum_sim3d::Vector3;

use crate::{Entity, Intent, Limits, Mover, SteeringWant, Want, unit};

/// How a holder moves a held body while the hold stands.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum HoldMode {
    /// Nothing moves the body; its place is left alone (e.g. pinned).
    #[default]
    Still,
    /// The holder carries the body, attached to the holder.
    Carried,
    /// The holder leads the body by giving it a steering want for the engine's walk.
    Led,
}

/// Who normally moves a character when neither the game nor a holder has taken it.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum BaseMover {
    /// The engine's walk moves the body by its intent.
    #[default]
    EngineWalk,
    /// A control function (player, bot, or driven character) moves the body.
    ControlFunction,
}

/// Who moves a body on the current tick: world state, decided solely by [`decide_mover`].
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum BodyMover {
    /// The engine's walk moves the body.
    #[default]
    EngineWalk,
    /// The game moves the body (rule, step declared as moving the body, or crossing).
    Game,
    /// A control function moves the body.
    ControlFunction,
    /// Another character or rule holds the body.
    Holder {
        /// Who holds the body.
        holder: Entity,
        /// How the holder moves it.
        mode: HoldMode,
    },
}

/// What `thrum-npc` reports to the host about how to move a body on this tick.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum HostMoverReport {
    /// Walk the body by its steering/avoidance [`Intent`].
    Walk,
    /// Moved by the game: do not walk it.
    MovedByGame,
    /// Moved by its control function: do not walk it; run its control function (which may read
    /// its [`SteeringAnswer`]).
    ControlFunction,
    /// Held still by `holder`: do not run its control function and do not walk it.
    HeldStill {
        /// The holder.
        holder: Entity,
    },
    /// Held and carried by `holder`: attach to `holder`, do not run its control function, and do
    /// not walk it.
    HeldAttached {
        /// The holder.
        holder: Entity,
    },
    /// Held and led by `holder`: do not run its control function; walk it by its intent.
    HeldWalk {
        /// The holder.
        holder: Entity,
    },
}

impl HostMoverReport {
    /// Whether the host's movement rule should walk this body by its intent.
    pub const fn should_walk(self) -> bool {
        matches!(self, Self::Walk | Self::HeldWalk { .. })
    }

    /// Whether the host should run this body's control function.
    pub const fn should_run_control_function(self) -> bool {
        matches!(self, Self::ControlFunction)
    }

    /// The holder this body is attached to, if carried as a held body.
    pub const fn attached_to(self) -> Option<Entity> {
        match self {
            Self::HeldAttached { holder } => Some(holder),
            _ => None,
        }
    }

    /// Human-readable description of who moves the body, for [`crate::Doing`] records.
    pub fn label(self) -> String {
        match self {
            Self::Walk => "engine walk".to_owned(),
            Self::MovedByGame => "moved by game".to_owned(),
            Self::ControlFunction => "control function".to_owned(),
            Self::HeldStill { holder } => format!("held still by character {}", holder.0),
            Self::HeldAttached { holder } => format!("carried by character {}", holder.0),
            Self::HeldWalk { holder } => format!("led by character {}", holder.0),
        }
    }
}

/// The single place in `thrum-npc` that decides who moves a body on this tick.
///
/// Steering, local avoidance, and the report to the host all read the [`BodyMover`] returned here.
pub fn decide_mover(
    base: BaseMover,
    steering_want: Option<SteeringWant>,
    held_by: Option<(Entity, HoldMode)>,
) -> BodyMover {
    if let Some((holder, mode)) = held_by {
        return BodyMover::Holder { holder, mode };
    }
    if steering_want.is_some_and(|w| matches!(w.want, Want::MovedByGame)) {
        return BodyMover::Game;
    }
    match base {
        BaseMover::EngineWalk => BodyMover::EngineWalk,
        BaseMover::ControlFunction => BodyMover::ControlFunction,
    }
}

impl BodyMover {
    /// Report to the host: whether to walk, run a control function, attach, or leave alone.
    pub const fn host_report(self) -> HostMoverReport {
        match self {
            Self::EngineWalk => HostMoverReport::Walk,
            Self::Game => HostMoverReport::MovedByGame,
            Self::ControlFunction => HostMoverReport::ControlFunction,
            Self::Holder {
                holder,
                mode: HoldMode::Still,
            } => HostMoverReport::HeldStill { holder },
            Self::Holder {
                holder,
                mode: HoldMode::Carried,
            } => HostMoverReport::HeldAttached { holder },
            Self::Holder {
                holder,
                mode: HoldMode::Led,
            } => HostMoverReport::HeldWalk { holder },
        }
    }

    /// Whether the engine's walk is this body's mover on this tick.
    pub const fn is_engine_walk(self) -> bool {
        self.host_report().should_walk()
    }

    /// Whether steering and local avoidance compute an output for this body on this tick.
    ///
    /// False for [`Self::Game`], [`HoldMode::Still`], and [`HoldMode::Carried`], so no pass writes
    /// an intent for them and passing neighbours take the whole avoidance responsibility.
    pub const fn runs_steering(self) -> bool {
        matches!(
            self,
            Self::EngineWalk
                | Self::ControlFunction
                | Self::Holder {
                    mode: HoldMode::Led,
                    ..
                }
        )
    }

    /// Whether this body participates in reciprocal avoidance as a neighbour.
    pub const fn avoids_neighbours(self) -> bool {
        self.runs_steering()
    }
}

/// World-state record of a character's base mover and current tick's resolved mover.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MoverState {
    /// Who normally moves the character.
    pub base: BaseMover,
    /// Who moves the character on the current tick (updated via [`MoverState::resolve`]).
    pub current: BodyMover,
}

impl MoverState {
    /// Construct mover state for a character with the given base mover.
    pub const fn new(base: BaseMover) -> Self {
        let current = match base {
            BaseMover::EngineWalk => BodyMover::EngineWalk,
            BaseMover::ControlFunction => BodyMover::ControlFunction,
        };
        Self { base, current }
    }

    /// Recompute [`Self::current`] through the single authority [`decide_mover`].
    pub fn resolve(
        &mut self,
        steering_want: Option<SteeringWant>,
        held_by: Option<(Entity, HoldMode)>,
    ) -> BodyMover {
        self.current = decide_mover(self.base, steering_want, held_by);
        self.current
    }

    /// Report to the host for the current tick.
    pub const fn host_report(self) -> HostMoverReport {
        self.current.host_report()
    }
}

/// Wanted velocity and facing computed for a character moved by a control function.
///
/// The same two values as [`Intent`], kept under a name of their own so the control function's
/// intent keeps one writer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SteeringAnswer {
    /// Wanted velocity in units per second, within the character's limits.
    pub velocity: Vector3,
    /// Unit direction the character wants to face.
    pub facing: Vector3,
}

impl SteeringAnswer {
    /// Build a steering answer from a velocity and previous facing.
    pub fn new(velocity: Vector3, previous_facing: Vector3) -> Self {
        Self {
            velocity,
            facing: unit(velocity).unwrap_or(previous_facing),
        }
    }

    /// Convert from an [`Intent`].
    pub const fn from_intent(intent: Intent) -> Self {
        Self {
            velocity: intent.velocity,
            facing: intent.facing,
        }
    }
}

/// Output of steering (or steering + avoidance) for one body, gated by [`BodyMover`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SteeringOutput {
    /// No intent written (moved by the game, held still/carried, or no steering want).
    #[default]
    None,
    /// Intent for the engine's walk.
    WalkIntent(Intent),
    /// Steering answer for a control function (the host does not walk the body).
    ControlAnswer(SteeringAnswer),
}

impl SteeringOutput {
    /// Build the appropriate output variant for a resolved [`BodyMover`] and limited velocity.
    pub fn for_mover(mover: BodyMover, velocity: Vector3, previous_facing: Vector3) -> Self {
        match mover {
            BodyMover::EngineWalk
            | BodyMover::Holder {
                mode: HoldMode::Led,
                ..
            } => Self::WalkIntent(Intent::new(velocity, previous_facing)),
            BodyMover::ControlFunction => {
                Self::ControlAnswer(SteeringAnswer::new(velocity, previous_facing))
            }
            BodyMover::Game
            | BodyMover::Holder {
                mode: HoldMode::Still | HoldMode::Carried,
                ..
            } => Self::None,
        }
    }

    /// Returns the walk [`Intent`] if the engine's walk moves this body, else `None`.
    pub const fn walk_intent(self) -> Option<Intent> {
        match self {
            Self::WalkIntent(intent) => Some(intent),
            Self::None | Self::ControlAnswer(_) => None,
        }
    }

    /// Returns the [`SteeringAnswer`] if a control function moves this body, else `None`.
    pub const fn steering_answer(self) -> Option<SteeringAnswer> {
        match self {
            Self::ControlAnswer(answer) => Some(answer),
            Self::None | Self::WalkIntent(_) => None,
        }
    }

    /// Returns the computed velocity and facing as an [`Intent`] for either a walked body or a
    /// control-function body, and `None` when no intent was written.
    pub const fn any_intent(self) -> Option<Intent> {
        match self {
            Self::WalkIntent(intent) => Some(intent),
            Self::ControlAnswer(answer) => Some(Intent {
                velocity: answer.velocity,
                facing: answer.facing,
            }),
            Self::None => None,
        }
    }

    /// Whether any intent or steering answer was written.
    pub const fn is_some(self) -> bool {
        !matches!(self, Self::None)
    }
}

/// Compute one body's steering output, reading the single mover decision in `mover`.
///
/// Returns [`SteeringOutput::None`] (writes no intent) whenever `!mover.runs_steering()` or when
/// `want` is `None`.
pub fn steer_body(
    mover: BodyMover,
    me: Mover,
    previous_facing: Vector3,
    want: Option<SteeringWant>,
    limits: Limits,
    dt: Number,
) -> SteeringOutput {
    if !mover.runs_steering() {
        return SteeringOutput::None;
    }
    let Some(want) = want else {
        return SteeringOutput::None;
    };
    let (wanted, paced) = want.wanted(me, limits, dt);
    let velocity = paced.apply(me.velocity, wanted);
    SteeringOutput::for_mover(mover, velocity, previous_facing)
}

// --- StateEncode / StateDecode ---

fn words(v: Vector3) -> [Number; 3] {
    [v.x, v.y, v.z]
}

impl StateEncode for HoldMode {
    fn encode(&self, digest: &mut Digest<'_>) {
        match self {
            Self::Still => 0_u8.encode(digest),
            Self::Carried => 1_u8.encode(digest),
            Self::Led => 2_u8.encode(digest),
        }
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for HoldMode {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        match u8::decode(reader)? {
            0 => Ok(Self::Still),
            1 => Ok(Self::Carried),
            2 => Ok(Self::Led),
            _ => Err(StateDecodeError::Invalid),
        }
    }
}

impl StateEncode for BaseMover {
    fn encode(&self, digest: &mut Digest<'_>) {
        match self {
            Self::EngineWalk => 0_u8.encode(digest),
            Self::ControlFunction => 1_u8.encode(digest),
        }
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for BaseMover {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        match u8::decode(reader)? {
            0 => Ok(Self::EngineWalk),
            1 => Ok(Self::ControlFunction),
            _ => Err(StateDecodeError::Invalid),
        }
    }
}

impl StateEncode for BodyMover {
    fn encode(&self, digest: &mut Digest<'_>) {
        match *self {
            Self::EngineWalk => 0_u8.encode(digest),
            Self::Game => 1_u8.encode(digest),
            Self::ControlFunction => 2_u8.encode(digest),
            Self::Holder { holder, mode } => {
                3_u8.encode(digest);
                holder.0.encode(digest);
                mode.encode(digest);
            }
        }
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for BodyMover {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        match u8::decode(reader)? {
            0 => Ok(Self::EngineWalk),
            1 => Ok(Self::Game),
            2 => Ok(Self::ControlFunction),
            3 => Ok(Self::Holder {
                holder: Entity(u32::decode(reader)?),
                mode: HoldMode::decode(reader)?,
            }),
            _ => Err(StateDecodeError::Invalid),
        }
    }
}

impl StateEncode for MoverState {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.base.encode(digest);
        self.current.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for MoverState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            base: BaseMover::decode(reader)?,
            current: BodyMover::decode(reader)?,
        })
    }
}

impl StateEncode for SteeringAnswer {
    fn encode(&self, digest: &mut Digest<'_>) {
        words(self.velocity).encode(digest);
        words(self.facing).encode(digest);
    }
    fn is_finite(&self) -> bool {
        words(self.velocity).is_finite() && words(self.facing).is_finite()
    }
}

impl StateDecode for SteeringAnswer {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let [x, y, z] = <[Number; 3]>::decode(reader)?;
        let [u, v, w] = <[Number; 3]>::decode(reader)?;
        Ok(Self {
            velocity: Vector3::new(x, y, z),
            facing: Vector3::new(u, v, w),
        })
    }
}
