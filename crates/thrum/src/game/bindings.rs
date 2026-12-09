//! Where a player's bindings and look settings are kept on this machine.

use std::path::PathBuf;

use super::TestGame;
use crate::frame::pad::Remap;

#[cfg(all(feature = "play", target_arch = "wasm32"))]
const SLOT: crate::Slot = crate::Slot::new("thrum-bindings");

/// The machine's store for a player's bindings: a file beside its settings, or the browser's saves.
#[derive(Default)]
pub(crate) struct Store {
    file: Option<PathBuf>,
    #[cfg(all(feature = "play", target_arch = "wasm32"))]
    browser: Option<crate::save::browser::Browser>,
}

impl TestGame {
    /// Keep this player's bindings in a file, and read what it holds.
    pub(crate) fn use_bindings_file(&mut self, path: PathBuf) {
        if let Ok(bytes) = std::fs::read(&path) {
            *self.screen.input.remap.get_mut() = Remap::decode(&bytes);
        }
        self.bindings_store.file = Some(path);
    }

    /// Keep this player's bindings with the browser's saves, and read what they hold.
    #[cfg(all(feature = "play", target_arch = "wasm32"))]
    pub(crate) fn use_bindings_browser(&mut self, browser: crate::save::browser::Browser) {
        if let Some(bytes) = browser.read(SLOT) {
            *self.screen.input.remap.get_mut() = Remap::decode(&bytes.0);
        }
        self.bindings_store.browser = Some(browser);
    }

    /// Write the bindings when a frame function changed them.
    #[expect(
        clippy::print_stderr,
        reason = "a binding that cannot be kept is reported to the game maker without stopping play"
    )]
    pub(super) fn persist_bindings(&mut self) {
        let remap = self.screen.input.remap.get_mut();
        if !remap.changed {
            return;
        }
        remap.changed = false;
        let bytes = remap.encode();
        #[cfg(all(feature = "play", target_arch = "wasm32"))]
        if let Some(browser) = &self.bindings_store.browser {
            browser.enqueue(SLOT, Some(crate::save::SlotBytes(bytes.clone())));
        }
        if let Some(path) = &self.bindings_store.file {
            let write = || -> std::io::Result<()> {
                if let Some(parent) = path
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                {
                    std::fs::create_dir_all(parent)?;
                }
                let next = path.with_extension(format!("{}.tmp", std::process::id()));
                std::fs::write(&next, &bytes)?;
                std::fs::rename(next, path)
            };
            if let Err(error) = write() {
                eprintln!("bindings could not be kept in {}: {error}", path.display());
            }
        }
    }
}
