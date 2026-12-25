//! The controls that hold a value, a slider, a toggle and a choice, and what a player does to one.

use std::{cell::RefCell, ops::RangeInclusive};

use crate::Choice;

use super::{
    Control, Element, Glyph, Interface, Prompt, Ui, field::Written, key_id, picture::Cell,
};
use crate::frame::pad::{Device, Pad};

/// What a control does when it is worked.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Works {
    /// It is pressed: a button or a card.
    #[default]
    Press,
    Slider(Track),
    Toggle(bool),
    /// One of several, by its place among their words.
    Choice(Vec<String>, usize),
    /// The pages of a menu, side by side.
    Tabs(Vec<String>, usize),
    /// An action with the key and the pad button that work it, and what is said of them.
    Binding(Vec<Prompt>, Option<String>),
    /// An action that waits for the key or the button it is to have, and what to press.
    Waits {
        asks: String,
        takes_mouse: bool,
    },
    /// A cell of a hotbar or an inventory, pressed like a button.
    Slot(Cell),
    /// What follows it in its box is pressed as one.
    Tile,
    /// Text the player writes.
    Field(Written),
}

/// A slider's value among those it can have.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Track {
    pub(crate) low: f32,
    pub(crate) high: f32,
    pub(crate) value: f32,
    step: Option<f32>,
    unit: &'static str,
}

/// One thing a player did to a control that holds a value.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Edit {
    /// Pressed, as a button is.
    Press,
    /// Pressed to write in it.
    Take,
    /// Letters written where the caret is, a backspace among them.
    #[cfg_attr(
        not(feature = "ui"),
        expect(dead_code, reason = "only a laid-out interface has a keyboard")
    )]
    Typed(String),
    /// Set to a whole text, with the caret after so many of its letters.
    Write(String, usize),
    /// Moved so many steps, down below zero.
    Step(i16),
    /// Slid to a share of the way along.
    #[cfg_attr(
        not(feature = "ui"),
        expect(dead_code, reason = "only a laid-out interface has places")
    )]
    Along(f32),
    /// Set to a slider's own value.
    Value(f32),
    /// Set to the one at this place.
    Pick(usize),
}

impl Track {
    fn new(value: f32, range: &RangeInclusive<f32>) -> Self {
        let (low, high) = (*range.start(), *range.end());
        Self {
            low,
            high,
            value,
            step: None,
            unit: "",
        }
    }

    /// Whether it counts from nothing to all of something, which a player reads in hundredths.
    fn share(&self) -> bool {
        self.unit.is_empty() && self.low >= 0.0 && self.high.to_bits() == 1.0_f32.to_bits()
    }

