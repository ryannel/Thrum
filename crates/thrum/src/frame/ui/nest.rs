//! Things beside one another, under one another and in cells, one inside the other, and places of a
//! maker's own choosing.

use std::cell::RefCell;

use super::{Align, Element, Group, Interface, Panel, Place, Ui};

/// A box in the description. What is between it and its [`Element::Close`] stands inside.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Nest {
    pub(crate) kind: Kind,
    pub(crate) gap: Option<f32>,
    pub(crate) align: Option<Align>,
    /// How wide and how tall it is, in points, where it says.
    pub(crate) size: [Option<f32>; 2],
    pub(crate) panel: Option<Panel>,
    pub(crate) motion: Motion,
}

/// How a box sets what is inside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kind {
    Row,
    Column,
    /// So many equal cells across.
    Grid(u16),
    /// A column that is at most this tall, in points, and then scrolls.
    List(f32),
    /// A column that is pressed as one. The control comes first in it.
    Tile,
    Map(super::map::Chart),
}

/// Where a box is on its way in or out: how clear, how far aside and how large.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Motion {
    pub(crate) alpha: f32,
    /// In points, to the right and down.
    pub(crate) offset: [f32; 2],
    pub(crate) grown: f32,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            alpha: 1.0,
            offset: [0.0; 2],
            grown: 1.0,
        }
    }
}

impl Nest {
    pub(super) fn new(kind: Kind) -> Self {
        Self {
            kind,
            gap: None,
            align: None,
            size: [None; 2],
            panel: None,
            motion: Motion::default(),
        }
    }
}

pub(super) const fn sound(value: f32, otherwise: f32) -> f32 {
    if value.is_finite() { value } else { otherwise }
}

pub(super) fn length(points: f32) -> f32 {
    sound(points, 0.0).clamp(0.0, 8192.0)
}

/// Where a box or something else of the description is, for a view that goes on describing it.
#[derive(Clone, Copy)]
pub(super) struct At<'a> {
    pub(super) state: &'a RefCell<Interface>,
    pub(super) group: usize,
    pub(super) element: usize,
}

impl At<'_> {
    pub(super) fn change(&self, change: impl FnOnce(&mut Element)) {
        change(&mut self.state.borrow_mut().draft[self.group].elements[self.element]);
    }

    #[cfg_attr(feature = "dev", track_caller)]
    pub(super) fn nest(&self, change: impl FnOnce(&mut Nest)) {
        self.change(|element| {
            if let Element::Open(nest) = element {
                change(nest);
            }
        });
    }
}

/// A row, a column, a grid, a list or a place just described, which may say more about itself.
///
/// ```
/// use thrum::prelude::*;
/// fn wallet(mut ui: Ui) {
///     ui.top_right(|ui| {
///         let row: thrum::BoxView<'_> = ui.row(|ui| { ui.text("Coins"); ui.text("12"); });
///         row.gap(4.0);
///     });
/// }
/// ```
pub struct BoxView<'a> {
    pub(super) at: At<'a>,
}

