use std::{
    cell::RefCell,
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
};

use crate::{__derive::ScreenActions, Action, Button, Result, made::Made};

use super::{
    EventCursor, FrameArgument, FrameContext,
    input::{DeviceInput, ScreenInput},
};

mod bar;
mod ease;
mod field;
mod focus;
mod map;
mod nest;
mod over;
mod picture;
mod style;
mod theme;
mod value;
mod words;
pub(crate) use bar::Bar;
pub use bar::BarView;
pub(crate) use ease::toward;
pub use field::FieldView;
pub(crate) use map::Mark;
pub use map::{Map, MapPlace, MapView, MarkView};
pub use nest::BoxView;
pub(crate) use nest::{Kind, Nest};
pub use over::{Anchor, OverView};
pub(crate) use over::{Over, Seen, Thing};
pub(crate) use picture::Picture;
pub use picture::{ImageView, SlotView};
#[cfg(all(
    test,
    feature = "dev",
    feature = "ui",
    any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
))]
pub(crate) use style::drawn;
pub use style::{Align, Panel, ShownText, Size, Skin, Style};
pub(crate) use style::{Look, Setting};
pub use theme::Theme;
#[cfg(all(
    feature = "ui",
    any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
))]
pub(crate) use theme::linear;
use value::Handle;
pub use value::{ChoiceView, SliderView, ToggleView};
pub(crate) use value::{Edit, Works};
pub use words::Words;
#[cfg(all(
    feature = "ui",
    any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
))]
pub(crate) use {
    field::{END, START, Written},
    map::{Chart, Shows},
    picture::Cell,
    words::Part,
};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Place {
    TopLeft,
    TopCenter,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    BottomCenter,
    BottomRight,
    /// A place the game chose.
    Free,
    /// Over a thing in the world.
    Over,
    Modal,
    /// A modal that takes the whole screen, with no panel.
    Page,
    /// The engine's own, over everything while a scene's models load.
    #[cfg_attr(
        all(feature = "play", not(feature = "ui")),
        expect(dead_code, reason = "only a drawn interface covers the screen")
    )]
    Cover,
}

impl Place {
    /// Whether an interface here takes the controls from play.
    pub(crate) const fn exclusive(self) -> bool {
        matches!(self, Self::Modal | Self::Page | Self::Cover)
    }

    /// Whether what stands here is centred across.
    const fn centred(self) -> bool {
        matches!(
            self,
            Self::TopCenter
                | Self::Center
                | Self::BottomCenter
                | Self::Free
                | Self::Over
                | Self::Modal
                | Self::Page
                | Self::Cover
        )
    }
}

/// What a text was described as, which gives its size unless a style does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rank {
    Text,
    Title,
    Banner,
    Poster,
}

impl Rank {
    const fn size(self) -> Size {
        match self {
            Self::Text => Size::Text,
            Self::Title => Size::Title,
            Self::Banner => Size::Banner,
            Self::Poster => Size::Poster,
        }
    }

    pub(crate) fn heading(self) -> bool {
        self != Self::Text
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Element {
    /// A text or a heading, with the style it was given.
    Text(Words, Rank, Option<Style>),
    Bar(Bar),
    Control(Control),
    Prompt(Prompt),
    Image(Picture),
    /// What follows stands inside this box, up to its close.
    Open(Nest),
    Close,
    /// The room that is left over.
    Space,
    /// Something on the map it is inside.
    Mark(Mark),
}

impl Element {
    /// The words it is known by to somebody who cannot see it: a text's own, a control's name, and
    /// what a picture shows.
    pub(crate) fn words(&self) -> Option<&str> {
        let words = match self {
            Self::Text(words, ..) => &words.text,
            Self::Control(control) => &control.label,
            Self::Prompt(prompt) => &prompt.label,
            Self::Image(picture) => &picture.words,
            Self::Mark(mark) => &mark.words,
            Self::Bar(bar) => &bar.words,
            Self::Open(_) | Self::Close | Self::Space => return None,
        };
        (!words.is_empty()).then_some(words)
    }

    /// Whether a picture of the game's is part of it.
    #[cfg(all(
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) fn pictured(&self) -> bool {
        match self {
            Self::Image(_) | Self::Mark(_) => true,
            Self::Text(words, ..) => words.parts.iter().any(|part| part.picture.is_some()),
            Self::Control(control) => {
                control.icon.is_some()
                    || matches!(&control.works, Works::Slot(cell) if cell.picture.is_some())
            }
            _ => false,
        }
    }

    /// Whether a text is in what it says to anybody.
    pub(crate) fn says(&self, text: &str) -> bool {
        let more = match self {
            Self::Control(control) => {
                control.works.says(text)
                    || control
                        .detail
                        .as_ref()
                        .is_some_and(|detail| detail.contains(text))
            }
            Self::Prompt(prompt) => prompt
                .caption
                .as_ref()
                .is_some_and(|said| said.contains(text)),
            _ => false,
        };
        more || self.words().is_some_and(|words| words.contains(text))
    }
}

/// The key or pad button an action is bound to, drawn as a glyph for the device last used.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Prompt {
    pub(crate) label: String,
    pub(crate) device: super::pad::Device,
    pub(crate) glyph: Glyph,
    pub(crate) caption: Option<String>,
}

