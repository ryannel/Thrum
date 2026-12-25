//! The list of tests that need a GPU, `.config/device-tests.tsv`, and `./dev gpu-tests`, which runs
//! them.

mod short;

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    error::Error,
    io::{Read, Write},
    path::Path,
    process::Command,
    time::Instant,
};

use crate::{
    NEXTEST_STORE,
    cpu_tests::{FEATURES_FOLDER, Features, package_selection},
    gpu_slot,
    load_verdict::{self, MacProbe, NextestRerun, Probe, Rerun, Stopped, Verdict},
    nextest::{self, PoolWidth, TestTime},
    selection::{Change, Graph, MAIN_BRANCH, change},
    slow_tests::Judged,
};

/// One line for each test that needs a GPU: its cargo-nextest binary ID, its name, and the builds
/// it exists in, separated by tabs. Every other test is a CPU test.
pub(crate) const INVENTORY_PATH: &str = ".config/device-tests.tsv";

/// Exit code of a run that judged nothing (EX_TEMPFAIL), such as one with no GPU to use.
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

    pub(crate) fn from_full_name(name: &str) -> Option<Self> {
        let (binary, name) = name.split_once(' ')?;
        Some(Self {
            binary: binary.to_owned(),
            name: name.to_owned(),
        })
    }

    pub(crate) fn full_name(&self) -> String {
        format!("{} {}", self.binary, self.name)
    }
}

/// The packages with a case that left the list since `base`.
pub(crate) fn unlisted(root: &Path, base: &str) -> BTreeSet<String> {
    let before = crate::selection::git(root, &["show", &format!("{base}:{INVENTORY_PATH}")])
        .ok()
        .and_then(|bytes| Inventory::parse(&String::from_utf8_lossy(&bytes)).ok());
    match (before, Inventory::read(root)) {
        (Some(before), Ok(now)) => before.unlisted_in(&now),
        _ => BTreeSet::new(),
    }
}

/// The parsed list: for each build, its device cases and whether each is ignored there.
#[derive(Debug, Default, Clone)]
pub(crate) struct Inventory {
    variants: BTreeMap<String, BTreeMap<TestCase, bool>>,
}

impl Inventory {
    pub(crate) fn read(root: &Path) -> Result<Self, Box<dyn Error>> {
        let text = std::fs::read_to_string(root.join(INVENTORY_PATH))?;
        Ok(Self::parse(&text)?)
    }

