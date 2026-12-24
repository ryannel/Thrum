//! One of several, declared as an enum of plain names.

use crate::Data;

/// One of several that a player chooses between: a difficulty, a language, colours for eyes that
/// see fewer of them. Every enum of plain names that derives [`Data`] is one.
///
/// ```
/// use thrum::prelude::*;
/// use thrum::Choice;
/// #[derive(Data, Default, Copy)]
/// enum Difficulty {
///     Easy,
///     #[default]
///     Normal,
///     #[label("As hard as it gets")]
///     VeryHard,
/// }
/// assert_eq!(Difficulty::LABELS, ["Easy", "Normal", "As hard as it gets"]);
/// assert_eq!(Difficulty::default().index(), 1);
/// ```
#[diagnostic::on_unimplemented(
    message = "T0101: `{Self}` is no choice a player can make",
    note = "Declare an enum whose variants have no fields, with #[derive(Data)]: enum Difficulty {{ Easy, Normal, Hard }}.",
    note = "A choice that is the whole of a Screen value is given as &mut *value."
)]
pub trait Choice: Data {
    /// The names in the code, which a player's machine keeps.
    ///
    /// ```
    /// use thrum::{Choice, Data};
    /// #[derive(Data)] enum Pace { Slow, VeryFast }
    /// assert_eq!(Pace::NAMES, ["Slow", "VeryFast"]);
    /// ```
    const NAMES: &'static [&'static str];
    /// What a player reads for each, in the same order.
    ///
    /// ```
    /// use thrum::{Choice, Data};
    /// #[derive(Data)] enum Pace { Slow, VeryFast }
    /// assert_eq!(Pace::LABELS, ["Slow", "Very fast"]);
    /// ```
    const LABELS: &'static [&'static str];

    /// The place of this one among them, from zero.
    ///
    /// ```
    /// use thrum::{Choice, Data};
    /// #[derive(Data)] enum Pace { Slow, Fast }
    /// assert_eq!(Pace::Fast.index(), 1);
    /// ```
    fn index(&self) -> usize;

    /// The one at a place, or the last where there is none.
    ///
    /// ```
    /// use thrum::{Choice, Data};
    /// #[derive(Data)] enum Pace { Slow, Fast }
    /// assert_eq!(Pace::at(0), Pace::Slow);
    /// ```
    fn at(index: usize) -> Self;
}
