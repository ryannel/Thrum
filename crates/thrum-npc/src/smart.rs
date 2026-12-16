//! Smart objects: spots with one owner, found by tag and held by one character at a time.
//!
//! The reservation is the engine's part. What using a spot means, such as drinking for a while,
//! is the game's rule. The table is world state: it is digested, encoded and restored by a
//! rewind, so the same character holds the same spot on every machine.

use thrum_core::profile::{
    Digest, Number, StateDecode, StateDecodeError, StateEncode, StateReader,
};
use thrum_sim3d::Vector3;

use crate::{NpcError, unit};

/// An entity by its slot, whose ascending order is entity order: the order a query visits.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Entity(pub u32);

/// What a spot is for, as a set of the game's own tags, one bit each.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SpotTag(pub u32);

impl SpotTag {
    /// The tag with one bit, from 0 to 31.
    ///
    /// # Panics
    /// If `bit` is 32 or more.
    pub const fn bit(bit: u32) -> Self {
        assert!(bit < 32, "a spot tag is one of 32 bits");
        Self(1 << bit)
    }

    /// Both sets of tags.
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether every tag of `tag` is among these.
    pub const fn carries(self, tag: Self) -> bool {
        tag.0 != 0 && self.0 & tag.0 == tag.0
    }
}

/// Who owns a set of spots: an entity, such as a stove or a kill, or a piece of the level, such
/// as a valley's drinking places, which is never an entity. Entities come before pieces, each in
/// its own order.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Owner {
    /// An entity, by its slot.
    Entity(Entity),
    /// A piece of the level, by its number.
    Piece(u32),
}

/// One spot: a place and facing relative to its owner, and the tags that say what it is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// Place in the owner's frame: x to its right, y up, z ahead.
    pub offset: Vector3,
    /// Facing in the owner's frame.
    pub facing: Vector3,
    /// What the spot is for.
    pub tags: SpotTag,
}

impl Spot {
    /// A spot at a place in the owner's frame, facing the owner's way, with one tag.
    pub fn at(offset: Vector3, tag: SpotTag) -> Self {
        Self {
            offset,
            facing: Vector3::new(Number::ZERO, Number::ZERO, Number::ONE),
            tags: tag,
        }
    }

    /// The same spot facing a direction of the owner's frame.
    #[must_use]
    pub fn facing(self, facing: Vector3) -> Self {
        Self { facing, ..self }
    }

    /// The same spot with another tag as well.
    #[must_use]
    pub fn tag(self, tag: SpotTag) -> Self {
        Self {
            tags: self.tags.with(tag),
            ..self
        }
    }
}

/// An owner's place and the horizontal direction it faces, which carry its spots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Place.
    pub place: Vector3,
    /// Horizontal direction the owner faces; its frame's z.
    pub facing: Vector3,
}

impl Pose {
    /// A pose facing +z.
    pub fn at(place: Vector3) -> Self {
        Self {
            place,
            facing: Vector3::new(Number::ZERO, Number::ZERO, Number::ONE),
        }
    }

    fn turn(self, local: Vector3) -> Vector3 {
        let ahead = self.facing;
        let right = Vector3::new(ahead.z, Number::ZERO, -ahead.x);
        right * local.x + Vector3::new(Number::ZERO, local.y, Number::ZERO) + ahead * local.z
    }
}

/// One spot of one owner: what a find returns and a claim names.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SpotRef {
    /// The owner.
    pub owner: Owner,
    /// The spot's place among its owner's spots.
    pub index: u16,
}

/// A spot as a find answers it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    /// Which spot.
    pub spot: SpotRef,
    /// Its place in the level.
    pub place: Vector3,
    /// Its facing in the level.
    pub facing: Vector3,
    /// Its holder, when the question asked for held spots too, or the asker itself.
    pub holder: Option<Entity>,
}

/// A question for the nearest spot.
#[derive(Clone, Copy, Debug)]
pub struct Find {
    /// Who asks: a spot it holds is offered to it as free.
    pub asker: Entity,
    /// What the spot must be for.
    pub tag: SpotTag,
    /// Where from.
    pub from: Vector3,
    /// No further than this.
    pub radius: Number,
    /// No nearer than this.
    pub least: Number,
    /// Only this owner's spots.
    pub owner: Option<Owner>,
    /// Offer spots others hold, with their holders.
    pub held_too: bool,
}

impl Find {
    /// The nearest free spot with a tag within a radius of a place, for an asker.
    pub fn nearest(asker: Entity, tag: SpotTag, from: Vector3, radius: Number) -> Self {
        Self {
            asker,
            tag,
            from,
            radius,
            least: Number::ZERO,
            owner: None,
            held_too: false,
        }
    }

