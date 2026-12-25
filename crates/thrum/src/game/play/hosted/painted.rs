//! The game's interface as the paint list of one picture.

use super::Source;

impl Source {
    #[expect(
        clippy::print_stderr,
        reason = "report a refused game interface to the platform log"
    )]
    pub(super) fn paint(&mut self, extent: [u32; 2]) -> Option<thrum_ui::PaintList> {
        let interface = self.interface.as_ref()?;
        let mut game = self.game.borrow_mut();
        #[cfg(feature = "dev")]
        if game.frozen_trace() {
            // Only the replay's router saw these contacts. Repainting here
            // would erase focus and pressed feedback, including at T-1.
            return game.trace_paint().cloned();
        }
        let mut interface = interface.borrow_mut();
        if game.recording.is_some()
            && let Some(layout) = interface.recorded_layout()
        {
            game.observe_layout(layout);
        }
        let (viewport_pts, insets_pts) = interface.touch_metrics(extent);
        game.screen
            .input
            .touch
            .set_viewport(viewport_pts, insets_pts);
        game.sync_touch_bindings();
        let draft = game.screen.interface.borrow();
        let cover = self.assets.loading.as_ref();
        let cover = cover.and_then(|loading| loading.borrow_mut().cover(&game.name));
        let groups = cover
            .as_ref()
            .map_or(&draft.draft[..], std::slice::from_ref);
        let modal = groups.iter().any(|group| group.place.exclusive());
        let touch = (!modal)
            .then(|| game.screen.input.touch.overlay())
            .flatten();
        interface.enlarge(&game);
        match interface.paint(extent, groups, touch, |_| {}) {
            Ok(paint) => {
                interface.error = None;
                Some(paint)
            }
            Err(error) => {
                let error = error.to_string();
                if interface.error.as_ref() != Some(&error) {
                    eprintln!("interface layout refused: {error}");
                    interface.error = Some(error);
                }
                None
            }
        }
    }
}
