//! Per-character percept memory: world state that is renewed, aged, forgotten, encoded and decoded.

use thrum_core::profile::{
    Digest, Number, StateDecode, StateDecodeError, StateEncode, StateReader,
};
use thrum_sim3d::Vector3;

use crate::{About, Choice, Entity};

/// Identity of a percept within one character's memory, kept from the tick it enters until the
/// tick it leaves.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PerceptId(pub u32);

impl StateEncode for PerceptId {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.0.encode(digest);
    }
}

impl StateDecode for PerceptId {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self(u32::decode(reader)?))
    }
}

/// Which sense formed or renewed a percept.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum SenseKind {
    /// Line-of-sight vision.
    #[default]
    Sight,
    /// Neighbour-list proximity.
    Proximity,
    /// A heard noise, carrying the noise's kind number.
    Noise(u16),
    /// A game-defined sense or rule-written percept kind.
    Custom(u16),
}

impl StateEncode for SenseKind {
    fn encode(&self, digest: &mut Digest<'_>) {
        match *self {
            Self::Sight => 0_u8.encode(digest),
            Self::Proximity => 1_u8.encode(digest),
            Self::Noise(kind) => {
                2_u8.encode(digest);
                kind.encode(digest);
            }
            Self::Custom(kind) => {
                3_u8.encode(digest);
                kind.encode(digest);
            }
        }
    }
}

impl StateDecode for SenseKind {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        match u8::decode(reader)? {
            0 => Ok(Self::Sight),
            1 => Ok(Self::Proximity),
            2 => Ok(Self::Noise(u16::decode(reader)?)),
            3 => Ok(Self::Custom(u16::decode(reader)?)),
            _ => Err(StateDecodeError::Invalid),
        }
    }
}

/// One entry in a character's memory.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Percept {
    /// Identity within this character's memory, stable while it remains in the list.
    pub id: PerceptId,
    /// The entity sensed, or `None` for a place-only percept or a despawned entity.
    pub subject: Option<Entity>,
    /// Where the subject or event was last sensed.
    pub place: Vector3,
    /// The tick it was last sensed.
    pub tick: u64,
    /// Which sense last formed or renewed this percept.
    pub sense: SenseKind,
    /// Strength in `[0, 1]`.
    pub strength: Number,
    /// Whether the last test that was actually made of this percept sensed it.
    pub sensed: bool,
    /// The tick its present unbroken sensing began.
    pub unbroken_since: u64,
}

impl StateEncode for Percept {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.id.encode(digest);
        match self.subject {
            Some(entity) => {
                1_u8.encode(digest);
                entity.0.encode(digest);
            }
            None => 0_u8.encode(digest),
        }
        [self.place.x, self.place.y, self.place.z].encode(digest);
        self.tick.encode(digest);
        self.sense.encode(digest);
        self.strength.encode(digest);
        self.sensed.encode(digest);
        self.unbroken_since.encode(digest);
    }
}

impl StateDecode for Percept {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let id = PerceptId::decode(reader)?;
        let subject = match u8::decode(reader)? {
            0 => None,
            1 => Some(Entity(u32::decode(reader)?)),
            _ => return Err(StateDecodeError::Invalid),
        };
        let [x, y, z] = <[Number; 3]>::decode(reader)?;
        let place = Vector3::new(x, y, z);
        let tick = u64::decode(reader)?;
        let sense = SenseKind::decode(reader)?;
        let strength = Number::decode(reader)?;
        let sensed = bool::decode(reader)?;
        let unbroken_since = u64::decode(reader)?;
        Ok(Self {
            id,
            subject,
            place,
            tick,
            sense,
            strength,
            sensed,
            unbroken_since,
        })
    }
}

/// Capacity and lifetime settings for a character's [`Memory`].
#[derive(Clone, Debug, PartialEq)]
pub struct MemoryConfig {
    /// Maximum number of percepts kept; when full, the percept sensed longest ago gives way.
    pub capacity: usize,
    /// Default lifetime in ticks: a percept is forgotten on the tick its age reaches `lifetime`.
    pub lifetime: u64,
    /// Per-sense-kind lifetime overrides.
    pub kind_lifetimes: Vec<(SenseKind, u64)>,
}

impl MemoryConfig {
    /// Memory holding up to `capacity` percepts, each forgotten when its age reaches `lifetime`.
    pub fn new(capacity: usize, lifetime: u64) -> Self {
        Self {
            capacity,
            lifetime,
            kind_lifetimes: Vec::new(),
        }
    }

    /// Give `sense` a lifetime of its own, in ticks.
    #[must_use]
    pub fn with_kind_lifetime(mut self, sense: SenseKind, lifetime: u64) -> Self {
        if let Some((_, existing)) = self.kind_lifetimes.iter_mut().find(|(k, _)| *k == sense) {
            *existing = lifetime;
        } else {
            self.kind_lifetimes.push((sense, lifetime));
        }
        self
    }

