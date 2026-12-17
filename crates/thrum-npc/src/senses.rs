//! Senses and memory (mechanism 8): sight, hearing, proximity, custom senses, a round-robin
//! line-of-sight ray allowance, and per-character percept memory as world state.

mod memory;
mod pass;

pub use memory::{Memory, MemoryConfig, Percept, PerceptId, PerceptNote, SenseKind};
pub use pass::{
    CustomSenseTest, NeighbourResolver2d, NeighbourResolver3d, Observer2d, Observer3d, SenseCounts,
    SensePass, SenseState, SenseTarget2d, SenseTarget3d, SenseWorld2d, SenseWorld3d,
};

use thrum_core::profile::{Number, StateEncode};
use thrum_sim3d::Vector3;

use crate::{Cadence, Entity, NpcError};

/// Sight declaration: range, half-angle cosine, target and blocking layer masks, and whether the
/// cone follows the character's look direction instead of its body facing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sight {
    /// Maximum sight distance before target visibility scaling.
    pub range: Number,
    /// Cosine of the cone's half-angle, in `[-1, 1]`.
    pub half_angle_cos: Number,
    /// Bitmask of target layers that this character can see.
    pub target_layers: u64,
    /// Bitmask of level collision layers that block line-of-sight rays.
    pub blocking_layers: u64,
    /// When true and the host supplies a look direction, the cone points along the look instead of
    /// the body's facing.
    pub follow_look: bool,
}

impl Sight {
    /// Sight with the given range, half-angle cosine, target layers and level blocking layers,
    /// following the body's facing.
    ///
    /// # Errors
    /// [`NpcError::Senses`] when `range` is negative or not finite, or `half_angle_cos` is not
    /// finite or outside `[-1, 1]`.
    pub fn new(
        range: Number,
        half_angle_cos: Number,
        target_layers: u64,
        blocking_layers: u64,
    ) -> Result<Self, NpcError> {
        let sight = Self {
            range,
            half_angle_cos,
            target_layers,
            blocking_layers,
            follow_look: false,
        };
        sight.validate()?;
        Ok(sight)
    }

    /// Point the cone along the character's look direction when the host supplies one.
    #[must_use]
    pub const fn following_look(mut self) -> Self {
        self.follow_look = true;
        self
    }

    pub(crate) fn validate(self) -> Result<(), NpcError> {
        if !self.range.is_finite() || self.range < Number::ZERO {
            return Err(NpcError::Senses);
        }
        if !self.half_angle_cos.is_finite()
            || self.half_angle_cos < -Number::ONE
            || self.half_angle_cos > Number::ONE
        {
            return Err(NpcError::Senses);
        }
        Ok(())
    }
}

/// One kind of noise a character listens for, and whether hearing it marks the character to think
/// now with the given event number or wakes it from [`crate::Tier::Dormant`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HearingEntry {
    /// The game's number for this kind of noise.
    pub kind: u16,
    /// If set, hearing this noise marks the listener's choice to think now with this event number.
    pub think_now: Option<u16>,
    /// If true, this noise wakes the character when it is [`crate::Tier::Dormant`].
    pub wakes_dormant: bool,
}

impl HearingEntry {
    /// Listen for `kind` without waking the character out of its think cadence.
    pub const fn new(kind: u16) -> Self {
        Self {
            kind,
            think_now: None,
            wakes_dormant: false,
        }
    }

    /// Listen for `kind` and mark the character to think now with `event` when heard.
    pub const fn waking(kind: u16, event: u16) -> Self {
        Self {
            kind,
            think_now: Some(event),
            wakes_dormant: false,
        }
    }

    /// Mark that this noise kind wakes a [`crate::Tier::Dormant`] character inside its radius.
    #[must_use]
    pub const fn waking_dormant(mut self) -> Self {
        self.wakes_dormant = true;
        self
    }
}

/// Proximity sense: senses any neighbour in the character's neighbour list within `radius`, behind
/// it as well as ahead.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Proximity {
    /// Inclusive distance within which a neighbour is sensed.
    pub radius: Number,
    /// Bitmask of neighbour layers sensed (`u64::MAX` for every layer in the neighbour list).
    pub layers: u64,
}

impl Proximity {
    /// Proximity sense over all layers in the neighbour list within `radius`.
    ///
    /// # Errors
    /// [`NpcError::Senses`] when `radius` is negative or not finite.
    pub fn new(radius: Number) -> Result<Self, NpcError> {
        let proximity = Self {
            radius,
            layers: u64::MAX,
        };
        proximity.validate()?;
        Ok(proximity)
    }

    /// Restrict proximity to neighbours whose layer bit intersects `layers`.
    #[must_use]
    pub const fn with_layers(mut self, layers: u64) -> Self {
        self.layers = layers;
        self
    }

    pub(crate) fn validate(self) -> Result<(), NpcError> {
        if !self.radius.is_finite() || self.radius < Number::ZERO {
            return Err(NpcError::Senses);
        }
        Ok(())
    }
}

/// A sense of the game's own, run in the sense pass without casting rays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CustomSense {
    /// The game's number for this sense kind (stored as [`SenseKind::Custom`]).
    pub kind: u16,
    /// Maximum distance at which targets are gathered and tested.
    pub range: Number,
    /// Bitmask of target layers gathered for this sense.
    pub layers: u64,
}