    /// Only spots of one owner.
    #[must_use]
    pub fn of(self, owner: Owner) -> Self {
        Self {
            owner: Some(owner),
            ..self
        }
    }

    /// Only spots at least this far away.
    #[must_use]
    pub fn at_least(self, least: Number) -> Self {
        Self { least, ..self }
    }

    /// Held spots too, with their holders.
    #[must_use]
    pub fn held_too(self) -> Self {
        Self {
            held_too: true,
            ..self
        }
    }
}

/// Why a claim was refused or ended. Each event names the spot and its holder.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClaimEnd {
    /// Another character holds the spot.
    Taken,
    /// An earlier character in entity order claimed it in the same parallel pass.
    Settled,
    /// The owner's spots are closed, all of them or those with a tag.
    Closed,
    /// The owner is disabled.
    Disabled,
    /// The owner despawned, or there is no such spot.
    Gone,
    /// A rule ended this one claim.
    Evicted,
}

/// The event that a claim was refused or ended: one for each holder.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClaimEnded {
    /// The character that claimed or held the spot.
    pub holder: Entity,
    /// The spot.
    pub spot: SpotRef,
    /// Why.
    pub why: ClaimEnd,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SpotState {
    spot: Spot,
    closed: bool,
    holder: Option<Entity>,
}

#[derive(Clone, Debug, PartialEq)]
struct OwnerState {
    owner: Owner,
    pose: Pose,
    enabled: bool,
    spots: Vec<SpotState>,
}

/// Every smart object's spots and who holds each: world state.
///
/// A claim from a rule that runs serially is answered at once by [`Spots::claim`]. Claims asked
/// for inside a parallel pass are [`ClaimRequests`], settled in entity order by
/// [`Spots::settle`] when the pass ends. A spot never has two holders.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spots {
    /// Owners in owner order: entities in entity order, then pieces.
    owners: Vec<OwnerState>,
}

/// A spot's place on its owner; an owner carries at most [`MAX_SPOTS`] spots.
fn index(i: usize) -> u16 {
    u16::try_from(i).unwrap_or(u16::MAX)
}

/// Most spots one owner may carry.
pub const MAX_SPOTS: usize = 256;

impl Spots {
    /// An empty table.
    pub fn new() -> Self {
        Self::default()
    }

    fn row(&self, owner: Owner) -> Result<usize, usize> {
        self.owners.binary_search_by(|o| o.owner.cmp(&owner))
    }

    /// Place an owner with its spots, enabled and open.
    ///
    /// # Errors
    /// [`NpcError::Spots`] when the owner is already placed, has more than [`MAX_SPOTS`] spots, or
    /// a place or facing is not finite.
    pub fn place(&mut self, owner: Owner, pose: Pose, spots: &[Spot]) -> Result<(), NpcError> {
        let finite = |v: Vector3| v.x.is_finite() && v.y.is_finite() && v.z.is_finite();
        let pose = Pose {
            place: pose.place,
            facing: unit(Vector3::new(pose.facing.x, Number::ZERO, pose.facing.z))
                .ok_or(NpcError::Spots)?,
        };
        if spots.len() > MAX_SPOTS
            || !finite(pose.place)
            || spots.iter().any(|s| !finite(s.offset) || !finite(s.facing))
        {
            return Err(NpcError::Spots);
        }
        let Err(at) = self.row(owner) else {
            return Err(NpcError::Spots);
        };
        self.owners.insert(
            at,
            OwnerState {
                owner,
                pose,
                enabled: true,
                spots: spots
                    .iter()
                    .map(|&spot| SpotState {
                        spot,
                        closed: false,
                        holder: None,
                    })
                    .collect(),
            },
        );
        Ok(())
    }

    /// Move an entity owner, as the host copies its transform. Its spots move with it.
    ///
    /// # Errors
    /// [`NpcError::Spots`] for an unknown owner or a facing with no horizontal direction.
    pub fn set_pose(&mut self, owner: Owner, pose: Pose) -> Result<(), NpcError> {
        let facing = unit(Vector3::new(pose.facing.x, Number::ZERO, pose.facing.z))
            .ok_or(NpcError::Spots)?;
        let row = self.row(owner).map_err(|_| NpcError::Spots)?;
        self.owners[row].pose = Pose {
            place: pose.place,
            facing,
        };
        Ok(())
    }

    fn state(&self, spot: SpotRef) -> Option<(&OwnerState, &SpotState)> {
        let owner = &self.owners[self.row(spot.owner).ok()?];
        Some((owner, owner.spots.get(usize::from(spot.index))?))
    }