/// The art a prompt's glyph is drawn on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Glyph {
    /// A keycap.
    Key,
    /// A face button of the common layout, south, east, west and north.
    Face(u8),
    /// Any other pad control.
    Pad,
}

impl Glyph {
    pub(crate) fn of(pad: Option<super::pad::Pad>) -> Self {
        match pad.map(super::pad::Pad::name) {
            None => Self::Key,
            Some("SOUTH") => Self::Face(0),
            Some("EAST") => Self::Face(1),
            Some("WEST") => Self::Face(2),
            Some("NORTH") => Self::Face(3),
            Some(_) => Self::Pad,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Control {
    pub(crate) id: u64,
    pub(crate) key: Option<u64>,
    #[cfg(feature = "dev")]
    pub(crate) choice_key: Option<String>,
    pub(crate) label: String,
    pub(crate) detail: Option<String>,
    pub(crate) icon: Option<crate::SpriteAsset>,
    pub(crate) enabled: bool,
    pub(crate) works: Works,
}

#[derive(Clone, Debug, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a fact of its own about where the group stands"
)]
pub(crate) struct Group {
    pub(crate) place: Place,
    pub(crate) elements: Vec<Element>,
    /// The element from which on the group stays in sight, however long what is before it.
    pub(crate) foot: Option<usize>,
    /// Whether it is the game's menu, which stands in place of everything else.
    pub(crate) menu: bool,
    /// The buttons of a pad that turn its pages, while its player holds one.
    pub(crate) turns: Option<[Prompt; 2]>,
    /// Whether it is one button that stands on the scene with no panel round it.
    pub(crate) lone: bool,
    /// Whether nothing else is there while it is.
    pub(crate) alone: bool,
    /// Where the game put it, as shares of the picture, in a place of its choosing.
    pub(crate) at: [f32; 2],
    /// Whether a modal or a page has it, and it stands on that.
    pub(crate) over_play: bool,
    pub(crate) over: Option<Over>,
    /// The line that asked for each element.
    pub(crate) made: Vec<Made>,
}

impl Group {
    /// Whether it takes the controls from play, or stands on something that does.
    pub(crate) const fn exclusive(&self) -> bool {
        self.place.exclusive() || self.over_play
    }

    /// Each element with what the boxes it is in say about the texts there, and how clear it is.
    pub(crate) fn within<'a>(&'a self, theme: &'a Theme) -> Vec<(&'a Element, Setting<'a>, f32)> {
        let shown = self.over.map_or(1.0, |over| over.seen.alpha);
        let mut boxes = vec![(self.setting(theme), shown)];
        let mut all = Vec::with_capacity(self.elements.len());
        for element in &self.elements {
            let (setting, alpha) = *boxes.last().expect("the group itself");
            all.push((element, setting, alpha));
            match element {
                Element::Open(nest) => {
                    let setting = Setting {
                        align: nest.align.unwrap_or(setting.align),
                        ..setting
                    };
                    boxes.push((setting, alpha * nest.motion.alpha));
                }
                Element::Close if boxes.len() > 1 => {
                    boxes.pop();
                }
                _ => {}
            }
        }
        all
    }

    pub(crate) const fn new(place: Place) -> Self {
        Self {
            place,
            elements: Vec::new(),
            foot: None,
            menu: false,
            turns: None,
            lone: false,
            alone: false,
            at: [0.5; 2],
            over_play: false,
            over: None,
            made: Vec::new(),
        }
    }

    #[cfg_attr(feature = "dev", track_caller)]
    fn add(&mut self, element: Element) -> usize {
        let index = self.elements.len();
        if cfg!(feature = "dev") {
            self.made.resize(index, Made::default());
            self.made.push(Made::here());
        }
        self.elements.push(element);
        index
    }

    /// Whether it has maps alone, which have a ground of their own.
    fn charts(&self) -> bool {
        let map = |element: &Element| match element {
            Element::Open(nest) => matches!(nest.kind, Kind::Map(_)) && nest.panel.is_none(),
            Element::Mark(_) | Element::Close | Element::Space => true,
            _ => false,
        };
        !self.elements.is_empty() && self.elements.iter().all(map)
    }

