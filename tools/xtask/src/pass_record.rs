//! The pass record (GATE-TIME WP39): one entry for each run of a command that exited 0 on a clean
//! committed tree, in a store every worktree of the repository shares and that outlives them all.
//!
//! The store is `thrum-pass-record/` in Git's common directory, so a linked worktree, merge
//! verification's own checkout and the main-branch checks' checkouts all reach the same one. Each
//! entry is `<command>/<tree>.json`, holding the command, the commit and its tree. An entry is
//! written only by [`record_run`], after the whole command exited 0 and the tree was clean and
//! committed both before and after it. An entry that cannot be read or does not name its own
//! command and tree is treated as absent: that costs a run, never a verdict. Deleting the store
//! makes every command run whole once.
//!
//! [`judged`] gives what a check on this checkout judges. A checkout that differs from main takes
//! its change from the merge base, whatever the record holds. A checkout equal to main takes what
//! differs from its nearest ancestor with an entry, runs nothing when its own tree has one, and runs
//! the whole workspace when no ancestor within [`SEARCH`] commits has one.

use std::{
    io::Write as _,
    path::{Path, PathBuf},
};

use crate::selection::{self, git, nul_paths};

/// The folder in Git's common directory that holds the store.
const STORE: &str = "thrum-pass-record";

/// How many ancestors a checkout equal to main searches for an entry. Main takes about 200
/// commits a day, so this reaches back about ten days.
pub(crate) const SEARCH: usize = 2000;

/// The command an entry is for, or `None` for a run that writes and reads no entry: `check-all`
/// (whose use of the record is WP40's), and a run narrowed by `--replay`.
pub(crate) fn command(all: bool, replay: Option<&str>) -> Option<&'static str> {
    (!all && replay.is_none()).then_some("check")
}

/// The store shared by every worktree of the repository at `dir`.
pub(crate) fn store(dir: &Path) -> Result<PathBuf, String> {
    let common = git(
        dir,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    let common = String::from_utf8_lossy(&common).trim().to_owned();
    if common.is_empty() {
        return Err("Git names no common directory".to_owned());
    }
    Ok(Path::new(&common).join(STORE))
}

/// One pass entry: `command` exited 0 on `commit`, whose tree is `tree`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) command: String,
    pub(crate) commit: String,
    pub(crate) tree: String,
    pub(crate) path: PathBuf,
}

fn object_id(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn command_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

fn entry_path(store: &Path, command: &str, tree: &str) -> PathBuf {
    store.join(command).join(format!("{tree}.json"))
}

/// The entry for `command` on `tree`, or `None` when there is none or it cannot be read, or it
/// names another command or tree than its place in the store.
pub(crate) fn read(store: &Path, command: &str, tree: &str) -> Option<Entry> {
    if !command_name(command) || !object_id(tree) {
        return None;
    }
    let path = entry_path(store, command, tree);
    let text = std::fs::read_to_string(&path).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let field = |name: &str| value.get(name)?.as_str().map(str::to_owned);
    let entry = Entry {
        command: field("command")?,
        commit: field("commit")?,
        tree: field("tree")?,
        path,
    };
    (entry.command == command && entry.tree == tree && object_id(&entry.commit)).then_some(entry)
}

/// The commit and tree of a clean committed checkout: no staged, unstaged or untracked path, and
/// no index entry that Git's status could hide (assumed unchanged, skip-worktree or a submodule).
/// `None` for any other checkout, or when Git cannot say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CleanTree {
    pub(crate) commit: String,
    pub(crate) tree: String,
}

impl CleanTree {
    pub(crate) fn read(dir: &Path) -> Option<Self> {
        let id = |spec: &str| {
            git(dir, &["rev-parse", "--verify", spec])
                .ok()
                .map(|out| String::from_utf8_lossy(&out).trim().to_owned())
                .filter(|id| object_id(id))
        };
        let commit = id("HEAD^{commit}")?;
        let tree = id("HEAD^{tree}")?;
        let status = git(
            dir,
            &[
                "-c",
                "core.fsmonitor=false",
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=all",
                "--ignore-submodules=none",
            ],
        )
        .ok()?;
        if !status.is_empty() {
            return None;
        }
        let index = git(dir, &["ls-files", "--cached", "--stage", "-v", "-z"]).ok()?;
        let plain = index
            .split(|byte| *byte == 0)
            .filter(|entry| !entry.is_empty())
            .all(|entry| entry.starts_with(b"H 100") || entry.starts_with(b"H 120000 "));
        // Re-read HEAD: a commit made while status ran would leave the tree unproved.
        (plain && id("HEAD^{commit}").as_deref() == Some(commit.as_str()))
            .then_some(Self { commit, tree })
    }
}

/// Writes the entry for `command` on `clean` atomically: a file renamed into place, so a run
/// stopped while writing leaves only a temporary file, which is never read as an entry.
fn write(store: &Path, command: &str, clean: &CleanTree) -> Result<PathBuf, String> {
    if !command_name(command) {
        return Err(format!("{command:?} is not a command name"));
    }
    let folder = store.join(command);
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let path = entry_path(store, command, &clean.tree);
    let text = serde_json::json!({
        "command": command,
        "commit": clean.commit,
        "tree": clean.tree,
    })
    .to_string();
    let temporary = folder.join(format!(".{}.{}.tmp", clean.tree, std::process::id()));
    let written = std::fs::File::create(&temporary)
        .and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&temporary, &path));
    if let Err(error) = written {
        drop(std::fs::remove_file(&temporary));
        return Err(error.to_string());
    }
    Ok(path)
}