    fn state_mut(&mut self, spot: SpotRef) -> Option<&mut SpotState> {
        let row = self.row(spot.owner).ok()?;
        self.owners[row].spots.get_mut(usize::from(spot.index))
    }

    /// The spot's holder, if any.
    pub fn holder(&self, spot: SpotRef) -> Option<Entity> {
        self.state(spot).and_then(|(_, s)| s.holder)
    }

    /// The spot's tags, if it exists.
    pub fn tags(&self, spot: SpotRef) -> Option<SpotTag> {
        self.state(spot).map(|(_, s)| s.spot.tags)
    }

    /// The spot's place and facing in the level, if it exists.
    pub fn pose(&self, spot: SpotRef) -> Option<(Vector3, Vector3)> {
        let (owner, s) = self.state(spot)?;
        let facing = unit(owner.pose.turn(s.spot.facing)).unwrap_or(owner.pose.facing);
        Some((owner.pose.place + owner.pose.turn(s.spot.offset), facing))
    }

    /// Whether a character could use the spot now: its owner is enabled and the spot is open.
    pub fn is_open(&self, spot: SpotRef) -> bool {
        self.state(spot)
            .is_some_and(|(owner, s)| owner.enabled && !s.closed)
    }

    /// Every spot a character holds, in owner order.
    pub fn held_by(&self, who: Entity) -> impl Iterator<Item = SpotRef> + '_ {
        self.spots()
            .filter(move |&(_, s)| s.holder == Some(who))
            .map(|(spot, _)| spot)
    }

    fn spots(&self) -> impl Iterator<Item = (SpotRef, &SpotState)> {
        self.owners.iter().flat_map(|owner| {
            owner.spots.iter().enumerate().map(move |(i, s)| {
                (
                    SpotRef {
                        owner: owner.owner,
                        index: index(i),
                    },
                    s,
                )
            })
        })
    }

    /// Every held spot with its holder, in owner order.
    pub fn holders(&self) -> impl Iterator<Item = (SpotRef, Entity)> + '_ {
        self.spots()
            .filter_map(|(spot, s)| s.holder.map(|holder| (spot, holder)))
    }

    /// The nearest spot that answers the question, by squared distance, then owner order, then
    /// the spot's place on its owner. An owner `refuse` returns true for is left out.
    pub fn find(&self, question: &Find, refuse: impl Fn(Owner) -> bool) -> Option<Found> {
        let mut best: Option<(Number, Found)> = None;
        let rows = match question.owner {
            Some(owner) => match self.row(owner) {
                Ok(row) => row..row + 1,
                Err(_) => return None,
            },
            None => 0..self.owners.len(),
        };
        let reach = question.radius * question.radius;
        let least = question.least * question.least;
        for owner in &self.owners[rows] {
            if !owner.enabled || refuse(owner.owner) {
                continue;
            }
            for (i, s) in owner.spots.iter().enumerate() {
                if s.closed || !s.spot.tags.carries(question.tag) {
                    continue;
                }
                let others = s.holder.is_some_and(|h| h != question.asker);
                if others && !question.held_too {
                    continue;
                }
                let place = owner.pose.place + owner.pose.turn(s.spot.offset);
                let d = place - question.from;
                let squared = d.dot(d);
                if squared > reach || squared < least {
                    continue;
                }
                // Owners and spots are visited in order, so the first of equal distances stays.
                if best.as_ref().is_some_and(|(b, _)| *b <= squared) {
                    continue;
                }
                let spot = SpotRef {
                    owner: owner.owner,
                    index: index(i),
                };
                let facing = unit(owner.pose.turn(s.spot.facing)).unwrap_or(owner.pose.facing);
                best = Some((
                    squared,
                    Found {
                        spot,
                        place,
                        facing,
                        holder: if others { s.holder } else { None },
                    },
                ));
            }
        }
        best.map(|(_, found)| found)
    }

    fn refusal(&self, spot: SpotRef, who: Entity) -> Option<ClaimEnd> {
        let Some((owner, s)) = self.state(spot) else {
            return Some(ClaimEnd::Gone);
        };
        if !owner.enabled {
            Some(ClaimEnd::Disabled)
        } else if s.closed {
            Some(ClaimEnd::Closed)
        } else if s.holder.is_some_and(|h| h != who) {
            Some(ClaimEnd::Taken)
        } else {
            None
        }
    }

    /// Claim a spot from a rule that runs serially, answered at once: the earlier call holds it.
    /// Claiming a spot the caller already holds succeeds.
    ///
    /// # Errors
    /// Why the claim is refused.
    pub fn claim(&mut self, spot: SpotRef, who: Entity) -> Result<(), ClaimEnd> {
        if let Some(why) = self.refusal(spot, who) {
            return Err(why);
        }
        if let Some(s) = self.state_mut(spot) {
            s.holder = Some(who);
        }
        Ok(())
    }

    /// Settle the claims asked for inside one parallel pass: the earliest in entity order holds
    /// each spot, and every other request gets one event that names it, whatever order the
    /// requests were made in. Clears the requests.
    pub fn settle(&mut self, requests: &mut ClaimRequests, events: &mut Vec<ClaimEnded>) {
        requests.0.sort_unstable();
        requests.0.dedup();
        for &(who, spot) in &requests.0 {
            match self.refusal(spot, who) {
                None => {
                    if let Some(s) = self.state_mut(spot) {
                        s.holder = Some(who);
                    }
                }
                Some(why) => events.push(ClaimEnded {
                    holder: who,
                    spot,
                    why: if why == ClaimEnd::Taken {
                        ClaimEnd::Settled
                    } else {
                        why
                    },
                }),
            }
        }
        requests.0.clear();
    }

    /// Release a spot the character holds. Returns whether it held it.
    pub fn release(&mut self, spot: SpotRef, who: Entity) -> bool {
        match self.state_mut(spot) {
            Some(s) if s.holder == Some(who) => {
                s.holder = None;
                true
            }
            _ => false,
        }
    }

    /// End the claim on one spot, as a stag turns a hind off the bank, with an event for its holder.
    pub fn evict(&mut self, spot: SpotRef, events: &mut Vec<ClaimEnded>) {
        if let Some(s) = self.state_mut(spot)
            && let Some(holder) = s.holder.take()
        {
            events.push(ClaimEnded {
                holder,
                spot,
                why: ClaimEnd::Evicted,
            });
        }
    }

    fn end_where(
        &mut self,
        owner: Owner,
        why: ClaimEnd,
        events: &mut Vec<ClaimEnded>,
        mut each: impl FnMut(&mut SpotState) -> bool,
    ) -> bool {
        let Ok(row) = self.row(owner) else {
            return false;
        };
        for (i, s) in self.owners[row].spots.iter_mut().enumerate() {
            if !each(s) {
                continue;
            }
            if let Some(holder) = s.holder.take() {
                events.push(ClaimEnded {
                    holder,
                    spot: SpotRef {
                        owner,
                        index: index(i),
                    },
                    why,
                });
            }
        }
        true
    }

    /// Disable or enable an owner. Disabling ends its claims, with an event for each holder.
    /// Returns whether the owner exists.
    pub fn set_enabled(
        &mut self,
        owner: Owner,
        enabled: bool,
        events: &mut Vec<ClaimEnded>,
    ) -> bool {
        let Ok(row) = self.row(owner) else {
            return false;
        };
        self.owners[row].enabled = enabled;
        if !enabled {
            self.end_where(owner, ClaimEnd::Disabled, events, |_| true);
        }
        true
    }

    /// Close an owner's spots, all of them or those that carry a tag, as a stall shuts its counter
    /// for the night. Their claims end, with an event for each holder; the owner's other spots
    /// keep theirs. Returns whether the owner exists.
    pub fn close(
        &mut self,
        owner: Owner,
        tag: Option<SpotTag>,
        events: &mut Vec<ClaimEnded>,
    ) -> bool {
        self.end_where(owner, ClaimEnd::Closed, events, |s| {
            let chosen = tag.is_none_or(|tag| s.spot.tags.carries(tag));
            s.closed |= chosen;
            chosen
        })
    }

    /// Open an owner's spots again, all of them or those that carry a tag. Returns whether the
    /// owner exists.
    pub fn open(&mut self, owner: Owner, tag: Option<SpotTag>) -> bool {
        let Ok(row) = self.row(owner) else {
            return false;
        };
        for s in &mut self.owners[row].spots {
            if tag.is_none_or(|tag| s.spot.tags.carries(tag)) {
                s.closed = false;
            }
        }
        true
    }

    /// An owner despawned: its spots leave with it, and each holder gets an event.
    pub fn owner_despawned(&mut self, owner: Owner, events: &mut Vec<ClaimEnded>) {
        self.end_where(owner, ClaimEnd::Gone, events, |_| true);
        if let Ok(row) = self.row(owner) {
            self.owners.remove(row);
        }
    }

    /// A holder despawned: every spot it held is free, and no event is sent.
    pub fn holder_despawned(&mut self, who: Entity) {
        for owner in &mut self.owners {
            for s in &mut owner.spots {
                if s.holder == Some(who) {
                    s.holder = None;
                }
            }
        }
    }
}

