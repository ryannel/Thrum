//! The main-branch GPU checks' own GPU slot (GATE-TIME WP41).
//!
//! Run as the main-branch checks, `./dev gpu-tests --workspace` and `./dev long-tests` compile
//! first and then take the shared `gpu` slot themselves, through the orchestrate script's `lock`
//! command, only around the work that runs device cases: `gpu-tests` for its device pass,
//! `long-tests` once for each listed binary or feature line with a device case, giving it back
//! between them. Their settings lines name no lock and ask for this with `THRUM_GPU_SLOT=take`.
//!
//! A slot is held by a small holder process that `lock gpu` runs: it prints one line when the
//! lock is granted and then waits for its standard input to close, which is the release. So a
//! request not granted within the command's wait is withdrawn by ending the `lock` process, a run
//! that dies releases its slot with its pipe, and the script's ledger records each hold.
//!
//! Without `THRUM_GPU_SLOT=take`, as when a builder runs `./dev gpu-tests` under an item's lock or
//! the `lock` command, the commands take no slot of their own.

use std::{
    env,
    error::Error,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, ExitStatus, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use crate::{
    device_tests::{EXIT_UNJUDGED, Inventory},
    since_pass::Decision,
};

/// The settings line's request that the command take its own slot: `THRUM_GPU_SLOT=take`.
pub(crate) const SLOT_ENV: &str = "THRUM_GPU_SLOT";
/// The value of [`SLOT_ENV`] that asks for it.
pub(crate) const TAKE: &str = "take";
/// The settings line's wait, in seconds, for every request of one run together.
pub(crate) const WAIT_ENV: &str = "THRUM_GPU_SLOT_WAIT_SECS";
/// The wait when the line names none.
pub(crate) const DEFAULT_WAIT: Duration = Duration::from_mins(15);
/// The shared resource the slot is a share of.
const LOCK: &str = "gpu";
/// What the holder prints once `lock` runs it, that is once the slot is granted.
const GRANTED: &str = "gpu-slot granted";
/// The holder: says it holds the slot, then holds it until its standard input closes.
const HOLDER: &str = "import sys\nprint('gpu-slot granted', flush=True)\nsys.stdin.read()\n";

/// What a listed binary or feature line needs, by the device-case inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Need {
    /// The inventory shows it holds a device case.
    Device,
    /// The inventory shows it holds cases, none of them a device case.
    NoDevice,
    /// The inventory has no case of it, so it is treated as needing a device.
    Uncovered,
}

impl Need {
    pub(crate) fn takes_slot(self) -> bool {
        !matches!(self, Self::NoDevice)
    }

    /// The need of the cases of inventory `variant`.
    pub(crate) fn of_variant(inventory: &Inventory, variant: &str) -> Self {
        let mut cases = inventory.cases(variant).peekable();
        if cases.peek().is_none() {
            return Self::Uncovered;
        }
        if cases.any(|(_, class)| class.device) {
            Self::Device
        } else {
            Self::NoDevice
        }
    }
}

/// The inventory variant of a long-test binary's ignored cases.
pub(crate) fn long_variant(package: &str, binary: &str, release: bool) -> String {
    let build = if release { "release" } else { "debug" };
    format!("long:{package}:{binary}:{build}")
}

/// How a command reaches the `lock` command: `python3 <script> lock gpu -- <holder>` from `cwd`.
#[derive(Clone, Debug)]
pub(crate) struct LockCommand {
    pub(crate) python: String,
    pub(crate) script: PathBuf,
    pub(crate) cwd: PathBuf,
}

/// A command's GPU slot for one run.
pub(crate) enum Slot {
    /// The command takes no slot of its own: a builder's run, or a run under someone's lock.
    NotOwn,
    /// The command takes the slot itself, waiting at most `budget` in all for its requests.
    Take {
        lock: LockCommand,
        budget: Duration,
        waited: Duration,
        requests: usize,
    },
}

/// The end of one [`Slot::hold`].
pub(crate) enum Held<T> {
    /// The body ran; the slot, if one was taken, was held throughout.
    Ran(T),
    /// The body ran, but the hold ended before the body did (the hold limit stopped the holder).
    Cut(T, String),
    /// No slot was granted within the wait, or the request could not be made; the body never ran.
    NotGranted(String),
}

