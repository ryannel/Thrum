//! The one description of how a game's interface looks: its colours, corners, border, padding and type.

use super::Skin;
use crate::Color;

/// How every panel, button, prompt, bar and line of text in a game's interface looks.
///
/// A game that sets no theme has [`Theme::new`]. Name only what should differ, once, on the game.
/// Lengths are in points, sixteen of which are the height of ordinary text, so they keep their
/// proportion on a phone, a laptop and a television.
///
/// ```
/// use thrum::prelude::*;
/// let game = Game::new("Rollaway")
///     .theme(Theme::new().accent(Color::hex(0xffb03a)).corner(4.0))
///     .scene(|_: &mut Scene| {});
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct Theme {
    pub(crate) ink: Color,
    pub(crate) accent: Color,
    pub(crate) panel: Color,
    pub(crate) border: Color,
    pub(crate) border_width: f32,
    pub(crate) corner: f32,
    pub(crate) padding: f32,
    pub(crate) scale: f32,
    pub(crate) font: Option<Face>,
    pub(crate) heading: Option<Face>,
    pub(crate) skins: Skins,
}

/// The pictures a theme draws its frames with, where it has any.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Skins {
    pub(crate) panel: Option<Skin>,
    pub(crate) button: Option<Skin>,
    pub(crate) slot: Option<Skin>,
}

/// The bytes of a font file. They print as their length.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Face(pub(crate) &'static [u8]);

impl std::fmt::Debug for Face {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "font of {} bytes", self.0.len())
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::new()
    }
}

impl Theme {
    /// The look a game has until it says otherwise: pale text on dark, slightly clear panels with
    /// round corners and a thin light border, and a sky-blue accent.
    ///
    /// ```
    /// assert_eq!(thrum::Theme::new(), thrum::Theme::default());
    /// ```
    pub const fn new() -> Self {
        Self {
            ink: Color::rgb(0.94, 0.97, 1.0),
            accent: Color::rgb(0.09, 0.50, 0.90),
            panel: Color::rgba(0.008, 0.015, 0.030, 0.90),
            border: Color::rgba(0.80, 0.90, 1.0, 0.11),
            border_width: 1.0,
            corner: 10.0,
            padding: 14.0,
            scale: 1.0,
            font: None,
            heading: None,
            skins: Skins {
                panel: None,
                button: None,
                slot: None,
            },
        }
    }

