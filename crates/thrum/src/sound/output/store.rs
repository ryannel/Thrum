//! Cooked sounds and tracks read from a native store, off the game's thread.
//!
//! The loader reads the store's publication every quarter second. A product whose bytes changed is
//! handed to the mix at its next picture, so a saved recording is heard at its next play.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    thread::JoinHandle,
    time::Duration,
};

use thrum_asset::{AssetStore, ContentHash, Head, Profile};

use super::{Product, Products};

/// The store's products for the catalog's sound and track names.
pub(crate) struct Loader {
    received: Receiver<Product>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Loader {
    /// Start reading `store` for these names; `true` marks a track.
    pub(crate) fn start(store: PathBuf, names: Vec<(String, bool)>) -> Self {
        let (send, received) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let thread = std::thread::Builder::new()
            .name("thrum-sound-loader".into())
            .spawn({
                let stop = Arc::clone(&stop);
                move || load(&AssetStore::new(store), &names, &send, &stop)
            })
            .ok();
        Self {
            received,
            stop,
            thread,
        }
    }
}

impl Products for Loader {
    fn poll(&mut self) -> Vec<Product> {
        self.received.try_iter().collect()
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            drop(thread.join());
        }
    }
}

fn load(store: &AssetStore, names: &[(String, bool)], send: &Sender<Product>, stop: &AtomicBool) {
    let mut seen: Option<Head> = None;
    let mut sent = HashMap::<&str, ContentHash>::new();
    while !stop.load(Ordering::Relaxed) {
        if let Ok(Some(head)) = store.read_head()
            && seen != Some(head)
            && let Ok(manifest) = store.load_manifest(&head)
        {
            seen = Some(head);
            for (name, music) in names {
                let Some(entry) = manifest.resolve(name, &[Profile::Portable]) else {
                    continue;
                };
                if sent.get(name.as_str()) == Some(&entry.product) {
                    continue;
                }
                let Ok(bytes) = store.map(&entry.product) else {
                    continue;
                };
                sent.insert(name, entry.product);
                let product = Product {
                    name: name.clone(),
                    music: *music,
                    bytes: bytes[..].into(),
                };
                if send.send(product).is_err() {
                    return;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// The layer names of a track as the store cooked them, or `None` when it has no such track.
pub(crate) fn cooked_layers(store: &Path, track: &str) -> Option<Vec<String>> {
    let store = AssetStore::new(store);
    let head = store.read_head().ok()??;
    let manifest = store.load_manifest(&head).ok()?;
    let entry = manifest.resolve(track, &[Profile::Portable])?;
    let bytes = store.map(&entry.product).ok()?;
    let music = thrum_asset::audio::MusicProduct::open(&bytes).ok()?;
    Some(
        music
            .layout()
            .layer_names(&bytes)
            .into_iter()
            .flatten()
            .map(str::to_owned)
            .collect(),
    )
}
