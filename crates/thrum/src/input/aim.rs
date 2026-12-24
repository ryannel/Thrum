//! Where a player looks: a turn and a lift, kept by the player's own machine.

use super::{ActionField, Admission, Cursor};
#[cfg(feature = "dev")]
use crate::Result;
use crate::{Angle, Data, Rot3, Vec2, Vec3, num, vec3};

/// How far an `Aim` and a view look up or down without limits of their own, in degrees: short of
/// straight up, where a view has no upright.
pub(crate) const STEEPEST: f32 = 89.0;

/// Where a player looks: a turn to either side and a lift up or down, sampled by the player's machine.
///
/// It sits beside `Heading` for a view that also looks up and down. `yaw` goes round without a
/// seam, zero facing along −z and a positive angle turning left. `pitch` is positive looking up and
/// stops at the limits of the field's `#[aim(pitch = ..)]`, or 89 degrees either way without one.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Actions)]
/// pub struct Walk {
///     #[bind(Mouse::look(), Pad::RIGHT_STICK, Touch::look())]
///     #[aim(pitch = -80.0..=80.0)]
///     pub look: Aim,
/// }
/// fn walk(at: &mut Transform3d, input: &Walk) { at.rotation = input.look.rotation(); }
/// ```
#[derive(Data, Copy, Default)]
pub struct Aim {
    /// The turn about the upward axis.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Aim::of(Angle::degrees(90), Angle::ZERO).yaw, Angle::degrees(90));
    /// ```
    pub yaw: Angle,
    /// The lift above the horizon, or below it for a negative angle.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Aim::of(Angle::ZERO, Angle::degrees(-30)).pitch, Angle::degrees(-30));
    /// ```
    pub pitch: Angle,
}

impl Aim {
    /// Look along the given turn and lift.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let aim = Aim::of(Angle::degrees(90), Angle::degrees(30));
    /// assert!(aim.direction().y > 0.49);
    /// ```
    pub const fn of(yaw: Angle, pitch: Angle) -> Self {
        Self { yaw, pitch }
    }

    /// The unit vector the player looks along, which a shot follows.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Aim::default().direction(), vec3(0, 0, -1));
    /// ```
    pub fn direction(self) -> Vec3 {
        let level = self.yaw.direction_xz() * self.pitch.cos();
        vec3(level.x, self.pitch.sin(), level.z)
    }

    /// The level unit vector the player faces, which walking follows whatever the pitch.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let aim = Aim::of(Angle::ZERO, Angle::degrees(60));
    /// assert_eq!(aim.direction_xz(), vec3(0, 0, -1));
    /// ```
    pub fn direction_xz(self) -> Vec3 {
        self.yaw.direction_xz()
    }

    /// The level way a push of a stick means to a player who looks along this aim: up is ahead,
    /// and right is to the right. It is as long as the push.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Actions)]
    /// struct Walk {
    ///     #[bind(Keys::WASD, Pad::LEFT_STICK)]
    ///     go: Stick,
    ///     #[bind(Mouse::look(), Pad::RIGHT_STICK)]
    ///     look: Aim,
    /// }
    /// fn walk(at: &mut Transform3d, walk: &Walk, tick: Tick) {
    ///     at.position += walk.look.walk(walk.go) * (tick.dt() * 5);
    /// }
    /// ```
    pub fn walk(self, push: impl Into<Vec2>) -> Vec3 {
        let push = push.into();
        let ahead = self.direction_xz();
        ahead * push.y + ahead.right() * push.x
    }

    /// The rotation that faces along this aim, with no roll.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let aim = Aim::of(Angle::degrees(90), Angle::ZERO);
    /// assert_eq!(aim.rotation(), Rot3::about_y(Angle::degrees(90)));
    /// ```
    pub fn rotation(self) -> Rot3 {
        Rot3::yaw_pitch(self.yaw, self.pitch)
    }

