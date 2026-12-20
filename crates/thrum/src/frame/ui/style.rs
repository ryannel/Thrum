//! A style on interface text: a colour, an opacity, an alignment, a size, tabular digits and a panel.
//!
//! A style is what a frame function describes for one picture. It is kept with the text in this screen's
//! description, and the interface adapter turns the resolved look into the tree's tint, text options and
//! panel fills. A text with no style resolves to the look every text had before styles existed.

use crate::Color;

/// The colour of interface text that names no colour, in linear values.
pub(crate) const INK: [f32; 4] = [0.94, 0.97, 1.0, 1.0];
/// The dark panel behind interface text that names no panel, in linear values.
pub(crate) const SURFACE: [f32; 4] = [0.012, 0.024, 0.045, 0.96];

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
    /// Against the left edge of its place, as text with no style is.
    ///
    /// ```
    /// let _ = thrum::Style::new().align(thrum::Align::Left);
    /// ```
    #[default]
    Left,
    /// In the centre of its place.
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

/// The size of a line of interface text: one of the SDK font's two cooked sizes.
///
/// ```
/// let heading = thrum::Style::new().size(thrum::Size::Title);
/// ```
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum Size {
    /// The size of `ui.text`, 16 points.
    ///
    /// ```
    /// let _ = thrum::Style::new().size(thrum::Size::Text);
    /// ```
    Text,
    /// The size of `ui.title`, 24 points.
    ///
    /// ```
    /// let _ = thrum::Style::new().size(thrum::Size::Title);
    /// ```
    Title,
}

/// What is drawn behind a line of interface text in place of the default dark panel.
///
/// ```
/// let over_the_scene = thrum::Style::new().panel(thrum::Panel::None);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Panel {
    /// Nothing: the scene shows around the text.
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

    /// Draw this behind the text in place of the default dark panel.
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
    /// The style's opacity.
    pub(crate) alpha: f32,
    pub(crate) align: Align,
    pub(crate) size: Size,
    pub(crate) tabular: bool,
    /// The panel's colour before the style's opacity, or none.
    pub(crate) panel: Option<[f32; 4]>,
}

impl Look {
    /// The look of a text or a title (`title`) with this style, or with none.
    pub(crate) fn of(style: Option<&Style>, title: bool) -> Self {
        let style = style.copied();
        Self {
            color: style
                .and_then(|style| style.color)
                .map_or(INK, |color| color.0.map(crate::Num::float)),
            alpha: style.and_then(|style| style.alpha).unwrap_or(1.0),
            align: style.and_then(|style| style.align).unwrap_or_default(),
            size: style.and_then(|style| style.size).unwrap_or(if title {
                Size::Title
            } else {
                Size::Text
            }),
            tabular: style.is_none_or(|style| style.tabular == Some(true)),
            panel: match style.and_then(|style| style.panel) {
                None => Some(SURFACE),
                Some(Panel::None) => None,
                Some(Panel::Color(color)) => Some(color.0.map(crate::Num::float)),
            },
        }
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

    /// The cooked size in points.
    #[cfg(all(
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) const fn points(&self) -> f32 {
        match self.size {
            Size::Text => 16.0,
            Size::Title => 24.0,
        }
    }

    /// Whether the text adds anything to the picture's paint.
    pub(crate) fn paints(&self, text: &str) -> bool {
        self.tint()[3] > 0.0 && !text.trim().is_empty()
    }
}

/// Whether the SDK's own font draws this character: the interface's default set, Basic Latin, the
/// Latin-1 Supplement, Latin Extended-A and the common punctuation outside them, less the left and
/// right arrows, which Roboto does not have. A unit test of the interface adapter holds this to the
/// embedded font's glyph table.
pub(crate) fn drawn(character: char) -> bool {
    matches!(character, ' '..='~' | '\u{a0}'..='\u{17f}') || "–—‘’“”…•×−€↑↓".contains(character)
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
    /// Whether it was described with `ui.title`, a modal's title among them.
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
    /// What is drawn behind it, before its opacity: the default dark panel is a colour too.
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
