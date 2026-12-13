//! Host capacity for the configured Mac merge test passes. Nextest still owns local
//! scheduling and group limits. A wrapper must obtain its case's full weight before spawning it.

use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Write},
    os::{
        fd::{AsRawFd, BorrowedFd, RawFd},
        unix::{
            fs::MetadataExt,
            process::{CommandExt, ExitStatusExt},
        },
    },
    path::PathBuf,
    process::{Child, Command},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub(crate) mod process;

use crate::nextest::{FAST_TEST_LIMIT, FIRST_REPORT};
use process::{ChildGroup, case_error};

const CAPACITY: usize = 14;
// Concurrent Metal pipeline creation can exhaust a retry even after it starts.
// Leave one slot for other work while the serial retry holds the remainder.
const RETRY_WEIGHT: usize = CAPACITY - 1;
const ADMISSION_POLL: Duration = Duration::from_millis(10);
const EXECUTION_POLL: Duration = Duration::from_millis(2);
const WEIGHT_ARG: &str = "--thrum-merge-weight=";
pub(crate) static INTERRUPTED: AtomicBool = AtomicBool::new(false);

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
                "test wrapper exited while waiting for test capacity",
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
pub(crate) fn trap_cancellation() -> io::Result<()> {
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
fn inherit_lease(command: &mut Command, fd: RawFd) {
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

/// The detached cache owns an exclusive flock. Reopening its path would
/// contend with that ownership, so retain the original open file description.
#[expect(
    unsafe_code,
    reason = "validate and borrow the cache handoff descriptor"
)]
fn inherit_cache_lease(command: &mut Command) -> io::Result<()> {
    let Some(path) = std::env::var_os("THRUM_MERGE_CACHE_LEASE") else {
        return Ok(());
    };
    let fd = std::env::var("THRUM_MERGE_CACHE_FD")
        .ok()
        .and_then(|fd| fd.parse::<RawFd>().ok())
        .filter(|&fd| fd >= 3)
        .ok_or_else(|| io::Error::other("missing detached verification cache descriptor"))?;
    // SAFETY: this wrapper is single-threaded and never closes the inherited
    // descriptor. F_GETFD checks it is open before constructing the borrow.
    if unsafe { libc::fcntl(fd, libc::F_GETFD) } == -1 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the open inherited descriptor was checked above and remains open.
    let actual = unsafe { BorrowedFd::borrow_raw(fd) };
    let actual = File::from(actual.try_clone_to_owned()?).metadata()?;
    let expected = fs::metadata(path)?;
    if (actual.dev(), actual.ino()) != (expected.dev(), expected.ino()) {
        return Err(io::Error::other(
            "detached verification cache lease identity changed",
        ));
    }
    inherit_lease(command, fd);
    Ok(())
}

fn timestamp() -> io::Result<u128> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .map_err(io::Error::other)
}

