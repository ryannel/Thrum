//! Text a player writes: with a keyboard, with the system's own on a phone, and from a sheet of
//! letters with a pad.

use super::{Align, Edit, Interface, Size, Style, Ui, Works, value::Handle};
use crate::Device;

/// What a line takes as the way to its start and to its end, as a line editor's own keys give them.
pub(crate) const START: char = '\u{1}';
pub(crate) const END: char = '\u{5}';

/// What a field shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Written {
    pub(crate) text: String,
    /// What it says while it is empty.
    pub(crate) hint: String,
    /// The most characters it takes.
    pub(crate) most: usize,
    /// Where the next letter goes, in characters, while the player writes in it.
    pub(crate) caret: Option<usize>,
}

/// The field a player writes in, and where in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Typing {
    pub(crate) id: u64,
    pub(crate) caret: usize,
}

/// The sheet of letters a pad writes with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Letters {
    id: u64,
    upper: bool,
}

impl Interface {
    /// Have the player write in this field from here on, at its end.
    pub(crate) fn write_in(&mut self, id: u64) {
        if self.typing.is_none_or(|typing| typing.id != id) {
            self.typing = Some(Typing {
                id,
                caret: usize::MAX,
            });
        }
    }

    /// The field that letters go to now: the one the player writes in, or the one that has the focus.
    pub(crate) fn field(&self) -> Option<(u64, &Written)> {
        let id = self.typing.map(|typing| typing.id);
        let id = id.or_else(|| {
            self.focus
                .filter(|_| self.modal() && self.letters.is_none())
        })?;
        self.controls().find_map(|control| match &control.works {
            Works::Field(written) if control.id == id && control.enabled => Some((id, written)),
            _ => None,
        })
    }

    /// The field the player writes in, and how many letters stand before the caret.
    #[cfg_attr(
        not(feature = "ui"),
        expect(dead_code, reason = "only a laid-out interface has a reader")
    )]
    pub(crate) fn writing(&self) -> Option<(u64, usize)> {
        let typing = self.typing?;
        let (_, written) = self.field()?;
        Some((typing.id, written.caret?))
    }

    /// Take letters, a step back over one, or the way to an end of the line, for the field the player
    /// writes in. False if there is none. Whoever has a keyboard needs no pad's sheet of letters.
    #[cfg_attr(
        not(feature = "ui"),
        expect(dead_code, reason = "only a laid-out interface has a keyboard")
    )]
    pub(crate) fn typed(&mut self, text: &str) -> bool {
        let sheet = self.close_letters();
        let Some(id) = sheet.or_else(|| Some(self.field()?.0)) else {
            return false;
        };
        self.write_in(id);
        self.edits.push((id, Edit::Typed(text.to_owned())));
        true
    }

    /// Put a pad's sheet of letters away, with the focus back on the field it was open for.
    pub(crate) fn close_letters(&mut self) -> Option<u64> {
        let id = self.letters.take()?.id;
        self.focus = Some(id);
        Some(id)
    }

    /// Take a key while the player writes in a field, whose letters come as text. False if the key
    /// still does what it does without one.
    pub(crate) fn writes_with(&mut self, key: Option<crate::Key>) -> bool {
        use crate::Key::{Down, Enter, Escape, Left, Right, Tab, Up};
        let Some((id, _)) = self.field().filter(|_| self.typing.is_some()) else {
            return false;
        };
        let modal = self.modal();
        match key {
            Some(Left) => self.edits.push((id, Edit::Step(-1))),
            Some(Right) => self.edits.push((id, Edit::Step(1))),
            // A menu has these for its focus and its close.
            Some(Enter | Escape | Tab | Up | Down) if modal => return false,
            Some(Enter) => self.edits.push((id, Edit::Press)),
            Some(Escape) => self.typing = None,
            _ => {}
        }
        true
    }

    /// Take what a reader or the system's own keyboard asks of a control.
    #[cfg(all(
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) fn asked(&mut self, ask: thrum_ui::Ask) {
        use thrum_ui::Ask;
        match ask {
            Ask::Press(id) if self.is_field(id) => self.edits.push((id, Edit::Take)),
            Ask::Press(id) | Ask::Enter(id) => self.edits.push((id, Edit::Press)),
            Ask::Focus(id) if self.modal() => self.focus = Some(id),
            Ask::Focus(id) if self.is_field(id) => self.write_in(id),
            Ask::Focus(_) => {}
            Ask::Step(id, steps) => {
                self.step(id, steps);
            }
            Ask::Write(id, text, caret) => {
                self.write_in(id);
                self.edits.push((id, Edit::Write(text, caret)));
            }
        }
    }

    /// Whether this control is a line to write in, and can be.
    pub(crate) fn is_field(&self, id: u64) -> bool {
        self.controls().any(|control| {
            control.id == id && control.enabled && matches!(control.works, Works::Field(_))
        })
    }

    /// Follow the focus: with a keyboard a menu's field is written in as soon as it has it. A finger
    /// asks for it, since a keyboard then takes half the screen, and a pad has a sheet of letters.
    pub(super) fn settle_typing(&mut self) {
        if self.modal() {
            match self.focus.filter(|id| self.is_field(*id)) {
                Some(id) if self.device == Device::Keys => self.write_in(id),
                Some(id) if self.device == Device::Touch => {
                    self.typing = self.typing.filter(|typing| typing.id == id);
                }
                _ => self.typing = None,
            }
        } else if self.typing.is_some_and(|typing| !self.is_field(typing.id)) {
            self.typing = None;
        }
    }
}

