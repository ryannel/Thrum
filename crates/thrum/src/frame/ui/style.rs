//! A style on interface text: a colour, an opacity, an alignment, a size, tabular digits and a panel.
//!
//! A style is what a frame function describes for one picture. It is kept with the text in this screen's
//! description, and the interface adapter turns the resolved look into marks and plates. What a style
//! does not say, the game's theme and the text's place do.

use crate::{Color, SpriteAsset};

use super::{
    Rank,
    theme::{Theme, linear},
};

/// How a line of interface text looks: its colour, opacity, alignment, size, digits and panel.
///
/// A style lasts one picture. A frame function that sets the opacity from a clock fades a line in
/// or out; what takes no style is drawn as before.
///
/// ```
/// use thrum::prelude::*;
/// fn story(mut ui: Ui, frame: Frame, shown: Screen<'_, Timer>) {
///     let line = Style::new().align(Align::Center).panel(Panel::None);
///     ui.bottom_center(|ui| ui.text("The tide came in.").style(line.alpha(frame.fraction(&*shown))));
/// }
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Style {
    pub(crate) color: Option<Color>,
    pub(crate) alpha: Option<f32>,
    pub(crate) align: Option<Align>,
    pub(crate) size: Option<Size>,
    pub(crate) tabular: Option<bool>,
    pub(crate) panel: Option<Panel>,
}

/// Where a line of interface text sits across its place: the run's advance box at the left edge,
/// in the centre or at the right edge.
///
/// ```
/// let centred = thrum::Style::new().align(thrum::Align::Center);
/// ```
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum Align {
    /// Against the left edge of its place, as text with no style is at the sides of the screen.
    ///
    /// ```
    /// let _ = thrum::Style::new().align(thrum::Align::Left);
    /// ```
    #[default]
    Left,
    /// In the centre of its place, as text with no style is in the middle column, a modal and a page.
    ///
    /// ```
    /// let _ = thrum::Style::new().align(thrum::Align::Center);
    /// ```
    Center,
    /// Against the right edge of its place.
    ///
    /// ```
    /// let _ = thrum::Style::new().align(thrum::Align::Right);
    /// ```
    Right,
}

/// The size of a line of interface text, from a scale made to be used together.
///
/// Sizes are in points, sixteen of which are the height of ordinary text. A point grows with the
/// picture, so text takes the same share of a phone, a laptop and a television, and never falls
/// below what reads on the display in hand. A banner or a poster too wide for the picture is drawn
/// smaller, down to the size of a title, before it wraps.
///
/// ```
/// let heading = thrum::Style::new().size(thrum::Size::Title);
/// ```
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum Size {
    /// A footnote or a credit, 13 points.
    ///
    /// ```
    /// let _ = thrum::Style::new().size(thrum::Size::Small);
    /// ```
    Small,
    /// The size of `ui.text`, 16 points.
    ///
    /// ```
    /// let _ = thrum::Style::new().size(thrum::Size::Text);
    /// ```
    Text,
    /// A line to read first, such as a score, 20 points.
    ///
    /// ```
    /// let _ = thrum::Style::new().size(thrum::Size::Large);
    /// ```
    Large,
    /// The size of `ui.title`, 28 points and heavier.
    ///
    /// ```
    /// let _ = thrum::Style::new().size(thrum::Size::Title);
    /// ```
    Title,
    /// The size of `ui.banner`, 56 points and heavier: a level's name, a win.
    ///
    /// ```
    /// let _ = thrum::Style::new().size(thrum::Size::Banner);
    /// ```
    Banner,
    /// The size of a page's title, 96 points and heavier: the name of the game.
    ///
    /// ```
    /// let _ = thrum::Style::new().size(thrum::Size::Poster);
    /// ```
    Poster,
}

impl Size {
    /// The em's height in points.
    #[cfg(all(
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) const fn points(self) -> f64 {
        match self {
            Self::Small => 13.0,
            Self::Text => 16.0,
            Self::Large => 20.0,
            Self::Title => 28.0,
            Self::Banner => 56.0,
            Self::Poster => 96.0,
        }
    }

    /// Whether this size stands on the scene by itself, without a panel.
    pub(crate) const fn display(self) -> bool {
        matches!(self, Self::Banner | Self::Poster)
    }
}

