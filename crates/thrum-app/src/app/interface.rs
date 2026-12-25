use std::collections::BTreeSet;

use objc2_app_kit::{NSPasteboard, NSPasteboardAccessBehavior, NSPasteboardTypeString};
use objc2_foundation::NSString;
use thrum_ui::{Contact, Event, TextSource};
use winit::{
    event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, Touch, TouchPhase},
    keyboard::ModifiersState,
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

use super::{App, WindowGame};
use crate::{ClipboardAccess, KeyCode, KeyResponse, reader::Reader};

#[derive(Default)]
pub(super) struct WindowInput {
    pub(super) modifiers: ModifiersState,
    cursor: Option<[f64; 2]>,
    buttons: BTreeSet<u16>,
    paste_held: bool,
    /// Whether the system's input methods write in a field now.
    writing: bool,
    /// The system's reader, for a player who does not see the screen.
    reader: Option<Reader>,
}

impl WindowInput {
    /// Let go of everything that is held.
    pub(super) fn release(&mut self) {
        *self = Self {
            writing: self.writing,
            reader: self.reader.take(),
            ..Self::default()
        };
    }

    /// Let the system's reader find the game in this window, which is not shown yet.
    #[expect(unsafe_code, reason = "the reader asks the window's own view")]
    pub(super) fn listen(&mut self, window: &Window, title: &str) {
        let handle = window.window_handle().map(|handle| handle.as_raw());
        if let Ok(RawWindowHandle::AppKit(handle)) = handle {
            // SAFETY: The view is the open window's, which the reader keeps.
            self.reader = Some(unsafe { Reader::new(handle.ns_view.as_ptr(), title) });
        }
    }
}

