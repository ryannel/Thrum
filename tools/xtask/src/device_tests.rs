//! Workspace device-test inventory, touched-crate selection and `./dev gpu-tests` runner
//! (GATE-TIME WP29).

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    error::Error,
    io::Write,
    path::Path,
    process::Command,
    time::Instant,
};

use crate::{
    DRAW_PROBE_TESTS, NEXTEST_STORE,
    nextest::{self, TestTime},
    selection::{Graph, MAIN_BRANCH},
};

/// Tracked workspace test inventory, populated by GATE-TIME WP28.
pub(crate) const INVENTORY_PATH: &str = ".config/device-tests.tsv";

/// Exit code for an unjudged run (EX_TEMPFAIL), such as an unavailable GPU device.
/// Orchestrate's main-branch check scheduler preserves the last pass and leaves the run due.
pub(crate) const EXIT_UNJUDGED: u8 = 75;

/// One exact Nextest case identity (`<binary_id> <case_name>`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TestCase {
    pub(crate) binary: String,
    pub(crate) name: String,
}

impl TestCase {
    pub(crate) fn package(&self) -> &str {
        self.binary
            .split_once("::")
            .map_or(self.binary.as_str(), |(package, _)| package)
    }

    pub(crate) fn full_name(&self) -> String {
        format!("{} {}", self.binary, self.name)
    }
}

/// Parsed `.config/device-tests.tsv` for the workspace and draw-probe execution variants.
#[derive(Debug, Default, Clone)]
pub(crate) struct Inventory {
    workspace: BTreeMap<TestCase, bool>,
    draw_probe: BTreeMap<TestCase, bool>,
}

impl Inventory {
    pub(crate) fn read(root: &Path) -> Result<Self, Box<dyn Error>> {
        let text = std::fs::read_to_string(root.join(INVENTORY_PATH))?;
        Ok(Self::parse(&text)?)
    }

    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let mut inventory = Self::default();
        for (index, line) in text.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            let [binary, name, requirement, variants, source] = fields.as_slice() else {
                return Err(format!(
                    "{INVENTORY_PATH}:{}: expected 5 tab-separated fields",
                    index + 1
                ));
            };
            if fields
                .iter()
                .any(|field| field.is_empty() || *field != field.trim())
            {
                return Err(format!(
                    "{INVENTORY_PATH}:{}: empty or padded field",
                    index + 1
                ));
            }
            let _ = source;
            let device = match *requirement {
                "device" => true,
                "cpu" => false,
                other => {
                    return Err(format!(
                        "{INVENTORY_PATH}:{}: invalid requirement {other:?}",
                        index + 1
                    ));
                }
            };
            let case = TestCase {
                binary: (*binary).to_owned(),
                name: (*name).to_owned(),
            };
            for variant in variants.split(", ") {
                let target = match variant {
                    "workspace" => &mut inventory.workspace,
                    "draw-probe" => &mut inventory.draw_probe,
                    _ => continue,
                };
                if target.insert(case.clone(), device).is_some() {
                    return Err(format!(
                        "{INVENTORY_PATH}:{}: duplicate classification for {variant} {}",
                        index + 1,
                        case.full_name()
                    ));
                }
            }
        }
        Ok(inventory)
    }

    /// Sorted workspace-variant cases matching `device` (`true` = GPU, `false` = CPU),
    /// optionally restricted to `packages`.
    pub(crate) fn workspace_cases(
        &self,
        device: bool,
        packages: Option<&BTreeSet<String>>,
    ) -> Vec<TestCase> {
        select_cases(&self.workspace, device, packages)
    }

    /// Sorted draw-probe-variant cases matching `device`, optionally restricted to `packages`.
    pub(crate) fn draw_probe_cases(
        &self,
        device: bool,
        packages: Option<&BTreeSet<String>>,
    ) -> Vec<TestCase> {
        select_cases(&self.draw_probe, device, packages)
    }
}

fn select_cases(
    entries: &BTreeMap<TestCase, bool>,
    device: bool,
    packages: Option<&BTreeSet<String>>,
) -> Vec<TestCase> {
    entries
        .iter()
        .filter(|(case, is_device)| {
            **is_device == device && packages.is_none_or(|allowed| allowed.contains(case.package()))
        })
        .map(|(case, _)| case.clone())
        .collect()
}

