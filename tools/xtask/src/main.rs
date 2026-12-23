//! Small host-only contributor command runner.

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    error::Error,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

mod check_schedule;
// platform-only tests: the stand-in C/C++ toolchain is the Mac's, for cross-checks run from macOS
#[cfg(target_os = "macos")]
mod cross_target;
mod device_tests;
mod gpu_slot;
mod harness;
mod load_verdict;
mod long_build;
mod merge_build_overlap;
// platform-only tests: verify Darwin file lease inheritance and process lifecycle for Mac merge checks.
#[cfg(target_os = "macos")]
mod merge_capacity;
mod merge_retry;
mod nextest;
mod pass_record;
mod retrace;
mod scoped;
mod selection;
mod since_pass;
mod touched_builds;

use nextest::{
    PoolWidth, Rerun, RerunLimit, SLOW_TEST_SECONDS, TestTime, first_pass_times, junit_times,
    passes_after_reruns, rerun_filter, rerun_lines, reruns, run_nextest, serial_args,
};

type TaskResult = Result<(), Box<dyn Error>>;

/// Ordinary `./dev check` and `THRUM_MERGE_VERIFY=1 ./dev check` default to the CPU-only
/// partition (GATE-TIME WP32). `./dev gpu-tests` covers device cases on main and before review.
const CPU_ONLY_CHECK_DEFAULT: bool = true;

/// Keep xtask's own manifest and package identity out of nested Cargo.
/// The ring build script tracks these inputs. A leaked path invalidates a
/// transferred cache, and a leaked name or version rebuilds the network
/// stack and its consumers when switching between Cargo and `./dev`.
pub(crate) fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    command
        .env_remove("CARGO_MANIFEST_DIR")
        .env_remove("CARGO_MANIFEST_PATH")
        .env_remove("CARGO_PKG_NAME")
        .env_remove("CARGO_PKG_VERSION")
        .env_remove("CARGO_PKG_VERSION_MAJOR")
        .env_remove("CARGO_PKG_VERSION_MINOR")
        .env_remove("CARGO_PKG_VERSION_PATCH")
        .env_remove("CARGO_PKG_VERSION_PRE");
    command
}

/// Cargo, through [`command`].
pub(crate) fn cargo_command() -> Command {
    command(env!("CARGO"))
}

fn run(program: &str, args: &[&str]) -> TaskResult {
    let status = command(program).args(args).status()?;
    if !status.success() {
        return Err(format!("{program} {} failed ({status})", args.join(" ")).into());
    }
    Ok(())
}

fn run_cpu_only(program: &str, args: &[&str]) -> TaskResult {
    let status = command(program)
        .args(args)
        .env_remove("THRUM_REQUIRE_GPU")
        .env("THRUM_FORBID_GPU", "1")
        .status()?;
    if !status.success() {
        return Err(format!("{program} {} failed ({status})", args.join(" ")).into());
    }
    Ok(())
}

fn cargo(args: &[&str]) -> TaskResult {
    run(env!("CARGO"), args)
}

fn cargo_cpu_only(args: &[&str]) -> TaskResult {
    run_cpu_only(env!("CARGO"), args)
}

fn python_executable() -> String {
    env::var("THRUM_PYTHON").unwrap_or_else(|_| "python3".into())
}

fn python(args: &[&str]) -> TaskResult {
    run(&python_executable(), args)
}

fn python_cpu_only(args: &[&str]) -> TaskResult {
    run_cpu_only(&python_executable(), args)
}

/// Script suites that `./dev check` leaves out, each with the reason. Every other
/// `scripts/test_*.py`, and every `scripts/test_*.mjs` where node is installed, runs.
/// Each is named by its stem, without `.py`, so the shape rule `script-caller` does
/// not take an exclusion for a caller of the suite or of the script it tests.
const EXCLUDED_SCRIPT_SUITES: &[(&str, &str)] = &[
    (
        "test_mac_m2_presented",
        "fails at DEAD-TOOLS M1's starting commit 7e30ba7e4 with six errors, each a missing \
         traced-window record of its 11 November capture; its script is \
         PLATFORM-RUNTIME-MAC's, and the cleanup review found it dead (P1-02, P2-04, L5-03)",
    ),
    (
        "test_mac_m3_commission",
        "tests a PLATFORM-RUNTIME-MAC qualification script the cleanup review found dead \
         (P1-02, P2-04, L5-03), left for a second DEAD-TOOLS landing",
    ),
    (
        "test_qualify_macos_display",
        "tests a PLATFORM-RUNTIME-MAC qualification script the cleanup review found dead \
         (P1-02, P2-04, L5-03), left for a second DEAD-TOOLS landing",
    ),
];

const GAME_RULES_SUITE: &str = "test_game_rules.py";

fn python_suite(name: &str) -> TaskResult {
    // Discovery includes cases after a `__main__` guard and suites without one.
    python_cpu_only(&["-m", "unittest", "discover", "-s", "scripts", "-p", name])
}

/// The suites the check can dispatch, in filename order, including the dedicated game-rules lane.
struct ScriptSuites {
    runnable: Vec<String>,
    excluded: Vec<(String, &'static str)>,
}

impl ScriptSuites {
    fn discover(root: &Path) -> Result<Self, Box<dyn Error>> {
        let mut suites = Vec::new();
        for entry in std::fs::read_dir(root.join("scripts"))? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let extension = Path::new(&name).extension().and_then(|e| e.to_str());
            if name.starts_with("test_")
                && matches!(extension, Some("py" | "mjs"))
                && entry.path().is_file()
            {
                suites.push(name);
            }
        }
        Self::classify(suites)
    }

    fn classify(mut suites: Vec<String>) -> Result<Self, Box<dyn Error>> {
        suites.sort();
        let mut excluded = Vec::new();
        for (stem, reason) in EXCLUDED_SCRIPT_SUITES {
            let Some(index) = suites.iter().position(|name| {
                Path::new(name).file_stem().and_then(|name| name.to_str()) == Some(*stem)
            }) else {
                return Err(format!(
                    "excluded script suite {stem} no longer exists; drop its exclusion"
                )
                .into());
            };
            excluded.push((suites.remove(index), *reason));
        }
        Ok(Self {
            runnable: suites,
            excluded,
        })
    }

    fn report_exclusions(&self, out: &mut impl Write) -> std::io::Result<()> {
        for (name, reason) in &self.excluded {
            writeln!(out, "script suite {name} excluded: {reason}")?;
        }
        Ok(())
    }
}

const REPO_CHECK_SUITE: &str = "test_repo_check.py";
const REPO_CHECK_EMBEDDED_SUITES: &[&str] = &["test_shape_rules.py", "test_shape_ratchet.py"];

/// Returns the script suites to dispatch in one pass. When `test_repo_check.py` runs, its
/// `load_tests` hook already runs `test_shape_rules.py` and `test_shape_ratchet.py`, so neither is
/// invoked a second time in the same pass (GATE-TIME WP48).
fn selected_script_suites(
    runnable: &[String],
    chosen: &selection::suites::Selection,
) -> Vec<String> {
    let repo_check_selected =
        runnable.iter().any(|name| name == REPO_CHECK_SUITE) && chosen.includes(REPO_CHECK_SUITE);
    runnable
        .iter()
        .filter(|name| {
            name.as_str() != GAME_RULES_SUITE
                && chosen.includes(name)
                && !(repo_check_selected && REPO_CHECK_EMBEDDED_SUITES.contains(&name.as_str()))
        })
        .cloned()
        .collect()
}

/// Runs the selected suites that share the guards' lane.
fn script_suites(chosen: &selection::suites::Selection, all: bool) -> TaskResult {
    let suites = ScriptSuites::discover(Path::new("."))?;
    suites.report_exclusions(&mut std::io::stdout().lock())?;
    let node = Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success());
    for name in selected_script_suites(&suites.runnable, chosen) {
        // Process-loss and isolated-checkout drills exercise the scheduler
        // and cache. The reference guard itself always precedes a merge.
        if !all && selection::suites::main_only(&name) {
            writeln!(
                std::io::stdout().lock(),
                "script suite {name} runs on main in workspace-tests"
            )?;
            continue;
        }
        let path = format!("scripts/{name}");
        if Path::new(&name).extension().is_some_and(|ext| ext == "py") {
            announce_suite(&name)?;
            if !all && name == "test_background_launch.py" {
                // All scripts may acquire a lease. Keep the site inventory,
                // policy and handoff regression on merge. The hourly job also
                // drives the synthetic display host through process failures.
                writeln!(
                    std::io::stdout().lock(),
                    "display lease policy, callers and handoff here. Full host drills run on main in workspace-tests"
                )?;
                python_cpu_only(&[
                    "-m",
                    "unittest",
                    "discover",
                    "-s",
                    "scripts",
                    "-p",
                    &name,
                    "-k",
                    "LeaseCallerTests",
                    "-k",
                    "VirtualDisplayPolicyTests",
                    "-k",
                    "test_host_connection_stays_open_until_the_helper_accepts_the_grant",
                ])?;
            } else {
                python_suite(&name)?;
            }
        } else if node {
            announce_suite(&name)?;
            run_cpu_only("node", &["--test", &path])?;
        } else {
            writeln!(
                std::io::stdout().lock(),
                "script suite {name} skipped: node is not installed"
            )?;
        }
    }
    Ok(())
}

fn announce_suite(name: &str) -> TaskResult {
    writeln!(std::io::stdout().lock(), "==> script suite: {name}")?;
    Ok(())
}

struct WebLint {
    packages: &'static [&'static str],
    targets: &'static str,
    features: Option<&'static str>,
}

// Separate invocations keep Cargo from unifying features across these configurations.
const WEB_LINT: &[WebLint] = &[
    WebLint {
        packages: &["thrum-engine"],
        targets: "--lib",
        features: None,
    },
    WebLint {
        packages: &["thrum-engine"],
        targets: "--lib",
        features: Some("multiplayer,dev"),
    },
    WebLint {
        packages: &["thrum-audio"],
        targets: "--lib",
        features: Some("mix-module"),
    },
    WebLint {
        packages: &["thrum-transport", "link-proof"],
        targets: "--lib",
        features: Some("thrum-transport/browser"),
    },
    WebLint {
        packages: &["v1-game", "thrum-app"],
        targets: "--lib",
        features: None,
    },
    // The development page also supports material hook reload.
    WebLint {
        packages: &["v1-game", "thrum-app"],
        targets: "--lib",
        features: Some("dev-material"),
    },
    WebLint {
        packages: &["thrum-starter", "thrum-app"],
        targets: "--all-targets",
        features: None,
    },
];

#[cfg(target_os = "macos")]
fn check_windows() -> TaskResult {
    cross_target::check_windows()
}

#[cfg(not(target_os = "macos"))]
fn check_windows() -> TaskResult {
    Err("the Windows type-check runs on macOS; this host compiles the workspace off Apple".into())
}

fn check_web() -> TaskResult {
    for lint in WEB_LINT {
        let mut args = vec![
            "clippy",
            "--locked",
            "--offline",
            lint.targets,
            "--target",
            "wasm32-unknown-unknown",
        ];
        for package in lint.packages {
            args.extend(["--package", package]);
        }
        if let Some(features) = lint.features {
            args.extend(["--features", features]);
        }
        args.extend(["--", "-D", "warnings"]);
        cargo(&args)?;
    }
    Ok(())
}

fn scene_package(folder: &str) -> Result<(String, String), Box<dyn Error>> {
    let output = Command::new(env::var("THRUM_PYTHON").unwrap_or_else(|_| "python3".into()))
        .args(["scripts/scene_package.py", folder])
        .stderr(std::process::Stdio::inherit())
        .output()?;
    if !output.status.success() {
        return Err(
            format!("{folder} is not a runnable scene package; the reason is above").into(),
        );
    }
    let line = String::from_utf8(output.stdout)?;
    let (package, binary) = line
        .trim_end()
        .split_once('\t')
        .ok_or("scripts/scene_package.py printed no package and binary")?;
    Ok((package.to_owned(), binary.to_owned()))
}

/// Build a scene package and the cooker, cook the scene's `assets/` into a store under the
/// build directory, keep G5's watcher cooking edits while the scene's window is open, and stop
/// the watcher when the window closes or the scene fails. The scene gets `THRUM_ASSET_STORE`
/// and, unless already set, `THRUM_PARAMS` for `<folder>/<folder name>.params.json` and
/// `THRUM_MATERIAL` for `<folder>/material.wgsl` when they exist; the window reloads both on
/// `L`. `THRUM_SCENE_ASSETS` cooks another source folder, such as a copy to experiment on.
fn scene(root: &Path, folder: &str) -> TaskResult {
    if !cfg!(target_os = "macos") {
        return Err("scene windows run on macOS only".into());
    }
    let folder = folder.trim_end_matches('/');
    let directory = root.join(folder);
    let (package, binary) = scene_package(folder)?;
    // `./dev` has already added a new scene package to Cargo.lock.
    cargo(&[
        "build",
        "--locked",
        "--offline",
        "--release",
        "--package",
        &package,
        "--bin",
        &binary,
        "--package",
        "thrum-cook",
        "--bins",
    ])?;
    let target = env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
    let release = target.join("release");
    let cook = release.join("thrum-cook");
    let source =
        env::var_os("THRUM_SCENE_ASSETS").map_or_else(|| directory.join("assets"), PathBuf::from);
    if !source.is_dir() {
        return Err(format!(
            "{} does not exist; put the scene's glTF meshes and PNG textures there",
            source.display()
        )
        .into());
    }
    let store = target.join("scenes").join(&package).join("store");
    let status = Command::new(&cook)
        .arg("cook")
        .arg(&source)
        .arg(&store)
        .status()?;
    if !status.success() {
        return Err(format!(
            "cooking {} into {} failed ({status}); fix the asset the cooker names and rerun ./dev scene {folder}",
            source.display(),
            store.display()
        )
        .into());
    }
    let mut run = Command::new(release.join(&binary));
    run.env("THRUM_ASSET_STORE", &store);
    let name = Path::new(folder).file_name().unwrap_or_default();
    let params = directory.join(format!("{}.params.json", name.to_string_lossy()));
    if env::var_os("THRUM_PARAMS").is_none() && params.is_file() {
        run.env("THRUM_PARAMS", params);
    }
    let material = directory.join("material.wgsl");
    if env::var_os("THRUM_MATERIAL").is_none() && material.is_file() {
        run.env("THRUM_MATERIAL", material);
    }
    let mut watcher = Command::new(&cook)
        .arg("watch")
        .arg(&source)
        .arg(&store)
        .spawn()?;
    let ran = run.status();
    // Stop the watcher however the scene ended.
    let stopped = watcher.kill().and_then(|()| watcher.wait());
    let ran = ran?;
    stopped.map_err(|error| format!("stopping thrum-cook watch: {error}"))?;
    if !ran.success() {
        return Err(format!("{package} failed ({ran}); its message is above").into());
    }
    Ok(())
}

