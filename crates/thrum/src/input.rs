//! Named actions admitted to the deterministic world.

use std::marker::PhantomData;
use std::ops::{Deref, Mul};

use crate::{Angle, Data, Num, Vec2, Vec3, vec2};
use frame::{Admission, Cursor};

pub(crate) mod frame;

/// A digital action's state and edges in the current tick.
///
/// ```
/// let button = thrum::Button::held(true);
/// assert!(button.held);
/// ```
#[derive(Data, Copy, Default, Eq)]
pub struct Button {
    /// Whether the button is down.
    pub held: bool,
    /// Whether one or more new presses were admitted this tick.
    pub pressed: bool,
    /// Whether an admitted frame put a previously held button up.
    pub released: bool,
    /// The number of new presses admitted this tick.
    pub presses: u8,
}

impl Button {
    /// Set the held state in a bot's map. The SDK supplies the edges.
    pub const fn held(held: bool) -> Self {
        Self {
            held,
            pressed: false,
            released: false,
            presses: 0,
        }
    }
}

/// An action on one axis, from −1 to 1.
///
/// ```
/// use thrum::{Axis, num};
/// assert_eq!(Axis::of(2) * num(3.0), num(3.0));
/// ```
#[derive(Data, Copy, Default)]
pub struct Axis(Num);

impl Axis {
    /// Clamp a value to the axis's range.
    pub fn of(value: impl Into<Num>) -> Self {
        Self(value.into().max(-Num::ONE).min(Num::ONE))
    }
}

impl Deref for Axis {
    type Target = Num;

    fn deref(&self) -> &Num {
        &self.0
    }
}

impl From<Axis> for Num {
    fn from(value: Axis) -> Self {
        value.0
    }
}

impl PartialEq<Num> for Axis {
    fn eq(&self, other: &Num) -> bool {
        self.0 == *other
    }
}

impl PartialEq<Axis> for Num {
    fn eq(&self, other: &Axis) -> bool {
        *self == other.0
    }
}

impl PartialOrd<Num> for Axis {
    fn partial_cmp(&self, other: &Num) -> Option<std::cmp::Ordering> {
        self.0.partial_cmp(other)
    }
}

impl PartialOrd<Axis> for Num {
    fn partial_cmp(&self, other: &Axis) -> Option<std::cmp::Ordering> {
        self.partial_cmp(&other.0)
    }
}

impl<T: Into<Num>> Mul<T> for Axis {
    type Output = Num;

    fn mul(self, scale: T) -> Num {
        self.0 * scale.into()
    }
}

/// An action with two axes whose vector has length at most one.
///
/// ```
/// use thrum::{Stick, vec2};
/// assert_eq!(Stick::RIGHT * 3, vec2(3, 0));
/// ```
#[derive(Data, Copy, Default)]
pub struct Stick(Vec2);

impl Stick {
    /// An idle stick.
    pub const ZERO: Self = Self(Vec2::ZERO);
    /// A stick pushed right.
    pub const RIGHT: Self = Self(Vec2 {
        x: Num::ONE,
        y: Num::ZERO,
    });
    /// A stick pushed left.
    pub const LEFT: Self = Self(Vec2::lit(-1.0, 0.0));
    /// A stick pushed up.
    pub const UP: Self = Self(Vec2 {
        x: Num::ZERO,
        y: Num::ONE,
    });
    /// A stick pushed down.
    pub const DOWN: Self = Self(Vec2::lit(0.0, -1.0));

    /// Hold the given direction, limiting its magnitude to one.
    pub fn toward(direction: Vec2) -> Self {
        Self(if direction.length_squared() > Num::ONE {
            direction.normalized_or_zero()
        } else {
            direction
        })
    }
}

impl Deref for Stick {
    type Target = Vec2;

    fn deref(&self) -> &Vec2 {
        &self.0
    }
}

impl From<Stick> for Vec2 {
    fn from(stick: Stick) -> Self {
        stick.0
    }
}

impl From<(Num, Num)> for Stick {
    fn from((x, y): (Num, Num)) -> Self {
        Self::toward(vec2(x, y))
    }
}

impl PartialEq<Vec2> for Stick {
    fn eq(&self, other: &Vec2) -> bool {
        self.0 == *other
    }
}

