use std::{
    io, mem,
    os::unix::process::ExitStatusExt as _,
    process::{Child, ExitStatus},
    thread,
    time::Duration,
};

const EXIT_RECHECK: Duration = Duration::from_millis(2);
const EXIT_RECHECKS: usize = 25;

pub(crate) struct ChildGroup {
    child: Child,
    group: libc::pid_t,
}

impl ChildGroup {
    pub(crate) fn new(child: Child) -> io::Result<Self> {
        let group = libc::pid_t::try_from(child.id()).map_err(io::Error::other)?;
        Ok(Self { child, group })
    }

    /// Keep the group leader unreaped until after signaling its descendants. Its PID cannot
    /// be reused for a different group while it remains waitable.
    pub(crate) fn exited(&self) -> io::Result<bool> {
        self.observe_exit(libc::WNOHANG)
    }

    #[expect(
        unsafe_code,
        reason = "waitid with WNOWAIT observes exit without reaping the leader"
    )]
    fn observe_exit(&self, options: libc::c_int) -> io::Result<bool> {
        loop {
            // SAFETY: zero is a valid initial siginfo_t and waitid writes to the whole buffer.
            let mut info: libc::siginfo_t = unsafe { mem::zeroed() };
            // SAFETY: group is the positive PID of our child and info is writable.
            let waited = unsafe {
                libc::waitid(
                    libc::P_PID,
                    self.child.id(),
                    &raw mut info,
                    libc::WEXITED | libc::WNOWAIT | options,
                )
            };
            if waited == 0 {
                // SAFETY: waitid has initialized info, or left it zero for a running child.
                return Ok(unsafe { info.si_pid() } != 0);
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }

    pub(crate) fn stop(&mut self, case: &str) -> io::Result<ExitStatus> {
        self.stop_with(case, signal_group)?;
        self.child
            .wait()
            .map_err(|error| case_error(case, "wait", &error))
    }

    /// Reap just this leader. Darwin includes user and system time from the children it reaped.
    #[expect(
        unsafe_code,
        reason = "wait4 returns resource usage for the exact child PID"
    )]
    pub(crate) fn stop_measured(&mut self, case: &str) -> io::Result<(ExitStatus, Duration)> {
        self.stop_with(case, signal_group)?;
        // Keep the leader waitable until the group has stopped, so its ID stays reserved.
        for _ in 0..EXIT_RECHECKS {
            if self.exited()? && self.only_leader() {
                break;
            }
            thread::sleep(EXIT_RECHECK);
        }
        let drained = self.exited()? && self.only_leader();
        loop {
            let mut status = 0;
            // SAFETY: zero is a valid initial rusage, and both output buffers are writable.
            let mut usage: libc::rusage = unsafe { mem::zeroed() };
            // SAFETY: group is the positive PID of this direct child, which has not been reaped.
            let waited = unsafe { libc::wait4(self.group, &raw mut status, 0, &raw mut usage) };
            if waited == self.group {
                if !drained {
                    return Err(io::Error::other(format!("{case}: test group did not stop")));
                }
                let duration = |time: libc::timeval| -> io::Result<Duration> {
                    let seconds = u64::try_from(time.tv_sec).map_err(io::Error::other)?;
                    let micros = u64::try_from(time.tv_usec).map_err(io::Error::other)?;
                    Ok(Duration::from_secs(seconds) + Duration::from_micros(micros))
                };
                return Ok((
                    ExitStatus::from_raw(status),
                    duration(usage.ru_utime)? + duration(usage.ru_stime)?,
                ));
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(case_error(case, "wait4", &error));
            }
        }
    }

    fn stop_with(
        &mut self,
        case: &str,
        mut signal: impl FnMut(libc::pid_t) -> io::Result<()>,
    ) -> io::Result<()> {
        for attempt in 0..=EXIT_RECHECKS {
            let Err(error) = signal(self.group) else {
                break;
            };
            let observe = || {
                self.exited()
                    .map_err(|error| case_error(case, "waitid after killpg", &error))
            };
            match error.raw_os_error() {
                Some(libc::ESRCH) if observe()? => break,
                Some(libc::EPERM) => {
                    // While Darwin finishes exiting a group member, killpg can deny the
                    // signal before libproc gives us a lone waitable leader. Keep the PID
                    // reserved and retry briefly, but never accept a group with work left.
                    if observe()? && self.only_leader() {
                        break;
                    }
                    if attempt < EXIT_RECHECKS {
                        thread::sleep(EXIT_RECHECK);
                        continue;
                    }
                }
                _ => {}
            }
            return Err(case_error(case, "killpg(SIGKILL)", &error));
        }
        Ok(())
    }

    #[expect(
        unsafe_code,
        reason = "Darwin libproc checks group membership after EPERM"
    )]
    fn only_leader(&self) -> bool {
        const MEMBERS: usize = 2;
        const BYTES: i32 = i32::BITS.cast_signed() / 8 * 2;
        let mut members = [0; MEMBERS];
        // SAFETY: members contains two writable pid_t slots, and the length is in bytes.
        let count =
            unsafe { libc::proc_listpgrppids(self.group, members.as_mut_ptr().cast(), BYTES) };
        count == 1 && members[0] == self.group
    }
}

#[expect(unsafe_code, reason = "killpg stops the case and its descendants")]
fn signal_group(group: libc::pid_t) -> io::Result<()> {
    // SAFETY: the positive group ID is reserved by the unreaped child.
    if unsafe { libc::killpg(group, libc::SIGKILL) } == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub(crate) fn case_error(case: &str, operation: &str, error: &io::Error) -> io::Error {
    io::Error::other(format!("{case}: {operation}: {error}"))
}

#[cfg(test)]
mod tests;
