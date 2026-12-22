//! Stops every process the check started, with the processes those started (GATE-TIME WP36).
//!
//! Cargo, Nextest and the Python suites start children of their own, and Nextest gives each test
//! a process group of its own, so no one group holds them all. The tree under this process is
//! frozen first, sweep by sweep, so that no process can start another or leave an orphan that
//! escapes the walk, then every frozen process is killed.

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// How long the killed processes may take to exit before the stop is reported as failed.
const EXIT_WAIT: Duration = Duration::from_secs(10);

struct Process {
    parent: u32,
    zombie: bool,
}

/// Stops every live descendant of this process and waits until none is alive.
pub(super) fn descendants() -> io::Result<()> {
    let root = std::process::id();
    let mut frozen = BTreeSet::new();
    loop {
        let table = table()?;
        let found: Vec<u32> = live_descendants(root, &table)
            .into_iter()
            .filter(|pid| !frozen.contains(pid))
            .collect();
        if found.is_empty() {
            break;
        }
        signal("STOP", &found)?;
        frozen.extend(found);
    }
    if frozen.is_empty() {
        return Ok(());
    }
    let frozen: Vec<u32> = frozen.into_iter().collect();
    signal("KILL", &frozen)?;
    let deadline = Instant::now() + EXIT_WAIT;
    loop {
        let alive = live_pids(&frozen)?;
        if alive.is_empty() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(io::Error::other(format!(
                "processes {alive:?} were still alive {} s after SIGKILL",
                EXIT_WAIT.as_secs()
            )));
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// Which of `pids` are still alive (neither exited nor zombie), checked in one `ps -p` call.
fn live_pids(pids: &[u32]) -> io::Result<Vec<u32>> {
    let list = pids
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let output = Command::new("ps")
        .args(["-o", "pid=,stat=", "-p", &list])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()?;
    // `ps -p` exits 1 when none of the named PIDs exist anymore.
    if !output.status.success() && output.stdout.is_empty() {
        return Ok(Vec::new());
    }
    let mut alive = Vec::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let mut fields = line.split_whitespace();
        let (Some(pid), Some(stat)) = (fields.next(), fields.next()) else {
            continue;
        };
        if let Ok(pid) = pid.parse()
            && !stat.starts_with('Z')
        {
            alive.push(pid);
        }
    }
    Ok(alive)
}

/// Every process but the `ps` that listed them, which has exited by now.
fn table() -> io::Result<BTreeMap<u32, Process>> {
    let child = Command::new("ps")
        .args(["-A", "-o", "pid=,ppid=,stat="])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let lister = child.id();
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "ps failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let mut table = BTreeMap::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let mut fields = line.split_whitespace();
        let (Some(pid), Some(parent)) = (fields.next(), fields.next()) else {
            continue;
        };
        let (Ok(pid), Ok(parent)) = (pid.parse(), parent.parse()) else {
            continue;
        };
        if pid == lister {
            continue;
        }
        let zombie = fields.next().is_some_and(|stat| stat.starts_with('Z'));
        table.insert(pid, Process { parent, zombie });
    }
    Ok(table)
}

fn live_descendants(root: u32, table: &BTreeMap<u32, Process>) -> BTreeSet<u32> {
    let mut children: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (&pid, process) in table {
        children.entry(process.parent).or_default().push(pid);
    }
    let mut found = BTreeSet::new();
    let mut queue = vec![root];
    while let Some(parent) = queue.pop() {
        for &child in children.get(&parent).into_iter().flatten() {
            if child != root && found.insert(child) {
                queue.push(child);
            }
        }
    }
    found.retain(|pid| table.get(pid).is_some_and(|process| !process.zombie));
    found
}

fn signal(name: &str, pids: &[u32]) -> io::Result<()> {
    // `kill` reports a process that exited since the listing; that process needs no signal.
    Command::new("kill")
        .arg("-s")
        .arg(name)
        .args(pids.iter().map(u32::to_string))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(drop)
}
