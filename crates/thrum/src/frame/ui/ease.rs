//! Values that take a moment to arrive, for things that move and fade.

use std::collections::HashMap;

use super::{Ui, key_id, nest::sound};

/// How long most of the way takes, in seconds.
const TIME: f32 = 0.07;
/// How little is left when the rest is dropped.
const REST: f32 = 0.002;

/// The values on their way, by the names a game gives them.
#[derive(Default)]
pub(crate) struct Eased(HashMap<u64, Value>);

struct Value {
    at: f32,
    to: f32,
    /// How far it had to go when it was last given somewhere new, so that a long way and a short one
    /// end together.
    far: f32,
    asked: bool,
}

impl Eased {
    /// Go on by a picture's time. What the last picture did not ask for is forgotten.
    pub(super) fn pass(&mut self, dt: f32) {
        self.0.retain(|_, value| std::mem::take(&mut value.asked));
        for value in self.0.values_mut() {
            value.at = toward(value.at, value.to, dt);
            if (value.to - value.at).abs() <= REST * value.far {
                value.at = value.to;
            }
        }
    }

    fn ask(&mut self, key: u64, from: f32, to: f32) -> f32 {
        let value = self.0.entry(key).or_insert(Value {
            at: from,
            to: from,
            far: 0.0,
            asked: false,
        });
        if value.to.to_bits() != to.to_bits() {
            value.to = to;
            value.far = (to - value.at).abs();
        }
        value.asked = true;
        value.at
    }
}

/// A step of `dt` seconds on the way to a value, quick at first and gentle at its end.
pub(crate) fn toward(at: f32, to: f32, dt: f32) -> f32 {
    (to - at).mul_add(1.0 - (-dt.max(0.0) / TIME).exp(), at)
}

impl Ui<'_> {
    /// A number on its way to `to`, for something that slides, fades or grows: it starts there and,
    /// when `to` is another, takes about a third of a second to follow, quick at first. The name
    /// tells it from others. It is only for the picture, so the rules never wait for it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn bag(mut ui: Ui, open: Screen<bool>) {
    ///     let out = ui.ease("bag", if *open { 1.0 } else { 0.0 });
    ///     if out > 0.0 {
    ///         ui.at([1.0, 0.5], |ui| ui.text("Bag")).alpha(out).offset([80.0 * (1.0 - out), 0.0]);
    ///     }
    /// }
    /// ```
    pub fn ease(&mut self, name: impl std::fmt::Debug, to: f32) -> f32 {
        let to = sound(to, 0.0);
        let key = key_id(("ease", format!("{name:?}")));
        self.state.borrow_mut().eased.ask(key, to, to)
    }

    /// How far something new has come in: 0 in the first picture that asks, and 1 about a third of a
    /// second later. It starts again when a picture has not asked.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn title(mut ui: Ui) {
    ///     let new = ui.arriving("title");
    ///     ui.at([0.5, 0.2], |ui| ui.banner("Rollaway")).alpha(new).offset([0.0, 24.0 * (new - 1.0)]);
    /// }
    /// ```
    pub fn arriving(&mut self, name: impl std::fmt::Debug) -> f32 {
        let key = key_id(("arriving", format!("{name:?}")));
        self.state.borrow_mut().eased.ask(key, 0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_goes_all_the_way_and_is_forgotten_when_nobody_asks() {
        let mut eased = Eased::default();
        assert_eq!(eased.ask(1, 5.0, 5.0).to_bits(), 5.0_f32.to_bits());
        assert_eq!(eased.ask(2, 0.0, 1.0).to_bits(), 0.0_f32.to_bits());
        let mut last = 0.0;
        let mut pictures = 0;
        while last < 1.0 {
            eased.pass(1.0 / 60.0);
            let now = eased.ask(2, 0.0, 1.0);
            assert!(now > last, "{now} {last}");
            (last, pictures) = (now, pictures + 1);
        }
        assert!((15..35).contains(&pictures), "{pictures}");
        eased.pass(0.1);
        eased.pass(0.1);
        assert_eq!(eased.ask(2, 0.0, 1.0).to_bits(), 0.0_f32.to_bits());
    }
}