/// One test binary of the main-tier list: `<package> <test binary> <build>`.
#[derive(Clone)]
struct LongTestBinary {
    package: String,
    binary: String,
    release: bool,
}

/// One feature line of the main-tier list: `<package> features=<feature>[,...] [<test binary>...]`.
/// With no binary named it covers every test binary of the package; `lib` names the library's tests.
#[derive(Clone)]
struct FeatureTests {
    package: String,
    features: Vec<String>,
    binaries: Vec<String>,
}

/// The main-tier list, `.config/long-tests.txt`.
struct MainTierList {
    long: Vec<LongTestBinary>,
    features: Vec<FeatureTests>,
    /// `<package> <test binary>` of each not-run line: it runs in no tier until its owner fixes it.
    not_run: Vec<String>,
}

impl MainTierList {
    /// Every package the list runs a case of: its long-test binaries' and its feature lines'.
    fn packages(&self) -> BTreeSet<String> {
        self.long
            .iter()
            .map(|binary| binary.package.clone())
            .chain(self.features.iter().map(|line| line.package.clone()))
            .collect()
    }
}

fn main_tier_list(text: &str) -> Result<MainTierList, String> {
    let mut list = MainTierList {
        long: Vec::new(),
        features: Vec::new(),
        not_run: Vec::new(),
    };
    for (index, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        // A binary that failed when it was listed; `./dev check-docs` checks the line's shape.
        if let [package, "not-run", binary, ..] = fields.as_slice() {
            list.not_run.push(format!("{package} {binary}"));
            continue;
        }
        if let [package, features, binaries @ ..] = fields.as_slice()
            && let Some(features) = features.strip_prefix("features=")
        {
            list.features.push(FeatureTests {
                package: (*package).into(),
                features: features
                    .split(',')
                    .filter(|feature| !feature.is_empty())
                    .map(Into::into)
                    .collect(),
                binaries: binaries.iter().map(|&binary| binary.into()).collect(),
            });
            continue;
        }
        let release = match fields.as_slice() {
            [_, _, "release"] => true,
            [_, _, "debug"] => false,
            _ => {
                return Err(format!(
                    ".config/long-tests.txt:{}: expected `<package> <test binary> release|debug` \
                     or `<package> features=<feature>[,...] [<test binary>...]`",
                    index + 1
                ));
            }
        };
        list.long.push(LongTestBinary {
            package: fields[0].into(),
            binary: fields[1].into(),
            release,
        });
    }
    Ok(list)
}

fn read_main_tier_list() -> Result<MainTierList, Box<dyn Error>> {
    Ok(main_tier_list(&std::fs::read_to_string(
        ".config/long-tests.txt",
    )?)?)
}

/// Builds and lints every target of each package the list's feature lines name, with all their
/// features on at once, under the workspace's lints. One invocation, so the dependency graph is
/// resolved once and an unchanged crate's build is reused from the last run.
fn lint_feature_tests() -> TaskResult {
    let list = read_main_tier_list()?;
    let mut args: Vec<String> = ["clippy", "--locked", "--offline", "--all-targets"]
        .map(Into::into)
        .into();
    let mut features = Vec::new();
    for entry in &list.features {
        if !args.contains(&entry.package) {
            args.extend(["--package".into(), entry.package.clone()]);
        }
        // With several packages selected, a feature is named through its package.
        features.extend(entry.features.iter().map(|feature| {
            if feature.contains('/') {
                feature.clone()
            } else {
                format!("{}/{feature}", entry.package)
            }
        }));
    }
    if features.is_empty() {
        return Ok(());
    }
    args.extend(["--features".into(), features.join(",")]);
    args.extend(["--", "-D", "warnings"].map(Into::into));
    cargo(&args.iter().map(String::as_str).collect::<Vec<_>>())
}

fn main_tier_cargo() -> Command {
    let mut command = cargo_command();
    // The main tier exercises Rayon's default pool at the machine's width (GATE-TIME WP35).
    PoolWidth::Machine.apply(&mut command);
    command
        .env_remove("THRUM_FORBID_GPU")
        .env("THRUM_REQUIRE_GPU", "1")
        .env("CARGO_INCREMENTAL", "0")
        // Release keeps overflow checks; debug assertions stay off, as the flythroughs
        // choose their length by them.
        .env("CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS", "true");
    command
}

fn feature_test_command(entry: &FeatureTests) -> Command {
    let mut command = main_tier_cargo();
    command
        .args([
            "nextest",
            "run",
            "--locked",
            "--offline",
            "--profile",
            "main-tier",
            "--ignore-default-filter",
            "--no-tests=fail",
        ])
        .args(entry.targets());
    command
}

/// Runs the main tier: the ignored tests of every long-test binary on the list, each binary once,
/// then the non-ignored device tests behind each feature line, in separate processes in a debug build.
/// A GPU is required: without one the command is unjudged (exit 75). Any failed line fails the
/// command after the other lines have run. A feature-line case its time limit stopped runs once
/// more, alone, after every line; stopped again on a busy Mac it leaves the command unjudged
/// (GATE-TIME WP37). The ignored long tests have no limit and are not run again. Everything is
/// built first; run as the main-branch check, each binary or line with a device case then holds a
/// GPU slot of its own (GATE-TIME WP41).
fn long_tests(
    root: &Path,
    plan: &retrace::Plan,
    found: &mut retrace::Found,
) -> Result<u8, Box<dyn Error>> {
    let open = || gpu_slot::Slot::from_env(root, true);
    let decision = match plan {
        // GATE-TIME WP42: a failure record narrows the run to what failed.
        retrace::Plan::Retrace(narrowed) => {
            let only = retrace::LongOnly::new(&narrowed.items);
            return gpu_slot::decided(
                "long-tests",
                "only the recorded long-test binaries, cases and feature lines",
                since_pass::Decision::Everything("a failure record narrows this run".to_owned()),
                open,
                |slot| long_tests_with(slot, Some(&only), &mut retrace::Found::default()),
            );
        }
        retrace::Plan::Whole => since_pass::whole_decision(since_pass::MainCommand::LongTests),
        // GATE-TIME WP40: nothing new to judge since the nearest passing ancestor ends here.
        retrace::Plan::Decide => {
            let judged = since_pass::judged(root, since_pass::MainCommand::LongTests);
            since_pass::device_decision(
                since_pass::MainCommand::LongTests,
                &judged,
                selection::Graph::read,
                || {
                    read_main_tier_list()
                        .map(|list| list.packages())
                        .map_err(|error| error.to_string())
                },
            )
        }
    };
    // GATE-TIME WP41: as the main-branch check it takes its own GPU slot for each device line.
    gpu_slot::decided(
        "long-tests",
        "every listed binary and feature line",
        decision,
        open,
        |slot| long_tests_with(slot, None, found),
    )
}

/// `./dev long-tests` once it runs, with its GPU slot: everything, or only what `only` names.
#[expect(
    clippy::print_stderr,
    reason = "the main-branch check's log names each binary listed as not run"
)]
fn long_tests_with(
    slot: &mut gpu_slot::Slot,
    only: Option<&retrace::LongOnly>,
    found: &mut retrace::Found,
) -> Result<u8, Box<dyn Error>> {
    require_nextest()?;
    let mut list = read_main_tier_list()?;
    let inventory = device_tests::Inventory::read(Path::new("."))?;
    if let Some(only) = only {
        let (narrowed, absent) = only.list(&list, &inventory);
        retrace::say_absent(&absent);
        if narrowed.long.is_empty() && narrowed.features.is_empty() {
            writeln!(
                std::io::stdout().lock(),
                "retrace: no recorded binary, case or feature line exists at this commit; exit 0, nothing built"
            )?;
            return Ok(0);
        }
        list = narrowed;
    }
    if let Some(code) =
        device_tests::unavailable_device_exit("long-tests", device_tests::check_device_available())
    {
        return Ok(code);
    }
    let junit = Path::new(NEXTEST_STORE).join("main-tier").join("junit.xml");
    let run = long_build::run_lines(
        &list,
        &inventory,
        slot,
        only,
        &mut CargoLongSteps {
            list: &list,
            junit: &junit,
        },
    )?;
    if let Some(items) = run.items.clone() {
        found.set(items, run.whole);
    }
    for binary in &list.not_run {
        eprintln!(
            "not run: {binary}, listed as not run in .config/long-tests.txt with its failure"
        );
    }
    let mut out = std::io::stdout().lock();
    for line in &run.lines {
        writeln!(out, "{line}")?;
    }
    for why in &run.unjudged {
        writeln!(out, "long-tests unjudged: {why}")?;
    }
    if !run.failed.is_empty() {
        return Err(format!("long tests failed: {}", run.failed.join(", ")).into());
    }
    Ok(run.exit_code())
}

/// The steps of `./dev long-tests` with Cargo and cargo-nextest.
struct CargoLongSteps<'a> {
    list: &'a MainTierList,
    junit: &'a Path,
}

impl long_build::LongSteps for CargoLongSteps<'_> {
    fn build(
        &mut self,
        list: &MainTierList,
        inventory: &device_tests::Inventory,
        failed: &mut Vec<String>,
    ) -> TaskResult {
        long_build::prepare(list, inventory, failed)
    }

    fn binary(
        &mut self,
        entry: &LongTestBinary,
        cases: Option<&[String]>,
        watch: &gpu_slot::Watch<'_>,
    ) -> Result<Option<String>, Box<dyn Error>> {
        let label = match cases {
            Some(cases) => format!("{} {} {}", entry.package, entry.binary, cases.join(" ")),
            None => format!("{} {}", entry.package, entry.binary),
        };
        let mut command = main_tier_cargo();
        command.args(long_build::long_test_args(entry));
        command.args(["--", "--ignored"]);
        if let Some(cases) = cases {
            command.arg("--exact").args(cases);
        }
        command.stdout(std::process::Stdio::piped());
        let mut child = gpu_slot::spawn_group(&mut command)?;
        // The test output passes through, and its counts show that each named case ran.
        let output = child.stdout.take().ok_or("no test output")?;
        let counts = std::thread::spawn(move || long_build::relay_counts(output));
        let ended = watch.wait(&mut child)?;
        let ran = counts.join().map_err(|_| "test output reader panicked")?;
        Ok(match ended {
            Ok(status) => long_build::binary_verdict(&label, status.success(), cases, ran),
            Err(why) => {
                writeln!(std::io::stdout().lock(), "long-tests: {label}: {why}")?;
                None
            }
        })
    }

    fn feature(
        &mut self,
        index: usize,
        entry: &FeatureTests,
        cases: &[device_tests::TestCase],
        watch: &gpu_slot::Watch<'_>,
    ) -> Result<Vec<load_verdict::Stopped>, String> {
        match std::fs::remove_file(self.junit) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err(error.to_string());
            }
            _ => {}
        }
        let mut command = feature_test_command(entry);
        command.args(device_tests::nextest_filter_args(cases));
        let code = gpu_slot::spawn_group(&mut command)
            .and_then(|mut child| watch.wait(&mut child))
            .map_err(|error| error.to_string())?
            .map(|status| status.code());
        let report = std::fs::read_to_string(self.junit).ok();
        feature_line(index, code, report.as_deref(), cases)
    }

    fn judge(
        &mut self,
        failed: &[String],
        stopped: Vec<load_verdict::Stopped>,
    ) -> Result<long_build::Judged, Box<dyn Error>> {
        let list = self.list;
        let mut rerun = load_verdict::NextestRerun {
            junit: self.junit.to_path_buf(),
            command: |case: &load_verdict::Stopped| {
                let mut command = feature_test_command(&list.features[case.run]);
                command.args([
                    "-E",
                    &load_verdict::exact_filter(&case.name),
                    "--test-threads",
                    "1",
                ]);
                Ok(command)
            },
        };
        judge_long_tests(
            failed,
            stopped,
            &mut rerun,
            &mut load_verdict::MacProbe::new(),
        )
    }
}

/// The `main-tier` profile's limit in `.config/nextest.toml`, which the retry keeps.
const MAIN_TIER_LIMIT: f64 = 120.0;

/// One feature line's first pass, from its exit code and JUnit report: the cases its time limit
/// stopped, or a failure when any case failed another way or the line failed with none stopped.
fn feature_line(
    run: usize,
    code: Result<Option<i32>, String>,
    report: Option<&str>,
    expected: &[device_tests::TestCase],
) -> Result<Vec<load_verdict::Stopped>, String> {
    let code = code?;
    let failure = || {
        code.map_or_else(
            || "stopped by a signal".to_owned(),
            |code| format!("exit {code}"),
        )
    };
    if !matches!(code, Some(0 | 100)) {
        return Err(failure());
    }
    let xml = report.ok_or_else(|| format!("{}, no JUnit report", failure()))?;
    let result = device_tests::reconcile_junit("feature", expected, xml);
    if code == Some(0) && result.all_passed() {
        return Ok(Vec::new());
    }
    if code != Some(100)
        || result.timed_out == 0
        || result.failed != 0
        || result.missing != 0
        || result.skipped != 0
        || !result.unexpected.is_empty()
    {
        return Err(format!(
            "{}: {} failed, {} missing, {} skipped, {} stopped, unexpected {:?}",
            failure(),
            result.failed,
            result.missing,
            result.skipped,
            result.timed_out,
            result.unexpected
        ));
    }
    Ok(result
        .verdicts
        .into_iter()
        .filter(|case| case.outcome == device_tests::CaseOutcome::Timeout)
        .map(|case| load_verdict::Stopped {
            name: case.case.full_name(),
            first: case.seconds.expect("observed timeout has a duration"),
            run,
        })
        .collect())
}

/// The long-test command's verdict: `failed` lines fail it, and each stopped feature-line case
/// runs once more alone, after every line, under the main tier's limit.
fn judge_long_tests(
    failed: &[String],
    stopped: Vec<load_verdict::Stopped>,
    rerun: &mut impl load_verdict::Rerun,
    probe: &mut impl load_verdict::Probe,
) -> Result<long_build::Judged, Box<dyn Error>> {
    let retried = load_verdict::retry_stopped(stopped, MAIN_TIER_LIMIT, rerun, probe)?;
    let not_passed = retried
        .iter()
        .filter(|case| case.verdict() != load_verdict::Verdict::Pass)
        .map(|case| case.stopped.run)
        .collect();
    Ok((
        load_verdict::judge(!failed.is_empty(), &retried),
        load_verdict::lines("long-tests feature lines", &retried),
        not_passed,
    ))
}

