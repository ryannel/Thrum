//! How far in a player has gone: a magnification kept by the player's own machine.

use super::{
    ActionField,
    frame::{Admission, Cursor},
};
use crate::{Data, Num, num};

/// How far in a player has gone, sampled by the player's machine: 1 at the start, 2 for everything twice as large.
///
/// The wheel of a mouse, two fingers moving or closing on a trackpad, a pinch on a touch screen, or a key
/// or a stick held over all change it, and it stays where it was left. It stops at the limits of the
/// field's `#[zoom(..)]`, or at a quarter and at four times without one.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(LocalActions)]
/// struct View {
///     #[bind(Mouse::wheel(), Touch::pinch(), Pad::DPAD_Y)]
///     #[zoom(0.5..=4.0)]
///     zoom: Zoom,
/// }
/// fn zoom(view: MyInput<View>, mut camera: Screen<Camera2d>) {
///     camera.rig().zoom = view.zoom.times().f32();
/// }
/// ```
#[derive(Data, Copy)]
pub struct Zoom(Num);

impl Default for Zoom {
    fn default() -> Self {
        Self(Num::ONE)
    }
}

impl Zoom {
    /// How many times larger things are to be drawn.
    ///
    /// ```
    /// assert_eq!(thrum::Zoom::default().times(), thrum::Num::ONE);
    /// ```
    pub fn times(self) -> Num {
        self.0
    }

    /// A zoom of so many times, as a test steers it or a bot's map holds it.
    ///
    /// ```
    /// assert_eq!(thrum::Zoom::of(3).times(), 3);
    /// assert!(thrum::Zoom::of(-1).times() > 0);
    /// ```
    pub fn of(times: impl Into<Num>) -> Self {
        Self(times.into().clamp(num(LEAST), num(MOST)))
    }
}

/// No limit reaches past these.
const LEAST: f32 = 1.0 / 256.0;
const MOST: f32 = 256.0;

/// How far a `Zoom` goes out and in.
///
/// ```
/// use thrum::__derive::ZoomLimits;
/// assert_eq!(ZoomLimits::DEFAULT, ZoomLimits::new(0.25, 4.0));
/// ```
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZoomLimits {
    low: f32,
    high: f32,
}

impl ZoomLimits {
    /// The limits of a `Zoom` with no `#[zoom(..)]`.
    ///
    /// ```
    /// let _ = thrum::__derive::ZoomLimits::DEFAULT;
    /// ```
    pub const DEFAULT: Self = Self::new(0.25, 4.0);

    /// Stop between two magnifications, which the derive has checked.
    ///
    /// ```
    /// let _ = thrum::__derive::ZoomLimits::new(1.0, 8.0);
    /// ```
    pub const fn new(low: f32, high: f32) -> Self {
        Self { low, high }
    }

    /// Stop a device's zoom at the nearer limit.
    pub(crate) fn hold(self, times: f64) -> f64 {
        times.clamp(f64::from(self.low), f64::from(self.high))
    }
}

impl ActionField for Zoom {
    #[cfg(feature = "dev")]
    const DEV_KIND: &'static str = "zoom";

    /// Steer its `x` to so many times.
    #[cfg(feature = "dev")]
    fn dev_control(
        &mut self,
        edit: &crate::dev::ActionEdit,
    ) -> crate::Result<crate::dev::ActionEdit> {
        use crate::dev::ActionEdit;

        let times = match *edit {
            ActionEdit::Release => {
                *self = Self::default();
                return Ok(ActionEdit::Release);
            }
            ActionEdit::Zoom { times } => times,
            _ => edit.direction()?.0,
        };
        if times <= 0.0 {
            return Err(crate::Error::invalid(
                "dev input",
                "a zoom is steered to how many times larger things are drawn, which is more than 0",
            ));
        }
        *self = Self::of(num(times));
        // Like an aim, it is a place and not a held direction.
        Ok(ActionEdit::Zoom { times })
    }

    const AXIS_BITS: usize = 0;
    const ACTION_BYTES: usize = 4;

    fn pack(&self, cursor: &mut Cursor<'_>) {
        cursor.put_action(self.0.float().to_bits().to_le_bytes());
    }

    fn unpack(&mut self, cursor: &mut Cursor<'_>) {
        let times = f32::from_bits(u32::from_le_bytes(cursor.take_action()));
        // It comes over the wire, so it may be no number at all.
        *self = if times.is_finite() {
            Self::of(num(times))
        } else {
            Self::default()
        };
    }

    fn admit(&mut self, sample: &Self, _: &mut Self, admission: Admission) {
        if matches!(admission, Admission::Sample | Admission::Bot) {
            *self = *sample;
        }
    }

    fn limit_zoom(&mut self, limits: ZoomLimits) {
        self.0 = self.0.clamp(num(limits.low), num(limits.high));
    }

    // As for an aim: a zoom the test steered stands in for the screen's.
    fn combine_controls(&mut self, controls: &Self) {
        if *controls != Self::default() {
            *self = *controls;
        }
    }
}