impl<G: WindowGame + 'static> App<G> {
    pub(super) fn interface_event(&mut self, event: Event<KeyCode>) -> Result<(), String> {
        let reply = self
            .game
            .interface_input(event, self.origin.elapsed())
            .map_err(|error| error.to_string())?;
        self.flush_clipboard_copy();
        match reply {
            KeyResponse::Ignored => Ok(()),
            KeyResponse::Edited => self.controls_edited(),
            KeyResponse::Input => {
                self.input_changed();
                Ok(())
            }
        }
    }

    /// Letters go to the field that a player writes in, ahead of the keys they are on. The game
    /// drops them where there is none.
    pub(super) fn interface_text(&mut self, event: &KeyEvent) -> Result<(), String> {
        let held = self.interface_input.modifiers;
        if event.state != ElementState::Pressed || held.super_key() || held.control_key() {
            return Ok(());
        }
        match crate::reader::letters(event) {
            Some(text) => self.interface_event(Event::Text(text, TextSource::Typed)),
            None => Ok(()),
        }
    }

    /// Tell the system's reader and its input methods what the screen says now, and take what the
    /// reader asks.
    pub(super) fn speak(&mut self) -> Result<(), String> {
        self.flush_clipboard_copy();
        let Some(window) = self.window.clone() else {
            return Ok(());
        };
        let input = &mut self.interface_input;
        if let Some(listens) = input.reader.as_ref().and_then(Reader::listens) {
            self.game.reader_listens(listens);
        }
        if let Some(spoken) = self.game.spoken() {
            let bounds = window.inner_size();
            let shown = self
                .presented_output
                .map(|shown| shown.output.output_extent);
            let [wide, high] = shown.unwrap_or([bounds.width, bounds.height]);
            let scale = [
                f64::from(bounds.width) / f64::from(wide.max(1)),
                f64::from(bounds.height) / f64::from(high.max(1)),
            ];
            let writing = spoken.writing.is_some();
            if std::mem::replace(&mut input.writing, writing) != writing {
                window.set_ime_allowed(writing);
            }
            if let Some(field) = spoken.writing.and_then(|(id, _)| spoken.part(id)) {
                let [x, y, wide, high] = field.bounds;
                window.set_ime_cursor_area(
                    winit::dpi::PhysicalPosition::new(x * scale[0], y * scale[1]),
                    winit::dpi::PhysicalSize::new(wide * scale[0], high * scale[1]),
                );
            }
            if let Some(reader) = &mut input.reader {
                reader.hear(&spoken, scale);
            }
        }
        let asks = input.reader.as_ref().map_or_default(Reader::asks);
        for ask in asks {
            self.interface_event(Event::Ask(ask))?;
        }
        Ok(())
    }

    /// The window took the keyboard or gave it up, which a reader follows.
    pub(super) fn interface_focus(&mut self, focused: bool) {
        if let Some(reader) = &mut self.interface_input.reader {
            reader.focused(focused);
        }
    }

    pub(super) fn flush_clipboard_copy(&mut self) {
        if let Some(text) = self.game.take_clipboard_copy() {
            self.game
                .clipboard_result(ClipboardAccess::Write, copy(&text));
        }
    }

    pub(super) fn interface_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        unattended: bool,
    ) -> Result<(), String> {
        let pressed = state == ElementState::Pressed;
        if code == KeyCode::KeyV {
            if !pressed && std::mem::take(&mut self.interface_input.paste_held) {
                return Ok(());
            }
            if pressed && self.interface_input.paste_held {
                return Ok(());
            }
            if pressed && !repeat && self.interface_input.modifiers.super_key() {
                self.interface_input.paste_held = true;
                let text = paste(unattended);
                self.game
                    .clipboard_result(ClipboardAccess::Read, text.is_some());
                return text.map_or(Ok(()), |text| {
                    self.interface_event(Event::Text(text, TextSource::Paste))
                });
            }
        }
        self.interface_event(crate::interface_key(
            code,
            pressed,
            repeat,
            self.interface_input.modifiers.shift_key(),
        ))
    }

    fn picture_point(&self, point: [f64; 2]) -> [f64; 2] {
        let (Some(window), Some(presented)) = (&self.window, self.presented_output) else {
            return point;
        };
        let bounds = window.inner_size();
        map_picture_point(
            point,
            [bounds.width, bounds.height],
            presented.output.output_extent,
        )
    }

    pub(super) fn interface_cursor(&mut self, point: [f64; 2]) -> Result<(), String> {
        self.interface_input.cursor = Some(point);
        let point = self.picture_point(point);
        if self.interface_input.buttons.is_empty() {
            return self.interface_event(Event::Hover(point));
        }
        let buttons = self.interface_input.buttons.clone();
        for button in buttons {
            self.interface_event(Event::Move(Contact::Pointer(button), point))?;
        }
        Ok(())
    }

    pub(super) fn interface_cursor_left(&mut self) -> Result<(), String> {
        if !self.interface_input.buttons.is_empty() {
            self.interface_cursor([-1e6; 2])?;
        }
        self.interface_input.cursor = None;
        Ok(())
    }

    pub(super) fn interface_mouse(
        &mut self,
        button: MouseButton,
        state: ElementState,
    ) -> Result<(), String> {
        let button = match button {
            MouseButton::Left => 0,
            MouseButton::Right => 1,
            MouseButton::Middle => 2,
            MouseButton::Back => 3,
            MouseButton::Forward => 4,
            MouseButton::Other(number) => number.saturating_add(5),
        };
        let contact = Contact::Pointer(button);
        let position = self
            .interface_input
            .cursor
            .map(|point| self.picture_point(point));
        let event = if state == ElementState::Pressed {
            self.interface_input.buttons.insert(button);
            Event::Press {
                contact,
                position,
                intent: None,
            }
        } else {
            self.interface_input.buttons.remove(&button);
            Event::Release(contact, position)
        };
        self.interface_event(event)
    }

    /// Where the pointer is on the picture. A game without an interface is not told where, and nothing is there.
    fn interface_pointer(&self) -> [f64; 2] {
        self.interface_input
            .cursor
            .map_or([-1e6; 2], |cursor| self.picture_point(cursor))
    }

    /// A wheel or two fingers on a trackpad moved what is under the pointer.
    pub(super) fn interface_wheel(&mut self, delta: MouseScrollDelta) -> Result<(), String> {
        /// How far one notch of a wheel goes, in points.
        const NOTCH: f64 = 40.0;
        let by = match delta {
            MouseScrollDelta::LineDelta(x, y) => [x, y].map(|lines| whole(lines) * NOTCH),
            MouseScrollDelta::PixelDelta(pixels) => {
                let density = self
                    .window
                    .as_ref()
                    .map_or(1.0, |window| window.scale_factor());
                [pixels.x, pixels.y].map(|side| side / density)
            }
        };
        self.interface_event(Event::Scroll(self.interface_pointer(), by))
    }

    /// Two fingers moved apart on a trackpad, by so large a part of what is under the pointer.
    pub(super) fn interface_pinch(&mut self, larger: f64) -> Result<(), String> {
        self.interface_event(Event::Pinch(self.interface_pointer(), 1.0 + larger))
    }

    pub(super) fn interface_touch(&mut self, touch: Touch) -> Result<(), String> {
        let contact = Contact::Touch(touch.id);
        let point = self.picture_point([touch.location.x, touch.location.y]);
        self.interface_event(match touch.phase {
            TouchPhase::Started => Event::Press {
                contact,
                position: Some(point),
                intent: None,
            },
            TouchPhase::Moved => Event::Move(contact, point),
            TouchPhase::Ended => Event::Release(contact, Some(point)),
            TouchPhase::Cancelled => Event::Cancel(contact),
        })
    }
}