    /// What this group says about the look of its texts.
    pub(crate) fn setting<'a>(&self, theme: &'a Theme) -> Setting<'a> {
        // A page, and a group round a banner, stand on the scene.
        let bare = self.lone
            || matches!(
                self.place,
                Place::Page | Place::Cover | Place::Free | Place::Over
            )
            || self.place != Place::Modal && self.charts()
            || self.place != Place::Modal
                && self.elements.iter().any(|element| match element {
                    Element::Text(_, rank, style) => style
                        .and_then(|style| style.size)
                        .unwrap_or_else(|| rank.size())
                        .display(),
                    _ => false,
                });
        Setting {
            theme,
            align: match self.place {
                // What stands at an edge keeps to it.
                Place::Free if self.at[0] < 0.25 => Align::Left,
                Place::Free if self.at[0] > 0.75 => Align::Right,
                place if place.centred() => Align::Center,
                _ => Align::Left,
            },
            bare,
        }
    }
}

pub(crate) enum TestTarget<S = String> {
    Label(S),
    Key(S, u64),
}

impl<S: AsRef<str>> TestTarget<S> {
    pub(crate) fn matches(&self, control: &Control) -> bool {
        match self {
            Self::Label(label) => {
                let label = label.as_ref();
                // A menu's pages are one control, and each has its own name.
                control.label == label
                    || matches!(&control.works, Works::Tabs(names, _) if names.iter().any(|name| name == label))
            }
            Self::Key(_, key) => control.key == Some(*key),
        }
    }

    pub(crate) fn label(&self) -> &str {
        match self {
            Self::Label(label) | Self::Key(label, _) => label.as_ref(),
        }
    }

    /// The control it names, and what to do to it to press it or to have a value.
    pub(crate) fn resolve(
        &self,
        interface: &Interface,
        value: Option<&str>,
    ) -> Result<(u64, Edit)> {
        let mut matches = interface.controls().filter(|control| self.matches(control));
        let Some(control) = matches.next() else {
            // Search behind the modal only to explain a refusal. A background
            // match never participates in selection or ambiguity.
            let cause = if interface.blocked(self) {
                "the control is blocked by the modal"
            } else {
                "no such control in the picture"
            };
            return Err(crate::Error::invalid(self.label(), cause));
        };
        if matches.next().is_some() {
            return Err(crate::Error::invalid(
                self.label(),
                "more than one control matches in the picture",
            ));
        }
        if !control.enabled {
            return Err(crate::Error::invalid(
                self.label(),
                "the control is disabled",
            ));
        }
        let refused = |why| crate::Error::invalid(self.label(), why);
        let edit = match (&control.works, value) {
            (works, Some(value)) => works.set_to(value).map_err(refused)?,
            (tabs @ Works::Tabs(..), None) => tabs.set_to(self.label()).map_err(refused)?,
            (Works::Field(_), None) => Edit::Take,
            (Works::Slider(track), None) => {
                return Err(refused(format!(
                    "a slider is not pressed. It has a value, now {}: set it to another",
                    track.shown()
                )));
            }
            _ => Edit::Press,
        };
        Ok((control.id, edit))
    }
}

pub(crate) struct TestActivation {
    pub(crate) target: TestTarget,
    pub(crate) id: u64,
    pub(crate) edit: Edit,
    pub(crate) consumed: bool,
}

#[derive(Default)]
pub(crate) struct Interface {
    pub(crate) draft: Vec<Group>,
    pub(crate) submitted: Vec<Group>,
    pub(crate) draft_pause: bool,
    pub(crate) owns_pause: bool,
    /// The modal hold this screen last asked for, and the committed tick it asked at.
    pub(crate) asked_hold: Option<(bool, u64)>,
    pub(crate) activation: Option<u64>,
    /// What was done to controls that hold a value since the last picture.
    pub(crate) edits: Vec<(u64, Edit)>,
    pub(crate) test_activation: Option<TestActivation>,
    pub(crate) focus: Option<u64>,
    /// The control under the pointer, where nothing has the focus.
    pub(crate) under: Option<u64>,
    /// The field that letters go to.
    pub(crate) typing: Option<field::Typing>,
    /// The sheet of letters that is open for a pad.
    letters: Option<field::Letters>,
    /// What the focus of an open menu waits for.
    waiting: focus::Waiting,
    /// The enabled controls that the last layout had beyond the edge of the picture.
    beyond: Vec<u64>,
    /// What the player last used.
    device: crate::Device,
    eased: ease::Eased,
    /// How clear each label over a thing was in the last picture.
    pub(crate) sighted: std::collections::HashMap<u64, f32>,
    /// How many labels this picture has over each thing so far.
    labelled: std::collections::HashMap<u64, u64>,
    /// The group that a part of a menu describes itself in, and what tells its controls from those of
    /// another part.
    within: Option<(usize, u64)>,
    /// What a frame function could not do, which stops the game as a refused parameter does.
    pub(crate) fault: Option<crate::Error>,
    /// The action maps whose keys this screen has shown to the player.
    pub(crate) prompted: Vec<(std::any::TypeId, &'static str)>,
}

impl Interface {
    pub(crate) fn begin(&mut self, dt: f32, device: crate::Device) {
        self.draft.clear();
        self.draft_pause = false;
        self.labelled.clear();
        self.device = device;
        self.eased.pass(dt);
    }

