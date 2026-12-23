//! What the steps of one lane of `./dev check` share: a build folder, the Mac's compiler slots and
//! their output.

use std::{
    cell::RefCell,
    fs::File,
    io::{self, Read, Seek, Write},
    marker::PhantomData,
    path::PathBuf,
    process::{Command, ExitStatus},
};

#[derive(Default)]
struct Lane {
    /// Set on every command the lane starts.
    variables: Vec<(&'static str, PathBuf)>,
    output: Option<File>,
}

thread_local! {
    static LANE: RefCell<Lane> = RefCell::default();
}

/// Where this thread's builds go, until it is dropped.
///
/// Cargo locks the folder it builds in, so two builds in one folder take turns however idle the Mac
/// is. A lane with a folder of its own, under `target/lanes`, waits for no other.
pub(crate) struct Builds(PhantomData<*const ()>);

impl Builds {
    pub(crate) fn here(folder: Option<&str>, slots: Option<&JobSlots>) -> io::Result<Self> {
        let mut variables = Vec::new();
        if let Some(folder) = folder {
            variables.push(("CARGO_TARGET_DIR", self::folder(folder)?));
        }
        if let Some(slots) = slots {
            variables.push(("CARGO_MAKEFLAGS", slots.flags()));
        }
        LANE.with_borrow_mut(|lane| lane.variables = variables);
        Ok(Self(PhantomData))
    }
}

impl Drop for Builds {
    fn drop(&mut self) {
        LANE.with_borrow_mut(|lane| lane.variables.clear());
    }
}

/// The build folder `name` under `target/lanes`, whole, because a script may start Cargo elsewhere.
pub(crate) fn folder(name: &str) -> io::Result<PathBuf> {
    let target =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| PathBuf::from("target"), PathBuf::from);
    std::path::absolute(target.join("lanes").join(name))
}

/// Gives `command` its lane's variables.
pub(crate) fn apply(command: &mut Command) {
    LANE.with_borrow(|lane| {
        command.envs(lane.variables.iter().map(|(name, value)| (name, value)));
    });
}

/// Runs `command` to its end. Inside [`captured`] its output is kept.
pub(crate) fn status(command: &mut Command) -> io::Result<ExitStatus> {
    LANE.with_borrow(|lane| {
        if let Some(output) = &lane.output {
            command
                .stdout(output.try_clone()?)
                .stderr(output.try_clone()?);
        }
        Ok::<_, io::Error>(())
    })?;
    command.status()
}

/// Runs `work` and returns what its commands wrote, so steps side by side stay readable.
pub(crate) fn captured<T>(work: impl FnOnce() -> T) -> io::Result<(T, Vec<u8>)> {
    let path = temporary("output");
    let mut output = File::options()
        .create_new(true)
        .read(true)
        .append(true)
        .open(&path)?;
    std::fs::remove_file(&path)?;
    let shared = output.try_clone()?;
    LANE.with_borrow_mut(|lane| lane.output = Some(shared));
    let result = work();
    LANE.with_borrow_mut(|lane| lane.output = None);
    let mut text = Vec::new();
    output.rewind()?;
    output.read_to_end(&mut text)?;
    Ok((result, text))
}

/// A path no other thread or check uses.
fn temporary(what: &str) -> PathBuf {
    let thread = format!("{:?}", std::thread::current().id());
    let thread: String = thread.chars().filter(char::is_ascii_digit).collect();
    let name = format!("thrum-check-{}-{thread}-{what}", std::process::id());
    std::env::temp_dir().join(name)
}

/// The slots that builds in several folders take for each compiler they start, as GNU make's
/// jobserver hands them out. Without them each of six Cargos would start one a processor.
pub(crate) struct JobSlots {
    path: PathBuf,
    /// The slots go when the last program closes the pipe.
    _open: File,
}

impl JobSlots {
    /// Slots for `builds` at a time: a compiler for each processor, or as many as
    /// `CARGO_BUILD_JOBS` allows. `None` where the system has no named pipes.
    pub(crate) fn share(builds: usize) -> Option<Self> {
        let jobs = std::env::var("CARGO_BUILD_JOBS")
            .ok()
            .and_then(|jobs| jobs.parse().ok())
            .or_else(|| std::thread::available_parallelism().ok().map(usize::from))?;
        let path = temporary("jobs");
        let made = Command::new("mkfifo").arg(&path).status().ok()?;
        if !made.success() {
            return None;
        }
        // Open for both, or opening would wait for the other end.
        let mut open = File::options().read(true).write(true).open(&path).ok()?;
        // Each Cargo has one slot of its own.
        let tokens = vec![b'+'; jobs.saturating_sub(builds).max(1)];
        open.write_all(&tokens).ok()?;
        Some(Self { path, _open: open })
    }

    fn flags(&self) -> PathBuf {
        let mut flags = std::ffi::OsString::from("--jobserver-auth=fifo:");
        flags.push(&self.path);
        flags.into()
    }
}

impl Drop for JobSlots {
    fn drop(&mut self) {
        drop(std::fs::remove_file(&self.path));
    }
}