/// What a body sees of its hold: whether the slot has gone while it runs.
pub(crate) struct Watch<'a> {
    holder: Option<&'a std::sync::Mutex<Child>>,
}

impl Watch<'_> {
    /// Whether the hold has ended under the body, so device work must stop.
    pub(crate) fn lost(&self) -> bool {
        self.holder.is_some_and(|holder| {
            holder
                .lock()
                .map_or(true, |mut child| !matches!(child.try_wait(), Ok(None)))
        })
    }

    /// Waits for `child`, ending its process group if the hold ends first. `Err` names the cut.
    pub(crate) fn wait(&self, child: &mut Child) -> std::io::Result<Result<ExitStatus, String>> {
        loop {
            if let Some(status) = child.try_wait()? {
                return Ok(Ok(status));
            }
            if self.lost() {
                end_group(child);
                child.wait()?;
                return Ok(Err(
                    "its gpu slot ended before it did (the lock's hold limit), so it was stopped"
                        .to_owned(),
                ));
            }
            thread::sleep(Duration::from_millis(250));
        }
    }
}

/// Starts `command` in a process group of its own, so [`Watch::wait`] can end everything it starts.
pub(crate) fn spawn_group(command: &mut Command) -> std::io::Result<Child> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command.spawn()
}

fn end_group(child: &mut Child) {
    #[cfg(unix)]
    {
        drop(
            Command::new("kill")
                .args(["-TERM", &format!("-{}", child.id())])
                .status(),
        );
        thread::sleep(Duration::from_secs(2));
        drop(
            Command::new("kill")
                .args(["-KILL", &format!("-{}", child.id())])
                .stderr(Stdio::null())
                .status(),
        );
    }
    drop(child.kill());
}

/// The orchestrate script: `ORCHESTRATE_SCRIPT`, which the script sets for its main-branch
/// checks, or else the newest installed copy under `home`.
pub(crate) fn find_script(named: Option<PathBuf>, home: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = named.filter(|path| !path.as_os_str().is_empty()) {
        return path.is_file().then_some(path);
    }
    let home = home?;
    let mut found: Vec<(Vec<u64>, PathBuf)> = Vec::new();
    for host in [".claude", ".codex"] {
        let cache = home
            .join(host)
            .join("plugins/cache/ryannel-skills/orchestrate");
        let Ok(versions) = std::fs::read_dir(&cache) else {
            continue;
        };
        for version in versions.flatten() {
            let name = version.file_name().to_string_lossy().into_owned();
            let Ok(parts) = name
                .split('.')
                .map(str::parse::<u64>)
                .collect::<Result<Vec<_>, _>>()
            else {
                continue;
            };
            let script = version
                .path()
                .join("skills/orchestration/lead/scripts/agent_loop.py");
            if script.is_file() {
                found.push((parts, script));
            }
        }
    }
    found.into_iter().max().map(|(_, script)| script)
}

impl Slot {
    /// The slot of a main-branch command (`main` is true only for `gpu-tests --workspace` and
    /// `long-tests`), from the environment its settings line gives it. `Err` names why the `lock`
    /// command cannot be reached; the command then exits 75 and starts no device case.
    pub(crate) fn from_env(root: &Path, main: bool) -> Result<Self, String> {
        let asked = env::var(SLOT_ENV).ok();
        let wait = env::var(WAIT_ENV).ok();
        if let Some(named) = env::var_os("ORCHESTRATE_SCRIPT").filter(|named| !named.is_empty())
            && main
            && asked.as_deref() == Some(TAKE)
            && !Path::new(&named).is_file()
        {
            return Err(format!(
                "the orchestrate script's `lock` command cannot be reached: ORCHESTRATE_SCRIPT names {}, \
                 which is not a file",
                Path::new(&named).display()
            ));
        }
        let script = find_script(
            env::var_os("ORCHESTRATE_SCRIPT").map(PathBuf::from),
            env::var_os("HOME").map(PathBuf::from).as_deref(),
        );
        let python = env::var("THRUM_PYTHON").unwrap_or_else(|_| "python3".into());
        Self::open(
            main,
            asked.as_deref(),
            wait.as_deref(),
            script,
            python,
            root,
        )
    }

