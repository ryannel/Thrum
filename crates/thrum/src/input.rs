//! Named actions admitted to the deterministic world.

use std::marker::PhantomData;
use std::ops::{Deref, Mul};

use crate::{Angle, Data, Num, Vec2, Vec3, vec2};
use frame::{Admission, Cursor};

pub(crate) mod aim;
pub(crate) mod command;
pub(crate) mod frame;
pub(crate) mod offer;
pub(crate) mod pull;
pub(crate) mod zoom;

/// A digital action's state and edges in the current tick.
///
/// ```
/// let button = thrum::Button::held(true);
/// assert!(button.held);
/// ```
#[derive(Data, Copy, Default, Eq)]
pub struct Button {
    /// Whether the button is down.
    ///
    /// ```
    /// assert!(thrum::Button::held(true).held);
    /// ```
    pub held: bool,
    /// Whether one or more new presses were admitted this tick.
    ///
    /// ```
    /// assert!(!thrum::Button::default().pressed);
    /// ```
    pub pressed: bool,
    /// Whether an admitted frame put a previously held button up.
    ///
    /// ```
    /// assert!(!thrum::Button::default().released);
    /// ```
    pub released: bool,
    /// The number of new presses admitted this tick.
    ///
    /// ```
    /// assert_eq!(thrum::Button::default().presses, 0);
    /// ```
    pub presses: u8,
}

impl Button {
    /// Set the held state in a bot's map. The SDK supplies the edges.
    ///
    /// ```
    /// assert!(thrum::Button::held(true).held);
    /// ```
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
    ///
    /// ```
    /// assert_eq!(thrum::Axis::of(2), thrum::Num::ONE);
    /// ```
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
    ///
    /// ```
    /// assert_eq!(thrum::Stick::ZERO, thrum::vec2(0, 0));
    /// ```
    pub const ZERO: Self = Self(Vec2::ZERO);
    /// A stick pushed right.
    ///
    /// ```
    /// assert_eq!(thrum::Stick::RIGHT, thrum::vec2(1, 0));
    /// ```
    pub const RIGHT: Self = Self(Vec2 {
        x: Num::ONE,
        y: Num::ZERO,
    });
    /// A stick pushed left.
    ///
    /// ```
    /// assert_eq!(thrum::Stick::LEFT, thrum::vec2(-1, 0));
    /// ```
    pub const LEFT: Self = Self(Vec2::lit(-1.0, 0.0));
    /// A stick pushed up.
    ///
    /// ```
    /// assert_eq!(thrum::Stick::UP, thrum::vec2(0, 1));
    /// ```
    pub const UP: Self = Self(Vec2 {
        x: Num::ZERO,
        y: Num::ONE,
    });
    /// A stick pushed down.
    ///
    /// ```
    /// assert_eq!(thrum::Stick::DOWN, thrum::vec2(0, -1));
    /// ```
    pub const DOWN: Self = Self(Vec2::lit(0.0, -1.0));

    /// Hold the given direction, limiting its magnitude to one.
    ///
    /// ```
    /// assert_eq!(thrum::Stick::toward(thrum::vec2(3, 0)), thrum::Stick::RIGHT);
    /// ```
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
    ///
    /// ```
    /// let heading = thrum::Heading::of(thrum::Angle::ZERO);
    /// assert_eq!(heading.angle(), thrum::Angle::ZERO);
    /// ```
    pub const fn of(angle: Angle) -> Self {
        Self(angle)
    }

    /// Read the angle.
    ///
    /// ```
    /// let heading = thrum::Heading::of(thrum::Angle::ZERO);
    /// assert_eq!(heading.angle(), thrum::Angle::ZERO);
    /// ```
    pub const fn angle(self) -> Angle {
        self.0
    }

    /// Read the direction in the xy plane.
    ///
    /// ```
    /// let heading = thrum::Heading::of(thrum::Angle::ZERO);
    /// assert_eq!(heading.direction(), thrum::vec2(1, 0));
    /// ```
    pub fn direction(self) -> Vec2 {
        self.0.direction()
    }