impl PartialEq<Stick> for Vec2 {
    fn eq(&self, other: &Stick) -> bool {
        *self == other.0
    }
}

impl<T: Into<Num>> Mul<T> for Stick {
    type Output = Vec2;

    fn mul(self, scale: T) -> Vec2 {
        self.0 * scale
    }
}

/// An angle sampled by a player's machine.
///
/// ```
/// use thrum::{Heading, Angle};
/// assert_eq!(Heading::of(Angle::ZERO).angle(), Angle::ZERO);
/// ```
#[derive(Data, Copy)]
pub struct Heading(Angle);

impl Default for Heading {
    fn default() -> Self {
        Self(Angle::ZERO)
    }
}

impl Heading {
    /// Use the given angle.
    pub const fn of(angle: Angle) -> Self {
        Self(angle)
    }

    /// Read the angle.
    pub const fn angle(self) -> Angle {
        self.0
    }

    /// Read the direction in the xy plane.
    pub fn direction(self) -> Vec2 {
        self.0.direction()
    }

    /// Read the direction in the xz plane.
    pub fn direction_xz(self) -> Vec3 {
        self.0.direction_xz()
    }
}

/// A typed name for an action in a map.
///
/// ```
/// use thrum::{Actions, Button};
/// #[derive(Actions)] struct Controls { #[bind(Key::Space)] jump: Button }
/// let _jump = Controls::JUMP;
/// ```
pub struct Action<A, T> {
    #[doc(hidden)]
    pub get_mut: fn(&mut A) -> &mut T,
    marker: PhantomData<fn() -> (A, T)>,
}

impl<A, T> Clone for Action<A, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<A, T> Copy for Action<A, T> {}

impl<A, T> Action<A, T> {
    #[doc(hidden)]
    pub const fn new(get_mut: fn(&mut A) -> &mut T) -> Self {
        Self {
            get_mut,
            marker: PhantomData,
        }
    }
}