/// Exact Nextest `-E <filter>` arguments for `cases`, grouped one `-E` per binary ID.
/// Multiple `-E` flags are OR'd by cargo-nextest while keeping every argument compact and exact.
pub(crate) fn nextest_filter_args(cases: &[TestCase]) -> Vec<String> {
    let mut by_binary: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for case in cases {
        by_binary
            .entry(case.binary.as_str())
            .or_default()
            .push(case.name.as_str());
    }
    let mut args = Vec::with_capacity(by_binary.len() * 2);
    for (binary, names) in by_binary {
        let filter = if names.len() == 1 {
            format!("binary_id(={binary}) & test(={})", names[0])
        } else {
            let joined = names
                .iter()
                .map(|name| format!("test(={name})"))
                .collect::<Vec<_>>()
                .join(" | ");
            format!("binary_id(={binary}) & ({joined})")
        };
        args.push("-E".to_owned());
        args.push(filter);
    }
    args
}

/// Parsed CLI options for `./dev gpu-tests`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CliOptions {
    pub(crate) workspace: bool,
    pub(crate) changed: bool,
    pub(crate) packages: BTreeSet<String>,
    pub(crate) list_only: bool,
}

pub(crate) fn parse_cli(args: &[String]) -> Result<CliOptions, String> {
    let mut options = CliOptions {
        workspace: false,
        changed: false,
        packages: BTreeSet::new(),
        list_only: false,
    };
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--workspace" => options.workspace = true,
            "--changed" => options.changed = true,
            "--list" | "--manifest" => options.list_only = true,
            "-p" | "--package" => {
                let Some(package) = args.get(index + 1) else {
                    return Err(format!(
                        "missing package name after {}; usage: ./dev gpu-tests (--workspace | --changed | -p <package>...) [--list]",
                        args[index]
                    ));
                };
                if package.starts_with('-') {
                    return Err(format!(
                        "expected a package name after {}, got {package:?}",
                        args[index]
                    ));
                }
                options.packages.insert(package.clone());
                index += 1;
            }
            other if other.starts_with("--package=") => {
                let package = other.trim_start_matches("--package=");
                if package.is_empty() {
                    return Err("empty package name in --package=".to_owned());
                }
                options.packages.insert(package.to_owned());
            }
            other => {
                return Err(format!(
                    "unknown gpu-tests option {other:?}; usage: ./dev gpu-tests (--workspace | --changed | -p <package>...) [--list]"
                ));
            }
        }
        index += 1;
    }
    if options.workspace && (options.changed || !options.packages.is_empty()) {
        return Err("--workspace cannot be combined with --changed or -p <package>".to_owned());
    }
    if !options.workspace && !options.changed && options.packages.is_empty() {
        return Err(
            "gpu-tests requires --workspace, --changed, or at least one -p <package>".to_owned(),
        );
    }
    Ok(options)
}

/// Directly touched workspace packages for `--changed`, without reverse-dependency closure.
/// Uses `--no-renames` so moved files include both their old and new owning packages.
pub(crate) fn touched_packages_for_paths(
    graph: &Graph,
    paths: &[String],
) -> BTreeMap<String, String> {
    let mut touched = BTreeMap::new();
    for path in paths {
        if let Some(package) = graph.owner(path) {
            touched
                .entry(package.name.clone())
                .or_insert_with(|| format!("directly touched by {path}"));
        }
    }
    touched
}