    /// Reads the list. Until `python3 scripts/device_tests.py tidy` is run after a merge, it may
    /// also hold the older five-column lines: a `cpu` one says nothing, and a `device` one is read.
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let mut inventory = Self::default();
        for (index, line) in text.lines().enumerate() {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            let (binary, name, variants) = match fields.as_slice() {
                [_, _, "cpu", _, _] => continue,
                [binary, name, variants] | [binary, name, "device", variants, _] => {
                    (binary, name, variants)
                }
                _ => {
                    return Err(format!(
                        "{INVENTORY_PATH}:{}: expected `<binary ID>\\t<test>\\t<builds>`",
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
                let variant = variant.strip_prefix("ignored:").unwrap_or(variant);
                inventory
                    .variants
                    .entry(variant.into())
                    .or_default()
                    .insert(case.clone(), ignored);
            }
        }
        Ok(inventory)
    }

    /// The packages of the cases that `self` lists and `now` does not: each is a CPU test from here
    /// on, and running it shows whether it still opens a device.
    fn unlisted_in(&self, now: &Self) -> BTreeSet<String> {
        let cases = |inventory: &Self| -> BTreeSet<TestCase> {
            inventory
                .variants
                .values()
                .flat_map(|cases| cases.keys().cloned())
                .collect()
        };
        cases(self)
            .difference(&cases(now))
            .map(|case| case.package().to_owned())
            .collect()
    }

    /// The device cases that run in the build `variant`, optionally only those of `packages`.
    pub(crate) fn device_cases(
        &self,
        variant: &str,
        packages: Option<&BTreeSet<String>>,
    ) -> Vec<TestCase> {
        self.variants
            .get(variant)
            .into_iter()
            .flatten()
            .filter(|(case, ignored)| {
                !**ignored && packages.is_none_or(|allowed| allowed.contains(case.package()))
            })
            .map(|(case, _)| case.clone())
            .collect()
    }

    /// The device cases that some build marks ignored.
    fn ignored_device_cases(&self) -> BTreeSet<&TestCase> {
        self.variants
            .values()
            .flatten()
            .filter(|(_, ignored)| **ignored)
            .map(|(case, _)| case)
            .collect()
    }

    /// The device cases of `binary` that some build runs without `--ignored`.
    pub(crate) fn unignored_cases(&self, binary: &str) -> BTreeSet<TestCase> {
        self.variants
            .values()
            .flatten()
            .filter(|(case, ignored)| !**ignored && case.binary == binary)
            .map(|(case, _)| case.clone())
            .collect()
    }

    /// Every listed case, whatever its build, optionally only those of `packages`.
    pub(crate) fn every_case(&self, packages: Option<&BTreeSet<String>>) -> BTreeSet<TestCase> {
        self.variants
            .values()
            .flat_map(BTreeMap::keys)
            .filter(|case| packages.is_none_or(|allowed| allowed.contains(case.package())))
            .cloned()
            .collect()
    }
}

/// cargo-nextest filters that match exactly `cases`, one for each binary.
pub(crate) fn nextest_filters<'a>(cases: impl Iterator<Item = &'a TestCase>) -> Vec<String> {
    let mut by_binary: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for case in cases {
        by_binary
            .entry(case.binary.as_str())
            .or_default()
            .push(case.name.as_str());
    }
    by_binary
        .into_iter()
        .map(|(binary, names)| {
            let tests: Vec<String> = names.iter().map(|name| format!("test(={name})")).collect();
            format!("(binary_id(={binary}) & ({}))", tests.join(" | "))
        })
        .collect()
}

/// The `-E` arguments that select exactly `cases`. cargo-nextest ORs several.
pub(crate) fn nextest_filter_args(cases: &[TestCase]) -> Vec<String> {
    nextest_filters(cases.iter())
        .into_iter()
        .flat_map(|filter| ["-E".to_owned(), filter])
        .collect()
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
    /// Exact device cases, each `<binary-id> <case>` as cargo-nextest names it.
    pub(crate) cases: Vec<String>,
}

const USAGE: &str = "usage: ./dev gpu-tests (--workspace | --changed | --short | -p <package>... | --case '<binary-id> <case>'...) [--paths | --path <path>...] [--list]";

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
            "gpu-tests requires --workspace, --changed, --short, --case or at least one -p <package>; {USAGE}"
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
    /// Cases named one by one that neither the workspace nor the draw-probe build runs by itself.
    pub(crate) other: BTreeMap<OtherBuild, Vec<TestCase>>,
}

/// A build that only a case named by hand needs, by its name in the list, in the order one is chosen for a case
/// that is in several.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum OtherBuild {
    /// The device cases of a feature line, which `./dev long-tests` runs too.
    Feature(String),
    /// A long test, built as its line says.
    Long(String),
    /// A case the workspace ignores, with a feature line's features, which can only add to it.
    IgnoredFeature(String),
    Ignored(String),
}

impl OtherBuild {
    fn new(variant: &str, ignored: bool) -> Self {
        let name = variant.to_owned();
        if variant.starts_with("long:") {
            Self::Long(name)
        } else if !variant.starts_with("feature:") {
            Self::Ignored(name)
        } else if ignored {
            Self::IgnoredFeature(name)
        } else {
            Self::Feature(name)
        }
    }

    fn variant(&self) -> &str {
        let (Self::Feature(name)
        | Self::Long(name)
        | Self::IgnoredFeature(name)
        | Self::Ignored(name)) = self;
        name
    }

    fn label(&self) -> String {
        match self {
            Self::Feature(name) | Self::Long(name) => name.clone(),
            Self::IgnoredFeature(name) | Self::Ignored(name) => format!("ignored:{name}"),
        }
    }

