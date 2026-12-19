//! Workspace device-test inventory, touched-crate selection, short shared-crate checks and
//! `./dev gpu-tests` runner (GATE-TIME WP29 and WP30).

pub(crate) mod proof;
mod short;

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    error::Error,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

use crate::{
    DRAW_PROBE_TESTS, NEXTEST_STORE,
    load_verdict::{self, MacProbe, NextestRerun, Probe, Rerun, Stopped, Verdict},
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

#[derive(Debug, Clone, Copy)]
pub(crate) struct Classification {
    pub(crate) device: bool,
    pub(crate) ignored: bool,
}

/// Parsed `.config/device-tests.tsv` for the workspace, draw-probe and ignored device variants.
#[derive(Debug, Default, Clone)]
pub(crate) struct Inventory {
    variants: BTreeMap<String, BTreeMap<TestCase, Classification>>,
    ignored_device: BTreeSet<TestCase>,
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
                let ignored = variant.starts_with("ignored:");
                if ignored && device {
                    inventory.ignored_device.insert(case.clone());
                }
                let variant = variant.strip_prefix("ignored:").unwrap_or(variant);
                let target = inventory.variants.entry(variant.into()).or_default();
                if target
                    .insert(case.clone(), Classification { device, ignored })
                    .is_some()
                {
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

    /// Ignored cases classified as requiring a device (e.g. SDK sprite appearance diagnostic).
    pub(crate) fn ignored_device_cases(&self) -> &BTreeSet<TestCase> {
        &self.ignored_device
    }

    /// Sorted workspace-variant cases matching `device` (`true` = GPU, `false` = CPU),
    /// optionally restricted to `packages`.
    pub(crate) fn workspace_cases(
        &self,
        device: bool,
        packages: Option<&BTreeSet<String>>,
    ) -> Vec<TestCase> {
        self.select_cases("workspace", device, packages)
    }

    /// Sorted draw-probe-variant cases matching `device`, optionally restricted to `packages`.
    pub(crate) fn draw_probe_cases(
        &self,
        device: bool,
        packages: Option<&BTreeSet<String>>,
    ) -> Vec<TestCase> {
        self.select_cases("draw-probe", device, packages)
    }
    pub(crate) fn cases(
        &self,
        variant: &str,
    ) -> impl Iterator<Item = (&TestCase, &Classification)> {
        self.variants.get(variant).into_iter().flatten()
    }

    pub(crate) fn select_cases(
        &self,
        variant: &str,
        device: bool,
        packages: Option<&BTreeSet<String>>,
    ) -> Vec<TestCase> {
        self.cases(variant)
            .filter(|(case, class)| {
                !class.ignored
                    && class.device == device
                    && packages.is_none_or(|allowed| allowed.contains(case.package()))
            })
            .map(|(case, _)| case.clone())
            .collect()
    }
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
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "CLI flags mirror the independent ./dev gpu-tests options"
)]
pub(crate) struct CliOptions {
    pub(crate) workspace: bool,
    pub(crate) changed: bool,
    pub(crate) short: bool,
    pub(crate) packages: BTreeSet<String>,
    pub(crate) list_only: bool,
    pub(crate) paths_from_stdin: bool,
    pub(crate) explicit_paths: Vec<String>,
    pub(crate) record_path: Option<PathBuf>,
    pub(crate) check_proof_path: Option<PathBuf>,
    pub(crate) module: Option<String>,
    pub(crate) item_proofs: Vec<String>,
    /// Exact device cases, each `<binary-id> <case>` as cargo-nextest names it.
    pub(crate) cases: Vec<String>,
}

const USAGE: &str = "usage: ./dev gpu-tests (--workspace | --changed | --short | -p <package>... | --case '<binary-id> <case>'... | --check-proof <path>) [--paths | --path <path>...] [--list] [--record <path> [--module <MOD>] [--item-proof <text>...]]";

fn next_flag_value(args: &[String], index: usize, name: &str) -> Result<String, String> {
    let Some(value) = args.get(index + 1) else {
        return Err(format!("missing {name} after {}; {USAGE}", args[index]));
    };
    if value.starts_with('-') {
        return Err(format!(
            "expected a {name} after {}, got {value:?}",
            args[index]
        ));
    }
    Ok(value.clone())
}

pub(crate) fn parse_cli(args: &[String]) -> Result<CliOptions, String> {
    let mut options = CliOptions::default();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--workspace" => options.workspace = true,
            "--changed" => options.changed = true,
            "--short" => options.short = true,
            "--list" | "--manifest" => options.list_only = true,
            "--paths" => options.paths_from_stdin = true,
            "--path" => {
                options
                    .explicit_paths
                    .push(next_flag_value(args, index, "path")?);
                index += 1;
            }
            "--record" => {
                options.record_path = Some(PathBuf::from(next_flag_value(args, index, "path")?));
                index += 1;
            }
            "--check-proof" => {
                options.check_proof_path =
                    Some(PathBuf::from(next_flag_value(args, index, "path")?));
                index += 1;
            }
            "--module" => {
                options.module = Some(next_flag_value(args, index, "module name")?);
                index += 1;
            }
            "--item-proof" => {
                options
                    .item_proofs
                    .push(next_flag_value(args, index, "item proof")?);
                index += 1;
            }
            "--case" => {
                options.cases.push(next_flag_value(args, index, "case")?);
                index += 1;
            }
            "-p" | "--package" => {
                options
                    .packages
                    .insert(next_flag_value(args, index, "package name")?);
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
                return Err(format!("unknown gpu-tests option {other:?}; {USAGE}"));
            }
        }
        index += 1;
    }
    if options.check_proof_path.is_some() {
        if options.workspace || options.changed || options.short || !options.packages.is_empty() {
            return Err(
                "--check-proof cannot be combined with --workspace, --changed, --short or -p"
                    .to_owned(),
            );
        }
        return Ok(options);
    }
    if !options.cases.is_empty()
        && (options.workspace || options.changed || options.short || !options.packages.is_empty())
    {
        return Err(
            "--case cannot be combined with --workspace, --changed, --short or -p".to_owned(),
        );
    }
    if options.workspace && (options.changed || options.short || !options.packages.is_empty()) {
        return Err(
            "--workspace cannot be combined with --changed, --short or -p <package>".to_owned(),
        );
    }
    if options.short && (options.changed || !options.packages.is_empty()) {
        return Err("--short cannot be combined with --changed or -p <package>".to_owned());
    }
    if (options.paths_from_stdin || !options.explicit_paths.is_empty())
        && !options.short
        && !options.changed
    {
        return Err("--paths / --path requires --short or --changed".to_owned());
    }
    if !options.workspace
        && !options.changed
        && !options.short
        && options.packages.is_empty()
        && options.cases.is_empty()
    {
        return Err(format!(
            "gpu-tests requires --workspace, --changed, --short, --check-proof, or at least one -p <package>; {USAGE}"
        ));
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
    pub(crate) short_mode: bool,
    pub(crate) packages: Option<BTreeMap<String, String>>,
    pub(crate) short_reasons: BTreeMap<TestCase, Vec<String>>,
    pub(crate) workspace: Vec<TestCase>,
    pub(crate) draw_probe: Vec<TestCase>,
    pub(crate) ignored_sdk_sprite: Vec<TestCase>,
}