fn changed_paths_for_gpu(dir: &Path, main: &str) -> Result<(String, Vec<String>), String> {
    let run_git = |args: &[&str]| -> Result<Vec<u8>, String> {
        let output = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .map_err(|error| format!("git did not start: {error}"))?;
        if !output.status.success() {
            return Err(format!(
                "git {} failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        Ok(output.stdout)
    };
    let nul_paths = |bytes: &[u8]| -> Vec<String> {
        bytes
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty())
            .map(|path| String::from_utf8_lossy(path).into_owned())
            .collect()
    };
    let base_bytes = run_git(&["merge-base", "HEAD", main])?;
    let base = String::from_utf8_lossy(&base_bytes).trim().to_owned();
    let mut paths: BTreeSet<String> = nul_paths(&run_git(&[
        "diff",
        "--name-only",
        "--no-renames",
        "-z",
        &base,
        "--",
    ])?)
    .into_iter()
    .collect();
    paths.extend(nul_paths(&run_git(&[
        "ls-files",
        "--others",
        "--exclude-standard",
        "-z",
    ])?));
    Ok((base, paths.into_iter().collect()))
}

/// What `./dev gpu-tests` will dispatch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DispatchManifest {
    pub(crate) scope: String,
    pub(crate) packages: Option<BTreeMap<String, String>>,
    pub(crate) workspace: Vec<TestCase>,
    pub(crate) draw_probe: Vec<TestCase>,
}

impl DispatchManifest {
    pub(crate) fn total_cases(&self) -> usize {
        self.workspace.len() + self.draw_probe.len()
    }

    pub(crate) fn write_manifest(&self, out: &mut impl Write) -> std::io::Result<()> {
        writeln!(out, "gpu-tests scope: {}", self.scope)?;
        if let Some(packages) = &self.packages {
            if packages.is_empty() {
                writeln!(out, "gpu-tests selected packages: none")?;
            } else {
                writeln!(
                    out,
                    "gpu-tests selected packages ({}): {}",
                    packages.len(),
                    packages.keys().cloned().collect::<Vec<_>>().join(", ")
                )?;
                for (package, reason) in packages {
                    writeln!(out, "  package {package}: {reason}")?;
                }
            }
        }
        writeln!(
            out,
            "gpu-tests manifest: {} workspace device cases, {} draw-probe device cases ({} total)",
            self.workspace.len(),
            self.draw_probe.len(),
            self.total_cases()
        )?;
        for case in &self.workspace {
            writeln!(out, "  manifest\tworkspace\t{}\t{}", case.binary, case.name)?;
        }
        for case in &self.draw_probe {
            writeln!(
                out,
                "  manifest\tdraw-probe\t{}\t{}",
                case.binary, case.name
            )?;
        }
        Ok(())
    }
}

pub(crate) fn build_manifest(
    root: &Path,
    inventory: &Inventory,
    graph: &Graph,
    options: &CliOptions,
) -> Result<DispatchManifest, String> {
    let known: BTreeSet<&str> = graph.packages.iter().map(|pkg| pkg.name.as_str()).collect();
    for package in &options.packages {
        if !known.contains(package.as_str()) {
            return Err(format!("unknown workspace package {package:?}"));
        }
    }
    if options.workspace {
        return Ok(DispatchManifest {
            scope: "workspace".to_owned(),
            packages: None,
            workspace: inventory.workspace_cases(true, None),
            draw_probe: inventory.draw_probe_cases(true, None),
        });
    }
    let mut selected = BTreeMap::new();
    let mut scope_parts = Vec::new();
    if options.changed {
        let (base, paths) = changed_paths_for_gpu(root, MAIN_BRANCH)?;
        scope_parts.push(format!(
            "changed (merge-base {} with {MAIN_BRANCH}, {} paths)",
            base.get(..12).unwrap_or(&base),
            paths.len()
        ));
        for (package, reason) in touched_packages_for_paths(graph, &paths) {
            selected.insert(package, reason);
        }
    }
    if !options.packages.is_empty() {
        scope_parts.push(format!(
            "packages ({})",
            options
                .packages
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        ));
        for package in &options.packages {
            selected
                .entry(package.clone())
                .or_insert_with(|| "explicit -p selection".to_owned());
        }
    }
    let package_set: BTreeSet<String> = selected.keys().cloned().collect();
    Ok(DispatchManifest {
        scope: scope_parts.join(" + "),
        packages: Some(selected),
        workspace: inventory.workspace_cases(true, Some(&package_set)),
        draw_probe: inventory.draw_probe_cases(true, Some(&package_set)),
    })
}

/// Checks whether a GPU device is available on this host before dispatching GPU tests.
/// Setting `THRUM_GPU_AVAILABLE=0` (or `false`/`none`) simulates unavailable hardware.
fn check_device_available() -> Result<(), String> {
    if let Ok(value) = env::var("THRUM_GPU_AVAILABLE") {
        let lowered = value.trim().to_ascii_lowercase();
        if matches!(lowered.as_str(), "0" | "false" | "no" | "none" | "off") {
            return Err(format!("THRUM_GPU_AVAILABLE={value:?}"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        let output = Command::new("/usr/sbin/ioreg")
            .args(["-r", "-c", "IOAccelerator", "-d", "1"])
            .output()
            .map_err(|error| format!("IOAccelerator probe failed to start: {error}"))?;
        if !output.status.success() {
            return Err(format!("IOAccelerator probe exited with {}", output.status));
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        if !stdout.contains("+-o ") {
            return Err("no active macOS IOAccelerator GPU device found".to_owned());
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CaseOutcome {
    Pass,
    Fail,
    Timeout,
    Skipped,
    Missing,
}

impl CaseOutcome {
    fn label(&self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "FAIL",
            Self::Timeout => "TIMEOUT",
            Self::Skipped => "SKIPPED",
            Self::Missing => "MISSING",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct CaseVerdict {
    pub(crate) variant: &'static str,
    pub(crate) case: TestCase,
    pub(crate) outcome: CaseOutcome,
    pub(crate) seconds: Option<f64>,
}

#[derive(Debug, Default)]
pub(crate) struct PassReconciliation {
    pub(crate) verdicts: Vec<CaseVerdict>,
    pub(crate) unexpected: Vec<String>,
    pub(crate) passed: usize,
    pub(crate) failed: usize,
    pub(crate) timed_out: usize,
    pub(crate) skipped: usize,
    pub(crate) missing: usize,
}

impl PassReconciliation {
    pub(crate) fn all_passed(&self) -> bool {
        self.failed == 0
            && self.timed_out == 0
            && self.skipped == 0
            && self.missing == 0
            && self.unexpected.is_empty()
    }
}

/// Reconciles Nextest's JUnit XML against the expected manifest for one execution variant.
/// Any `thrum-gpu-skip:` in a case's captured output is treated as `Skipped` (non-passing).
pub(crate) fn reconcile_junit(
    variant: &'static str,
    expected: &[TestCase],
    xml: &str,
) -> PassReconciliation {
    let mut observed: BTreeMap<String, (TestTime, bool)> = BTreeMap::new();
    for (time, gpu_skipped) in nextest::junit_cases_with_skip(xml) {
        observed.insert(time.name.clone(), (time, gpu_skipped));
    }
    let mut result = PassReconciliation::default();
    let mut matched = BTreeSet::new();
    for case in expected {
        let full = case.full_name();
        if let Some((time, gpu_skipped)) = observed.get(&full) {
            matched.insert(full);
            let outcome = if time.timed_out {
                result.timed_out += 1;
                CaseOutcome::Timeout
            } else if *gpu_skipped {
                result.skipped += 1;
                CaseOutcome::Skipped
            } else if time.failed {
                result.failed += 1;
                CaseOutcome::Fail
            } else {
                result.passed += 1;
                CaseOutcome::Pass
            };
            result.verdicts.push(CaseVerdict {
                variant,
                case: case.clone(),
                outcome,
                seconds: Some(time.seconds),
            });
        } else {
            result.missing += 1;
            result.verdicts.push(CaseVerdict {
                variant,
                case: case.clone(),
                outcome: CaseOutcome::Missing,
                seconds: None,
            });
        }
    }
    for name in observed.keys() {
        if !matched.contains(name) {
            result.unexpected.push(name.clone());
        }
    }
    result
}

fn validate_draw_probe_list(root: &Path, inventory: &Inventory) -> Result<(), String> {
    let text = std::fs::read_to_string(root.join(DRAW_PROBE_TESTS))
        .map_err(|error| format!("reading {DRAW_PROBE_TESTS}: {error}"))?;
    let expected: BTreeSet<String> = text
        .lines()
        .filter_map(|line| {
            let name = line.split('#').next()?.trim();
            (!name.is_empty()).then(|| name.to_owned())
        })
        .collect();
    let actual: BTreeSet<String> = inventory
        .draw_probe_cases(true, None)
        .into_iter()
        .map(|case| case.name)
        .collect();
    if expected != actual {
        return Err(format!(
            "{INVENTORY_PATH} draw-probe device cases ({actual:?}) disagree with {DRAW_PROBE_TESTS} ({expected:?})"
        ));
    }
    Ok(())
}

/// Entry point for `./dev gpu-tests`. Returns a process exit code (`0` pass, `1` failure,
/// `75` unjudged when the required GPU device is unavailable).
pub(crate) fn run(root: &Path, args: &[String]) -> Result<u8, Box<dyn Error>> {
    let started = Instant::now();
    let options = parse_cli(args)?;
    let inventory = Inventory::read(root)?;
    validate_draw_probe_list(root, &inventory)?;
    let graph = Graph::read()?;
    let manifest = build_manifest(root, &inventory, &graph, &options)?;

    {
        let mut out = std::io::stdout().lock();
        manifest.write_manifest(&mut out)?;
    }
    if options.list_only {
        return Ok(0);
    }
    if manifest.total_cases() == 0 {
        writeln!(
            std::io::stdout().lock(),
            "gpu-tests: 0 selected device cases; nothing to run ({:.1} s)",
            started.elapsed().as_secs_f64()
        )?;
        return Ok(0);
    }

    if let Err(reason) = check_device_available() {
        writeln!(
            std::io::stderr().lock(),
            "gpu-tests: required GPU device unavailable ({reason}); withholding pass for {} selected device case(s)",
            manifest.total_cases()
        )?;
        return Ok(EXIT_UNJUDGED);
    }

    crate::require_nextest()?;
    let store = root.join(NEXTEST_STORE);
    let mut all_ok = true;
    let mut total_passed = 0usize;
    let mut total_failed = 0usize;
    let mut total_timed_out = 0usize;
    let mut total_skipped = 0usize;
    let mut total_missing = 0usize;
    let mut total_unexpected = 0usize;
    let mut all_verdicts = Vec::new();

    if !manifest.workspace.is_empty() {
        let mut nextest_args = vec!["--workspace".to_owned()];
        nextest_args.extend(nextest_filter_args(&manifest.workspace));
        nextest_args.push("--no-tests=fail".to_owned());
        let arg_refs: Vec<&str> = nextest_args.iter().map(String::as_str).collect();
        let (ran, xml) = nextest::run_gpu_nextest(&store, "gpu-tests", &arg_refs)?;
        let rec = reconcile_junit("workspace", &manifest.workspace, &xml);
        if ran.is_err() || !rec.all_passed() {
            all_ok = false;
        }
        total_passed += rec.passed;
        total_failed += rec.failed;
        total_timed_out += rec.timed_out;
        total_skipped += rec.skipped;
        total_missing += rec.missing;
        total_unexpected += rec.unexpected.len();
        all_verdicts.extend(rec.verdicts);
        if !rec.unexpected.is_empty() {
            writeln!(
                std::io::stderr().lock(),
                "gpu-tests: unexpected workspace cases ran: {}",
                rec.unexpected.join(", ")
            )?;
        }
    }

    if !manifest.draw_probe.is_empty() {
        let mut nextest_args = vec![
            "-p".to_owned(),
            "v1-game".to_owned(),
            "--features".to_owned(),
            "draw-probe".to_owned(),
            "--test".to_owned(),
            "cooked_assets_gpu".to_owned(),
        ];
        nextest_args.extend(nextest_filter_args(&manifest.draw_probe));
        nextest_args.push("--no-tests=fail".to_owned());
        let arg_refs: Vec<&str> = nextest_args.iter().map(String::as_str).collect();
        let (ran, xml) = nextest::run_gpu_nextest(&store, "gpu-tests", &arg_refs)?;
        let rec = reconcile_junit("draw-probe", &manifest.draw_probe, &xml);
        if ran.is_err() || !rec.all_passed() {
            all_ok = false;
        }
        total_passed += rec.passed;
        total_failed += rec.failed;
        total_timed_out += rec.timed_out;
        total_skipped += rec.skipped;
        total_missing += rec.missing;
        total_unexpected += rec.unexpected.len();
        all_verdicts.extend(rec.verdicts);
        if !rec.unexpected.is_empty() {
            writeln!(
                std::io::stderr().lock(),
                "gpu-tests: unexpected draw-probe cases ran: {}",
                rec.unexpected.join(", ")
            )?;
        }
    }

    {
        let mut out = std::io::stdout().lock();
        writeln!(
            out,
            "\ngpu-tests verdicts ({} selected):",
            manifest.total_cases()
        )?;
        for verdict in &all_verdicts {
            let timing = verdict
                .seconds
                .map_or_else(|| "     -  ".to_owned(), |s| format!("{s:>6.2} s"));
            writeln!(
                out,
                "  {:<7}  {timing}  {:<10}  {} {}",
                verdict.outcome.label(),
                verdict.variant,
                verdict.case.binary,
                verdict.case.name
            )?;
        }
        writeln!(
            out,
            "gpu-tests summary: {total_passed} passed, {total_failed} failed, {total_timed_out} timed out, \
             {total_skipped} skipped, {total_missing} missing, {total_unexpected} unexpected \
             ({} selected, {:.1} s wall)",
            manifest.total_cases(),
            started.elapsed().as_secs_f64()
        )?;
    }

    Ok(u8::from(!all_ok))
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, path::Path};

    use super::{
        CaseOutcome, CliOptions, Inventory, TestCase, nextest_filter_args, parse_cli,
        reconcile_junit, touched_packages_for_paths,
    };
    use crate::selection::{Graph, Package};

    fn sample_graph() -> Graph {
        let pkg = |name: &str, folder: &str, deps: &[&str]| Package {
            name: name.into(),
            folder: folder.into(),
            dependencies: deps.iter().map(|d| (*d).into()).collect(),
        };
        Graph {
            packages: vec![
                pkg("thrum-core", "crates/thrum-core", &[]),
                pkg("thrum-render", "crates/thrum-render", &["thrum-core"]),
                pkg(
                    "thrum-asset-gpu",
                    "crates/thrum-asset-gpu",
                    &["thrum-render"],
                ),
                pkg("water-scene", "examples/water", &["thrum-render"]),
                pkg(
                    "v1-game",
                    "examples/v1-game",
                    &["thrum-asset-gpu", "thrum-render"],
                ),
            ],
        }
    }

    fn sample_inventory() -> Inventory {
        Inventory::parse(concat!(
            "# header\n",
            "thrum-core\tclock::ticks\tcpu\tworkspace\tcrates/thrum-core/src/lib.rs\n",
            "thrum-asset-gpu::it\tdrawn_publication::reloads\tdevice\tworkspace, feature:thrum-asset-gpu:draw-probe\tcrates/thrum-asset-gpu/tests/it.rs\n",
            "thrum-asset-gpu::it\twgsl_records::layout\tcpu\tworkspace\tcrates/thrum-asset-gpu/tests/it.rs\n",
            "water-scene::foam_scene_gpu\twind_sweep\tdevice\tworkspace\texamples/water/tests/foam_scene_gpu.rs\n",
            "water-scene::foam_scene_gpu\tten_minutes\tdevice\tignored:workspace, long:water-scene:foam_scene_gpu:release\texamples/water/tests/foam_scene_gpu.rs\n",
            "v1-game::cooked_assets_gpu\ta_fetched_edit\tdevice\tworkspace, draw-probe\texamples/v1-game/tests/cooked_assets_gpu.rs\n",
        ))
        .unwrap()
    }

    #[test]
    fn inventory_partitions_workspace_and_draw_probe_without_overlap() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let inventory = Inventory::read(&root).expect("read .config/device-tests.tsv");
        let gpu_ws: BTreeSet<_> = inventory.workspace_cases(true, None).into_iter().collect();
        let cpu_ws: BTreeSet<_> = inventory.workspace_cases(false, None).into_iter().collect();
        let gpu_dp: BTreeSet<_> = inventory.draw_probe_cases(true, None).into_iter().collect();
        let cpu_dp: BTreeSet<_> = inventory
            .draw_probe_cases(false, None)
            .into_iter()
            .collect();

        assert!(!gpu_ws.is_empty());
        assert!(!cpu_ws.is_empty());
        assert!(gpu_ws.is_disjoint(&cpu_ws));
        assert_eq!(gpu_dp.len(), 4);
        assert!(cpu_dp.is_empty());
        super::validate_draw_probe_list(&root, &inventory).expect("draw-probe list matches");
    }

    #[test]
    fn package_selection_filters_workspace_and_draw_probe_cases() {
        let inv = sample_inventory();
        let two: BTreeSet<String> = ["water-scene", "thrum-asset-gpu"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let ws = inv.workspace_cases(true, Some(&two));
        let names: Vec<String> = ws.iter().map(TestCase::full_name).collect();
        assert_eq!(
            names,
            [
                "thrum-asset-gpu::it drawn_publication::reloads",
                "water-scene::foam_scene_gpu wind_sweep",
            ]
        );
        // Draw-probe belongs to v1-game and is not selected for water-scene + thrum-asset-gpu.
        assert_eq!(inv.draw_probe_cases(true, Some(&two)), []);

        let game: BTreeSet<String> = ["v1-game".to_owned()].into_iter().collect();
        assert_eq!(inv.draw_probe_cases(true, Some(&game)).len(), 1);
        assert_eq!(inv.workspace_cases(true, Some(&BTreeSet::new())), []);
    }

    #[test]
    fn touched_packages_take_direct_owners_including_both_sides_of_a_move() {
        let graph = sample_graph();
        // Direct touch on thrum-core does NOT expand to reverse dependents (thrum-render, v1-game).
        let core = touched_packages_for_paths(&graph, &["crates/thrum-core/src/lib.rs".into()]);
        assert_eq!(core.keys().cloned().collect::<Vec<_>>(), ["thrum-core"]);

        // Move from thrum-asset-gpu to water-scene yields both sides, not v1-game.
        let moved = touched_packages_for_paths(
            &graph,
            &[
                "crates/thrum-asset-gpu/src/old.rs".into(),
                "examples/water/src/new.rs".into(),
            ],
        );
        assert_eq!(
            moved.keys().cloned().collect::<Vec<_>>(),
            ["thrum-asset-gpu", "water-scene"]
        );

        // Docs-only and empty paths yield an empty touched set.
        assert!(
            touched_packages_for_paths(&graph, &["README.md".into(), "docs/plans/a.md".into()])
                .is_empty()
        );
        assert!(touched_packages_for_paths(&graph, &[]).is_empty());
    }

    #[test]
    fn cli_parsing_validates_modes_and_repeatable_packages() {
        let to_vec = |items: &[&str]| items.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            parse_cli(&to_vec(&["--workspace"])).unwrap(),
            CliOptions {
                workspace: true,
                changed: false,
                packages: BTreeSet::new(),
                list_only: false,
            }
        );
        assert_eq!(
            parse_cli(&to_vec(&[
                "-p",
                "water-scene",
                "-p",
                "thrum-asset-gpu",
                "--list"
            ]))
            .unwrap(),
            CliOptions {
                workspace: false,
                changed: false,
                packages: ["water-scene", "thrum-asset-gpu"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
                list_only: true,
            }
        );
        assert!(parse_cli(&to_vec(&[])).is_err());
        assert!(parse_cli(&to_vec(&["--workspace", "--changed"])).is_err());
        assert!(parse_cli(&to_vec(&["--workspace", "-p", "water-scene"])).is_err());
    }

    #[test]
    fn filter_args_group_exact_cases_by_binary() {
        let cases = vec![
            TestCase {
                binary: "pkg::it".into(),
                name: "a::one".into(),
            },
            TestCase {
                binary: "pkg::it".into(),
                name: "b::two".into(),
            },
            TestCase {
                binary: "other".into(),
                name: "solo".into(),
            },
        ];
        assert_eq!(
            nextest_filter_args(&cases),
            [
                "-E",
                "binary_id(=other) & test(=solo)",
                "-E",
                "binary_id(=pkg::it) & (test(=a::one) | test(=b::two))",
            ]
        );
    }

    #[test]
    fn reconcile_junit_catches_skips_failures_timeouts_missing_and_unexpected() {
        let expected = vec![
            TestCase {
                binary: "p::b".into(),
                name: "ok_case".into(),
            },
            TestCase {
                binary: "p::b".into(),
                name: "skip_case".into(),
            },
            TestCase {
                binary: "p::b".into(),
                name: "fail_case".into(),
            },
            TestCase {
                binary: "p::b".into(),
                name: "missing_case".into(),
            },
        ];
        let xml = r#"<testsuites><testsuite name="p::b">
<testcase name="ok_case" classname="p::b" time="0.5"><system-out>ok</system-out></testcase>
<testcase name="skip_case" classname="p::b" time="0.1"><system-err>thrum-gpu-skip: skip_case: adapter unavailable</system-err></testcase>
<testcase name="fail_case" classname="p::b" time="0.2"><failure type="test failure"/></testcase>
<testcase name="extra_case" classname="p::b" time="0.1"/>
</testsuite></testsuites>"#;
        let rec = reconcile_junit("workspace", &expected, xml);
        assert!(!rec.all_passed());
        assert_eq!(rec.passed, 1);
        assert_eq!(rec.skipped, 1);
        assert_eq!(rec.failed, 1);
        assert_eq!(rec.missing, 1);
        assert_eq!(rec.unexpected, ["p::b extra_case"]);
        let outcomes: Vec<_> = rec.verdicts.iter().map(|v| v.outcome.clone()).collect();
        assert_eq!(
            outcomes,
            [
                CaseOutcome::Pass,
                CaseOutcome::Skipped,
                CaseOutcome::Fail,
                CaseOutcome::Missing
            ]
        );
    }
}