    /// The function that described a part of a menu ended early.
    #[cfg(feature = "dev")]
    pub(crate) fn leave_part(&mut self) {
        self.within = None;
    }

    /// The game's menu stands alone. What the scene says beside it waits until it is closed.
    pub(crate) fn settle(&mut self) {
        let has = |alone: fn(&Group) -> bool| self.draft.iter().any(alone);
        if has(|group| group.alone) {
            self.draft.retain(|group| group.alone);
        } else {
            // The field it was open for is gone.
            self.letters = None;
            if has(|group| group.menu) {
                self.draft.retain(|group| group.menu);
            }
        }
    }

    /// Say that the screen shows the keys of this map to its player.
    pub(crate) fn shows_keys_of<A: ScreenActions>(&mut self) {
        let map = (std::any::TypeId::of::<A>(), crate::names::type_name::<A>());
        if !self.prompted.contains(&map) {
            self.prompted.push(map);
        }
    }

    pub(crate) fn submit(&mut self) {
        std::mem::swap(&mut self.submitted, &mut self.draft);
        self.waiting.shown = true;
        self.settle_focus();
    }

    /// Whether the focus is on the names of a menu's pages.
    pub(crate) fn on_tabs(&self) -> bool {
        self.controls().any(|control| {
            Some(control.id) == self.focus && matches!(control.works, Works::Tabs(..))
        })
    }

    /// Whether something other than the game's menu asks for the player's whole attention.
    pub(crate) fn others(&self) -> bool {
        self.submitted
            .iter()
            .any(|group| group.exclusive() && !group.menu)
    }

    pub(crate) fn modal(&self) -> bool {
        self.submitted.iter().any(Group::exclusive)
    }

    /// Whether the control is in the picture, behind a modal.
    pub(crate) fn blocked<S: AsRef<str>>(&self, target: &TestTarget<S>) -> bool {
        self.modal()
            && self
                .controls_where(|group| !group.exclusive())
                .any(|control| target.matches(control))
    }

    /// The title of the modal over the picture.
    #[cfg(any(feature = "dev", feature = "ui"))]
    pub(crate) fn modal_title(&self) -> Option<&str> {
        let modal = |group: &&Group| group.place.exclusive();
        let group = self.submitted.iter().find(modal)?;
        group.elements.iter().find_map(|element| match element {
            // A page may have a logo in place of a written title.
            Element::Text(..) | Element::Image(_) => element.words(),
            _ => None,
        })
    }

    pub(crate) fn controls(&self) -> impl Iterator<Item = &Control> {
        let modal = self.modal();
        self.controls_where(move |group| !modal || group.exclusive())
    }

    fn controls_where(
        &self,
        mut includes: impl FnMut(&Group) -> bool,
    ) -> impl Iterator<Item = &Control> {
        self.submitted
            .iter()
            .filter(move |group| includes(group))
            .flat_map(|group| &group.elements)
            .filter_map(|element| match element {
                Element::Control(control) => Some(control),
                _ => None,
            })
    }

    /// Whether a control waits for the key or button it is to have, so none of them works the menu.
    pub(crate) fn waits_for_binding(&self) -> bool {
        self.controls()
            .any(|control| matches!(control.works, Works::Waits { .. }))
    }

