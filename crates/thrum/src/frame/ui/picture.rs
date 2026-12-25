//! Pictures in the interface: on their own, in the cells of a hotbar or an inventory, and in tiles
//! that are pressed as one.

use crate::{__derive::ScreenActions, Action, Angle, Button, Color, Device, SpriteAsset};

use super::{
    ButtonView, Control, Element, Glyph, Prompt, Ui, Works,
    nest::{At, Kind, Nest, length},
    value::Handle,
    words::words_of,
};

/// A picture on its own.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Picture {
    pub(crate) asset: SpriteAsset,
    /// What it shows, for whoever cannot see it. Empty for one that only decorates.
    pub(crate) words: String,
    /// The longer side in points.
    pub(crate) size: f32,
    pub(crate) tint: Color,
    pub(crate) alpha: f32,
    /// In radians, anticlockwise.
    pub(crate) turned: f32,
}

impl Picture {
    pub(crate) fn new(asset: SpriteAsset, size: f32) -> Self {
        Self {
            asset,
            words: words_of(asset),
            size,
            tint: Color::WHITE,
            alpha: 1.0,
            turned: 0.0,
        }
    }
}

/// What a cell of a hotbar or an inventory shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Cell {
    pub(crate) picture: Option<SpriteAsset>,
    pub(crate) tint: Color,
    pub(crate) count: Option<u32>,
    pub(crate) selected: bool,
    /// How much of a wait is left, from 0 to 1.
    pub(crate) cooling: f32,
    pub(crate) prompt: Option<Prompt>,
    /// Its side in points.
    pub(crate) size: f32,
}

/// The side of a slot, and of a picture that says none, in points.
pub(crate) const SLOT: f32 = 52.0;

/// A picture just described, which may say more about itself.
///
/// ```
/// use thrum::prelude::*;
/// fn heart(mut ui: Ui) {
///     let view: thrum::ImageView<'_> = ui.image(SpriteAsset::new("hud/heart"));
///     view.size(20.0);
/// }
/// ```
pub struct ImageView<'a> {
    at: At<'a>,
}

#[expect(
    clippy::return_self_not_must_use,
    reason = "a picture is already described, and each word says more about it"
)]
impl ImageView<'_> {
    fn change(self, change: impl FnOnce(&mut Picture)) -> Self {
        self.at.change(|element| {
            if let Element::Image(picture) = element {
                change(picture);
            }
        });
        self
    }

    /// How long its longer side is, in points, of which the height of ordinary text is sixteen. It is
    /// 48 unless it says so, and smaller where there is less room.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn title(mut ui: Ui) { ui.at([0.5, 0.2], |ui| ui.image(SpriteAsset::new("title/logo")).size(480.0)); }
    /// ```
    pub fn size(self, points: f32) -> Self {
        self.change(|picture| picture.size = length(points))
    }

    /// Multiply its colours by this one, as a sprite's tint does.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn lost(mut ui: Ui) { ui.top_left(|ui| ui.image(SpriteAsset::new("hud/heart")).tint(Color::rgb(0.2, 0.2, 0.2))); }
    /// ```
    pub fn tint(self, tint: Color) -> Self {
        self.change(|picture| picture.tint = tint)
    }

    /// Draw it at this opacity, from 0 to 1.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn ghost(mut ui: Ui) { ui.top_left(|ui| ui.image(SpriteAsset::new("hud/key")).alpha(0.4)); }
    /// ```
    pub fn alpha(self, alpha: f32) -> Self {
        self.change(|picture| picture.alpha = crate::frame::look::opacity(alpha))
    }

    /// Turn it this far anticlockwise about its middle, as a compass needle is. It keeps the room it
    /// has upright.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn compass(mut ui: Ui, heading: Screen<Angle>) {
    ///     ui.top_center(|ui| ui.image(SpriteAsset::new("hud/needle")).turned(-*heading));
    /// }
    /// ```
    pub fn turned(self, angle: Angle) -> Self {
        self.change(|picture| picture.turned = angle.turns_f32() * std::f32::consts::TAU)
    }

    /// Say what it shows, for a player who cannot see it and for the tools. Without this a picture
    /// is known by its name: `items/rusty_sword` is "Rusty sword". Say nothing, `""`, of one that
    /// only decorates.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn title(mut ui: Ui) {
    ///     ui.at([0.5, 0.2], |ui| ui.image(SpriteAsset::new("title/logo")).called("Rollaway"));
    /// }
    /// ```
    pub fn called(self, words: impl Into<String>) -> Self {
        self.change(|picture| picture.words = words.into())
    }
}

/// A slot just described. Say what is in it, then check whether it was clicked.
///
/// ```
/// use thrum::prelude::*;
/// fn potion(mut ui: Ui) {
///     let slot: thrum::SlotView<'_> = ui.slot(SpriteAsset::new("items/potion"));
///     if slot.count(3).clicked() { /* drink one */ }
/// }
/// ```
pub struct SlotView<'a>(ButtonView<'a>);

