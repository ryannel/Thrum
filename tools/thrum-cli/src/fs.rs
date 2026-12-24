//! Files and programs whose errors say which one, and what was being done.
//!
//! An `io::Error` on its own says "No such file or directory (os error 2)" and nothing else, and
//! `?` hands it on like that. These have the standard library's names and arguments, so
//! `use crate::fs` is all that a module does, and the package's `clippy.toml` refuses the
//! standard ones.

use std::{
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Output},
};

pub(crate) use std::fs::{DirEntry, File, Metadata, OpenOptions, Permissions, ReadDir};

/// Say what was being done, and keep the kind of `error` for a caller who tells them apart.
fn named(error: &io::Error, doing: std::fmt::Arguments<'_>) -> io::Error {
    io::Error::new(error.kind(), format!("could not {doing}: {error}"))
}

macro_rules! on_one_path {
    ($($name:ident -> $answer:ty: $doing:literal;)+) => {$(
        pub(crate) fn $name(path: impl AsRef<Path>) -> io::Result<$answer> {
            let path = path.as_ref();
            #[expect(clippy::disallowed_methods, reason = "its error is named here")]
            let done = std::fs::$name(path);
            done.map_err(|error| named(&error, format_args!("{} {}", $doing, path.display())))
        }
    )+};
}

on_one_path! {
    read -> Vec<u8>: "read";
    read_to_string -> String: "read";
    read_dir -> ReadDir: "list the folder";
    metadata -> Metadata: "look at";
    symlink_metadata -> Metadata: "look at";
    canonicalize -> PathBuf: "find";
    create_dir -> (): "make the folder";
    create_dir_all -> (): "make the folder";
    remove_file -> (): "remove";
    remove_dir -> (): "remove the folder";
    remove_dir_all -> (): "remove the folder";
}

macro_rules! from_one_to_another {
    ($($name:ident -> $answer:ty: $doing:literal;)+) => {$(
        pub(crate) fn $name(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<$answer> {
            let (from, to) = (from.as_ref(), to.as_ref());
            #[expect(clippy::disallowed_methods, reason = "its error is named here")]
            let done = std::fs::$name(from, to);
            done.map_err(|error| {
                let (from, to) = (from.display(), to.display());
                named(&error, format_args!("{} {from} to {to}", $doing))
            })
        }
    )+};
}

from_one_to_another! {
    copy -> u64: "copy";
    hard_link -> (): "link";
    rename -> (): "move";
}

pub(crate) fn write(path: impl AsRef<Path>, contents: impl AsRef<[u8]>) -> io::Result<()> {
    let path = path.as_ref();
    #[expect(clippy::disallowed_methods, reason = "its error is named here")]
    let done = std::fs::write(path, contents);
    done.map_err(|error| named(&error, format_args!("write {}", path.display())))
}

pub(crate) fn set_permissions(path: impl AsRef<Path>, to: Permissions) -> io::Result<()> {
    let path = path.as_ref();
    #[expect(clippy::disallowed_methods, reason = "its error is named here")]
    let done = std::fs::set_permissions(path, to);
    done.map_err(|error| {
        named(
            &error,
            format_args!("change who may use {}", path.display()),
        )
    })
}

/// Open a file as `how` says, such as `File::options().append(true)`.
pub(crate) fn open_as(path: impl AsRef<Path>, how: &OpenOptions) -> io::Result<File> {
    let path = path.as_ref();
    #[expect(clippy::disallowed_methods, reason = "its error is named here")]
    let done = how.open(path);
    done.map_err(|error| named(&error, format_args!("open {}", path.display())))
}

pub(crate) fn open(path: impl AsRef<Path>) -> io::Result<File> {
    open_as(path, File::options().read(true))
}

/// Make a file, or empty the one that is there.
pub(crate) fn create(path: impl AsRef<Path>) -> io::Result<File> {
    open_as(
        path,
        File::options().write(true).create(true).truncate(true),
    )
}

/// Running another program, with its name in the error when it does not start.
pub(crate) trait Run {
    /// Start it and go on, as `spawn` does.
    fn start(&mut self) -> io::Result<Child>;
    /// Wait for its end, as `status` does.
    fn run(&mut self) -> io::Result<ExitStatus>;
    /// Wait for its end and keep what it said, as `output` does.
    fn run_and_read(&mut self) -> io::Result<Output>;
}

fn started<T>(program: &OsStr, done: io::Result<T>) -> io::Result<T> {
    done.map_err(|error| named(&error, format_args!("run {}", program.display())))
}

#[expect(clippy::disallowed_methods, reason = "their errors are named here")]
impl Run for Command {
    fn start(&mut self) -> io::Result<Child> {
        let done = self.spawn();
        started(self.get_program(), done)
    }

    fn run(&mut self) -> io::Result<ExitStatus> {
        let done = self.status();
        started(self.get_program(), done)
    }

    fn run_and_read(&mut self) -> io::Result<Output> {
        let done = self.output();
        started(self.get_program(), done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_says_which_file_and_what_was_being_done() {
        let folder =
            std::env::temp_dir().join(format!("thrum-no-such-folder-{}", std::process::id()));
        let file = folder.join("notes.ron");
        let shown = file.display();
        let said = |error: io::Error| {
            assert_eq!(error.kind(), io::ErrorKind::NotFound);
            error.to_string()
        };
        let read = said(read(&file).unwrap_err());
        assert!(
            read.starts_with(&format!("could not read {shown}: ")),
            "{read}"
        );
        let write = said(write(&file, "").unwrap_err());
        assert!(
            write.starts_with(&format!("could not write {shown}: ")),
            "{write}"
        );
        let copy = said(copy(&file, &folder).unwrap_err());
        assert!(
            copy.contains(&format!("copy {shown} to {}: ", folder.display())),
            "{copy}"
        );
        let open = said(open(&file).unwrap_err());
        assert!(
            open.starts_with(&format!("could not open {shown}: ")),
            "{open}"
        );
        let run = said(Command::new(&file).run().unwrap_err());
        assert!(
            run.starts_with(&format!("could not run {shown}: ")),
            "{run}"
        );
    }
}