    /// How far along its range the value is.
    #[cfg_attr(
        not(feature = "ui"),
        expect(dead_code, reason = "only a laid-out interface has places")
    )]
    pub(crate) fn along(&self) -> f32 {
        let along = (self.value - self.low) / (self.high - self.low);
        if along.is_finite() {
            along.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    fn worked(&self, edit: &Edit) -> f32 {
        let across = self.high - self.low;
        // A press of a key is a step a player sees. A pointer goes where it is put.
        let to =
            |step: f32, value: f32| ((value - self.low) / step).round().mul_add(step, self.low);
        let value = match edit {
            Edit::Press | Edit::Pick(_) | Edit::Take | Edit::Typed(_) | Edit::Write(..) => {
                return self.value;
            }
            Edit::Step(steps) => {
                let step = self.step.unwrap_or(across / 20.0);
                to(step, f32::from(*steps).mul_add(step, self.value))
            }
            Edit::Along(share) => to(
                self.step.unwrap_or(across / 100.0),
                across.mul_add(*share, self.low),
            ),
            Edit::Value(value) => *value,
        };
        if value.is_finite() && self.low <= self.high {
            value.clamp(self.low, self.high)
        } else {
            self.value
        }
    }

    fn read(&self, value: f32) -> String {
        if self.share() {
            return format!("{:.0}%", value * 100.0);
        }
        let step = self.step.unwrap_or((self.high - self.low) / 100.0);
        let whole = |number: f32| (number - number.round()).abs() < 1e-4;
        let places = if whole(step) && whole(self.low) {
            0
        } else if whole(step * 10.0) || step > 0.1 {
            1
        } else {
            2
        };
        let space = if self.unit.is_empty() || self.unit == "°" || self.unit == "%" {
            ""
        } else {
            " "
        };
        format!("{value:.places$}{space}{}", self.unit)
    }

    /// The value as a player reads it.
    pub(crate) fn shown(&self) -> String {
        self.read(self.value)
    }
}

impl Works {
    /// Whether it holds a value that left and right change.
    pub(crate) fn holds_value(&self) -> bool {
        !matches!(
            self,
            Self::Press | Self::Binding(..) | Self::Waits { .. } | Self::Slot(_) | Self::Tile
        )
    }

    /// Whether it is pressed and that is all.
    #[cfg_attr(
        not(feature = "ui"),
        expect(dead_code, reason = "only a laid-out interface has a pointer")
    )]
    pub(crate) const fn pressed(&self) -> bool {
        matches!(self, Self::Press | Self::Slot(_) | Self::Tile)
    }

    /// The value as a player reads it.
    pub(crate) fn shown(&self) -> Option<String> {
        match self {
            Self::Press | Self::Tile => None,
            Self::Slot(cell) => cell.count.map(|count| count.to_string()),
            Self::Field(written) => Some(written.text.clone()),
            Self::Slider(track) => Some(track.shown()),
            Self::Toggle(on) => Some(if *on { "On" } else { "Off" }.to_owned()),
            Self::Choice(words, at) | Self::Tabs(words, at) => words.get(*at).cloned(),
            Self::Waits { asks, .. } => Some(asks.clone()),
            Self::Binding(caps, _) => Some(
                caps.iter()
                    .map(|cap| cap.label.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
        }
    }

    /// Whether a player reads these words in it, beside its label.
    pub(crate) fn says(&self, text: &str) -> bool {
        let known = match self {
            Self::Tabs(names, _) => names.iter().any(|name| name.contains(text)),
            Self::Binding(_, Some(note)) => note.contains(text),
            _ => false,
        };
        known || self.shown().is_some_and(|shown| shown.contains(text))
    }

    /// What to do to have the value these words name, or why there is no such value.
    pub(crate) fn set_to(&self, words: &str) -> Result<Edit, String> {
        let words = words.trim();
        match self {
            Self::Press | Self::Binding(..) | Self::Waits { .. } | Self::Slot(_) | Self::Tile => {
                Err("it is pressed and holds no value".to_owned())
            }
            Self::Field(written) if words.chars().count() > written.most => {
                Err(format!("it takes {} letters at most", written.most))
            }
            Self::Field(_) => Ok(Edit::Write(words.to_owned(), usize::MAX)),
            Self::Toggle(on) => match words.to_ascii_lowercase().as_str() {
                "on" | "true" | "yes" => Ok(Edit::Step(1)),
                "off" | "false" | "no" => Ok(Edit::Step(-1)),
                _ => Err(format!("it is on or off, and now {}", on_off(*on))),
            },
            Self::Choice(options, _) | Self::Tabs(options, _) => options
                .iter()
                .position(|option| option.eq_ignore_ascii_case(words))
                .map(Edit::Pick)
                .ok_or_else(|| format!("it is one of {}", options.join(", "))),
            Self::Slider(track) => {
                let (number, scale) = match words.strip_suffix('%') {
                    Some(number) if track.share() => (number, 0.01),
                    _ => (words.trim_end_matches(track.unit), 1.0),
                };
                number
                    .trim()
                    .parse::<f32>()
                    .ok()
                    .map(|number| number * scale)
                    .filter(|number| (track.low..=track.high).contains(number))
                    .map(Edit::Value)
                    .ok_or_else(|| {
                        format!(
                            "it goes from {} to {}, so give a number from {} to {}",
                            track.read(track.low),
                            track.read(track.high),
                            track.low,
                            track.high
                        )
                    })
            }
        }
    }
}

const fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// A control just described, before what it holds is read.
#[derive(Clone, Copy)]
pub(super) struct Handle<'a> {
    pub(super) state: &'a RefCell<Interface>,
    pub(super) group: usize,
    pub(super) element: usize,
    pub(super) ordinal: usize,
}