/// What is drawn behind a line of interface text in place of the theme's panel.
///
/// ```
/// let over_the_scene = thrum::Style::new().panel(thrum::Panel::None);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Panel {
    /// Nothing: the scene shows around the text, which casts a soft shadow so that it still reads.
    ///
    /// ```
    /// let _ = thrum::Style::new().panel(thrum::Panel::None);
    /// ```
    None,
    /// A panel of this colour, blended at the colour's own opacity.
    ///
    /// ```
    /// let _ = thrum::Style::new().panel(thrum::Panel::Color(thrum::Color::rgba(0.0, 0.0, 0.0, 0.5)));
    /// ```
    Color(
        /// The panel's colour, its alpha the panel's opacity.
        ///
        /// ```
        /// let thrum::Panel::Color(colour) = thrum::Panel::Color(thrum::Color::WHITE) else { return };
        /// assert_eq!(colour, thrum::Color::WHITE);
        /// ```
        Color,
    ),
    /// The theme's own panel, for a box or a label that would stand on the scene.
    ///
    /// ```
    /// let _ = thrum::Panel::Theme;
    /// ```
    Theme,
    /// A picture stretched round it, whose edges keep their width.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const PAPER: Skin = Skin::new(SpriteAsset::new("frames/paper"), 12.0);
    /// fn note(mut ui: Ui) { ui.at([0.5, 0.4], |ui| ui.text("Meet me at dusk")).panel(Panel::Skin(PAPER)); }
    /// ```
    Skin(
        /// The picture and its edges.
        ///
        /// ```
        /// let thrum::Panel::Skin(_) = thrum::Panel::Theme else { return };
        /// ```
        Skin,
    ),
}

/// A picture drawn as a frame: whatever it goes round, its outer edges keep their width and only
/// what is between them stretches.
///
/// ```
/// use thrum::prelude::*;
/// const WOOD: Skin = Skin::new(SpriteAsset::new("frames/wood"), 12.0);
/// const PLANK: Skin = Skin::new(SpriteAsset::new("frames/plank"), 8.0);
/// let game = Game::new("Rollaway")
///     .theme(Theme::new().panel_skin(WOOD).button_skin(PLANK))
///     .scene(|_: &mut Scene| {});
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct Skin {
    pub(crate) picture: SpriteAsset,
    /// How many texels from each side belong to the edge.
    pub(crate) edge: f32,
    /// How wide the edge is drawn, in points.
    pub(crate) wide: f32,
}

impl Skin {
    /// A frame of this picture, so many of whose texels from each side are its edge. The edge is
    /// drawn as many points wide.
    ///
    /// ```
    /// const PAPER: thrum::Skin = thrum::Skin::new(thrum::SpriteAsset::new("frames/paper"), 12.0);
    /// ```
    pub const fn new(picture: SpriteAsset, edge: f32) -> Self {
        Self {
            picture,
            edge,
            wide: edge,
        }
    }

    /// Draw the edge this many points wide, for a picture finer or coarser than a texel a point.
    ///
    /// ```
    /// const PIXELS: thrum::Skin = thrum::Skin::new(thrum::SpriteAsset::new("frames/pixel"), 4.0).wide(12.0);
    /// ```
    pub const fn wide(mut self, points: f32) -> Self {
        self.wide = points;
        self
    }
}

impl Style {
    /// A style that changes nothing until its other words do.
    ///
    /// ```
    /// let plain = thrum::Style::new();
    /// ```
    pub const fn new() -> Self {
        Self {
            color: None,
            alpha: None,
            align: None,
            size: None,
            tabular: None,
            panel: None,
        }
    }

    /// Draw the text in this colour, in linear values like every [`Color`].
    ///
    /// ```
    /// let gold = thrum::Style::new().color(thrum::Color::rgb(1.0, 0.7, 0.2));
    /// ```
    #[must_use]
    pub const fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    /// Draw the text and its panel at this opacity, from 0 (nothing is drawn) to 1. An opacity
    /// outside that range is clamped to it.
    ///
    /// ```
    /// let faint = thrum::Style::new().alpha(0.5);
    /// ```
    #[must_use]
    pub const fn alpha(mut self, alpha: f32) -> Self {
        self.alpha = Some(crate::frame::look::opacity(alpha));
        self
    }

    /// Set the text's advance box at the left, in the centre or at the right of its place.
    ///
    /// ```
    /// let centred = thrum::Style::new().align(thrum::Align::Center);
    /// ```
    #[must_use]
    pub const fn align(mut self, align: Align) -> Self {
        self.align = Some(align);
        self
    }

