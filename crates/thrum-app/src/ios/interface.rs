//! UIKit output geometry and first-chance input routing.

use std::ffi::c_void;

use thrum_ui::{Ask, Contact, Event, Routed, TextSource};
use winit::{
    event::{ElementState, KeyEvent},
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

use super::{MobileGame, Shell};
use crate::ios_gesture::Phase;
use crate::{
    KeyCode, OutputMetrics,
    reader::{Reader, letters},
};

/// What the system hears of the screen, and what of its own keyboard is up.
#[derive(Default)]
pub(super) struct Voice {
    reader: Option<Reader>,
    /// The field that the system's keyboard writes in.
    writing: Option<u64>,
}

#[expect(
    unsafe_code,
    reason = "read the borrowed UIKit view synchronously on its main thread"
)]
pub(super) fn output(window: &Window, extent: [u32; 2]) -> Option<OutputMetrics> {
    unsafe extern "C" {
        fn thrum_ios_safe_area(view: *mut c_void, insets: *mut f64);
    }
    let RawWindowHandle::UiKit(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    let mut insets = [0.0; 4];
    // SAFETY: The shell owns this live window and the output buffer outlives the call.
    unsafe { thrum_ios_safe_area(handle.ui_view.as_ptr(), insets.as_mut_ptr()) };
    Some(OutputMetrics {
        extent,
        density: window.scale_factor(),
        insets,
    })
}

impl<G: MobileGame> Shell<G> {
    /// Let the system's reader find the game in this window, which is not shown yet.
    #[expect(unsafe_code, reason = "the reader asks the window's own view")]
    pub(super) fn listen(&mut self, window: &Window) {
        // A scene that comes back has a new view, and the reader begins again.
        self.voice = Voice::default();
        let handle = window.window_handle().map(|handle| handle.as_raw());
        if let Ok(RawWindowHandle::UiKit(handle)) = handle {
            // SAFETY: The view is the new window's, which the reader keeps.
            let reader = unsafe { Reader::new(handle.ui_view.as_ptr(), self.options.title) };
            self.voice.reader = Some(reader);
        }
    }

    /// Letters from the system's keyboard, whose return key is a field's end.
    pub(super) fn keyboard(&mut self, event: &KeyEvent) -> Result<(), String> {
        if event.state != ElementState::Pressed {
            return Ok(());
        }
        if event
            .text
            .as_deref()
            .is_some_and(|text| text == "\n" || text == "\r")
            && let Some(id) = self.voice.writing
        {
            return self.interface_event(Event::Ask(Ask::Enter(id)));
        }
        match letters(event) {
            Some(text) => self.interface_event(Event::Text(text, TextSource::Typed)),
            None => Ok(()),
        }
    }

    /// Tell the system's reader what the screen says now, bring its keyboard up for a field and take
    /// it away after, and take what the reader asks.
    pub(super) fn speak(&mut self) -> Result<(), String> {
        let (Some(input), Some(window)) = (&mut self.input, &self.window) else {
            return Ok(());
        };
        let voice = &mut self.voice;
        if let Some(listens) = voice.reader.as_ref().and_then(Reader::listens) {
            G::reader_listens(input, listens);
        }
        if let Some(spoken) = G::spoken(input) {
            let writing = spoken.writing.map(|(id, _)| id);
            if writing.is_some() != voice.writing.is_some() {
                window.set_ime_allowed(writing.is_some());
            }
            voice.writing = writing;
            if let Some(reader) = &mut voice.reader {
                reader.hear(&spoken, [1.0; 2]);
            }
        }
        let asks = voice.reader.as_ref().map_or_default(Reader::asks);
        for ask in asks {
            self.interface_event(Event::Ask(ask))?;
        }
        Ok(())
    }

    pub(super) fn interface_touch(
        &mut self,
        id: u64,
        phase: Phase,
        location: [f64; 2],
    ) -> Result<(), String> {
        let contact = Contact::Touch(id);
        let event = match phase {
            Phase::Started => Event::Press {
                contact,
                position: Some(location),
                intent: None,
            },
            Phase::Moved => Event::Move(contact, location),
            Phase::Ended => Event::Release(contact, Some(location)),
            Phase::Cancelled => Event::Cancel(contact),
        };
        self.interface_event(event)
    }

    pub(super) fn interface_event(&mut self, event: Event<KeyCode>) -> Result<(), String> {
        if let Some(input) = &mut self.input {
            G::event(input, event, self.origin.elapsed());
        }
        self.interface_input()
    }

    pub(super) fn interface_input(&mut self) -> Result<(), String> {
        let Some(input) = &mut self.input else {
            return Ok(());
        };
        let ui_scale = self.interface_scale;
        let density = self
            .window
            .as_ref()
            .map_or(1.0, |window| window.scale_factor());
        let physical = |point: [f64; 2]| point.map(|axis| axis * ui_scale);
        let mut axes = None;
        for routed in G::take_input(input) {
            let next = match routed {
                Routed::Game(Event::Press {
                    contact: Contact::Touch(id),
                    position: Some(point),
                    ..
                }) => self
                    .gesture
                    .touch(id, Phase::Started, physical(point), density),
                Routed::Game(Event::Move(Contact::Touch(id), point)) => {
                    self.gesture
                        .touch(id, Phase::Moved, physical(point), density)
                }
                Routed::Game(Event::Release(Contact::Touch(id), Some(point))) => self
                    .gesture
                    .touch(id, Phase::Ended, physical(point), density),
                Routed::Game(Event::Cancel(Contact::Touch(id))) => {
                    self.gesture.touch(id, Phase::Cancelled, [0.0; 2], density)
                }
                Routed::Interrupted => self.gesture.interrupt(),
                Routed::Resumed(held) => {
                    let touches =
                        held.into_iter()
                            .filter_map(|held| match (held.contact, held.position) {
                                (Contact::Touch(id), Some(point)) => Some((id, physical(point))),
                                _ => None,
                            });
                    self.gesture.resume(touches, density)
                }
                _ => None,
            };
            axes = next.or(axes);
        }
        if let Some(axes) = axes {
            self.send_axes(axes)?;
        }
        Ok(())
    }
}