    /// Whether what it waits for can be a button of the mouse, so that one presses nothing either.
    #[cfg_attr(
        not(feature = "ui"),
        expect(dead_code, reason = "only a laid-out interface has a pointer")
    )]
    pub(crate) fn waits_for_mouse(&self) -> bool {
        let answers = |works: &Works| {
            matches!(
                works,
                Works::Waits {
                    takes_mouse: true,
                    ..
                }
            )
        };
        self.controls().any(|control| answers(&control.works))
    }

    /// Whether a direction moves the focus of an open menu by where things stand: in a plain column
    /// it goes down the list, and a value takes left and right for itself.
    #[cfg(all(
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) fn goes_by_place(&self, key: crate::Key) -> bool {
        let mut groups = self.submitted.iter().filter(|group| group.exclusive());
        let boxed = groups.any(|group| {
            let nested = |element: &Element| matches!(element, Element::Open(_));
            group.place == Place::Free || group.elements.iter().any(nested)
        });
        let aside = matches!(key, crate::Key::Left | crate::Key::Right);
        let value = self
            .controls()
            .any(|control| Some(control.id) == self.focus && control.works.holds_value());
        boxed && self.modal() && !(aside && value) && !self.waits_for_binding()
    }

    /// Whether something of an open menu may stand beyond the picture, or did in the last one, so
    /// that only a layout says what of it can have the focus.
    #[cfg(all(
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) fn strays(&self) -> bool {
        let mut groups = self.submitted.iter().filter(|group| group.exclusive());
        let stray = groups.any(|group| {
            let moved = |element: &Element| match element {
                Element::Open(nest) => nest.motion.offset.iter().any(|side| *side != 0.0),
                _ => false,
            };
            let inside = group.at.iter().all(|side| (0.0..=1.0).contains(side));
            !inside || group.elements.iter().any(moved)
        });
        stray || !self.beyond.is_empty()
    }

    /// Move a control's value by steps. False if it holds none.
    pub(crate) fn step(&mut self, id: u64, steps: i16) -> bool {
        let holds = self
            .controls()
            .any(|control| control.id == id && control.enabled && control.works.holds_value());
        if holds {
            self.edits.push((id, Edit::Step(steps)));
        }
        holds
    }

    pub(crate) fn key(&mut self, key: crate::Key) {
        use crate::Key::{Down, Enter, Escape, Left, Right, Space, Tab, Up};
        if self.waits_for_binding() || self.writes_with(Some(key)) {
            return;
        }
        match key {
            Enter | Space => self.activation = self.focus,
            Escape => {
                self.close_letters();
            }
            // SDK modals are columns, so these are for a value.
            Left | Right => {
                if let Some(id) = self.focus {
                    self.step(id, if key == Left { -1 } else { 1 });
                }
            }
            Up | Down | Tab if self.modal() => {
                let ids: Vec<_> = self.in_sight().iter().map(|control| control.id).collect();
                if let Some(index) = self
                    .focus
                    .and_then(|id| ids.iter().position(|&other| id == other))
                {
                    let next = match key {
                        Up => index.checked_sub(1),
                        Down => (index + 1 < ids.len()).then_some(index + 1),
                        Tab => Some((index + 1) % ids.len()),
                        _ => None,
                    };
                    if let Some(next) = next {
                        self.focus = Some(ids[next]);
                    }
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn key_id(key: impl Hash) -> u64 {
    let mut hash = DefaultHasher::new();
    key.hash(&mut hash);
    hash.finish()
}

/// Describe the interface in a frame function.
///
/// ```
/// use thrum::Ui;
/// fn show(mut ui: Ui) { ui.top_left(|ui| ui.text("Ready")); }
/// ```
pub struct Ui<'a> {
    state: &'a RefCell<Interface>,
    input: &'a ScreenInput,
    place: Option<usize>,
    /// Which of the groups at its place it describes. A page counts in fewer bits than this has.
    ordinal: u64,
    style: Option<Style>,
}

macro_rules! places {
    ($($method:ident => $place:ident),* $(,)?) => {$(
        #[doc = concat!("Describe controls at ", stringify!($method), " of the screen.")]
        #[doc = concat!("```\nfn show(mut ui: thrum::Ui) { ui.", stringify!($method), "(|ui| ui.text(\"Ready\")); }\n```")]
        pub fn $method<R>(&mut self, content: impl FnOnce(&mut Ui<'a>) -> R) {
            self.group(Place::$place, content);
        }
    )*};
}

impl<'a> Ui<'a> {
    places! {
        top_left => TopLeft, top_center => TopCenter, top_right => TopRight,
        left => Left, center => Center, right => Right,
        bottom_left => BottomLeft, bottom_center => BottomCenter, bottom_right => BottomRight,
    }

    fn group<R>(&mut self, place: Place, content: impl FnOnce(&mut Ui<'a>) -> R) {
        let mut state = self.state.borrow_mut();
        let same = |group: &&Group| group.place == place;
        let ordinal = state.draft.iter().filter(same).count() as u64;
        let index = state.draft.len();
        state.draft.push(Group::new(place));
        drop(state);
        content(&mut Ui {
            place: Some(index),
            ordinal,
            ..*self
        });
    }

    fn index(&mut self) -> usize {
        if let Some(index) = self.place {
            return index;
        }
        let mut state = self.state.borrow_mut();
        let index = state.draft.len();
        self.ordinal = state
            .draft
            .iter()
            .filter(|group| group.place == Place::Center)
            .count() as u64;
        state.draft.push(Group::new(Place::Center));
        self.place = Some(index);
        index
    }

    #[cfg_attr(feature = "dev", track_caller)]
    fn push(&mut self, element: Element) {
        let index = self.index();
        self.state.borrow_mut().draft[index].add(element);
    }

    /// Describe an exclusive interface over play.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui) { ui.modal("Pause", |ui| ui.text("Paused")).pausing(); }
    /// ```
    pub fn modal<R>(
        &mut self,
        title: impl Into<Words>,
        content: impl FnOnce(&mut Ui<'a>) -> R,
    ) -> Modal<'_> {
        self.exclusive(Place::Modal, Rank::Title, title.into(), content)
    }

    /// Describe a whole screen over play: a title page, a result page, an ending. The title is a
    /// poster and what follows stands under it with no panel, over the scene a little darkened.
    /// It holds the controls as a modal does.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn title(mut ui: Ui) {
    ///     ui.page("Rollaway", |ui| {
    ///         ui.text("Roll to the chequered flag");
    ///         if ui.button("Play").clicked() { /* ask for the first level */ }
    ///     });
    /// }
    /// ```
    pub fn page<R>(
        &mut self,
        title: impl Into<Words>,
        content: impl FnOnce(&mut Ui<'a>) -> R,
    ) -> Modal<'_> {
        self.exclusive(Place::Page, Rank::Poster, title.into(), content)
    }

    fn exclusive<R>(
        &mut self,
        place: Place,
        rank: Rank,
        title: Words,
        content: impl FnOnce(&mut Ui<'a>) -> R,
    ) -> Modal<'_> {
        // Its title keeps its look inside a styled block, as a control's label does.
        let style = self.style.take();
        self.group(place, |ui| {
            // A page may be headed by its own art.
            if !title.text.is_empty() {
                ui.push_text(title, rank, None);
            }
            ui.style = style;
            content(ui);
        });
        self.style = style;
        Modal(self.state)
    }

    /// Give a style to every text and title described inside `content`. A style a text is given
    /// itself says the words it names over the block's. A control's label, a bar, a prompt and a
    /// modal's title keep their looks.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn credits(mut ui: Ui) {
    ///     ui.styled(Style::new().align(Align::Center).panel(Panel::None), |ui| {
    ///         ui.center(|ui| {
    ///             ui.title("Thanks for playing");
    ///             ui.text("Made with Thrum");
    ///         });
    ///     });
    /// }
    /// ```
    pub fn styled<R>(&mut self, style: Style, content: impl FnOnce(&mut Ui<'a>) -> R) -> R {
        let outer = self.style;
        self.style = Some(outer.map_or(style, |outer| style.over(outer)));
        let result = content(self);
        self.style = outer;
        result
    }

    /// Place text in the current group.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui) { ui.text("Ready"); }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn text(&mut self, text: impl Into<Words>) -> TextView<'a> {
        self.push_text(text.into(), Rank::Text, self.style)
    }

    /// Place a heading in the current group.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui) { ui.title("Results"); }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn title(&mut self, text: impl Into<Words>) -> TextView<'a> {
        self.push_text(text.into(), Rank::Title, self.style)
    }

    /// Place words to read from across the room in the current group: a level's name, a win. A
    /// group with a banner stands on the scene with no panel, its other texts too.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui) {
    ///     ui.top_center(|ui| {
    ///         ui.banner("Beacon lit");
    ///         ui.text("Every ember found");
    ///     });
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn banner(&mut self, text: impl Into<Words>) -> TextView<'a> {
        self.push_text(text.into(), Rank::Banner, self.style)
    }

    #[cfg_attr(feature = "dev", track_caller)]
    fn push_text(&mut self, text: Words, rank: Rank, style: Option<Style>) -> TextView<'a> {
        let group = self.index();
        let mut state = self.state.borrow_mut();
        let element = state.draft[group].add(Element::Text(text, rank, style));
        TextView {
            state: self.state,
            group,
            element,
        }
    }

    /// Show the status reported by an offer or another display value.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui) { ui.status(thrum::OfferStatus::Sending); }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn status(&mut self, status: impl std::fmt::Display) -> TextView<'a> {
        self.text(status.to_string())
    }

    /// Show a world clock sampled by the frame, in minutes and seconds.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui, frame: thrum::Frame) { ui.time(frame.in_scene()); }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn time(&mut self, seconds: f32) -> TextView<'a> {
        let elapsed = f64::from(seconds.max(0.0));
        // A clock keeps its width as it counts, whatever style it is given.
        self.push_text(
            format!(
                "{:.0}:{:02.0}",
                (elapsed / 60.0).floor(),
                (elapsed % 60.0).floor()
            )
            .into(),
            Rank::Text,
            Some(self.style.unwrap_or_default().tabular()),
        )
    }

    /// Show the key or pad button an action is bound to, as a glyph for the device the player last used.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Actions)] pub struct Walk { #[bind(Key::Space, Pad::SOUTH)] pub jump: Button }
    /// fn hint(mut ui: Ui) { ui.bottom_center(|ui| ui.prompt(Walk::JUMP).caption("Jump")); }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn prompt<A: ScreenActions, T>(&mut self, action: Action<A, T>) -> PromptView<'_> {
        self.state.borrow_mut().shows_keys_of::<A>();
        let (label, device, pad) = self.input.prompt_glyph(action);
        self.glyph(label, device, pad)
    }

    /// Show one button of a pad, whatever device was used last.
    pub(super) fn pad_prompt(&mut self, pad: crate::Pad) -> PromptView<'_> {
        self.glyph(pad.glyph().to_owned(), crate::Device::Pad, Some(pad))
    }

    /// Show one key, whatever device was used last.
    pub(super) fn key_prompt(&mut self, key: crate::Key) -> PromptView<'_> {
        let label = super::pad::Binding::Key(key).label();
        self.glyph(label, crate::Device::Keys, None)
    }

    /// Whether this picture already describes a menu over play.
    pub(super) fn has_a_modal(&self) -> bool {
        let state = self.state.borrow();
        state.draft.iter().any(|group| group.place.exclusive())
    }

    #[cfg_attr(feature = "dev", track_caller)]
    fn glyph(
        &mut self,
        label: String,
        device: super::pad::Device,
        pad: Option<crate::Pad>,
    ) -> PromptView<'_> {
        let glyph = Glyph::of(pad);
        let index = self.index();
        let mut state = self.state.borrow_mut();
        let group = &mut state.draft[index];
        let element = group.add(Element::Prompt(Prompt {
            label,
            device,
            glyph,
            caption: None,
        }));
        PromptView {
            state: self.state,
            group: index,
            element,
        }
    }

    /// Describe a button and check whether it was clicked.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui) { let _ = ui.button("Resume").clicked(); }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn button(&mut self, label: impl Into<String>) -> ButtonView<'a> {
        self.pressed(label.into(), None)
    }

    /// Describe a card and check whether it was chosen.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui) { let _ = ui.card("Heal", "Restore health").key(2).chosen(); }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn card(&mut self, title: impl Into<String>, detail: impl Into<String>) -> ButtonView<'a> {
        self.pressed(title.into(), Some(detail.into()))
    }

    #[cfg_attr(feature = "dev", track_caller)]
    fn pressed(&mut self, label: String, detail: Option<String>) -> ButtonView<'a> {
        ButtonView {
            handle: self.control(label, detail),
            input: self.input,
            pressed: false,
        }
    }

    /// Stop the game over what this picture could not do, as a refused parameter does.
    pub(super) fn fail(&self, error: crate::Error) {
        self.state.borrow_mut().fault.get_or_insert(error);
    }

    /// Describe a modal of the game's menu, which stands in place of what else asks for attention.
    pub(super) fn menu(&mut self, title: &str, content: impl FnOnce(&mut Ui<'a>)) {
        let group = self.state.borrow().draft.len();
        self.modal(title, content).pausing();
        self.state.borrow_mut().draft[group].menu = true;
    }

    /// Describe the button in a corner that opens the game's menu, and check whether it was pressed.
    pub(super) fn corner(&mut self, label: &str) -> bool {
        let group = self.state.borrow().draft.len();
        let mut pressed = false;
        self.top_right(|ui| pressed = ui.button(label).key("menu").clicked());
        self.state.borrow_mut().draft[group].lone = true;
        pressed
    }

    /// Keep what comes next at the foot of the group, in sight while the rest of it scrolls.
    pub(super) fn foot(&mut self) {
        let index = self.index();
        let group = &mut self.state.borrow_mut().draft[index];
        group.foot = Some(group.elements.len());
    }

    /// Lend this group to the [`Ui`]s that are made while `content` runs. `part` tells its controls
    /// from those of another part that stood in their place.
    pub(super) fn lend<R>(&mut self, part: u64, content: impl FnOnce() -> R) -> R {
        let index = self.index();
        self.state.borrow_mut().within = Some((index, part));
        let result = content();
        self.state.borrow_mut().within = None;
        result
    }

    #[cfg_attr(feature = "dev", track_caller)]
    fn control(&mut self, label: String, detail: Option<String>) -> Handle<'a> {
        let index = self.index();
        let mut state = self.state.borrow_mut();
        let group = &mut state.draft[index];
        let number = group.elements.len();
        let id = key_id((group.place, self.ordinal, false, number as u64));
        group.add(Element::Control(Control {
            id,
            key: None,
            #[cfg(feature = "dev")]
            choice_key: None,
            label,
            detail,
            icon: None,
            enabled: true,
            works: Works::Press,
        }));
        Handle {
            state: self.state,
            group: index,
            element: number,
            ordinal: self.ordinal,
        }
    }
}