/// Write these letters into a text at a place in it, counted in characters. A backspace takes the
/// letter before it away and a delete the one after, and the caret goes to either end.
fn write(text: &mut String, caret: &mut usize, most: usize, typed: &str) {
    let mut letters: Vec<char> = text.chars().collect();
    *caret = (*caret).min(letters.len());
    for letter in typed.chars() {
        match letter {
            '\u{8}' if *caret > 0 => {
                *caret -= 1;
                letters.remove(*caret);
            }
            '\u{7f}' if *caret < letters.len() => {
                letters.remove(*caret);
            }
            START => *caret = 0,
            END => *caret = letters.len(),
            _ if letter.is_control() || letters.len() >= most => {}
            _ => {
                letters.insert(*caret, letter);
                *caret += 1;
            }
        }
    }
    *text = letters.into_iter().collect();
}

/// A field just described. It changes its text when it is dropped, at the end of the statement.
///
/// ```
/// fn show(mut ui: thrum::Ui, mut name: thrum::Screen<String>) {
///     let field: thrum::FieldView<'_, '_> = ui.field("Name", &mut name);
///     drop(field);
/// }
/// ```
pub struct FieldView<'a, 'v> {
    handle: Handle<'a>,
    ui: Ui<'a>,
    value: &'v mut String,
    most: usize,
    settled: Option<Outcome>,
}

/// What came of a field in one picture.
#[derive(Clone, Copy, Default)]
struct Outcome {
    changed: bool,
    entered: bool,
}

#[expect(
    clippy::return_self_not_must_use,
    reason = "a value's control does its work when its statement ends"
)]
impl FieldView<'_, '_> {
    /// The most letters it takes. It takes 32 unless it says so.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui, mut name: thrum::Screen<String>) { ui.field("Name", &mut name).most(12); }
    /// ```
    pub fn most(mut self, letters: usize) -> Self {
        self.most = letters.max(1);
        self.written(|written, most| written.most = most);
        self
    }

    /// What it says, faintly, while nothing is written in it.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui, mut name: thrum::Screen<String>) { ui.field("Name", &mut name).hint("Captain"); }
    /// ```
    pub fn hint(self, words: impl Into<String>) -> Self {
        self.written(|written, _| written.hint = words.into());
        self
    }

    /// Give it a stable identity within its group.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui, mut name: thrum::Screen<String>) { ui.field("Name", &mut name).key("name"); }
    /// ```
    pub fn key(self, key: impl std::fmt::Debug) -> Self {
        self.handle.key(key);
        self
    }

    /// Set whether it can be written in.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui, mut name: thrum::Screen<String>) { ui.field("Name", &mut name).enabled(false); }
    /// ```
    pub fn enabled(self, enabled: bool) -> Self {
        self.handle.control(|control| control.enabled = enabled);
        self
    }

    /// Take what the player wrote and say whether the text is another one now.
    ///
    /// ```
    /// fn show(mut ui: thrum::Ui, mut name: thrum::Screen<String>) {
    ///     if ui.field("Name", &mut name).changed() { /* look it up */ }
    /// }
    /// ```
    pub fn changed(mut self) -> bool {
        self.settle().changed
    }

    /// Take what the player wrote and say whether they are done with it: they pressed Enter, or
    /// "Done" on a phone's keyboard or on a pad's sheet of letters.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn show(mut ui: Ui, mut name: Screen<String>) {
    ///     ui.modal("Who are you?", |ui| if ui.field("Name", &mut name).entered() { /* begin */ });
    /// }
    /// ```
    pub fn entered(mut self) -> bool {
        self.settle().entered
    }

    fn written(&self, change: impl FnOnce(&mut Written, usize)) {
        let most = self.most;
        self.handle.control(|control| {
            if let Works::Field(written) = &mut control.works {
                change(written, most);
            }
        });
    }