#[expect(
    clippy::return_self_not_must_use,
    reason = "a slot that only shows something is never asked whether it was clicked"
)]
impl SlotView<'_> {
    fn cell(self, change: impl FnOnce(&mut Cell)) -> Self {
        self.0.handle.control(|control| {
            if let Works::Slot(cell) = &mut control.works {
                change(cell);
            }
        });
        self
    }

    /// How many there are, written in its corner. One is not written, and none is drawn faint.
    ///
    /// ```
    /// fn arrows(mut ui: thrum::Ui) { ui.slot(thrum::SpriteAsset::new("items/arrow")).count(12); }
    /// ```
    pub fn count(self, count: u32) -> Self {
        self.cell(|cell| cell.count = Some(count))
    }

    /// Whether it is the one in the player's hand, which has a bright edge.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const TOOLS: [SpriteAsset; 2] = [SpriteAsset::new("items/axe"), SpriteAsset::new("items/rod")];
    /// fn hotbar(mut ui: Ui, mut held: Screen<usize>) {
    ///     ui.bottom_center(|ui| ui.row(|ui| {
    ///         for (at, tool) in TOOLS.into_iter().enumerate() {
    ///             if ui.slot(tool).selected(*held == at).clicked() { *held = at; }
    ///         }
    ///     }));
    /// }
    /// ```
    pub fn selected(self, selected: bool) -> Self {
        self.cell(|cell| cell.selected = selected)
    }

    /// How much of a wait is left, from 1 when it has just begun to 0 when it is ready again. A
    /// shade goes round it like a clock's hand.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn dash(mut ui: Ui, left: Screen<f32>) { ui.slot(SpriteAsset::new("skills/dash")).cooling(*left / 4.0); }
    /// ```
    pub fn cooling(self, left: f32) -> Self {
        let left = if left.is_finite() { left } else { 0.0 };
        self.cell(|cell| cell.cooling = left.clamp(0.0, 1.0))
    }

    /// Show in its corner what works it: the key or the button an action is bound to now, on the
    /// device the player last used. A finger presses the slot itself, so on a touch screen there is
    /// nothing to show.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Actions)] pub struct Play { #[bind(Key::Digit1, Pad::WEST)] pub drink: Button }
    /// fn potion(mut ui: Ui) { ui.slot(SpriteAsset::new("items/potion")).prompt(Play::DRINK); }
    /// ```
    pub fn prompt<A: ScreenActions, T>(self, action: Action<A, T>) -> Self {
        let state = self.0.handle.state;
        state.borrow_mut().shows_keys_of::<A>();
        let (label, device, pad) = self.0.input.prompt_glyph(action);
        let finger = state.borrow().device == Device::Touch;
        let prompt = (!finger && !label.is_empty()).then(|| Prompt {
            label,
            device,
            glyph: Glyph::of(pad),
            caption: None,
        });
        self.cell(|cell| cell.prompt = prompt)
    }

    /// How long its sides are, in points. They are 52 unless it says so, which a finger can press.
    ///
    /// ```
    /// fn small(mut ui: thrum::Ui) { ui.slot(thrum::SpriteAsset::new("items/ring")).size(44.0); }
    /// ```
    pub fn size(self, points: f32) -> Self {
        self.cell(|cell| cell.size = length(points).max(8.0))
    }

    /// Multiply its picture's colours by this one.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn rare(mut ui: Ui) { ui.slot(SpriteAsset::new("items/gem")).tint(Color::BLUE); }
    /// ```
    pub fn tint(self, tint: Color) -> Self {
        self.cell(|cell| cell.tint = tint)
    }

    /// Say what is in it, for a player who cannot see it, for the tools and for the test screen.
    /// Without this it is its picture's name, or "Empty".
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn sword(mut ui: Ui) { ui.slot(SpriteAsset::new("items/sword_03")).called("Moonlight sword"); }
    /// ```
    pub fn called(self, words: impl Into<String>) -> Self {
        self.0
            .handle
            .control(|control| control.label = words.into());
        self
    }

    /// Give it a stable identity within its group, so that the focus stays with the thing in it when
    /// the others move.
    ///
    /// ```
    /// fn bag(mut ui: thrum::Ui) { ui.slot(thrum::SpriteAsset::new("items/ring")).key(7); }
    /// ```
    pub fn key(self, key: impl std::fmt::Debug) -> Self {
        Self(self.0.key(key))
    }

    /// Set whether it can be pressed. One that cannot is faint.
    ///
    /// ```
    /// fn locked(mut ui: thrum::Ui) { ui.slot(None).enabled(false); }
    /// ```
    pub fn enabled(self, enabled: bool) -> Self {
        Self(self.0.enabled(enabled))
    }

    /// Whether the player's focus or pointer is on it now, to say more about it elsewhere.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn bag(mut ui: Ui) {
    ///     ui.modal("Bag", |ui| {
    ///         let ring = ui.slot(SpriteAsset::new("items/ring"));
    ///         if ring.focused() { ui.text("A plain ring. It hums."); }
    ///     });
    /// }
    /// ```
    #[must_use]
    pub fn focused(&self) -> bool {
        self.0.focused()
    }

    /// Also press it with a screen-only action, as a button's `pressed_by` does.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(LocalActions)] struct Menu { #[bind(Key::E)] take: Button }
    /// fn slot(mut ui: Ui) { if ui.slot(SpriteAsset::new("items/key")).pressed_by(Menu::TAKE).clicked() {} }
    /// ```
    pub fn pressed_by<A: ScreenActions>(self, action: Action<A, Button>) -> Self {
        Self(self.0.pressed_by(action))
    }

    /// Read and consume a press of it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn drink(mut ui: Ui) { if ui.slot(SpriteAsset::new("items/potion")).clicked() { /* ask for it */ } }
    /// ```
    #[must_use]
    pub fn clicked(self) -> bool {
        self.0.clicked()
    }
}