impl<'a> Ui<'a> {
    pub(super) fn of(context: &'a FrameContext<'_>) -> Self {
        let within = context.interface.borrow().within;
        Self {
            state: context.interface,
            input: context.input,
            place: within.map(|(group, _)| group),
            ordinal: within.map_or(0, |(_, part)| part),
            style: None,
        }
    }
}

impl FrameArgument for Ui<'_> {
    type Scratch = ();
    type Item<'a> = Ui<'a>;
    const USES_UI: bool = true;

    fn item<'a>((): &'a mut (), context: &'a FrameContext<'_>, _: &EventCursor) -> Result<Ui<'a>> {
        Ok(Ui::of(context))
    }
}

/// A text or title just described, which may take a style for this picture.
///
/// ```
/// fn show(mut ui: thrum::Ui) { let view: thrum::TextView<'_> = ui.text("Ready"); view.style(thrum::Style::new()); }
/// ```
pub struct TextView<'a> {
    state: &'a RefCell<Interface>,
    group: usize,
    element: usize,
}

impl TextView<'_> {
    /// Draw this text in a style. The words the style names are said over those of the
    /// `ui.styled` block it is in.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn title(mut ui: Ui) {
    ///     ui.top_center(|ui| ui.title("Chapter One").style(Style::new().color(Color::rgb(1.0, 0.7, 0.2))));
    /// }
    /// ```
    pub fn style(self, style: Style) {
        if let Element::Text(_, _, slot) =
            &mut self.state.borrow_mut().draft[self.group].elements[self.element]
        {
            *slot = Some(slot.map_or(style, |outer| style.over(outer)));
        }
    }
}