/// The oldest cargo-nextest the test tiers accept; `.config/nextest.toml` names the same.
const NEXTEST_MIN: (u64, u64, u64) = (0, 9, 150);

/// Fails before any step when cargo-nextest is missing or older than [`NEXTEST_MIN`].
fn require_nextest() -> TaskResult {
    let (major, minor, patch) = NEXTEST_MIN;
    let install = format!(
        "./dev check and ./dev long-tests require cargo-nextest {major}.{minor}.{patch} or newer; \
         install it with `cargo install --locked cargo-nextest`"
    );
    let found = cargo_command()
        .args(["nextest", "--version"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| nextest_version(&String::from_utf8_lossy(&output.stdout)));
    match found {
        Some(version) if version >= NEXTEST_MIN => Ok(()),
        Some((a, b, c)) => Err(format!("{install} (found {a}.{b}.{c})").into()),
        None => Err(format!("{install} (it is not installed)").into()),
    }
}

/// The version in `cargo-nextest 0.9.150 (d225b1daf 2026-10-26)`.
fn nextest_version(text: &str) -> Option<(u64, u64, u64)> {
    let version = text
        .lines()
        .next()?
        .strip_prefix("cargo-nextest ")?
        .split_whitespace()
        .next()?;
    let mut parts = version.split('-').next()?.split('.').map(str::parse::<u64>);
    Some((
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    ))
}

/// What `./dev check` has done so far: each step's wall time, and each test's time.
#[derive(Default)]
struct CheckRecord {
    steps: Vec<(String, std::time::Duration, bool)>,
    tests: Vec<TestTime>,
    requirements: TestRequirements,
    /// Each test the limit stopped and its second run alone.
    reruns: Vec<Rerun>,
    rerun_limit: RerunLimit,
    admit_first_pass: bool,
    test_build_release: Option<std::sync::mpsc::Sender<()>>,
    /// The steps of `./dev check` in the order its schedule dispatched them.
    dispatched: Vec<check_schedule::Step>,
    /// When the check started, before the cargo-nextest version check.
    started: Option<std::time::Instant>,
    /// `./dev check-all`'s stopped cases after their retry alone, with the load measured in each
    /// (GATE-TIME WP37).
    retried: Vec<load_verdict::Retried>,
}

impl CheckRecord {
    fn step(&mut self, name: &str, work: impl FnOnce(&mut Self) -> TaskResult) -> TaskResult {
        writeln!(std::io::stdout().lock(), "==> {name}")?;
        let start = std::time::Instant::now();
        let result = work(self);
        self.steps
            .push((name.to_owned(), start.elapsed(), result.is_ok()));
        result
    }

    /// Runs cargo-nextest with `args` after `cargo nextest run`, then reads its JUnit report.
    /// `probe` marks the draw-probe pass, whose tests are counted apart from the workspace's. A test
    /// the limit stopped is run once more after the others, alone, with the same build and the
    /// command's serial limit. The pass fails unless each such test passes then.
    fn nextest(&mut self, store: &Path, probe: bool, args: &[&str]) -> TaskResult {
        let (ran, xml) = run_nextest(store, self.first_profile(), args, false, self.pool_width())?;
        let times = first_pass_times(&xml, self.admit_first_pass)?;
        self.finish_nextest(store, probe, args, ran, times)
    }

    /// The record of `./dev check` (`all` false) or `./dev check-all` (`all` true). A merge's check
    /// admits its first pass when the merge verification supplies a capacity directory.
    fn for_command(all: bool, mac: bool, capacity: bool) -> Self {
        Self {
            admit_first_pass: !all && mac && capacity,
            rerun_limit: if all {
                RerunLimit::Workspace
            } else {
                RerunLimit::merge(mac)
            },
            ..Self::default()
        }
    }

    fn first_profile(&self) -> &'static str {
        if self.admit_first_pass {
            "merge-first"
        } else {
            "default"
        }
    }

    /// The admitted profile supplies the weights and covers the queue wait. The supervisor uses
    /// the same execution limits as the unadmitted retry.
    fn retry_profile(&self) -> &'static str {
        if self.admit_first_pass {
            self.first_profile()
        } else {
            self.rerun_limit.profile()
        }
    }

    /// One thread wide for `./dev check` on both passes; `./dev check-all` keeps the machine's.
    fn pool_width(&self) -> PoolWidth {
        match self.rerun_limit {
            RerunLimit::Workspace => PoolWidth::Machine,
            RerunLimit::Merge | RerunLimit::ProcessorTimeMerge => PoolWidth::One,
        }
    }

    fn finish_nextest(
        &mut self,
        store: &Path,
        probe: bool,
        args: &[&str],
        ran: TaskResult,
        times: Vec<TestTime>,
    ) -> TaskResult {
        if matches!(self.rerun_limit, RerunLimit::Workspace) {
            let profile = self.rerun_limit.profile();
            let mut rerun = load_verdict::NextestRerun {
                junit: store.join(profile).join("junit.xml"),
                command: |case: &load_verdict::Stopped| {
                    let filter = load_verdict::exact_filter(&case.name);
                    let alone = serial_args(args, &filter);
                    Ok(nextest::nextest_command(
                        store,
                        profile,
                        &alone,
                        false,
                        PoolWidth::Machine,
                    )?)
                },
            };
            return self.finish_workspace(
                probe,
                ran,
                times,
                &mut rerun,
                &mut load_verdict::MacProbe::new(),
            );
        }
        let width = self.pool_width();
        self.finish_nextest_with(
            store,
            probe,
            args,
            ran,
            times,
            |store, profile, args, admitted| run_nextest(store, profile, args, admitted, width),
        )
    }

    fn finish_nextest_with(
        &mut self,
        store: &Path,
        probe: bool,
        args: &[&str],
        ran: TaskResult,
        mut times: Vec<TestTime>,
        run_serial: impl FnOnce(&Path, &str, &[&str], bool) -> nextest::NextestResult,
    ) -> TaskResult {
        for test in &mut times {
            test.probe = probe;
        }
        let stopped: Vec<&TestTime> = times.iter().filter(|test| test.timed_out).collect();
        let mut again = Vec::new();
        let mut retry_result = Ok(());
        if !stopped.is_empty() {
            {
                let mut out = std::io::stdout().lock();
                for test in &stopped {
                    writeln!(
                        out,
                        "test stopped at {SLOW_TEST_SECONDS} s side by side: {}; it runs once more, alone, \
                         after the others",
                        test.name
                    )?;
                }
            }
            // The same build and arguments, with only the stopped tests selected, one at a time.
            let filter = rerun_filter(&stopped);
            let alone = serial_args(args, &filter);
            let serial_start = std::time::Instant::now();
            let retry_profile = self.retry_profile();
            let alone_times = match run_serial(store, retry_profile, &alone, self.admit_first_pass)
            {
                Ok((ran, xml)) => {
                    let times = junit_times(&xml);
                    retry_result = ran.and_then(|()| {
                        if times.len() == stopped.len() {
                            Ok(())
                        } else {
                            Err(format!(
                                "serial pass reported {} cases for {} timeouts",
                                times.len(),
                                stopped.len()
                            )
                            .into())
                        }
                    });
                    times
                }
                Err(error) => {
                    retry_result = Err(error);
                    Vec::new()
                }
            };
            again = reruns(&stopped, &alone_times, self.rerun_limit);
            let mut out = std::io::stdout().lock();
            writeln!(
                out,
                "serial retry wall time: {:.3} s",
                serial_start.elapsed().as_secs_f64()
            )?;
            for rerun in again.iter().filter(|rerun| !rerun.passed) {
                writeln!(
                    out,
                    "test stopped: {} ran for over {SLOW_TEST_SECONDS} s side by side and failed \
                     its serial retry. A test in a merge's check takes about ten \
                     seconds or less alone: make it fast, or mark it #[ignore = \"long: <reason>\"] and \
                     list its binary in .config/long-tests.txt (ORCHESTRATE.md, Test tiers)",
                    rerun.name
                )?;
            }
        }
        let passed = if stopped.is_empty() {
            ran.is_ok()
        } else {
            passes_after_reruns(&times, &again, retry_result.is_ok())
        };
        let failed_alone: Vec<String> = again
            .iter()
            .filter(|rerun| !rerun.passed)
            .map(|rerun| rerun.name.clone())
            .collect();
        self.tests.extend(times);
        self.reruns.extend(again);
        if passed {
            Ok(())
        } else if let Err(error) = retry_result {
            Err(format!(
                "{} (and {} test(s) stopped at {SLOW_TEST_SECONDS} s failed again alone: {})",
                error,
                failed_alone.len(),
                failed_alone.join(", ")
            )
            .into())
        } else {
            ran.and(Err(
                "cargo-nextest reported a stopped test without a passing serial result".into(),
            ))
        }
    }

    /// `./dev check-all`'s verdict on one pass of cargo-nextest (GATE-TIME WP37). Each case stopped
    /// side by side runs once more, alone, after the others, under the thirty-second limit, while
    /// the Mac's load is measured. A pass alone passes it; a case stopped again on a busy Mac is
    /// recorded as unjudged and leaves the step passing, so the command exits 75 only when nothing
    /// else failed. A case stopped again on a quiet Mac, an assertion or a runner error fails it.
    fn finish_workspace(
        &mut self,
        probe_pass: bool,
        ran: TaskResult,
        mut times: Vec<TestTime>,
        rerun: &mut impl load_verdict::Rerun,
        probe: &mut impl load_verdict::Probe,
    ) -> TaskResult {
        for test in &mut times {
            test.probe = probe_pass;
        }
        let stopped: Vec<load_verdict::Stopped> = times
            .iter()
            .filter(|test| test.timed_out)
            .map(|test| load_verdict::Stopped {
                name: test.name.clone(),
                first: test.seconds,
                run: usize::from(probe_pass),
            })
            .collect();
        let failed: Vec<&str> = times
            .iter()
            .filter(|test| test.failed && !test.timed_out)
            .map(|test| test.name.as_str())
            .collect();
        let other_failure = !failed.is_empty() || (ran.is_err() && stopped.is_empty());
        {
            let mut out = std::io::stdout().lock();
            for test in &stopped {
                writeln!(
                    out,
                    "test stopped at {SLOW_TEST_SECONDS} s side by side: {}; it runs once more, alone, \
                     after the others",
                    test.name
                )?;
            }
        }
        let retried =
            load_verdict::retry_stopped(stopped, self.rerun_limit.seconds(), rerun, probe)?;
        let verdict = load_verdict::judge(other_failure, &retried);
        self.tests.extend(times);
        self.retried.extend(retried);
        match verdict {
            load_verdict::Verdict::Pass | load_verdict::Verdict::Unjudged => Ok(()),
            load_verdict::Verdict::Fail => ran.and(Err("a stopped test did not pass alone".into())),
        }
    }

    /// Cases stopped twice on a busy Mac, which leave a check that nothing else failed unjudged.
    fn unjudged(&self) -> Vec<&load_verdict::Retried> {
        self.retried
            .iter()
            .filter(|case| case.verdict() == load_verdict::Verdict::Unjudged)
            .collect()
    }

    /// The command's exit: a failed step fails it; otherwise a case stopped twice on a busy Mac
    /// leaves it unjudged (75), naming each case and its measured load (GATE-TIME WP37).
    fn exit(&self, result: TaskResult) -> Result<u8, Box<dyn Error>> {
        result?;
        let unjudged = self.unjudged();
        if unjudged.is_empty() {
            return Ok(0);
        }
        let mut err = std::io::stderr().lock();
        for case in unjudged {
            let load = case.load.map_or(f64::NAN, |load| load.runnable);
            writeln!(
                err,
                "unjudged: {} was stopped again alone while the Mac was busy ({load:.1} runnable threads \
                 outside the retry on {} processors)",
                case.stopped.name,
                case.load.map_or(0, |load| load.processors)
            )?;
        }
        Ok(device_tests::EXIT_UNJUDGED)
    }

    /// The closing summary, printed whether the check passed or failed.
    fn summary(&mut self) -> TaskResult {
        let mut out = std::io::stdout().lock();
        writeln!(out, "\n./dev check step times (wall):")?;
        for (name, elapsed, passed) in &self.steps {
            let mark = if *passed || name.ends_with(check_schedule::STOPPED) {
                ""
            } else {
                "  FAILED"
            };
            writeln!(out, "  {:>8.1} s  {name}{mark}", elapsed.as_secs_f64())?;
        }
        if let Some(started) = self.started {
            writeln!(
                out,
                "  {:>8.1} s  total, the whole check from its cargo-nextest version check",
                started.elapsed().as_secs_f64()
            )?;
        }
        self.tests.sort_by(|a, b| b.seconds.total_cmp(&a.seconds));
        let label = |test: &TestTime| {
            if test.probe {
                format!("{} (draw-probe pass)", test.name)
            } else {
                test.name.clone()
            }
        };
        if !self.tests.is_empty() {
            writeln!(out, "ten slowest tests:")?;
            for test in self.tests.iter().take(10) {
                writeln!(out, "  {:>8.1} s  {}", test.seconds, label(test))?;
            }
            let workspace = self.tests.iter().filter(|test| !test.probe).count();
            let slow: Vec<&TestTime> = self
                .tests
                .iter()
                .filter(|test| test.seconds > SLOW_TEST_SECONDS)
                .collect();
            writeln!(
                out,
                "{} of the workspace pass's {workspace} tests and {} of the draw-probe pass's {} ran for \
                 over {SLOW_TEST_SECONDS} s, the merge tier's bound for one test, at which one is stopped \
                 unless .config/nextest.toml exempts it by name:",
                slow.iter().filter(|test| !test.probe).count(),
                slow.iter().filter(|test| test.probe).count(),
                self.tests.len() - workspace,
            )?;
            for test in slow {
                writeln!(out, "  {:>8.1} s  {}", test.seconds, label(test))?;
            }
        }
        if matches!(self.rerun_limit, RerunLimit::Workspace) {
            if !self.tests.is_empty() {
                for line in load_verdict::lines("check-all", &self.retried) {
                    writeln!(out, "{line}")?;
                }
            }
        } else if !self.tests.is_empty() {
            for line in rerun_lines(&self.reruns) {
                writeln!(out, "{line}")?;
            }
        }
        for line in summed_times(&self.tests, &self.requirements) {
            writeln!(out, "{line}")?;
        }
        Ok(())
    }
}