    fn run(
        &self,
        root: &Path,
        graph: &Graph,
        cases: &[TestCase],
        build: Option<Features>,
    ) -> Result<VariantRun, Box<dyn Error>> {
        let mut folder = None;
        let args = if self.variant().starts_with("feature:") {
            if build != Some(Features::WithTheLines) {
                // The build ./dev check and ./dev long-tests keep for these.
                folder = Some(FEATURES_FOLDER);
            }
            let list = crate::long_tests::MainTierList::read(root)?;
            if !list
                .features
                .iter()
                .any(|line| line.variant() == self.variant())
            {
                return Err(format!("no line of the long tests builds {}", self.variant()).into());
            }
            build_args(graph, cases, Some(Features::WithTheLines))
        } else {
            build_args(graph, cases, Some(Features::OfTheWorkspace))
        };
        let mut args = args?;
        if matches!(self, Self::Long(name) if name.ends_with(":release")) {
            args.extend(["--cargo-profile", UNLIMITED_PROFILE].map(Into::into));
        }
        if !matches!(self, Self::Feature(_)) {
            args.extend(["--run-ignored", "only"].map(Into::into));
        }
        args.push("--ignore-default-filter".to_owned());
        Ok(VariantRun {
            variant: self.label(),
            // An ignored case may measure for minutes.
            profile: if matches!(self, Self::Feature(_)) {
                GPU_TEST_PROFILE
            } else {
                UNLIMITED_PROFILE
            },
            folder,
            expected: cases.to_vec(),
            args,
            env: Vec::new(),
        })
    }
}

