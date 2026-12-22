//! Non-blocking worker process priority, liveness probing, and cancellation.

use std::process::ExitStatus;

use serde::{Deserialize, Serialize};

/// Exit status observed for a terminated worker process.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExitOutcome {
    /// Worker exited normally with an exit status code.
    Code(i32),
    /// Worker was terminated by an operating-system signal.
    Signal(i32),
    /// Worker disappeared before its exit status could be collected.
    Unknown,
}

/// Convert a standard library [`ExitStatus`] into an [`ExitOutcome`].
pub(crate) fn exit_outcome_from_std(status: ExitStatus) -> ExitOutcome {
    if let Some(code) = status.code() {
        return ExitOutcome::Code(code);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(sig) = status.signal() {
            return ExitOutcome::Signal(sig);
        }
    }
    ExitOutcome::Unknown
}

/// Non-blocking result of probing a worker process by PID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProcessProbe {
    /// The process still exists (running or stopped).
    Running,
    /// The process exited and was reaped non-blockingly.
    Exited(ExitOutcome),
    /// No process with this PID exists (already reaped or spawned by another process).
    Gone,
}

/// Lower the current worker process to the lowest scheduling priority the platform offers.
pub(crate) fn lower_current_process_priority() {
    #[cfg(unix)]
    {
        #[expect(
            unsafe_code,
            reason = "POSIX setpriority lowers the worker process scheduling priority to nice 19"
        )]
        // SAFETY: PRIO_PROCESS with who=0 adjusts only the current process's nice value.
        let _ = unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 19) };
    }
}

/// Ignore `SIGTERM` in the current process (used only by the controlled `StallIgnoreTerm` test mode).
pub(crate) fn ignore_sigterm_in_current_process() {
    #[cfg(unix)]
    {
        #[expect(
            unsafe_code,
            reason = "controlled test worker ignores SIGTERM to prove supervisor SIGKILL escalation"
        )]
        // SAFETY: SIG_IGN is a valid POSIX signal disposition for SIGTERM.
        let _ = unsafe { libc::signal(libc::SIGTERM, libc::SIG_IGN) };
    }
}

/// Probe whether `pid` is still alive without blocking.
///
/// On Unix, a non-blocking `waitpid(WNOHANG)` runs first so a direct child zombie is reaped
/// immediately and its exact exit code or signal is preserved.
pub(crate) fn probe_process(pid: u32) -> ProcessProbe {
    #[cfg(unix)]
    {
        let Ok(raw_pid) = i32::try_from(pid) else {
            return ProcessProbe::Gone;
        };
        if raw_pid <= 0 {
            return ProcessProbe::Gone;
        }
        let mut status: libc::c_int = 0;
        #[expect(
            unsafe_code,
            reason = "non-blocking waitpid(WNOHANG) checks and reaps a direct child without waiting"
        )]
        // SAFETY: `status` is a valid writable c_int; WNOHANG guarantees non-blocking return.
        let waited = unsafe { libc::waitpid(raw_pid, &raw mut status, libc::WNOHANG) };
        if waited == raw_pid {
            if libc::WIFEXITED(status) {
                return ProcessProbe::Exited(ExitOutcome::Code(libc::WEXITSTATUS(status)));
            }
            if libc::WIFSIGNALED(status) {
                return ProcessProbe::Exited(ExitOutcome::Signal(libc::WTERMSIG(status)));
            }
            return ProcessProbe::Exited(ExitOutcome::Unknown);
        }
        if waited == 0 {
            return ProcessProbe::Running;
        }
        // ECHILD: either not our direct child or already reaped. Probe existence with signal 0.
        #[expect(
            unsafe_code,
            reason = "POSIX kill(pid, 0) tests process existence without delivering a signal"
        )]
        // SAFETY: signal 0 only checks whether `raw_pid` exists.
        let alive = unsafe { libc::kill(raw_pid, 0) };
        if alive == 0 {
            return ProcessProbe::Running;
        }
        let errno = std::io::Error::last_os_error().raw_os_error();
        if errno == Some(libc::EPERM) {
            ProcessProbe::Running
        } else {
            ProcessProbe::Gone
        }
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        ProcessProbe::Gone
    }
}

/// Request immediate termination of `pid` without waiting.
pub(crate) fn send_terminate(pid: u32) {
    #[cfg(unix)]
    {
        if let Ok(raw_pid) = i32::try_from(pid)
            && raw_pid > 0
        {
            #[expect(
                unsafe_code,
                reason = "POSIX kill(pid, SIGTERM) asks the worker process to stop without waiting"
            )]
            // SAFETY: delivers SIGTERM to the worker PID recorded by this bake store.
            let _ = unsafe { libc::kill(raw_pid, libc::SIGTERM) };
        }
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
    }
}

/// Resume a stopped process without waiting (used to wake a stopped supervisor on cancel).
pub(crate) fn send_continue(pid: u32) {
    #[cfg(unix)]
    {
        if let Ok(raw_pid) = i32::try_from(pid)
            && raw_pid > 0
        {
            #[expect(
                unsafe_code,
                reason = "POSIX kill(pid, SIGCONT) resumes a stopped supervisor so it can enforce cancellation"
            )]
            // SAFETY: delivers SIGCONT to the supervisor PID recorded by this bake store.
            let _ = unsafe { libc::kill(raw_pid, libc::SIGCONT) };
        }
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
    }
}

/// Forcefully kill `pid` without waiting.
pub(crate) fn send_kill(pid: u32) {
    #[cfg(unix)]
    {
        if let Ok(raw_pid) = i32::try_from(pid)
            && raw_pid > 0
        {
            #[expect(
                unsafe_code,
                reason = "POSIX kill(pid, SIGKILL) terminates a stalled or stopped worker"
            )]
            // SAFETY: delivers SIGKILL to the worker PID recorded by this bake store.
            let _ = unsafe { libc::kill(raw_pid, libc::SIGKILL) };
        }
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
    }
}
