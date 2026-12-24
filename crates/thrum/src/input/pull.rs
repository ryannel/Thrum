//! An action that is pulled or pressed only one way: a pedal, a throttle, a bowstring.

use std::ops::{Deref, Mul};

use super::{
    ActionField,
    frame::{Admission, Cursor},
};
use crate::{Data, Num};

/// An action pulled one way, from 0 to 1: a pedal, a throttle, a bowstring.
///
/// A trigger gives how far it is pulled. A key, a pad's button or a button on the screen gives all
/// of it while it is down.
/// ```
/// use thrum::prelude::*;
/// #[derive(Actions)]
/// struct Drive {
///     #[bind(Key::W, Pad::RIGHT_TRIGGER)] gas: Pull,
///     #[bind(Key::S, Pad::LEFT_TRIGGER)] brake: Pull,
/// }
/// assert_eq!(Pull::of(2) * num(3.0), num(3.0));
/// ```
#[derive(Data, Copy, Default)]
pub struct Pull(Num);

impl Pull {
    /// Clamp a value to a pull's range.
    ///
    /// ```
    /// assert_eq!(*thrum::Pull::of(-1), thrum::Num::ZERO);
    /// ```
    pub fn of(value: impl Into<Num>) -> Self {
        Self(value.into().clamp(Num::ZERO, Num::ONE))
    }
}

impl Deref for Pull {
    type Target = Num;

    fn deref(&self) -> &Num {
        &self.0
    }
}

impl From<Pull> for Num {
    fn from(value: Pull) -> Self {
        value.0
    }
}

impl PartialEq<Num> for Pull {
    fn eq(&self, other: &Num) -> bool {
        self.0 == *other
    }
}

impl PartialOrd<Num> for Pull {
    fn partial_cmp(&self, other: &Num) -> Option<std::cmp::Ordering> {
        self.0.partial_cmp(other)
    }
}

impl<T: Into<Num>> Mul<T> for Pull {
    type Output = Num;

    fn mul(self, scale: T) -> Num {
        self.0 * scale.into()
    }
}

/// The steps between nothing and all of a pull, as a frame carries it.
const STEPS: i32 = 255;

impl ActionField for Pull {
    #[cfg(feature = "dev")]
    const DEV_KIND: &'static str = "pull";

    /// Hold it as a button is held, or steer its `x` to pull it part of the way.
    #[cfg(feature = "dev")]
    fn dev_control(
        &mut self,
        edit: &crate::dev::ActionEdit,
    ) -> crate::Result<crate::dev::ActionEdit> {
        use crate::dev::ActionEdit;

        *self = match edit {
            ActionEdit::Hold { .. } => Self(Num::ONE),
            ActionEdit::Release => Self::default(),
            _ => Self::of(edit.direction()?.0),
        };
        Ok(if self.0 == Num::ZERO {
            ActionEdit::Release
        } else {
            *edit
        })
    }

    const AXIS_BITS: usize = 8;
    const ACTION_BYTES: usize = 0;

    fn pack(&self, cursor: &mut Cursor<'_>) {
        let steps = (self.0 * Num::from(STEPS)).round().to_i32();
        cursor.put_bits(8, u64::try_from(steps).expect("a pull is in range"));
    }

    fn unpack(&mut self, cursor: &mut Cursor<'_>) {
        let steps = i32::try_from(cursor.take_bits(8)).expect("8-bit pull");
        self.0 = Num::from(steps) / Num::from(STEPS);
    }

    fn admit(&mut self, sample: &Self, _: &mut Self, admission: Admission) {
        match admission {
            Admission::Sample | Admission::Bot => *self = *sample,
            Admission::Neutral => *self = Self::default(),
            Admission::Repeat => {}
        }
    }

    fn combine_controls(&mut self, controls: &Self) {
        self.0 = self.0.max(controls.0);
    }
}
