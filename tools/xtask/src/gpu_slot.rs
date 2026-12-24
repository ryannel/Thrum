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

use crate::{device_tests::EXIT_UNJUDGED, shader_cache};

/// `take` (the default) waits for the GPU lock; `none` runs without it.
const SLOT_ENV: &str = "THRUM_GPU_SLOT";
/// How long to wait for the lock, in seconds, before giving up unjudged (exit 75).
const WAIT_ENV: &str = "THRUM_GPU_SLOT_WAIT_SECS";
const DEFAULT_WAIT: Duration = Duration::from_mins(15);
const HELD_ENV: &str = "THRUM_LOCKS_HELD";
const DIRECTORY_ENV: &str = "THRUM_LOCK_DIR";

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
    // Those that measure share this from when they ask for their turn until they end, and those that
    // wait to draw share the other. By them the two take turns.
    let quiet = open(&path.with_extension("quiet"))?;
    let drawing = open(&path.with_extension("draw"))?;
    if matches!(with, With::Others) {
        drawing.lock_shared()?;
    }
    let mut file = open(path)?;
    let granted = || {
        if matches!(with, With::Others) {
            if !is_free(quiet.try_lock())? {
                next.unlock()?;
                return Ok(false);
            }
            quiet.unlock()?;
        }
        Ok::<_, io::Error>(
            is_free(next.try_lock())?
                && is_free(match with {
                    With::Nobody => file.try_lock(),
                    With::Others => file.try_lock_shared(),
                })?,
        )
    };
    let started = Instant::now();
    let mut told = false;
    while !granted()? {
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

fn is_free(tried: Result<(), TryLockError>) -> io::Result<bool> {
    match tried {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

/// Takes the GPU for a run of its tests. An error is a broken setup; `Err(code)` inside is the exit
/// code of a run that did not get its turn, which judges nothing.
pub(crate) fn take(what: &str) -> Result<Result<Slot, u8>, Box<dyn Error>> {
    let locks = [("gpu-tests", With::Nobody), ("gpu", With::Others)];
    let slot = take_device("gpu", &locks, what)?;
    // No other run of tests is using the shaders that the last one compiled.
    if let Ok(slot) = &slot
        && !slot.held.is_empty()
        && let Some(told) = shader_cache::tidy(shader_cache::LIMIT)
    {
        writeln!(io::stdout().lock(), "{told}")?;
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
    fn a_run_that_draws_lets_those_that_measure_have_their_turn() {
        let folder = env::temp_dir().join(format!("thrum-gpu-quiet-{}", std::process::id()));
        let path = folder.join("gpu.lock");
        drop(lock(&path, SOON, With::Others).unwrap());
        // `device_lock.py quiet` holds this as soon as it asks.
        let quiet = File::open(path.with_extension("quiet")).unwrap();
        quiet.lock_shared().unwrap();
        assert!(lock(&path, Duration::ZERO, With::Others).unwrap().is_none());
        let next = File::open(path.with_extension("next")).unwrap();
        next.try_lock().expect("it is not in the way of the next");
        drop((quiet, next));
        assert!(lock(&path, SOON, With::Others).unwrap().is_some());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_wait_is_whole_seconds() {
        assert_eq!(wait_setting(None).unwrap(), DEFAULT_WAIT);
        assert_eq!(wait_setting(Some("90")).unwrap(), Duration::from_secs(90));
        assert!(wait_setting(Some("soon")).is_err());
    }
}
