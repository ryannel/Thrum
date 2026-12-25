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
    /// What the thread is started with, once the first picture has read all there is.
    ahead: Option<(Reader, Sender<Product>)>,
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
        let mut loader = Self::ahead(store);
        if let Some((reader, send)) = loader.ahead.take() {
            loader.go_on(reader, send);
        }
        loader
    }

    /// The same for a run faster than the clock, whose first sounds would be over before a thread
    /// had read them: the first picture waits until all that the store has is read.
    pub(crate) fn ahead(store: PathBuf) -> Self {
        let (send, received) = channel();
        let reader = Reader {
            store: AssetStore::new(store),
            seen: None,
            sent: HashMap::new(),
        };
        Self {
            received,
            watched: Arc::default(),
            stop: Arc::default(),
            thread: None,
            ahead: Some((reader, send)),
        }
    }

    fn go_on(&mut self, reader: Reader, send: Sender<Product>) {
        let stop = Arc::clone(&self.stop);
        let watched = Arc::clone(&self.watched);
        self.thread = std::thread::Builder::new()
            .name("thrum-sound-loader".into())
            .spawn(move || load(reader, &watched, &send, &stop))
            .ok();
    }
}

impl Products for Loader {
    fn poll(&mut self) -> Vec<Product> {
        if let Some((mut reader, send)) = self.ahead.take() {
            let names = Watched::take(&self.watched).0;
            let mut read = Vec::new();
            reader.read(names.as_deref().unwrap_or_default(), &mut |product| {
                read.push(product);
                true
            });
            self.go_on(reader, send);
            return read;
        }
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

/// The products to look for, each with whether it is music.
type Names = Arc<[(String, bool)]>;

impl Watched {
    /// The names, and whether they are new.
    fn take(watched: &Mutex<Self>) -> (Option<Names>, bool) {
        let mut watched = watched.lock().unwrap_or_else(PoisonError::into_inner);
        let changed = std::mem::take(&mut watched.changed);
        (watched.names.clone(), changed)
    }
}

/// Reads what is new in a store.
struct Reader {
    store: AssetStore,
    seen: Option<Head>,
    sent: HashMap<String, ContentHash>,
}

impl Reader {
    /// Gives each product of these names that it has not given, and ends when nobody takes one.
    fn read(&mut self, names: &[(String, bool)], give: &mut dyn FnMut(Product) -> bool) -> bool {
        let Ok(Some(head)) = self.store.read_head() else {
            return true;
        };
        if self.seen == Some(head) {
            return true;
        }
        let Ok(manifest) = self.store.load_manifest(&head) else {
            return true;
        };
        self.seen = Some(head);
        for (name, music) in names {
            let Some(entry) = manifest.resolve(name, &[Profile::Portable]) else {
                continue;
            };
            if self.sent.get(name) == Some(&entry.product) {
                continue;
            }
            let Ok(bytes) = self.store.map(&entry.product) else {
                continue;
            };
            self.sent.insert(name.clone(), entry.product);
            let product = Product {
                name: name.clone(),
                music: *music,
                bytes: bytes[..].into(),
            };
            if !give(product) {
                return false;
            }
        }
        true
    }
}

fn load(mut reader: Reader, watched: &Mutex<Watched>, send: &Sender<Product>, stop: &AtomicBool) {
    while !stop.load(Ordering::Relaxed) {
        let (names, changed) = Watched::take(watched);
        if changed {
            reader.seen = None;
        }
        let Some(names) = names else {
            // They come with the picture that made this loader.
            std::thread::sleep(Duration::from_millis(2));
            continue;
        };
        if !reader.read(&names, &mut |product| send.send(product).is_ok()) {
            return;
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
