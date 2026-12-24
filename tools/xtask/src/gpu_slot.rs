//! One run of GPU tests at a time on this Mac, and none while somebody measures.
//!
//! A run of tests keeps the GPU busy by itself, so a second would only slow both and trip their time
//! limits. A capture, a film or the pictures draw little and go on beside it. A measurement has the
//! GPU to itself. `scripts/device_lock.py` takes the same lock files, and names what it holds to its
//! command in `THRUM_LOCKS_HELD`, so a command run under it takes nothing twice. A lock ends with the
//! process that holds it, however that ends.

use std::{
    env,
    error::Error,
    fs::{File, TryLockError},
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use crate::device_tests::EXIT_UNJUDGED;

/// `take` (the default) waits for the GPU lock; `none` runs without it.
const SLOT_ENV: &str = "THRUM_GPU_SLOT";
/// How long to wait for the lock, in seconds, before giving up unjudged (exit 75).
const WAIT_ENV: &str = "THRUM_GPU_SLOT_WAIT_SECS";
const DEFAULT_WAIT: Duration = Duration::from_mins(15);
const HELD_ENV: &str = "THRUM_LOCKS_HELD";
const DIRECTORY_ENV: &str = "THRUM_LOCK_DIR";
/// What `scripts/shader_cache.sh` calls each package's cache of compiled shaders.
const SHADER_CACHE_PREFIX: &str = "thrum-gpu-tests.";
/// The largest cache a package keeps. Shaders that have since changed stay in it until then.
const SHADER_CACHE_BYTES: u64 = 1 << 30;

/// The locks a run holds, or leave to run without them. Dropping it gives them back.
pub(crate) struct Slot {
    held: Vec<File>,
}

/// Whether anybody else may hold a lock at the same time.
#[derive(Clone, Copy)]
enum With {
    Nobody,
    /// Others who ask for it in this way.
    Others,
}

/// The folder of this user's device locks, shared by every checkout.
fn directory() -> Result<PathBuf, String> {
    if let Some(named) = env::var_os(DIRECTORY_ENV) {
        return Ok(named.into());
    }
    let home = env::home_dir().ok_or("no home folder to keep the GPU lock in")?;
    Ok(home.join("Library/Application Support/Thrum/locks"))
}

fn wait_setting(text: Option<&str>) -> Result<Duration, String> {
    text.map_or(Ok(DEFAULT_WAIT), |text| {
        text.trim()
            .parse()
            .map(Duration::from_secs)
            .map_err(|_| format!("{WAIT_ENV}={text:?} is not a whole number of seconds"))
    })
}

/// Waits up to `wait` for the lock at `path`. `None` when it was not granted in that time.
fn lock(path: &Path, wait: Duration, with: With) -> Result<Option<File>, Box<dyn Error>> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let open = |path: &Path| {
        let mut options = File::options();
        options.read(true).append(true).create(true).open(path)
    };
    // Whoever is next holds a second lock while it waits. A run that gives the GPU back and asks
    // again at once, as the long tests do between two entries, then comes after it.
    let next = open(&path.with_extension("next"))?;
    let mut file = open(path)?;
    let started = Instant::now();
    let mut told = false;
    for (wanted, with) in [(&next, With::Nobody), (&file, with)] {
        loop {
            let granted = match with {
                With::Nobody => wanted.try_lock(),
                With::Others => wanted.try_lock_shared(),
            };
            match granted {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(error)) => return Err(error.into()),
            }
            if started.elapsed() >= wait {
                return Ok(None);
            }
            if !told {
                told = true;
                let holder = std::fs::read_to_string(path).unwrap_or_default();
                writeln!(
                    io::stdout().lock(),
                    "waiting up to {} s for {}: {}",
                    wait.as_secs(),
                    path.file_stem().unwrap_or_default().display(),
                    holder.trim()
                )?;
            }
            thread::sleep(Duration::from_millis(250).min(wait));
        }
    }
    // Whoever waits next reads who holds it.
    file.set_len(0)?;
    writeln!(
        file,
        "held by process {} in {}",
        std::process::id(),
        env::current_dir()?.display()
    )?;
    Ok(Some(file))
}

fn bytes_in(folder: &Path) -> io::Result<u64> {
    let mut bytes = 0;
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        bytes += if kind.is_dir() {
            bytes_in(&entry.path())?
        } else {
            entry.metadata()?.len()
        };
    }
    Ok(bytes)
}

/// Removes the shader caches in `caches` that hold more than `limit` bytes. The caller holds the
/// GPU, so no test is using one.
fn trim_shader_caches(caches: &Path, limit: u64) -> io::Result<()> {
    let Ok(entries) = std::fs::read_dir(caches) else {
        return Ok(());
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        if name.to_string_lossy().starts_with(SHADER_CACHE_PREFIX)
            && entry.file_type()?.is_dir()
            && bytes_in(&entry.path())? > limit
        {
            std::fs::remove_dir_all(entry.path())?;
        }
    }
    Ok(())
}

/// Takes the GPU for a run of its tests. An error is a broken setup; `Err(code)` inside is the exit
/// code of a run that did not get its turn, which judges nothing.
pub(crate) fn take(what: &str) -> Result<Result<Slot, u8>, Box<dyn Error>> {
    let locks = [("gpu-tests", With::Nobody), ("gpu", With::Others)];
    let slot = take_device("gpu", &locks, what)?;
    // macOS keeps a user's caches in `C`, beside their temporary folder `T`.
    if let (Ok(slot), Some(user)) = (&slot, env::temp_dir().parent())
        && !slot.held.is_empty()
    {
        trim_shader_caches(&user.join("C"), SHADER_CACHE_BYTES)?;
    }
    Ok(slot)
}