impl DispatchManifest {
    pub(crate) fn total_cases(&self) -> usize {
        self.workspace.len() + self.draw_probe.len() + self.ignored_sdk_sprite.len()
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
        if self.short_mode {
            writeln!(
                out,
                "gpu-tests manifest: {} short device cases ({} workspace, {} ignored-sdk-sprite)",
                self.total_cases(),
                self.workspace.len(),
                self.ignored_sdk_sprite.len()
            )?;
        } else {
            writeln!(
                out,
                "gpu-tests manifest: {} workspace device cases, {} draw-probe device cases ({} total)",
                self.workspace.len(),
                self.draw_probe.len(),
                self.total_cases()
            )?;
        }
        for case in &self.workspace {
            if let Some(reasons) = self.short_reasons.get(case) {
                writeln!(
                    out,
                    "  manifest\tworkspace\t{}\t{}\t[{}]",
                    case.binary,
                    case.name,
                    reasons.join("; ")
                )?;
            } else {
                writeln!(out, "  manifest\tworkspace\t{}\t{}", case.binary, case.name)?;
            }
        }
        for case in &self.draw_probe {
            writeln!(
                out,
                "  manifest\tdraw-probe\t{}\t{}",
                case.binary, case.name
            )?;
        }
        for case in &self.ignored_sdk_sprite {
            if let Some(reasons) = self.short_reasons.get(case) {
                writeln!(
                    out,
                    "  manifest\t{}\t{}\t{}\t[{}]",
                    short::ShortMode::IgnoredSdkSprite.label(),
                    case.binary,
                    case.name,
                    reasons.join("; ")
                )?;
            } else {
                writeln!(
                    out,
                    "  manifest\t{}\t{}\t{}",
                    short::ShortMode::IgnoredSdkSprite.label(),
                    case.binary,
                    case.name
                )?;
            }
        }
        Ok(())
    }
}

fn read_input_paths(root: &Path, options: &CliOptions) -> Result<(String, Vec<String>), String> {
    if options.paths_from_stdin || !options.explicit_paths.is_empty() {
        let mut paths: BTreeSet<String> = options
            .explicit_paths
            .iter()
            .map(|p| p.trim().to_owned())
            .filter(|p| !p.is_empty())
            .collect();
        if options.paths_from_stdin {
            let mut input = String::new();
            std::io::stdin()
                .read_to_string(&mut input)
                .map_err(|error| format!("reading paths from stdin: {error}"))?;
            for line in input.lines() {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    paths.insert(trimmed.to_owned());
                }
            }
        }
        let label = format!("explicit paths ({} paths)", paths.len());
        return Ok((label, paths.into_iter().collect()));
    }
    let (base, paths) = changed_paths_for_gpu(root, MAIN_BRANCH)?;
    let label = format!(
        "merge-base {} with {MAIN_BRANCH}, {} paths",
        base.get(..12).unwrap_or(&base),
        paths.len()
    );
    Ok((label, paths))
}

pub(crate) fn build_manifest(
    root: &Path,
    inventory: &Inventory,
    shared: &short::SharedGpuChecks,
    graph: &Graph,
    options: &CliOptions,
) -> Result<DispatchManifest, String> {
    let known: BTreeSet<&str> = graph.packages.iter().map(|pkg| pkg.name.as_str()).collect();
    for package in &options.packages {
        if !known.contains(package.as_str()) {
            return Err(format!("unknown workspace package {package:?}"));
        }
    }
    if !options.cases.is_empty() {
        return exact_cases(inventory, &options.cases);
    }
    if options.workspace {
        return Ok(DispatchManifest {
            scope: "workspace".to_owned(),
            short_mode: false,
            packages: None,
            short_reasons: BTreeMap::new(),
            workspace: inventory.workspace_cases(true, None),
            draw_probe: inventory.draw_probe_cases(true, None),
            ignored_sdk_sprite: Vec::new(),
        });
    }
    if options.short {
        let (path_label, paths) = read_input_paths(root, options)?;
        let selected = shared.select(&paths);
        let touched = touched_packages_for_paths(graph, &paths);
        return Ok(DispatchManifest {
            scope: format!("short ({path_label})"),
            short_mode: true,
            packages: Some(touched),
            short_reasons: selected.reasons,
            workspace: selected.workspace,
            draw_probe: Vec::new(),
            ignored_sdk_sprite: selected.ignored_sdk_sprite,
        });
    }
    let mut selected = BTreeMap::new();
    let mut scope_parts = Vec::new();
    if options.changed {
        let (path_label, paths) = read_input_paths(root, options)?;
        scope_parts.push(format!("changed ({path_label})"));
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
        short_mode: false,
        packages: Some(selected),
        short_reasons: BTreeMap::new(),
        workspace: inventory.workspace_cases(true, Some(&package_set)),
        draw_probe: inventory.draw_probe_cases(true, Some(&package_set)),
        ignored_sdk_sprite: Vec::new(),
    })
}