impl Handle<'_> {
    pub(super) fn control<R>(&self, change: impl FnOnce(&mut Control) -> R) -> R {
        let mut state = self.state.borrow_mut();
        let Element::Control(control) = &mut state.draft[self.group].elements[self.element] else {
            unreachable!("a control's view points to its own control")
        };
        change(control)
    }

    pub(super) fn key(&self, key: impl std::fmt::Debug) {
        let name = format!("{key:?}");
        let key = key_id(&name);
        let place = self.state.borrow().draft[self.group].place;
        let id = key_id((place, self.ordinal, true, key));
        self.control(|control| {
            control.id = id;
            control.key = Some(key);
            // Keep the text already formatted for this key. Trace reports
            // can name it without reversing or publishing an internal hash.
            #[cfg(feature = "dev")]
            {
                control.choice_key = Some(name);
            }
        });
    }

    /// Whether the control takes input now: it is enabled, and no modal stands over it.
    pub(super) fn reachable(&self) -> bool {
        let covered = {
            let state = self.state.borrow();
            state.modal() && !state.draft[self.group].exclusive()
        };
        !covered && self.control(|control| control.enabled)
    }

    /// Read and consume what was done to the control since the last picture.
    pub(super) fn edits(&self) -> Vec<Edit> {
        if !self.reachable() {
            return Vec::new();
        }
        let state = &mut *self.state.borrow_mut();
        let Element::Control(control) = &state.draft[self.group].elements[self.element] else {
            unreachable!("a control's view points to its own control")
        };
        let id = control.id;
        if let Some(action) = &mut state.test_activation
            && !action.consumed
            && action.id == id
            && action.target.matches(control)
        {
            action.consumed = true;
            return vec![action.edit.clone()];
        }
        let mut edits = Vec::new();
        state.edits.retain(|(of, edit)| {
            let own = *of == id;
            if own {
                edits.push(edit.clone());
            }
            !own
        });
        if state.activation == Some(id) {
            state.activation = None;
            edits.push(Edit::Press);
        }
        edits
    }
}

macro_rules! row_words {
    ($call:literal) => {
        /// Give a control a stable identity within its group.
        ///
        /// ```
        #[doc = concat!("fn show(mut ui: thrum::Ui, mut mix: thrum::Screen<Row>) { ", $call, ".key(\"row\"); }")]
        /// # #[derive(Default)] struct Row { level: f32, on: bool, kind: Kind }
        /// # #[derive(thrum::Data, Default, Copy)] enum Kind { #[default] One, Two }
        /// ```
        pub fn key(self, key: impl std::fmt::Debug) -> Self {
            self.handle.key(key);
            self
        }

        /// Set whether the control accepts input.
        ///
        /// ```
        #[doc = concat!("fn show(mut ui: thrum::Ui, mut mix: thrum::Screen<Row>) { ", $call, ".enabled(false); }")]
        /// # #[derive(Default)] struct Row { level: f32, on: bool, kind: Kind }
        /// # #[derive(thrum::Data, Default, Copy)] enum Kind { #[default] One, Two }
        /// ```
        pub fn enabled(self, enabled: bool) -> Self {
            self.handle.control(|control| control.enabled = enabled);
            self
        }

        /// Take what the player did and say whether the value is another one now.
        ///
        /// ```
        #[doc = concat!("fn show(mut ui: thrum::Ui, mut mix: thrum::Screen<Row>) { if ", $call, ".changed() { /* tell somebody */ } }")]
        /// # #[derive(Default)] struct Row { level: f32, on: bool, kind: Kind }
        /// # #[derive(thrum::Data, Default, Copy)] enum Kind { #[default] One, Two }
        /// ```
        pub fn changed(mut self) -> bool {
            self.settle()
        }
    };
}

/// A slider just described. It changes its value when it is dropped, at the end of the statement.
///
/// ```
/// fn show(mut ui: thrum::Ui, mut volume: thrum::Screen<f32>) {
///     let slider: thrum::SliderView<'_, '_> = ui.slider("Volume", &mut volume, 0.0..=1.0);
///     drop(slider);
/// }
/// ```
pub struct SliderView<'a, 'v> {
    handle: Handle<'a>,
    value: &'v mut f32,
    track: Track,
    settled: bool,
}

#[expect(
    clippy::return_self_not_must_use,
    reason = "a value's control does its work when its statement ends"
)]
impl SliderView<'_, '_> {
    row_words!("ui.slider(\"Volume\", &mut mix.level, 0.0..=1.0)");

    /// How far one press of a key or a pad's direction moves it, and the values between which a
    /// pointer stops. Without it a press moves a twentieth of the way.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui, mut lives: thrum::Screen<f32>) {
    ///     ui.slider("Lives", &mut lives, 1.0..=9.0).step(1.0);
    /// }
    /// ```
    pub fn step(mut self, step: f32) -> Self {
        self.track.step = (step.is_finite() && step > 0.0).then_some(step);
        self.show();
        self
    }