// Both the pointer and the live bounds are in backing pixels. The layer
// fills those bounds with the last submitted picture during a resize.
fn map_picture_point(point: [f64; 2], bounds: [u32; 2], picture: [u32; 2]) -> [f64; 2] {
    if bounds == picture {
        return point;
    }
    [
        point[0] / f64::from(bounds[0].max(1)) * f64::from(picture[0]),
        point[1] / f64::from(bounds[1].max(1)) * f64::from(picture[1]),
    ]
}

#[expect(
    unsafe_code,
    reason = "AppKit's exported NSString constant has static lifetime"
)]
fn paste(unattended: bool) -> Option<String> {
    let board = NSPasteboard::generalPasteboard();
    if unattended && board.accessBehavior() != NSPasteboardAccessBehavior::AlwaysAllow {
        return None;
    }
    // SAFETY: the AppKit framework owns this immutable type constant.
    board
        .stringForType(unsafe { NSPasteboardTypeString })
        .map(|text| text.to_string())
}

#[expect(
    unsafe_code,
    reason = "AppKit's exported NSString constant has static lifetime"
)]
fn copy(text: &str) -> bool {
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    // SAFETY: the AppKit framework owns this immutable type constant.
    board.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString })
}

/// The lines a wheel went, with any part of one as a whole. A Mac makes a notch that is turned slowly a
/// tenth of a line, and it is a notch all the same.
fn whole(lines: f32) -> f64 {
    f64::from(lines.abs().ceil().copysign(lines))
}

#[cfg(test)]
mod tests {
    use super::{map_picture_point, whole};

    #[test]
    fn a_notch_turned_slowly_is_a_whole_one() {
        let said = [0.1, -0.1, 1.0, -1.0, 2.3, 0.0];
        assert_eq!(said.map(whole), [1.0, -1.0, 1.0, -1.0, 3.0, 0.0]);
    }

    #[test]
    fn picture_point_uses_the_picture_still_on_screen_in_both_directions() {
        let window = [1920, 1080];
        let fullscreen = [3456, 2168];
        let scaled = [2938, 1843];
        assert_eq!(
            map_picture_point([1728.0, 1084.0], fullscreen, window),
            [960.0, 540.0]
        );
        assert_eq!(
            map_picture_point([960.0, 540.0], window, scaled),
            [1469.0, 921.5]
        );
        assert_eq!(
            map_picture_point([96.5, 54.5], window, window),
            [96.5, 54.5]
        );
    }
}