/// Exact Nextest case identities, split by the two builds the check reports.
#[derive(Default)]
struct TestRequirements {
    workspace: BTreeMap<String, bool>,
    draw_probe: BTreeMap<String, bool>,
}

impl TestRequirements {
    fn from_inventory(text: &str) -> Self {
        let mut result = Self::default();
        for row in text.lines().filter(|row| !row.starts_with('#')) {
            let fields = row.split('\t').collect::<Vec<_>>();
            let [binary, name, requirement, variants, _] = fields.as_slice() else {
                continue;
            };
            for variant in variants.split(", ") {
                let map = match variant {
                    v if v == "workspace" || v.starts_with("feature:") => &mut result.workspace,
                    "draw-probe" => &mut result.draw_probe,
                    _ => continue,
                };
                map.insert(format!("{binary} {name}"), *requirement == "device");
            }
        }
        result
    }

    fn device(&self, test: &TestTime) -> Option<bool> {
        let map = if test.probe {
            &self.draw_probe
        } else {
            &self.workspace
        };
        map.get(&test.name).copied()
    }
}

/// The two closing lines on the tests' time: every test and the device subset.
/// Reports only. The repository guard validates the inventory separately.
fn summed_times(tests: &[TestTime], requirements: &TestRequirements) -> [String; 2] {
    let (mut all, mut gpu_seconds, mut gpu, mut unknown) = (0.0, 0.0, 0, 0);
    for test in tests {
        all += test.seconds;
        match requirements.device(test) {
            Some(true) => {
                gpu += 1;
                gpu_seconds += test.seconds;
            }
            Some(false) => {}
            None => unknown += 1,
        }
    }
    let share = if all > 0.0 {
        100.0 * gpu_seconds / all
    } else {
        0.0
    };
    [
        format!(
            "tests' summed time: {all:.1} s over the {} tests cargo-nextest ran in this check, each \
             test's own time added up; doc tests are not counted (a report, never a gate)",
            tests.len()
        ),
        format!(
            "GPU tests' summed time: {gpu_seconds:.1} s over {gpu} tests, {share:.0}% of the summed time; \
             workspace device-test inventory, {unknown} unclassified results"
        ),
    ]
}

/// cargo-nextest's store, relative to the workspace root, as `[store] dir` in `.config/nextest.toml`
/// names it. Named there because cargo-nextest otherwise picks its own place whatever
/// `CARGO_TARGET_DIR` says, and the check reads its JUnit report from here.
const NEXTEST_STORE: &str = "target/nextest";

/// The second cooked-asset build runs the cases that assert on the draw probe.
const DRAW_PROBE_TESTS: &str = ".config/draw-probe-tests.txt";

/// `./dev check`: run the required steps and report the time of each step that ran and the
/// slowest tests. With `all`, as `./dev check-all`, every test binary of the
/// workspace runs. A known merge change runs fast CPU cases in the owning packages and declared readers.
fn check(root: &Path, all: bool, replay: Option<&str>, whole: bool) -> Result<u8, Box<dyn Error>> {
    if all && replay.is_none() {
        return since_pass::recorded(
            root,
            since_pass::MainCommand::CheckAll,
            whole,
            |plan, found| check_all(root, plan, found),
        );
    }
    // GATE-TIME WP39: only a whole, plain `./dev check` reads or writes the pass record. The
    // checkout is read before the selection, so the entry names the tree the selection judged.
    let command = pass_record::command(all, replay);
    let recording = pass_record::Recording::start(root, command);
    let chosen = match command {
        Some(_) => match selection::CheckSelection::for_checkout(root) {
            Ok(chosen) => Some(chosen),
            Err(entry) => {
                writeln!(
                    std::io::stdout().lock(),
                    "{}",
                    pass_record::Judged::passed_line(&entry)
                )?;
                return Ok(0);
            }
        },
        None => None,
    };
    let code = run_check(
        root,
        all,
        replay,
        chosen,
        Scope::Selected,
        &mut retrace::Found::default(),
    )?;
    if let Some(recording) = recording {
        recording.finish(root, code);
    }
    Ok(code)
}

/// `./dev check-all` on main (GATE-TIME WP40): nothing when nothing new is to be judged since its
/// nearest passing ancestor, the steps `./dev check` runs plus the touched guards' controls for a
/// change that reaches no Rust, and everything otherwise. A run a failure record narrows takes
/// only the recorded steps and cases (GATE-TIME WP42); `--whole` takes everything.
fn check_all(
    root: &Path,
    plan: &retrace::Plan,
    found: &mut retrace::Found,
) -> Result<u8, Box<dyn Error>> {
    let decision = match plan {
        retrace::Plan::Retrace(narrowed) => {
            let inventory = device_tests::Inventory::read(root)?;
            let only = retrace::CheckOnly::new(&narrowed.items, &inventory);
            retrace::say_absent(&only.absent);
            if only.steps.is_empty() {
                writeln!(
                    std::io::stdout().lock(),
                    "retrace: no recorded step or case exists at this commit; exit 0, nothing run"
                )?;
                return Ok(0);
            }
            writeln!(
                std::io::stdout().lock(),
                "check-all: only the recorded steps ({}){}, because a failure record narrows this run",
                only.steps.iter().cloned().collect::<Vec<_>>().join(", "),
                only.tests.as_ref().map_or(String::new(), |cases| format!(
                    ", the workspace tests step taking only its {} recorded case(s)",
                    cases.len()
                ))
            )?;
            // A narrowed run's own failures are not recorded: the record stays as it was.
            return run_check(
                root,
                true,
                None,
                None,
                Scope::Retrace(&only),
                &mut retrace::Found::default(),
            );
        }
        retrace::Plan::Whole => since_pass::whole_decision(since_pass::MainCommand::CheckAll),
        retrace::Plan::Decide => {
            let judged = since_pass::judged(root, since_pass::MainCommand::CheckAll);
            since_pass::check_all_decision(root, &judged, selection::Graph::read, |paths| {
                selection::suites::script_closures(
                    root,
                    paths,
                    &selection::CheckSelection::script_roots(),
                )
                .map_err(|error| error.to_string())
            })
        }
    };
    match decision {
        since_pass::Decision::Nothing(line) => {
            writeln!(std::io::stdout().lock(), "{line}")?;
            Ok(0)
        }
        since_pass::Decision::Narrowed(chosen) => {
            writeln!(
                std::io::stdout().lock(),
                "check-all: the change since the nearest passing ancestor reaches no package and no \
                 shared input, so this run takes the steps `./dev check` runs for it, the touched \
                 guards' controls, and no Rust test"
            )?;
            run_check(root, false, None, Some(*chosen), Scope::SincePass, found)
        }
        since_pass::Decision::Everything(why) => {
            writeln!(
                std::io::stdout().lock(),
                "check-all: every test and every step, because {why}"
            )?;
            run_check(root, true, None, None, Scope::Selected, found)
        }
    }
}

/// Which steps a run of the check takes beyond its selection.
#[derive(Clone, Copy)]
enum Scope<'a> {
    /// The steps its selection runs: `./dev check`, or the whole `./dev check-all`.
    Selected,
    /// `./dev check-all` narrowed since its nearest passing ancestor (GATE-TIME WP40).
    SincePass,
    /// `./dev check-all` narrowed by a failure record to what failed (GATE-TIME WP42).
    Retrace(&'a retrace::CheckOnly),
}

/// The steps of `./dev check`, on `chosen` when the caller has already selected for the checkout.
fn run_check(
    root: &Path,
    all: bool,
    replay: Option<&str>,
    mut checkout: Option<selection::CheckSelection>,
    scope: Scope<'_>,
    found: &mut retrace::Found,
) -> Result<u8, Box<dyn Error>> {
    let narrowed = matches!(scope, Scope::SincePass);
    let only = match scope {
        Scope::Retrace(only) => Some(only),
        Scope::Selected | Scope::SincePass => None,
    };
    let started = std::time::Instant::now();
    require_nextest()?;
    let store = root.join(NEXTEST_STORE);
    let mut record = CheckRecord {
        started: Some(started),
        requirements: TestRequirements::from_inventory(&std::fs::read_to_string(
            root.join(".config/device-tests.tsv"),
        )?),
        ..CheckRecord::for_command(
            all,
            cfg!(target_os = "macos"),
            env::var_os("THRUM_MERGE_CAPACITY_DIR").is_some(),
        )
    };
    if let Some(filter) = replay {
        let result = record.step("tests, side by side", |record| {
            workspace_tests(record, &store, Some(filter), "--no-tests=fail")
        });
        record.summary()?;
        return record.exit(result);
    }
    let mut chosen = None;
    let inventory = device_tests::Inventory::read(root)?;
    let cpu_only = all || CPU_ONLY_CHECK_DEFAULT;
    let mut cpu_cases: Vec<device_tests::TestCase> = Vec::new();
    let mut expected = Vec::new();
    let result = record
        .step("selection", |_| {
            let selection = if all {
                let count = inventory.workspace_cases(false, None).len();
                selection::CheckSelection::whole(format!(
                    "`./dev check-all` runs the complementary CPU workspace partition ({count} CPU \
                     cases) and every script suite, whatever changed; `./dev gpu-tests --workspace` \
                     covers the displaced device cases"
                ))
            } else if let Some(selection) = checkout.take() {
                selection
            } else {
                selection::CheckSelection::for_checkout(root).unwrap_or_else(|entry| {
                    selection::CheckSelection::whole(format!(
                        "the checkout's tree has the pass entry {} but no selection was made \
                         before the run",
                        entry.path.display()
                    ))
                })
            };
            cpu_cases = match &selection.direct {
                Some(names) => inventory.workspace_cases(false, Some(names)),
                None => select_cpu_cases(&inventory, &selection.rust),
            };
            if !all {
                scoped::retain_fast(&mut cpu_cases)?;
            }
            if let Some(cases) = only.and_then(|only| only.tests.as_ref()) {
                cpu_cases.clone_from(cases);
            }
            let mut out = std::io::stdout().lock();
            for line in &selection.lines {
                writeln!(out, "{line}")?;
            }
            if cpu_only {
                writeln!(
                    out,
                    "CPU-only test partition: {} selected workspace CPU cases (0 device cases, 0 draw-probe cases; `./dev gpu-tests` covers device cases)",
                    cpu_cases.len()
                )?;
            }
            chosen = Some(selection);
            Ok(())
        })
        .and_then(|()| {
            let chosen = chosen.as_ref().ok_or("the selection step chose nothing")?;
            let draw_probe_cpu = select_cpu_draw_probe_cases(&inventory, &chosen.rust);
            let run_draw_probe = (!cpu_only && game_selected(&chosen.rust)
                || !draw_probe_cpu.is_empty())
                && only.is_none_or(|only| only.runs(check_schedule::Step::DrawProbe));
            let selected = |step| {
                // GATE-TIME WP51: no doc test runs for a change that reaches no package.
                if step == check_schedule::Step::DocTests && !chosen.builds.any() {
                    return false;
                }
                if let Some(only) = only {
                    only.runs(step) && chosen.steps.runs_step_for(step, all)
                } else if narrowed {
                    since_pass::narrowed_runs(&chosen.steps, step)
                } else {
                    chosen.steps.runs_step_for(step, all)
                }
            };
            expected = retrace::STEPS
                .into_iter()
                .filter(|step| match step {
                    check_schedule::Step::DrawProbe => run_draw_probe,
                    _ => selected(*step),
                })
                .collect();
            check_schedule::run_selected(
                &mut record,
                run_draw_probe,
                !all && chosen.direct.is_none() && merge_build_overlap::enabled(),
                if !all && merge_verification() {
                    check_schedule::OnFailure::StopAtFirst
                } else {
                    check_schedule::OnFailure::ReportAll
                },
                &selected,
                |step, record| {
                    if step == check_schedule::Step::WorkspaceTests
                        && only.is_some_and(|only| only.tests.is_some())
                    {
                        return retrace_tests(record, &store, &inventory, &cpu_cases);
                    }
                    run_check_step(
                        step,
                        record,
                        &store,
                        chosen,
                        (all, all || narrowed),
                        &inventory,
                        &cpu_cases,
                    )
                },
            )
        });
    record.summary()?;
    // GATE-TIME WP42: what failed, and whether the whole command ran everything else.
    if let Some(items) = check_failed(&record, &inventory) {
        let whole = all
            && !narrowed
            && only.is_none()
            && replay.is_none()
            && expected.iter().all(|step| record.dispatched.contains(step));
        found.set(items, whole);
    }
    record.exit(result)
}

/// What a check found failed, as failure-record items, or `None` when a failure names no step.
fn check_failed(
    record: &CheckRecord,
    inventory: &device_tests::Inventory,
) -> Option<BTreeSet<String>> {
    let steps: Vec<String> = record
        .steps
        .iter()
        .filter(|(_, _, passed)| !passed)
        .map(|(name, _, _)| name.trim_end_matches(check_schedule::STOPPED).to_owned())
        .collect();
    let mut tests: BTreeSet<String> = record
        .tests
        .iter()
        .filter(|test| !test.probe && test.failed && !test.timed_out)
        .map(|test| test.name.clone())
        .collect();
    // A case stopped twice is not a pass, whether it failed or went unjudged.
    tests.extend(
        record
            .retried
            .iter()
            .filter(|case| case.stopped.run == 0 && case.verdict() != load_verdict::Verdict::Pass)
            .map(|case| case.stopped.name.clone()),
    );
    retrace::check_found(&steps, &tests, inventory)
}

/// The workspace tests step of a `./dev check-all` a failure record narrows to `cases`
/// (GATE-TIME WP42): those CPU cases alone, under check-all's limit, retry and verdict.
fn retrace_tests(
    record: &mut CheckRecord,
    store: &Path,
    inventory: &device_tests::Inventory,
    cases: &[device_tests::TestCase],
) -> TaskResult {
    let start = record.tests.len();
    let args = scoped::list_workspace_cpu(inventory)?;
    workspace_cpu_tests(record, store, cases, true, args)?;
    scoped::verify_run(
        cases,
        record.tests[start..].iter().map(|test| test.name.as_str()),
    )
}

