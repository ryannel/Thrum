//! A file of the player's kept beside the slots: their settings, or their bindings. In a browser it is a slot
//! of its own.

use crate::Result;
#[cfg(not(target_arch = "wasm32"))]
use crate::{Error, save::disk::Disk};

#[derive(Default)]
pub(crate) struct KeptFile {
    place: Place,
    /// Whether a write ends before play goes on.
    #[cfg(not(target_arch = "wasm32"))]
    waits: bool,
}

#[derive(Default)]
enum Place {
    /// The game keeps none.
    #[default]
    Nowhere,
    #[cfg(not(target_arch = "wasm32"))]
    Native(std::path::PathBuf, Disk),
    #[cfg(all(feature = "play", target_arch = "wasm32"))]
    Browser(crate::Slot, super::browser::Browser),
}

/// Far more than the settings or bindings of any game hold.
#[cfg(not(target_arch = "wasm32"))]
const LIMIT: usize = 16 * 1024 * 1024;

impl KeptFile {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn at(path: std::path::PathBuf) -> Self {
        Self {
            place: Place::Native(path, Disk::default()),
            waits: false,
        }
    }

    /// The file of a game a test steps, which has no picture to hold up. The test finds each write there at once.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn in_a_test(self) -> Self {
        Self {
            waits: true,
            ..self
        }
    }

    #[cfg(all(feature = "play", target_arch = "wasm32"))]
    pub(crate) fn browser(slot: crate::Slot, browser: super::browser::Browser) -> Self {
        Self {
            place: Place::Browser(slot, browser),
        }
    }

    pub(crate) fn is_kept(&self) -> bool {
        !matches!(self.place, Place::Nowhere)
    }

    pub(crate) fn read(&self) -> Result<Option<Vec<u8>>> {
        match &self.place {
            Place::Nowhere => Ok(None),
            #[cfg(not(target_arch = "wasm32"))]
            Place::Native(path, disk) => disk
                .read(path, LIMIT)
                .map_err(|why| Error::invalid(path.display().to_string(), why.to_string())),
            #[cfg(all(feature = "play", target_arch = "wasm32"))]
            Place::Browser(slot, browser) => {
                browser.read(*slot).map(|bytes| bytes.map(|bytes| bytes.0))
            }
        }
    }

    /// Write the file without waiting for it. The last bytes given win.
    pub(crate) fn write(&self, bytes: Vec<u8>) {
        match &self.place {
            Place::Nowhere => drop(bytes),
            #[cfg(not(target_arch = "wasm32"))]
            Place::Native(path, disk) => {
                disk.write(path.clone(), bytes);
                if self.waits {
                    disk.wait();
                }
            }
            #[cfg(all(feature = "play", target_arch = "wasm32"))]
            Place::Browser(slot, browser) => {
                browser.enqueue(*slot, Some(super::SlotBytes(bytes)));
            }
        }
    }

    /// Keep what the file holds now under another name when it is next written, and say which.
    pub(crate) fn keep_aside(&self) -> String {
        match &self.place {
            Place::Nowhere => String::new(),
            #[cfg(not(target_arch = "wasm32"))]
            Place::Native(path, disk) => disk
                .keep_aside(path, super::Aside::Unreadable)
                .display()
                .to_string(),
            #[cfg(all(feature = "play", target_arch = "wasm32"))]
            Place::Browser(slot, browser) => browser.keep_aside(*slot, super::Aside::Unreadable),
        }
    }

    /// Why a write since this was last asked could not be kept.
    pub(crate) fn failure(&self) -> Option<String> {
        match &self.place {
            #[cfg(not(target_arch = "wasm32"))]
            Place::Native(path, disk) => disk
                .completed()
                .into_iter()
                .find_map(|(_, result)| result.err())
                .map(|why| format!("{}: {why}", path.display())),
            _ => None,
        }
    }
}
