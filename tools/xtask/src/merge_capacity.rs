//! Host capacity for the configured Mac merge's first pass. Nextest still owns local
//! scheduling and group limits. A wrapper must obtain its case's full weight before spawning it.

use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Write},
    os::{fd::AsRawFd, unix::process::CommandExt},
    path::PathBuf,
    process::{Child, Command},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::nextest::{FAST_TEST_LIMIT, FIRST_REPORT};

const CAPACITY: usize = 14;
const ADMISSION_POLL: Duration = Duration::from_millis(10);
const EXECUTION_POLL: Duration = Duration::from_millis(2);
const WEIGHT_ARG: &str = "--thrum-merge-weight=";
static INTERRUPTED: AtomicBool = AtomicBool::new(false);

#[derive(Clone)]
struct Ticket {
    id: u128,
    run: String,
    weight: usize,
    active: bool,
}

impl Ticket {
    fn file_name(&self) -> String {
        let state = if self.active { "active" } else { "waiting" };
        format!("{state}.{}.{}.{}", self.id, self.run, self.weight)
    }

    fn parse(name: &str) -> Option<Self> {
        let (state, fields) = name.split_once('.')?;
        let (id, fields) = fields.split_once('.')?;
        let (run, weight) = fields.split_once('.')?;
        let active = match state {
            "active" => true,
            "waiting" => false,
            _ => return None,
        };
        Some(Self {
            id: id.parse().ok()?,
            run: run.to_owned(),
            weight: weight.parse().ok()?,
            active,
        })
    }
}

/// Queue the least-served run first. Reserve space for its oldest request even if a smaller
/// request from another run would fit sooner. A new run has no active weight.
fn next_ticket(tickets: &[Ticket], capacity: usize) -> Option<u128> {
    let mut active = HashMap::new();
    for ticket in tickets.iter().filter(|ticket| ticket.active) {
        *active.entry(&ticket.run).or_insert(0) += ticket.weight;
    }
    let available = capacity.checked_sub(active.values().sum())?;
    let first = tickets
        .iter()
        .filter(|ticket| !ticket.active)
        .min_by_key(|ticket| (active.get(&ticket.run).copied().unwrap_or(0), ticket.id))?;
    (first.weight <= available).then_some(first.id)
}

struct Queue {
    directory: PathBuf,
    lock: File,
}

impl Queue {
    fn open(directory: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&directory)?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(directory.join("queue.lock"))?;
        Ok(Self { directory, lock })
    }

    /// Called under the queue lock. A ticket's inode is leased by the supervisor and, once
    /// started, by its test. An abandoned ticket can be removed without checking or reusing PIDs.
    fn live_tickets(&self) -> io::Result<Vec<Ticket>> {
        let mut tickets = Vec::new();
        for entry in fs::read_dir(&self.directory)? {
            let entry = entry?;
            let Some(ticket) = Ticket::parse(&entry.file_name().to_string_lossy()) else {
                continue;
            };
            let lease = File::open(entry.path())?;
            match lease.try_lock() {
                Ok(()) => fs::remove_file(entry.path())?,
                Err(TryLockError::WouldBlock) => tickets.push(ticket),
                Err(TryLockError::Error(error)) => return Err(error),
            }
        }
        Ok(tickets)
    }

    fn admit(&self, run: String, weight: usize, parent: libc::pid_t) -> io::Result<File> {
        let lock = self.lock.try_clone()?;
        lock.lock()?;
        let result = self.enqueue(run, weight);
        lock.unlock()?;
        let (mut ticket, lease) = result?;
        loop {
            lock.lock()?;
            let result = self.try_admit(&mut ticket, parent);
            lock.unlock()?;
            if result? {
                return Ok(lease);
            }
            thread::sleep(ADMISSION_POLL);
        }
    }

    fn enqueue(&self, run: String, weight: usize) -> io::Result<(Ticket, File)> {
        let mut ticket = Ticket {
            id: timestamp()?,
            run,
            weight,
            active: false,
        };
        if let Some(latest) = self.live_tickets()?.iter().map(|ticket| ticket.id).max() {
            ticket.id = ticket.id.max(latest + 1);
        }
        let file = File::create_new(self.directory.join(ticket.file_name()))?;
        file.lock()?;
        Ok((ticket, file))
    }

    fn try_admit(&self, ticket: &mut Ticket, parent: libc::pid_t) -> io::Result<bool> {
        if interrupted(parent) {
            return Err(io::Error::other(
                "first-pass wrapper exited while waiting for test capacity",
            ));
        }
        let tickets = self.live_tickets()?;
        if next_ticket(&tickets, CAPACITY) != Some(ticket.id) {
            return Ok(false);
        }
        let waiting = self.directory.join(ticket.file_name());
        ticket.active = true;
        fs::rename(waiting, self.directory.join(ticket.file_name()))?;
        Ok(true)
    }
}

