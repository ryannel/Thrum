//! The options the engine itself carries out for a player.

/// What a player needs of the engine to play in comfort: the size of the words, how much shakes and
/// flashes, and whether a button is held.
///
/// The engine carries all of it out in a game that has a [`PauseMenu`](crate::PauseMenu) or takes
/// [`Options`](crate::Options). A game that shakes or flashes by a way of its own, such as a shader,
/// reads it here.
///
/// ```
/// use thrum::prelude::*;
/// fn storm(comfort: Screen<Accessibility>) -> f32 { 0.6 * comfort.flashes }
/// ```
#[derive(crate::Settings)]
pub struct Accessibility {
    /// How large the interface is.
    ///
    /// ```
    /// fn read(comfort: thrum::Screen<thrum::Accessibility>) -> thrum::TextSize { comfort.text_size }
    /// ```
    #[choice]
    pub text_size: TextSize,
    /// How much of a camera's shake is shown, from none to all of it.
    ///
    /// ```
    /// fn read(comfort: thrum::Screen<thrum::Accessibility>) -> f32 { comfort.shake }
    /// ```
    #[slider(0.0..=1.0, step = 0.1, default = 1.0, label = "Screen shake")]
    pub shake: f32,
    /// How bright a flash is, from none to all of it.
    ///
    /// ```
    /// fn read(comfort: thrum::Screen<thrum::Accessibility>) -> f32 { comfort.flashes }
    /// ```
    #[slider(0.0..=1.0, step = 0.1, default = 1.0)]
    pub flashes: f32,
    /// How a button marked `#[hold]` works.
    ///
    /// ```
    /// fn read(comfort: thrum::Screen<thrum::Accessibility>) -> thrum::Holding { comfort.hold }
    /// ```
    #[choice(label = "Buttons you hold")]
    pub hold: Holding,
}

/// How large a player wants the interface.
///
/// ```
/// use thrum::Choice;
/// assert_eq!(thrum::TextSize::LABELS, ["Standard", "Large", "Largest"]);
/// ```
#[derive(crate::Data, Default, Copy)]
pub enum TextSize {
    /// The size the game's theme gives it.
    ///
    /// ```
    /// let _ = thrum::TextSize::Standard;
    /// ```
    #[default]
    Standard,
    /// A quarter larger.
    ///
    /// ```
    /// let _ = thrum::TextSize::Large;
    /// ```
    Large,
    /// Half as large again.
    ///
    /// ```
    /// let _ = thrum::TextSize::Largest;
    /// ```
    Largest,
}

impl TextSize {
    #[cfg_attr(
        not(feature = "ui"),
        expect(dead_code, reason = "only a laid-out interface has a size")
    )]
    pub(crate) const fn times(self) -> f32 {
        match self {
            Self::Standard => 1.0,
            Self::Large => 1.25,
            Self::Largest => 1.5,
        }
    }
}

/// How a player works a button that a game reads as held, such as a sprint.
///
/// ```
/// use thrum::Choice;
/// assert_eq!(thrum::Holding::LABELS, ["Hold", "Press once"]);
/// ```
#[derive(crate::Data, Default, Copy)]
pub enum Holding {
    /// It works for as long as it is held.
    ///
    /// ```
    /// let _ = thrum::Holding::Hold;
    /// ```
    #[default]
    Hold,
    /// One press starts it and another ends it.
    ///
    /// ```
    /// let _ = thrum::Holding::PressOnce;
    /// ```
    PressOnce,
}

/// What a player changes about the picture, of which a menu shows what the device can do.
#[derive(crate::Settings)]
pub(crate) struct PictureOptions {
    #[toggle(default = false)]
    pub(crate) full_screen: bool,
    #[choice(label = "Pictures a second")]
    pub(crate) pace: Pace,
    /// The display shows twice the pictures that are drawn, each a refresh later: 8 ms at 120 a second.
    #[toggle(label = "Make up every second picture", default = false)]
    pub(crate) makes_up: bool,
    #[slider(0.0..=1.0, step = 0.05, default = 0.5)]
    pub(crate) brightness: f32,
}

impl PictureOptions {
    /// The stops of exposure a player adds to the game's own: one each way.
    pub(crate) fn stops(&self) -> f32 {
        (self.brightness - 0.5) * 2.0
    }
}

/// How many pictures a second a fast display is given.
#[derive(crate::Data, Default, Copy)]
pub(crate) enum Pace {
    #[default]
    #[label("As many as it can")]
    Display,
    #[label("60, to save power")]
    Sixty,
}