pub(crate) fn weight(args: &mut Vec<String>) -> Result<usize, Box<dyn std::error::Error>> {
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

/// Detached supervisors and tests retain candidate and broad-check ownership themselves.
/// Opening the shared leases before spawn overlaps their parent's ownership.
fn verification_leases() -> io::Result<Vec<File>> {
    let mut leases = Vec::new();
    for key in ["ORCHESTRATE_ATTEMPT_LEASE", "THRUM_VERIFICATION_LEASE"] {
        let Some(path) = std::env::var_os(key) else {
            continue;
        };
        let lease = OpenOptions::new().read(true).write(true).open(path)?;
        lease.lock_shared()?;
        if key == "THRUM_VERIFICATION_LEASE" {
            use std::io::Read;
            let mut text = String::new();
            (&lease).read_to_string(&mut text)?;
            let value: serde_json::Value = serde_json::from_str(&text)?;
            if value["token"].as_str() != std::env::var("THRUM_VERIFICATION_TOKEN").ok().as_deref()
            {
                return Err(io::Error::other(
                    "broad verification lease identity changed",
                ));
            }
        }
        leases.push(lease);
    }
    Ok(leases)
}

pub(crate) fn run_test(command: &[String]) -> crate::TaskResult {
    let parent = parent_pid();
    let case = case_name(command);
    trap_cancellation().map_err(|error| case_error(&case, "sigaction (wrapper)", &error))?;
    // Nextest can kill its wrapper without warning. Keep the execution deadline
    // and lease in a separate process group that survives that loss.
    // Keep the same command marker so the retry observer skips both launchers.
    let ownership = verification_leases()?;
    let mut supervisor = Command::new(std::env::current_exe()?);
    for lease in &ownership {
        inherit_lease(&mut supervisor, lease.as_raw_fd());
    }
    inherit_cache_lease(&mut supervisor)?;
    let mut supervisor = supervisor
        .args(["__merge-first", "--supervise"])
        .arg(std::process::id().to_string())
        .args(command)
        .process_group(0)
        .spawn()
        .map_err(|error| case_error(&case, "spawn supervisor", &error))?;
    let status = loop {
        if let Some(status) = supervisor
            .try_wait()
            .map_err(|error| case_error(&case, "try_wait (supervisor)", &error))?
        {
            break status;
        }
        if interrupted(parent) {
            cancel_supervisor(&supervisor)
                .map_err(|error| case_error(&case, "kill(SIGTERM) (supervisor)", &error))?;
            break supervisor
                .wait()
                .map_err(|error| case_error(&case, "wait (supervisor)", &error))?;
        }
        thread::sleep(EXECUTION_POLL);
    };
    if !status.success() {
        return Err(format!("{case}: test supervisor exited with {status}").into());
    }
    Ok(())
}

pub(crate) fn case_name(command: &[String]) -> String {
    match (
        std::env::var("NEXTEST_BINARY_ID"),
        std::env::var("NEXTEST_TEST_NAME"),
    ) {
        (Ok(binary), Ok(test)) => format!("{binary} {test}"),
        _ => command.join(" "),
    }
}

fn admission_weight(configured: usize, retry: bool) -> usize {
    if retry {
        configured.max(RETRY_WEIGHT)
    } else {
        configured
    }
}

pub(crate) fn supervise(wrapper: libc::pid_t, command: &[String]) -> crate::TaskResult {
    let case = case_name(command);
    let ownership = verification_leases()?;
    trap_cancellation().map_err(|error| case_error(&case, "sigaction (supervisor)", &error))?;
    let (program, args) = command
        .split_first()
        .ok_or("missing admitted test command")?;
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
    let retry_gate = std::env::var("THRUM_MERGE_RETRY_GATE")
        .ok()
        .map(|gate| gate.parse())
        .transpose()?;
    let admission = admission_weight(weight, retry_gate.is_some());
    let queued = timestamp()?;
    let queued_at = Instant::now();
    let lease = Queue::open(PathBuf::from(directory))
        .and_then(|queue| queue.admit(run, admission, wrapper))
        .map_err(|error| case_error(&case, "admit test capacity", &error))?;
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
    inherit_lease(&mut command, lease.as_raw_fd());
    for owner in &ownership {
        inherit_lease(&mut command, owner.as_raw_fd());
    }
    inherit_cache_lease(&mut command)?;
    if interrupted(wrapper) {
        return Err(format!("{case}: test wrapper exited before execution").into());
    }
    let started = timestamp()?;
    let clock = Instant::now();
    let wait = clock.duration_since(queued_at);
    let child = command
        .spawn()
        .map_err(|error| case_error(&case, "spawn test (including lease inheritance)", &error))?;
    let child =
        ChildGroup::new(child).map_err(|error| case_error(&case, "read child PID", &error))?;
    if let Some(gate) = retry_gate {
        return crate::merge_retry::run_admitted(gate, child, clock, &case, weight, wait, lease);
    }
    report_first(child, clock, &case, weight, queued, started, lease)
}

fn report_first(
    mut child: ChildGroup,
    clock: Instant,
    case: &str,
    weight: usize,
    queued: u128,
    started: u128,
    lease: File,
) -> crate::TaskResult {
    let (outcome, elapsed) = loop {
        let exited = child
            .exited()
            .map_err(|error| case_error(case, "waitid", &error))?;
        let elapsed = clock.elapsed();
        let cancelled = INTERRUPTED.load(Ordering::Relaxed);
        if exited || elapsed >= FAST_TEST_LIMIT || cancelled {
            let status = child.stop(case)?;
            let outcome = if cancelled {
                "interrupted"
            } else if !status.success() && (exited || status.signal() != Some(libc::SIGKILL)) {
                "failure"
            } else if elapsed >= FAST_TEST_LIMIT && (!exited || elapsed > FAST_TEST_LIMIT) {
                "timeout"
            } else {
                "pass"
            };
            break (outcome, elapsed);
        }
        // Once started, the case keeps its own deadline if Nextest kills the wrapper.
        thread::sleep(FAST_TEST_LIMIT.saturating_sub(elapsed).min(EXECUTION_POLL));
    };
    drop(lease);
    let finished = timestamp()?;
    let elapsed = elapsed.as_nanos();
    writeln!(
        io::stdout().lock(),
        "\n{FIRST_REPORT}{outcome} {elapsed} {weight} {queued} {started} {finished}"
    )
    .map_err(|error| case_error(case, "write first-pass report", &error))?;
    if outcome != "pass" {
        return Err(format!("{case}: first-pass test {outcome}").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