/// A run of `command` under way: the checkout as it was before anything, the selection included,
/// read it. Only [`Recording::finish`] writes an entry.
pub(crate) struct Recording {
    command: &'static str,
    before: Option<CleanTree>,
}

impl Recording {
    /// Reads the checkout before the run, or `None` for a run that keeps no entry.
    pub(crate) fn start(dir: &Path, command: Option<&'static str>) -> Option<Self> {
        command.map(|command| Self {
            command,
            before: CleanTree::read(dir),
        })
    }

    /// Writes the pass entry only when `code` is 0 and the checkout was clean and committed, on
    /// the same commit, both at [`start`](Self::start) and now. A failure to write is reported and
    /// changes nothing about the run's own exit code.
    pub(crate) fn finish(self, dir: &Path, code: u8) {
        if code != 0 {
            return;
        }
        let command = self.command;
        let line = match self.before {
            None => format!(
                "pass record: no entry for `./dev {command}`, because the tree had uncommitted or untracked changes"
            ),
            Some(before) if CleanTree::read(dir).as_ref() != Some(&before) => format!(
                "pass record: no entry for `./dev {command}`, because the checkout changed while it ran"
            ),
            Some(before) => match store(dir).and_then(|store| write(&store, command, &before)) {
                Ok(path) => format!(
                    "pass record: `./dev {command}` passed on {} (tree {}); entry {}",
                    short(&before.commit),
                    short(&before.tree),
                    path.display()
                ),
                Err(error) => format!("pass record: the entry could not be written ({error})"),
            },
        };
        // A report that cannot be printed changes nothing about the run's verdict.
        drop(writeln!(std::io::stdout().lock(), "{line}"));
    }
}

/// Runs `run`, the whole of `command`, between [`Recording::start`] and [`Recording::finish`].
/// A run that failed, was unjudged (75) or returned an error leaves no entry, as does a run
/// stopped by a signal, which never returns here.
#[cfg(test)]
pub(crate) fn record_run<E>(
    dir: &Path,
    command: Option<&'static str>,
    run: impl FnOnce() -> Result<u8, E>,
) -> Result<u8, E> {
    let recording = Recording::start(dir, command);
    let code = run()?;
    if let Some(recording) = recording {
        recording.finish(dir, code);
    }
    Ok(code)
}

fn short(id: &str) -> &str {
    id.get(..12).unwrap_or(id)
}

/// What a check on a checkout judges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Judged {
    /// The checkout equals main and its own tree has an entry: nothing runs.
    Passed(Entry),
    /// The paths that differ from `from`, and where they came from in words.
    Change {
        from: String,
        whence: String,
        paths: Vec<String>,
    },
    /// The whole workspace, and why.
    Whole(String),
}

impl Judged {
    /// The line a check that runs nothing prints, naming the entry it relied on.
    pub(crate) fn passed_line(entry: &Entry) -> String {
        format!(
            "nothing to judge: this checkout equals {} and its tree {} passed `./dev {}` on {} (pass entry {})",
            selection::MAIN_BRANCH,
            short(&entry.tree),
            entry.command,
            short(&entry.commit),
            entry.path.display()
        )
    }
}

/// What `command` judges on the checkout at `dir`, measured against `main`: see the module notes.
pub(crate) fn judged(dir: &Path, main: &str, command: &str) -> Judged {
    let base = match selection::change(dir, main) {
        Ok(selection::Change::Differs { base, paths }) => {
            let whence = format!("differ from the merge base {} with {main}", short(&base));
            return Judged::Change {
                from: base,
                whence,
                paths,
            };
        }
        Ok(selection::Change::Equal { base }) => base,
        Err(why) => return Judged::Whole(why),
    };
    let store = match store(dir) {
        Ok(store) => store,
        Err(why) => {
            return Judged::Whole(format!(
                "this checkout equals {main} and the pass record cannot be found ({why})"
            ));
        }
    };
    let count = SEARCH.to_string();
    let Ok(log) = git(dir, &["log", "--format=%H %T", "-n", &count, &base, "--"]) else {
        return Judged::Whole(format!(
            "this checkout equals {main} and its history cannot be read"
        ));
    };
    let log = String::from_utf8_lossy(&log);
    for (position, line) in log.lines().enumerate() {
        let Some((commit, tree)) = line.split_once(' ') else {
            continue;
        };
        let Some(entry) = read(&store, command, tree) else {
            continue;
        };
        if position == 0 {
            return Judged::Passed(entry);
        }
        let paths = match changed_since(dir, commit) {
            Ok(paths) => paths,
            Err(why) => return Judged::Whole(why),
        };
        let whence = format!(
            "differ from {}, the nearest ancestor with a pass entry for `./dev {command}` ({position} commits back; entry {})",
            short(commit),
            entry.path.display()
        );
        return Judged::Change {
            from: commit.to_owned(),
            whence,
            paths,
        };
    }
    Judged::Whole(format!(
        "this checkout equals {main} and none of its last {SEARCH} commits has a pass entry for `./dev {command}`"
    ))
}

/// Every path that differs between the checkout and `commit`, untracked paths included.
fn changed_since(dir: &Path, commit: &str) -> Result<Vec<String>, String> {
    let mut paths: std::collections::BTreeSet<String> = nul_paths(&git(
        dir,
        &["diff", "--name-only", "--no-renames", "-z", commit, "--"],
    )?)
    .collect();
    paths.extend(nul_paths(&git(
        dir,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )?));
    Ok(paths.into_iter().collect())
}

#[cfg(test)]
mod tests;
