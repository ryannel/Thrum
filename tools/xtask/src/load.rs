//! How much runnable work the Mac has besides one process and its children: the measure that tells a
//! test that is slow from a Mac that is busy.

use std::{collections::HashMap, time::Duration};

/// The Mac's runnable work while a process ran: the mean, over `samples` samples to `elapsed`, of
/// the runnable threads of every other process, against `processors`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Load {
    pub(crate) runnable: f64,
    pub(crate) processors: u32,
    pub(crate) samples: u32,
    pub(crate) elapsed: Duration,
}

impl Load {
    /// More runnable work than the Mac has processors.
    pub(crate) fn busy(self) -> bool {
        self.runnable > f64::from(self.processors)
    }
}

/// The one-minute load average, to read a time beside.
pub(crate) fn average() -> Option<f64> {
    let output = std::process::Command::new("uptime").output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    let (_, loads) = text.split_once("load average")?;
    loads
        .trim_start_matches(['s', ':', ' '])
        .split([' ', ','])
        .next()?
        .parse()
        .ok()
}

/// The runnable threads (running or waiting for a processor) of every process this user may read
/// but `retry`'s tree and this process itself, which only waits and samples.
pub(crate) fn runnable_outside_retry(retry: u32) -> Option<u64> {
    let processes = process_table()?;
    let own = processes
        .get(&std::process::id())
        .map_or(0, |&(_, runnable)| runnable);
    Some(outside_runnable(&processes, retry).saturating_sub(own))
}

/// Each readable process's parent and runnable thread count, by pid.
#[cfg(target_os = "macos")]
#[expect(
    unsafe_code,
    reason = "libproc lists every process and reads its runnable thread count"
)]
fn process_table() -> Option<HashMap<u32, (u32, u64)>> {
    let size = libc::c_int::try_from(size_of::<libc::proc_taskallinfo>()).ok()?;
    // SAFETY: a null buffer asks libproc for the count only.
    let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    let mut pids: Vec<libc::pid_t> = vec![0; usize::try_from(count).ok()? + 64];
    let bytes = libc::c_int::try_from(size_of_val(pids.as_slice())).ok()?;
    // SAFETY: the buffer holds `bytes` bytes of pids.
    let count = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes) };
    pids.truncate(usize::try_from(count).ok()?);
    let mut processes = HashMap::with_capacity(pids.len());
    for pid in pids {
        // SAFETY: zeroed is a valid value of this plain C struct.
        let mut info: libc::proc_taskallinfo = unsafe { std::mem::zeroed() };
        // SAFETY: `info` is `size` bytes; libproc writes at most that.
        let read = unsafe {
            libc::proc_pidinfo(
                pid,
                libc::PROC_PIDTASKALLINFO,
                0,
                (&raw mut info).cast(),
                size,
            )
        };
        if read == size {
            processes.insert(
                pid.cast_unsigned(),
                (
                    info.pbsd.pbi_ppid,
                    u64::try_from(info.ptinfo.pti_numrunning).unwrap_or(0),
                ),
            );
        }
    }
    Some(processes)
}

#[cfg(not(target_os = "macos"))]
fn process_table() -> Option<HashMap<u32, (u32, u64)>> {
    None
}

/// The runnable threads of `processes` (pid to parent and runnable threads), leaving out `own`
/// and every descendant of it.
fn outside_runnable(processes: &HashMap<u32, (u32, u64)>, own: u32) -> u64 {
    processes
        .iter()
        .filter(|&(&pid, _)| {
            let mut current = pid;
            for _ in 0..processes.len() {
                if current == own {
                    return false;
                }
                match processes.get(&current) {
                    Some(&(parent, _)) if parent != current => current = parent,
                    _ => break,
                }
            }
            true
        })
        .map(|(_, &(_, runnable))| runnable)
        .sum()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::outside_runnable;

    #[test]
    fn a_process_tree_is_left_out_of_the_load() {
        let processes: HashMap<u32, (u32, u64)> = [
            (1, (0, 1)),
            (40, (1, 9)),
            (50, (40, 2)),
            (51, (50, 5)),
            (60, (1, 7)),
        ]
        .into();
        assert_eq!(outside_runnable(&processes, 50), 17);
        // A malformed parent loop terminates.
        let looped: HashMap<u32, (u32, u64)> = [(7, (8, 2)), (8, (7, 3))].into();
        assert_eq!(outside_runnable(&looped, 50), 5);
    }
}
