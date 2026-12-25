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
    doc_tests::{self, Examples},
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
    /// The packages whose examples the change can break.
    examples: BTreeSet<String>,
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
            examples: BTreeSet::new(),
            suites: suites::select_read(root, graph, &outside),
            // A chapter that the change takes away has no examples to compile.
            chapters: outside
                .iter()
                .filter(|path| root.join(path).is_file())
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

/// The packages with doc tests in which the change since `base` rewrites documentation or a public item.
/// An example breaks when either changes, and seldom when the inside of a function does.
fn examples(root: &Path, graph: &Graph, base: &str) -> Result<BTreeSet<String>, String> {
    let diff = selection::git(
        root,
        &["diff", "--unified=0", "--no-color", base, "--", "*.rs"],
    )?;
    let mut owners = BTreeSet::new();
    let mut owner = None;
    for line in String::from_utf8_lossy(&diff).lines() {
        if let Some(path) = line
            .strip_prefix("+++ b/")
            .or_else(|| line.strip_prefix("--- a/"))
        {
            owner = graph.owner(path).map(|package| package.name.clone());
        } else if line.starts_with(['+', '-'])
            && ["///", "//!", "pub "]
                .iter()
                .any(|said| line.contains(said))
        {
            owners.extend(owner.clone());
        }
    }
    Ok(doc_tests::packages(graph, Some(&owners)))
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
    scope.examples = examples(root, &graph, &base)?;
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
        if scope.examples.is_empty() {
            "doc tests"
        } else {
            "the doc tests behind a feature"
        },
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

/// Starts a step that uses what the tests build, once their build has the build folder.
fn beside<'scope>(
    threads: &'scope thread::Scope<'scope, '_>,
    record: &CheckRecord,
    name: &'static str,
    work: impl FnOnce() -> crate::TaskResult + Send + 'scope,
) -> thread::ScopedJoinHandle<'scope, (CheckRecord, Result<(), String>)> {
    let mut record = record.beside();
    threads.spawn(move || {
        thread::sleep(AFTER_THE_TESTS);
        let step = record.captured_step(name, |_| work());
        (record, step.map_err(|error| error.to_string()))
    })
}

/// Runs the tests of the scope's packages. Beside them, where they cost a run little time, run the
/// doc tests that the change can break, and Clippy on the code that the packages hide behind the
/// features of a line of `.config/long-tests.txt`, such as the SDK's `dev`.
fn tests(record: &mut CheckRecord, root: &Path, graph: &Graph, scope: &Scope) -> crate::TaskResult {
    let lint = check::feature_lint(root, Some(&scope.packages))?;
    let (mut ran, others) = thread::scope(|threads| {
        let mut others = Vec::new();
        if let Some(args) = &lint {
            let name = "Clippy with the feature lines' features";
            others.push(beside(threads, record, name, || {
                check::clippy(&args.iter().map(String::as_str).collect::<Vec<_>>())
            }));
        }
        if !scope.examples.is_empty() {
            others.push(beside(threads, record, "doc tests", || {
                doc_tests::run(root, graph, Some(&scope.examples), Examples::OfTheWorkspace)
            }));
        }
        let ran = record.step("tests", |record| {
            cpu_tests::run(record, root, graph, Some(&scope.packages), Depth::Quick)
        });
        let others: Vec<_> = others
            .into_iter()
            .map(thread::ScopedJoinHandle::join)
            .collect();
        (ran, others)
    });
    for other in others {
        let (beside, step) = other.map_err(|_| "a step beside the tests panicked")?;
        record.add(beside);
        ran = ran.and(step.map_err(Into::into));
    }
    ran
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
        .filter(|path| graph.owner(path).is_some() || selection::matches(path, "crates/sdk/"))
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
        tests(record, root, graph, scope)?;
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