/// A prompt just described, which may take a caption.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Actions)] pub struct Walk { #[bind(Key::Space, Pad::SOUTH)] pub jump: Button }
/// fn hint(mut ui: Ui) { let view: thrum::PromptView<'_> = ui.prompt(Walk::JUMP); view.caption("Jump"); }
/// ```
pub struct PromptView<'a> {
    state: &'a RefCell<Interface>,
    group: usize,
    element: usize,
}

impl PromptView<'_> {
    /// Name what the prompt does beside its glyph. A button on a touch screen that says as much
    /// itself is shown once.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Actions)] pub struct Walk { #[bind(Key::Space, Pad::SOUTH)] pub jump: Button }
    /// fn hint(mut ui: Ui) { ui.prompt(Walk::JUMP).caption("Jump"); }
    /// ```
    pub fn caption(self, text: impl Into<String>) {
        if let Element::Prompt(prompt) =
            &mut self.state.borrow_mut().draft[self.group].elements[self.element]
        {
            let text = text.into();
            prompt.caption = (text != prompt.label).then_some(text);
        }
    }
}

/// Options for a modal or a page declared by a frame function.
///
/// ```
/// fn show(mut ui: thrum::Ui) { ui.modal("Choice", |_| {}).pausing(); }
/// ```
pub struct Modal<'a>(&'a RefCell<Interface>);