    fn settle(&mut self) -> Outcome {
        if let Some(done) = self.settled {
            return done;
        }
        let before = self.value.clone();
        let mut entered = false;
        let id = self.handle.control(|control| control.id);
        let state = self.handle.state;
        let mut caret = state
            .borrow()
            .typing
            .filter(|typing| typing.id == id)
            .map(|typing| typing.caret);
        for edit in self.handle.edits() {
            let mut at = caret.unwrap_or(usize::MAX);
            let end = self.value.chars().count();
            match edit {
                Edit::Typed(letters) => write(self.value, &mut at, self.most, &letters),
                Edit::Write(text, place) => {
                    self.value.clear();
                    write(self.value, &mut 0, self.most, &text);
                    at = place;
                }
                Edit::Step(steps) => at = at.min(end).saturating_add_signed(steps.into()),
                Edit::Press if state.borrow().device == Device::Pad => {
                    state.borrow_mut().letters = Some(Letters {
                        id,
                        upper: end == 0,
                    });
                }
                Edit::Press => entered = true,
                Edit::Take => {
                    let mut state = state.borrow_mut();
                    state.write_in(id);
                    if state.modal() {
                        state.focus = Some(id);
                    }
                }
                Edit::Along(_) | Edit::Value(_) | Edit::Pick(_) => {}
            }
            caret = caret.map(|_| at);
        }
        entered |= self.letters(id);
        let end = self.value.chars().count();
        {
            let mut state = state.borrow_mut();
            if entered && (state.device == Device::Touch || !state.modal()) {
                state.typing = None;
            }
            if let Some(typing) = state.typing.as_mut().filter(|typing| typing.id == id) {
                typing.caret = caret.unwrap_or(typing.caret).min(end);
                caret = Some(typing.caret);
            } else {
                caret = None;
            }
        }
        let text = self.value.clone();
        self.written(|written, _| (written.text, written.caret) = (text, caret));
        let done = Outcome {
            changed: *self.value != before,
            entered,
        };
        self.settled = Some(done);
        done
    }

    /// Describe the sheet of letters a pad writes with, while it is open for this field. Whether the
    /// player is done.
    fn letters(&mut self, id: u64) -> bool {
        const ROWS: [&str; 4] = ["abcdefghij", "klmnopqrst", "uvwxyz-'.!", "1234567890"];
        let Some(mut letters) = self.handle.state.borrow().letters else {
            return false;
        };
        if letters.id != id {
            return false;
        }
        let title = self.handle.control(|control| control.label.clone());
        let mut typed = String::new();
        let mut done = false;
        let group = self.handle.state.borrow().draft.len();
        let (value, most) = (&mut *self.value, self.most);
        self.ui.place = None;
        self.ui.modal(title, |ui| {
            let line = Style::new().size(Size::Large).align(Align::Center);
            ui.text(format!("{value}_")).style(line);
            ui.grid(10, |ui| {
                for letter in ROWS.iter().flat_map(|row| row.chars()) {
                    let shown = if letters.upper {
                        letter.to_ascii_uppercase()
                    } else {
                        letter
                    };
                    if ui.button(shown).key(("letter", letter)).clicked() {
                        typed.push(shown);
                    }
                }
            })
            .gap(4.0);
            ui.row(|ui| {
                let case = if letters.upper { "abc" } else { "ABC" };
                if ui.button(case).key("case").clicked() {
                    letters.upper = !letters.upper;
                } else if !typed.is_empty() {
                    // A name begins with a large letter and goes on in small ones.
                    letters.upper = false;
                }
                if ui.button("Space").key("space").clicked() {
                    typed.push(' ');
                }
                if ui.button("Erase").key("erase").clicked() {
                    typed.push('\u{8}');
                }
                done = ui.button("Done").key("done").clicked();
            });
        });
        let mut caret = usize::MAX;
        write(value, &mut caret, most, &typed);
        let mut state = self.handle.state.borrow_mut();
        state.draft[group].alone = true;
        state.letters = (!done).then_some(letters);
        if done {
            state.focus = Some(id);
        }
        done
    }
}

impl Drop for FieldView<'_, '_> {
    fn drop(&mut self) {
        self.settle();
    }
}

impl<'a> Ui<'a> {
    /// Describe a line for the player to write in: a name, a code, what to say. With a keyboard they
    /// type, on a phone its own keyboard comes up, and with a pad they choose from a sheet of
    /// letters.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn who(mut ui: Ui, mut name: Screen<String>) {
    ///     ui.modal("Who are you?", |ui| {
    ///         let done = ui.field("Name", &mut name).hint("Captain").entered();
    ///         if ui.button("Begin").enabled(!name.is_empty()).clicked() || done { /* begin */ }
    ///     });
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn field<'v>(
        &mut self,
        label: impl Into<String>,
        text: &'v mut String,
    ) -> FieldView<'a, 'v> {
        const MOST: usize = 32;
        let written = Written {
            text: text.clone(),
            hint: String::new(),
            most: MOST,
            caret: None,
        };
        FieldView {
            handle: self.holding(label.into(), Works::Field(written)),
            ui: Ui { ..*self },
            value: text,
            most: MOST,
            settled: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_go_in_at_the_caret_and_a_full_field_takes_no_more() {
        let (mut text, mut caret) = ("Ada".to_owned(), usize::MAX);
        write(&mut text, &mut caret, 6, " L\n!!!");
        assert_eq!((text.as_str(), caret), ("Ada L!", 6));
        caret = 3;
        write(&mut text, &mut caret, 6, "\u{8}\u{7f}é");
        assert_eq!((text.as_str(), caret), ("AdéL!", 3));
        write(&mut text, &mut caret, 6, "\u{8}\u{8}\u{8}\u{8}");
        assert_eq!((text.as_str(), caret), ("L!", 0));
        write(&mut text, &mut caret, 6, "\u{5}?\u{1}A");
        assert_eq!((text.as_str(), caret), ("AL!?", 1));
    }
}