#[expect(
    unsafe_code,
    reason = "getppid reads process state without foreign memory"
)]
fn parent_pid() -> libc::pid_t {
    // SAFETY: getppid takes no pointers and has no undocumented preconditions.
    unsafe { libc::getppid() }
}

extern "C" fn mark_interrupted(_: libc::c_int) {
    INTERRUPTED.store(true, Ordering::Relaxed);
}

#[expect(
    unsafe_code,
    reason = "the wrapper and supervisor trap cancellation so the test process group can be stopped"
)]
fn trap_cancellation() -> io::Result<()> {
    let action = libc::sigaction {
        sa_sigaction: mark_interrupted as *const () as libc::sighandler_t,
        sa_mask: 0,
        sa_flags: 0,
    };
    for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP, libc::SIGQUIT] {
        // SAFETY: action is initialized. The handler writes only a lock-free
        // atomic, and exec resets it to the default in the test process.
        if unsafe { libc::sigaction(signal, &raw const action, std::ptr::null_mut()) } == -1 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

fn interrupted(parent: libc::pid_t) -> bool {
    INTERRUPTED.load(Ordering::Relaxed) || parent_pid() != parent
}

#[expect(
    unsafe_code,
    reason = "Nextest cancellation is delivered to the separate supervisor process"
)]
fn cancel_supervisor(child: &Child) -> io::Result<()> {
    let pid = libc::pid_t::try_from(child.id()).map_err(io::Error::other)?;
    // SAFETY: the wrapper has not reaped this child, so the PID cannot be reused.
    if unsafe { libc::kill(pid, libc::SIGTERM) } == -1 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(libc::ESRCH) {
            return Err(error);
        }
    }
    Ok(())
}

#[expect(
    unsafe_code,
    reason = "the test must retain the capacity lease if the supervisor dies"
)]
fn inherit_lease(command: &mut Command, lease: &File) {
    let fd = lease.as_raw_fd();
    let inherit = move || {
        // SAFETY: the caller holds this descriptor through spawn. fcntl changes
        // the inherited descriptor only in the forked child, before its exec.
        if unsafe { libc::fcntl(fd, libc::F_SETFD, 0) } == -1 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    };
    // SAFETY: the closure calls only async-signal-safe operations.
    unsafe { command.pre_exec(inherit) };
}

#[expect(
    unsafe_code,
    reason = "killpg stops the test and its subprocesses before the lease is released"
)]
fn stop_case(child: &mut Child) -> io::Result<()> {
    let group = libc::pid_t::try_from(child.id()).map_err(io::Error::other)?;
    // SAFETY: the unreaped child is the leader of its own process group.
    if unsafe { libc::killpg(group, libc::SIGKILL) } == -1 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(libc::ESRCH) {
            return Err(error);
        }
    }
    child.wait()?;
    Ok(())
}

fn timestamp() -> io::Result<u128> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .map_err(io::Error::other)
}

