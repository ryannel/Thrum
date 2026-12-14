//! Wants a step sets on a character and gives back when it ends, layered over what a game's rules
//! write.

use thrum_core::profile::{
    Digest, Number, StateDecode, StateDecodeError, StateEncode, StateReader,
};
use thrum_sim3d::Vector3;

use crate::{Entity, SteeringWant};

/// An activity chosen by the game (such as drink, sit, sleep), as plain data.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ActivityId(pub u16);

/// A locomotion stance chosen by the game (such as upright, crouched), as plain data.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct StanceId(pub u16);

/// A gesture chosen by the game (such as wave, nod), as plain data.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct GestureId(pub u16);

/// A held support chosen by the game (such as a ladder or railing), as plain data.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SupportId(pub u16);

/// An opaque navigation query filter handle mapped by the host to its navigation mesh filter.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct QueryFilter(pub u32);

/// Where a character wants to look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LookTarget {
    /// A fixed point in the level.
    Point(Vector3),
    /// Another entity.
    Entity(Entity),
    /// A direction vector.
    Direction(Vector3),
}

/// What a character wants to reach for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ReachTarget {
    /// A fixed point in the level.
    Point(Vector3),
    /// Another entity.
    Entity(Entity),
}

/// The route a step or rule asks the host's routes pass for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RouteWant {
    /// Destination point.
    pub target: Vector3,
    /// Optional query filter overriding the character's usual filter.
    pub filter: Option<QueryFilter>,
}

/// What the host's routes pass reports back for the character's current route want.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum RouteStatus {
    /// No route answer yet.
    #[default]
    None,
    /// Walking toward the next corner along the route.
    Following {
        /// Next corner to steer toward.
        corner: Vector3,
    },
    /// The host reports the character has arrived at the goal.
    Arrived,
    /// The host reports there is no way to the goal.
    NoWay,
}

/// One layer of the eight wants a step or a rule may set on a character.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WantSet {
    /// Route goal and optional query filter.
    pub route: Option<RouteWant>,
    /// Steering want with its pace.
    pub steering: Option<SteeringWant>,
    /// Current activity.
    pub activity: Option<ActivityId>,
    /// Current stance.
    pub stance: Option<StanceId>,
    /// Look target.
    pub look: Option<LookTarget>,
    /// Gesture.
    pub gesture: Option<GestureId>,
    /// Reach target.
    pub reach: Option<ReachTarget>,
    /// Held support.
    pub support: Option<SupportId>,
}

impl WantSet {
    /// Overlay `higher` on top of `self`: any `Some` in `higher` wins.
    #[must_use]
    pub fn overlay(&self, higher: &Self) -> Self {
        Self {
            route: higher.route.or(self.route),
            steering: higher.steering.or(self.steering),
            activity: higher.activity.or(self.activity),
            stance: higher.stance.or(self.stance),
            look: higher.look.or(self.look),
            gesture: higher.gesture.or(self.gesture),
            reach: higher.reach.or(self.reach),
            support: higher.support.or(self.support),
        }
    }
}

/// A character's wants across two layers: what rules wrote (`rule`) and what the running step
/// holds (`step`).
///
/// While a step holds a want, a rule's write to the same want is kept underneath and shows as soon
/// as the step ends. Every read returns the effective value (`step` over `rule`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CharacterWants {
    /// The rule layer: what stood before any step, updated whenever a rule writes.
    pub rule: WantSet,
    /// The step layer: what the running step (or exit activity) currently holds.
    pub step: WantSet,
}

impl CharacterWants {
    /// Effective route want.
    pub fn route(&self) -> Option<RouteWant> {
        self.step.route.or(self.rule.route)
    }

    /// Effective steering want.
    pub fn steering(&self) -> Option<SteeringWant> {
        self.step.steering.or(self.rule.steering)
    }

    /// Effective activity.
    pub fn activity(&self) -> Option<ActivityId> {
        self.step.activity.or(self.rule.activity)
    }

    /// Effective stance.
    pub fn stance(&self) -> Option<StanceId> {
        self.step.stance.or(self.rule.stance)
    }

    /// Effective look target.
    pub fn look(&self) -> Option<LookTarget> {
        self.step.look.or(self.rule.look)
    }

    /// Effective gesture.
    pub fn gesture(&self) -> Option<GestureId> {
        self.step.gesture.or(self.rule.gesture)
    }

    /// Effective reach target.
    pub fn reach(&self) -> Option<ReachTarget> {
        self.step.reach.or(self.rule.reach)
    }

    /// Effective held support.
    pub fn support(&self) -> Option<SupportId> {
        self.step.support.or(self.rule.support)
    }

    /// A rule writes the route want.
    pub fn write_route(&mut self, route: Option<RouteWant>) {
        self.rule.route = route;
    }

    /// A rule writes the steering want.
    pub fn write_steering(&mut self, steering: Option<SteeringWant>) {
        self.rule.steering = steering;
    }

    /// A rule writes the activity.
    pub fn write_activity(&mut self, activity: Option<ActivityId>) {
        self.rule.activity = activity;
    }

    /// A rule writes the stance.
    pub fn write_stance(&mut self, stance: Option<StanceId>) {
        self.rule.stance = stance;
    }

    /// A rule writes the look target.
    pub fn write_look(&mut self, look: Option<LookTarget>) {
        self.rule.look = look;
    }

    /// A rule writes the gesture.
    pub fn write_gesture(&mut self, gesture: Option<GestureId>) {
        self.rule.gesture = gesture;
    }

