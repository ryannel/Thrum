//! Own one scratch tree in a process the macOS test runner does not signal with the case.

use std::{
    ffi::OsString,
    io::Read as _,
    os::unix::{ffi::OsStringExt as _, process::CommandExt as _},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
};

// mktemp creates the directory before announcing its path. The EXIT trap also covers failures
// during that handshake. stdout is a private startup pipe, not the test runner's output.
const CLEANUP: &str = r#"
set -e
path=$(/usr/bin/mktemp -d "$1")
trap '/bin/rm -rf -- "$path"' EXIT
# If the case already died, EPIPE must reach the EXIT trap instead of killing the shell.
trap '' PIPE
printf '%s' "$path"
exec >/dev/null
/bin/cat >/dev/null
trap - EXIT
exec /bin/rm -rf -- "$path"
"#;

#[derive(Debug)]
pub(super) struct Owner {
    writer: Option<ChildStdin>,
    helper: Child,
}

impl Owner {
    pub(super) fn start(parent: &Path, name: &str) -> (PathBuf, Self) {
        let mut helper = owner_command(parent, name)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("start scratch owner outside the case's process group");
        let mut ready = helper.stdout.take().expect("scratch owner startup pipe");
        let mut owner = Self {
            writer: helper.stdin.take(),
            helper,
        };
        let mut path = Vec::new();
        if ready.read_to_end(&mut path).is_err() || path.is_empty() {
            drop(ready);
            owner.finish();
            panic!("scratch owner did not create its directory");
        }
        (PathBuf::from(OsString::from_vec(path)), owner)
    }

    pub(super) fn remove(mut self) -> bool {
        self.finish()
    }

    fn finish(&mut self) -> bool {
        // ChildStdin is not inherited by other commands. Only this guard can keep the writer open.
        drop(self.writer.take());
        self.helper.wait().is_ok_and(|status| status.success())
    }
}

pub(crate) fn owner_command(parent: &Path, name: &str) -> Command {
    let template = parent.join(format!("thrum-{name}-XXXXXXXX"));
    let mut helper = Command::new("/bin/sh");
    helper
        .args(["-c", CLEANUP, "scratch-owner"])
        .arg(template)
        .process_group(0)
        .stderr(Stdio::null());
    helper
}
