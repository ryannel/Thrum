//! How much there is of something, as a line that fills.

use crate::Color;

use super::{
    Element, Ui,
    nest::{At, length},
};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Bar {
    pub(crate) fraction: f32,
    pub(crate) color: Option<Color>,
    /// How long and how high it is, in points, where it says.
    pub(crate) size: [Option<f32>; 2],
    /// What it is known by, or none.
    pub(crate) words: String,
}

impl Bar {
    pub(crate) fn new(fraction: f32) -> Self {
        Self {
            fraction: if fraction.is_finite() {
                fraction.clamp(0.0, 1.0)
            } else {
                0.0
            },
            color: None,
            size: [None; 2],
            words: String::new(),
        }
    }
}

/// A bar just described, which may say more about itself.
///
/// ```
/// fn health(mut ui: thrum::Ui) { let bar: thrum::BarView<'_> = ui.bar(0.5); bar.color(thrum::Color::RED); }
/// ```
pub struct BarView<'a> {
    at: At<'a>,
}

#[expect(
    clippy::return_self_not_must_use,
    reason = "a bar is already described, and each word says more about it"
)]
impl BarView<'_> {
    fn change(self, change: impl FnOnce(&mut Bar)) -> Self {
        self.at.change(|element| {
            if let Element::Bar(bar) = element {
                change(bar);
            }
        });
        self
    }

    /// Fill it with this colour in place of the theme's accent.
    ///
    /// ```
    /// fn health(mut ui: thrum::Ui) { ui.bar(0.5).color(thrum::Color::RED); }
    /// ```
    pub fn color(self, color: Color) -> Self {
        self.change(|bar| bar.color = Some(color))
    }

    /// How long it is, in points. Without this it is as long as what it stands with, and 168 alone.
    ///
    /// ```
    /// fn health(mut ui: thrum::Ui) { ui.bar(0.5).width(64.0); }
    /// ```
    pub fn width(self, points: f32) -> Self {
        self.change(|bar| bar.size[0] = Some(length(points)))
    }

    /// How high it is, in points. It is 9 unless it says so.
    ///
    /// ```
    /// fn health(mut ui: thrum::Ui) { ui.bar(0.5).height(5.0); }
    /// ```
    pub fn height(self, points: f32) -> Self {
        self.change(|bar| bar.size[1] = Some(length(points)))
    }

    /// Say what it measures, for a player who cannot see it and for the tools. Nothing is drawn.
    ///
    /// ```
    /// fn health(mut ui: thrum::Ui) { ui.bar(0.5).called("Health"); }
    /// ```
    pub fn called(self, words: impl Into<String>) -> Self {
        self.change(|bar| bar.words = words.into())
    }
}

impl<'a> Ui<'a> {
    /// Place a progress bar in the current group.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui) { ui.bar(0.5); }
    /// ```
    pub fn bar(&mut self, fraction: f32) -> BarView<'a> {
        let group = self.index();
        let mut state = self.state.borrow_mut();
        let elements = &mut state.draft[group].elements;
        elements.push(Element::Bar(Bar::new(fraction)));
        BarView {
            at: At {
                state: self.state,
                group,
                element: elements.len() - 1,
            },
        }
    }
}