#[expect(
    clippy::return_self_not_must_use,
    reason = "a box is already described, and each word says more about it"
)]
impl BoxView<'_> {
    /// The space between two things in it, in points. A row, a grid and a list leave 8 unless it says
    /// so, and a column what the page leaves between its lines.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn hearts(mut ui: Ui) {
    ///     ui.top_left(|ui| ui.row(|ui| for _ in 0..3 { ui.image(SpriteAsset::new("hud/heart")); }).gap(2.0));
    /// }
    /// ```
    pub fn gap(self, points: f32) -> Self {
        self.at.nest(|nest| nest.gap = Some(length(points)));
        self
    }

    /// Where things stand in it that are narrower than it is: at its left, in its centre or at its
    /// right. Without it they stand as the texts of that part of the screen do.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn card(mut ui: Ui) {
    ///     ui.left(|ui| ui.column(|ui| { ui.title("Ada"); ui.text("Captain"); }).align(Align::Center));
    /// }
    /// ```
    pub fn align(self, align: Align) -> Self {
        self.at.nest(|nest| nest.align = Some(align));
        self
    }

    /// How wide it is, in points, whatever is in it. It gives way to a screen that is narrower.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn party(mut ui: Ui) {
    ///     ui.left(|ui| ui.column(|ui| { ui.text("Ada"); ui.bar(0.7); }).width(160.0));
    /// }
    /// ```
    pub fn width(self, points: f32) -> Self {
        self.at.nest(|nest| nest.size[0] = Some(length(points)));
        self
    }

    /// How tall it is at least, in points.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn note(mut ui: Ui) { ui.right(|ui| ui.column(|ui| ui.text("Nothing yet")).height(120.0)); }
    /// ```
    pub fn height(self, points: f32) -> Self {
        self.at.nest(|nest| nest.size[1] = Some(length(points)));
        self
    }

    /// Draw this behind it: the theme's panel, a colour or a picture, or nothing where the group it
    /// is in would have a panel.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn free(mut ui: Ui) {
    ///     ui.at([0.5, 0.3], |ui| ui.text("Stand here")).panel(Panel::Theme);
    /// }
    /// ```
    pub fn panel(self, panel: Panel) -> Self {
        self.at.nest(|nest| nest.panel = Some(panel));
        self
    }

    /// Draw it and all that is in it at this opacity, from 0 to 1. At 0 it still has its room, but
    /// nothing in it can be pressed or have the focus.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn hint(mut ui: Ui) {
    ///     let shown = ui.arriving("hint");
    ///     ui.at([0.5, 0.7], |ui| ui.text("Press on")).alpha(shown);
    /// }
    /// ```
    pub fn alpha(self, alpha: f32) -> Self {
        let alpha = crate::frame::look::opacity(alpha);
        self.at.nest(|nest| nest.motion.alpha = alpha);
        self
    }

    /// Draw it this many points to the right and down of where it stands. Nothing else moves.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn bag(mut ui: Ui, open: Screen<bool>) {
    ///     let out = ui.ease("bag", if *open { 1.0 } else { 0.0 });
    ///     if out > 0.0 {
    ///         ui.at([1.0, 0.5], |ui| ui.text("Bag")).offset([260.0 * (1.0 - out), 0.0]);
    ///     }
    /// }
    /// ```
    pub fn offset(self, points: [f32; 2]) -> Self {
        let offset = points.map(|side| sound(side, 0.0).clamp(-8192.0, 8192.0));
        self.at.nest(|nest| nest.motion.offset = offset);
        self
    }

    /// Draw it this many times as large about its middle. Nothing else moves.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn gold(mut ui: Ui) {
    ///     let new = ui.arriving("gold");
    ///     ui.at([0.5, 0.4], |ui| ui.title("+100")).grown(2.0 - new);
    /// }
    /// ```
    pub fn grown(self, times: f32) -> Self {
        let grown = sound(times, 1.0).clamp(0.0, 16.0);
        self.at.nest(|nest| nest.motion.grown = grown);
        self
    }
}