    /// The aim lifted by an angle, or lowered by a negative one: the way a shot flies from a gun
    /// that has climbed. It stops at 89 degrees either way, as a camera turned by
    /// [`Camera3d::pitch`](crate::Camera3d#structfield.pitch) does.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let aim = Aim::of(Angle::ZERO, Angle::degrees(20)).lifted(Angle::degrees(5));
    /// assert!((aim.pitch.sin() - Angle::degrees(25).sin()).abs() < 0.001);
    /// assert_eq!(aim.lifted(Angle::degrees(170)).pitch, Angle::degrees(89));
    /// ```
    #[must_use]
    pub fn lifted(self, by: Angle) -> Self {
        let most = num(STEEPEST) / 360;
        let pitch = self.pitch.signed_turns() + by.signed_turns();
        Self {
            pitch: Angle::turns(pitch.max(-most).min(most)),
            ..self
        }
    }

    pub(crate) fn within(self, limits: AimLimits) -> Self {
        Self {
            pitch: limits.hold(self.pitch),
            ..self
        }
    }
}

/// How far an `Aim` looks down and up, in degrees.
///
/// ```
/// use thrum::__derive::AimLimits;
/// assert_eq!(AimLimits::DEFAULT, AimLimits::new(-89.0, 89.0));
/// ```
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AimLimits {
    low: f32,
    high: f32,
}

impl AimLimits {
    /// The limits of an `Aim` with no `#[aim(..)]`: short of straight up and down, where a view
    /// has no upright.
    ///
    /// ```
    /// let _ = thrum::__derive::AimLimits::DEFAULT;
    /// ```
    pub const DEFAULT: Self = Self::new(-STEEPEST, STEEPEST);

    /// Stop between two pitches in degrees, which the derive has checked.
    ///
    /// ```
    /// let _ = thrum::__derive::AimLimits::new(-35.0, 65.0);
    /// ```
    pub const fn new(low: f32, high: f32) -> Self {
        Self { low, high }
    }

    /// Stop a pitch at the nearer limit.
    fn hold(self, pitch: Angle) -> Angle {
        let turn = pitch.signed_turns();
        let (low, high) = (num(self.low) / 360, num(self.high) / 360);
        if turn < low {
            Angle::degrees(num(self.low))
        } else if turn > high {
            Angle::degrees(num(self.high))
        } else {
            pitch
        }
    }

    /// Stop a device's pitch in degrees at the limits.
    pub(crate) fn hold_degrees(self, pitch: f64) -> f64 {
        pitch.clamp(f64::from(self.low), f64::from(self.high))
    }
}

impl ActionField for Aim {
    #[cfg(feature = "dev")]
    const DEV_KIND: &'static str = "aim";

    #[cfg(feature = "dev")]
    fn dev_control(&mut self, edit: &crate::dev::ActionEdit) -> Result<crate::dev::ActionEdit> {
        use crate::dev::ActionEdit;

        let aim = match *edit {
            ActionEdit::Release => {
                *self = Self::default();
                return Ok(ActionEdit::Release);
            }
            ActionEdit::Aim { aim } => aim,
            _ => {
                let (yaw, pitch) = edit.direction()?;
                Self::of(Angle::turns(yaw), Angle::turns(pitch))
            }
        };
        *self = aim;
        // Like a heading, an aim is a position and not a held direction, even at zero.
        Ok(ActionEdit::Aim { aim })
    }

    const AXIS_BITS: usize = 0;
    const ACTION_BYTES: usize = 8;

    fn pack(&self, cursor: &mut Cursor<'_>) {
        cursor.put_action(self.yaw.input_bits().to_le_bytes());
        cursor.put_action(self.pitch.input_bits().to_le_bytes());
    }

    fn unpack(&mut self, cursor: &mut Cursor<'_>) {
        self.yaw = Angle::from_input_bits(u32::from_le_bytes(cursor.take_action()));
        self.pitch = Angle::from_input_bits(u32::from_le_bytes(cursor.take_action()));
    }

    fn admit(&mut self, sample: &Self, _: &mut Self, admission: Admission) {
        if matches!(admission, Admission::Sample | Admission::Bot) {
            *self = *sample;
        }
    }

    fn limit(&mut self, limits: AimLimits) {
        *self = self.within(limits);
    }

    // As for a heading: an aim the test steered stands in for the screen's.
    fn combine_controls(&mut self, controls: &Self) {
        if *controls != Self::default() {
            *self = *controls;
        }
    }
}
