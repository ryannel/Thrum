//! The files whose saves the window takes while it runs.

use winit::event_loop::EventLoopProxy;

use super::{App, UserEvent, WindowGame};
use crate::file_watch::{self, FileWatch, Kinds};

impl<G: WindowGame + 'static> App<G> {
    /// Watch the parameter file and the game's files. A watch that cannot start is reported and
    /// leaves `L`.
    #[expect(
        clippy::print_stderr,
        reason = "the person editing files is told that saves will not reload"
    )]
    pub(super) fn start_watch(&self, wake: &EventLoopProxy<UserEvent>) -> Option<FileWatch> {
        let files = self
            .params_path
            .iter()
            .map(|path| (path.clone(), Kinds::PARAMS))
            .chain(
                self.game
                    .reload_files()
                    .into_iter()
                    .map(|path| (path, Kinds::GAME)),
            );
        #[cfg(live_shaders)]
        let files = files.chain(crate::engine_shaders::files(&self.game.reload_files()));
        let files = files.collect();
        let wake = wake.clone();
        #[cfg(live_shaders)]
        let name = self.config.name;
        FileWatch::start(
            files,
            file_watch::TICK,
            Box::new(move |kinds| {
                #[cfg(live_shaders)]
                if kinds.shaders() {
                    crate::engine_shaders::reload(name);
                }
                #[cfg(not(live_shaders))]
                let _ = kinds;
                let _ = wake.send_event(UserEvent::FilesSaved);
            }),
        )
        .unwrap_or_else(|error| {
            eprintln!(
                "{}: cannot watch files ({error}); press L to reload them",
                self.config.name
            );
            None
        })
    }
}