    /// As [`from_env`](Self::from_env), from given values.
    pub(crate) fn open(
        main: bool,
        asked: Option<&str>,
        wait: Option<&str>,
        script: Option<PathBuf>,
        python: String,
        root: &Path,
    ) -> Result<Self, String> {
        match asked {
            Some(value) if main && value == TAKE => {}
            Some(value) if main && !value.is_empty() => {
                return Err(format!("{SLOT_ENV}={value:?} is not `{TAKE}`"));
            }
            _ => return Ok(Self::NotOwn),
        }
        let budget = match wait {
            None => DEFAULT_WAIT,
            Some(text) => text
                .trim()
                .parse::<u64>()
                .map(Duration::from_secs)
                .map_err(|_| format!("{WAIT_ENV}={text:?} is not a whole number of seconds"))?,
        };
        let script = script.ok_or_else(|| {
            "the orchestrate script's `lock` command cannot be reached: ORCHESTRATE_SCRIPT is not set \
             and no installed copy was found"
                .to_owned()
        })?;
        Ok(Self::Take {
            lock: LockCommand {
                python,
                script,
                cwd: root.to_path_buf(),
            },
            budget,
            waited: Duration::ZERO,
            requests: 0,
        })
    }

    /// Runs `body` holding a slot when this run takes its own and `need` takes one; otherwise
    /// runs it as it is. `what` names the work in the run's log.
    pub(crate) fn hold<T>(
        &mut self,
        what: &str,
        need: Need,
        body: impl FnOnce(&Watch<'_>) -> T,
    ) -> Result<Held<T>, Box<dyn Error>> {
        let Self::Take {
            lock,
            budget,
            waited,
            requests,
        } = self
        else {
            return Ok(Held::Ran(body(&Watch { holder: None })));
        };
        if !need.takes_slot() {
            say(&format!(
                "gpu slot: none for {what}: the device-case inventory shows no device case"
            ));
            return Ok(Held::Ran(body(&Watch { holder: None })));
        }
        let left = budget.saturating_sub(*waited);
        say(&format!(
            "gpu slot: requesting `gpu` for {what} at {} (up to {:.0} s of the run's wait left)",
            stamp(),
            left.as_secs_f64()
        ));
        *requests += 1;
        let asked = Instant::now();
        let request = request(lock, left);
        *waited += asked.elapsed();
        let (holder, stdin) = match request {
            Ok(granted) => granted,
            Err(why) => return Ok(Held::NotGranted(format!("{what}: {why}"))),
        };
        say(&format!(
            "gpu slot: granted for {what} at {} after {:.1} s",
            stamp(),
            asked.elapsed().as_secs_f64()
        ));
        let holder = std::sync::Mutex::new(holder);
        let started = Instant::now();
        let value = body(&Watch {
            holder: Some(&holder),
        });
        let lost = Watch {
            holder: Some(&holder),
        }
        .lost();
        drop(stdin);
        let mut holder = holder
            .into_inner()
            .map_err(|_| "gpu slot holder poisoned")?;
        let status = holder.wait()?;
        say(&format!(
            "gpu slot: released after {what} at {} ({:.1} s held)",
            stamp(),
            started.elapsed().as_secs_f64()
        ));
        if lost || !status.success() {
            return Ok(Held::Cut(
                value,
                format!(
                    "{what}: the gpu slot ended before the work did ({}), so the run is not judged",
                    status
                        .code()
                        .map_or_else(|| "stopped by a signal".to_owned(), |c| format!("exit {c}"))
                ),
            ));
        }
        Ok(Held::Ran(value))
    }
}

/// Asks `lock gpu` for a slot and waits up to `wait` for it. On a grant returns the `lock`
/// process and the holder's standard input, whose closing releases the slot.
fn request(lock: &LockCommand, wait: Duration) -> Result<(Child, ChildStdin), String> {
    let mut child = Command::new(&lock.python)
        .arg(&lock.script)
        .args(["lock", LOCK, "--", &lock.python, "-c", HOLDER])
        .current_dir(&lock.cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|error| {
            format!(
                "the `lock` command cannot be started ({} {}): {error}",
                lock.python,
                lock.script.display()
            )
        })?;
    let stdin = child.stdin.take().ok_or("no holder input")?;
    let stdout = child.stdout.take().ok_or("no holder output")?;
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if line.trim() == GRANTED {
                let _ = sender.send(());
                break;
            }
        }
    });
    match receiver.recv_timeout(wait) {
        Ok(()) => Ok((child, stdin)),
        Err(mpsc::RecvTimeoutError::Timeout) => {
            drop(child.kill());
            drop(child.wait());
            Err(format!(
                "no gpu slot was granted within the {:.0} s wait",
                wait.as_secs_f64()
            ))
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            let status = child.wait().map_err(|error| error.to_string())?;
            Err(format!(
                "the `lock` command ended without granting a slot ({status})"
            ))
        }
    }
}

