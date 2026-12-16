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

/// Kind of navigation link (e.g. ladder, leap, drop), by the game's number.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct NavLinkKind(pub u16);

/// Kind of navigation gate (e.g. door, barred gate), by the game's number.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct NavGateKind(pub u16);

/// Identifier for one navigation gate instance in the level.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct NavGateId(pub u32);

/// A navigation link ahead on a character's route, with its kind and two ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavLink {
    /// Kind of link (selects a declared crossing routine or the default crossing).
    pub kind: NavLinkKind,
    /// Near end where the character enters the link.
    pub start: Vector3,
    /// Far end where the character leaves the link.
    pub end: Vector3,
}

/// A navigation gate ahead on a character's route.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NavGate {
    /// Which gate instance.
    pub id: NavGateId,
    /// Kind of gate (selects a declared gate routine or the default open request).
    pub kind: NavGateKind,
    /// Whether the gate is currently open.
    pub open: bool,
    /// Whether the character stands at the gate's stop.
    pub at_stop: bool,
}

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
    /// The host reports a navigation link ahead on the route.
    LinkAhead(NavLink),
    /// The host reports a navigation gate ahead on the route.
    GateAhead(NavGate),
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

/// Wants an overlay step may set on top of the main routine and rules: look, gesture, and reach.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OverlayWants {
    /// Overlay look target (outranks main step and rule).
    pub look: Option<LookTarget>,
    /// Overlay gesture (outranks main step and rule).
    pub gesture: Option<GestureId>,
    /// Overlay reach target (outranks main step and rule).
    pub reach: Option<ReachTarget>,
}

impl OverlayWants {
    /// Whether no overlay want is set.
    pub const fn is_empty(&self) -> bool {
        self.look.is_none() && self.gesture.is_none() && self.reach.is_none()
    }
}

/// A character's wants across three layers: what rules wrote (`rule`), what the running main step
/// holds (`step`), and what the running overlay step holds (`overlay`, for look, gesture, reach).
///
/// While a step holds a want, a rule's write to the same want is kept underneath and shows as soon
/// as the step ends. For look, gesture, and reach, `overlay` outranks `step`, which outranks
/// `rule`. Every read returns the effective value.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CharacterWants {
    /// The rule layer: what stood before any step, updated whenever a rule writes.
    pub rule: WantSet,
    /// The step layer: what the running main step (or exit activity) currently holds.
    pub step: WantSet,
    /// The overlay layer: what the running overlay step currently holds (look, gesture, reach).
    pub overlay: OverlayWants,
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

    /// Effective look target (overlay over main step over rule).
    pub fn look(&self) -> Option<LookTarget> {
        self.overlay.look.or(self.step.look).or(self.rule.look)
    }

    /// Effective gesture (overlay over main step over rule).
    pub fn gesture(&self) -> Option<GestureId> {
        self.overlay
            .gesture
            .or(self.step.gesture)
            .or(self.rule.gesture)
    }

    /// Effective reach target (overlay over main step over rule).
    pub fn reach(&self) -> Option<ReachTarget> {
        self.overlay.reach.or(self.step.reach).or(self.rule.reach)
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

impl StateEncode for NavLinkKind {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.0.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for NavLinkKind {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self(u16::decode(reader)?))
    }
}

impl StateEncode for NavGateKind {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.0.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for NavGateKind {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self(u16::decode(reader)?))
    }
}

impl StateEncode for NavGateId {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.0.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for NavGateId {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self(u32::decode(reader)?))
    }
}

impl StateEncode for NavLink {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.kind.encode(digest);
        words(self.start).encode(digest);
        words(self.end).encode(digest);
    }
    fn is_finite(&self) -> bool {
        words(self.start).is_finite() && words(self.end).is_finite()
    }
}

impl StateDecode for NavLink {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            kind: NavLinkKind::decode(reader)?,
            start: decode_vec3(reader)?,
            end: decode_vec3(reader)?,
        })
    }
}

impl StateEncode for NavGate {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.id.encode(digest);
        self.kind.encode(digest);
        self.open.encode(digest);
        self.at_stop.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for NavGate {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            id: NavGateId::decode(reader)?,
            kind: NavGateKind::decode(reader)?,
            open: bool::decode(reader)?,
            at_stop: bool::decode(reader)?,
        })
    }
}

impl StateEncode for OverlayWants {
    fn encode(&self, digest: &mut Digest<'_>) {
        encode_opt(self.look.as_ref(), digest);
        encode_opt(self.gesture.as_ref(), digest);
        encode_opt(self.reach.as_ref(), digest);
    }
    fn is_finite(&self) -> bool {
        self.look.as_ref().is_none_or(StateEncode::is_finite)
            && self.reach.as_ref().is_none_or(StateEncode::is_finite)
    }
}

impl StateDecode for OverlayWants {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            look: decode_opt(reader)?,
            gesture: decode_opt(reader)?,
            reach: decode_opt(reader)?,
        })
    }
}

impl StateEncode for CharacterWants {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.rule.encode(digest);
        encode_opt(self.step.route.as_ref(), digest);
        encode_opt(self.step.steering.as_ref(), digest);
        encode_opt(self.step.activity.as_ref(), digest);
        encode_opt(self.step.stance.as_ref(), digest);
        encode_opt(self.step.look.as_ref(), digest);
        encode_opt(self.step.gesture.as_ref(), digest);
        encode_opt(self.step.reach.as_ref(), digest);
        // Preserve byte-for-byte encoding when overlay is empty (tags 0/1 match Option<SupportId>).
        match (self.step.support, self.overlay.is_empty()) {
            (None, true) => 0_u8.encode(digest),
            (Some(s), true) => {
                1_u8.encode(digest);
                s.encode(digest);
            }
            (None, false) => {
                2_u8.encode(digest);
                self.overlay.encode(digest);
            }
            (Some(s), false) => {
                3_u8.encode(digest);
                s.encode(digest);
                self.overlay.encode(digest);
            }
        }
    }
    fn is_finite(&self) -> bool {
        self.rule.is_finite() && self.step.is_finite() && self.overlay.is_finite()
    }
}

impl StateDecode for CharacterWants {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let rule = WantSet::decode(reader)?;
        let route = decode_opt(reader)?;
        let steering = decode_opt(reader)?;
        let activity = decode_opt(reader)?;
        let stance = decode_opt(reader)?;
        let look = decode_opt(reader)?;
        let gesture = decode_opt(reader)?;
        let reach = decode_opt(reader)?;
        let (support, overlay) = match u8::decode(reader)? {
            0 => (None, OverlayWants::default()),
            1 => (Some(SupportId::decode(reader)?), OverlayWants::default()),
            2 => (None, OverlayWants::decode(reader)?),
            3 => (
                Some(SupportId::decode(reader)?),
                OverlayWants::decode(reader)?,
            ),
            _ => return Err(StateDecodeError::Invalid),
        };
        Ok(Self {
            rule,
            step: WantSet {
                route,
                steering,
                activity,
                stance,
                look,
                gesture,
                reach,
                support,
            },
            overlay,
        })
    }
}