/// Whether this is a merge's check, which wants a verdict and so stops at its first failed step
/// (GATE-TIME WP36). `./dev` hands `THRUM_MERGE_VERIFY=1 ./dev check` on a Mac to
/// `scripts/merge_verify.py`, which removes the variable and always supplies the capacity directory.
fn merge_verification() -> bool {
    env::var_os("THRUM_MERGE_VERIFY").is_some_and(|value| value == "1")
        || env::var_os("THRUM_MERGE_CAPACITY_DIR").is_some()
}

/// Intersect `selection` with the workspace CPU cases in `.config/device-tests.tsv`.
fn select_cpu_cases(
    inventory: &device_tests::Inventory,
    selection: &selection::Selection,
) -> Vec<device_tests::TestCase> {
    match selection {
        selection::Selection::Whole(_) => inventory.workspace_cases(false, None),
        selection::Selection::Packages(packages) => {
            let names: BTreeSet<String> = packages.keys().cloned().collect();
            inventory.workspace_cases(false, Some(&names))
        }
    }
}

/// Intersect `selection` with any CPU draw-probe cases in `.config/device-tests.tsv` (currently 0).
fn select_cpu_draw_probe_cases(
    inventory: &device_tests::Inventory,
    selection: &selection::Selection,
) -> Vec<device_tests::TestCase> {
    match selection {
        selection::Selection::Whole(_) => inventory.draw_probe_cases(false, None),
        selection::Selection::Packages(packages) => {
            let names: BTreeSet<String> = packages.keys().cloned().collect();
            inventory.draw_probe_cases(false, Some(&names))
        }
    }
}

/// Whether the game's package, whose draw-probe pass is a second build of one of its test
/// binaries, is selected.
fn game_selected(chosen: &selection::Selection) -> bool {
    match chosen {
        selection::Selection::Whole(_) => true,
        selection::Selection::Packages(packages) => packages.contains_key("v1-game"),
    }
}

fn workspace_tests(
    record: &mut CheckRecord,
    store: &Path,
    filter: Option<&str>,
    no_tests: &str,
) -> TaskResult {
    match filter {
        None => record.nextest(store, false, &["--workspace"]),
        Some(filter) => record.nextest(store, false, &["--workspace", "-E", filter, no_tests]),
    }
}

fn workspace_cpu_tests(
    record: &mut CheckRecord,
    store: &Path,
    cases: &[device_tests::TestCase],
    require_non_empty: bool,
    mut args: Vec<String>,
) -> TaskResult {
    if cases.is_empty() {
        if require_non_empty {
            return Err("CPU workspace partition is empty".into());
        }
        return record.nextest(
            store,
            false,
            &["--workspace", "-E", "none()", "--no-tests=pass"],
        );
    }
    args.extend(device_tests::nextest_filter_args(cases));
    args.push("--no-tests=fail".to_owned());
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    record.nextest(store, false, &arg_refs)
}

fn run_check_step(
    step: check_schedule::Step,
    record: &mut CheckRecord,
    store: &Path,
    chosen: &selection::CheckSelection,
    (all, run_controls): (bool, bool),
    inventory: &device_tests::Inventory,
    cpu_cases: &[device_tests::TestCase],
) -> TaskResult {
    use check_schedule::Step;
    use selection::steps::Part;

    match step {
        Step::Profile2d => guard(
            &chosen.steps,
            "scripts/sim2d_profile.py",
            (Part::Profile2dCheck, Part::Profile2dControls),
            all,
            run_controls,
        ),
        Step::SdkSurface => guard(
            &chosen.steps,
            "scripts/sdk_surface.py",
            (Part::SdkSurfaceCheck, Part::SdkSurfaceControls),
            all,
            run_controls,
        ),
        Step::SdkGuides => python_cpu_only(&["scripts/test_sdk_guides.py", "--compile"]),
        Step::ExactBaseline => python_cpu_only(&["scripts/exact_baselines.py", "guard"]),
        Step::RepoGuards => python_cpu_only(&["scripts/repo_check.py"]),
        Step::UndeclaredReads => {
            let graph = selection::Graph::read().map_err(std::io::Error::other)?;
            selection::reads::check_workspace(Path::new("."), &graph)
                .map_err(std::io::Error::other)?;
            Ok(())
        }
        Step::ScriptSuites => script_suites(&chosen.suites, all),
        Step::GameRulesSuite if chosen.suites.includes(GAME_RULES_SUITE) => {
            announce_suite(GAME_RULES_SUITE)?;
            python_suite(GAME_RULES_SUITE)
        }
        Step::GameRulesSuite => Ok(()),
        Step::Format => cargo(&["fmt", "--all", "--", "--check"]),
        Step::ClippyWorkspace => cargo(&[
            "clippy",
            "--locked",
            "--offline",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ]),
        Step::ClippyWasm => check_web(),
        Step::CheckWindows => check_windows(),
        // Lint all test targets behind a Cargo feature.
        Step::ClippyFeatureTests => lint_feature_tests(),
        Step::WorkspaceTests => {
            if let Some(names) = &chosen.direct {
                scoped::run(record, store, inventory, names, cpu_cases)?;
            } else {
                let start = record.tests.len();
                if !all && merge_build_overlap::enabled() {
                    merge_build_overlap::run(record, store, &chosen.rust, cpu_cases, inventory)?;
                } else {
                    let args = scoped::list_workspace_cpu(inventory)?;
                    workspace_cpu_tests(record, store, cpu_cases, all, args)?;
                }
                scoped::verify_run(
                    cpu_cases,
                    record.tests[start..].iter().map(|test| test.name.as_str()),
                )?;
            }
            // GATE-TIME WP51: the feature lines of the packages the check tests.
            harness::run_features(record, store, inventory, &chosen.builds, cpu_cases, !all)
        }
        Step::DocTests => doc_tests(&chosen.builds),
        Step::DrawProbe => draw_probe_tests(record, store),
    }
}

/// The doc tests of the packages the check tests, each with the features the workspace build
/// gives it, or the whole workspace's (GATE-TIME WP51). GPU acquisition is forbidden.
fn doc_tests(builds: &touched_builds::Builds) -> TaskResult {
    let Some(names) = builds.docs() else {
        return cargo_cpu_only(&["test", "--locked", "--offline", "--workspace", "--doc"]);
    };
    let mut out = std::io::stdout().lock();
    if names.is_empty() {
        writeln!(
            out,
            "doc tests: none of the tested packages has a doc-tested target"
        )?;
        return Ok(());
    }
    writeln!(
        out,
        "doc tests of [{}]",
        names.iter().cloned().collect::<Vec<_>>().join(", ")
    )?;
    drop(out);
    let packages = scoped::package_args(names)?;
    let mut args = vec!["test", "--locked", "--offline", "--doc"];
    args.extend(packages.iter().map(String::as_str));
    cargo_cpu_only(&args)
}

/// Actions a guard step dispatches for `steps`. Refusal-fixture controls run only in
/// `./dev check-all` on main (`run_controls == true`), never in `./dev check` (GATE-TIME WP48).
/// The 2D profile guard's whole check runs in the whole `./dev check-all` (`main_check`); a
/// narrowed one runs the merge's check, as `./dev check` does (GATE-TIME WP40).
fn guard_actions(
    steps: &selection::steps::Selection,
    check: selection::steps::Part,
    controls: selection::steps::Part,
    main_check: bool,
    run_controls: bool,
) -> Vec<(selection::steps::Part, &'static str, bool)> {
    let action = if check == selection::steps::Part::Profile2dCheck && !main_check {
        "check-merge"
    } else {
        "check"
    };
    vec![
        (check, action, steps.runs(check)),
        (controls, "controls", run_controls && steps.runs(controls)),
    ]
}

/// A guard's check and its controls, each where the change's step selection and tier run it.
fn guard(
    steps: &selection::steps::Selection,
    script: &str,
    (check, controls): (selection::steps::Part, selection::steps::Part),
    main_check: bool,
    run_controls: bool,
) -> TaskResult {
    for (part, action, active) in guard_actions(steps, check, controls, main_check, run_controls) {
        if active {
            python_cpu_only(&[script, action])?;
        } else if action == "controls" && !run_controls {
            writeln!(
                std::io::stdout().lock(),
                "{}: not run in ./dev check (runs on main in ./dev check-all)",
                part.name()
            )?;
        } else {
            writeln!(
                std::io::stdout().lock(),
                "{}: {}",
                part.name(),
                check_schedule::NOT_RUN
            )?;
        }
    }
    Ok(())
}

fn draw_probe_tests(record: &mut CheckRecord, store: &Path) -> TaskResult {
    // Qualification-only observations inspect the real bound buffers and commands.
    let names = std::fs::read_to_string(DRAW_PROBE_TESTS)?;
    let names = names
        .lines()
        .filter_map(|line| {
            let name = line.split('#').next()?.trim();
            (!name.is_empty()).then_some(name)
        })
        .collect::<Vec<_>>();
    if names.is_empty() {
        return Err("draw-probe case list is empty".into());
    }
    let filter = names
        .iter()
        .map(|name| format!("test(={name})"))
        .collect::<Vec<_>>()
        .join(" | ");
    let before = record.tests.len();
    record.nextest(
        store,
        true,
        &[
            "-p",
            "v1-game",
            "--features",
            "draw-probe",
            "--test",
            "cooked_assets_gpu",
            "-E",
            &filter,
        ],
    )?;
    let ran = record.tests.len() - before;
    // The report was read, so a count other than the list's is a renamed or removed test.
    if ran != names.len() {
        return Err(format!(
            "the draw-probe pass ran {ran} tests where it names {}; a test it names was renamed or removed",
            names.len()
        )
        .into());
    }
    Ok(())
}

/// `./dev selection`: what `./dev check` selects for this checkout's change and why, or with
/// `--paths`, for the paths on standard input, one to a line, against the checkout's graph.
fn print_selection(root: &Path, flag: Option<&str>) -> TaskResult {
    let lines = match flag {
        None => match selection::CheckSelection::for_checkout(root) {
            Ok(chosen) => chosen.lines,
            Err(entry) => vec![pass_record::Judged::passed_line(&entry)],
        },
        Some("--paths") => {
            let mut input = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)?;
            let paths: Vec<String> = input
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_owned)
                .collect();
            selection::CheckSelection::for_paths(root, &paths, "were given on standard input").lines
        }
        Some(other) => return Err(format!("unknown selection flag {other:?}").into()),
    };
    let mut out = std::io::stdout().lock();
    for line in lines {
        writeln!(out, "{line}")?;
    }
    Ok(())
}

/// `./dev help`, one command to a line so that edits to different commands merge cleanly.
const HELP: &[&str] = &[
    "Thrum contributor commands:",
    "  check                  CPU-only merge check: exact-baseline reference guard, repository guards, compiled SDK guide examples, rustfmt, workspace/Wasm/feature Clippy, selected CPU script suites and fast CPU tests, doc tests and feature lines' CPU cases for changed packages and declared readers (workspace-tests on main runs downstream packages' tests, doc tests and feature cases, SDK fixture and integration tests), side by side through cargo-nextest (forbidding GPU acquisition; one stopped at 10 s runs once more alone, on the Mac with a 30 s wall limit and a 10 s processor-time bound per declared thread, elsewhere with a 10 s wall limit; it prints what it selected and why), then each step's time, the slowest tests, and the summed time of the tests and of any GPU-classified ones",
    "  Exact images are verified on main by the main-branch check exact-images; python3 scripts/exact_baselines.py verify asks it",
    "  Refresh: commit regenerated references, verify --full under gpu, update pins and refresh (anchor/module/milestone), commit and merge together. Comparison edits and added/redefined baselines need pins and refreshes; retirement moves id/owner to retired with a ruling refresh. guard prints pins from HEAD.",
    "  check --replay <filterset>  Run just the workspace tests matching a nextest filterset, using the merge timeout, serial retry and verdict",
    "  check-all [--whole]    Everything check runs, with the complementary CPU workspace test partition and every script suite whatever changed; stops the parallel attempts at 10 s and runs each stopped test once more alone with 30 s while measuring the Mac's load; exits 0 on a pass, 1 on a failure or a test stopped again on a quiet Mac, and 75 (unjudged) when the only problem is a test stopped again on a busy Mac; on a commit whose failure record names what failed, or an ancestor of it, only that runs (GATE-TIME WP42), and --whole runs everything",
    "  check-all --replay <filterset>  Run just the workspace tests matching a nextest filterset, using check-all's normal timeout, serial rerun and verdict",
    "  gpu-tests (--workspace [--whole] | --changed | --short | -p <package>... | --case '<binary-id> <case>'... | --check-proof <path>) [--paths | --path <p>...] [--list] [--record <path> [--module <MOD>] [--item-proof <text>...]]",
    "                         Run device tests from .config/device-tests.tsv (--workspace, --changed, -p, or exact --case) or the under-one-minute shared render/GPU crate check (--short, from .config/shared-gpu-checks.tsv) with a GPU required, separate admission/build/setup/execution times, and per-case verdicts; a case stopped at 60 s runs once more alone, and stopped again exits 75 (unjudged) on a busy Mac or 1 on a quiet one, as does an unavailable device (75) or any assertion (1); --record writes a reusable proof record and --check-proof verifies whether effective GPU inputs are unchanged; --workspace on a commit whose failure record names what failed, or an ancestor of it, runs only those cases, and --whole runs every case (GATE-TIME WP42); --workspace with THRUM_GPU_SLOT=take (the main-branch check) builds first and takes a gpu slot through the orchestrate script's lock command for its device pass only (75 when none is granted within THRUM_GPU_SLOT_WAIT_SECS or the lock command cannot be reached)",
    "  selection [--paths]    Rust tests and script suites check would select, for this checkout or paths on standard input",
    "  long-tests [--whole]   The main tier from .config/long-tests.txt (long tests, and device tests behind a Cargo feature), a GPU required (75 without one); a feature-line case stopped at 120 s runs once more alone, and stopped again exits 75 (unjudged) on a busy Mac or 1 on a quiet one; the main-branch check long-tests runs it, and with THRUM_GPU_SLOT=take it builds first and takes a gpu slot through the orchestrate script's lock command for each binary or line with a device case (75 when none is granted within THRUM_GPU_SLOT_WAIT_SECS or the lock command cannot be reached); on a commit whose failure record names what failed, or an ancestor of it, only those binaries, cases and lines run, and --whole runs everything (GATE-TIME WP42)",
    "  check-docs             Links, metadata, design hashes, crate policy and the SDK book, whose examples compile only when the change reaches them",
    "  build-cache [attach | report | release]  A builder's turn: attach this checkout to its module build cache (target becomes its link; ./dev also does this on start), report the module caches, or release this checkout's link; see CONTRIBUTING.md",
    "  check-web              Lint the SDK, AudioWorklet, transport, V1 game, app and starter for wasm32-unknown-unknown",
    "  check-windows          Type-check every workspace target for x86_64-pc-windows-msvc (macOS), as check does when Rust compiles",
    "  cross-target-env       Prepare the stable C/C++ stand-ins outside the checkout and print their variables (macOS)",
    "  check-mobile-core      Compile the portable core for ARM64 iOS, iOS simulator and Android",
    "  fmt                    Apply rustfmt",
    "  scene <folder> [--web]  Build a scene package, cook and watch its assets/ and open its window (macOS)",
    "  starter [--web]        The same for examples/starter; --web serves Chrome",
    "  refresh-design-hashes  Refresh current digests after reviewing design changes",
];