impl<'a> Ui<'a> {
    /// Set what `content` describes side by side, each as high as it is and all on one middle line.
    /// Rows, columns and grids go inside one another.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # const COIN: SpriteAsset = SpriteAsset::new("items/coin");
    /// fn purse(mut ui: Ui) {
    ///     ui.top_right(|ui| ui.row(|ui| { ui.image(COIN).size(20.0); ui.text("120"); }));
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn row<R>(&mut self, content: impl FnOnce(&mut Self) -> R) -> BoxView<'a> {
        self.nest(Kind::Row, content)
    }

    /// Set what `content` describes under one another, as a part of the screen does by itself.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # const FACE: SpriteAsset = SpriteAsset::new("people/ada");
    /// fn who(mut ui: Ui) {
    ///     ui.bottom_left(|ui| ui.row(|ui| {
    ///         ui.image(FACE);
    ///         ui.column(|ui| { ui.text("Ada"); ui.bar(0.8); });
    ///     }));
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn column<R>(&mut self, content: impl FnOnce(&mut Self) -> R) -> BoxView<'a> {
        self.nest(Kind::Column, content)
    }

    /// Set what `content` describes in cells of one size, this many across. A screen too narrow for
    /// them has fewer.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn bag(mut ui: Ui, items: Screen<Vec<SpriteAsset>>) {
    ///     ui.modal("Bag", |ui| ui.grid(5, |ui| for item in items.iter() { ui.slot(*item); }));
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn grid<R>(&mut self, across: u16, content: impl FnOnce(&mut Self) -> R) -> BoxView<'a> {
        self.nest(Kind::Grid(across.clamp(1, 64)), content)
    }

    /// Set what `content` describes under one another in no more height than this many points. Longer,
    /// it scrolls: under a wheel, a finger, and the focus of keys and a pad.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn quests(mut ui: Ui, open: Screen<Vec<String>>) {
    ///     ui.modal("Quests", |ui| {
    ///         ui.list(260.0, |ui| for quest in open.iter() { let _ = ui.button(quest).clicked(); });
    ///         let _ = ui.button("Close").clicked();
    ///     });
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn list<R>(&mut self, height: f32, content: impl FnOnce(&mut Self) -> R) -> BoxView<'a> {
        self.nest(Kind::List(length(height).max(1.0)), content)
    }

    /// Take the room that is left over in a row or in a column with a height, so that what comes
    /// before stands at one end and what comes after at the other.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn price(mut ui: Ui) {
    ///     ui.modal("Shop", |ui| ui.row(|ui| { ui.text("Rope"); ui.space(); ui.text("12"); }));
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn space(&mut self) {
        self.push(Element::Space);
    }

    /// Describe something at a place of your own: across and down, from `[0.0, 0.0]` at the top left
    /// to `[1.0, 1.0]` at the bottom right of the part of the screen that is never hidden. A thing at
    /// `[0.0, 0.0]` has its own top left there, and one at `[0.5, 0.5]` its middle, so it is never
    /// over the edge. It stays where it is put: nothing moves it aside, and it moves nothing.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # const LOGO: SpriteAsset = SpriteAsset::new("title/logo");
    /// fn title(mut ui: Ui) {
    ///     ui.at([0.5, 0.2], |ui| ui.image(LOGO).size(420.0));
    ///     ui.at([1.0, 1.0], |ui| ui.text("v1.2").style(Style::new().size(Size::Small)));
    /// }
    /// ```
    pub fn at<R>(&mut self, place: [f32; 2], content: impl FnOnce(&mut Self) -> R) -> BoxView<'a> {
        let place = place.map(|side| sound(side, 0.5).clamp(-1.0, 2.0));
        let on = |at: usize| self.state.borrow().draft[at].exclusive();
        let group = Group {
            at: place,
            over_play: self.place.is_some_and(on),
            ..Group::new(Place::Free)
        };
        self.placed(group, None, content)
    }

    pub(super) fn nest<R>(
        &mut self,
        kind: Kind,
        content: impl FnOnce(&mut Self) -> R,
    ) -> BoxView<'a> {
        let group = self.index();
        let at = At {
            state: self.state,
            group,
            element: self.state.borrow().draft[group].elements.len(),
        };
        self.push(Element::Open(Nest::new(kind)));
        content(self);
        self.close(group);
        BoxView { at }
    }

    /// End the box that this group is in. What was described elsewhere meanwhile has its own group.
    pub(super) fn close(&mut self, group: usize) {
        self.state.borrow_mut().draft[group]
            .elements
            .push(Element::Close);
    }

    /// Describe a group of its own with one column in it, whose view says more about it.
    pub(super) fn placed<R>(
        &mut self,
        group: Group,
        ordinal: Option<u64>,
        content: impl FnOnce(&mut Self) -> R,
    ) -> BoxView<'a> {
        let mut state = self.state.borrow_mut();
        let same = |other: &&Group| other.place == group.place;
        let ordinal = ordinal.unwrap_or_else(|| state.draft.iter().filter(same).count() as u64);
        let index = state.draft.len();
        state.draft.push(group);
        drop(state);
        let mut inside = Ui {
            place: Some(index),
            ordinal,
            ..*self
        };
        inside.nest(Kind::Column, content)
    }
}