    /// Lifetime in ticks for a percept of `sense`.
    pub fn lifetime_for(&self, sense: SenseKind) -> u64 {
        self.kind_lifetimes
            .iter()
            .find(|(k, _)| *k == sense)
            .map_or(self.lifetime, |&(_, ticks)| ticks)
    }
}

/// A percept written by a sense or a game rule into a character's [`Memory`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PerceptNote {
    /// The entity sensed, or `None` for a place-only percept.
    pub subject: Option<Entity>,
    /// Where it was sensed.
    pub place: Vector3,
    /// The tick it was sensed.
    pub tick: u64,
    /// Which sense formed it.
    pub sense: SenseKind,
    /// Strength in `[0, 1]`.
    pub strength: Number,
    /// If set, marks the character's choice to think now with this event number.
    pub think_now: Option<u16>,
}

/// What a character remembers: a bounded list of [`Percept`]s, kept as world state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Memory {
    percepts: Vec<Percept>,
    next_id: u32,
}

impl Memory {
    /// Empty memory.
    pub fn new() -> Self {
        Self::default()
    }

    /// All percepts currently held.
    pub fn percepts(&self) -> &[Percept] {
        &self.percepts
    }

    /// The percept held for `subject`, if any.
    pub fn of(&self, subject: Entity) -> Option<&Percept> {
        self.percepts.iter().find(|p| p.subject == Some(subject))
    }

    /// The percept with `id`, if still held.
    pub fn by_id(&self, id: PerceptId) -> Option<&Percept> {
        self.percepts.iter().find(|p| p.id == id)
    }

    /// Record a percept in memory, returning its [`PerceptId`] and whether it renewed an existing
    /// percept.
    ///
    /// If `note.subject` is `Some(entity)` and memory already holds a percept of `entity`:
    /// - if `note.tick < existing.tick`, nothing changes and `(Some(existing.id), false)` is
    ///   returned;
    /// - otherwise the existing percept is renewed in place, keeping its `id` and keeping
    ///   `unbroken_since` when `sensed` was already `true` (or resetting `unbroken_since` to
    ///   `note.tick` when `sensed` was `false`).
    ///
    /// A place-only percept (`subject == None`) is never merged with an existing percept and
    /// always enters as a new percept of its own.
    pub(crate) fn note_inner(
        &mut self,
        note: PerceptNote,
        config: &MemoryConfig,
        choice: Option<&mut Choice>,
    ) -> (Option<PerceptId>, bool) {
        let strength = note.strength.clamp(Number::ZERO, Number::ONE);
        if let Some(subject) = note.subject
            && let Some(existing) = self
                .percepts
                .iter_mut()
                .find(|p| p.subject == Some(subject))
        {
            if note.tick < existing.tick {
                return (Some(existing.id), false);
            }
            existing.place = note.place;
            existing.tick = note.tick;
            existing.sense = note.sense;
            existing.strength = strength;
            if !existing.sensed {
                existing.unbroken_since = note.tick;
            }
            existing.sensed = true;
            if let Some(choice) = choice {
                if let About::Percept { id, place } = &mut choice.about
                    && *id == existing.id
                {
                    *place = note.place;
                }
                if let Some(event) = note.think_now {
                    choice.think_now(event);
                }
            }
            return (Some(existing.id), true);
        }

        if config.capacity == 0 {
            return (None, false);
        }

        if self.percepts.len() >= config.capacity {
            // Evict the percept sensed longest ago; break ties by earliest identity.
            if let Some((oldest_idx, _)) = self
                .percepts
                .iter()
                .enumerate()
                .min_by_key(|(_, p)| (p.tick, p.id))
            {
                self.percepts.remove(oldest_idx);
            }
        }

        let id = PerceptId(self.next_id);
        self.next_id = self.next_id.wrapping_add(1);
        self.percepts.push(Percept {
            id,
            subject: note.subject,
            place: note.place,
            tick: note.tick,
            sense: note.sense,
            strength,
            sensed: true,
            unbroken_since: note.tick,
        });
        if let (Some(event), Some(choice)) = (note.think_now, choice) {
            choice.think_now(event);
        }
        (Some(id), false)
    }

