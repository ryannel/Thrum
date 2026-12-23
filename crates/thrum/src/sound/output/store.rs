//! Cooked sounds and tracks read from a native store, off the game's thread.
//!
//! The loader reads the store's publication every quarter second. A product whose bytes changed is
//! handed to the mix at its next picture, so a saved recording is heard at its next play.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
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
    watched: Arc<Mutex<Watched>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// The names to read, once they are given, and whether they changed since the loader looked;
/// `true` marks a track.
#[derive(Default)]
struct Watched {
    names: Option<Arc<[(String, bool)]>>,
    changed: bool,
}

impl Loader {
    /// Start reading `store` for the names [`Products::watch`] gives.
    pub(crate) fn start(store: PathBuf) -> Self {
        let (send, received) = channel();
        let watched = Arc::new(Mutex::new(Watched::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = std::thread::Builder::new()
            .name("thrum-sound-loader".into())
            .spawn({
                let stop = Arc::clone(&stop);
                let watched = Arc::clone(&watched);
                move || load(&AssetStore::new(store), &watched, &send, &stop)
            })
            .ok();
        Self {
            received,
            watched,
            stop,
            thread,
        }
    }
}

impl Products for Loader {
    fn poll(&mut self) -> Vec<Product> {
        self.received.try_iter().collect()
    }

    fn watch(&mut self, names: Vec<(String, bool)>) {
        let mut watched = self.watched.lock().unwrap_or_else(PoisonError::into_inner);
        *watched = Watched {
            names: Some(names.into()),
            changed: true,
        };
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

fn load(store: &AssetStore, watched: &Mutex<Watched>, send: &Sender<Product>, stop: &AtomicBool) {
    let mut seen: Option<Head> = None;
    let mut sent = HashMap::<String, ContentHash>::new();
    while !stop.load(Ordering::Relaxed) {
        let names = {
            let mut watched = watched.lock().unwrap_or_else(PoisonError::into_inner);
            if std::mem::take(&mut watched.changed) {
                seen = None;
            }
            watched.names.clone()
        };
        let Some(names) = names else {
            // They come with the picture that made this loader.
            std::thread::sleep(Duration::from_millis(2));
            continue;
        };
        if let Ok(Some(head)) = store.read_head()
            && seen != Some(head)
            && let Ok(manifest) = store.load_manifest(&head)
        {
            seen = Some(head);
            for (name, music) in &*names {
                let Some(entry) = manifest.resolve(name, &[Profile::Portable]) else {
                    continue;
                };
                if sent.get(name) == Some(&entry.product) {
                    continue;
                }
                let Ok(bytes) = store.map(&entry.product) else {
                    continue;
                };
                sent.insert(name.clone(), entry.product);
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