    /// Read the direction in the xz plane.
    ///
    /// ```
    /// let heading = thrum::Heading::of(thrum::Angle::ZERO);
    /// assert_eq!(heading.direction_xz(), thrum::vec3(0, 0, -1));
    /// ```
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
    ///
    /// ```
    /// let action = thrum::Action::<u32, u32>::new(|value| value);
    /// let mut value = 1;
    /// *(action.get_mut)(&mut value) = 2;
    /// assert_eq!(value, 2);
    /// ```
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
    ///
    /// ```
    /// let _: thrum::Action<u32, u32> = thrum::Action::new(|value| value);
    /// ```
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
pub trait Actions: Data + crate::frame::input::ScreenActions + Default {
    #[doc(hidden)]
    ///
    /// ```
    /// fn bits<A: ::thrum::Actions>() -> usize { A::AXIS_BITS }
    /// ```
    const AXIS_BITS: usize;
    #[doc(hidden)]
    ///
    /// ```
    /// fn bytes<A: ::thrum::Actions>() -> usize { A::ACTION_BYTES }
    /// ```
    const ACTION_BYTES: usize;
    /// Each shared field in the order a frame holds them: its name, the identity of its value, and
    /// the axis bits and action bytes it takes.
    #[doc(hidden)]
    ///
    /// ```
    /// fn fields<A: ::thrum::Actions>() -> usize { A::SLOTS.len() }
    /// ```
    const SLOTS: &'static [(&'static str, u128, usize, usize)];
    /// Each bound field and what it is: `button`, `axis`, `stick` or `heading`.
    #[cfg(feature = "dev")]
    #[doc(hidden)]
    fn dev_kinds() -> &'static [(&'static str, &'static str)] {
        &[]
    }
    #[cfg(feature = "dev")]
    #[doc(hidden)]
    fn dev_control(
        &mut self,
        field: &str,
        _: &crate::dev::ActionEdit,
        _: Option<&crate::frame::input::DeviceInput<'_>>,
    ) -> Result<crate::dev::ActionEdit> {
        Err(crate::Error::invalid(field, "no input action by that name"))
    }

    /// Stable sampled wire layout, independent of local device bindings.
    #[doc(hidden)]
    ///
    /// ```
    /// fn wire_schema<A: thrum::Actions>() -> u128 { A::WIRE_SCHEMA }
    /// ```
    const WIRE_SCHEMA: u128 = Self::SCHEMA_ID;

    /// Write the sampled fields in declaration order.
    #[doc(hidden)]
    ///
    /// ```
    /// fn write<A: ::thrum::Actions>(value: &A, cursor: &mut thrum::__derive::InputCursor<'_>) {
    ///     value.pack(cursor);
    /// }
    /// ```
    fn pack(&self, output: &mut Cursor<'_>);
    /// Read the sampled fields in declaration order.
    #[doc(hidden)]
    ///
    /// ```
    /// fn read<A: ::thrum::Actions>(value: &mut A, cursor: &mut thrum::__derive::InputCursor<'_>) {
    ///     value.unpack(cursor);
    /// }
    /// ```
    fn unpack(&mut self, input: &mut Cursor<'_>);
    /// Derive this tick's fields from a complete, repeated or idle sample.
    #[doc(hidden)]
    ///
    /// ```
    /// fn apply<A: ::thrum::Actions>(value: &mut A, sample: &A, last: &mut A) {
    ///     value.admit(sample, last, thrum::__derive::InputAdmission::Sample);
    /// }
    /// ```
    fn admit(&mut self, sample: &Self, last: &mut Self, admission: Admission);
    /// Let go of the harness's one-tick presses.
    #[doc(hidden)]
    ///
    /// ```
    /// fn release<A: ::thrum::Actions>(value: &mut A) { value.finish_sample(); }
    /// ```
    fn finish_sample(&mut self);
    /// Continue sampling from a restored input baseline.
    #[doc(hidden)]
    ///
    /// ```
    /// fn restore<A: ::thrum::Actions>(value: &mut A, admitted: &A, last: &A) { value.resume_sample(admitted, last); }
    /// ```
    fn resume_sample(&mut self, admitted: &Self, last: &Self);
    /// Add a test's own controls to a sample of the screen's devices, as one more device bound to
    /// each action.
    #[doc(hidden)]
    ///
    /// ```
    /// fn add<A: ::thrum::Actions>(sample: &mut A, controls: &A) { sample.combine_controls(controls); }
    /// ```
    fn combine_controls(&mut self, controls: &Self);
    /// Whether one of its buttons went down or up this tick.
    #[doc(hidden)]
    ///
    /// ```
    /// fn pressed<A: ::thrum::Actions>(value: &A) -> bool { value.changed_by_a_press() }
    /// ```
    fn changed_by_a_press(&self) -> bool;
}

/// A map of actions available to the local screen.
///
/// ```
/// use thrum::{Button, LocalActions};
/// #[derive(LocalActions)] struct Menu { #[bind(Key::Escape)] close: Button }
/// assert!(!Menu::default().close.held);
/// ```
pub trait LocalActions: crate::frame::input::ScreenActions + Default {}

#[doc(hidden)]
///
/// ```
/// use thrum::{Axis, __derive::ActionField};
/// assert_eq!(<Axis as ActionField>::AXIS_BITS, 16);
/// ```
pub trait ActionField: Clone + Default {
    /// What the dev link calls this field.
    #[cfg(feature = "dev")]
    #[doc(hidden)]
    const DEV_KIND: &'static str = "value";

    #[cfg(feature = "dev")]
    #[doc(hidden)]
    // Returns the typed edit for the queue. An idle axis or stick is a release.
    fn dev_control(&mut self, _: &crate::dev::ActionEdit) -> Result<crate::dev::ActionEdit> {
        Err(crate::Error::invalid(
            "dev input",
            "that value is not a bound action",
        ))
    }

    ///
    /// ```
    /// fn bits<A: ::thrum::__derive::ActionField>() -> usize { A::AXIS_BITS }
    /// ```
    const AXIS_BITS: usize;
    ///
    /// ```
    /// fn bytes<A: ::thrum::__derive::ActionField>() -> usize { A::ACTION_BYTES }
    /// ```
    const ACTION_BYTES: usize;
    ///
    /// ```
    /// fn write<A: ::thrum::__derive::ActionField>(value: &A, cursor: &mut thrum::__derive::InputCursor<'_>) {
    ///     value.pack(cursor);
    /// }
    /// ```
    fn pack(&self, cursor: &mut Cursor<'_>);
    ///
    /// ```
    /// fn read<A: ::thrum::__derive::ActionField>(value: &mut A, cursor: &mut thrum::__derive::InputCursor<'_>) {
    ///     value.unpack(cursor);
    /// }
    /// ```
    fn unpack(&mut self, cursor: &mut Cursor<'_>);
    ///
    /// ```
    /// fn apply<A: ::thrum::__derive::ActionField>(value: &mut A, sample: &A, last: &mut A) {
    ///     value.admit(sample, last, thrum::__derive::InputAdmission::Sample);
    /// }
    /// ```
    fn admit(&mut self, sample: &Self, last: &mut Self, admission: Admission);
    /// Hold an admitted `Aim` within its field's pitch limits. Other actions have none.
    ///
    /// ```
    /// use thrum::__derive::{ActionField, AimLimits};
    /// fn hold<A: ActionField>(value: &mut A) { value.limit(AimLimits::DEFAULT); }
    /// ```
    fn limit(&mut self, _: aim::AimLimits) {}
    /// Hold an admitted `Zoom` within its field's limits. Other actions have none.
    ///
    /// ```
    /// use thrum::__derive::{ActionField, ZoomLimits};
    /// fn hold<A: ActionField>(value: &mut A) { value.limit_zoom(ZoomLimits::DEFAULT); }
    /// ```
    fn limit_zoom(&mut self, _: zoom::ZoomLimits) {}
    ///
    /// ```
    /// fn release<A: ::thrum::__derive::ActionField>(value: &mut A) { value.finish_sample(); }
    /// ```
    fn finish_sample(&mut self) {}
    ///
    /// ```
    /// fn restore<A: ::thrum::__derive::ActionField>(value: &mut A, admitted: &A, last: &A) { value.resume_sample(admitted, last); }
    /// ```
    fn resume_sample(&mut self, admitted: &Self, _: &Self) {
        self.clone_from(admitted);
    }
    /// Add the test's controls to the screen's devices by the rule that adds a pad to a keyboard.
    ///
    /// ```
    /// fn add<A: ::thrum::__derive::ActionField>(sample: &mut A, controls: &A) { sample.combine_controls(controls); }
    /// ```
    fn combine_controls(&mut self, controls: &Self);
    /// Whether this button went down or up this tick. What is steered never does.
    ///
    /// ```
    /// fn pressed<A: ::thrum::__derive::ActionField>(value: &A) -> bool { value.changed_by_a_press() }
    /// ```
    fn changed_by_a_press(&self) -> bool {
        false
    }
}

impl ActionField for Button {
    #[cfg(feature = "dev")]
    const DEV_KIND: &'static str = "button";

    #[cfg(feature = "dev")]
    fn dev_control(&mut self, edit: &crate::dev::ActionEdit) -> Result<crate::dev::ActionEdit> {
        match *edit {
            crate::dev::ActionEdit::Hold { edge } => {
                self.held = true;
                self.released = false;
                if edge {
                    self.presses = self.presses.wrapping_add(1) & 3;
                }
            }
            crate::dev::ActionEdit::Release => {
                self.held = false;
                self.released = false;
            }
            crate::dev::ActionEdit::Press => {
                self.presses = self.presses.wrapping_add(1) & 3;
                self.held = true;
                self.released = true;
            }
            crate::dev::ActionEdit::Steer { .. }
            | crate::dev::ActionEdit::Heading { .. }
            | crate::dev::ActionEdit::Aim { .. }
            | crate::dev::ActionEdit::Zoom { .. } => {
                return Err(crate::Error::invalid(
                    "dev input",
                    "a button cannot be steered",
                ));
            }
        }
        Ok(*edit)
    }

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

    // The device sample kept the presses the test counted into it, so only the down state and a
    // one-tick press are the controls' to add: held while either holds, let go after this sample
    // only when neither holds on.
    fn combine_controls(&mut self, controls: &Self) {
        let device_held = self.held;
        let controls_hold = controls.held && !controls.released;
        self.held |= controls.held;
        self.released = (self.released || controls.released) && !device_held && !controls_hold;
    }

    fn changed_by_a_press(&self) -> bool {
        self.pressed || self.released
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
    #[cfg(feature = "dev")]
    const DEV_KIND: &'static str = "axis";

    #[cfg(feature = "dev")]
    fn dev_control(&mut self, edit: &crate::dev::ActionEdit) -> Result<crate::dev::ActionEdit> {
        let (x, _) = edit.direction()?;
        *self = Self::of(x);
        Ok(if x == 0.0 {
            crate::dev::ActionEdit::Release
        } else {
            *edit
        })
    }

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
    fn combine_controls(&mut self, controls: &Self) {
        *self = Self::of(self.0 + controls.0);
    }
}

impl ActionField for Stick {
    #[cfg(feature = "dev")]
    const DEV_KIND: &'static str = "stick";

    #[cfg(feature = "dev")]
    fn dev_control(&mut self, edit: &crate::dev::ActionEdit) -> Result<crate::dev::ActionEdit> {
        let (x, y) = edit.direction()?;
        *self = Self::toward(vec2(x, y));
        Ok(if x == 0.0 && y == 0.0 {
            crate::dev::ActionEdit::Release
        } else {
            *edit
        })
    }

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
    fn combine_controls(&mut self, controls: &Self) {
        *self = Self::toward(self.0 + controls.0);
    }
}

impl ActionField for Heading {
    #[cfg(feature = "dev")]
    const DEV_KIND: &'static str = "heading";

    #[cfg(feature = "dev")]
    fn dev_control(&mut self, edit: &crate::dev::ActionEdit) -> Result<crate::dev::ActionEdit> {
        use crate::dev::ActionEdit;

        let angle = match *edit {
            ActionEdit::Release => {
                *self = Self::default();
                return Ok(ActionEdit::Release);
            }
            ActionEdit::Heading { angle } => angle,
            _ => Angle::turns(edit.direction()?.0),
        };
        *self = Self::of(angle);
        // An angle is a position, not a held direction, even at zero turns.
        Ok(ActionEdit::Heading { angle })
    }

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
    // An angle is a position and two cannot be added: a heading the test steered stands in for
    // the screen's.
    fn combine_controls(&mut self, controls: &Self) {
        if *controls != Self::default() {
            *self = *controls;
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
///
/// ```
/// use thrum::{Actions, Button, Inputs, Player};
/// #[derive(Actions)] struct Controls { #[bind(Key::Space)] jump: Button }
/// fn rule(input: Inputs<'_, Controls>) -> bool { input.of(Player::FIRST).jump.held }
/// ```
pub struct Inputs<'a, A: Actions> {
    roster: &'a Roster,
    values: &'a [A; SEAT_COUNT],
    idle: &'a A,
    #[cfg(feature = "dev")]
    read: Option<&'a std::sync::atomic::AtomicU16>,
}

impl<A: Actions> Inputs<'_, A> {
    /// Read this player's action fields. A player who has left reads as idle.
    ///
    /// ```
    /// use thrum::{Actions, Button, Inputs, Player};
    /// #[derive(Actions)] struct Controls { #[bind(Key::Space)] jump: Button }
    /// fn held(input: Inputs<'_, Controls>) -> bool { input.of(Player::FIRST).jump.held }
    /// ```
    pub fn of(&self, player: Player) -> &A {
        if self.roster.get(player).is_some() {
            #[cfg(feature = "dev")]
            if let Some(read) = self.read {
                read.fetch_or(1 << player.seat(), std::sync::atomic::Ordering::Relaxed);
            }
            &self.values[player.seat()]
        } else {
            self.idle
        }
    }

    /// Read the action maps in seat order.
    ///
    /// ```
    /// use thrum::{Actions, Button, Inputs, Player};
    /// #[derive(Actions)] struct Controls { #[bind(Key::Space)] jump: Button }
    /// fn occupied(input: Inputs<'_, Controls>) -> usize { input.iter().count() }
    /// ```
    pub fn iter(&self) -> impl Iterator<Item = (Player, &A)> {
        Players(self.roster)
            .iter()
            .map(|player| (player, self.of(player)))
    }

    /// Check whether any current player satisfies this input predicate.
    ///
    /// ```
    /// use thrum::{Actions, Button, Inputs, Player};
    /// #[derive(Actions)] struct Controls { #[bind(Key::Space)] jump: Button }
    /// fn jump(input: Inputs<'_, Controls>) -> bool { input.any(|map| map.jump.pressed) }
    /// ```
    pub fn any(&self, mut matches: impl FnMut(&A) -> bool) -> bool {
        self.iter().any(|(_, actions)| matches(actions))
    }
}

/// Scratch for the SDK's read-only input adapter.
#[doc(hidden)]
///
/// ```
/// use thrum::{Actions, Button, Inputs, Player};
/// #[derive(Actions)] struct Controls { #[bind(Key::Space)] jump: Button }
/// use thrum::__derive::Param;
/// let _: <Inputs<'static, Controls> as Param>::State = Default::default();
/// ```
pub struct InputRead<A> {
    #[cfg(feature = "dev")]
    read: Option<std::sync::atomic::AtomicU16>,
    values: [A; SEAT_COUNT],
    idle: A,
    roster: Roster,
}

impl<A: Default> Default for InputRead<A> {
    fn default() -> Self {
        Self {
            values: std::array::from_fn(|_| A::default()),
            idle: A::default(),
            #[cfg(feature = "dev")]
            read: None,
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
        #[cfg(feature = "dev")]
        {
            state.read = context
                .candidate
                .trace
                .as_ref()
                .filter(|_| !context.candidate.state.paused())
                .map(|_| std::sync::atomic::AtomicU16::new(0));
        }
        state.roster.clone_from(&context.candidate.state.roster);
        // Nobody reads a seat past the last that is taken.
        let seated = state.roster.seated();
        for (seat, value) in state.values[..seated].iter_mut().enumerate() {
            if context.candidate.state.paused() {
                value.clone_from(&state.idle);
            } else if let Some(input) = context.candidate.state.input.read::<A>(seat) {
                value.clone_from(input);
                if input.changed_by_a_press() {
                    context.candidate.hear_a_hand();
                }
            }
        }
        Ok(())
    }

    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> Inputs<'t, A> {
        Inputs {
            roster: &state.roster,
            values: &state.values,
            idle: &state.idle,
            #[cfg(feature = "dev")]
            read: state.read.as_ref(),
        }
    }

    #[cfg(feature = "dev")]
    fn write(state: &mut Self::State, context: &mut Context<'_, '_>) -> Result {
        if let (Some(read), Some(trace)) = (state.read.take(), &mut context.candidate.trace) {
            for seat in 0..SEAT_COUNT {
                if read.load(std::sync::atomic::Ordering::Relaxed) & (1 << seat) != 0 {
                    trace.read(crate::names::type_name::<A>(), seat);
                }
            }
        }
        Ok(())
    }
}

impl<A: Actions> ReadOnly for Inputs<'_, A> {}

/// Set the action map of a player controlled by a rule.
///
/// ```
/// use thrum::{Actions, Button, Inputs, Player};
/// #[derive(Actions)] struct Controls { #[bind(Key::Space)] jump: Button }
/// fn rule(input: thrum::BotInputs<'_, Controls>, p: Player) -> bool { input.is_bot(p) }
/// ```
pub struct BotInputs<'a, A: Actions>(&'a mut BotInputWrites<A>);

impl<A: Actions> BotInputs<'_, A> {
    /// Whether a rule is responsible for supplying this player's input.
    ///
    /// ```
    /// use thrum::{Actions, Button, Inputs, Player};
    /// #[derive(Actions)] struct Controls { #[bind(Key::Space)] jump: Button }
    /// fn driven(input: thrum::BotInputs<'_, Controls>, p: Player) -> bool { input.is_bot(p) }
    /// ```
    pub fn is_bot(&self, player: Player) -> bool {
        self.0.away.is_bot(Players(&self.0.roster).status(player))
    }

    /// Supply a bot's action map for this tick.
    ///
    /// ```
    /// use thrum::{Actions, Button, Inputs, Player};
    /// #[derive(Actions)] struct Controls { #[bind(Key::Space)] jump: Button }
    /// fn jump(mut input: thrum::BotInputs<'_, Controls>, p: Player) {
    ///     input.set(p, Controls { jump: Button::held(true) });
    /// }
    /// ```
    pub fn set(&mut self, player: Player, input: A) {
        if self.is_bot(player) {
            self.0.values[player.seat()] = Some((player, input));
        }
    }
}

/// Scratch for the SDK's bot input adapter.
#[doc(hidden)]
///
/// ```
/// use thrum::{Actions, Button, Inputs, Player};
/// #[derive(Actions)] struct Controls { #[bind(Key::Space)] jump: Button }
/// use thrum::__derive::Param;
/// let _: <thrum::BotInputs<'static, Controls> as Param>::State = Default::default();
/// ```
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
