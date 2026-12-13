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
        let table = table()?;
        let alive: Vec<u32> = frozen
            .iter()
            .copied()
            .filter(|pid| table.get(pid).is_some_and(|process| !process.zombie))
            .collect();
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

/// Whether `pid` is a live (not zombie) process.
#[cfg(test)]
pub(super) fn alive(pid: u32) -> io::Result<bool> {
    Ok(table()?.get(&pid).is_some_and(|process| !process.zombie))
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
