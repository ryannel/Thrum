//! What the window a game is shown in can do, and what the game asks of it.

/// The window or the page as this screen knows it.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one thing that a window can do, or one that is asked of it"
)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Window {
    /// Whether it fills the screen, or nothing where that is not the game's to say.
    pub(crate) full_screen: Option<bool>,
    /// Whether the display shows more than sixty pictures a second, and can show fewer.
    pub(crate) paces: bool,
    /// Whether a picture can be made up between each two that are drawn.
    pub(crate) makes_up: bool,
    /// Whether the player closes the game from its menu.
    pub(crate) closes: bool,
    /// Whether the picture has a brightness of its own: that of a 3D game.
    pub(crate) lit: bool,
    /// Whether a frame function can shake a camera.
    pub(crate) shakes: bool,
    /// The player asked to leave the game.
    pub(crate) leaves: bool,
}
