//! The files a game keeps for its player on a native machine: save slots, settings and bindings.
//!
//! A write never runs on the thread that asks for it, which is the thread that draws. The last bytes given for a
//! file win. They reach the disk in a file of their own before they take the kept file's name, so whatever stops
//! the game leaves the old file or the new one. Dropping the `Disk`, or ending the process, waits for them.
//!
//! A file the game could not read is never written over. The first write after `keep_aside` moves it to a name
//! beside the new one.

use std::{
    collections::BTreeMap,
    io::{Read as _, Write as _},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

/// Longer than any disk takes, so a stuck one cannot keep a closed game alive.
const LONGEST: Duration = Duration::from_secs(10);

/// A clone writes to the same files in the same order.
#[derive(Clone, Default)]
pub(crate) struct Disk(Arc<Shared>);

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    idle: Condvar,
}

#[derive(Default)]
struct State {
    waiting: BTreeMap<PathBuf, Arc<[u8]>>,
    writing: Option<(PathBuf, Arc<[u8]>)>,
    /// Files to move out of the way of their next write, and where to.
    aside: BTreeMap<PathBuf, PathBuf>,
    completed: Vec<(PathBuf, std::io::Result<()>)>,
    running: bool,
}

impl Disk {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state()
    }

    /// The bytes last given for this file, or the ones on the disk. `None` when there is no such file.
    ///
    /// # Errors
    /// The file cannot be read, or holds more than `limit` bytes.
    pub(crate) fn read(&self, path: &Path, limit: usize) -> std::io::Result<Option<Vec<u8>>> {
        let state = self.state();
        let given = state.waiting.get(path).or_else(|| {
            state
                .writing
                .as_ref()
                .filter(|(writing, _)| writing == path)
                .map(|(_, bytes)| bytes)
        });
        if let Some(bytes) = given {
            return Ok(Some(bytes.to_vec()));
        }
        drop(state);
        let file = match std::fs::File::open(path) {
            Ok(file) => file,
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(why) => return Err(why),
        };
        let mut bytes = Vec::new();
        file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > limit {
            return Err(std::io::Error::other("the file is larger than its limit"));
        }
        Ok(Some(bytes))
    }

    /// Write these bytes in place of any still waiting for the same file.
    pub(crate) fn write(&self, path: PathBuf, bytes: impl Into<Arc<[u8]>>) {
        let mut state = self.state();
        // What became of the bytes before these no longer matters.
        state.completed.retain(|(written, _)| *written != path);
        state.waiting.insert(path, bytes.into());
        if state.running {
            return;
        }
        state.running = true;
        drop(state);
        in_flight::begin();
        let shared = Arc::clone(&self.0);
        let started = std::thread::Builder::new()
            .name("thrum saves".into())
            .spawn(move || shared.drain());
        if started.is_err() {
            // A machine with no thread to spare still keeps the player's progress.
            self.0.drain();
        }
    }

    /// Move the file at `path` out of the way of its next write, and say where it will be.
    pub(crate) fn keep_aside(&self, path: &Path, why: super::Aside) -> PathBuf {
        let mut state = self.state();
        if let Some(kept) = state.aside.get(path) {
            return kept.clone();
        }
        let kept = free_name(path, why.word());
        state.aside.insert(path.to_owned(), kept.clone());
        kept
    }

    /// The writes that ended since this was last asked. One replaced by later bytes is not among them.
    pub(crate) fn completed(&self) -> Vec<(PathBuf, std::io::Result<()>)> {
        std::mem::take(&mut self.state().completed)
    }

    /// Wait until nothing is left to write.
    pub(crate) fn wait(&self) {
        let state = self.state();
        drop(
            self.0
                .idle
                .wait_timeout_while(state, LONGEST, |state| state.running),
        );
    }
}

impl Drop for Disk {
    fn drop(&mut self) {
        self.wait();
    }
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn drain(&self) {
        let mut state = self.state();
        while let Some((path, bytes)) = state.waiting.pop_first() {
            state.writing = Some((path.clone(), Arc::clone(&bytes)));
            let aside = state.aside.get(&path).cloned();
            drop(state);
            let result = replace(&path, &bytes, aside.as_deref());
            state = self.state();
            state.writing = None;
            if result.is_ok() {
                state.aside.remove(&path);
            }
            if !state.waiting.contains_key(&path) {
                state.completed.push((path, result));
            }
        }
        state.running = false;
        drop(state);
        self.idle.notify_all();
        in_flight::end();
    }
}

