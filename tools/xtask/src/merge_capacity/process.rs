use std::{
    io, mem,
    process::{Child, ExitStatus},
};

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
        self.stop_with(case, signal_group)
    }

    fn stop_with(
        &mut self,
        case: &str,
        signal: impl FnOnce(libc::pid_t) -> io::Result<()>,
    ) -> io::Result<ExitStatus> {
        if let Err(error) = signal(self.group) {
            // Darwin can return EPERM when the leader exited between waitid and killpg.
            // Accept it only with a waitable leader and no other process in the group.
            let stopped = match error.raw_os_error() {
                Some(libc::ESRCH) => self.exited(),
                Some(libc::EPERM) => self.exited().map(|exited| exited && self.only_leader()),
                _ => Ok(false),
            };
            if !stopped.map_err(|error| case_error(case, "waitid after killpg", &error))? {
                return Err(case_error(case, "killpg(SIGKILL)", &error));
            }
        }
        self.child
            .wait()
            .map_err(|error| case_error(case, "wait", &error))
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