/// A map of actions shared with deterministic rules.
///
/// ```
/// use thrum::{Actions, Stick};
/// #[derive(Actions)] struct Steer { #[bind(Keys::WASD)] walk: Stick }
/// assert_eq!(Steer::default().walk, Stick::ZERO);
/// ```
#[diagnostic::on_unimplemented(
    message = "T0230: action map `{Self}` is unavailable to rules",
    note = "Use #[derive(Actions)] for shared input; read #[derive(LocalActions)] only from the screen."
)]
pub trait Actions: Data + Default {
    #[doc(hidden)]
    const AXIS_BITS: usize;
    #[doc(hidden)]
    const ACTION_BYTES: usize;
    /// Write the sampled fields in declaration order.
    #[doc(hidden)]
    fn pack(&self, output: &mut Cursor<'_>);
    /// Read the sampled fields in declaration order.
    #[doc(hidden)]
    fn unpack(&mut self, input: &mut Cursor<'_>);
    /// Derive this tick's fields from a complete, repeated or idle sample.
    #[doc(hidden)]
    fn admit(&mut self, sample: &Self, last: &mut Self, admission: Admission);
    /// Let go of the harness's one-tick presses.
    #[doc(hidden)]
    fn finish_sample(&mut self);
    /// Continue sampling from a restored input baseline.
    #[doc(hidden)]
    fn resume_sample(&mut self, admitted: &Self, last: &Self);
}

/// A map of actions available to the local screen.
///
/// ```
/// use thrum::{Button, LocalActions};
/// #[derive(LocalActions)] struct Menu { #[bind(Key::Escape)] close: Button }
/// assert!(!Menu::default().close.held);
/// ```
pub trait LocalActions: Default {}

#[doc(hidden)]
pub trait ActionField: Clone + Default {
    const AXIS_BITS: usize;
    const ACTION_BYTES: usize;
    fn pack(&self, cursor: &mut Cursor<'_>);
    fn unpack(&mut self, cursor: &mut Cursor<'_>);
    fn admit(&mut self, sample: &Self, last: &mut Self, admission: Admission);
    fn finish_sample(&mut self) {}
    fn resume_sample(&mut self, admitted: &Self, _: &Self) {
        self.clone_from(admitted);
    }
}

impl ActionField for Button {
    const AXIS_BITS: usize = 3;
    const ACTION_BYTES: usize = 0;

    fn pack(&self, cursor: &mut Cursor<'_>) {
        cursor.put_bits(3, u64::from(self.held) | u64::from(self.presses & 3) << 1);
    }

    fn unpack(&mut self, cursor: &mut Cursor<'_>) {
        let bits = cursor.take_bits(3);
        *self = Self::held(bits & 1 != 0);
        self.presses = ((bits >> 1) & 3) as u8;
    }

    fn admit(&mut self, sample: &Self, last: &mut Self, admission: Admission) {
        let (held, presses) = match admission {
            Admission::Sample => {
                let presses = sample.presses.wrapping_sub(last.presses) & 3;
                last.presses = sample.presses;
                (sample.held, presses)
            }
            Admission::Bot => (sample.held, u8::from(sample.held && !last.held)),
            Admission::Repeat => (self.held, 0),
            Admission::Neutral => (false, 0),
        };
        *self = Self {
            held,
            presses,
            pressed: presses > 0,
            released: !held && last.held,
        };
        last.held = held;
    }

    fn finish_sample(&mut self) {
        if self.released {
            self.held = false;
            self.released = false;
        }
    }

    fn resume_sample(&mut self, admitted: &Self, last: &Self) {
        *self = Self::held(admitted.held);
        self.presses = last.presses;
    }
}

fn pack_axis(value: Num, cursor: &mut Cursor<'_>) {
    let counts = (value * Num::from(32767)).round().to_i32();
    let signed = i16::try_from(counts).expect("action axis is in range");
    cursor.put_bits(16, u64::from(u16::from_le_bytes(signed.to_le_bytes())));
}

fn unpack_axis(cursor: &mut Cursor<'_>) -> Num {
    let bits = u16::try_from(cursor.take_bits(16)).expect("16-bit axis");
    let counts = i16::from_le_bytes(bits.to_le_bytes());
    Num::from(i32::from(counts).max(-32767)) / Num::from(32767)
}

impl ActionField for Axis {
    const AXIS_BITS: usize = 16;
    const ACTION_BYTES: usize = 0;
    fn pack(&self, cursor: &mut Cursor<'_>) {
        pack_axis(self.0, cursor);
    }
    fn unpack(&mut self, cursor: &mut Cursor<'_>) {
        self.0 = unpack_axis(cursor);
    }
    fn admit(&mut self, sample: &Self, _: &mut Self, admission: Admission) {
        match admission {
            Admission::Sample | Admission::Bot => *self = *sample,
            Admission::Neutral => *self = Self::default(),
            Admission::Repeat => {}
        }
    }
}

impl ActionField for Stick {
    const AXIS_BITS: usize = 32;
    const ACTION_BYTES: usize = 0;
    fn pack(&self, cursor: &mut Cursor<'_>) {
        pack_axis(self.x, cursor);
        pack_axis(self.y, cursor);
    }
    fn unpack(&mut self, cursor: &mut Cursor<'_>) {
        let x = unpack_axis(cursor);
        let y = unpack_axis(cursor);
        *self = Self::toward(vec2(x, y));
    }
    fn admit(&mut self, sample: &Self, _: &mut Self, admission: Admission) {
        match admission {
            Admission::Sample | Admission::Bot => *self = *sample,
            Admission::Neutral => *self = Self::ZERO,
            Admission::Repeat => {}
        }
    }
}

impl ActionField for Heading {
    const AXIS_BITS: usize = 0;
    const ACTION_BYTES: usize = 4;
    fn pack(&self, cursor: &mut Cursor<'_>) {
        cursor.put_action(self.0.input_bits().to_le_bytes());
    }
    fn unpack(&mut self, cursor: &mut Cursor<'_>) {
        self.0 = Angle::from_input_bits(u32::from_le_bytes(cursor.take_action()));
    }
    fn admit(&mut self, sample: &Self, _: &mut Self, admission: Admission) {
        if matches!(admission, Admission::Sample | Admission::Bot) {
            *self = *sample;
        }
    }
}

use crate::{
    Player, Players, Result,
    player::{Roster, SEAT_COUNT},
    rule::{
        access::Parameter,
        params::{Context, Param, ParameterList, ReadContext, ReadOnly},
    },
};

/// The action map each player supplied for the current tick.
pub struct Inputs<'a, A: Actions> {
    roster: &'a Roster,
    values: &'a [A; SEAT_COUNT],
    idle: &'a A,
}

impl<A: Actions> Inputs<'_, A> {
    /// Read this player's action fields. A player who has left reads as idle.
    pub fn of(&self, player: Player) -> &A {
        if self.roster.get(player).is_some() {
            &self.values[player.seat()]
        } else {
            self.idle
        }
    }

    /// Read the action maps in seat order.
    pub fn iter(&self) -> impl Iterator<Item = (Player, &A)> {
        Players(self.roster)
            .iter()
            .map(|player| (player, self.of(player)))
    }

    /// Check whether any current player satisfies this input predicate.
    pub fn any(&self, mut matches: impl FnMut(&A) -> bool) -> bool {
        self.iter().any(|(_, actions)| matches(actions))
    }
}

/// Scratch for the SDK's read-only input adapter.
#[doc(hidden)]
pub struct InputRead<A> {
    values: [A; SEAT_COUNT],
    idle: A,
    roster: Roster,
}

impl<A: Default> Default for InputRead<A> {
    fn default() -> Self {
        Self {
            values: std::array::from_fn(|_| A::default()),
            idle: A::default(),
            roster: Roster::default(),
        }
    }
}

// SAFETY: The borrowed map comes from the adapter's own typed scratch.
#[expect(unsafe_code, reason = "trusted SDK input adapter")]
unsafe impl<A: Actions> Param for Inputs<'_, A> {
    type State = InputRead<A>;
    type Item<'t> = Inputs<'t, A>;

    fn describe(name: &str, list: &mut ParameterList) {
        list.0.0.push(Parameter::Input(
            name.to_owned(),
            frame::Map::of::<A>(),
            false,
        ));
    }

    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        state.roster.clone_from(&context.candidate.state.roster);
        for (seat, value) in state.values.iter_mut().enumerate() {
            if let Some(input) = context.candidate.state.input.read::<A>(seat) {
                value.clone_from(input);
            }
        }
        Ok(())
    }

    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> Inputs<'t, A> {
        Inputs {
            roster: &state.roster,
            values: &state.values,
            idle: &state.idle,
        }
    }
}