    /// A rule writes the reach target.
    pub fn write_reach(&mut self, reach: Option<ReachTarget>) {
        self.rule.reach = reach;
    }

    /// A rule writes the held support.
    pub fn write_support(&mut self, support: Option<SupportId>) {
        self.rule.support = support;
    }
}

fn words(v: Vector3) -> [Number; 3] {
    [v.x, v.y, v.z]
}

fn decode_vec3(reader: &mut StateReader<'_>) -> Result<Vector3, StateDecodeError> {
    let [x, y, z] = <[Number; 3]>::decode(reader)?;
    Ok(Vector3::new(x, y, z))
}

fn encode_opt<T: StateEncode>(value: Option<&T>, digest: &mut Digest<'_>) {
    match value {
        Some(v) => {
            true.encode(digest);
            v.encode(digest);
        }
        None => false.encode(digest),
    }
}

fn decode_opt<T: StateDecode>(reader: &mut StateReader<'_>) -> Result<Option<T>, StateDecodeError> {
    if bool::decode(reader)? {
        Ok(Some(T::decode(reader)?))
    } else {
        Ok(None)
    }
}

impl StateEncode for ActivityId {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.0.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for ActivityId {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self(u16::decode(reader)?))
    }
}

impl StateEncode for StanceId {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.0.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for StanceId {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self(u16::decode(reader)?))
    }
}

impl StateEncode for GestureId {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.0.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for GestureId {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self(u16::decode(reader)?))
    }
}

impl StateEncode for SupportId {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.0.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for SupportId {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self(u16::decode(reader)?))
    }
}

impl StateEncode for QueryFilter {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.0.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for QueryFilter {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self(u32::decode(reader)?))
    }
}

impl StateEncode for LookTarget {
    fn encode(&self, digest: &mut Digest<'_>) {
        match *self {
            Self::Point(p) => {
                0_u8.encode(digest);
                words(p).encode(digest);
            }
            Self::Entity(Entity(slot)) => {
                1_u8.encode(digest);
                slot.encode(digest);
            }
            Self::Direction(d) => {
                2_u8.encode(digest);
                words(d).encode(digest);
            }
        }
    }
    fn is_finite(&self) -> bool {
        match *self {
            Self::Point(v) | Self::Direction(v) => words(v).is_finite(),
            Self::Entity(_) => true,
        }
    }
}

impl StateDecode for LookTarget {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Point(decode_vec3(reader)?),
            1 => Self::Entity(Entity(u32::decode(reader)?)),
            2 => Self::Direction(decode_vec3(reader)?),
            _ => return Err(StateDecodeError::Invalid),
        })
    }
}

impl StateEncode for ReachTarget {
    fn encode(&self, digest: &mut Digest<'_>) {
        match *self {
            Self::Point(p) => {
                0_u8.encode(digest);
                words(p).encode(digest);
            }
            Self::Entity(Entity(slot)) => {
                1_u8.encode(digest);
                slot.encode(digest);
            }
        }
    }
    fn is_finite(&self) -> bool {
        match *self {
            Self::Point(v) => words(v).is_finite(),
            Self::Entity(_) => true,
        }
    }
}

impl StateDecode for ReachTarget {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Point(decode_vec3(reader)?),
            1 => Self::Entity(Entity(u32::decode(reader)?)),
            _ => return Err(StateDecodeError::Invalid),
        })
    }
}

impl StateEncode for RouteWant {
    fn encode(&self, digest: &mut Digest<'_>) {
        words(self.target).encode(digest);
        encode_opt(self.filter.as_ref(), digest);
    }
    fn is_finite(&self) -> bool {
        words(self.target).is_finite()
    }
}

impl StateDecode for RouteWant {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            target: decode_vec3(reader)?,
            filter: decode_opt(reader)?,
        })
    }
}

impl StateEncode for WantSet {
    fn encode(&self, digest: &mut Digest<'_>) {
        encode_opt(self.route.as_ref(), digest);
        encode_opt(self.steering.as_ref(), digest);
        encode_opt(self.activity.as_ref(), digest);
        encode_opt(self.stance.as_ref(), digest);
        encode_opt(self.look.as_ref(), digest);
        encode_opt(self.gesture.as_ref(), digest);
        encode_opt(self.reach.as_ref(), digest);
        encode_opt(self.support.as_ref(), digest);
    }
    fn is_finite(&self) -> bool {
        self.route.as_ref().is_none_or(StateEncode::is_finite)
            && self.steering.as_ref().is_none_or(StateEncode::is_finite)
            && self.look.as_ref().is_none_or(StateEncode::is_finite)
            && self.reach.as_ref().is_none_or(StateEncode::is_finite)
    }
}

impl StateDecode for WantSet {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            route: decode_opt(reader)?,
            steering: decode_opt(reader)?,
            activity: decode_opt(reader)?,
            stance: decode_opt(reader)?,
            look: decode_opt(reader)?,
            gesture: decode_opt(reader)?,
            reach: decode_opt(reader)?,
            support: decode_opt(reader)?,
        })
    }
}

impl StateEncode for CharacterWants {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.rule.encode(digest);
        self.step.encode(digest);
    }
    fn is_finite(&self) -> bool {
        self.rule.is_finite() && self.step.is_finite()
    }
}

impl StateDecode for CharacterWants {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            rule: WantSet::decode(reader)?,
            step: WantSet::decode(reader)?,
        })
    }
}