impl Modal<'_> {
    /// Hold the game clock while this modal is shown. In a match the game stays
    /// paused until the last pausing modal on any screen closes, and `Pause::off()`
    /// ends none of them. A modal shown because the game is paused must not be
    /// pausing: it would hold the pause it shows.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui) { ui.modal("Choice", |_| {}).pausing(); }
    /// ```
    pub fn pausing(self) {
        self.0.borrow_mut().draft_pause = true;
    }
}

/// Configure a button or card before checking whether it was activated.
///
/// ```
/// fn show(mut ui: thrum::Ui) { let _ = ui.button("Buy").enabled(false).clicked(); }
/// ```
pub struct ButtonView<'a> {
    handle: Handle<'a>,
    input: &'a ScreenInput,
    pressed: bool,
}

impl ButtonView<'_> {
    /// Give a control a stable identity within its group.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui) { let _ = ui.button("Back").key("back"); }
    /// ```
    #[must_use]
    pub fn key(self, key: impl std::fmt::Debug) -> Self {
        self.handle.key(key);
        self
    }

    /// Set whether the control accepts input.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui) { let _ = ui.button("Buy").enabled(false); }
    /// ```
    #[must_use]
    pub fn enabled(self, enabled: bool) -> Self {
        self.handle.control(|control| control.enabled = enabled);
        self
    }

    /// Also activate with a screen-only action.
    ///
    /// ```
    /// use thrum::{Button, Key, LocalActions, Ui};
    /// #[derive(LocalActions)] struct Menu { #[bind(Key::E)] select: Button }
    /// fn show(mut ui: Ui) { let _ = ui.button("Select").pressed_by(Menu::SELECT).clicked(); }
    /// ```
    #[must_use]
    pub fn pressed_by<A: ScreenActions>(mut self, action: Action<A, Button>) -> Self {
        let mut map = A::default();
        map.sample(&DeviceInput::frame::<A>(self.input));
        self.pressed = A::LOCAL && (action.get_mut)(&mut map).pressed;
        self
    }

    /// Read and consume this button's activation.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui) { let _ = ui.button("Back").clicked(); }
    /// ```
    pub fn clicked(self) -> bool {
        !self.handle.edits().is_empty() || self.pressed && self.handle.reachable()
    }

    /// Read and consume this card's activation.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui) { let _ = ui.card("Heal", "Restore health").chosen(); }
    /// ```
    pub fn chosen(self) -> bool {
        self.clicked()
    }
}