/// Put `bytes` at `path` whole, keeping the file there now under `aside` when one is named.
fn replace(path: &Path, bytes: &[u8], aside: Option<&Path>) -> std::io::Result<()> {
    let folder = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty());
    if let Some(folder) = folder {
        std::fs::create_dir_all(folder)?;
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let next = path.with_file_name(format!(".{name}-{}.tmp", std::process::id()));
    let write = || {
        let mut file = std::fs::File::create(&next)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        let kept = aside.map(|aside| keep(path, aside)).transpose()?.flatten();
        std::fs::rename(&next, path).inspect_err(|_| {
            if let Some(kept) = kept {
                put_back(&kept, path);
            }
        })
    };
    write().inspect_err(|_| drop(std::fs::remove_file(&next)))
}

/// Give the file at `path` its second name, and say which it got. A link leaves the file in place until the new
/// one takes its first name.
fn keep(path: &Path, aside: &Path) -> std::io::Result<Option<PathBuf>> {
    let aside = if aside.symlink_metadata().is_ok() {
        let word = aside.file_stem().and_then(|stem| stem.to_str());
        let word = word.and_then(|stem| stem.rsplit_once('.'));
        let word = word.map_or("kept", |(_, word)| {
            word.trim_end_matches(|at: char| at.is_ascii_digit() || at == '-')
        });
        free_name(path, word)
    } else {
        aside.to_owned()
    };
    match std::fs::hard_link(path, &aside) {
        Ok(()) => Ok(Some(aside)),
        // Nothing to keep: the file went away after it was read.
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(None),
        // A folder, or a volume without links.
        Err(_) => std::fs::rename(path, &aside).map(|()| Some(aside)),
    }
}

/// Undo `keep`. The second name is dropped only once the file has its first again, so the player's one copy
/// never goes.
fn put_back(kept: &Path, path: &Path) {
    // When both names are the same file already, this does nothing.
    drop(std::fs::rename(kept, path));
    if path.symlink_metadata().is_ok() {
        drop(std::fs::remove_file(kept));
    }
}

/// `best.save` is kept as `best.unreadable.save`, or `best.unreadable-2.save` when that name is taken.
fn free_name(path: &Path, word: &str) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let kind = path.extension().unwrap_or_default().to_string_lossy();
    (1..=u32::MAX)
        .map(|count| {
            let count = if count == 1 {
                String::new()
            } else {
                format!("-{count}")
            };
            path.with_file_name(format!("{stem}.{word}{count}.{kind}"))
        })
        .find(|name| name.symlink_metadata().is_err())
        .expect("an unused file name")
}

/// Ending the process waits for the writes under way, however it ends: the Mac's Quit command and
/// `std::process::exit` run no destructor.
mod in_flight {
    use super::{Condvar, LONGEST, Mutex, PoisonError};
    use std::sync::Once;

    static COUNT: Mutex<usize> = Mutex::new(0);
    static NONE: Condvar = Condvar::new();

    pub(super) fn begin() {
        static WAIT: Once = Once::new();
        WAIT.call_once(wait_at_exit);
        *COUNT.lock().unwrap_or_else(PoisonError::into_inner) += 1;
    }

    pub(super) fn end() {
        *COUNT.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        NONE.notify_all();
    }

    #[expect(
        unsafe_code,
        reason = "C's exit is the one hook every way of quitting runs"
    )]
    fn wait_at_exit() {
        unsafe extern "C" {
            fn atexit(callback: extern "C" fn()) -> i32;
        }
        // SAFETY: `wait` is a plain function with C's calling convention that unwinds nowhere: a poisoned
        // lock is taken as it is. If C has no room for it, `Drop` still waits on the ordinary way out.
        let _refused = unsafe { atexit(wait) };
    }

    extern "C" fn wait() {
        let count = COUNT.lock().unwrap_or_else(PoisonError::into_inner);
        drop(NONE.wait_timeout_while(count, LONGEST, |count| *count != 0));
    }
}

#[cfg(test)]
mod tests;
