//! The look action a camera turns with, named without its types so that a camera can keep it.
use std::{
    any::TypeId,
    sync::{Mutex, PoisonError},
};

use crate::{
    Action, Actions, Heading, Player,
    frame::input::{BoundField, DeviceInput, ScreenActions, ScreenInput},
    input::frame::Maps,
};

/// An action a camera can turn with, such as a `Heading`.
///
/// ```
/// use thrum::{Angle, Heading, __derive::CameraLook};
/// let [turn, lift] = Heading::of(Angle::degrees(90)).turn_and_lift();
/// assert!((turn + std::f32::consts::FRAC_PI_2).abs() < 1e-5 && lift == 0.0);
/// ```
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "a camera cannot turn with `{Self}`",
    note = "Name a `Heading` field of the action map, such as `.look(Walk::LOOK)`."
)]
pub trait CameraLook: BoundField + Copy + 'static {
    /// The angles in radians to the left and up.
    ///
    /// ```
    /// use thrum::{Heading, __derive::CameraLook};
    /// assert_eq!(Heading::default().turn_and_lift()[1], 0.0);
    /// ```
    fn turn_and_lift(self) -> [f32; 2];
}

impl CameraLook for Heading {
    /// A heading grows to the right, as a compass bearing does, and a turn about y to the left.
    fn turn_and_lift(self) -> [f32; 2] {
        [-self.angle().turns_f32() * std::f32::consts::TAU, 0.0]
    }
}

trait Source: Sync {
    /// Where this screen's devices have turned the look to now, unless another context has them.
    fn device(&self, input: &ScreenInput) -> Option<[f32; 2]>;
    /// Where the look stood when the last tick was sampled, controls of a test or a tool included.
    fn sampled(&self, maps: &Maps, player: Player) -> Option<[f32; 2]>;
}

struct Named<A, L>(Action<A, L>);

impl<A: Actions, L: CameraLook> Source for Named<A, L> {
    fn device(&self, input: &ScreenInput) -> Option<[f32; 2]> {
        input.binding_epoch(<A as ScreenActions>::CONTEXT)?;
        let mut map = A::default();
        map.sample(&DeviceInput::frame::<A>(input));
        Some((self.0.get_mut)(&mut map).turn_and_lift())
    }

    fn sampled(&self, maps: &Maps, player: Player) -> Option<[f32; 2]> {
        let mut map = maps.read::<A>(player.seat())?.clone();
        Some((self.0.get_mut)(&mut map).turn_and_lift())
    }
}

/// One look action, as a camera keeps it.
#[derive(Clone, Copy)]
pub(crate) struct LiveLook(&'static dyn Source);

impl PartialEq for LiveLook {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::addr_eq(self.0, other.0)
    }
}

impl LiveLook {
    pub(super) fn of<A: Actions, L: CameraLook>(action: Action<A, L>) -> Self {
        // Each action is kept once for the program's life: a scene function can run many times,
        // and a frame function can name its camera again in every picture.
        type Known = (TypeId, usize, LiveLook);
        static LOOKS: Mutex<Vec<Known>> = Mutex::new(Vec::new());

        let kind = TypeId::of::<(A, L)>();
        let field = action.get_mut as usize;
        let mut looks = LOOKS.lock().unwrap_or_else(PoisonError::into_inner);
        let known = looks
            .iter()
            .find_map(|&(known, at, look)| ((known, at) == (kind, field)).then_some(look));
        known.unwrap_or_else(|| {
            let look = Self(Box::leak(Box::new(Named(action))));
            looks.push((kind, field, look));
            look
        })
    }

    /// Remember where the devices stand as a tick samples them.
    pub(crate) fn sample(self, input: &ScreenInput) -> LookSample {
        self.0
            .device(input)
            .map_or(LookSample::Away, LookSample::At)
    }

    /// The look of the picture being drawn: what the last tick sampled, and what the player's
    /// devices have turned since then. `None` while a menu has the player's input.
    pub(crate) fn now(
        self,
        maps: &Maps,
        player: Player,
        input: &ScreenInput,
        last: LookSample,
    ) -> Option<[f32; 2]> {
        let device = self.0.device(input)?;
        let from = match last {
            LookSample::At(at) => at,
            LookSample::Away => return None,
        };
        let sampled = self.0.sampled(maps, player)?;
        Some(std::array::from_fn(|axis| {
            sampled[axis] + device[axis] - from[axis]
        }))
    }
}

/// Where a screen's devices stood when the last tick sampled the look.
#[derive(Clone, Copy)]
pub(crate) enum LookSample {
    /// A menu had the player's input, so the tick read no look.
    Away,
    At([f32; 2]),
}

impl Default for LookSample {
    /// A look starts at zero, and the player has turned it all the way since when no tick has
    /// sampled it.
    fn default() -> Self {
        Self::At([0.0; 2])
    }
}
