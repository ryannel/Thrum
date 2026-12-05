//! Input admitted to the ordinary window and to its window-addressed proof scripts.

use super::{App, WindowGame};
use crate::{KeyCode, PointerEvent};
use winit::{event::ElementState, window::CursorGrabMode};

impl<G: WindowGame + 'static> App<G> {
    pub(super) fn apply_pointer_capture(&mut self) {
        let Some(capture) = self.game.pointer_capture() else {
            return;
        };
        self.set_pointer_capture(capture);
    }

    pub(super) fn window_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        unattended: bool,
    ) -> Result<(), String> {
        if code == KeyCode::KeyR && !self.recovery.ready() {
            if self.recovery.failed() && state == ElementState::Pressed && !repeat {
                self.recovery.retry().and_then(|()| {
                    self.refresh_title();
                    if let Some(window) = &self.window {
                        window.request_redraw();
                    }
                    self.admit_recovery()
                })
            } else {
                Ok(())
            }
        } else if code == KeyCode::KeyR && self.surface_configuration_error.is_some() {
            if state == ElementState::Pressed && !repeat {
                self.invalidate_surface()
            } else {
                Ok(())
            }
        } else if self
            .game
            .shortcut_key(code, state == ElementState::Pressed, repeat)
        {
            self.input_changed();
            Ok(())
        } else if self.window_interface_input() {
            #[cfg(feature = "interface")]
            let result = self.interface_key(code, state, repeat, unattended);
            #[cfg(not(feature = "interface"))]
            let result = {
                let _ = unattended;
                Ok(())
            };
            result
        } else if code == KeyCode::KeyP && self.game.world().is_some() {
            if state == ElementState::Pressed && !repeat {
                self.pause.request(!self.pause.desired());
                self.game.observe_paused(self.pause.desired());
                self.sync_panel();
                self.reconcile_pause()
            } else {
                Ok(())
            }
        } else {
            self.set_key(code, state == ElementState::Pressed)
        }
    }

    pub(super) fn set_pointer_capture(&mut self, capture: bool) {
        let mode = if capture {
            CursorGrabMode::Locked
        } else {
            CursorGrabMode::None
        };
        if self.pointer_grab == mode {
            return;
        }
        let Some(window) = &self.window else { return };
        if capture && (self.placement.unattended().is_some() || !window.has_focus()) {
            return;
        }
        if window.set_cursor_grab(mode).is_ok() {
            window.set_cursor_visible(!capture);
            self.pointer_grab = mode;
            self.game.pointer_event(PointerEvent::Captured(capture));
        }
    }
}
