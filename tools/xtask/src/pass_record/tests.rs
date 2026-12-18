//! Scratch repositories for the pass record (GATE-TIME WP39.1). Every test name contains
//! `pass_record`, which is how the item's check finds them.

use super::{CleanTree, Judged, Recording, command, judged, read, store};
use crate::selection::{Graph, MAIN_BRANCH, Package, Selection, select};
use std::path::{Path, PathBuf};

/// Runs `run`, the whole of `command`, between [`Recording::start`] and [`Recording::finish`].
/// A run that failed, was unjudged (75) or returned an error leaves no entry, as does a run
/// stopped by a signal, which never returns here.
fn record_run<E>(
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

/// A scratch repository with `crates/a`, `crates/b` on `a`, and `crates/c`, whose `origin/main`
/// is its tip. Removed when dropped.
struct Scratch {
    root: PathBuf,
}

impl Scratch {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("xtask-pass-record-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        let repo = root.join("main");
        std::fs::create_dir_all(&repo).unwrap();
        let scratch = Self { root };
        Scratch::git(&repo, &["init", "--quiet", "--initial-branch=main"]);
        for (path, text) in [
            ("Cargo.toml", "[workspace]\n"),
            ("crates/a/src/lib.rs", "a"),
            ("crates/b/src/lib.rs", "b"),
            ("crates/c/src/lib.rs", "c"),
            ("docs/plans/M/PLAN.md", "plan"),
        ] {
            Scratch::write(&repo, path, text);
        }
        Scratch::commit(&repo, "start");
        scratch
    }

    fn repo(&self) -> PathBuf {
        self.root.join("main")
    }

    fn git(dir: &Path, args: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    fn write(dir: &Path, path: &str, text: &str) {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// Commits everything and moves `origin/main` to the new tip.
    fn commit(dir: &Path, message: &str) {
        Self::git(dir, &["add", "-A"]);
        Self::git(dir, &["commit", "--quiet", "--allow-empty", "-m", message]);
        Self::git(dir, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    }

    /// Changes `path` in one commit on main.
    fn land(&self, path: &str, text: &str) {
        let repo = self.repo();
        Self::write(&repo, path, text);
        Self::commit(&repo, path);
    }

    /// Runs a passing `./dev check` stand-in in `dir` through the record.
    fn pass(dir: &Path) {
        let code: Result<u8, String> = record_run(dir, command(false, None), || Ok(0));
        assert_eq!(code, Ok(0));
    }

    fn entries(&self) -> usize {
        let folder = store(&self.repo()).unwrap().join("check");
        std::fs::read_dir(folder).map_or(0, |dir| {
            dir.filter(|entry| {
                entry
                    .as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".json")
            })
            .count()
        })
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.root));
    }
}

fn graph() -> Graph {
    Graph {
        packages: vec![
            Package::simple("a", "crates/a", &[]),
            Package::simple("b", "crates/b", &["a"]),
            Package::simple("c", "crates/c", &[]),
        ],
    }
}

fn change(judged: Judged) -> (String, Vec<String>) {
    match judged {
        Judged::Change { whence, paths, .. } => (whence, paths),
        other => panic!("expected a change, got {other:?}"),
    }
}

fn packages(paths: &[String]) -> Vec<String> {
    match select(&graph(), paths) {
        Selection::Packages(chosen) => chosen.into_keys().collect(),
        Selection::Whole(why) => panic!("expected packages, got the whole workspace: {why}"),
    }
}

#[test]
fn pass_record_tip_with_its_own_entry_runs_nothing_and_names_the_entry() {
    let scratch = Scratch::new("tip");
    let repo = scratch.repo();
    Scratch::pass(&repo);
    let Judged::Passed(entry) = judged(&repo, MAIN_BRANCH, "check") else {
        panic!("the tip's own tree has an entry");
    };
    assert_eq!(
        entry.tree,
        Scratch::git(&repo, &["rev-parse", "HEAD^{tree}"])
    );
    assert_eq!(entry.commit, Scratch::git(&repo, &["rev-parse", "HEAD"]));
    let line = Judged::passed_line(&entry);
    assert!(line.contains("nothing to judge"), "{line}");
    assert!(line.contains(&entry.path.display().to_string()), "{line}");
    // The check and `./dev selection` both see the entry and select nothing.
    let entry_path = crate::selection::CheckSelection::for_checkout(&repo)
        .err()
        .unwrap()
        .path;
    assert_eq!(entry_path, entry.path);
}

#[test]
fn pass_record_plans_only_change_since_the_ancestor_runs_no_rust_test() {
    let scratch = Scratch::new("plans");
    let repo = scratch.repo();
    Scratch::pass(&repo);
    let ancestor = Scratch::git(&repo, &["rev-parse", "HEAD"]);
    scratch.land("docs/plans/M/PLAN.md", "plan two");
    scratch.land("docs/plans/M/DONE.json", "{}");
    let (whence, paths) = change(judged(&repo, MAIN_BRANCH, "check"));
    assert!(whence.contains(&ancestor[..12]), "{whence}");
    assert!(whence.contains("2 commits back"), "{whence}");
    assert_eq!(paths, ["docs/plans/M/DONE.json", "docs/plans/M/PLAN.md"]);
    assert_eq!(packages(&paths), Vec::<String>::new());
}

#[test]
fn pass_record_package_change_since_the_ancestor_selects_it_and_its_dependents() {
    let scratch = Scratch::new("package");
    let repo = scratch.repo();
    Scratch::pass(&repo);
    scratch.land("crates/a/src/lib.rs", "a two");
    scratch.land("docs/plans/M/PLAN.md", "plan two");
    let (_, paths) = change(judged(&repo, MAIN_BRANCH, "check"));
    assert_eq!(paths, ["crates/a/src/lib.rs", "docs/plans/M/PLAN.md"]);
    assert_eq!(packages(&paths), ["a", "b"]);
}

#[test]
fn pass_record_shared_input_since_the_ancestor_runs_the_whole_workspace() {
    let scratch = Scratch::new("shared");
    let repo = scratch.repo();
    Scratch::pass(&repo);
    scratch.land("Cargo.toml", "[workspace]\nmembers = []\n");
    scratch.land("docs/plans/M/PLAN.md", "plan two");
    let (_, paths) = change(judged(&repo, MAIN_BRANCH, "check"));
    assert!(
        matches!(select(&graph(), &paths), Selection::Whole(why) if why.contains("shared input"))
    );
}

#[test]
fn pass_record_without_an_entry_in_the_search_runs_the_whole_workspace_and_says_why() {
    let scratch = Scratch::new("none");
    let repo = scratch.repo();
    scratch.land("crates/c/src/lib.rs", "c two");
    let Judged::Whole(why) = judged(&repo, MAIN_BRANCH, "check") else {
        panic!("no ancestor has an entry");
    };
    assert!(why.contains("none of its last 2000 commits"), "{why}");
    assert!(why.contains("pass entry"), "{why}");
    // An entry for another command is not an entry for `check`.
    let clean = CleanTree::read(&repo).unwrap();
    super::write(&store(&repo).unwrap(), "check-all", &clean).unwrap();
    assert!(matches!(
        judged(&repo, MAIN_BRANCH, "check"),
        Judged::Whole(_)
    ));
    assert!(matches!(
        judged(&repo, MAIN_BRANCH, "check-all"),
        Judged::Passed(_)
    ));
}

#[test]
fn pass_record_keeps_no_entry_for_a_failed_stopped_unjudged_narrowed_or_dirty_run() {
    let scratch = Scratch::new("refused");
    let repo = scratch.repo();
    let check = command(false, None);
    // A failure, an unjudged run (75) and an error.
    assert_eq!(record_run::<String>(&repo, check, || Ok(1)), Ok(1));
    assert_eq!(record_run::<String>(&repo, check, || Ok(75)), Ok(75));
    assert!(record_run::<String>(&repo, check, || Err("failed".to_owned())).is_err());
    // A run stopped by a signal: its status has no exit code.
    let stopped = record_run::<String>(&repo, check, || {
        let status = std::process::Command::new("sh")
            .args(["-c", "kill -TERM $$"])
            .status()
            .unwrap();
        status
            .code()
            .and_then(|code| u8::try_from(code).ok())
            .ok_or_else(|| "stopped by a signal".to_owned())
    });
    assert_eq!(stopped, Err("stopped by a signal".to_owned()));
    // `check-all` and a narrowed `--replay` neither write nor read the record here.
    assert_eq!(command(true, None), None);
    assert_eq!(command(false, Some("test(x)")), None);
    assert_eq!(
        record_run::<String>(&repo, command(false, Some("test(x)")), || Ok(0)),
        Ok(0)
    );
    assert_eq!(
        record_run::<String>(&repo, command(true, None), || Ok(0)),
        Ok(0)
    );
    assert_eq!(scratch.entries(), 0);
    // An uncommitted edit, a staged file, an untracked file and an assumed-unchanged edit.
    Scratch::write(&repo, "crates/a/src/lib.rs", "edited");
    Scratch::pass(&repo);
    Scratch::git(&repo, &["checkout", "--", "crates/a/src/lib.rs"]);
    Scratch::write(&repo, "staged.rs", "s");
    Scratch::git(&repo, &["add", "staged.rs"]);
    Scratch::pass(&repo);
    Scratch::git(&repo, &["rm", "--quiet", "--cached", "staged.rs"]);
    Scratch::pass(&repo);
    std::fs::remove_file(repo.join("staged.rs")).unwrap();
    Scratch::git(
        &repo,
        &["update-index", "--assume-unchanged", "crates/a/src/lib.rs"],
    );
    Scratch::write(&repo, "crates/a/src/lib.rs", "hidden");
    Scratch::pass(&repo);
    Scratch::git(
        &repo,
        &[
            "update-index",
            "--no-assume-unchanged",
            "crates/a/src/lib.rs",
        ],
    );
    Scratch::git(&repo, &["checkout", "--", "crates/a/src/lib.rs"]);
    // A run during which the checkout changes, by an edit or a commit.
    let edited: Result<u8, String> = record_run(&repo, check, || {
        Scratch::write(&repo, "late.rs", "l");
        Ok(0)
    });
    assert_eq!(edited, Ok(0));
    std::fs::remove_file(repo.join("late.rs")).unwrap();
    let committed: Result<u8, String> = record_run(&repo, check, || {
        Scratch::git(&repo, &["commit", "--quiet", "--allow-empty", "-m", "late"]);
        Ok(0)
    });
    assert_eq!(committed, Ok(0));
    assert_eq!(scratch.entries(), 0);
    // A tree that had an untracked file when the run (and its selection) started and none at the end.
    Scratch::write(&repo, "early.rs", "e");
    let early: Result<u8, String> = record_run(&repo, check, || {
        std::fs::remove_file(repo.join("early.rs")).unwrap();
        Ok(0)
    });
    assert_eq!(early, Ok(0));
    assert_eq!(scratch.entries(), 0);
    // The clean committed tree, run whole, does write one.
    Scratch::pass(&repo);
    assert_eq!(scratch.entries(), 1);
}

#[test]
fn pass_record_entry_from_one_worktree_is_read_from_another_after_the_first_is_removed() {
    let scratch = Scratch::new("worktrees");
    let repo = scratch.repo();
    let first = scratch.root.join("first");
    let second = scratch.root.join("second");
    let first_text = first.to_string_lossy().into_owned();
    let second_text = second.to_string_lossy().into_owned();
    Scratch::git(
        &repo,
        &["worktree", "add", "--quiet", "--detach", &first_text],
    );
    Scratch::pass(&first);
    Scratch::git(
        &repo,
        &["worktree", "add", "--quiet", "--detach", &second_text],
    );
    assert!(matches!(
        judged(&second, MAIN_BRANCH, "check"),
        Judged::Passed(_)
    ));
    Scratch::git(&repo, &["worktree", "remove", &first_text]);
    assert!(!first.exists());
    assert!(matches!(
        judged(&second, MAIN_BRANCH, "check"),
        Judged::Passed(_)
    ));
    assert!(matches!(
        judged(&repo, MAIN_BRANCH, "check"),
        Judged::Passed(_)
    ));
}

#[test]
fn pass_record_entry_that_cannot_be_parsed_is_absent() {
    let scratch = Scratch::new("unreadable");
    let repo = scratch.repo();
    Scratch::pass(&repo);
    let ancestor = Scratch::git(&repo, &["rev-parse", "HEAD"]);
    scratch.land("crates/c/src/lib.rs", "c two");
    let store = store(&repo).unwrap();
    let tree = Scratch::git(&repo, &["rev-parse", "HEAD^{tree}"]);
    let path = store.join("check").join(format!("{tree}.json"));
    // Not JSON, a partial write, an entry naming another tree, and one naming another command:
    // each is absent, so the nearest readable ancestor answers.
    for text in [
        "not json".to_owned(),
        "{\"command\":\"check\",\"comm".to_owned(),
        format!(
            "{{\"command\":\"check\",\"commit\":\"{ancestor}\",\"tree\":\"{}\"}}",
            "0".repeat(40)
        ),
        format!("{{\"command\":\"check-all\",\"commit\":\"{ancestor}\",\"tree\":\"{tree}\"}}"),
    ] {
        std::fs::write(&path, &text).unwrap();
        assert_eq!(read(&store, "check", &tree), None, "{text}");
        let (whence, paths) = change(judged(&repo, MAIN_BRANCH, "check"));
        assert!(whence.contains(&ancestor[..12]), "{text}: {whence}");
        assert_eq!(paths, ["crates/c/src/lib.rs"]);
    }
    // A temporary file left by a stopped write is never an entry.
    std::fs::remove_file(&path).unwrap();
    std::fs::write(store.join("check").join(format!(".{tree}.1.tmp")), "{}").unwrap();
    assert_eq!(read(&store, "check", &tree), None);
}

#[test]
fn pass_record_checkout_that_differs_from_main_takes_its_change_from_the_merge_base() {
    let scratch = Scratch::new("differs");
    let repo = scratch.repo();
    let base = Scratch::git(&repo, &["rev-parse", "HEAD"]);
    Scratch::git(&repo, &["checkout", "--quiet", "-b", "work"]);
    Scratch::write(&repo, "crates/c/src/lib.rs", "c two");
    Scratch::git(&repo, &["add", "-A"]);
    Scratch::git(&repo, &["commit", "--quiet", "-m", "branch"]);
    // The branch tip's own tree passes, and main's tip has an entry too: neither matters.
    Scratch::pass(&repo);
    assert_eq!(scratch.entries(), 1);
    let (whence, paths) = change(judged(&repo, MAIN_BRANCH, "check"));
    assert!(whence.contains("merge base"), "{whence}");
    assert!(whence.contains(&base[..12]), "{whence}");
    assert_eq!(paths, ["crates/c/src/lib.rs"]);
    // An uncommitted edit on a checkout of main differs from main too.
    Scratch::git(&repo, &["checkout", "--quiet", "main"]);
    Scratch::pass(&repo);
    Scratch::write(&repo, "crates/a/src/lib.rs", "edited");
    let (whence, paths) = change(judged(&repo, MAIN_BRANCH, "check"));
    assert!(whence.contains("merge base"), "{whence}");
    assert_eq!(paths, ["crates/a/src/lib.rs"]);
}