/// Takes leave to draw on `device`, which is `gpu` or `chrome`, beside others that draw. A run that
/// needs both takes the GPU first, as `scripts/device_lock.py` does, so that two runs cannot hold one
/// each.
pub(crate) fn take_to_draw(device: &str, what: &str) -> Result<Result<Slot, u8>, Box<dyn Error>> {
    take_device(device, &[(device, With::Others)], what)
}

fn take_device(
    device: &str,
    locks: &[(&str, With)],
    what: &str,
) -> Result<Result<Slot, u8>, Box<dyn Error>> {
    let held = env::var(HELD_ENV).unwrap_or_default();
    if env::var(SLOT_ENV).is_ok_and(|value| value == "none")
        || held.split(',').any(|resource| resource == device)
    {
        return Ok(Ok(Slot { held: Vec::new() }));
    }
    let folder = directory()?;
    let files = locks
        .iter()
        .map(|(name, with)| (folder.join(format!("{name}.lock")), *with));
    take_files(files, device, what)
}

/// Waits for `what`'s turn with `thing`, whose lock file is `path`, as long as for the GPU.
pub(crate) fn take_file(
    path: &Path,
    thing: &str,
    what: &str,
) -> Result<Result<Slot, u8>, Box<dyn Error>> {
    take_files([(path.to_owned(), With::Nobody)], thing, what)
}

fn take_files(
    files: impl IntoIterator<Item = (PathBuf, With)>,
    thing: &str,
    what: &str,
) -> Result<Result<Slot, u8>, Box<dyn Error>> {
    let wait = wait_setting(env::var(WAIT_ENV).ok().as_deref())?;
    let mut held = Vec::new();
    for (path, with) in files {
        let Some(file) = lock(&path, wait, with)? else {
            writeln!(
                io::stderr().lock(),
                "{what}: the {thing} stayed in use for {} s; nothing was judged (exit {EXIT_UNJUDGED})",
                wait.as_secs()
            )?;
            return Ok(Err(EXIT_UNJUDGED));
        };
        held.push(file);
    }
    Ok(Ok(Slot { held }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Time for a lock that is free. A program that another test starts holds a copy of every open
    /// file until it runs, and a lock with it.
    const SOON: Duration = Duration::from_secs(30);

    #[test]
    fn who_shares_draws_beside_others_and_who_does_not_is_alone() {
        let folder = env::temp_dir().join(format!("thrum-gpu-lock-{}", std::process::id()));
        let path = folder.join("gpu.lock");
        let given = |with| lock(&path, SOON, with).unwrap().unwrap();
        let refused = |with| lock(&path, Duration::ZERO, with).unwrap().is_none();
        let drawing = [given(With::Others), given(With::Others)];
        assert!(refused(With::Nobody));
        drop(drawing);
        let first = given(With::Nobody);
        assert!(refused(With::Others));
        assert!(refused(With::Nobody));
        let holder = std::fs::read_to_string(&path).unwrap();
        assert!(
            holder.contains(&std::process::id().to_string()),
            "{holder:?}"
        );
        drop(first);
        drop(given(With::Nobody));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_run_that_asks_again_at_once_comes_after_the_one_that_waits() {
        let folder = env::temp_dir().join(format!("thrum-gpu-turn-{}", std::process::id()));
        let path = folder.join("gpu.lock");
        let ask = |path: &Path, wait, with| lock(path, wait, with).unwrap();
        let first = ask(&path, SOON, With::Others).unwrap();
        let waiting = thread::spawn({
            let path = path.clone();
            move || ask(&path, SOON, With::Nobody).unwrap()
        });
        // It is next once it holds the second lock.
        let next = File::open(path.with_extension("next")).unwrap();
        while next.try_lock().is_ok() {
            next.unlock().unwrap();
            thread::sleep(Duration::from_millis(1));
        }
        // Whoever draws can share with the first, and would keep out the one that measures.
        assert!(ask(&path, Duration::ZERO, With::Others).is_none());
        drop(first);
        drop(waiting.join().unwrap());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn only_an_overgrown_shader_cache_is_removed() {
        let caches = env::temp_dir().join(format!("thrum-shader-caches-{}", std::process::id()));
        for (name, bytes) in [
            ("thrum-gpu-tests.small", 10),
            ("thrum-gpu-tests.large", 11),
            ("another-program", 99),
        ] {
            let folder = caches.join(name).join("com.apple.metal");
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("functions.data"), vec![0; bytes]).unwrap();
        }
        // Another checkout's tool may keep a file under the same name.
        std::fs::write(caches.join(format!("{SHADER_CACHE_PREFIX}lock")), [0; 20]).unwrap();
        trim_shader_caches(&caches, 10).unwrap();
        assert!(caches.join("thrum-gpu-tests.small").exists());
        assert!(!caches.join("thrum-gpu-tests.large").exists());
        assert!(caches.join("another-program").exists());
        std::fs::remove_dir_all(&caches).unwrap();
        trim_shader_caches(&caches, 10).unwrap();
    }

    #[test]
    fn the_wait_is_whole_seconds() {
        assert_eq!(wait_setting(None).unwrap(), DEFAULT_WAIT);
        assert_eq!(wait_setting(Some("90")).unwrap(), Duration::from_secs(90));
        assert!(wait_setting(Some("soon")).is_err());
    }
}