/// A main-branch device command once its decision is made (GATE-TIME WP40): nothing to judge ends
/// it at once with exit 0, before any request; otherwise it opens its slot, and a `lock` command it
/// cannot reach ends it with exit 75 before anything is built or any device case starts.
pub(crate) fn decided(
    command: &str,
    every: &str,
    decision: Decision,
    open: impl FnOnce() -> Result<Slot, String>,
    body: impl FnOnce(&mut Slot) -> Result<u8, Box<dyn Error>>,
) -> Result<u8, Box<dyn Error>> {
    match decision {
        Decision::Nothing(line) => {
            say(&line);
            return Ok(0);
        }
        Decision::Everything(why) => say(&format!("{command}: {every}, because {why}")),
        Decision::Narrowed(_) => return Err(format!("{command} never narrows its run").into()),
    }
    match open() {
        Ok(mut slot) => body(&mut slot),
        Err(why) => {
            say(&format!(
                "{command}: {why}; unjudged (exit {EXIT_UNJUDGED}), no device case started"
            ));
            Ok(EXIT_UNJUDGED)
        }
    }
}

/// The Unix time in seconds, to match the run's log to the script's lock ledger.
pub(crate) fn stamp() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or_else(
            |_| "?".to_owned(),
            |since| format!("{:.1}", since.as_secs_f64()),
        )
}

/// One line of the run's log.
fn say(line: &str) {
    use std::io::Write;
    drop(writeln!(std::io::stdout().lock(), "{line}"));
}

/// Builds, then holds the slot for the device pass only: the shape of `./dev gpu-tests`.
/// `Err(code)` from `build` ends the run with that code before any request.
pub(crate) fn build_then_device<B>(
    slot: &mut Slot,
    what: &str,
    build: impl FnOnce() -> Result<B, Box<dyn Error>>,
    device: impl FnOnce(B, &Watch<'_>) -> Result<u8, Box<dyn Error>>,
    on_lost: impl Fn() + Sync,
) -> Result<u8, Box<dyn Error>> {
    let built = build()?;
    say(&format!("gpu slot: every build step ended at {}", stamp()));
    let held = slot.hold(what, Need::Device, |watch| {
        // While the device pass runs, a slot that ends under it stops it within a second.
        let done = std::sync::atomic::AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| {
                while !done.load(std::sync::atomic::Ordering::Relaxed) {
                    if watch.lost() {
                        say(&format!(
                            "gpu slot: the slot for {what} ended under it at {}; stopping its device cases",
                            stamp()
                        ));
                        on_lost();
                        return;
                    }
                    thread::sleep(Duration::from_millis(250));
                }
            });
            let code = device(built, watch);
            done.store(true, std::sync::atomic::Ordering::Relaxed);
            code
        })
    })?;
    match held {
        Held::Ran(code) => code,
        Held::Cut(code, why) => {
            let code = code?;
            say(&format!("gpu slot: {why}"));
            Ok(if code == 1 { 1 } else { EXIT_UNJUDGED })
        }
        Held::NotGranted(why) => {
            say(&format!(
                "gpu slot: {why}; unjudged (exit {EXIT_UNJUDGED}), no device case started"
            ));
            Ok(EXIT_UNJUDGED)
        }
    }
}

/// What `./dev gpu-tests` does when its slot ends under its device pass: it ends the processes it
/// started (cargo-nextest, which ends its test processes) and exits 75, as the run is unjudged.
pub(crate) fn stop_children_and_exit() {
    #[cfg(unix)]
    {
        let parent = std::process::id().to_string();
        drop(
            Command::new("pkill")
                .args(["-TERM", "-P", &parent])
                .status(),
        );
        thread::sleep(Duration::from_secs(3));
        drop(
            Command::new("pkill")
                .args(["-KILL", "-P", &parent])
                .status(),
        );
    }
    say(&format!(
        "gpu slot: device cases stopped; unjudged (exit {EXIT_UNJUDGED})"
    ));
    std::process::exit(i32::from(EXIT_UNJUDGED));
}

#[cfg(test)]
mod tests;