/// Claims asked for inside a parallel pass, settled when the pass ends.
#[derive(Clone, Debug, Default)]
pub struct ClaimRequests(Vec<(Entity, SpotRef)>);

impl ClaimRequests {
    /// Ask for a spot.
    pub fn request(&mut self, who: Entity, spot: SpotRef) {
        self.0.push((who, spot));
    }

    /// Cancel one unsettled claim request for `(who, spot)` if present.
    pub fn cancel(&mut self, who: Entity, spot: SpotRef) -> bool {
        if let Some(pos) = self.0.iter().rposition(|&entry| entry == (who, spot)) {
            self.0.remove(pos);
            true
        } else {
            false
        }
    }

    /// Move another worker's requests into these.
    pub fn append(&mut self, other: &mut Self) {
        self.0.append(&mut other.0);
    }

    /// How many requests wait.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether none wait.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

fn words(v: Vector3) -> [Number; 3] {
    [v.x, v.y, v.z]
}

fn vector(reader: &mut StateReader<'_>) -> Result<Vector3, StateDecodeError> {
    let [x, y, z] = <[Number; 3]>::decode(reader)?;
    Ok(Vector3::new(x, y, z))
}

impl StateEncode for Owner {
    fn encode(&self, digest: &mut Digest<'_>) {
        match *self {
            Self::Entity(Entity(slot)) => {
                0_u8.encode(digest);
                slot.encode(digest);
            }
            Self::Piece(piece) => {
                1_u8.encode(digest);
                piece.encode(digest);
            }
        }
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for Owner {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        match u8::decode(reader)? {
            0 => Ok(Self::Entity(Entity(u32::decode(reader)?))),
            1 => Ok(Self::Piece(u32::decode(reader)?)),
            _ => Err(StateDecodeError::Invalid),
        }
    }
}

impl StateEncode for SpotRef {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.owner.encode(digest);
        self.index.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for SpotRef {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            owner: Owner::decode(reader)?,
            index: u16::decode(reader)?,
        })
    }
}

