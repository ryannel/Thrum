//! `./dev quick`: is this edit right, in under a minute. It formats what changed, lints and tests
//! what the edit reaches with incremental compilation on, runs the guards that read a changed file,
//! and says what it left for `./dev check`.

use std::{
    collections::BTreeSet,
    error::Error,
    io::Write,
    path::Path,
    thread,
    time::{Duration, Instant},
};

use crate::{
    check::{self, CheckRecord},
    cpu_tests::{self, Depth},
    nextest::PoolWidth,
    python_cpu_only, script_suites,
    selection::{self, Change, Graph, MAIN_BRANCH, suites},
};

/// The change being worked on, in words, and its base and paths: what is not committed yet, or in a
/// clean checkout what the branch changed. `since` names another revision to compare with.
fn change(root: &Path, since: Option<&str>) -> Result<(String, String, Vec<String>), String> {
    let against = |main: &str| match selection::change(root, main)? {
        Change::Differs { base, paths } => Ok((base, paths)),
        Change::Equal { base } => Ok::<_, String>((base, Vec::new())),
    };
    if since.is_none() {
        let (base, paths) = against("HEAD")?;
        if !paths.is_empty() {
            return Ok(("are not committed yet".to_owned(), base, paths));
        }
    }
    let since = since.unwrap_or(MAIN_BRANCH);
    against(since).map(|(base, paths)| (format!("differ from {since}"), base, paths))
}

/// The workspace's edition, as `Cargo.toml` gives every package.
const EDITION: &str = "2024";

/// What a quick run does with a change.
struct Scope {
    packages: BTreeSet<String>,
    /// Suites under `scripts/` that read a changed file outside every package.
    suites: suites::Selection,
    chapters: Vec<String>,
    /// A path that reaches further than a quick run looks, and why.
    beyond: Option<String>,
}

impl Scope {
    fn new(root: &Path, graph: &Graph, paths: &[String]) -> Self {
        // A path with no rule selects no package here; ./dev check runs everything for it.
        // A test that reads a document is ./dev check's: its package may take minutes to build.
        let packages = paths
            .iter()
            .filter(|path| {
                graph.owner(path).is_some()
                    || Path::new(path).extension().is_none_or(|ext| ext != "md")
            })
            .filter_map(|path| cpu_tests::packages(graph, std::slice::from_ref(path)))
            .flatten()
            .collect();
        let outside: Vec<String> = paths
            .iter()
            .filter(|path| graph.owner(path).is_none())
            .cloned()
            .collect();
        Self {
            packages,
            suites: suites::select_read(root, graph, &outside),
            chapters: outside
                .iter()
                .filter_map(|path| path.strip_prefix("docs/sdk/")?.strip_suffix(".md"))
                .map(|chapter| format!("{chapter}.md"))
                .collect(),
            beyond: paths
                .iter()
                .find_map(|path| match selection::rule(graph, path) {
                    selection::Rule::Whole(why) => Some(why),
                    _ => None,
                }),
        }
    }
}

pub(crate) fn run(root: &Path, since: Option<&str>) -> Result<u8, Box<dyn Error>> {
    let started = Instant::now();
    crate::BUILD_INCREMENTALLY.store(true, std::sync::atomic::Ordering::Relaxed);
    let (whence, base, paths) = change(root, since)?;
    let existing: Vec<&str> = paths
        .iter()
        .map(String::as_str)
        .filter(|path| root.join(path).is_file())
        .collect();
    let graph = Graph::read()?;
    let mut scope = Scope::new(root, &graph, &paths);
    scope
        .packages
        .extend(crate::device_tests::unlisted(root, &base));
    writeln!(
        std::io::stdout().lock(),
        "{} paths {whence}; packages: {}",
        paths.len(),
        if scope.packages.is_empty() {
            "none".to_owned()
        } else {
            scope.packages.iter().cloned().collect::<Vec<_>>().join(" ")
        }
    )?;
    if paths.is_empty() {
        return Ok(0);
    }
    let mut record = CheckRecord::new(PoolWidth::One);
    let result = steps(&mut record, root, &graph, &scope, &paths, &existing);
    record.summary("./dev quick", started)?;
    let mut left = vec![
        "Clippy on the packages that depend on these",
        "Windows and wasm",
        "the tests of the feature lines",
        "doc tests",
        "the whole-repository guards",
    ];
    let mut later = "; for ./dev slow check-all: the tests of the packages that depend on these";
    if scope.packages.is_empty() {
        left = vec![
            "the tests that read these files",
            "the whole-repository guards",
        ];
        later = "";
    }
    let beyond = scope.beyond.map_or_else(String::new, |why| {
        format!(", and more than usual, because {why}")
    });
    let code = record.exit(result);
    writeln!(
        std::io::stdout().lock(),
        "left for ./dev check: {}{beyond}{later}",
        left.join(", ")
    )?;
    code
}