impl<A: Actions> ReadOnly for Inputs<'_, A> {}

/// Set the action map of a player controlled by a rule.
pub struct BotInputs<'a, A: Actions>(&'a mut BotInputWrites<A>);

impl<A: Actions> BotInputs<'_, A> {
    /// Whether a rule is responsible for supplying this player's input.
    pub fn is_bot(&self, player: Player) -> bool {
        self.0.away.is_bot(Players(&self.0.roster).status(player))
    }

    /// Supply a bot's action map for this tick.
    pub fn set(&mut self, player: Player, input: A) {
        if self.is_bot(player) {
            self.0.values[player.seat()] = Some((player, input));
        }
    }
}

/// Scratch for the SDK's bot input adapter.
#[doc(hidden)]
pub struct BotInputWrites<A> {
    roster: Roster,
    away: crate::Away,
    values: [Option<(Player, A)>; SEAT_COUNT],
}

impl<A> Default for BotInputWrites<A> {
    fn default() -> Self {
        Self {
            roster: Roster::default(),
            away: crate::Away::default(),
            values: std::array::from_fn(|_| None),
        }
    }
}

// SAFETY: The adapter lends only the pending bot writes belonging to this parameter.
#[expect(unsafe_code, reason = "trusted SDK bot input adapter")]
unsafe impl<A: Actions> Param for BotInputs<'_, A> {
    type State = BotInputWrites<A>;
    type Item<'a> = BotInputs<'a, A>;

    fn describe(name: &str, list: &mut ParameterList) {
        list.0.0.push(Parameter::Input(
            name.to_owned(),
            frame::Map::of::<A>(),
            false,
        ));
        list.writer::<BotInputWrites<A>>(name);
    }

    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        state.roster.clone_from(&context.candidate.state.roster);
        state.away = context.candidate.state.away;
        state.values.fill(None);
        Ok(())
    }

    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> BotInputs<'t, A> {
        BotInputs(state)
    }

    fn write(state: &mut Self::State, context: &mut Context<'_, '_>) -> Result {
        for (player, input) in state.values.iter_mut().filter_map(Option::take) {
            context.candidate.state.input.bot(player, &input);
        }
        Ok(())
    }
}