    /// Record a told (hearsay) percept in memory.
    ///
    /// Returns `(id, renewed, refused)`. If memory already holds a percept of `note.subject`
    /// whose tick is newer than or equal to `note.tick`, keeps the existing percept untouched and
    /// returns `(Some(existing.id), false, true)`. Otherwise replaces it in place (keeping its
    /// [`PerceptId`]) or inserts a new percept with `sensed = false`.
    pub(crate) fn note_told(
        &mut self,
        note: PerceptNote,
        config: &MemoryConfig,
        choice: Option<&mut Choice>,
    ) -> (Option<PerceptId>, bool, bool) {
        let strength = note.strength.clamp(Number::ZERO, Number::ONE);
        if let Some(subject) = note.subject
            && let Some(existing) = self
                .percepts
                .iter_mut()
                .find(|p| p.subject == Some(subject))
        {
            if note.tick <= existing.tick {
                return (Some(existing.id), false, true);
            }
            existing.place = note.place;
            existing.tick = note.tick;
            existing.sense = note.sense;
            existing.strength = strength;
            existing.sensed = false;
            existing.unbroken_since = note.tick;
            if let Some(choice) = choice {
                if let About::Percept { id, place } = &mut choice.about
                    && *id == existing.id
                {
                    *place = note.place;
                }
                if let Some(event) = note.think_now {
                    choice.think_now(event);
                }
            }
            return (Some(existing.id), true, false);
        }

        if config.capacity == 0 {
            return (None, false, false);
        }

        if self.percepts.len() >= config.capacity
            && let Some((oldest_idx, _)) = self
                .percepts
                .iter()
                .enumerate()
                .min_by_key(|(_, p)| (p.tick, p.id))
        {
            self.percepts.remove(oldest_idx);
        }

        let id = PerceptId(self.next_id);
        self.next_id = self.next_id.wrapping_add(1);
        self.percepts.push(Percept {
            id,
            subject: note.subject,
            place: note.place,
            tick: note.tick,
            sense: note.sense,
            strength,
            sensed: false,
            unbroken_since: note.tick,
        });
        if let (Some(event), Some(choice)) = (note.think_now, choice) {
            choice.think_now(event);
        }
        (Some(id), false, false)
    }

    /// Write a percept from a game rule into memory, returning its [`PerceptId`].
    ///
    /// If memory already holds a percept of the same subject with a newer tick, nothing changes
    /// and the existing percept's id is returned. Returns `None` only when `config.capacity` is
    /// zero and no matching percept is held.
    pub fn note(
        &mut self,
        note: PerceptNote,
        config: &MemoryConfig,
        choice: Option<&mut Choice>,
    ) -> Option<PerceptId> {
        self.note_inner(note, config, choice).0
    }

    /// Record that a test was actually made for `subject` and did not sense it.
    pub fn mark_not_sensed(&mut self, subject: Entity) {
        for percept in &mut self.percepts {
            if percept.subject == Some(subject) {
                percept.sensed = false;
            }
        }
    }

    /// Remove the percept with `id`, returning whether one was removed.
    pub fn forget_id(&mut self, id: PerceptId) -> bool {
        let before = self.percepts.len();
        self.percepts.retain(|p| p.id != id);
        self.percepts.len() < before
    }

    /// Remove every percept of `subject`, returning how many were removed.
    pub fn forget_subject(&mut self, subject: Entity) -> usize {
        let before = self.percepts.len();
        self.percepts.retain(|p| p.subject != Some(subject));
        before - self.percepts.len()
    }

    /// Remove every percept of `sense`, returning how many were removed.
    pub fn forget_kind(&mut self, sense: SenseKind) -> usize {
        let before = self.percepts.len();
        self.percepts.retain(|p| p.sense != sense);
        before - self.percepts.len()
    }

    /// Handle `subject` despawning: keep its percept's place, tick and identity, clear its
    /// subject and mark it not sensed so it ages out at its normal time.
    pub fn on_despawn(&mut self, subject: Entity) -> usize {
        let mut count = 0;
        for percept in &mut self.percepts {
            if percept.subject == Some(subject) {
                percept.subject = None;
                percept.sensed = false;
                count += 1;
            }
        }
        count
    }

    /// Forget every percept whose age at `tick` has reached its lifetime, returning how many were
    /// forgotten.
    pub fn age_out(&mut self, tick: u64, config: &MemoryConfig) -> usize {
        let before = self.percepts.len();
        self.percepts.retain(|p| {
            let age = tick.saturating_sub(p.tick);
            age < config.lifetime_for(p.sense)
        });
        before - self.percepts.len()
    }
}

impl StateEncode for Memory {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.next_id.encode(digest);
        let len = u32::try_from(self.percepts.len()).unwrap_or(u32::MAX);
        len.encode(digest);
        for percept in &self.percepts {
            percept.encode(digest);
        }
    }
}

impl StateDecode for Memory {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let next_id = u32::decode(reader)?;
        let len = usize::try_from(u32::decode(reader)?).map_err(|_| StateDecodeError::Invalid)?;
        let mut percepts = Vec::with_capacity(len);
        for _ in 0..len {
            percepts.push(Percept::decode(reader)?);
        }
        Ok(Self { percepts, next_id })
    }
}
