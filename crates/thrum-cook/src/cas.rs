//! Content-addressed product store and atomic `HEAD` publication, for one writer at a time of many.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use thrum_asset::{AssetStore, ContentHash, Head};

use crate::fs;

/// How strongly a write must survive failure.
///
/// Every mode keeps process-crash atomicity: products and `HEAD` become visible only by rename
/// after their bytes are complete, so a reader never sees a partial product or a `HEAD` naming a
/// product that is not yet in place. `Power` additionally syncs file data and the containing
/// directory (a full flush on macOS), which costs milliseconds per publish. Dev stores are
/// derived and rebuildable, so the edit loop uses `Process`; the cooker re-verifies the published
/// closure when it opens a store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Durability {
    /// Atomic visibility only.
    Process,
    /// Atomic visibility plus data and directory sync before each rename completes.
    Power,
}

/// Writer side of an [`AssetStore`]. Any number of processes may have one open. What one of them
/// reads and then replaces, it reads and replaces within a [`Turn`].
#[derive(Debug)]
pub struct Cas {
    store: AssetStore,
    durability: Durability,
    epoch: u32,
}

/// The right to publish into a store, which nobody else has until this is dropped. The operating
/// system takes it back from a process that ends.
#[derive(Debug)]
pub struct Turn(#[expect(dead_code, reason = "the open file holds the lock")] fs::File);

/// How long somebody waits for another's work without a word.
const QUIET: Duration = Duration::from_secs(1);

/// Take a lock that other programs take in turn, and write `says` to `out` if that takes long enough
/// to be taken for a program that hangs.
///
/// # Errors
/// I/O failure taking the lock.
pub fn wait_for(lock: &fs::File, says: &str, out: &mut impl Write) -> std::io::Result<()> {
    let asked = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(()),
            Err(std::fs::TryLockError::Error(why)) => return Err(why),
            Err(std::fs::TryLockError::WouldBlock) if asked.elapsed() < QUIET => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                // Nobody has to hear it.
                let _told = writeln!(out, "{says}");
                return lock.lock();
            }
        }
    }
}

static TEMPORARY: AtomicU64 = AtomicU64::new(0);

impl Cas {
    /// Open (creating directories as needed) a store root for writing.
    ///
    /// # Errors
    /// I/O failure creating the store layout.
    pub fn open(root: impl Into<PathBuf>, durability: Durability) -> std::io::Result<Self> {
        let mut cas = Self {
            store: AssetStore::new(root),
            durability,
            epoch: 0,
        };
        let turn = cas.turn()?;
        cas.epoch = Self::epoch_of(&cas.store)?;
        drop(turn);
        Ok(cas)
    }

    /// Wait until no other writer publishes, and keep them from it. Two that published at once would
    /// both claim the next generation, and cook the same save twice.
    ///
    /// # Errors
    /// I/O failure making or locking the store's lock file.
    pub fn turn(&self) -> std::io::Result<Turn> {
        // A store can be deleted under a cooker that watches its sources.
        fs::create_dir_all(self.store.root().join("cas").join("tmp"))?;
        let lock = fs::open_as(
            self.store.root().join("LOCK"),
            fs::File::options().create(true).truncate(false).write(true),
        )?;
        let said = format!(
            "thrum: waiting for another command that cooks the assets in {}",
            self.store.root().display()
        );
        wait_for(&lock, &said, &mut std::io::stderr())?;
        Ok(Turn(lock))
    }

    /// The store instance's epoch, created with the store and written into every `HEAD`.
    fn epoch_of(store: &AssetStore) -> std::io::Result<u32> {
        let path = store.root().join("EPOCH");
        if let Ok(bytes) = fs::read(&path)
            && let Ok(bytes) = <[u8; 4]>::try_from(bytes.as_slice())
        {
            return Ok(u32::from_le_bytes(bytes));
        }
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let seed = blake3::hash(
            &[
                nanos.to_le_bytes().as_slice(),
                &std::process::id().to_le_bytes(),
                store.root().as_os_str().as_encoded_bytes(),
            ]
            .concat(),
        );
        let epoch = u32::from_le_bytes(seed.as_bytes()[..4].try_into().expect("four bytes"));
        fs::write(&path, epoch.to_le_bytes())?;
        Ok(epoch)
    }