/// The manifest of exact device cases named on the command line, each in the variant the inventory
/// gives it: a replay of chosen cases through the runner's own dispatch and verdict (GATE-TIME WP37).
fn exact_cases(inventory: &Inventory, cases: &[String]) -> Result<DispatchManifest, String> {
    let workspace = inventory.workspace_cases(true, None);
    let draw_probe = inventory.draw_probe_cases(true, None);
    let mut manifest = DispatchManifest {
        scope: format!("cases ({})", cases.len()),
        short_mode: false,
        packages: None,
        short_reasons: BTreeMap::new(),
        workspace: Vec::new(),
        draw_probe: Vec::new(),
        ignored_sdk_sprite: Vec::new(),
    };
    for name in cases {
        let named = |case: &&TestCase| case.full_name() == *name;
        let mut found = false;
        if let Some(case) = workspace.iter().find(named) {
            manifest.workspace.push(case.clone());
            found = true;
        }
        if let Some(case) = draw_probe.iter().find(named) {
            manifest.draw_probe.push(case.clone());
            found = true;
        }
        if !found {
            return Err(format!(
                "--case {name:?} is not a device case of {INVENTORY_PATH} (`<binary-id> <case>`)"
            ));
        }
    }
    Ok(manifest)
}

/// The exit of a device command that found no device: unjudged, never a failure (GATE-TIME WP37).
#[expect(
    clippy::print_stderr,
    reason = "the main-branch check's log names why the run is unjudged"
)]
pub(crate) fn unavailable_device_exit(command: &str, available: Result<(), String>) -> Option<u8> {
    let reason = available.err()?;
    eprintln!("{command}: required GPU device unavailable ({reason}); unjudged");
    Some(EXIT_UNJUDGED)
}

/// Checks whether a GPU device is available on this host before dispatching GPU tests.
/// Setting `THRUM_GPU_AVAILABLE=0` (or `false`/`none`) simulates unavailable hardware.
pub(crate) fn check_device_available() -> Result<(), String> {
    device_available(env::var("THRUM_GPU_AVAILABLE").ok())
}