    /// The unit written after the number. A slider from zero to one without a unit reads in
    /// percent.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui, mut angle: thrum::Screen<f32>) {
    ///     ui.slider("Field of view", &mut angle, 60.0..=100.0).step(5.0).unit("°");
    /// }
    /// ```
    pub fn unit(mut self, unit: &'static str) -> Self {
        self.track.unit = unit;
        self.show();
        self
    }

    fn show(&self) {
        let track = self.track;
        self.handle
            .control(|control| control.works = Works::Slider(track));
    }

    fn settle(&mut self) -> bool {
        if std::mem::replace(&mut self.settled, true) {
            return false;
        }
        for edit in self.handle.edits() {
            self.track.value = self.track.worked(&edit);
        }
        let changed = self.track.value.to_bits() != self.value.to_bits();
        if changed {
            *self.value = self.track.value;
            self.show();
        }
        changed
    }
}

impl Drop for SliderView<'_, '_> {
    fn drop(&mut self) {
        self.settle();
    }
}

/// A toggle just described. It changes its value when it is dropped, at the end of the statement.
///
/// ```
/// fn show(mut ui: thrum::Ui, mut subtitles: thrum::Screen<bool>) {
///     let toggle: thrum::ToggleView<'_, '_> = ui.toggle("Subtitles", &mut subtitles);
///     drop(toggle);
/// }
/// ```
pub struct ToggleView<'a, 'v> {
    handle: Handle<'a>,
    value: &'v mut bool,
    settled: bool,
}

#[expect(
    clippy::return_self_not_must_use,
    reason = "a value's control does its work when its statement ends"
)]
impl ToggleView<'_, '_> {
    row_words!("ui.toggle(\"Subtitles\", &mut mix.on)");

    fn settle(&mut self) -> bool {
        if std::mem::replace(&mut self.settled, true) {
            return false;
        }
        let before = *self.value;
        let after = self
            .handle
            .edits()
            .into_iter()
            .fold(before, |on, edit| match edit {
                Edit::Press => !on,
                Edit::Step(steps) => steps > 0,
                _ => on,
            });
        if after != before {
            *self.value = after;
            self.handle
                .control(|control| control.works = Works::Toggle(after));
        }
        after != before
    }
}

impl Drop for ToggleView<'_, '_> {
    fn drop(&mut self) {
        self.settle();
    }
}

/// A choice just described. It changes its value when it is dropped, at the end of the statement.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Data, Default, Copy)] enum Speed { #[default] Slow, Fast }
/// fn show(mut ui: Ui, mut speed: Screen<Speed>) {
///     let choice: thrum::ChoiceView<'_, '_, Speed> = ui.choice("Speed", &mut speed);
///     drop(choice);
/// }
/// ```
pub struct ChoiceView<'a, 'v, T: Choice> {
    handle: Handle<'a>,
    value: &'v mut T,
    settled: bool,
}

#[expect(
    clippy::return_self_not_must_use,
    reason = "a value's control does its work when its statement ends"
)]
impl<T: Choice> ChoiceView<'_, '_, T> {
    row_words!("ui.choice(\"Kind\", &mut mix.kind)");

    /// Other labels for the choices, in the order they are declared, as for a translation.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Data, Default, Copy)] enum Speed { #[default] Slow, Fast }
    /// fn show(mut ui: Ui, mut speed: Screen<Speed>) {
    ///     ui.choice("Tempo", &mut *speed).labels(["Langsam", "Schnell"]);
    /// }
    /// ```
    pub fn labels<L: Into<String>>(self, labels: impl IntoIterator<Item = L>) -> Self {
        self.handle.control(|control| {
            if let Works::Choice(options, _) = &mut control.works {
                for (option, label) in options.iter_mut().zip(labels) {
                    *option = label.into();
                }
            }
        });
        self
    }

    fn settle(&mut self) -> bool {
        if std::mem::replace(&mut self.settled, true) {
            return false;
        }
        let before = self.value.index();
        let after = pick(before, T::LABELS.len(), &self.handle.edits());
        if after == before {
            return false;
        }
        *self.value = T::at(after);
        self.handle.control(|control| {
            if let Works::Choice(_, at) = &mut control.works {
                *at = after;
            }
        });
        true
    }
}

impl<T: Choice> Drop for ChoiceView<'_, '_, T> {
    fn drop(&mut self) {
        self.settle();
    }
}