fn weight(args: &mut Vec<String>) -> Result<usize, Box<dyn std::error::Error>> {
    let Some(index) = args.iter().position(|arg| arg.starts_with(WEIGHT_ARG)) else {
        return Ok(1);
    };
    let argument = args.remove(index);
    let weight = argument[WEIGHT_ARG.len()..].parse()?;
    if !(1..=CAPACITY).contains(&weight) {
        return Err(format!("invalid merge test weight: {weight}").into());
    }
    Ok(weight)
}

pub(crate) fn run_test(command: &[String]) -> crate::TaskResult {
    let parent = parent_pid();
    trap_cancellation()?;
    // Nextest can kill its wrapper without warning. Keep the execution deadline
    // and lease in a separate process group that survives that loss.
    // Keep the same command marker so the retry observer skips both launchers.
    let mut supervisor = Command::new(std::env::current_exe()?)
        .args(["__merge-first", "--supervise"])
        .arg(std::process::id().to_string())
        .args(command)
        .process_group(0)
        .spawn()?;
    let status = loop {
        if let Some(status) = supervisor.try_wait()? {
            break status;
        }
        if interrupted(parent) {
            cancel_supervisor(&supervisor)?;
            break supervisor.wait()?;
        }
        thread::sleep(EXECUTION_POLL);
    };
    if !status.success() {
        return Err(format!("first-pass supervisor exited with {status}").into());
    }
    Ok(())
}

pub(crate) fn supervise(wrapper: libc::pid_t, command: &[String]) -> crate::TaskResult {
    trap_cancellation()?;
    let (program, args) = command
        .split_first()
        .ok_or("missing first-pass test command")?;
    let mut args = args.to_vec();
    let weight = weight(&mut args)?;
    let directory =
        std::env::var_os("THRUM_MERGE_CAPACITY_DIR").ok_or("missing capacity directory")?;
    let run = std::env::var("NEXTEST_RUN_ID")?;
    if run.is_empty()
        || !run
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
    {
        return Err("invalid Nextest run ID".into());
    }
    let queued = timestamp()?;
    let lease = Queue::open(PathBuf::from(directory))?.admit(run, weight, wrapper)?;
    let mut command = Command::new(program);
    command.args(args).process_group(0);
    // The system shell may strip the loader settings that Nextest supplies.
    for (key, value) in std::env::vars_os() {
        if let Some(key) = key.to_str().and_then(|key| key.strip_prefix("NEXTEST_"))
            && (key.starts_with("DYLD_") || key.starts_with("LD_"))
        {
            command.env(key, value);
        }
    }
    inherit_lease(&mut command, &lease);
    if interrupted(wrapper) {
        return Err("first-pass wrapper exited before test execution".into());
    }
    let started = timestamp()?;
    let clock = Instant::now();
    let mut child = command.spawn()?;
    let (outcome, elapsed) = loop {
        let status = child.try_wait()?;
        let elapsed = clock.elapsed();
        if let Some(status) = status {
            let outcome = if !status.success() {
                "failure"
            } else if elapsed <= FAST_TEST_LIMIT {
                "pass"
            } else {
                "timeout"
            };
            break (outcome, elapsed);
        }
        // Once started, the case keeps its own execution clock even if Nextest's
        // wrapper is killed. Explicit cancellation still stops the process group.
        if elapsed >= FAST_TEST_LIMIT || INTERRUPTED.load(Ordering::Relaxed) {
            stop_case(&mut child)?;
            let outcome = if elapsed >= FAST_TEST_LIMIT {
                "timeout"
            } else {
                "interrupted"
            };
            break (outcome, elapsed);
        }
        thread::sleep(FAST_TEST_LIMIT.saturating_sub(elapsed).min(EXECUTION_POLL));
    };
    let finished = timestamp()?;
    let elapsed = elapsed.as_nanos();
    drop(lease);
    writeln!(
        io::stdout().lock(),
        "\n{FIRST_REPORT}{outcome} {elapsed} {weight} {queued} {started} {finished}"
    )?;
    if outcome != "pass" {
        return Err(format!("first-pass test {outcome}").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