/// Long enough for the tests' build to be first at the build folder, which one Cargo uses at a time.
const AFTER_THE_TESTS: Duration = Duration::from_secs(3);

/// Runs `tests`, and Clippy on the code that `packages` hide behind the features of a line of
/// `.config/long-tests.txt`, such as the SDK's `dev`. It waits for the tests to be built and lints
/// while they run, so it costs a run little time.
fn lint_features_beside(
    record: &mut CheckRecord,
    root: &Path,
    packages: &BTreeSet<String>,
    tests: impl FnOnce(&mut CheckRecord) -> crate::TaskResult,
) -> crate::TaskResult {
    let Some(args) = check::feature_lint(root, Some(packages))? else {
        return tests(record);
    };
    let mut beside = record.beside();
    let (ran, linted) = thread::scope(|scope| {
        let lint = scope.spawn(|| {
            thread::sleep(AFTER_THE_TESTS);
            let step = beside.captured_step("Clippy with the feature lines' features", |_| {
                check::clippy(&args.iter().map(String::as_str).collect::<Vec<_>>())
            });
            step.map_err(|error| error.to_string())
        });
        (tests(record), lint.join())
    });
    record.add(beside);
    ran?;
    Ok(linted.map_err(|_| "the lint's thread panicked")??)
}

fn steps(
    record: &mut CheckRecord,
    root: &Path,
    graph: &Graph,
    scope: &Scope,
    paths: &[String],
    existing: &[&str],
) -> crate::TaskResult {
    let rust: Vec<&str> = existing
        .iter()
        .copied()
        .filter(|path| Path::new(path).extension().is_some_and(|ext| ext == "rs"))
        .filter(|path| graph.owner(path).is_some())
        .collect();
    if !rust.is_empty() {
        // The files alone: cargo fmt first reads the whole workspace's metadata.
        record.step("format", |_| {
            let mut args = vec!["--edition", EDITION];
            args.extend(&rust);
            crate::run("rustfmt", &args)
        })?;
    }
    record.step("guards on the changed files", |_| {
        let mut args = vec!["scripts/repo_check.py", "--only"];
        args.extend(paths.iter().map(String::as_str));
        python_cpu_only(&args)
    })?;
    if !scope.packages.is_empty() {
        check::require_nextest()?;
        record.step("Clippy", |_| {
            let mut args = cpu_tests::package_selection(&scope.packages)?;
            args.push("--all-targets".into());
            check::clippy(&args.iter().map(String::as_str).collect::<Vec<_>>())
        })?;
        lint_features_beside(record, root, &scope.packages, |record| {
            record.step("tests", |record| {
                cpu_tests::run(record, root, graph, Some(&scope.packages), Depth::Check)
            })
        })?;
    }
    if !matches!(&scope.suites, suites::Selection::Suites(names) if names.is_empty()) {
        record.step("script suites", |_| {
            script_suites::run(&scope.suites, false)
        })?;
    }
    if !scope.chapters.is_empty() {
        record.step("SDK chapters", |_| {
            let mut args = vec!["scripts/test_sdk_guides.py", "--compile"];
            for chapter in &scope.chapters {
                args.extend(["--page", chapter]);
            }
            python_cpu_only(&args)
        })?;
    }
    Ok(())
}