impl DispatchManifest {
    pub(crate) fn total_cases(&self) -> usize {
        self.workspace.len()
            + self.draw_probe.len()
            + self.ignored_sdk_sprite.len()
            + self.other.values().map(Vec::len).sum::<usize>()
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
                "gpu-tests manifest: {} workspace device cases, {} draw-probe device cases{} ({} total)",
                self.workspace.len(),
                self.draw_probe.len(),
                if self.other.is_empty() && self.ignored_sdk_sprite.is_empty() {
                    ""
                } else {
                    ", the rest in builds of their own"
                },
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
        for (build, cases) in &self.other {
            for case in cases {
                writeln!(
                    out,
                    "  manifest\t{}\t{}\t{}",
                    build.label(),
                    case.binary,
                    case.name
                )?;
            }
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
    let (base, paths) = match change(root, MAIN_BRANCH)? {
        Change::Differs { base, paths } => (base, paths),
        Change::Equal { base } => (base, Vec::new()),
    };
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
        return exact_cases(inventory, shared, &options.cases);
    }
    if options.workspace {
        return Ok(DispatchManifest {
            scope: "workspace".to_owned(),
            short_mode: false,
            packages: None,
            short_reasons: BTreeMap::new(),
            workspace: inventory.device_cases("workspace", None),
            draw_probe: inventory.device_cases("draw-probe", None),
            ignored_sdk_sprite: Vec::new(),
            other: BTreeMap::new(),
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
            other: BTreeMap::new(),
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
        workspace: inventory.device_cases("workspace", Some(&package_set)),
        draw_probe: inventory.device_cases("draw-probe", Some(&package_set)),
        ignored_sdk_sprite: Vec::new(),
        other: BTreeMap::new(),
    })
}

/// The manifest of exact device cases named on the command line. Each runs in the workspace and draw-probe builds
/// that the list gives it, or else in the one other build that shows most of it.
fn exact_cases(
    inventory: &Inventory,
    shared: &short::SharedGpuChecks,
    cases: &[String],
) -> Result<DispatchManifest, String> {
    let workspace = inventory.device_cases("workspace", None);
    let draw_probe = inventory.device_cases("draw-probe", None);
    let mut manifest = DispatchManifest {
        scope: format!("cases ({})", cases.len()),
        short_mode: false,
        packages: None,
        short_reasons: BTreeMap::new(),
        workspace: Vec::new(),
        draw_probe: Vec::new(),
        ignored_sdk_sprite: Vec::new(),
        other: BTreeMap::new(),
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
        if found {
            continue;
        }
        let other = inventory.variants.iter().filter_map(|(variant, listed)| {
            let (case, ignored) = listed.iter().find(|(case, _)| case.full_name() == *name)?;
            Some((OtherBuild::new(variant, *ignored), case.clone()))
        });
        let (build, case) = other.min().ok_or_else(|| {
            format!(
                "--case {name:?} is not a device case of {INVENTORY_PATH} (`<binary-id> <case>`)"
            )
        })?;
        if shared.needs_sprites(&case) {
            manifest.ignored_sdk_sprite.push(case);
        } else {
            manifest.other.entry(build).or_default().push(case);
        }
    }
    Ok(manifest)
}

/// The exit of a device command that found no device: unjudged, never a failure.
#[expect(clippy::print_stderr, reason = "the log names why the run is unjudged")]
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
    pub(crate) variant: String,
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
    /// A case that only the guard against a hang can stop has failed, and another run would hang too.
    fn hangs_fail(&mut self) {
        for verdict in &mut self.verdicts {
            if verdict.outcome == CaseOutcome::Timeout {
                verdict.outcome = CaseOutcome::Fail;
            }
        }
        self.failed += std::mem::take(&mut self.timed_out);
    }

    #[cfg(test)]
    fn all_passed(&self) -> bool {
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
    variant: &str,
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
                variant: variant.to_owned(),
                case: case.clone(),
                outcome,
                seconds: Some(time.seconds),
            });
        } else {
            result.missing += 1;
            result.verdicts.push(CaseVerdict {
                variant: variant.to_owned(),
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

/// Cargo's arguments that build the binaries holding `cases`: in the whole workspace without `build`,
/// else only their packages.
fn build_args(
    graph: &Graph,
    cases: &[TestCase],
    build: Option<Features>,
) -> Result<Vec<String>, Box<dyn Error>> {
    let mut args = if let Some(build) = build {
        let names = cases.iter().map(|case| case.package().to_owned()).collect();
        package_selection(&names, build)?
    } else {
        vec!["--workspace".to_owned()]
    };
    args.extend(binary_args(graph, cases));
    Ok(args)
}

/// The arguments that select the binaries holding `cases`, and the cases in them.
fn binary_args(graph: &Graph, cases: &[TestCase]) -> Vec<String> {
    let binaries: BTreeSet<&str> = cases.iter().map(|case| case.binary.as_str()).collect();
    let selectors: BTreeSet<Vec<String>> = graph
        .packages
        .iter()
        .flat_map(|package| &package.test_targets)
        .filter(|target| binaries.contains(target.id.as_str()))
        .map(crate::selection::TestTarget::selector)
        .collect();
    let mut args: Vec<String> = selectors.into_iter().flatten().collect();
    args.extend(nextest_filter_args(cases));
    args.push("--no-tests=fail".to_owned());
    args
}

/// The runs of cargo-nextest `manifest` needs, each built before the GPU is taken. Without `build`
/// the whole workspace is built.
fn prepare(
    root: &Path,
    graph: &Graph,
    manifest: &DispatchManifest,
    build: Option<Features>,
) -> Result<Vec<VariantRun>, Box<dyn Error>> {
    let mut runs = Vec::new();
    if !manifest.workspace.is_empty() {
        runs.push(VariantRun {
            variant: "workspace".to_owned(),
            profile: GPU_TEST_PROFILE,
            folder: None,
            expected: manifest.workspace.clone(),
            args: build_args(graph, &manifest.workspace, build)?,
            env: Vec::new(),
        });
    }
    if !manifest.draw_probe.is_empty() {
        let mut args: Vec<String> = if build == Some(Features::WithTheLines) {
            package_selection(
                &BTreeSet::from(["v1-game".to_owned()]),
                Features::WithTheLines,
            )?
        } else {
            ["-p", "v1-game", "--features", "draw-probe"]
                .map(Into::into)
                .into()
        };
        args.extend(["--test", "it"].map(Into::into));
        args.extend(nextest_filter_args(&manifest.draw_probe));
        args.push("--no-tests=fail".to_owned());
        runs.push(VariantRun {
            variant: "draw-probe".to_owned(),
            profile: GPU_TEST_PROFILE,
            folder: None,
            expected: manifest.draw_probe.clone(),
            args,
            env: Vec::new(),
        });
    }
    if !manifest.ignored_sdk_sprite.is_empty() {
        short::build_sdk_cooker("dev")?;
        let mut args = build_args(
            graph,
            &manifest.ignored_sdk_sprite,
            Some(build.unwrap_or(Features::OfTheWorkspace)),
        )?;
        args.extend(["--run-ignored", "ignored-only"].map(Into::into));
        let output = short::prepare_sdk_sprite_fixture(root)?;
        runs.push(VariantRun {
            variant: "ignored-sdk-sprite".to_owned(),
            profile: GPU_TEST_PROFILE,
            folder: None,
            expected: manifest.ignored_sdk_sprite.clone(),
            args,
            env: vec![(
                "THRUM_SPRITE_PROOF_OUTPUT",
                output.to_string_lossy().into_owned(),
            )],
        });
    }
    for (other, cases) in &manifest.other {
        runs.push(other.run(root, graph, cases, build)?);
    }
    for run in &runs {
        if run
            .expected
            .iter()
            .any(|case| case.package() == "thrum-engine")
        {
            // crates/thrum/tests/cook_sprite_looks.py builds it, and by then the run holds the GPU.
            run.with(|_| short::build_sdk_cooker("test"))?;
        }
        run.with(nextest::build)?;
    }
    Ok(runs)
}

#[derive(Default)]
struct RunTotals {
    /// A failure other than a case stopped by the time limit: an assertion, a skip, a missing or
    /// unexpected case, or a run that failed with no case stopped .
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
    fn absorb(&mut self, variant: &str, ran_ok: bool, rec: PassReconciliation) {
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
    ///. A case that passes alone counts as passed.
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
        Ok((verdict, load_verdict::lines("gpu-tests", &retried)))
    }
}

/// The hang guard of the `gpu-tests` profile in `.config/nextest.toml`, which the retry keeps.
const GPU_TEST_LIMIT: f64 = 60.0;
const GPU_TEST_PROFILE: &str = "gpu-tests";
/// The profile, of cargo-nextest and of Cargo, that builds and runs the long tests: it stops only a case that hangs.
const UNLIMITED_PROFILE: &str = "long-tests";

/// One run of cargo-nextest in `./dev gpu-tests`, kept so a stopped case can run again alone with
/// the same build.
struct VariantRun {
    variant: String,
    /// Of `.config/nextest.toml`.
    profile: &'static str,
    /// The build folder under `target/lanes`; without one it builds in `target` itself.
    folder: Option<&'static str>,
    expected: Vec<TestCase>,
    args: Vec<String>,
    env: Vec<(&'static str, String)>,
}

impl VariantRun {
    fn env(&self) -> Vec<(&str, &str)> {
        self.env.iter().map(|(k, v)| (*k, v.as_str())).collect()
    }

    /// Runs `work` with these arguments, where the build is.
    fn with<T>(
        &self,
        work: impl FnOnce(&[&str]) -> Result<T, Box<dyn Error>>,
    ) -> Result<T, Box<dyn Error>> {
        let _builds = crate::lane::Builds::here(self.folder, None)?;
        work(&self.args.iter().map(String::as_str).collect::<Vec<_>>())
    }

    fn alone(&self, case: &Stopped) -> Result<Command, Box<dyn Error>> {
        let filter = load_verdict::exact_filter(&case.name);
        self.with(|args| {
            let mut command = nextest::command(
                self.profile,
                &nextest::serial_args(args, &filter),
                PoolWidth::Machine,
            );
            command.envs(self.env());
            Ok(command)
        })
    }
}

/// `./dev gpu-tests`: exit 0 for a pass, 1 for a failure, and 75 when nothing was judged, because
/// there is no GPU, another run kept it, or a case was stopped twice on a busy Mac.
pub(crate) fn run(root: &Path, args: &[String]) -> Result<Judged, Box<dyn Error>> {
    let options = parse_cli(args)?;
    let graph = Graph::read()?;
    let inventory = Inventory::read(root)?;
    let shared = short::SharedGpuChecks::read(root)?;
    shared.validate(&inventory)?;
    let manifest = build_manifest(root, &inventory, &shared, &graph, &options)?;
    manifest.write_manifest(&mut std::io::stdout().lock())?;
    if options.list_only || manifest.total_cases() == 0 {
        return Ok(Judged::passed());
    }
    if let Some(code) = unavailable_device_exit("gpu-tests", check_device_available()) {
        return Ok(Judged::unjudged(code));
    }
    crate::check::require_nextest()?;
    let started = Instant::now();
    // Whoever names packages or cases is working on them, so theirs is the build of `./dev quick`.
    // `./dev slow` has the last word, in the workspace's own.
    let build = if options.workspace {
        crate::build_incrementally(false);
        None
    } else if crate::build_incrementally(true) {
        Some(Features::WithTheLines)
    } else {
        Some(Features::OfTheWorkspace)
    };
    let runs = prepare(root, &graph, &manifest, build)?;
    let built = started.elapsed();
    let _slot = match gpu_slot::take("gpu-tests")? {
        Ok(slot) => slot,
        Err(code) => return Ok(Judged::unjudged(code)),
    };
    let store = root.join(NEXTEST_STORE);
    let mut totals = RunTotals::default();
    for run in &runs {
        let (ran, xml) = run
            .with(|args| nextest::run(&store, run.profile, args, PoolWidth::Machine, &run.env()))?;
        let mut read = reconcile_junit(&run.variant, &run.expected, &xml);
        if run.profile == UNLIMITED_PROFILE {
            read.hangs_fail();
        }
        totals.absorb(&run.variant, ran.is_ok(), read);
    }
    let mut rerun = NextestRerun {
        junit: store.join("gpu-tests").join("junit.xml"),
        command: |case: &Stopped| runs[case.run].alone(case),
    };
    let (verdict, retry_lines) = totals.settle(&mut rerun, &mut MacProbe::new())?;
    let mut out = std::io::stdout().lock();
    writeln!(out, "\ngpu-tests verdicts:")?;
    for verdict in &totals.verdicts {
        writeln!(
            out,
            "  {:<7}  {:>6.2} s  {}  {}",
            verdict.outcome.label(),
            verdict.seconds.unwrap_or_default(),
            verdict.variant,
            verdict.case.full_name()
        )?;
    }
    writeln!(
        out,
        "gpu-tests: {} passed, {} failed, {} timed out, {} skipped, {} missing, {} unexpected; \
         build {:.0} s, tests {:.0} s",
        totals.passed,
        totals.failed,
        totals.timed_out,
        totals.skipped,
        totals.missing,
        totals.unexpected,
        built.as_secs_f64(),
        started.elapsed().saturating_sub(built).as_secs_f64(),
    )?;
    if totals.missing > 0 {
        writeln!(
            out,
            "a missing case is a line of {INVENTORY_PATH} whose test is gone; remove the line"
        )?;
    }
    for line in retry_lines {
        writeln!(out, "{line}")?;
    }
    let not_passed: BTreeSet<String> = totals
        .verdicts
        .iter()
        .filter(|verdict| verdict.outcome != CaseOutcome::Pass)
        .map(|verdict| verdict.case.full_name())
        .collect();
    Ok(Judged {
        code: verdict.exit_code(),
        not_passed: not_passed.into_iter().collect(),
    })
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, path::Path};

    use super::{
        CaseOutcome, CliOptions, Inventory, TestCase, exact_cases, nextest_filter_args, parse_cli,
        reconcile_junit, short::SharedGpuChecks, touched_packages_for_paths,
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
            // A CPU row of the older form is ignored.
            "thrum-core\tclock::ticks\tcpu\tworkspace\tcrates/thrum-core/src/lib.rs\n",
            "thrum-asset-gpu::it\tdrawn_publication::reloads\tworkspace, feature:thrum-asset-gpu:draw-probe\n",
            "water-scene::it\tfoam_scene_gpu::wind_sweep\tworkspace\n",
            "water-scene::it\tfoam_scene_gpu::ten_minutes\tignored:workspace, long:water-scene:it::foam_scene_gpu:release\n",
            "v1-game::it\tcooked_assets_gpu::a_fetched_edit\tworkspace, draw-probe\n",
            "thrum-engine\tdraws::on_metal\tignored:workspace, ignored:feature:thrum-engine:multiplayer,dev\n",
        ))
        .unwrap()
    }

    #[test]
    fn the_committed_list_reads_and_holds_each_build() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let inventory = Inventory::read(&root).expect("read .config/device-tests.tsv");
        for build in ["workspace", "draw-probe"] {
            assert_ne!(inventory.device_cases(build, None), [], "{build}");
        }
    }

    #[test]
    fn package_selection_filters_each_build_s_cases() {
        let inv = sample_inventory();
        let set = |names: &[&str]| -> BTreeSet<String> {
            names.iter().map(|name| (*name).to_owned()).collect()
        };
        let names: Vec<String> = inv
            .device_cases("workspace", Some(&set(&["water-scene", "thrum-asset-gpu"])))
            .iter()
            .map(TestCase::full_name)
            .collect();
        assert_eq!(
            names,
            [
                "thrum-asset-gpu::it drawn_publication::reloads",
                "water-scene::it foam_scene_gpu::wind_sweep",
            ]
        );
        assert_eq!(
            inv.device_cases("draw-probe", Some(&set(&["water-scene"]))),
            []
        );
        assert_eq!(
            inv.device_cases("draw-probe", Some(&set(&["v1-game"])))
                .len(),
            1
        );
        assert_eq!(inv.device_cases("workspace", Some(&set(&[]))), []);
    }

    #[test]
    fn a_case_can_be_named_whatever_build_holds_it() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let inventory = Inventory::read(&root).expect("read .config/device-tests.tsv");
        let shared = SharedGpuChecks::read(&root).expect("read the short checks");
        let every: Vec<String> = inventory
            .every_case(None)
            .iter()
            .map(TestCase::full_name)
            .collect();
        let manifest = exact_cases(&inventory, &shared, &every).expect("every listed case starts");
        assert!(manifest.total_cases() >= every.len());
        assert_eq!(manifest.ignored_sdk_sprite.len(), 1);
        for build in manifest
            .other
            .keys()
            .filter(|build| build.variant() != "workspace")
        {
            // Panics here rather than on the day somebody asks for the case.
            assert!(build.variant().split(':').count() >= 3, "{build:?}");
        }

        let place = |name: &str| {
            let manifest = exact_cases(&sample_inventory(), &shared, &[name.to_owned()]).unwrap();
            manifest.other.into_keys().next().map(|build| build.label())
        };
        assert_eq!(place("water-scene::it foam_scene_gpu::wind_sweep"), None);
        assert_eq!(
            place("water-scene::it foam_scene_gpu::ten_minutes").unwrap(),
            "long:water-scene:it::foam_scene_gpu:release"
        );
        assert_eq!(
            place("thrum-engine draws::on_metal").unwrap(),
            "ignored:feature:thrum-engine:multiplayer,dev"
        );
    }

    #[test]
    fn a_line_that_leaves_the_list_selects_its_package() {
        let before =
            Inventory::parse("sea::it\tdraws\tworkspace\nsky\topens\tworkspace\n").unwrap();
        let now = Inventory::parse("sea::it\tdraws\tworkspace, draw-probe\n").unwrap();
        assert_eq!(before.unlisted_in(&now), BTreeSet::from(["sky".to_owned()]));
        assert_eq!(now.unlisted_in(&before), BTreeSet::new());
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
        assert!(parse_cli(&to_vec(&[])).is_err());
        assert!(parse_cli(&to_vec(&["--workspace", "--changed"])).is_err());
        assert!(parse_cli(&to_vec(&["--workspace", "--short"])).is_err());
        assert!(parse_cli(&to_vec(&["--short", "--changed"])).is_err());
        assert!(parse_cli(&to_vec(&["--workspace", "-p", "water-scene"])).is_err());
        assert!(parse_cli(&to_vec(&["--paths"])).is_err());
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
                "(binary_id(=other) & (test(=solo)))",
                "-E",
                "(binary_id(=pkg::it) & (test(=a::one) | test(=b::two)))",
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

    /// `./dev gpu-tests`' three verdicts, from its own first-pass reconciliation and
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
            let mut totals = RunTotals::default();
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
            use super::super::{Inventory, exact_cases, parse_cli, short::SharedGpuChecks};
            let args = ["--case", "p::it a::gpu_case", "--case", "p lib_gpu"].map(String::from);
            let options = parse_cli(&args).unwrap();
            assert_eq!(options.cases, ["p::it a::gpu_case", "p lib_gpu"]);
            let mixed = ["--case", "p::it a::gpu_case", "--workspace"].map(String::from);
            assert!(parse_cli(&mixed).is_err());
            let inventory =
                Inventory::parse("p::it\ta::gpu_case\tworkspace\np\tlib_gpu\tworkspace\n").unwrap();
            let shared = SharedGpuChecks::default();
            let manifest = exact_cases(&inventory, &shared, &options.cases).unwrap();
            let names: Vec<String> = manifest.workspace.iter().map(TestCase::full_name).collect();
            assert_eq!(names, ["p::it a::gpu_case", "p lib_gpu"]);
            assert!(exact_cases(&inventory, &shared, &["p::it a::cpu_case".to_owned()]).is_err());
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