    /// Draw the text at this size.
    ///
    /// ```
    /// let large = thrum::Style::new().size(thrum::Size::Title);
    /// ```
    #[must_use]
    pub fn size(mut self, size: impl Into<Size>) -> Self {
        self.size = Some(size.into());
        self
    }

    /// Give every digit the widest digit's width, so a number keeps its width as it counts. Text
    /// with no style and `ui.time` always do; a styled text sets its digits as prose unless it says
    /// this.
    ///
    /// ```
    /// let score = thrum::Style::new().tabular();
    /// ```
    #[must_use]
    pub const fn tabular(mut self) -> Self {
        self.tabular = Some(true);
        self
    }

    /// Draw this behind the text in place of the theme's panel.
    ///
    /// ```
    /// let bare = thrum::Style::new().panel(thrum::Panel::None);
    /// ```
    #[must_use]
    pub const fn panel(mut self, panel: Panel) -> Self {
        self.panel = Some(panel);
        self
    }

    /// This style's words, with `outer`'s for each word this style does not say.
    pub(crate) fn over(self, outer: Self) -> Self {
        Self {
            color: self.color.or(outer.color),
            alpha: self.alpha.or(outer.alpha),
            align: self.align.or(outer.align),
            size: self.size.or(outer.size),
            tabular: self.tabular.or(outer.tabular),
            panel: self.panel.or(outer.panel),
        }
    }
}

/// A style resolved for one text: what the adapter draws and the test screen reports.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    /// The text's colour before its opacity.
    pub(crate) color: [f32; 4],
    /// Whether that is the theme's ink, because the style names no colour.
    pub(crate) plain: bool,
    /// The style's opacity.
    pub(crate) alpha: f32,
    pub(crate) align: Align,
    pub(crate) size: Size,
    pub(crate) tabular: bool,
    /// The panel's colour before the style's opacity, or none.
    pub(crate) panel: Option<[f32; 4]>,
    /// The picture the panel is drawn as, in that colour.
    pub(crate) skin: Option<Skin>,
}

/// What a text's place and its game say about it, under any style of its own.
#[derive(Clone, Copy)]
pub(crate) struct Setting<'a> {
    pub(crate) theme: &'a Theme,
    /// Where text sits here unless it says otherwise.
    pub(crate) align: Align,
    /// Whether text stands on the scene here, with no panel unless it asks for one.
    pub(crate) bare: bool,
}

impl Look {
    /// The look of a text of this rank with this style, or with none.
    pub(crate) fn of(style: Option<&Style>, rank: Rank, setting: Setting<'_>) -> Self {
        let style = style.copied();
        let panel = style.and_then(|style| style.panel);
        let (panel, skin) = match panel {
            None if setting.bare => (None, None),
            None | Some(Panel::Theme) => {
                let (tint, skin) = setting.theme.ground();
                (Some(tint), skin)
            }
            Some(Panel::None) => (None, None),
            Some(Panel::Color(color)) => (Some(linear(color)), None),
            Some(Panel::Skin(skin)) => (Some([1.0; 4]), Some(skin)),
        };
        Self {
            color: linear(
                style
                    .and_then(|style| style.color)
                    .unwrap_or(setting.theme.ink),
            ),
            plain: style.is_none_or(|style| style.color.is_none()),
            alpha: style.and_then(|style| style.alpha).unwrap_or(1.0),
            align: style.and_then(|style| style.align).unwrap_or(setting.align),
            size: style
                .and_then(|style| style.size)
                .unwrap_or_else(|| rank.size()),
            tabular: style.is_none_or(|style| style.tabular == Some(true)),
            panel,
            skin,
        }
    }

    /// The look of a button's or a card's label.
    pub(crate) fn label(theme: &Theme) -> Self {
        Self::of(
            None,
            Rank::Text,
            Setting {
                theme,
                align: Align::Left,
                bare: false,
            },
        )
    }

    /// The text's tint: its colour at the style's opacity.
    pub(crate) fn tint(&self) -> [f32; 4] {
        let [r, g, b, a] = self.color;
        [r, g, b, a * self.alpha]
    }

    /// The panel's tint at the style's opacity, or none.
    #[cfg(all(
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) fn panel_tint(&self) -> Option<[f32; 4]> {
        self.panel.map(|[r, g, b, a]| [r, g, b, a * self.alpha])
    }

    /// Whether the text adds anything to the picture's paint.
    pub(crate) fn paints(&self, text: &str) -> bool {
        self.tint()[3] > 0.0 && !text.trim().is_empty()
    }
}