#[expect(
    clippy::print_stderr,
    reason = "the contributor CLI reports failures to stderr before exiting with a status code"
)]
fn main() -> std::process::ExitCode {
    match dispatch() {
        Ok(code) => std::process::ExitCode::from(code),
        Err(error) => {
            eprintln!("error: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[expect(
    clippy::print_stdout,
    reason = "the contributor CLI's help command intentionally writes to stdout"
)]
fn dispatch() -> Result<u8, Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    if let Some(messages) = env::var_os("THRUM_MERGE_BUILD_MESSAGES") {
        merge_build_overlap::cargo_adapter(&args, Path::new(&messages))?;
        return Ok(0);
    }
    #[cfg(target_os = "macos")]
    if let [command, gate, test @ ..] = args.as_slice()
        && command == "__merge-retry"
    {
        merge_retry::run_test(gate.parse()?, test)?;
        return Ok(0);
    }
    #[cfg(target_os = "macos")]
    match args.as_slice() {
        [command, mode, wrapper, test @ ..]
            if command == "__merge-first" && mode == "--supervise" =>
        {
            merge_capacity::supervise(wrapper.parse()?, test)?;
            return Ok(0);
        }
        [command, test @ ..] if command == "__merge-first" => {
            merge_capacity::run_test(test)?;
            return Ok(0);
        }
        _ => {}
    }
    #[cfg(feature = "play")]
    if let [command, rest @ ..] = args.as_slice()
        && command == "play"
    {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()?;
        return if thrum_cli::entry(
            rest.to_vec(),
            Some(&root),
            &thrum_cli::ProcessEnvironment::from_vars(env::vars_os()),
        ) == std::process::ExitCode::SUCCESS
        {
            Ok(0)
        } else {
            Err("game command failed".into())
        };
    }
    // Locate the checkout at runtime; no build-machine path is embedded in the tool.
    let root = env::current_dir()?;
    if !Path::new(".config/architecture.toml").is_file() {
        return Err(format!(
            "run from the Thrum repository root (current: {})",
            root.display()
        )
        .into());
    }
    if let [command, rest @ ..] = args.as_slice()
        && command == "gpu-tests"
    {
        // GATE-TIME WP40: only the whole main-branch run keeps a pass entry and failure record.
        if let Some(whole) = device_tests::main_form(rest) {
            return since_pass::recorded(
                &root,
                since_pass::MainCommand::GpuWorkspace,
                whole,
                |plan, found| device_tests::run_workspace(&root, plan, found),
            );
        }
        return device_tests::run(&root, rest);
    }
    let valid_args = match args.as_slice() {
        [] | [_] => true,
        [command, flag] if command == "starter" && flag == "--web" => true,
        [command, _] if command == "scene" => true,
        [command, _, flag] if command == "scene" && flag == "--web" => true,
        [command, flag] if command == "selection" && flag == "--paths" => true,
        [command, flag]
            if matches!(command.as_str(), "long-tests" | "check-all") && flag == retrace::WHOLE =>
        {
            true
        }
        [command, flag, _]
            if matches!(command.as_str(), "check" | "check-all") && flag == "--replay" =>
        {
            true
        }
        _ => false,
    };
    if !valid_args {
        return Err("expected one command; see ./dev help".into());
    }
    match args.first().map_or("help", String::as_str) {
        "help" | "--help" | "-h" => println!("{}", HELP.join("\n")),
        "check-docs" => {
            python(&["scripts/repo_check.py"])?;
            match selection::steps::book_changed(&selection::change(&root, selection::MAIN_BRANCH))
            {
                Some(why) => {
                    println!("SDK book: compiled against the SDK, because {why}");
                    python(&["scripts/test_sdk_guides.py", "--compile"])?;
                }
                None => {
                    println!(
                        "SDK book: examples not compiled; the change reaches none of their inputs"
                    );
                    python(&["scripts/test_sdk_guides.py", "--text"])?;
                }
            }
        }
        "long-tests" => {
            let whole = args.get(1).is_some_and(|flag| flag == retrace::WHOLE);
            return since_pass::recorded(
                &root,
                since_pass::MainCommand::LongTests,
                whole,
                |plan, found| long_tests(&root, plan, found),
            );
        }
        "refresh-design-hashes" => python(&["scripts/design_hashes.py", "--write"])?,
        "fmt" => cargo(&["fmt", "--all"])?,
        "starter" if args.get(1).map(String::as_str) == Some("--web") => {
            python(&["scripts/scene_web.py", "examples/starter"])?;
        }
        "scene" if args.get(2).map(String::as_str) == Some("--web") => {
            python(&["scripts/scene_web.py", &args[1]])?;
        }
        "starter" => scene(&root, "examples/starter")?,
        "scene" => match args.get(1) {
            Some(folder) => scene(&root, folder)?,
            None => {
                return Err(
                    "usage: ./dev scene <folder>, such as ./dev scene examples/starter".into(),
                );
            }
        },
        "check-web" => check_web()?,
        "check-windows" => check_windows()?,
        #[cfg(target_os = "macos")]
        "cross-target-env" => {
            let (dir, vars) = cross_target::prepared()?;
            println!("THRUM_CROSS_TARGET_SHIMS={}", dir.display());
            for (name, value) in vars {
                println!("{name}={value}");
            }
        }
        "check-mobile-core" => {
            for target in [
                "aarch64-apple-ios",
                "aarch64-apple-ios-sim",
                "aarch64-linux-android",
            ] {
                cargo(&[
                    "check",
                    "--locked",
                    "--offline",
                    "--package",
                    "thrum-core",
                    "--target",
                    target,
                ])?;
                if target == "aarch64-apple-ios-sim" {
                    cargo(&[
                        "check",
                        "--locked",
                        "--offline",
                        "--package",
                        "thrum-starter",
                        "--target",
                        target,
                    ])?;
                }
            }
        }
        "check" => return check(&root, false, args.get(2).map(String::as_str), false),
        "check-all" => {
            let whole = args.get(1).is_some_and(|flag| flag == retrace::WHOLE);
            return check(&root, true, args.get(2).map(String::as_str), whole);
        }
        "selection" => print_selection(&root, args.get(1).map(String::as_str))?,
        other => return Err(format!("unknown command {other:?}; see ./dev help").into()),
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::{CheckRecord, FeatureTests, Path, PoolWidth, main_tier_cargo, nextest};

    #[test]
    fn web_lint_covers_the_sdk_and_audio_worklet() {
        for (package, features) in [
            ("thrum-engine", None),
            ("thrum-engine", Some("multiplayer,dev")),
            ("thrum-audio", Some("mix-module")),
        ] {
            assert!(
                super::WEB_LINT.iter().any(|lint| lint.packages == [package]
                    && lint.targets == "--lib"
                    && lint.features == features),
                "missing Wasm library lint for {package} with features {features:?}"
            );
        }
    }

    /// The Rayon width each test command gives its test processes: `=1` set, `removed`, or `inherited`.
    fn pool_width(command: &std::process::Command) -> String {
        command
            .get_envs()
            .find(|(key, _)| *key == nextest::POOL_WIDTH_VARIABLE)
            .map_or_else(
                || "inherited".to_owned(),
                |(_, value)| {
                    value.map_or_else(
                        || "removed".to_owned(),
                        |value| format!("={}", value.to_string_lossy()),
                    )
                },
            )
    }

    #[test]
    fn cargo_commands_strip_the_parent_package_identity() {
        for command in [super::cargo_command(), main_tier_cargo()] {
            for name in [
                "CARGO_MANIFEST_DIR",
                "CARGO_MANIFEST_PATH",
                "CARGO_PKG_NAME",
                "CARGO_PKG_VERSION",
                "CARGO_PKG_VERSION_MAJOR",
                "CARGO_PKG_VERSION_MINOR",
                "CARGO_PKG_VERSION_PATCH",
                "CARGO_PKG_VERSION_PRE",
            ] {
                assert!(
                    command
                        .get_envs()
                        .any(|(key, value)| key == name && value.is_none()),
                    "{name} still inherited"
                );
            }
        }
    }

    #[test]
    fn check_pool_width_is_one_for_both_passes_of_dev_check_and_the_merge_check() {
        let store = Path::new("target/nextest");
        let args = ["--workspace"];
        // (who runs it, capacity directory supplied, first-pass profile, retry profile, admitted retry)
        for (runner, capacity, first, retry, admitted) in [
            ("builder checkout", false, "default", "merge-rerun", false),
            (
                "THRUM_MERGE_VERIFY=1",
                true,
                "merge-first",
                "merge-first",
                true,
            ),
        ] {
            let record = CheckRecord::for_command(false, true, capacity);
            assert_eq!(
                (
                    record.first_profile(),
                    record.retry_profile(),
                    record.admit_first_pass
                ),
                (first, retry, admitted),
                "{runner}"
            );
            for (pass, profile, admitted) in [
                ("first pass", first, false),
                ("serial retry", retry, admitted),
            ] {
                let command =
                    nextest::nextest_command(store, profile, &args, admitted, record.pool_width())
                        .unwrap();
                assert_eq!(pool_width(&command), "=1", "{runner} {pass}");
            }
        }
        // Off the Mac the retry runs under the default profile, still one wide.
        let record = CheckRecord::for_command(false, false, false);
        let command = nextest::nextest_command(
            store,
            record.retry_profile(),
            &args,
            false,
            record.pool_width(),
        )
        .unwrap();
        assert_eq!(pool_width(&command), "=1");
    }

    #[test]
    fn check_pool_width_is_the_machine_s_for_check_all_long_tests_and_gpu_tests() {
        let store = Path::new("target/nextest");
        let args = ["--workspace"];
        let record = CheckRecord::for_command(true, true, true);
        assert!(!record.admit_first_pass);
        for profile in [record.first_profile(), record.retry_profile()] {
            let command =
                nextest::nextest_command(store, profile, &args, false, record.pool_width())
                    .unwrap();
            assert_eq!(pool_width(&command), "removed", "check-all {profile}");
        }
        // `./dev long-tests`: the ignored binaries and the feature lines.
        assert_eq!(
            pool_width(&main_tier_cargo()),
            "removed",
            "long-tests binaries"
        );
        let entry = FeatureTests {
            package: "thrum-water".into(),
            features: vec!["long".into()],
            binaries: Vec::new(),
        };
        assert_eq!(
            pool_width(&feature_test_command(&entry)),
            "removed",
            "long-tests features"
        );
        // `./dev gpu-tests` keeps the machine's width whatever its caller passes.
        for width in [PoolWidth::One, PoolWidth::Machine] {
            let command =
                nextest::nextest_command(store, "gpu-tests", &args, false, width).unwrap();
            assert_eq!(pool_width(&command), "removed", "gpu-tests");
        }
    }

    #[test]
    fn excluded_script_suites_are_reported_once_and_not_dispatched() {
        let mut files: Vec<_> = super::EXCLUDED_SCRIPT_SUITES
            .iter()
            .map(|(stem, _)| format!("{stem}.py"))
            .collect();
        files.push(super::GAME_RULES_SUITE.into());
        files.push("test_eligible.mjs".into());
        let inventory = super::ScriptSuites::classify(files).unwrap();
        assert_eq!(
            inventory.runnable,
            ["test_eligible.mjs", super::GAME_RULES_SUITE]
        );
        let mut output = Vec::new();
        inventory.report_exclusions(&mut output).unwrap();
        let output = String::from_utf8(output).unwrap();
        assert_eq!(output.lines().count(), super::EXCLUDED_SCRIPT_SUITES.len());
        for (stem, reason) in super::EXCLUDED_SCRIPT_SUITES {
            let expected = format!("script suite {stem}.py excluded: {reason}");
            assert_eq!(output.lines().filter(|line| *line == expected).count(), 1);
        }
    }

    use super::{
        NEXTEST_STORE, RerunLimit, TestRequirements, TestTime, feature_test_command, junit_times,
        main_tier_list, nextest_version, passes_after_reruns, rerun_filter, rerun_lines, reruns,
        summed_times,
    };
    use crate::nextest::strip_filters;

    /// Device time follows exact case and variant, not the name of the test or its target.
    #[test]
    fn summed_times_add_every_test_and_the_gpu_named_ones() {
        let test = |name: &str, seconds: f64, probe: bool| TestTime {
            name: name.to_owned(),
            seconds,
            timed_out: false,
            failed: false,
            retry: None,
            probe,
        };
        let requirements = TestRequirements::from_inventory(concat!(
            "thrum-render::mixed\tpublication\tdevice\tworkspace, draw-probe\tsource.rs\n",
            "thrum-render::mixed\tparse_gpu_layout\tcpu\tworkspace\tsource.rs\n",
            "thrum-render::mixed\tparse_gpu_layout\tdevice\tdraw-probe\tsource.rs\n",
        ));
        let tests = [
            test("thrum-render::mixed publication", 3.0, false),
            test("thrum-render::mixed parse_gpu_layout", 5.0, false),
            test("thrum-render::mixed parse_gpu_layout", 2.0, true),
            test("thrum-render::mixed unknown", 2.0, false),
        ];
        let [all, gpu] = summed_times(&tests, &requirements);
        assert!(
            all.starts_with("tests' summed time: 12.0 s over the 4 tests cargo-nextest ran"),
            "{all}"
        );
        assert!(
            gpu.starts_with("GPU tests' summed time: 5.0 s over 2 tests, 42% of"),
            "{gpu}"
        );
        assert!(gpu.contains("1 unclassified results"), "{gpu}");
        let [none, none_gpu] = summed_times(&[], &requirements);
        assert!(
            none.starts_with("tests' summed time: 0.0 s over the 0 tests cargo-nextest ran"),
            "{none}"
        );
        assert!(none_gpu.contains("0%"), "{none_gpu}");
    }

    /// The check reads cargo-nextest's report from the store `.config/nextest.toml` names.
    #[test]
    fn the_runner_configuration_names_the_store_the_check_reads() {
        // xtask is the repository's own tool, run from the root; its test reads the root's file.
        let config = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.config/nextest.toml"),
        )
        .expect(".config/nextest.toml");
        let store = config
            .split("\n[store]\n")
            .nth(1)
            .and_then(|table| table.lines().find(|line| line.starts_with("dir = ")))
            .expect("a [store] table with a dir in .config/nextest.toml");
        assert_eq!(store, format!("dir = \"{NEXTEST_STORE}\""));
    }

    #[test]
    fn nextest_version_reads_the_first_line() {
        assert_eq!(
            nextest_version("cargo-nextest 0.9.150 (d225b1daf 2026-10-26)\nrelease: 0.9.150\n"),
            Some((0, 9, 150))
        );
        assert_eq!(
            nextest_version("cargo-nextest 0.10.2-rc.1\n"),
            Some((0, 10, 2))
        );
        assert_eq!(nextest_version("error: no such command: `nextest`"), None);
    }

    #[test]
    fn junit_times_reads_each_case_and_marks_timeouts() {
        let xml = r#"<testsuites><testsuite name="game::cooked">
<testcase name="fast" classname="game::cooked" time="1.5"></testcase>
<testcase name="a &amp; b" classname="game::cooked" time="61.000">
<failure type="test timeout"/><system-out>test timed out</system-out></testcase>
<testcase name="fails" classname="game::cooked" time="2.0">
<failure message="timed out" type="test failure"/><system-out>type="test timeout"</system-out></testcase>
<testcase name="server" classname="game::cooked" time="10.016">
<failure message="child &apos;service&apos; exited" type="test timeout">SIGTERM</failure></testcase>
<testcase name="slow" classname="model::report" time="12.25"/>
</testsuite></testsuites>"#;
        let times = junit_times(xml);
        let names: Vec<_> = times
            .iter()
            .map(|t| (t.name.as_str(), t.seconds, t.timed_out, t.failed))
            .collect();
        assert_eq!(
            names,
            [
                ("game::cooked fast", 1.5, false, false),
                ("game::cooked a & b", 61.0, true, true),
                ("game::cooked fails", 2.0, false, true),
                ("game::cooked server", 10.016, true, true),
                ("model::report slow", 12.25, false, false)
            ]
        );
    }

    fn case(name: &str, seconds: f64, timed_out: bool, failed: bool) -> TestTime {
        TestTime {
            name: name.to_owned(),
            seconds,
            timed_out,
            failed,
            retry: None,
            probe: false,
        }
    }

    /// A stopped test runs again by its exact binary and name, with the pass's other arguments.
    #[test]
    fn workspace_rerun_selects_the_exact_test_and_preserves_build_arguments() {
        let first = case("water-scene::foam_scene_gpu beach_births", 10.0, true, true);
        let second = case("thrum-core clock::advances", 10.0, true, true);
        assert_eq!(
            rerun_filter(&[&first, &second]),
            "(binary_id(=water-scene::foam_scene_gpu) & test(=beach_births)) | \
             (binary_id(=thrum-core) & test(=clock::advances))"
        );
        assert_eq!(
            strip_filters(&["--workspace", "-E", "package(a)", "--no-tests=pass"]),
            ["--workspace"]
        );
        assert_eq!(
            strip_filters(&[
                "-p",
                "v1-game",
                "--features",
                "draw-probe",
                "-E",
                "test(=x)"
            ]),
            ["-p", "v1-game", "--features", "draw-probe"]
        );
    }

    /// The three cases of GATE-TIME M13.1: stopped twice fails, stopped once and fast alone passes
    /// and is named with its time alone, and a plain failure is not run again and fails.
    #[test]
    fn workspace_rerun_recovers_only_stopped_tests_with_passing_serial_results() {
        let always = case("p::t always_slow", 10.0, true, true);
        let once = case("p::t slow_once", 10.0, true, true);
        let fails = case("p::t fails", 0.1, false, true);
        let fast = case("p::t fast", 0.1, false, false);

        let alone = [case("p::t slow_once", 0.2, false, false)];
        let again = reruns(&[&once], &alone, RerunLimit::Merge);
        assert!(again[0].passed);
        assert!(passes_after_reruns(
            &[
                case("p::t slow_once", 10.0, true, true),
                case("p::t fast", 0.1, false, false)
            ],
            &again,
            true
        ));
        let lines = rerun_lines(&again);
        assert_eq!(lines.len(), 2);
        assert!(
            lines[1].contains("10.000 s side by side, 0.200 s alone, passed  p::t slow_once"),
            "{}",
            lines[1]
        );

        let alone = [case("p::t always_slow", 10.0, true, true)];
        let again = reruns(&[&always], &alone, RerunLimit::Merge);
        assert!(!again[0].passed);
        assert!(!passes_after_reruns(
            &[case("p::t always_slow", 10.0, true, true)],
            &again,
            true
        ));
        assert!(rerun_lines(&again)[1].contains("FAILED  p::t always_slow"));

        // A failure of another kind is not run again, so the pass fails whatever the stopped test did.
        let again = reruns(
            &[&once],
            &[case("p::t slow_once", 0.2, false, false)],
            RerunLimit::Merge,
        );
        let times = [case("p::t slow_once", 10.0, true, true), fails, fast];
        assert!(!passes_after_reruns(&times, &again, true));
        // A second run that reports nothing for the test, or one over the limit that passed, fails it.
        assert!(
            !reruns(&[&once], &[], RerunLimit::Merge)
                .iter()
                .any(|rerun| rerun.passed)
        );
        assert!(
            !reruns(
                &[&once],
                &[case("p::t slow_once", 10.5, false, false)],
                RerunLimit::Merge
            )[0]
            .passed
        );
        // A failed pass with no failed test, such as a build error, is not passed by its reruns.
        assert!(!passes_after_reruns(&[], &[], true));
        assert_eq!(rerun_lines(&[]).len(), 1);
    }

    #[test]
    fn workspace_rerun_accepts_and_reports_fifteen_seconds_only_with_workspace_policy() {
        let first = [case("p::t real_case", 10.0, true, true)];
        let stopped = [&first[0]];
        let fifteen = [case("p::t real_case", 15.0, false, false)];
        let workspace = reruns(&stopped, &fifteen, RerunLimit::Workspace);
        let merge = reruns(&stopped, &fifteen, RerunLimit::Merge);

        assert!(passes_after_reruns(&first, &workspace, true));
        assert!(!passes_after_reruns(&first, &merge, true));
        assert!(!passes_after_reruns(&first, &workspace, false));
        let lines = rerun_lines(&workspace);
        assert!(lines[1].ends_with("(wall limit 30 s)"));
        assert!(lines[1].contains("10.000 s side by side, 15.000 s alone, passed  p::t real_case"));
        assert!(lines[2].contains("recovery above the 10 s fast-test target: p::t real_case"));

        for second in [
            case("p::t real_case", 30.0, true, true),
            case("p::t real_case", 30.1, false, false),
            case("p::t real_case", 1.0, false, true),
            case("p::t another_case", 1.0, false, false),
            case("p::t real_case", f64::NAN, false, false),
        ] {
            let again = reruns(&stopped, &[second], RerunLimit::Workspace);
            assert!(!passes_after_reruns(&first, &again, true));
        }
        let clean = [case("p::t real_case", 1.0, false, false)];
        assert!(!passes_after_reruns(&clean, &[], true));
    }

    #[test]
    fn main_tier_list_reads_long_tests_and_feature_lines() {
        let list = main_tier_list(
            "# comment\nwater floating_gpu release\ngame field_gpu debug # why\n\
             render features=counters\ngame features=probe,asset/fault one two\n\
             game not-run three features=probe owner=OWNER # fails\n",
        )
        .unwrap();
        let long: Vec<_> = list
            .long
            .iter()
            .map(|entry| (entry.package.as_str(), entry.binary.as_str(), entry.release))
            .collect();
        assert_eq!(
            long,
            [
                ("water", "floating_gpu", true),
                ("game", "field_gpu", false)
            ]
        );
        let features: Vec<_> = list
            .features
            .iter()
            .map(|entry| (entry.package.as_str(), &entry.features, &entry.binaries))
            .collect();
        assert_eq!(features.len(), 2);
        assert_eq!(features[0], ("render", &vec!["counters".into()], &vec![]));
        assert_eq!(
            features[1],
            (
                "game",
                &vec!["probe".into(), "asset/fault".into()],
                &vec!["one".into(), "two".into()]
            )
        );
        assert_eq!(list.not_run, ["game three"]);
        assert!(main_tier_list("water floating_gpu fast\n").is_err());
    }

    #[test]
    fn feature_tests_run_through_nextest() {
        let list = main_tier_list(
            "render features=counters\ngame features=probe,asset/fault lib one two\n",
        )
        .unwrap();
        let prefix = [
            "nextest",
            "run",
            "--locked",
            "--offline",
            "--profile",
            "main-tier",
            "--ignore-default-filter",
            "--no-tests=fail",
        ];
        for (entry, targets) in list.features.iter().zip([
            &["-p", "render", "--features", "counters", "--tests"][..],
            &[
                "-p",
                "game",
                "--features",
                "probe,asset/fault",
                "--lib",
                "--test",
                "one",
                "--test",
                "two",
            ],
        ]) {
            let command = feature_test_command(entry);
            let args: Vec<_> = command.get_args().collect();
            assert_eq!(args, [prefix.as_slice(), targets].concat());
            assert!(command.get_envs().any(|(key, value)| {
                key == "THRUM_REQUIRE_GPU" && value.is_some_and(|value| value == "1")
            }));
        }
    }

    #[test]
    fn select_cpu_cases_intersects_scoped_and_whole_selections_with_inventory() {
        let inventory = crate::device_tests::Inventory::parse(concat!(
            "thrum-core\tclock::ticks\tcpu\tworkspace\tcrates/thrum-core/src/clock.rs\n",
            "thrum-sea::it\tambient_gpu::runs\tdevice\tworkspace\tcrates/thrum-sea/tests/ambient_gpu.rs\n",
            "thrum-sea::it\tmodel_cpu::matches\tcpu\tworkspace\tcrates/thrum-sea/tests/model.rs\n",
            "v1-game::cooked_assets_gpu\tprobe\tdevice\tworkspace, draw-probe\texamples/v1-game/tests/cooked_assets_gpu.rs\n",
        ))
        .unwrap();
        let whole = super::select_cpu_cases(
            &inventory,
            &crate::selection::Selection::Whole("shared input".into()),
        );
        let whole_names: Vec<String> = whole
            .iter()
            .map(crate::device_tests::TestCase::full_name)
            .collect();
        assert_eq!(
            whole_names,
            [
                "thrum-core clock::ticks",
                "thrum-sea::it model_cpu::matches",
            ]
        );
        let mut scoped_pkgs = std::collections::BTreeMap::new();
        scoped_pkgs.insert("thrum-sea".into(), "changed".into());
        let scoped = super::select_cpu_cases(
            &inventory,
            &crate::selection::Selection::Packages(scoped_pkgs),
        );
        let scoped_names: Vec<String> = scoped
            .iter()
            .map(crate::device_tests::TestCase::full_name)
            .collect();
        assert_eq!(scoped_names, ["thrum-sea::it model_cpu::matches"]);
        assert_eq!(
            super::select_cpu_draw_probe_cases(
                &inventory,
                &crate::selection::Selection::Whole("shared input".into()),
            ),
            []
        );
        const { assert!(super::CPU_ONLY_CHECK_DEFAULT) };
    }
}

/// The three verdicts of `./dev long-tests`' feature lines and of `./dev check-all` (GATE-TIME
/// WP37), through each command's own first pass and retry, with the clock and the Mac's measured
/// load supplied by the fixture.
#[cfg(test)]
mod load_verdict_tests {
    use super::{CheckRecord, feature_line, judge_long_tests, junit_times, load_verdict};
    use crate::device_tests::{device_available, unavailable_device_exit};
    use load_verdict::fixture::{Ended, FixedLoad, ScriptedRerun, junit};

    const BINARY: &str = "water-scene::governor_gpu";
    const STOPPED: &str = "water_governor_steps_down_and_recovers_without_changing_queries";
    const ASSERTED: &str = "a_wrong_answer";
    const PASSING: &str = "a_quick_case";

    fn full(name: &str) -> String {
        format!("{BINARY} {name}")
    }

    fn report(cases: &[(&str, f64, Ended)]) -> String {
        let rows: Vec<(&str, &str, f64, Ended)> = cases
            .iter()
            .map(|&(name, seconds, ended)| (BINARY, name, seconds, ended))
            .collect();
        junit(&rows)
    }

    /// One feature line's first pass as `./dev long-tests` reads it, then the command's verdict.
    fn long_tests(
        lines: &[&[(&str, f64, Ended)]],
        rerun: &mut ScriptedRerun,
        probe: &mut FixedLoad,
    ) -> (u8, Vec<String>) {
        let mut failed = Vec::new();
        let mut stopped = Vec::new();
        for (index, cases) in lines.iter().enumerate() {
            let passed = cases
                .iter()
                .all(|&(_, _, ended)| matches!(ended, Ended::Pass));
            let code = Ok(Some(if passed { 0 } else { 100 }));
            let expected: Vec<_> = cases
                .iter()
                .map(|(name, _, _)| crate::device_tests::TestCase {
                    binary: BINARY.into(),
                    name: (*name).into(),
                })
                .collect();
            match feature_line(index, code, Some(&report(cases)), &expected) {
                Ok(line) => stopped.extend(line),
                Err(error) => failed.push(error),
            }
        }
        let (verdict, lines, _) = judge_long_tests(&failed, stopped, rerun, probe).unwrap();
        (verdict.exit_code(), lines)
    }

    #[test]
    fn load_verdict_long_tests_case_passing_alone_passes_and_names_both_times() {
        let mut rerun = ScriptedRerun::default().with(&full(STOPPED), 40.0, false, false);
        let (code, lines) = long_tests(
            &[
                &[(PASSING, 1.0, Ended::Pass)],
                &[(STOPPED, 120.0, Ended::Stopped)],
            ],
            &mut rerun,
            &mut FixedLoad::busy(),
        );
        assert_eq!(code, 0);
        assert_eq!(rerun.started, [(full(STOPPED), 1)]);
        let line = lines.iter().find(|line| line.contains(STOPPED)).unwrap();
        assert!(
            line.contains("120.000 s on the first pass") && line.contains("40.000 s alone"),
            "{line}"
        );
    }

    #[test]
    fn load_verdict_long_tests_case_stopped_again_while_busy_is_unjudged() {
        let mut rerun = ScriptedRerun::default().with(&full(STOPPED), 120.0, true, false);
        let (code, lines) = long_tests(
            &[&[(STOPPED, 120.0, Ended::Stopped)]],
            &mut rerun,
            &mut FixedLoad::busy(),
        );
        assert_eq!(code, 75);
        assert!(lines.iter().any(|line| line.contains(STOPPED)
            && line.contains("UNJUDGED")
            && line.contains("busy Mac: 42.0 runnable threads")));
    }

    #[test]
    fn load_verdict_long_tests_case_stopped_again_while_quiet_fails() {
        let mut rerun = ScriptedRerun::default().with(&full(STOPPED), 120.0, true, false);
        let (code, _) = long_tests(
            &[&[(STOPPED, 120.0, Ended::Stopped)]],
            &mut rerun,
            &mut FixedLoad::quiet(),
        );
        assert_eq!(code, 1);
    }

    #[test]
    fn load_verdict_long_tests_assertion_fails_and_is_not_run_again() {
        let mut rerun = ScriptedRerun::default();
        let (code, _) = long_tests(
            &[&[
                (ASSERTED, 1.0, Ended::Assertion),
                (PASSING, 1.0, Ended::Pass),
            ]],
            &mut rerun,
            &mut FixedLoad::busy(),
        );
        assert_eq!(code, 1);
        assert_eq!(rerun.started, Vec::<(String, usize)>::new());
        // A line with a stop beside an assertion is a failure and runs nothing again either.
        let mut rerun = ScriptedRerun::default();
        let mixed = [
            (STOPPED, 120.0, Ended::Stopped),
            (ASSERTED, 1.0, Ended::Assertion),
        ];
        let (code, _) = long_tests(&[&mixed], &mut rerun, &mut FixedLoad::busy());
        assert_eq!(code, 1);
        assert_eq!(rerun.started, Vec::<(String, usize)>::new());
    }

    #[test]
    fn load_verdict_long_tests_busy_stop_and_assertion_together_fail() {
        let mut rerun = ScriptedRerun::default().with(&full(STOPPED), 120.0, true, false);
        let (code, _) = long_tests(
            &[
                &[(STOPPED, 120.0, Ended::Stopped)],
                &[(ASSERTED, 1.0, Ended::Assertion)],
            ],
            &mut rerun,
            &mut FixedLoad::busy(),
        );
        assert_eq!(code, 1);
        assert_eq!(rerun.started, [(full(STOPPED), 0)]);
    }

    #[test]
    fn load_verdict_long_tests_run_with_no_stop_measures_nothing() {
        let mut rerun = ScriptedRerun::default();
        let mut probe = FixedLoad::busy();
        let (code, lines) = long_tests(&[&[(PASSING, 1.0, Ended::Pass)]], &mut rerun, &mut probe);
        assert_eq!(code, 0);
        assert_eq!(probe.samples, 0);
        assert!(lines[0].contains("no case was stopped"));
        // A line that fails with no report, such as a build error, fails without a retry.
        let expected = [crate::device_tests::TestCase {
            binary: BINARY.into(),
            name: PASSING.into(),
        }];
        for code in [101, 100, 0] {
            assert!(feature_line(0, Ok(Some(code)), None, &expected).is_err());
        }
        let pass = (PASSING, 1.0, Ended::Pass);
        let skipped = report(&[pass]).replace(
            "</testcase>",
            "<system-out>thrum-gpu-skip: unavailable</system-out></testcase>",
        );
        for xml in [
            report(&[]),
            report(&[pass, pass]),
            report(&[(ASSERTED, 1.0, Ended::Pass)]),
            skipped,
        ] {
            assert!(feature_line(0, Ok(Some(0)), Some(&xml), &expected).is_err());
        }
    }

    #[test]
    fn load_verdict_long_tests_unavailable_device_exits_75() {
        assert_eq!(
            unavailable_device_exit("long-tests", device_available(Some("off".into()))),
            Some(75)
        );
    }

    /// `./dev check-all`'s first pass, its retry and its exit.
    fn check_all(
        cases: &[(&str, f64, Ended)],
        rerun: &mut ScriptedRerun,
        probe: &mut FixedLoad,
    ) -> (u8, CheckRecord) {
        let mut record = CheckRecord::for_command(true, true, false);
        let times = junit_times(&report(cases));
        let ran = if cases
            .iter()
            .all(|&(_, _, ended)| matches!(ended, Ended::Pass))
        {
            Ok(())
        } else {
            Err("cargo nextest run failed (exit status: 100)".into())
        };
        let result = record.finish_workspace(false, ran, times, rerun, probe);
        let code = record.exit(result).unwrap_or(1);
        (code, record)
    }

    fn closing(record: &CheckRecord) -> Vec<String> {
        load_verdict::lines("check-all", &record.retried)
    }

    #[test]
    fn load_verdict_check_all_case_passing_alone_passes_and_names_both_times() {
        let mut rerun = ScriptedRerun::default().with(&full(STOPPED), 14.0, false, false);
        let (code, record) = check_all(
            &[(STOPPED, 10.0, Ended::Stopped), (PASSING, 1.0, Ended::Pass)],
            &mut rerun,
            &mut FixedLoad::busy(),
        );
        assert_eq!(code, 0);
        assert_eq!(record.retried[0].limit, 30.0);
        let lines = closing(&record);
        let line = lines.iter().find(|line| line.contains(STOPPED)).unwrap();
        assert!(
            line.contains("10.000 s on the first pass") && line.contains("14.000 s alone"),
            "{line}"
        );
    }

    #[test]
    fn load_verdict_check_all_case_stopped_again_while_busy_is_unjudged() {
        let mut rerun = ScriptedRerun::default().with(&full(STOPPED), 30.0, true, false);
        let (code, record) = check_all(
            &[(STOPPED, 10.0, Ended::Stopped), (PASSING, 1.0, Ended::Pass)],
            &mut rerun,
            &mut FixedLoad::busy(),
        );
        assert_eq!(code, 75);
        assert_eq!(record.unjudged()[0].stopped.name, full(STOPPED));
        assert!(
            closing(&record).iter().any(|line| line.contains("UNJUDGED")
                && line.contains("busy Mac: 42.0 runnable threads"))
        );
    }

    #[test]
    fn load_verdict_check_all_case_stopped_again_while_quiet_fails() {
        let mut rerun = ScriptedRerun::default().with(&full(STOPPED), 30.0, true, false);
        let (code, _) = check_all(
            &[(STOPPED, 10.0, Ended::Stopped)],
            &mut rerun,
            &mut FixedLoad::quiet(),
        );
        assert_eq!(code, 1);
    }

    #[test]
    fn load_verdict_check_all_assertion_fails_and_is_not_run_again() {
        let mut rerun = ScriptedRerun::default();
        let (code, _) = check_all(
            &[
                (ASSERTED, 1.0, Ended::Assertion),
                (PASSING, 1.0, Ended::Pass),
            ],
            &mut rerun,
            &mut FixedLoad::busy(),
        );
        assert_eq!(code, 1);
        assert_eq!(rerun.started, Vec::<(String, usize)>::new());
    }

    #[test]
    fn load_verdict_check_all_busy_stop_and_assertion_together_fail() {
        let mut rerun = ScriptedRerun::default().with(&full(STOPPED), 30.0, true, false);
        let (code, _) = check_all(
            &[
                (STOPPED, 10.0, Ended::Stopped),
                (ASSERTED, 1.0, Ended::Assertion),
            ],
            &mut rerun,
            &mut FixedLoad::busy(),
        );
        assert_eq!(code, 1);
        // A busy stop in one pass and a failed step elsewhere also fail the command.
        let mut record = CheckRecord::for_command(true, true, false);
        let mut rerun = ScriptedRerun::default().with(&full(STOPPED), 30.0, true, false);
        let times = junit_times(&report(&[(STOPPED, 10.0, Ended::Stopped)]));
        let step = record.finish_workspace(
            false,
            Err("exit status: 100".into()),
            times,
            &mut rerun,
            &mut FixedLoad::busy(),
        );
        assert!(step.is_ok());
        assert!(record.exit(Err("clippy: exit status: 101".into())).is_err());
    }

    #[test]
    fn load_verdict_check_all_run_with_no_stop_measures_nothing() {
        let mut rerun = ScriptedRerun::default();
        let mut probe = FixedLoad::busy();
        let (code, record) = check_all(&[(PASSING, 1.0, Ended::Pass)], &mut rerun, &mut probe);
        assert_eq!(code, 0);
        assert_eq!(probe.samples, 0);
        assert_eq!(record.retried.len(), 0);
    }

    #[test]
    fn load_verdict_check_all_has_no_device_and_its_merge_twin_keeps_its_retry() {
        // `./dev check-all` opens no device, so it has no unavailable-device verdict; its exit 75
        // for a slot not granted is the admission's. `./dev check` keeps its processor-time retry.
        let check = CheckRecord::for_command(false, true, false);
        assert!(!matches!(check.rerun_limit, super::RerunLimit::Workspace));
        assert_eq!(check.exit(Ok(())).unwrap(), 0);
    }

    #[test]
    fn merge_tier_trim_never_dispatches_guard_controls_in_merge_check_and_keeps_them_in_check_all()
    {
        use crate::{
            check_schedule::Step,
            selection::steps::{Part, Selection},
        };
        use std::collections::BTreeMap;

        let all_steps = Selection::All("shared input".to_owned());
        let control_parts = Selection::Parts(BTreeMap::from([
            (Part::Profile2dCheck, "scripts/sim2d_profile.py".to_owned()),
            (
                Part::Profile2dControls,
                "scripts/sim2d_profile.py".to_owned(),
            ),
            (Part::SdkSurfaceCheck, "scripts/sdk_surface.py".to_owned()),
            (
                Part::SdkSurfaceControls,
                "scripts/sdk_surface.py".to_owned(),
            ),
        ]));
        let controls_only = Selection::Parts(BTreeMap::from([
            (Part::Profile2dControls, "controls only".to_owned()),
            (Part::SdkSurfaceControls, "controls only".to_owned()),
        ]));

        for selection in [&all_steps, &control_parts, &controls_only] {
            for (check, controls) in [
                (Part::Profile2dCheck, Part::Profile2dControls),
                (Part::SdkSurfaceCheck, Part::SdkSurfaceControls),
            ] {
                let merge = super::guard_actions(selection, check, controls, false, false);
                assert!(
                    !merge
                        .iter()
                        .any(|(_, action, active)| *action == "controls" && *active),
                    "merge check must never dispatch controls: {merge:?}"
                );
                let main = super::guard_actions(selection, check, controls, true, true);
                let action = if check == Part::Profile2dCheck {
                    "check-merge"
                } else {
                    "check"
                };
                assert_eq!(merge[0], (check, action, selection.runs(check)));
                assert_eq!(main[0], (check, "check", selection.runs(check)));
                assert!(
                    main.iter()
                        .any(|(_, action, active)| *action == "controls" && *active),
                    "check-all must dispatch controls: {main:?}"
                );
            }
        }
        assert!(all_steps.runs_step_for(Step::Profile2d, false));
        assert!(all_steps.runs_step_for(Step::SdkSurface, false));
        assert!(!controls_only.runs_step_for(Step::Profile2d, false));
        assert!(!controls_only.runs_step_for(Step::SdkSurface, false));
        assert!(controls_only.runs_step_for(Step::Profile2d, true));
        assert!(controls_only.runs_step_for(Step::SdkSurface, true));
    }

    #[test]
    fn merge_tier_trim_deduplicates_shape_suites_when_repo_check_runs_and_verifies_load_tests() {
        use crate::selection::suites::Selection;
        use std::collections::BTreeSet;

        let runnable: Vec<String> = [
            "test_game_rules.py",
            "test_repo_check.py",
            "test_shape_ratchet.py",
            "test_shape_rules.py",
            "test_other.py",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();

        for suite in [
            "test_merge_verify.py",
            "test_module_build_cache.py",
            "test_verification_admission.py",
            "test_merge_window.py",
            "test_exact_baselines.py",
            "test_game_rules.py",
        ] {
            assert!(crate::selection::suites::main_only(suite));
        }
        assert!(!crate::selection::suites::main_only(
            "test_background_launch.py"
        ));
        assert!(!crate::selection::suites::main_only("test_repo_check.py"));

        // Under Selection::All, test_repo_check.py runs and the two embedded shape suites do not.
        let all = super::selected_script_suites(&runnable, &Selection::All("whole".to_owned()));
        assert_eq!(all, ["test_repo_check.py", "test_other.py"]);

        // When test_repo_check.py is selected alongside both shape suites, neither runs twice.
        let with_repo = super::selected_script_suites(
            &runnable,
            &Selection::Suites(BTreeSet::from([
                "test_repo_check.py".to_owned(),
                "test_shape_rules.py".to_owned(),
                "test_shape_ratchet.py".to_owned(),
            ])),
        );
        assert_eq!(with_repo, ["test_repo_check.py"]);

        // Without test_repo_check.py, each shape suite still runs standalone.
        let rules_only = super::selected_script_suites(
            &runnable,
            &Selection::Suites(BTreeSet::from(["test_shape_rules.py".to_owned()])),
        );
        assert_eq!(rules_only, ["test_shape_rules.py"]);

        let ratchet_only = super::selected_script_suites(
            &runnable,
            &Selection::Suites(BTreeSet::from(["test_shape_ratchet.py".to_owned()])),
        );
        assert_eq!(ratchet_only, ["test_shape_ratchet.py"]);

        // Hold the skip to scripts/test_repo_check.py's load_tests actually loading both modules.
        let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let source = std::fs::read_to_string(repo_root.join("scripts/test_repo_check.py"))
            .expect("read scripts/test_repo_check.py");
        let load_tests_body = source
            .split("def load_tests(")
            .nth(1)
            .expect("scripts/test_repo_check.py must define load_tests");
        assert!(
            load_tests_body.contains("test_shape_rules")
                && load_tests_body.contains("test_shape_ratchet")
                && load_tests_body.contains("loadTestsFromModule"),
            "scripts/test_repo_check.py load_tests must load test_shape_rules and test_shape_ratchet"
        );
    }
}
