use super::super::{TestGame, restart::Restart};

#[cfg(target_os = "macos")]
type SendEntry = Box<dyn FnMut(&str) + Send>;
#[cfg(target_arch = "wasm32")]
type SendEntry = Box<dyn FnMut(&str)>;

pub(super) struct Report {
    seen: Option<(u64, u64, usize)>,
    send: SendEntry,
}

impl Report {
    pub(super) fn new(send: SendEntry) -> Self {
        Self { seen: None, send }
    }

    pub(super) fn publish(&mut self, game: &TestGame) {
        let state = &game.authority.state;
        let key = (game.runtime.timeline(), state.scene_entered, state.scene);
        if self.seen == Some(key) {
            return;
        }
        self.seen = Some(key);
        if let Some(record) = Restart::record(game) {
            (self.send)(&record);
        }
    }
}

#[cfg(target_os = "macos")]
pub(super) fn read(path: &std::ffi::OsStr) -> Option<Restart> {
    Restart::read(&std::fs::read_to_string(path).ok()?)
}

#[cfg(target_os = "macos")]
pub(super) fn write(path: &std::path::Path, value: &str) {
    let temporary = path.with_extension("writing");
    let result = std::fs::write(&temporary, value).and_then(|()| std::fs::rename(temporary, path));
    if let Err(error) = result {
        use std::io::Write as _;
        let _reported = writeln!(
            std::io::stderr().lock(),
            "scene entry could not be reported: {error}"
        );
    }
}