/// Whether the SDK's own font draws this character: Latin with its accents, Greek, Cyrillic,
/// Vietnamese, currency, common punctuation and the four arrows. A unit test of the interface adapter
/// holds this to the embedded font.
pub(crate) fn drawn(character: char) -> bool {
    matches!(
        character,
        ' '..='~'
            | '\u{a0}'..='\u{377}'
            | '\u{384}'..='\u{38a}'
            | '\u{38e}'..='\u{3a1}'
            | '\u{3a3}'..='\u{3e1}'
            | '\u{3f0}'..='\u{52f}'
            | '\u{1e00}'..='\u{1eff}'
            | '\u{2010}'..='\u{2027}'
            | '\u{2030}'..='\u{205e}'
            | '\u{20a0}'..='\u{20be}'
            | '←'..='↓'
            | '™'
            | '−'
            | '√'
            | '∞'
            | '≈'
            | '≠'
            | '≤'
            | '≥'
    )
}

/// The characters of `text` the SDK's own font draws as the missing-glyph box.
pub(crate) fn missing(text: &str) -> usize {
    text.chars()
        .filter(|&character| character != '\n' && !drawn(character))
        .count()
}

/// A text, title or control's label in the test screen's picture, with the look it is drawn in.
///
/// ```
/// fn faded(shown: &thrum::ShownText) -> bool { shown.alpha < 1.0 }
/// ```
#[derive(Clone, Debug, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "a report of independent facts about one text"
)]
pub struct ShownText {
    /// What it says.
    ///
    /// ```
    /// fn says(shown: &thrum::ShownText) -> &str { &shown.text }
    /// ```
    pub text: String,
    /// Whether it was described as a heading: with `ui.title` or `ui.banner`, or as a modal's or a
    /// page's title.
    ///
    /// ```
    /// fn heading(shown: &thrum::ShownText) -> bool { shown.title }
    /// ```
    pub title: bool,
    /// Whether it is a button's or a card's label, which keeps its look.
    ///
    /// ```
    /// fn on_a_button(shown: &thrum::ShownText) -> bool { shown.label }
    /// ```
    pub label: bool,
    /// Its colour before its opacity, in linear values.
    ///
    /// ```
    /// fn colour(shown: &thrum::ShownText) -> thrum::Color { shown.color }
    /// ```
    pub color: Color,
    /// Its style's opacity, from 0 to 1.
    ///
    /// ```
    /// fn opacity(shown: &thrum::ShownText) -> f32 { shown.alpha }
    /// ```
    pub alpha: f32,
    /// Where its advance box sits across its place.
    ///
    /// ```
    /// fn centred(shown: &thrum::ShownText) -> bool { shown.align == thrum::Align::Center }
    /// ```
    pub align: Align,
    /// Its size.
    ///
    /// ```
    /// fn large(shown: &thrum::ShownText) -> bool { shown.size == thrum::Size::Title }
    /// ```
    pub size: Size,
    /// Whether every digit takes the widest digit's width.
    ///
    /// ```
    /// fn steady(shown: &thrum::ShownText) -> bool { shown.tabular }
    /// ```
    pub tabular: bool,
    /// What is drawn behind it, before its opacity: the theme's panel is a colour too.
    ///
    /// ```
    /// fn bare(shown: &thrum::ShownText) -> bool { shown.panel == thrum::Panel::None }
    /// ```
    pub panel: Panel,
    /// Whether it adds anything to the picture's paint: false at opacity 0 or with no characters.
    ///
    /// ```
    /// fn seen(shown: &thrum::ShownText) -> bool { shown.painted }
    /// ```
    pub painted: bool,
    /// How many of its characters the SDK's font draws as the missing-glyph box.
    ///
    /// ```
    /// fn complete(shown: &thrum::ShownText) -> bool { shown.missing == 0 }
    /// ```
    pub missing: usize,
}

impl ShownText {
    pub(crate) fn new(text: &str, title: bool, label: bool, look: &Look) -> Self {
        let color = |[r, g, b, a]: [f32; 4]| Color::rgba(r, g, b, a);
        Self {
            text: text.to_owned(),
            title,
            label,
            color: color(look.color),
            alpha: look.alpha,
            align: look.align,
            size: look.size,
            tabular: look.tabular,
            panel: look
                .panel
                .map_or(Panel::None, |panel| Panel::Color(color(panel))),
            painted: look.paints(text),
            missing: missing(text),
        }
    }
}