fn encode_holder(holder: Option<Entity>, digest: &mut Digest<'_>) {
    match holder {
        Some(Entity(slot)) => {
            true.encode(digest);
            slot.encode(digest);
        }
        None => false.encode(digest),
    }
}

fn decode_holder(reader: &mut StateReader<'_>) -> Result<Option<Entity>, StateDecodeError> {
    Ok(if bool::decode(reader)? {
        Some(Entity(u32::decode(reader)?))
    } else {
        None
    })
}

impl StateEncode for Spots {
    fn encode(&self, digest: &mut Digest<'_>) {
        (self.owners.len() as u64).encode(digest);
        for owner in &self.owners {
            owner.owner.encode(digest);
            words(owner.pose.place).encode(digest);
            words(owner.pose.facing).encode(digest);
            owner.enabled.encode(digest);
            (owner.spots.len() as u64).encode(digest);
            for s in &owner.spots {
                words(s.spot.offset).encode(digest);
                words(s.spot.facing).encode(digest);
                s.spot.tags.0.encode(digest);
                s.closed.encode(digest);
                encode_holder(s.holder, digest);
            }
        }
    }
}

impl StateDecode for Spots {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let count = usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
        reader.charge_allocation(count.saturating_mul(size_of::<OwnerState>()))?;
        let mut owners = Vec::with_capacity(count);
        for _ in 0..count {
            let owner = Owner::decode(reader)?;
            let pose = Pose {
                place: vector(reader)?,
                facing: vector(reader)?,
            };
            let enabled = bool::decode(reader)?;
            let spots =
                usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
            if spots > MAX_SPOTS {
                return Err(StateDecodeError::Invalid);
            }
            reader.charge_allocation(spots * size_of::<SpotState>())?;
            let mut list = Vec::with_capacity(spots);
            for _ in 0..spots {
                list.push(SpotState {
                    spot: Spot {
                        offset: vector(reader)?,
                        facing: vector(reader)?,
                        tags: SpotTag(u32::decode(reader)?),
                    },
                    closed: bool::decode(reader)?,
                    holder: decode_holder(reader)?,
                });
            }
            if owners
                .last()
                .is_some_and(|last: &OwnerState| last.owner >= owner)
            {
                return Err(StateDecodeError::Invalid);
            }
            owners.push(OwnerState {
                owner,
                pose,
                enabled,
                spots: list,
            });
        }
        Ok(Self { owners })
    }
}