impl CustomSense {
    /// Declare a custom sense with `kind`, `range` and `layers`.
    ///
    /// # Errors
    /// [`NpcError::Senses`] when `range` is negative or not finite.
    pub fn new(kind: u16, range: Number, layers: u64) -> Result<Self, NpcError> {
        let sense = Self {
            kind,
            range,
            layers,
        };
        sense.validate()?;
        Ok(sense)
    }

    pub(crate) fn validate(self) -> Result<(), NpcError> {
        if !self.range.is_finite() || self.range < Number::ZERO {
            return Err(NpcError::Senses);
        }
        Ok(())
    }
}

/// A character's declared senses and memory settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Senses {
    /// Optional sight sense.
    pub sight: Option<Sight>,
    /// Noise kinds this character listens for.
    pub hearing: Vec<HearingEntry>,
    /// Optional proximity sense over the character's neighbour list.
    pub proximity: Option<Proximity>,
    /// Game-defined custom senses run in the sense pass.
    pub custom: Vec<CustomSense>,
    /// Optional interval for sight, proximity and custom senses; falls back to the think cadence
    /// when `None`.
    pub interval: Option<Cadence>,
    /// Memory capacity and percept lifetimes.
    pub memory: MemoryConfig,
}

impl Senses {
    /// Empty senses with the given memory settings.
    pub fn new(memory: MemoryConfig) -> Self {
        Self {
            sight: None,
            hearing: Vec::new(),
            proximity: None,
            custom: Vec::new(),
            interval: None,
            memory,
        }
    }

    /// Attach sight.
    #[must_use]
    pub fn with_sight(mut self, sight: Sight) -> Self {
        self.sight = Some(sight);
        self
    }

    /// Add a noise kind this character listens for.
    #[must_use]
    pub fn with_hearing(mut self, entry: HearingEntry) -> Self {
        self.hearing.push(entry);
        self
    }

    /// Attach proximity sensing.
    #[must_use]
    pub fn with_proximity(mut self, proximity: Proximity) -> Self {
        self.proximity = Some(proximity);
        self
    }

    /// Add a custom sense of the game's own.
    #[must_use]
    pub fn with_custom(mut self, custom: CustomSense) -> Self {
        self.custom.push(custom);
        self
    }

    /// Set the senses' own interval (used in place of the think cadence for sight, proximity and
    /// custom senses).
    #[must_use]
    pub fn with_interval(mut self, interval: Cadence) -> Self {
        self.interval = Some(interval);
        self
    }

    pub(crate) fn hearing_entry(&self, kind: u16) -> Option<HearingEntry> {
        self.hearing
            .iter()
            .copied()
            .find(|entry| entry.kind == kind)
    }

    pub(crate) fn validate(&self) -> Result<(), NpcError> {
        if let Some(sight) = self.sight {
            sight.validate()?;
        }
        if let Some(proximity) = self.proximity {
            proximity.validate()?;
        }
        for custom in &self.custom {
            custom.validate()?;
        }
        Ok(())
    }
}

/// Knowledge carried by a [`Noise`] that tells hearers of a percept its maker holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToldPercept {
    /// The entity the maker's percept was of, or `None` for a place-only percept.
    pub subject: Option<Entity>,
    /// Where the maker last sensed the subject (or the place of a place-only percept).
    pub place: Vector3,
    /// The tick the maker last sensed it.
    pub tick: u64,
}

impl ToldPercept {
    /// Extract told knowledge from a [`Percept`] held by the maker.
    pub const fn from_percept(percept: &Percept) -> Self {
        Self {
            subject: percept.subject,
            place: percept.place,
            tick: percept.tick,
        }
    }
}

/// A noise emitted by a rule, delivered in the next sense pass to every listener in range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Noise {
    /// Where the noise happened (in 2D, `(x, 0, y)`).
    pub position: Vector3,
    /// Inclusive distance within which listeners hear the noise.
    pub radius: Number,
    /// The game's kind for this noise (stored as [`SenseKind::Noise`]).
    pub kind: u16,
    /// The entity that made the noise, or `None` for a noise with no maker.
    pub maker: Option<Entity>,
    /// Optional percept carried by this noise to tell hearers about.
    pub telling: Option<ToldPercept>,
}

impl Noise {
    /// Create a noise at `position` with `radius`, `kind` and optional `maker`.
    ///
    /// # Errors
    /// [`NpcError::Senses`] when `radius` is negative or not finite, or `position` is not finite.
    pub fn new(
        position: Vector3,
        radius: Number,
        kind: u16,
        maker: Option<Entity>,
    ) -> Result<Self, NpcError> {
        let noise = Self {
            position,
            radius,
            kind,
            maker,
            telling: None,
        };
        noise.validate()?;
        Ok(noise)
    }

    /// Attach a percept that this noise tells hearers about.
    #[must_use]
    pub const fn telling(mut self, percept: &Percept) -> Self {
        self.telling = Some(ToldPercept::from_percept(percept));
        self
    }

    /// Attach raw told knowledge to this noise.
    #[must_use]
    pub const fn with_told(mut self, told: ToldPercept) -> Self {
        self.telling = Some(told);
        self
    }

    pub(crate) fn validate(self) -> Result<(), NpcError> {
        if !self.radius.is_finite()
            || self.radius < Number::ZERO
            || !self.position.x.is_finite()
            || !self.position.y.is_finite()
            || !self.position.z.is_finite()
        {
            return Err(NpcError::Senses);
        }
        if let Some(told) = self.telling
            && (!told.place.x.is_finite() || !told.place.y.is_finite() || !told.place.z.is_finite())
        {
            return Err(NpcError::Senses);
        }
        Ok(())
    }
}