impl<'a> Ui<'a> {
    /// Show a picture of the game's art.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn lives(mut ui: Ui) {
    ///     ui.top_left(|ui| ui.row(|ui| for _ in 0..3 { ui.image(SpriteAsset::new("hud/heart")).size(24.0); }));
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn image(&mut self, picture: SpriteAsset) -> ImageView<'a> {
        let group = self.index();
        let mut state = self.state.borrow_mut();
        let element = state.draft[group].add(Element::Image(Picture::new(picture, 48.0)));
        ImageView {
            at: At {
                state: self.state,
                group,
                element,
            },
        }
    }

    /// Describe a cell of a hotbar or an inventory with this picture in it, or an empty one: `None`.
    /// Slots stand side by side in a row or in cells in a grid, and are pressed like buttons.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Default)] struct Bag { items: Vec<Option<SpriteAsset>>, held: usize }
    /// fn bag(mut ui: Ui, mut bag: Screen<Bag>) {
    ///     ui.modal("Bag", |ui| ui.grid(4, |ui| {
    ///         for at in 0..12 {
    ///             let item = bag.items.get(at).copied().flatten();
    ///             if ui.slot(item).key(at).selected(bag.held == at).clicked() { bag.held = at; }
    ///         }
    ///     }));
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn slot(&mut self, picture: impl Into<Option<SpriteAsset>>) -> SlotView<'a> {
        let picture = picture.into();
        let words = picture.map_or_else(|| "Empty".to_owned(), words_of);
        let view = self.pressed(words, None);
        view.handle.control(|control| {
            control.works = Works::Slot(Cell {
                picture,
                tint: Color::WHITE,
                count: None,
                selected: false,
                cooling: 0.0,
                prompt: None,
                size: SLOT,
            });
        });
        SlotView(view)
    }

    /// Describe one thing to press that holds whatever `content` describes: a picture, a name and a
    /// price. The words are what it is called, for a player who cannot see it, for the tools and for
    /// the test screen. They are not drawn. What is inside is not pressed by itself.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn shop(mut ui: Ui) {
    ///     ui.modal("Shop", |ui| ui.row(|ui| {
    ///         for (name, price) in [("Rope", 12), ("Lamp", 30)] {
    ///             let tile = ui.tile(name, |ui| {
    ///                 ui.image(SpriteAsset::new("items/crate"));
    ///                 ui.text(name);
    ///                 ui.text(format!("{price} gold"));
    ///             });
    ///             if tile.key(name).clicked() { /* buy it */ }
    ///         }
    ///     }));
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn tile<R>(
        &mut self,
        words: impl Into<String>,
        content: impl FnOnce(&mut Self) -> R,
    ) -> ButtonView<'a> {
        let group = self.index();
        self.push(Element::Open(Nest::new(Kind::Tile)));
        let handle = self.holding(words.into(), Works::Tile);
        content(self);
        self.close(group);
        ButtonView {
            handle,
            input: self.input,
            pressed: false,
        }
    }
}

impl ButtonView<'_> {
    /// Show a picture before its words.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn title(mut ui: Ui) {
    ///     ui.page("Rollaway", |ui| { if ui.button("Play").icon(SpriteAsset::new("hud/play")).clicked() {} });
    /// }
    /// ```
    #[must_use]
    pub fn icon(self, picture: SpriteAsset) -> Self {
        self.handle.control(|control| control.icon = Some(picture));
        self
    }

    /// Whether the player's focus or pointer is on it now, to say more about it elsewhere.
    ///
    /// ```
    /// fn menu(mut ui: thrum::Ui) {
    ///     ui.modal("Shop", |ui| { let rope = ui.button("Rope"); if rope.focused() { ui.text("Twelve metres of it"); } });
    /// }
    /// ```
    #[must_use]
    pub fn focused(&self) -> bool {
        self.handle.focused()
    }
}

impl Handle<'_> {
    pub(super) fn focused(&self) -> bool {
        let id = self.control(|control: &mut Control| control.id);
        let state = self.state.borrow();
        state.focus == Some(id) || state.under == Some(id)
    }
}
