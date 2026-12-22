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
//!
//! GATE-TIME WP40: the three main-branch commands, `./dev gpu-tests --workspace`, `./dev long-tests`
//! and `./dev check-all`, each keep entries of their own and judge what differs from their nearest
//! passing ancestor ([`since_pass`]), whatever main is. A run of one of them that exits neither 0 nor
//! 75 leaves the failure record: `thrum-failure-record/<command>/<commit>.json`, beside the store.
//! While one is in force, a run of that command on its commit or on any ancestor of it takes nothing
//! from the pass record. A pass of the command on the failing commit or a descendant of it drops it.
//! From GATE-TIME WP42 the record also holds what failed, and such a run takes only that: see
//! [`crate::retrace`].

use std::{
    io::Write as _,
    path::{Path, PathBuf},
};

use crate::selection::{self, git, nul_paths};

/// The folder in Git's common directory that holds the store.
const STORE: &str = "thrum-pass-record";

/// The folder in Git's common directory that holds the failure record (GATE-TIME WP40).
const FAILURES: &str = "thrum-failure-record";

/// How many ancestors a checkout equal to main searches for an entry. Main takes about 200
/// commits a day, so this reaches back about ten days.
pub(crate) const SEARCH: usize = 2000;

/// The command an entry is for, or `None` for a run that writes and reads no entry here:
/// `check-all`, which keeps its own through [`Recording::start_main`] (GATE-TIME WP40), and a run
/// narrowed by `--replay`.
pub(crate) fn command(all: bool, replay: Option<&str>) -> Option<&'static str> {
    (!all && replay.is_none()).then_some("check")
}

/// The store shared by every worktree of the repository at `dir`.
pub(crate) fn store(dir: &Path) -> Result<PathBuf, String> {
    let dot_git = dir.join(".git");
    if dot_git.is_dir()
        && !dot_git.join("commondir").exists()
        && let Ok(common) = dot_git.canonicalize()
    {
        return Ok(common.join(STORE));
    }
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

/// The failure record shared by every worktree of the repository at `dir`.
pub(crate) fn failure_store(dir: &Path) -> Result<PathBuf, String> {
    store(dir).map(|store| store.with_file_name(FAILURES))
}

/// How a command is typed, for the lines that name it.
pub(crate) fn shown(command: &str) -> &str {
    match command {
        "gpu-tests-workspace" => "gpu-tests --workspace",
        other => other,
    }
}

/// One pass entry: `command` exited 0 on `commit`, whose tree is `tree`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) command: String,
    pub(crate) commit: String,
    pub(crate) tree: String,
    pub(crate) path: PathBuf,
}

pub(crate) fn object_id(text: &str) -> bool {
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
        let status = git(
            dir,
            &[
                "-c",
                "core.fsmonitor=false",
                "status",
                "--porcelain=v2",
                "-z",
                "--branch",
                "--untracked-files=all",
                "--ignore-submodules=none",
            ],
        )
        .ok()?;
        let mut commit = None;
        for entry in status.split(|byte| *byte == 0).filter(|e| !e.is_empty()) {
            if let Some(rest) = entry.strip_prefix(b"# branch.oid ") {
                let id = String::from_utf8_lossy(rest).trim().to_owned();
                if object_id(&id) {
                    commit = Some(id);
                }
            } else if !entry.starts_with(b"# ") {
                return None;
            }
        }
        let commit = commit?;
        let index = git(dir, &["ls-files", "--cached", "--stage", "-v", "-z"]).ok()?;
        let plain = index
            .split(|byte| *byte == 0)
            .filter(|entry| !entry.is_empty())
            .all(|entry| entry.starts_with(b"H 100") || entry.starts_with(b"H 120000 "));
        if !plain {
            return None;
        }
        // Re-read HEAD and its tree: a commit made while status ran would leave the tree unproved.
        let rev_parse = git(dir, &["rev-parse", "HEAD^{commit}", "HEAD^{tree}"]).ok()?;
        let text = String::from_utf8_lossy(&rev_parse);
        let mut lines = text.lines().map(str::trim);
        let post_commit = lines.next().filter(|id| object_id(id))?;
        let tree = lines.next().filter(|id| object_id(id))?.to_owned();
        (post_commit == commit).then_some(Self { commit, tree })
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
    let written =
        std::fs::write(&temporary, text).and_then(|()| std::fs::rename(&temporary, &path));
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
    /// The commit a failure is recorded at, for the main-branch commands only (GATE-TIME WP40).
    failures: Option<String>,
}

impl Recording {
    /// Reads the checkout before the run, or `None` for a run that keeps no entry.
    pub(crate) fn start(dir: &Path, command: Option<&'static str>) -> Option<Self> {
        command.map(|command| Self {
            command,
            before: CleanTree::read(dir),
            failures: None,
        })
    }

