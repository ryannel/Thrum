//! What each command has to itself in a game's folder that others work in too.
//!
//! Cargo locks its folder only while it runs, and writes each result where its last one was. So a
//! command waits for its [`Turn`], builds, and links or copies what it needs into its own [`Session`]
//! before the turn ends. Nothing it starts afterwards can be replaced or removed by another.

use crate::fs;
use std::{
    io,
    ops::Deref,
    path::{Path, PathBuf},
};

use crate::Result;

/// Holds a build folder's results as this command's own build left them, until it is dropped.
pub(crate) struct Turn {
    _held: fs::File,
}

impl Turn {
    /// Wait until no other command builds into `folder` or still reads what it built there.
    pub(crate) fn wait(folder: &Path) -> Result<Self> {
        Ok(Self {
            _held: held(folder, "thrum-turn.lock")?,
        })
    }
}

/// A lock file in `folder`, waited for.
pub(crate) fn held(folder: &Path, name: &str) -> Result<fs::File> {
    fs::create_dir_all(folder)?;
    let lock = fs::create(folder.join(name))?;
    let says = format!(
        "thrum: waiting for another command that builds in {}",
        folder.display()
    );
    thrum_cook::wait_for(&lock, &says, &mut io::stderr())?;
    Ok(lock)
}

/// A folder of this command's own, removed with it.
pub(crate) struct Session(pub(crate) PathBuf, Option<fs::File>);

/// Locked in a session's folder for as long as it is somebody's.
const OPEN: &str = "open.lock";

impl Session {
    pub(crate) fn new(output: &Path) -> Result<Self> {
        // So that nobody takes a folder for left behind before its own lock is held.
        let _alone = held(output, "sessions.lock")?;
        remove_left_behind(output);
        // An agent's session can have several games open.
        for game in 0_u32.. {
            let folder = output.join(format!("play-{}-{game}", std::process::id()));
            match fs::create_dir(&folder) {
                Err(taken) if taken.kind() == io::ErrorKind::AlreadyExists => {}
                Err(why) => return Err(why.into()),
                Ok(()) => {
                    let open = held(&folder, OPEN)?;
                    return Ok(Self(folder, Some(open)));
                }
            }
        }
        Err("every folder for this process's games is taken".into())
    }

    /// Take a copy of a program that Cargo made. The caller holds the [`Turn`] it was made in.
    pub(crate) fn keep(&self, made: &Path) -> Result<PathBuf> {
        let kind = made.extension().unwrap_or_default();
        let mut names = (0_u32..).map(|program| {
            let name = self.0.join(format!("game-{program}"));
            name.with_extension(kind)
        });
        let own = names.find(|name| !name.exists());
        let own = own.ok_or("every name for a program is taken")?;
        fs::copy(made, &own)?;
        Ok(own)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        drop(self.1.take());
        let _removed = fs::remove_dir_all(&self.0);
    }
}

/// Remove the folders of commands that were killed.
fn remove_left_behind(output: &Path) {
    for entry in fs::read_dir(output).into_iter().flatten().flatten() {
        if !entry.file_name().as_encoded_bytes().starts_with(b"play-") {
            continue;
        }
        let lock = fs::open(entry.path().join(OPEN));
        if lock.is_ok_and(|lock| lock.try_lock().is_ok()) {
            let _removed = fs::remove_dir_all(entry.path());
        }
    }
}

/// A program that is there for as long as this is kept.
pub(crate) struct Program {
    path: PathBuf,
    _session: Session,
}

impl Program {
    pub(crate) const fn new(path: PathBuf, session: Session) -> Self {
        Self {
            path,
            _session: session,
        }
    }
}

impl Deref for Program {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}

#[cfg(test)]
mod tests {
    use super::{OPEN, Session, Turn};
    use crate::fs;
    use std::sync::Barrier;

    #[test]
    fn commands_that_build_together_each_run_what_they_built() {
        let scratch = thrum_test_support::Scratch::new("turns");
        let output = scratch.path().join("sdk/dash");
        let built = scratch.path().join("debug");
        let program = built.join("dash");
        let start = Barrier::new(6);
        std::thread::scope(|scope| {
            for command in 0..6 {
                let (start, output, built, program) = (&start, &output, &built, &program);
                scope.spawn(move || {
                    let session = Session::new(output).expect("a session");
                    start.wait();
                    for save in 0..8 {
                        let says = format!("command {command}, save {save}");
                        let turn = Turn::wait(built).expect("a turn");
                        // As Cargo does it: the last result goes before the next one is there.
                        let _gone = fs::remove_file(program);
                        fs::write(program, &says).expect("a build");
                        let own = session.keep(program).expect("a copy");
                        drop(turn);
                        std::thread::yield_now();
                        assert_eq!(fs::read_to_string(own).expect("its own program"), says);
                    }
                });
            }
        });
        let left = fs::read_dir(&output).expect("the game's folder").flatten();
        assert_eq!(left.filter(|entry| entry.path().is_dir()).count(), 0);
    }

    #[test]
    fn a_killed_commands_folder_goes_with_the_next_command() {
        let scratch = thrum_test_support::Scratch::new("left-behind");
        let running = Session::new(scratch.path()).expect("a session");
        let killed = scratch.path().join("play-1-0");
        fs::create_dir(&killed).expect("a folder");
        fs::write(killed.join(OPEN), "").expect("its lock");
        fs::write(killed.join("game-0"), "a large program").expect("its program");
        let next = Session::new(scratch.path()).expect("a session");
        assert!(!killed.exists());
        assert!(running.0.is_dir() && next.0.is_dir() && running.0 != next.0);
    }
}
