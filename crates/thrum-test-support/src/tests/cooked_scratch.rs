use std::{
    env, fs,
    io::{Read as _, Write as _, stderr, stdin},
    os::unix::{
        ffi::OsStrExt as _,
        process::{CommandExt as _, ExitStatusExt as _},
    },
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

use crate::{Scratch, wait};

const CASE: &str = "THRUM_COOKED_SCRATCH_CASE";
const PARENT: &str = "THRUM_COOKED_SCRATCH_PARENT";
const LIMIT: Duration = Duration::from_secs(5);
const FILE: &str = "cooked/bytes";

pub(super) fn run() {
    if let Some(case) = env::var_os(CASE) {
        let parent = PathBuf::from(env::var_os(PARENT).expect("scratch parent"));
        child(&parent, case.to_str().expect("case name"));
        return;
    }

    let parent = Scratch::with_runner_cleanup("cooked-pair");
    let mut stopped = Case::start(parent.path(), "stopped");
    let mut live = Case::start(parent.path(), "live");
    let stopped_root = stopped.ready(parent.path(), "stopped");
    let live_root = live.ready(parent.path(), "live");
    assert_ne!(stopped_root, live_root);
    assert_eq!(fs::read(stopped_root.join(FILE)).unwrap(), b"stopped");
    assert_eq!(fs::read(live_root.join(FILE)).unwrap(), b"live");

    let killed = Command::new("/bin/kill")
        .args(["-KILL", "--", &format!("-{}", stopped.0.id())])
        .status()
        .expect("signal the stopped case's process group");
    assert!(killed.success());
    assert_eq!(stopped.reap().signal(), Some(9));

    let reaped = Instant::now();
    wait::until(
        "runner-terminated cooked root removal",
        LIMIT,
        || match stopped_root.symlink_metadata() {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(()),
            Ok(_) => None,
            Err(error) => panic!("checking stopped root: {error}"),
        },
    );
    let cleanup = reaped.elapsed();

    assert!(live.0.try_wait().unwrap().is_none());
    live.0.stdin.take().unwrap().write_all(b"r").unwrap();
    // The surviving child reads its own bytes after the other root is removed.
    assert!(live.reap().success());
    assert!(
        !live_root.exists(),
        "normal drop waited for live root removal"
    );
    writeln!(
        stderr().lock(),
        "SIGKILL process group reaped; stopped root absent after {cleanup:?}; live child reread original bytes and removed its root on drop"
    )
    .unwrap();
}

fn child(parent: &Path, case: &str) {
    // Both attempts exercise the same creation site and prefix.
    let root = Scratch::with_runner_cleanup_in(parent, "cooked-case");
    fs::create_dir(root.join("cooked")).unwrap();
    fs::write(root.join(FILE), case.as_bytes()).unwrap();
    let pending = parent.join(format!("{case}.pending"));
    fs::write(&pending, root.path().file_name().unwrap().as_bytes()).unwrap();
    fs::rename(pending, parent.join(case)).unwrap();

    let mut command = [0];
    stdin().read_exact(&mut command).unwrap();
    assert_eq!(&command, b"r");
    assert_eq!(fs::read(root.join(FILE)).unwrap(), case.as_bytes());
    let path = root.path().to_owned();
    drop(root);
    assert!(!path.exists());
}

struct Case(Child);

impl Case {
    fn start(parent: &Path, name: &str) -> Self {
        Self(
            Command::new(env::current_exe().unwrap())
                .args([
                    "--exact",
                    "tests::terminated_cooked_scratch_preserves_live_case",
                ])
                .env(PARENT, parent)
                .env(CASE, name)
                .stdin(Stdio::piped())
                .process_group(0)
                .spawn()
                .unwrap(),
        )
    }

    fn ready(&mut self, parent: &Path, name: &str) -> PathBuf {
        wait::until(name, LIMIT, || {
            assert!(
                self.0.try_wait().unwrap().is_none(),
                "{name} exited before ready"
            );
            match fs::read(parent.join(name)) {
                Ok(file) => Some(parent.join(std::ffi::OsStr::from_bytes(&file))),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => panic!("{name} readiness: {error}"),
            }
        })
    }

    fn reap(&mut self) -> ExitStatus {
        wait::until("cooked scratch case exit", LIMIT, || {
            self.0.try_wait().unwrap()
        })
    }
}

impl Drop for Case {
    fn drop(&mut self) {
        if self.0.try_wait().is_ok_and(|status| status.is_none()) {
            drop(self.0.kill());
            drop(self.0.wait());
        }
    }
}