pub(crate) fn device_available(simulated: Option<String>) -> Result<(), String> {
    if let Some(value) = simulated {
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
    pub(crate) fn label(&self) -> &'static str {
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
    let mut result = PassReconciliation::default();
    for (time, gpu_skipped) in nextest::junit_cases_with_skip(xml) {
        if let Some((duplicate, _)) = observed.insert(time.name.clone(), (time, gpu_skipped)) {
            result
                .unexpected
                .push(format!("duplicate {}", duplicate.name));
        }
    }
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

fn package_scope_args(cases: &[TestCase]) -> Vec<String> {
    let packages: BTreeSet<&str> = cases.iter().map(TestCase::package).collect();
    let mut args = Vec::with_capacity(packages.len() * 2);
    for package in packages {
        args.push("-p".to_owned());
        args.push(package.to_owned());
    }
    args
}

fn prebuild_manifest(
    manifest: &DispatchManifest,
    workspace: Option<&Inventory>,
) -> Result<Vec<String>, Box<dyn Error>> {
    let mut args = Vec::new();
    if !manifest.workspace.is_empty() {
        args = match workspace {
            Some(inventory) => crate::scoped::list_workspace_gpu(inventory, &manifest.workspace)?,
            None => package_scope_args(&manifest.workspace),
        };
        args.extend(nextest_filter_args(&manifest.workspace));
        args.push("--no-tests=fail".to_owned());
        if workspace.is_none() {
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            nextest::build_gpu_nextest(&refs)?;
        }
    }
    if !manifest.draw_probe.is_empty() {
        let mut args = vec![
            "-p".to_owned(),
            "v1-game".to_owned(),
            "--features".to_owned(),
            "draw-probe".to_owned(),
            "--test".to_owned(),
            "cooked_assets_gpu".to_owned(),
        ];
        args.extend(nextest_filter_args(&manifest.draw_probe));
        args.push("--no-tests=fail".to_owned());
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        nextest::build_gpu_nextest(&refs)?;
    }
    if !manifest.ignored_sdk_sprite.is_empty() {
        short::build_sdk_cooker()?;
        let mut args = package_scope_args(&manifest.ignored_sdk_sprite);
        args.push("--lib".to_owned());
        args.extend(nextest_filter_args(&manifest.ignored_sdk_sprite));
        args.push("--run-ignored".to_owned());
        args.push("ignored-only".to_owned());
        args.push("--no-tests=fail".to_owned());
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        nextest::build_gpu_nextest(&refs)?;
    }
    Ok(args)
}

#[derive(Default)]
struct RunTotals {
    all_ok: bool,
    /// A failure other than a case stopped by the time limit: an assertion, a skip, a missing or
    /// unexpected case, or a run that failed with no case stopped (GATE-TIME WP37).
    other_failure: bool,
    passed: usize,
    failed: usize,
    timed_out: usize,
    skipped: usize,
    missing: usize,
    unexpected: usize,
    verdicts: Vec<CaseVerdict>,
    /// The index in [`VariantRun`]s of the run that gave each verdict.
    runs: Vec<usize>,
    /// The runs absorbed so far.
    absorbed: usize,
}

impl RunTotals {
    fn absorb(&mut self, variant: &'static str, ran_ok: bool, rec: PassReconciliation) {
        if !ran_ok || !rec.all_passed() {
            self.all_ok = false;
        }
        if rec.failed + rec.skipped + rec.missing > 0
            || !rec.unexpected.is_empty()
            || (!ran_ok && rec.timed_out == 0)
        {
            self.other_failure = true;
        }
        self.passed += rec.passed;
        self.failed += rec.failed;
        self.timed_out += rec.timed_out;
        self.skipped += rec.skipped;
        self.missing += rec.missing;
        self.unexpected += rec.unexpected.len();
        self.runs
            .extend(std::iter::repeat_n(self.absorbed, rec.verdicts.len()));
        self.absorbed += 1;
        self.verdicts.extend(rec.verdicts);
        if !rec.unexpected.is_empty() {
            drop(writeln!(
                std::io::stderr().lock(),
                "gpu-tests: unexpected {variant} cases ran: {}",
                rec.unexpected.join(", ")
            ));
        }
    }

    /// Each case the hang guard stopped, by the run that stopped it.
    fn stopped(&self) -> Vec<Stopped> {
        self.verdicts
            .iter()
            .zip(&self.runs)
            .filter(|(verdict, _)| verdict.outcome == CaseOutcome::Timeout)
            .map(|(verdict, &run)| Stopped {
                name: verdict.case.full_name(),
                first: verdict.seconds.unwrap_or(f64::NAN),
                run,
            })
            .collect()
    }

    /// Runs each stopped case once more, alone, after the others, and judges the run
    /// (GATE-TIME WP37). A case that passes alone counts as passed.
    fn settle(
        &mut self,
        rerun: &mut impl Rerun,
        probe: &mut impl Probe,
    ) -> Result<(Verdict, Vec<String>), Box<dyn Error>> {
        let retried = load_verdict::retry_stopped(self.stopped(), GPU_TEST_LIMIT, rerun, probe)?;
        for case in &retried {
            if case.verdict() != Verdict::Pass {
                continue;
            }
            if let Some(verdict) = self.verdicts.iter_mut().find(|verdict| {
                verdict.outcome == CaseOutcome::Timeout
                    && verdict.case.full_name() == case.stopped.name
            }) {
                verdict.outcome = CaseOutcome::Pass;
                verdict.seconds = case.alone.map(|alone| alone.seconds);
                self.timed_out -= 1;
                self.passed += 1;
            }
        }
        let verdict = load_verdict::judge(self.other_failure, &retried);
        self.all_ok = verdict == Verdict::Pass;
        Ok((verdict, load_verdict::lines("gpu-tests", &retried)))
    }
}

/// The hang guard of the `gpu-tests` profile in `.config/nextest.toml`, which the retry keeps.
const GPU_TEST_LIMIT: f64 = 60.0;

/// The totals of `./dev gpu-tests`' runs, the runs themselves, and their setup and execution seconds.
type Executed = (RunTotals, Vec<VariantRun>, f64, f64);

/// One run of cargo-nextest in `./dev gpu-tests`: its execution variant, arguments and
/// environment, kept so a stopped case can run again alone with the same build.
struct VariantRun {
    args: Vec<String>,
    env: Vec<(&'static str, String)>,
}

impl VariantRun {
    fn alone(&self, store: &Path, case: &Stopped) -> Result<Command, Box<dyn Error>> {
        let filter = load_verdict::exact_filter(&case.name);
        let args: Vec<&str> = self.args.iter().map(String::as_str).collect();
        let args = nextest::serial_args(&args, &filter);
        let mut command = nextest::nextest_command(
            store,
            "gpu-tests",
            &args,
            false,
            nextest::PoolWidth::Machine,
        )?;
        for (key, value) in &self.env {
            command.env(key, value);
        }
        Ok(command)
    }
}

/// The SDK sprite fixture the ignored sprite case reads, prepared before any device case runs,
/// with the seconds it took.
fn prepare_setup(
    root: &Path,
    manifest: &DispatchManifest,
) -> Result<(Option<PathBuf>, f64), Box<dyn Error>> {
    let setup_started = Instant::now();
    let sprite_output = if manifest.ignored_sdk_sprite.is_empty() {
        None
    } else {
        Some(short::prepare_sdk_sprite_fixture(root)?)
    };
    Ok((sprite_output, setup_started.elapsed().as_secs_f64()))
}

fn execute_manifest(
    store: &Path,
    manifest: &DispatchManifest,
    workspace_args: Vec<String>,
    (sprite_output, setup_seconds): (Option<PathBuf>, f64),
) -> Result<Executed, Box<dyn Error>> {
    let exec_started = Instant::now();

    let mut totals = RunTotals {
        all_ok: true,
        ..RunTotals::default()
    };
    let mut runs = Vec::new();
    let mut execute = |variant: &'static str,
                       expected: &[TestCase],
                       run: VariantRun|
     -> Result<(), Box<dyn Error>> {
        let args: Vec<&str> = run.args.iter().map(String::as_str).collect();
        let env: Vec<(&str, &str)> = run.env.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let (ran, xml) = nextest::run_gpu_nextest_env(store, "gpu-tests", &args, &env)?;
        let rec = reconcile_junit(variant, expected, &xml);
        totals.absorb(variant, ran.is_ok(), rec);
        runs.push(run);
        Ok(())
    };

    if !manifest.workspace.is_empty() {
        execute(
            "workspace",
            &manifest.workspace,
            VariantRun {
                args: workspace_args,
                env: Vec::new(),
            },
        )?;
    }

    if !manifest.draw_probe.is_empty() {
        let mut args = vec![
            "-p".to_owned(),
            "v1-game".to_owned(),
            "--features".to_owned(),
            "draw-probe".to_owned(),
            "--test".to_owned(),
            "cooked_assets_gpu".to_owned(),
        ];
        args.extend(nextest_filter_args(&manifest.draw_probe));
        args.push("--no-tests=fail".to_owned());
        execute(
            "draw-probe",
            &manifest.draw_probe,
            VariantRun {
                args,
                env: Vec::new(),
            },
        )?;
    }

    if !manifest.ignored_sdk_sprite.is_empty() {
        let output_dir = sprite_output
            .as_ref()
            .ok_or("missing SDK sprite fixture output directory")?;
        let mut args = package_scope_args(&manifest.ignored_sdk_sprite);
        args.push("--lib".to_owned());
        args.extend(nextest_filter_args(&manifest.ignored_sdk_sprite));
        args.push("--run-ignored".to_owned());
        args.push("ignored-only".to_owned());
        args.push("--no-tests=fail".to_owned());
        let env = vec![(
            "THRUM_SPRITE_PROOF_OUTPUT",
            output_dir.to_string_lossy().into_owned(),
        )];
        execute(
            "ignored-sdk-sprite",
            &manifest.ignored_sdk_sprite,
            VariantRun { args, env },
        )?;
    }

    // Setup through last assertion, as before the setup moved ahead of the slot (GATE-TIME WP41).
    let execution_seconds = setup_seconds + exec_started.elapsed().as_secs_f64();
    Ok((totals, runs, setup_seconds, execution_seconds))
}

fn admission_wait_seconds() -> f64 {
    env::var("THRUM_GPU_ADMISSION_WAIT_SECS")
        .ok()
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(0.0)
}

/// Entry point for `./dev gpu-tests`. Returns a process exit code (`0` pass, `1` failure,
/// `75` unjudged when the required GPU device is unavailable or a case was stopped twice on a busy
/// Mac, GATE-TIME WP37).
/// `./dev gpu-tests --workspace` as the main-branch check (GATE-TIME WP40): it ends at once,
/// building nothing, when nothing it runs is reached since its nearest passing ancestor. A run a
/// failure record narrows runs only the recorded device cases (GATE-TIME WP42), and `--whole`
/// runs every case whatever either record holds.
pub(crate) fn run_workspace(
    root: &Path,
    plan: &crate::retrace::Plan,
    found: &mut crate::retrace::Found,
) -> Result<u8, Box<dyn Error>> {
    use crate::{
        retrace::{self, Plan},
        since_pass::{self, MainCommand},
    };
    let args = ["--workspace".to_owned()];
    let open = || crate::gpu_slot::Slot::from_env(root, true);
    let decision = match plan {
        Plan::Retrace(narrowed) => {
            let inventory = Inventory::read(root)?;
            let (cases, absent) = retrace::gpu_cases(&inventory, &narrowed.items);
            retrace::say_absent(&absent);
            if cases.is_empty() {
                writeln!(
                    std::io::stdout().lock(),
                    "retrace: no recorded device case exists at this commit; exit 0, nothing built"
                )?;
                return Ok(0);
            }
            let args: Vec<String> = cases
                .into_iter()
                .flat_map(|case| ["--case".to_owned(), case])
                .collect();
            // A narrowed run's own failures are not recorded: the record stays as it was.
            return crate::gpu_slot::decided(
                "gpu-tests",
                "only the recorded device cases",
                since_pass::Decision::Everything("a failure record narrows this run".to_owned()),
                open,
                |slot| run_with(root, &args, slot, &mut retrace::Found::default()),
            );
        }
        Plan::Whole => since_pass::whole_decision(MainCommand::GpuWorkspace),
        Plan::Decide => {
            let judged = since_pass::judged(root, MainCommand::GpuWorkspace);
            since_pass::device_decision(MainCommand::GpuWorkspace, &judged, Graph::read, || {
                Inventory::read(root)
                    .map(|inventory| since_pass::device_case_packages(&inventory))
                    .map_err(|error| error.to_string())
            })
        }
    };
    // GATE-TIME WP41: as the main-branch check it takes its own GPU slot for its device pass.
    crate::gpu_slot::decided(
        "gpu-tests",
        "every workspace device case",
        decision,
        open,
        |slot| run_with(root, &args, slot, found),
    )
}

/// Whether `./dev gpu-tests` with `args` is the main-branch check's form, the only one that
/// keeps a pass entry and may take its own GPU slot (GATE-TIME WP40, WP41), and if so whether it
/// was given `--whole` (GATE-TIME WP42).
pub(crate) fn main_form(args: &[String]) -> Option<bool> {
    match args {
        [flag] if flag == "--workspace" => Some(false),
        [flag, whole] if flag == "--workspace" && whole == crate::retrace::WHOLE => Some(true),
        _ => None,
    }
}

/// Entry point for `./dev gpu-tests` run by a builder: it takes no GPU slot of its own.
pub(crate) fn run(root: &Path, args: &[String]) -> Result<u8, Box<dyn Error>> {
    run_with(
        root,
        args,
        &mut crate::gpu_slot::Slot::NotOwn,
        &mut crate::retrace::Found::default(),
    )
}

fn run_with(
    root: &Path,
    args: &[String],
    slot: &mut crate::gpu_slot::Slot,
    found: &mut crate::retrace::Found,
) -> Result<u8, Box<dyn Error>> {
    let started = Instant::now();
    let options = parse_cli(args)?;
    let graph = Graph::read()?;
    if let Some(proof_path) = &options.check_proof_path {
        return proof::check_proof_record(root, &graph, proof_path);
    }
    let inventory = Inventory::read(root)?;
    validate_draw_probe_list(root, &inventory)?;
    let shared = short::SharedGpuChecks::read(root)?;
    shared.validate(&inventory)?;
    let manifest = build_manifest(root, &inventory, &shared, &graph, &options)?;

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
            "gpu-tests: 0 selected device cases; nothing to run ({:.2} s)",
            started.elapsed().as_secs_f64()
        )?;
        return Ok(0);
    }

    if let Some(code) = unavailable_device_exit(
        &format!(
            "gpu-tests, withholding pass for {} selected device case(s)",
            manifest.total_cases()
        ),
        check_device_available(),
    ) {
        return Ok(code);
    }

    crate::require_nextest()?;
    let admission_seconds = admission_wait_seconds();
    // GATE-TIME WP41: everything is built and set up before the device pass asks for a slot.
    let build = || -> Result<_, Box<dyn Error>> {
        let build_started = Instant::now();
        let args = prebuild_manifest(&manifest, options.workspace.then_some(&inventory))?;
        let build_seconds = build_started.elapsed().as_secs_f64();
        Ok((args, build_seconds, prepare_setup(root, &manifest)?))
    };
    crate::gpu_slot::build_then_device(
        slot,
        "the gpu-tests device pass",
        build,
        |(args, build_seconds, setup), _watch| {
            device_pass(
                root,
                &graph,
                &options,
                &manifest,
                started,
                (admission_seconds, build_seconds),
                args,
                setup,
                found,
            )
        },
        crate::gpu_slot::stop_children_and_exit,
    )
}

/// The device pass of `./dev gpu-tests`: every selected device case, the retries, the verdict
/// lines and the proof record.
fn device_pass(
    root: &Path,
    graph: &Graph,
    options: &CliOptions,
    manifest: &DispatchManifest,
    started: Instant,
    (admission_seconds, build_seconds): (f64, f64),
    args: Vec<String>,
    setup: (Option<PathBuf>, f64),
    found: &mut crate::retrace::Found,
) -> Result<u8, Box<dyn Error>> {
    let store = root.join(NEXTEST_STORE);
    let (mut totals, runs, setup_seconds, execution_seconds) =
        execute_manifest(&store, manifest, args, setup)?;
    let mut rerun = NextestRerun {
        junit: store.join("gpu-tests").join("junit.xml"),
        command: |case: &Stopped| runs[case.run].alone(&store, case),
    };
    let (verdict, retry_lines) = totals.settle(&mut rerun, &mut MacProbe::new())?;
    // GATE-TIME WP42: each case that did not pass, unless a case ran that none expected.
    if totals.unexpected == 0 {
        found.set(
            totals
                .verdicts
                .iter()
                .filter(|verdict| verdict.outcome != CaseOutcome::Pass)
                .map(|verdict| crate::retrace::gpu_item(&verdict.case))
                .collect(),
            options.workspace,
        );
    }
    let wall_seconds = started.elapsed().as_secs_f64();

    {
        let mut out = std::io::stdout().lock();
        writeln!(
            out,
            "\ngpu-tests verdicts ({} selected):",
            manifest.total_cases()
        )?;
        for verdict in &totals.verdicts {
            let timing = verdict
                .seconds
                .map_or_else(|| "     -  ".to_owned(), |s| format!("{s:>6.2} s"));
            writeln!(
                out,
                "  {:<7}  {timing}  {:<18}  {} {}",
                verdict.outcome.label(),
                verdict.variant,
                verdict.case.binary,
                verdict.case.name
            )?;
        }
        writeln!(
            out,
            "gpu-tests timing: admission {admission_seconds:.2} s (outside merge admission), \
             build {build_seconds:.2} s, setup {setup_seconds:.2} s, \
             execution {execution_seconds:.2} s (setup through last assertion), \
             wall {wall_seconds:.2} s"
        )?;
        writeln!(
            out,
            "gpu-tests summary: {} passed, {} failed, {} timed out, {} skipped, {} missing, {} unexpected ({} selected, {wall_seconds:.1} s wall)",
            totals.passed,
            totals.failed,
            totals.timed_out,
            totals.skipped,
            totals.missing,
            totals.unexpected,
            manifest.total_cases(),
        )?;
        for line in retry_lines {
            writeln!(out, "{line}")?;
        }
    }

    if let Some(record_path) = &options.record_path {
        let timing = proof::ProofTiming {
            admission: admission_seconds,
            build: build_seconds,
            setup: setup_seconds,
            execution: execution_seconds,
            wall: wall_seconds,
        };
        proof::write_proof_record(
            root,
            graph,
            record_path,
            options.module.as_deref(),
            &options.item_proofs,
            manifest,
            &totals.verdicts,
            timing,
            totals.all_ok,
        )?;
    }

    Ok(verdict.exit_code())
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeSet,
        path::{Path, PathBuf},
    };

    use super::{
        CaseOutcome, CliOptions, Inventory, TestCase, nextest_filter_args, parse_cli,
        reconcile_junit, touched_packages_for_paths,
    };
    use crate::selection::{Graph, Package};

    fn sample_graph() -> Graph {
        let pkg = |name: &str, folder: &str, deps: &[&str]| Package::simple(name, folder, deps);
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
                ..CliOptions::default()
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
                packages: ["water-scene", "thrum-asset-gpu"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
                list_only: true,
                ..CliOptions::default()
            }
        );
        assert_eq!(
            parse_cli(&to_vec(&[
                "--short",
                "--path",
                "crates/thrum-sea/src/flow.wgsl",
                "--list"
            ]))
            .unwrap(),
            CliOptions {
                short: true,
                list_only: true,
                explicit_paths: vec!["crates/thrum-sea/src/flow.wgsl".to_owned()],
                ..CliOptions::default()
            }
        );
        assert_eq!(
            parse_cli(&to_vec(&["--check-proof", "tmp/proof.json"])).unwrap(),
            CliOptions {
                check_proof_path: Some(PathBuf::from("tmp/proof.json")),
                ..CliOptions::default()
            }
        );
        assert!(parse_cli(&to_vec(&[])).is_err());
        assert!(parse_cli(&to_vec(&["--workspace", "--changed"])).is_err());
        assert!(parse_cli(&to_vec(&["--workspace", "--short"])).is_err());
        assert!(parse_cli(&to_vec(&["--short", "--changed"])).is_err());
        assert!(parse_cli(&to_vec(&["--workspace", "-p", "water-scene"])).is_err());
        assert!(parse_cli(&to_vec(&["--paths"])).is_err());
        assert!(parse_cli(&to_vec(&["--check-proof", "a.json", "--short"])).is_err());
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

    #[test]
    fn shared_render_contract_edits_select_cpu_proofs_on_both_sides() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("workspace root");
        let graph = Graph::read().expect("read workspace graph");
        let inventory = Inventory::read(root).expect("read device-tests.tsv");
        let cpu_cases_for = |path: &str| -> BTreeSet<String> {
            let crate::selection::Selection::Packages(selected) =
                crate::selection::select(&graph, &[path.to_owned()])
            else {
                panic!("expected package selection for {path}");
            };
            let packages: BTreeSet<String> = selected.into_keys().collect();
            inventory
                .workspace_cases(false, Some(&packages))
                .into_iter()
                .map(|case| case.full_name())
                .collect()
        };

        // WP31.1: C02/C07 producer and consumer edits both select the two-slot CPU proof
        // and the two V1 publication/slot-churn CPU proofs without device access.
        let c02_c07_cases = [
            "thrum-render::extract two_slot_extraction_preserves_history_retires_missing_row_and_resets_reused_slot",
            "thrum-render::extract stale_generation_on_slot_reuse_fails_consumed_row_contract",
            "v1-game scene::tests::published_deltas_match_full_visual_extraction_through_churn_and_skips",
            "v1-game scene::tests::physical_slot_is_used_instead_of_stable_identity_as_gpu_slot",
        ];
        for path in [
            "crates/thrum-core/src/world.rs",
            "crates/thrum-render/src/extract.rs",
            "crates/thrum-render/src/synthetic/scene_apply.rs",
        ] {
            let cpu = cpu_cases_for(path);
            for expected in c02_c07_cases {
                assert!(
                    cpu.contains(expected),
                    "{path} must select CPU case {expected}"
                );
            }
        }
        let v1_scene_cpu = cpu_cases_for("examples/v1-game/src/scene.rs");
        for expected in [
            "v1-game scene::tests::published_deltas_match_full_visual_extraction_through_churn_and_skips",
            "v1-game scene::tests::physical_slot_is_used_instead_of_stable_identity_as_gpu_slot",
        ] {
            assert!(
                v1_scene_cpu.contains(expected),
                "examples/v1-game/src/scene.rs must select CPU case {expected}"
            );
        }

        // WP31.2: Rust packing and WGSL consumer edits both select the view-record layout
        // and offset proofs on CPU without device access.
        let view_abi_cases = [
            "thrum-render synthetic::view::temporal_tests::continuous_halton_values_and_exact_record_layout",
            "thrum-render::wgsl_records synthetic_view_record_matches_scene_wgsl_layout_and_offsets",
            "thrum-render::wgsl_records a_changed_view_record_field_offset_fails",
            "thrum-render::wgsl_records all_production_buffer_structs_match_rust_records",
        ];
        for path in [
            "crates/thrum-render/src/synthetic/view.rs",
            "crates/thrum-render/src/records.rs",
            "crates/thrum-render/src/records/view.wgsl",
            "crates/thrum-render/src/records/view_aux.wgsl",
            "crates/thrum-render/src/synthetic/synthetic.wgsl",
        ] {
            let cpu = cpu_cases_for(path);
            for expected in view_abi_cases {
                assert!(
                    cpu.contains(expected),
                    "{path} must select CPU case {expected}"
                );
            }
        }
    }

    /// `./dev gpu-tests`' three verdicts (GATE-TIME WP37), from its own first-pass reconciliation and
    /// retry, with the clock and the Mac's measured load supplied by the fixture.
    mod load_verdict {
        use super::super::{
            CaseOutcome, RunTotals, TestCase, device_available, reconcile_junit,
            unavailable_device_exit,
        };
        use crate::load_verdict::{
            Verdict,
            fixture::{Ended, FixedLoad, ScriptedRerun, junit},
        };

        const BINARY: &str = "thrum-clouds::it";
        const STOPPED: &str = "between_centres_gpu::anchored_bank";
        const ASSERTED: &str = "shade::tests::reader_knob";
        const PASSING: &str = "governor::steps_down";

        fn first_pass(cases: &[(&str, f64, Ended)]) -> RunTotals {
            let expected: Vec<TestCase> = cases
                .iter()
                .map(|&(name, _, _)| TestCase {
                    binary: BINARY.into(),
                    name: name.into(),
                })
                .collect();
            let rows: Vec<(&str, &str, f64, Ended)> = cases
                .iter()
                .map(|&(name, seconds, ended)| (BINARY, name, seconds, ended))
                .collect();
            let mut totals = RunTotals {
                all_ok: true,
                ..RunTotals::default()
            };
            let ran_ok = cases
                .iter()
                .all(|&(_, _, ended)| matches!(ended, Ended::Pass));
            totals.absorb(
                "workspace",
                ran_ok,
                reconcile_junit("workspace", &expected, &junit(&rows)),
            );
            totals
        }

        fn full(name: &str) -> String {
            format!("{BINARY} {name}")
        }

        #[test]
        fn load_verdict_gpu_tests_case_passing_alone_passes_and_names_both_times() {
            let mut totals =
                first_pass(&[(STOPPED, 60.0, Ended::Stopped), (PASSING, 2.0, Ended::Pass)]);
            let mut rerun = ScriptedRerun::default().with(&full(STOPPED), 21.5, false, false);
            let (verdict, lines) = totals.settle(&mut rerun, &mut FixedLoad::busy()).unwrap();
            assert_eq!(verdict.exit_code(), 0);
            assert_eq!(rerun.started, [(full(STOPPED), 0)]);
            assert!(totals.all_ok);
            assert_eq!((totals.passed, totals.timed_out), (2, 0));
            let line = lines.iter().find(|line| line.contains(STOPPED)).unwrap();
            assert!(
                line.contains("passed") && line.contains("60.000 s on the first pass"),
                "{line}"
            );
            assert!(line.contains("21.500 s alone"), "{line}");
        }

        #[test]
        fn load_verdict_gpu_tests_case_stopped_again_while_busy_is_unjudged() {
            let mut totals =
                first_pass(&[(STOPPED, 60.0, Ended::Stopped), (PASSING, 2.0, Ended::Pass)]);
            let mut rerun = ScriptedRerun::default().with(&full(STOPPED), 60.0, true, false);
            let (verdict, lines) = totals.settle(&mut rerun, &mut FixedLoad::busy()).unwrap();
            assert_eq!(verdict, Verdict::Unjudged);
            assert_eq!(verdict.exit_code(), 75);
            let line = lines.iter().find(|line| line.contains(STOPPED)).unwrap();
            assert!(
                line.contains("UNJUDGED") && line.contains("busy Mac: 42.0 runnable threads"),
                "{line}"
            );
        }

        #[test]
        fn load_verdict_gpu_tests_case_stopped_again_while_quiet_fails() {
            let mut totals = first_pass(&[(STOPPED, 60.0, Ended::Stopped)]);
            let mut rerun = ScriptedRerun::default().with(&full(STOPPED), 60.0, true, false);
            let (verdict, lines) = totals.settle(&mut rerun, &mut FixedLoad::quiet()).unwrap();
            assert_eq!(verdict.exit_code(), 1);
            assert!(!totals.all_ok);
            assert!(
                lines
                    .iter()
                    .any(|line| line.contains("FAILED") && line.contains("quiet Mac: 3.0"))
            );
        }

        #[test]
        fn load_verdict_gpu_tests_assertion_fails_and_is_not_run_again() {
            let mut totals = first_pass(&[
                (ASSERTED, 1.0, Ended::Assertion),
                (PASSING, 2.0, Ended::Pass),
            ]);
            let mut rerun = ScriptedRerun::default();
            let mut probe = FixedLoad::busy();
            let (verdict, _) = totals.settle(&mut rerun, &mut probe).unwrap();
            assert_eq!(verdict.exit_code(), 1);
            assert_eq!(rerun.started, Vec::<(String, usize)>::new());
            assert_eq!(totals.verdicts[0].outcome, CaseOutcome::Fail);
        }

        #[test]
        fn load_verdict_gpu_tests_busy_stop_and_assertion_together_fail() {
            let mut totals = first_pass(&[
                (STOPPED, 60.0, Ended::Stopped),
                (ASSERTED, 1.0, Ended::Assertion),
            ]);
            let mut rerun = ScriptedRerun::default().with(&full(STOPPED), 60.0, true, false);
            let (verdict, _) = totals.settle(&mut rerun, &mut FixedLoad::busy()).unwrap();
            assert_eq!(verdict.exit_code(), 1);
            assert_eq!(rerun.started, [(full(STOPPED), 0)]);
        }

        #[test]
        fn load_verdict_gpu_tests_run_with_no_stop_measures_nothing() {
            let mut totals = first_pass(&[(PASSING, 2.0, Ended::Pass)]);
            let mut rerun = ScriptedRerun::default();
            let mut probe = FixedLoad::busy();
            let (verdict, lines) = totals.settle(&mut rerun, &mut probe).unwrap();
            assert_eq!(verdict.exit_code(), 0);
            assert_eq!(probe.samples, 0);
            assert_eq!(rerun.started, Vec::<(String, usize)>::new());
            assert!(lines[0].contains("no case was stopped"));
        }

        #[test]
        fn load_verdict_gpu_tests_replays_exact_cases_through_the_runner() {
            use super::super::{Inventory, exact_cases, parse_cli};
            let args = ["--case", "p::it a::gpu_case", "--case", "p lib_gpu"].map(String::from);
            let options = parse_cli(&args).unwrap();
            assert_eq!(options.cases, ["p::it a::gpu_case", "p lib_gpu"]);
            let mixed = ["--case", "p::it a::gpu_case", "--workspace"].map(String::from);
            assert!(parse_cli(&mixed).is_err());
            let inventory = Inventory::parse(
                "p::it\ta::gpu_case\tdevice\tworkspace\tsrc/a.rs\n\
                 p::it\ta::cpu_case\tcpu\tworkspace\tsrc/a.rs\n\
                 p\tlib_gpu\tdevice\tworkspace\tsrc/lib.rs\n",
            )
            .unwrap();
            let manifest = exact_cases(&inventory, &options.cases).unwrap();
            let names: Vec<String> = manifest.workspace.iter().map(TestCase::full_name).collect();
            assert_eq!(names, ["p::it a::gpu_case", "p lib_gpu"]);
            assert!(exact_cases(&inventory, &["p::it a::cpu_case".to_owned()]).is_err());
        }

        #[test]
        fn load_verdict_gpu_tests_unavailable_device_exits_75() {
            assert_eq!(
                unavailable_device_exit("gpu-tests", device_available(Some("0".into()))),
                Some(75)
            );
            assert!(device_available(Some("none".into())).is_err());
        }
    }
}