    /// As [`start`](Self::start), for a main-branch command, whose run that exits 1 leaves the
    /// failure record at the commit checked out now.
    pub(crate) fn start_main(dir: &Path, command: &'static str) -> Self {
        let before = CleanTree::read(dir);
        let failures = before
            .as_ref()
            .map(|clean| clean.commit.clone())
            .or_else(|| head(dir));
        Self {
            command,
            before,
            failures,
        }
    }

    /// Writes the pass entry only when `code` is 0 and the checkout was clean and committed, on
    /// the same commit, both at [`start`](Self::start) and now. A failure to write is reported and
    /// changes nothing about the run's own exit code.
    pub(crate) fn finish(self, dir: &Path, code: u8) {
        self.finish_main(dir, code, &crate::retrace::Found::default());
    }

    /// As [`finish`](Self::finish), where a main-branch command's failure record also holds what
    /// `found` says failed and whether everything else ran (GATE-TIME WP42).
    pub(crate) fn finish_main(self, dir: &Path, code: u8, found: &crate::retrace::Found) {
        let command = self.command;
        if code == 75 {
            return;
        }
        if code != 0 {
            if let Some(commit) = &self.failures {
                let line = match failure_store(dir)
                    .and_then(|failures| write_failure(&failures, command, commit, found))
                {
                    Ok(path) => format!(
                        "failure record: `./dev {}` failed on {}; until it passes there or on a descendant, a run on that commit or an ancestor of it {} (record {})",
                        shown(command),
                        short(commit),
                        found.narrows(),
                        path.display()
                    ),
                    Err(error) => {
                        format!("failure record: the record could not be written ({error})")
                    }
                };
                drop(writeln!(std::io::stdout().lock(), "{line}"));
            }
            return;
        }
        let pass_store = store(dir);
        if self.failures.is_some()
            && let Some(before) = &self.before
            && let Ok(store) = &pass_store
        {
            clear_failures_in(
                dir,
                &store.with_file_name(FAILURES),
                command,
                &before.commit,
            );
        }
        let line = match self.before {
            None => format!(
                "pass record: no entry for `./dev {}`, because the tree had uncommitted or untracked changes",
                shown(command)
            ),
            Some(before) if CleanTree::read(dir).as_ref() != Some(&before) => format!(
                "pass record: no entry for `./dev {}`, because the checkout changed while it ran",
                shown(command)
            ),
            Some(before) => match pass_store.and_then(|store| {
                // An entry the tree already has is kept as it was (GATE-TIME WP40).
                read(&store, command, &before.tree)
                    .map_or_else(|| write(&store, command, &before), |entry| Ok(entry.path))
            }) {
                Ok(path) => format!(
                    "pass record: `./dev {}` passed on {} (tree {}); entry {}",
                    shown(command),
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

pub(crate) fn short(id: &str) -> &str {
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

/// What a main-branch command judges on the checkout at `dir` (GATE-TIME WP40): what differs
/// from its nearest ancestor with a pass entry for `command`, whatever main is. Nothing runs when
/// nothing differs from that ancestor. The whole command runs when a failure of `command` is
/// recorded at this commit or a descendant of it, or when no ancestor within [`SEARCH`] commits
/// has an entry.
pub(crate) fn since_pass(dir: &Path, command: &str) -> Judged {
    let shown = shown(command);
    let Some(head) = head(dir) else {
        return Judged::Whole("the checked-out commit cannot be read".to_owned());
    };
    let store = match store(dir) {
        Ok(store) => store,
        Err(why) => return Judged::Whole(format!("the pass record cannot be found ({why})")),
    };
    let failures_root = store.with_file_name(FAILURES);
    if let Some((failed, path)) = failure_in_force(dir, &failures_root, command, &head) {
        let which = if failed == head {
            "this commit".to_owned()
        } else {
            format!(
                "{}, a descendant of this commit {}",
                short(&failed),
                short(&head)
            )
        };
        return Judged::Whole(format!(
            "`./dev {shown}` failed on {which} (failure record {}), so this run takes nothing from the pass record",
            path.display()
        ));
    }
    let count = SEARCH.to_string();
    let Ok(log) = git(dir, &["log", "--format=%H %T", "-n", &count, &head, "--"]) else {
        return Judged::Whole("the checkout's history cannot be read".to_owned());
    };
    let log = String::from_utf8_lossy(&log);
    for (position, line) in log.lines().enumerate() {
        let Some((commit, tree)) = line.split_once(' ') else {
            continue;
        };
        let Some(entry) = read(&store, command, tree) else {
            continue;
        };
        let paths = match changed_since(dir, commit) {
            Ok(paths) => paths,
            Err(why) => return Judged::Whole(why),
        };
        if paths.is_empty() {
            return Judged::Passed(entry);
        }
        let whence = format!(
            "differ from {}, the nearest ancestor with a pass entry for `./dev {shown}` ({position} commits back; entry {})",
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
        "none of the checkout's last {SEARCH} commits has a pass entry for `./dev {shown}`"
    ))
}

/// The commit checked out, or `None` when Git cannot say.
pub(crate) fn head(dir: &Path) -> Option<String> {
    let dot_git = dir.join(".git");
    if dot_git.is_dir()
        && let Ok(raw) = std::fs::read_to_string(dot_git.join("HEAD"))
    {
        let raw = raw.trim();
        if object_id(raw) {
            return Some(raw.to_owned());
        }
        if let Some(reference) = raw.strip_prefix("ref:")
            && let Ok(target) = std::fs::read_to_string(dot_git.join(reference.trim()))
        {
            let target = target.trim();
            if object_id(target) {
                return Some(target.to_owned());
            }
        }
    }
    git(dir, &["rev-parse", "--verify", "HEAD^{commit}"])
        .ok()
        .map(|out| String::from_utf8_lossy(&out).trim().to_owned())
        .filter(|id| object_id(id))
}

/// Whether `ancestor` is `commit` or an ancestor of it; `None` when Git cannot say, as for a
/// commit this repository does not hold.
pub(crate) fn is_ancestor(dir: &Path, ancestor: &str, commit: &str) -> Option<bool> {
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["merge-base", "--is-ancestor", ancestor, commit])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .ok()?;
    match status.code() {
        Some(0) => Some(true),
        Some(1) => Some(false),
        _ => None,
    }
}

/// The failure records of `command`: each failing commit and its record's path.
pub(crate) fn failures(dir: &Path, command: &str) -> Vec<(String, PathBuf)> {
    let Ok(failures_root) = failure_store(dir) else {
        return Vec::new();
    };
    failures_in(&failures_root, command)
}

fn failures_in(failures_root: &Path, command: &str) -> Vec<(String, PathBuf)> {
    let folder = failures_root.join(command);
    let Ok(read) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<(String, PathBuf)> = read
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let commit = path
                .file_name()?
                .to_str()?
                .strip_suffix(".json")?
                .to_owned();
            object_id(&commit).then_some((commit, path))
        })
        .collect();
    found.sort();
    found
}

/// The failure record of `command` in force at `head`: one at `head` or at a descendant of it.
fn failure_in_force(
    dir: &Path,
    failures_root: &Path,
    command: &str,
    head: &str,
) -> Option<(String, PathBuf)> {
    failures_in(failures_root, command)
        .into_iter()
        .find(|(failed, _)| is_ancestor(dir, head, failed) == Some(true))
}

/// Records that `command` failed on `commit`, with what `found` says failed there and whether
/// everything else ran (GATE-TIME WP42), atomically.
fn write_failure(
    failures: &Path,
    command: &str,
    commit: &str,
    found: &crate::retrace::Found,
) -> Result<PathBuf, String> {
    if !command_name(command) || !object_id(commit) {
        return Err(format!("{command:?} on {commit:?} cannot be recorded"));
    }
    let folder = failures.join(command);
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let path = folder.join(format!("{commit}.json"));
    let mut text = serde_json::json!({ "command": command, "commit": commit });
    if let Some(failed) = found.failed() {
        text["failed"] = serde_json::json!(failed);
        text["whole"] = serde_json::json!(found.whole);
    }
    let text = text.to_string();
    let temporary = folder.join(format!(".{commit}.{}.tmp", std::process::id()));
    let written =
        std::fs::write(&temporary, text).and_then(|()| std::fs::rename(&temporary, &path));
    if let Err(error) = written {
        drop(std::fs::remove_file(&temporary));
        return Err(error.to_string());
    }
    Ok(path)
}

/// Drops the failure records of `command` that a pass on `commit` answers: those at `commit` or at
/// an ancestor of it. A record whose commit Git cannot place is kept.
pub(crate) fn clear_failures(dir: &Path, command: &str, commit: &str) {
    if let Ok(failures_root) = failure_store(dir) {
        clear_failures_in(dir, &failures_root, command, commit);
    }
}

fn clear_failures_in(dir: &Path, failures_root: &Path, command: &str, commit: &str) {
    for (failed, path) in failures_in(failures_root, command) {
        if is_ancestor(dir, &failed, commit) == Some(true) {
            drop(std::fs::remove_file(path));
        }
    }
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