    /// What a panel is made of: the colour it is drawn in, and the picture. A picture has its own.
    #[cfg(all(
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) fn ground(&self) -> ([f32; 4], Option<Skin>) {
        match self.skins.panel {
            Some(skin) => ([1.0; 4], Some(skin)),
            None => (linear(self.panel), None),
        }
    }

    /// The colour of text that names none. A card's second line is the same colour, fainter.
    ///
    /// ```
    /// let theme = thrum::Theme::new().ink(thrum::Color::hex(0xfff6e6));
    /// ```
    pub const fn ink(mut self, color: Color) -> Self {
        self.ink = color;
        self
    }

    /// The colour of what is alive: the chosen button and the filled part of a bar. Text on it
    /// turns dark or pale, whichever reads.
    ///
    /// ```
    /// let theme = thrum::Theme::new().accent(thrum::Color::hex(0xffb03a));
    /// ```
    pub const fn accent(mut self, color: Color) -> Self {
        self.accent = color;
        self
    }

    /// The colour of the panels behind text, its alpha their opacity. Text over play needs a panel
    /// that is nearly opaque to read against a bright sky.
    ///
    /// ```
    /// let theme = thrum::Theme::new().panel(thrum::Color::hex(0x10233f));
    /// ```
    pub const fn panel(mut self, color: Color) -> Self {
        self.panel = color;
        self
    }

    /// Draw panels with this picture, whose edges keep their width, in place of a plain colour, a
    /// line and round corners. It is drawn as it was painted. Leave room for its edge with
    /// [`Theme::padding`]. Until the game's art has arrived the plain panel stands in for it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const WOOD: Skin = Skin::new(SpriteAsset::new("frames/wood"), 12.0);
    /// let theme = Theme::new().panel_skin(WOOD).padding(18.0);
    /// ```
    pub const fn panel_skin(mut self, skin: Skin) -> Self {
        self.skins.panel = Some(skin);
        self
    }

    /// Draw buttons, cards and tiles with this picture. One that is chosen has a line of the accent
    /// round it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const PLANK: Skin = Skin::new(SpriteAsset::new("frames/plank"), 8.0);
    /// let theme = Theme::new().button_skin(PLANK);
    /// ```
    pub const fn button_skin(mut self, skin: Skin) -> Self {
        self.skins.button = Some(skin);
        self
    }

    /// Draw the slots of a hotbar or an inventory with this picture.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const WELL: Skin = Skin::new(SpriteAsset::new("frames/well"), 6.0);
    /// let theme = Theme::new().slot_skin(WELL);
    /// ```
    pub const fn slot_skin(mut self, skin: Skin) -> Self {
        self.skins.slot = Some(skin);
        self
    }

    /// The line round panels and buttons, in points. A width of 0 draws none.
    ///
    /// ```
    /// let theme = thrum::Theme::new().border(2.0, thrum::Color::hex(0xffd9a0));
    /// ```
    pub const fn border(mut self, width: f32, color: Color) -> Self {
        self.border_width = length(width, 0.0);
        self.border = color;
        self
    }

    /// How round the corners of panels and buttons are, in points. 0 is square, and more than half
    /// a button's height makes it a pill.
    ///
    /// ```
    /// let square = thrum::Theme::new().corner(0.0);
    /// ```
    pub const fn corner(mut self, points: f32) -> Self {
        self.corner = length(points, 0.0);
        self
    }

    /// The space between a panel's edge and its text, in points. A menu's panel has half as much again.
    ///
    /// ```
    /// let roomy = thrum::Theme::new().padding(20.0);
    /// ```
    pub const fn padding(mut self, points: f32) -> Self {
        self.padding = length(points, 0.0);
        self
    }

    /// Draw the whole interface this many times larger, from a half to three. Offer it as a setting
    /// for players who need larger text.
    ///
    /// ```
    /// let large = thrum::Theme::new().scale(1.25);
    /// ```
    pub const fn scale(mut self, times: f32) -> Self {
        self.scale = length(times, 1.0).clamp(0.5, 3.0);
        self
    }

    /// Set every text in this font, a TrueType or OpenType file kept with the game. Titles and
    /// button labels take it too, drawn a little heavier, unless [`Theme::heading_font`] names
    /// another. A file that is not a font is refused when the game starts, and a text with a
    /// character the font lacks is set in the SDK's own.
    ///
    /// ```
    /// # const NUNITO: &[u8] = &[];
    /// // const NUNITO: &[u8] = include_bytes!("../assets/Nunito.ttf");
    /// let theme = thrum::Theme::new().font(NUNITO);
    /// ```
    pub const fn font(mut self, file: &'static [u8]) -> Self {
        self.font = Some(Face(file));
        self
    }

    /// Set titles, banners, button labels and keys in this font, as it is drawn in the file.
    ///
    /// ```
    /// # const BUNGEE: &[u8] = &[];
    /// // const BUNGEE: &[u8] = include_bytes!("../assets/Bungee.ttf");
    /// let theme = thrum::Theme::new().heading_font(BUNGEE);
    /// ```
    pub const fn heading_font(mut self, file: &'static [u8]) -> Self {
        self.heading = Some(Face(file));
        self
    }
}

const fn length(value: f32, otherwise: f32) -> f32 {
    if value.is_finite() && value >= 0.0 {
        value
    } else {
        otherwise
    }
}

/// A colour's linear channels.
pub(crate) fn linear(color: Color) -> [f32; 4] {
    color.0.map(crate::Num::float)
}