/// Which of `count` is chosen after these. It goes round, so every one is a press away.
fn pick(before: usize, count: usize, edits: &[Edit]) -> usize {
    let round = i64::try_from(count.max(1)).unwrap_or(i64::MAX);
    edits.iter().fold(before, |at, edit| {
        let step = match edit {
            Edit::Press => 1,
            Edit::Step(steps) => i64::from(*steps),
            Edit::Pick(at) => return (*at).min(count.saturating_sub(1)),
            Edit::Along(_) | Edit::Value(_) | Edit::Take | Edit::Typed(_) | Edit::Write(..) => 0,
        };
        let at = i64::try_from(at).unwrap_or(0) + step;
        usize::try_from(at.rem_euclid(round)).unwrap_or(0)
    })
}

impl<'a> Ui<'a> {
    /// Describe a slider and have the player change its value. Left and right move it, and a
    /// pointer or a finger slides it. From zero to one it reads in percent.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui, mut mix: thrum::Screen<thrum::Mix>) {
    ///     ui.slider("Music", &mut mix.music, 0.0..=1.0);
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn slider<'v>(
        &mut self,
        label: impl Into<String>,
        value: &'v mut f32,
        range: RangeInclusive<f32>,
    ) -> SliderView<'a, 'v> {
        let track = Track::new(*value, &range);
        SliderView {
            handle: self.holding(label.into(), Works::Slider(track)),
            value,
            track,
            settled: false,
        }
    }

    /// Describe a toggle and have the player change its value. A press turns it over.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui, mut subtitles: thrum::Screen<bool>) {
    ///     ui.toggle("Subtitles", &mut subtitles);
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn toggle<'v>(
        &mut self,
        label: impl Into<String>,
        value: &'v mut bool,
    ) -> ToggleView<'a, 'v> {
        ToggleView {
            handle: self.holding(label.into(), Works::Toggle(*value)),
            value,
            settled: false,
        }
    }

    /// Describe a choice of several and have the player change its value. Left and right go
    /// through them, and a press takes the next. The choices are an enum's plain names.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Data, Default, Copy)] enum Speed { #[default] Slow, Fast }
    /// fn show(mut ui: Ui, mut speed: Screen<Speed>) {
    ///     ui.choice("Speed", &mut *speed);
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn choice<'v, T: Choice>(
        &mut self,
        label: impl Into<String>,
        value: &'v mut T,
    ) -> ChoiceView<'a, 'v, T> {
        let words = T::LABELS.iter().map(ToString::to_string).collect();
        ChoiceView {
            handle: self.holding(label.into(), Works::Choice(words, value.index())),
            value,
            settled: false,
        }
    }

    /// The names of a menu's pages side by side, and which is open now.
    pub(crate) fn tabs(&mut self, names: Vec<String>, at: usize) -> usize {
        let count = names.len();
        if self.input.device == Device::Pad {
            let turns = [Pad::LEFT_SHOULDER, Pad::RIGHT_SHOULDER].map(|button| Prompt {
                label: button.glyph().to_owned(),
                device: Device::Pad,
                glyph: Glyph::Pad,
                caption: None,
            });
            let index = self.index();
            self.state.borrow_mut().draft[index].turns = Some(turns);
        }
        let handle = self.holding(String::new(), Works::Tabs(names, at));
        let after = match handle.edits().as_slice() {
            // A press opens the page, which is open already.
            [Edit::Press] => at,
            edits => pick(at, count, edits),
        };
        handle.control(|control| {
            if let Works::Tabs(_, open) = &mut control.works {
                *open = after;
            }
        });
        after
    }

    /// An action with its key and pad button, or waiting for them. Whether it was pressed to have
    /// others.
    pub(crate) fn binding(&mut self, label: String, key: &str, works: Works) -> bool {
        let handle = self.holding(label, works);
        handle.key(key);
        handle.edits().contains(&Edit::Press)
    }

    /// A choice among words that are known only as the game runs. Returns the one that is chosen.
    pub(crate) fn choose(
        &mut self,
        label: &str,
        key: &str,
        words: &[&str],
        at: usize,
        enabled: bool,
    ) -> usize {
        let words: Vec<String> = words.iter().map(ToString::to_string).collect();
        let count = words.len();
        let handle = self.holding(label.to_owned(), Works::Choice(words, at));
        handle.key(key);
        handle.control(|control| control.enabled = enabled);
        let after = pick(at, count, &handle.edits());
        handle.control(|control| {
            if let Works::Choice(_, at) = &mut control.works {
                *at = after;
            }
        });
        after
    }

    #[cfg_attr(feature = "dev", track_caller)]
    pub(super) fn holding(&mut self, label: String, works: Works) -> Handle<'a> {
        let handle = self.control(label, None);
        handle.control(|control| control.works = works);
        handle
    }
}

#[cfg(test)]
mod tests;