    /// Epoch to record in this store's publications.
    pub fn epoch(&self) -> u32 {
        self.epoch
    }

    /// Go on in the epoch of a publication that another writer made in this store.
    pub(crate) fn follow(&mut self, head: &Head) {
        self.epoch = head.epoch;
    }

    /// Reader view of the same store.
    pub fn store(&self) -> &AssetStore {
        &self.store
    }

    /// Whether a product is already stored.
    pub fn contains(&self, hash: &ContentHash) -> bool {
        self.store.product_path(hash).is_file()
    }

    /// Store bytes under their BLAKE3 name; identical bytes are stored once.
    ///
    /// # Errors
    /// I/O failure writing or renaming.
    pub fn put(&self, bytes: &[u8]) -> std::io::Result<ContentHash> {
        let hash = ContentHash::of(bytes);
        let path = self.store.product_path(&hash);
        // An existing file is trusted only if its bytes still match its name.
        if path.is_file() {
            if fs::read(&path).is_ok_and(|existing| hash.verify(&existing).is_ok()) {
                return Ok(hash);
            }
            fs::remove_file(&path)?;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        self.write_atomically(&path, bytes, true)?;
        Ok(hash)
    }

    /// Atomically select a new manifest.
    ///
    /// # Errors
    /// I/O failure; the previous `HEAD` stays selected.
    pub fn publish(&self, head: &Head) -> std::io::Result<()> {
        self.write_atomically(&self.store.head_path(), &head.encode(), false)
    }

    fn write_atomically(&self, path: &Path, bytes: &[u8], read_only: bool) -> std::io::Result<()> {
        let serial = TEMPORARY.fetch_add(1, Ordering::Relaxed);
        let temporary = self
            .store
            .root()
            .join("cas")
            .join("tmp")
            .join(format!("{}-{serial}", std::process::id()));
        let result = (|| {
            let mut file = fs::create(&temporary)?;
            file.write_all(bytes)?;
            if self.durability == Durability::Power {
                file.sync_all()?;
            }
            if read_only {
                let mut permissions = file.metadata()?.permissions();
                permissions.set_readonly(true);
                fs::set_permissions(&temporary, permissions)?;
            }
            drop(file);
            fs::rename(&temporary, path)?;
            if self.durability == Durability::Power
                && let Some(parent) = path.parent()
            {
                fs::open(parent)?.sync_all()?;
            }
            Ok(())
        })();
        if result.is_err() {
            // Ignore a missing temporary; the original error is the one worth reporting.
            fs::remove_file(&temporary).ok();
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::{Cas, Durability, fs, wait_for};

    #[test]
    fn a_second_writer_waits_for_its_turn_and_says_so() {
        let scratch = thrum_test_support::Scratch::new("store-turn");
        let open = || Cas::open(scratch.path(), Durability::Process).expect("a store");
        let [first, second] = [(); 2].map(|()| open());
        let turn = first.turn().expect("the first turn");
        std::thread::scope(|scope| {
            let waiting = scope.spawn(|| second.turn().map(drop));
            let lock = fs::open(scratch.path().join("LOCK")).expect("the lock");
            let mut told = Vec::new();
            // It speaks while the turn is still held, and only then is the turn given back.
            let mut turn = Some(turn);
            let mut out = Told(&mut told, || drop(turn.take()));
            wait_for(&lock, "waiting", &mut out).expect("a turn");
            drop(lock);
            assert_eq!(told, b"waiting\n");
            waiting.join().expect("a writer").expect("a turn");
        });
    }

    /// Does something once it is written to.
    struct Told<'a, F>(&'a mut Vec<u8>, F);

    impl<F: FnMut()> std::io::Write for Told<'_, F> {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            (self.1)();
            self.0.write(bytes)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
}
