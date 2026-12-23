//! The merge selection of `./dev check` (GATE-TIME mechanism 4): the workspace packages whose test
//! binaries a change can reach, by Cargo's own graph, the path rules and the declared edges.
//!
//! The change is every path that differs between the checkout and its merge base with the main
//! branch, uncommitted and untracked paths included. A checkout that equals main instead takes
//! what differs from its nearest ancestor in the pass record (`crate::pass_record`, WP39). Compute the dependency reach used by
//! device proofs separately from the fast CPU packages in `scoped`. Both use the same path rules
//! and declared reads. Unknown paths fall back to all packages in the tier.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::Path,
    process::Command,
};

pub(crate) mod reads;
pub(crate) mod steps;
pub(crate) mod suites;

/// The main branch a checkout's change is measured from: ORCHESTRATE.md's `Remote` and `Branch`.
pub(crate) const MAIN_BRANCH: &str = "origin/main";

/// Shared inputs select all merge guards, lints and script suites plus the runner's fast CPU tests.
/// A name that ends in `/` is a folder.
pub(crate) const SHARED_INPUTS: &[(&str, &str)] = &[
    ("Cargo.toml", "the root manifest"),
    ("Cargo.lock", "the lockfile"),
    ("rust-toolchain.toml", "the toolchain file"),
    ("clippy.toml", "the lint configuration"),
    (".cargo/", "Cargo's configuration"),
    ("dev", "`./dev` itself"),
    ("dev.ps1", "`./dev` itself"),
    ("tools/xtask/", "`tools/xtask`, the check itself"),
    (".config/nextest.toml", "the test runner's configuration"),
];

/// The tracked evidence folder, which the merge refuses new files in. Spelt in two parts, as the
/// shape rule `evidence-path` spells it, because source never names the folder outright.
pub(crate) const TRACKED_EVIDENCE: &str = concat!("docs/", "evidence/");

/// Paths that a rule below would place but that select the whole workspace.
const WHOLE_FOLDERS: &[(&str, &str)] = &[(TRACKED_EVIDENCE, "the tracked evidence folder")];

/// Folders that select no Rust tests except through a declared edge.
const NO_TEST_FOLDERS: &[&str] = &[
    "docs/",
    ".agents/",
    ".github/",
    "scripts/",
    ".config/",
    "tests/fixtures/",
];

/// A test that reads another package's files or root test data, which Cargo's graph cannot show: a
/// change under `path` selects `package`'s own test binaries as well, and nothing that depends on
/// it, because only the reader reads the path. A module that adds such a reader adds its edge here
/// in the same landing.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Edge {
    pub(crate) path: &'static str,
    pub(crate) package: &'static str,
    pub(crate) reader: &'static str,
}

// The only readers of these inputs in the CLI are SDK fixtures. They run
// on main. Keep the edges for dependency reach and the undeclared-read guard.
const SDK_FIXTURE_EDGES: &[Edge] = &[
    Edge {
        path: "crates/thrum/",
        package: "thrum-cli",
        reader: "the dev-link integration tests build and drive isolated SDK feature closures",
    },
    Edge {
        path: "crates/thrum-derive/",
        package: "thrum-cli",
        reader: "the dev-link integration tests build and drive isolated SDK feature closures",
    },
    Edge {
        path: "crates/thrum-controls/",
        package: "thrum-cli",
        reader: "the dev-link integration tests build and drive isolated SDK feature closures",
    },
    Edge {
        path: "crates/thrum-core/src/",
        package: "thrum-cli",
        reader: "the dev-link integration tests build and drive isolated SDK feature closures",
    },
];

pub(crate) fn declared_edges() -> impl Iterator<Item = &'static Edge> {
    DECLARED_EDGES.iter().chain(SDK_FIXTURE_EDGES)
}

pub(crate) const DECLARED_EDGES: &[Edge] = &[
    Edge {
        path: "crates/thrum-asset-gpu/src/",
        package: "thrum-render",
        reader: "every_cooked_pipeline_goes_through_the_seam_and_escapes_nothing scans that folder",
    },
    Edge {
        path: "docs/design/maturity.json",
        package: "thrum-cli",
        reader: "the tool embeds the ledger's capabilities, and its tests read them as `thrum describe` prints them",
    },
    Edge {
        path: "docs/sdk/",
        package: "thrum-cli",
        reader: "the named-command and dev-link message tests read the SDK guides",
    },
    Edge {
        path: "tests/fixtures/game-ui/font-source/",
        package: "thrum-cook",
        reader: "the font test support reads the original V1 font sources",
    },
    Edge {
        path: "tests/fixtures/game-ui/font-source/",
        package: "thrum-ui",
        reader: "the text and layout test support reads the V1 font sources",
    },
    Edge {
        path: "tests/fixtures/game-ui/font-source/",
        package: "v1-game",
        reader: "the font, interface and status tests read the font sources",
    },
    Edge {
        path: "tests/fixtures/game-ui/status-wide/",
        package: "v1-game",
        reader: "interface_status_switch cooks the widened font edit",
    },
    Edge {
        path: "docs/MATCH-HOSTING.md",
        package: "thrum-matches",
        reader: "the guide tests verify the operator's guide tables and prose",
    },
    Edge {
        path: "tests/fixtures/fauna/strip.thanim",
        package: "thrum-cook",
        reader: "the forest-skin tests cook and inspect the twelve-joint fauna fixture",
    },
    Edge {
        path: "tests/fixtures/fauna/strip.thanim",
        package: "thrum-asset-gpu",
        reader: "the skin fixture helper cooks the twelve-joint fauna fixture",
    },
    Edge {
        path: "examples/clearing/",
        package: "thrum-cook",
        reader: "the locomotion-set tests read the clearing example's authored sources",
    },
    Edge {
        path: "examples/clearing/",
        package: "thrum-animation",
        reader: "the native-rig tests cook and pose the clearing example's human rig",
    },
    Edge {
        path: "examples/clearing/assets/walker.thanim",
        package: "thrum-cli",
        reader: "the content-report tests inspect the clearing example's rig",
    },
    Edge {
        path: "docs/SPRITE-SHEETS.md",
        package: "thrum-cli",
        reader: "the named-commands test checks maker commands in the sprite-sheets guide",
    },
    Edge {
        path: ".config/sim2d-profile/clippy.toml",
        package: "thrum-cli",
        reader: "the rules-refusal test checks the embedded portable profile against the canonical clippy profile",
    },
    Edge {
        path: "tests/fixtures/tripwires/cooked-loader-edit-to-visible.tsv",
        package: "thrum-cook",
        reader: "the edit-to-visible bench reads its tripwire history",
    },
    Edge {
        path: "tests/fixtures/tripwires/cooked-edit.tsv",
        package: "v1-game",
        reader: "the cooked-edit bench reads its tripwire history",
    },
    Edge {
        path: "examples/crowd-2d-run/src/lib.rs",
        package: "match-proof",
        reader: "build.rs hashes ActionWire from crowd-2d-run into the rule-set identity",
    },
    Edge {
        path: "scripts/transport_relay.py",
        package: "link-proof",
        reader: "the allocations bench spawns the transport relay script",
    },
    Edge {
        path: ".config/long-tests.txt",
        package: "xtask",
        reader: "xtask parses the main-tier and feature-test list",
    },
    Edge {
        path: ".config/draw-probe-tests.txt",
        package: "xtask",
        reader: "xtask reads the draw-probe test list",
    },
    Edge {
        path: ".config/shared-gpu-checks.tsv",
        package: "xtask",
        reader: "xtask reads the shared GPU short-check mapping",
    },
    Edge {
        path: "tests/fixtures/light-baking/",
        package: "thrum-lightbake",
        reader: "the reference room tests verify the tracked shared room fixture",
    },
];

/// One normal or build workspace dependency edge of a package, from `cargo metadata --no-deps`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorkspaceDep {
    /// The depended-on workspace package's canonical name.
    pub(crate) package: String,
    /// The dependency key referenced in `[features]` (`rename` if renamed, else `package`).
    pub(crate) key: String,
    /// Whether this edge is optional (`optional = true`).
    pub(crate) optional: bool,
    /// Whether `default-features` is enabled on this dependency.
    pub(crate) default_features: bool,
    /// Extra features enabled on this dependency.
    pub(crate) features: Vec<String>,
}

/// One workspace package: its folder relative to the workspace root, its normal/build workspace
/// dependencies, its direct `dev-dependencies`, and its Cargo `[features]` table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Package {
    pub(crate) name: String,
    pub(crate) folder: String,
    /// Normal and build workspace dependencies (package names, deduplicated, optional included).
    pub(crate) dependencies: Vec<String>,
    /// Direct `dev-dependencies` on workspace packages (deduplicated).
    pub(crate) dev_dependencies: Vec<String>,
    /// Detailed normal and build workspace dependency records for feature-scoped walks.
    pub(crate) normal_build_deps: Vec<WorkspaceDep>,
    /// Cargo `[features]` table from `cargo metadata --no-deps`.
    pub(crate) features: BTreeMap<String, Vec<String>>,
    /// Whether a target of the package has doc tests: `cargo test --doc` takes it (GATE-TIME WP51).
    pub(crate) doc_tests: bool,
}

impl Package {
    /// Convenience constructor for synthetic test graphs without dev-deps or feature tables.
    #[cfg_attr(not(test), expect(dead_code, reason = "used by xtask unit tests"))]
    pub(crate) fn simple(
        name: impl Into<String>,
        folder: impl Into<String>,
        dependencies: &[&str],
    ) -> Self {
        Self {
            name: name.into(),
            folder: folder.into(),
            dependencies: dependencies.iter().map(|d| (*d).to_owned()).collect(),
            dev_dependencies: Vec::new(),
            normal_build_deps: Vec::new(),
            features: BTreeMap::new(),
            doc_tests: true,
        }
    }
}

/// A package root with the Cargo features a guard or suite enables when compiling it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PackageSpec {
    pub(crate) package: &'static str,
    pub(crate) default_features: bool,
    pub(crate) features: &'static [&'static str],
}

/// The workspace's packages, from `cargo metadata --no-deps`.
#[derive(Debug, Clone, Default)]
pub(crate) struct Graph {
    pub(crate) packages: Vec<Package>,
}

fn json_str<'a>(value: &'a serde_json::Value, key: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| format!("cargo metadata gave no {key}"))
}

/// A folder with `/` separators and no trailing one.
fn folder_text(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_owned()
}

impl Graph {
    /// Reads the output of `cargo metadata --format-version 1 --no-deps`. Every declared
    /// dependency is kept, of every kind and for every target, so the graph never misses an edge.
    pub(crate) fn from_metadata(text: &str) -> Result<Self, String> {
        let metadata: serde_json::Value =
            serde_json::from_str(text).map_err(|error| format!("cargo metadata: {error}"))?;
        let root = Path::new(json_str(&metadata, "workspace_root")?);
        let listed = metadata
            .get("packages")
            .and_then(serde_json::Value::as_array)
            .ok_or("cargo metadata gave no packages")?;
        let mut folders = BTreeMap::new();
        for package in listed {
            let manifest = Path::new(json_str(package, "manifest_path")?);
            let folder = manifest.parent().ok_or("a manifest with no folder")?;
            folders.insert(folder_text(folder), json_str(package, "name")?.to_owned());
        }
        let mut packages = Vec::new();
        for package in listed {
            let manifest = Path::new(json_str(package, "manifest_path")?);
            let folder = manifest.parent().ok_or("a manifest with no folder")?;
            let relative = folder.strip_prefix(root).map_err(|_| {
                format!(
                    "package folder {} is outside the workspace root",
                    folder.display()
                )
            })?;
            let mut dependencies = BTreeSet::new();
            let mut dev_dependencies = BTreeSet::new();
            let mut normal_build_deps = Vec::new();
            for dependency in package
                .get("dependencies")
                .and_then(serde_json::Value::as_array)
                .ok_or("cargo metadata gave no dependencies")?
            {
                let Some(path) = dependency.get("path").and_then(serde_json::Value::as_str) else {
                    continue;
                };
                let path = folder_text(&normalise(Path::new(path)));
                let Some(dep_name) = folders.get(&path) else {
                    continue;
                };
                let kind = dependency.get("kind").and_then(serde_json::Value::as_str);
                if kind == Some("dev") {
                    dev_dependencies.insert(dep_name.clone());
                    continue;
                }
                dependencies.insert(dep_name.clone());
                let key = dependency
                    .get("rename")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(dep_name.as_str())
                    .to_owned();
                let optional = dependency
                    .get("optional")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                let default_features = dependency
                    .get("uses_default_features")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(true);
                let dep_features = dependency
                    .get("features")
                    .and_then(serde_json::Value::as_array)
                    .map_or_default(|arr| {
                        arr.iter()
                            .filter_map(serde_json::Value::as_str)
                            .map(str::to_owned)
                            .collect()
                    });
                normal_build_deps.push(WorkspaceDep {
                    package: dep_name.clone(),
                    key,
                    optional,
                    default_features,
                    features: dep_features,
                });
            }
            let features = package
                .get("features")
                .and_then(serde_json::Value::as_object)
                .map_or_default(|obj| {
                    obj.iter()
                        .map(|(k, v)| {
                            let vals = v.as_array().map_or_default(|arr| {
                                arr.iter()
                                    .filter_map(serde_json::Value::as_str)
                                    .map(str::to_owned)
                                    .collect()
                            });
                            (k.clone(), vals)
                        })
                        .collect()
                });
            packages.push(Package {
                name: json_str(package, "name")?.to_owned(),
                folder: folder_text(relative),
                dependencies: dependencies.into_iter().collect(),
                dev_dependencies: dev_dependencies.into_iter().collect(),
                normal_build_deps,
                features,
                doc_tests: package
                    .get("targets")
                    .and_then(serde_json::Value::as_array)
                    .is_some_and(|targets| {
                        targets.iter().any(|target| {
                            target.get("doctest").and_then(serde_json::Value::as_bool) == Some(true)
                        })
                    }),
            });
        }
        Ok(Self { packages })
    }

    /// Runs `cargo metadata` in the checkout.
    pub(crate) fn read() -> Result<Self, String> {
        let output = crate::cargo_command()
            .args([
                "metadata",
                "--format-version",
                "1",
                "--no-deps",
                "--locked",
                "--offline",
            ])
            .output()
            .map_err(|error| format!("cargo metadata did not start: {error}"))?;
        if !output.status.success() {
            return Err(format!(
                "cargo metadata failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        Self::from_metadata(&String::from_utf8_lossy(&output.stdout))
    }

    /// The package whose folder holds `path`: the deepest, if folders nest.
    pub(crate) fn owner(&self, path: &str) -> Option<&Package> {
        self.packages
            .iter()
            .filter(|package| under(path, &package.folder))
            .max_by_key(|package| package.folder.len())
    }

    /// Forward normal and build workspace dependency closure of `package` when built with
    /// `default_features` and `extra_features`. Returns `Err(missing_package)` if a reachable
    /// package is absent from the graph so callers can fail open.
    pub(crate) fn feature_closure(
        &self,
        package: &str,
        default_features: bool,
        extra_features: &[&str],
    ) -> Result<BTreeSet<String>, String> {
        #[derive(Default)]
        struct PkgState {
            visited: bool,
            active_features: BTreeSet<String>,
            active_optional_deps: BTreeSet<String>,
            strong_dep_features: BTreeMap<String, BTreeSet<String>>,
            weak_dep_features: BTreeMap<String, BTreeSet<String>>,
        }

        fn enable_feature(pkg: &Package, feat: &str, state: &mut PkgState) -> bool {
            let mut changed = false;
            if let Some(items) = pkg.features.get(feat) {
                if state.active_features.insert(feat.to_owned()) {
                    changed = true;
                    for item in items {
                        if let Some(dep_key) = item.strip_prefix("dep:") {
                            if state.active_optional_deps.insert(dep_key.to_owned()) {
                                changed = true;
                            }
                        } else if let Some((dep_part, dep_feat)) = item.split_once('/') {
                            if let Some(dep_key) = dep_part.strip_suffix('?') {
                                if state
                                    .weak_dep_features
                                    .entry(dep_key.to_owned())
                                    .or_default()
                                    .insert(dep_feat.to_owned())
                                {
                                    changed = true;
                                }
                            } else {
                                if state.active_optional_deps.insert(dep_part.to_owned()) {
                                    changed = true;
                                }
                                if state
                                    .strong_dep_features
                                    .entry(dep_part.to_owned())
                                    .or_default()
                                    .insert(dep_feat.to_owned())
                                {
                                    changed = true;
                                }
                                if pkg.features.contains_key(dep_part)
                                    && enable_feature(pkg, dep_part, state)
                                {
                                    changed = true;
                                }
                            }
                        } else {
                            if pkg.features.contains_key(item) && enable_feature(pkg, item, state) {
                                changed = true;
                            }
                            if pkg
                                .normal_build_deps
                                .iter()
                                .any(|dep| dep.optional && dep.key == *item)
                                && state.active_optional_deps.insert(item.clone())
                            {
                                changed = true;
                            }
                        }
                    }
                }
            } else if pkg
                .normal_build_deps
                .iter()
                .any(|dep| dep.optional && dep.key == feat)
                && state.active_optional_deps.insert(feat.to_owned())
            {
                changed = true;
            }
            changed
        }

        let by_name: BTreeMap<&str, &Package> = self
            .packages
            .iter()
            .map(|pkg| (pkg.name.as_str(), pkg))
            .collect();
        let Some(root_pkg) = by_name.get(package) else {
            return Err(package.to_owned());
        };
        let mut states: BTreeMap<String, PkgState> = BTreeMap::new();
        let mut queue = VecDeque::new();
        {
            let state = states.entry(root_pkg.name.clone()).or_default();
            state.visited = true;
            if default_features && root_pkg.features.contains_key("default") {
                enable_feature(root_pkg, "default", state);
            }
            for &feat in extra_features {
                enable_feature(root_pkg, feat, state);
            }
        }
        queue.push_back(root_pkg.name.clone());

        while let Some(name) = queue.pop_front() {
            let Some(pkg) = by_name.get(name.as_str()) else {
                return Err(name);
            };
            let (active_opt, strong, weak) = {
                let state = states.get(&name).expect("queued package has state");
                (
                    state.active_optional_deps.clone(),
                    state.strong_dep_features.clone(),
                    state.weak_dep_features.clone(),
                )
            };
            if pkg.normal_build_deps.is_empty() && !pkg.dependencies.is_empty() {
                // Synthetic test graph without detailed dependency records: treat all as active.
                for dep_name in &pkg.dependencies {
                    let Some(dep_pkg) = by_name.get(dep_name.as_str()) else {
                        return Err(dep_name.clone());
                    };
                    let state = states.entry(dep_pkg.name.clone()).or_default();
                    let mut changed = false;
                    if !state.visited {
                        state.visited = true;
                        changed = true;
                    }
                    if dep_pkg.features.contains_key("default")
                        && enable_feature(dep_pkg, "default", state)
                    {
                        changed = true;
                    }
                    if changed {
                        queue.push_back(dep_pkg.name.clone());
                    }
                }
                continue;
            }
            for dep in &pkg.normal_build_deps {
                if dep.optional && !active_opt.contains(&dep.key) {
                    continue;
                }
                let Some(dep_pkg) = by_name.get(dep.package.as_str()) else {
                    return Err(dep.package.clone());
                };
                let state = states.entry(dep_pkg.name.clone()).or_default();
                let mut changed = false;
                if !state.visited {
                    state.visited = true;
                    changed = true;
                }
                if dep.default_features
                    && dep_pkg.features.contains_key("default")
                    && enable_feature(dep_pkg, "default", state)
                {
                    changed = true;
                }
                for feat in &dep.features {
                    if enable_feature(dep_pkg, feat, state) {
                        changed = true;
                    }
                }
                if let Some(extra) = strong.get(&dep.key) {
                    for feat in extra {
                        if enable_feature(dep_pkg, feat, state) {
                            changed = true;
                        }
                    }
                }
                if let Some(extra) = weak.get(&dep.key) {
                    for feat in extra {
                        if enable_feature(dep_pkg, feat, state) {
                            changed = true;
                        }
                    }
                }
                if changed {
                    queue.push_back(dep_pkg.name.clone());
                }
            }
        }

        Ok(states
            .into_iter()
            .filter_map(|(name, state)| state.visited.then_some(name))
            .collect())
    }
}

/// Removes `.` and `..` from a path without touching the file system.
fn normalise(path: &Path) -> std::path::PathBuf {
    let mut out = std::path::PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// Whether `path` is `folder` or lies under it.
fn under(path: &str, folder: &str) -> bool {
    path == folder
        || path
            .strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Whether `path` matches a rule's name, where a name that ends in `/` is a folder.
pub(crate) fn matches(path: &str, rule: &str) -> bool {
    match rule.strip_suffix('/') {
        Some(folder) => under(path, folder),
        None => path == rule,
    }
}

/// What one changed path selects by the path rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Rule {
    /// The whole workspace, for the reason given.
    Whole(String),
    /// No Rust test.
    NoTest(&'static str),
    /// This package and every package that depends on it.
    Package(String),
}

/// The path rules, in order: a shared input or the tracked evidence folder runs everything; a
/// package's folder selects the package (Markdown included); outside every package, Markdown and
/// the folders no Rust test reads run nothing; anything else runs everything.
pub(crate) fn rule(graph: &Graph, path: &str) -> Rule {
    if let Some((_, what)) = SHARED_INPUTS.iter().find(|(name, _)| matches(path, name)) {
        return Rule::Whole(format!("{path} is {what}, a shared input"));
    }
    if let Some((_, what)) = WHOLE_FOLDERS.iter().find(|(name, _)| matches(path, name)) {
        return Rule::Whole(format!("{path} is under {what}, which selects everything"));
    }
    if let Some(package) = graph.owner(path) {
        return Rule::Package(package.name.clone());
    }
    if Path::new(path)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
    {
        return Rule::NoTest("Markdown");
    }
    if let Some(folder) = NO_TEST_FOLDERS.iter().find(|name| matches(path, name)) {
        return Rule::NoTest(folder);
    }
    Rule::Whole(format!(
        "{path} has no path rule (a new folder outside a package adds one)"
    ))
}

/// All inputs that can affect a test binary of one workspace package: its own files (Markdown
/// included), every workspace package it depends on (transitively), and every declared-edge path
/// outside them that its package reads.
///
/// Both the merge selection and the GPU proof fingerprint ask [`package_inputs`], so one list
/// serves every question asked of a test binary's inputs (GATE-TIME WP46).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PackageInputs {
    /// The package itself and its transitive workspace dependencies (forward closure).
    pub(crate) packages: BTreeSet<String>,
    /// Workspace-relative folders of those packages, keyed by package name.
    pub(crate) folders: BTreeMap<String, String>,
    /// Declared edges whose reader is this package.
    pub(crate) edges: Vec<&'static Edge>,
}

/// Returns the effective inputs of a test binary in `package` on `graph`: its package's files
/// (Markdown included), its direct `dev-dependencies`, the workspace packages any of those depend
/// on through normal or build dependencies (keeping optional dependencies unified as in
/// `--workspace` builds), and each path outside them that a declared edge gives `package`.
pub(crate) fn package_inputs(graph: &Graph, package: &str) -> PackageInputs {
    let by_name: BTreeMap<&str, &Package> = graph
        .packages
        .iter()
        .map(|pkg| (pkg.name.as_str(), pkg))
        .collect();
    let mut packages = BTreeSet::new();
    let mut folders = BTreeMap::new();
    let mut queue = VecDeque::new();
    packages.insert(package.to_owned());
    queue.push_back(package.to_owned());
    // Cross at most one dev-dependency hop from `package` itself; every subsequent hop follows
    // normal and build dependencies only, matching Cargo's compilation of `[dev-dependencies]`.
    if let Some(root) = by_name.get(package) {
        for dev in &root.dev_dependencies {
            if packages.insert(dev.clone()) {
                queue.push_back(dev.clone());
            }
        }
    }
    while let Some(name) = queue.pop_front() {
        if let Some(pkg) = by_name.get(name.as_str()) {
            folders.insert(pkg.name.clone(), pkg.folder.clone());
            for dep in &pkg.dependencies {
                if packages.insert(dep.clone()) {
                    queue.push_back(dep.clone());
                }
            }
        }
    }
    let edges = declared_edges()
        .filter(|edge| edge.package == package)
        .collect();
    PackageInputs {
        packages,
        folders,
        edges,
    }
}

/// The path to the main-tier and feature-test list.
const LONG_TESTS_LIST: &str = ".config/long-tests.txt";

/// Extracts every package name that has a `features=` line in `.config/long-tests.txt`.
pub(crate) fn long_tests_feature_packages(text: &str) -> BTreeSet<String> {
    let mut packages = BTreeSet::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        let mut parts = line.split_whitespace();
        let Some(package) = parts.next() else {
            continue;
        };
        if parts.any(|part| part.starts_with("features=")) {
            packages.insert(package.to_owned());
        }
    }
    packages
}

/// What `./dev check` runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Selection {
    /// Every test binary of the workspace, and why.
    Whole(String),
    /// The test binaries of these packages, each with why it was selected; empty runs no Rust test.
    Packages(BTreeMap<String, String>),
}

/// Selects from the changed paths: every package whose [`package_inputs`] intersects `paths`. One
/// path the rules send to the whole workspace runs everything.
#[cfg_attr(not(test), expect(dead_code, reason = "used by selection unit tests"))]
pub(crate) fn select(graph: &Graph, paths: &[String]) -> Selection {
    select_with_feature_packages(graph, paths, Ok(BTreeSet::new()))
}

fn select_with_feature_packages(
    graph: &Graph,
    paths: &[String],
    feature_packages: Result<BTreeSet<String>, String>,
) -> Selection {
    let mut seed_reasons: BTreeMap<String, String> = BTreeMap::new();
    for path in paths {
        match rule(graph, path) {
            Rule::Whole(why) => return Selection::Whole(why),
            Rule::NoTest(_) => {}
            Rule::Package(name) => {
                seed_reasons
                    .entry(name)
                    .or_insert_with(|| format!("holds the changed path {path}"));
            }
        }
    }

    // Shortest valid dependency hop from any changed package (transitive normal/build, then at
    // most one dev-dependency hop), for human-readable selection reasons.
    let mut dep_reasons = seed_reasons.clone();
    let mut queue: VecDeque<String> = seed_reasons.keys().cloned().collect();
    while let Some(name) = queue.pop_front() {
        for dependant in &graph.packages {
            if dependant.dependencies.contains(&name) && !dep_reasons.contains_key(&dependant.name)
            {
                dep_reasons.insert(dependant.name.clone(), format!("depends on {name}"));
                queue.push_back(dependant.name.clone());
            }
        }
    }
    let normal_reached: BTreeSet<String> = dep_reasons.keys().cloned().collect();
    for dependant in &graph.packages {
        if dep_reasons.contains_key(&dependant.name) {
            continue;
        }
        if let Some(dev) = dependant
            .dev_dependencies
            .iter()
            .find(|dev| normal_reached.contains(dev.as_str()))
        {
            dep_reasons.insert(dependant.name.clone(), format!("depends on {dev}"));
        }
    }

    // Every candidate package: those in the graph plus any named by a declared edge.
    let mut candidates: BTreeSet<&str> =
        graph.packages.iter().map(|pkg| pkg.name.as_str()).collect();
    candidates.extend(declared_edges().map(|edge| edge.package));

    let mut chosen = BTreeMap::new();
    for candidate in candidates {
        let inputs = package_inputs(graph, candidate);
        let touched_package = inputs.folders.iter().find_map(|(pkg, folder)| {
            paths
                .iter()
                .find(|path| under(path, folder))
                .map(|path| (pkg, path))
        });
        if let Some((pkg, path)) = touched_package {
            let reason = dep_reasons.get(candidate).cloned().unwrap_or_else(|| {
                if pkg == candidate {
                    format!("holds the changed path {path}")
                } else {
                    format!("depends on {pkg}")
                }
            });
            chosen.insert(candidate.to_owned(), reason);
            continue;
        }
        if let Some((edge, path)) = inputs.edges.iter().find_map(|edge| {
            paths
                .iter()
                .find(|path| matches(path, edge.path))
                .map(|path| (*edge, path))
        }) {
            chosen.insert(
                candidate.to_owned(),
                format!(
                    "a declared edge: {path} is under {}, and {}",
                    edge.path, edge.reader
                ),
            );
        }
    }
    if paths.iter().any(|path| matches(path, LONG_TESTS_LIST)) {
        match feature_packages {
            Ok(packages) => {
                for package in packages {
                    chosen
                        .entry(package)
                        .or_insert_with(|| format!("has a features= line in {LONG_TESTS_LIST}"));
                }
            }
            Err(why) => {
                return Selection::Whole(format!(
                    "{LONG_TESTS_LIST} changed and cannot be read: {why}"
                ));
            }
        }
    }
    Selection::Packages(chosen)
}

pub(crate) fn git(dir: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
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
}

pub(crate) fn nul_paths(bytes: &[u8]) -> impl Iterator<Item = String> + '_ {
    bytes
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8_lossy(path).into_owned())
}

/// A checkout's change against `main`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Change {
    /// The merge base with `main`, and every path that differs between the checkout and it.
    Differs { base: String, paths: Vec<String> },
    /// Nothing differs from the merge base `base`, as on main itself.
    Equal { base: String },
}

/// The change: the merge base with `main`, and every path that differs between the checkout and
/// it, uncommitted and untracked paths included. A renamed file counts at both its paths. An
/// error says why the change cannot be computed, and the check then runs the whole workspace.
pub(crate) fn change(dir: &Path, main: &str) -> Result<Change, String> {
    let base = git(dir, &["merge-base", "HEAD", main])
        .map_err(|error| format!("this checkout has no merge base with {main} ({error})"))?;
    let base = String::from_utf8_lossy(&base).trim().to_owned();
    let mut paths: BTreeSet<String> = nul_paths(&git(
        dir,
        &["diff", "--name-only", "--no-renames", "-z", &base, "--"],
    )?)
    .collect();
    paths.extend(nul_paths(&git(
        dir,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )?));
    if paths.is_empty() {
        return Ok(Change::Equal { base });
    }
    Ok(Change::Differs {
        base,
        paths: paths.into_iter().collect(),
    })
}

/// The Rust test and script-suite selections, with the lines printed by both entry points.
pub(crate) struct CheckSelection {
    pub(crate) rust: Selection,
    pub(crate) direct: Option<BTreeSet<String>>,
    /// The doc tests and feature lines of the packages in `direct` (GATE-TIME WP51).
    pub(crate) builds: crate::touched_builds::Builds,
    pub(crate) suites: suites::Selection,
    /// The steps of `./dev check` the change runs (GATE-TIME WP38).
    pub(crate) steps: steps::Selection,
    pub(crate) lines: Vec<String>,
}

const MAIN_ONLY: &str = "Workspace-tests on main runs the tests, doc tests and feature cases of packages that depend on these, SDK fixtures, refusal controls, external game rules, exact-baseline, cache, admission, merge-window and display-host drills. The reference guard still runs here.";

/// The lines that name the doc tests and feature lines `builds` runs, reading the main-tier list
/// in `dir` for the feature lines' names.
fn builds_report(dir: &Path, builds: &crate::touched_builds::Builds) -> Vec<String> {
    let list = std::fs::read_to_string(dir.join(LONG_TESTS_LIST))
        .map_err(|error| error.to_string())
        .and_then(|text| crate::main_tier_list(&text));
    builds.report(
        list.as_ref()
            .map(|list| list.features.as_slice())
            .map_err(String::as_str),
    )
}

impl CheckSelection {
    /// The selection for what a check on this checkout judges (GATE-TIME WP39), or the pass entry
    /// it relies on when the checkout equals main and its own tree has one, so nothing runs.
    pub(crate) fn for_checkout(dir: &Path) -> Result<Self, crate::pass_record::Entry> {
        use crate::pass_record::{Judged, judged};
        match judged(dir, MAIN_BRANCH, "check") {
            Judged::Passed(entry) => Err(entry),
            Judged::Change { whence, paths, .. } => Ok(Self::for_paths(dir, &paths, &whence)),
            Judged::Whole(why) => Ok(Self::whole(why)),
        }
    }

    pub(crate) fn for_paths(dir: &Path, paths: &[String], whence: &str) -> Self {
        let graph = match Graph::read() {
            Ok(graph) => graph,
            Err(error) => {
                return Self::whole(format!("the dependency graph cannot be read: {error}"));
            }
        };
        Self::with_graph(dir, &graph, paths, whence, || {
            // One reading of `scripts/` serves the suites and the guards.
            suites::script_closures(dir, paths, &Self::script_roots())
                .map_err(|error| error.to_string())
        })
    }

    /// The scripts whose reach by name the selection reads: the declared suites and the guards.
    pub(crate) fn script_roots() -> Vec<String> {
        let mut roots = suites::roots();
        roots.extend(steps::GUARDS.iter().map(|guard| guard.script.to_owned()));
        roots
    }

    /// The selection for `paths` on `graph`, where `closures` gives what
    /// [`script_roots`](Self::script_roots) reach by name, read only when the change selects by it.
    pub(crate) fn with_graph(
        dir: &Path,
        graph: &Graph,
        paths: &[String],
        whence: &str,
        closures: impl FnOnce() -> Result<suites::Dependencies, String>,
    ) -> Self {
        let feature_packages = if paths.iter().any(|path| matches(path, LONG_TESTS_LIST)) {
            std::fs::read_to_string(dir.join(LONG_TESTS_LIST))
                .map(|text| long_tests_feature_packages(&text))
                .map_err(|error| error.to_string())
        } else {
            Ok(BTreeSet::new())
        };
        let rust = select_with_feature_packages(graph, paths, feature_packages);
        let (suites, steps) = match &rust {
            Selection::Whole(why) => (
                suites::Selection::All(why.clone()),
                steps::Selection::All(why.clone()),
            ),
            Selection::Packages(_) => {
                let closures = closures();
                (
                    suites::select(dir, graph, paths, &closures),
                    steps::select(
                        graph,
                        paths,
                        &rust,
                        &steps::GuardReads::read(dir, &closures),
                    ),
                )
            }
        };
        let direct = crate::scoped::packages(graph, paths);
        let builds = crate::touched_builds::Builds::for_set(graph, direct.as_ref());
        let mut lines = report(&rust, Some((graph, whence, paths)));
        if let Some(names) = &direct {
            if !names.is_empty() {
                lines.push(format!(
                    "selected: the test binaries of {} packages for fast CPU tests",
                    names.len()
                ));
            }
            lines.push(format!(
                "Merge CPU packages [{}]. Workspace-tests on main covers downstream packages too.",
                names.iter().cloned().collect::<Vec<_>>().join(", ")
            ));
        } else {
            lines.push(
                "selected: the whole workspace for fast CPU tests (unknown input)".to_owned(),
            );
        }
        lines.extend(builds_report(dir, &builds));
        lines.push(suites.report());
        lines.extend(steps.report());
        lines.push(MAIN_ONLY.to_owned());
        Self {
            rust,
            direct,
            builds,
            suites,
            steps,
            lines,
        }
    }

    pub(crate) fn whole(why: String) -> Self {
        let suites = suites::Selection::All(why.clone());
        let steps = steps::Selection::All(why.clone());
        let rust = Selection::Whole(why);
        let mut lines = report(&rust, None);
        lines.push("selected: the whole workspace for this tier".to_owned());
        lines.extend(crate::touched_builds::Builds::Whole.report(Ok(&[])));
        lines.push(MAIN_ONLY.to_owned());
        lines.push(suites.report());
        lines.extend(steps.report());
        Self {
            rust,
            direct: None,
            builds: crate::touched_builds::Builds::Whole,
            suites,
            steps,
            lines,
        }
    }
}

/// How many changed paths the report lists by name.
const LISTED_PATHS: usize = 12;

/// What the check prints about its selection; `change` is the graph, where the paths came from,
/// and the paths.
pub(crate) fn report(
    selection: &Selection,
    change: Option<(&Graph, &str, &[String])>,
) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some((graph, whence, paths)) = change {
        lines.push(format!("the change: {} paths {whence}", paths.len()));
        for path in paths.iter().take(LISTED_PATHS) {
            let what = match rule(graph, path) {
                Rule::Whole(_) => "the whole workspace".to_owned(),
                Rule::NoTest(why) => format!("no Rust test ({why})"),
                Rule::Package(name) => format!("package {name}"),
            };
            lines.push(format!("  {path}: {what}"));
        }
        if paths.len() > LISTED_PATHS {
            lines.push(format!("  and {} more", paths.len() - LISTED_PATHS));
        }
    }
    match selection {
        Selection::Whole(why) => {
            lines.push(format!(
                "dependency reach: the whole workspace, because {why}"
            ));
        }
        Selection::Packages(chosen) if chosen.is_empty() => {
            lines.push("selected: no Rust test binary; the change reaches no package".to_owned());
        }
        Selection::Packages(chosen) => {
            lines.push(format!("dependency reach: {} packages", chosen.len()));
            for (name, why) in chosen {
                lines.push(format!("  {name}: {why}"));
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::{
        Change, Graph, MAIN_BRANCH, Package, Rule, Selection, TRACKED_EVIDENCE, change,
        declared_edges, rule, select,
    };
    use std::path::Path;

    /// The cargo-nextest filter for a selection of packages, or `None` for the whole workspace.
    fn nextest_filter(selection: &Selection) -> Option<String> {
        match selection {
            Selection::Whole(_) => None,
            Selection::Packages(chosen) if chosen.is_empty() => Some("none()".to_owned()),
            Selection::Packages(chosen) => Some(
                chosen
                    .keys()
                    .map(|name| format!("package(={name})"))
                    .collect::<Vec<_>>()
                    .join(" | "),
            ),
        }
    }

    /// A small workspace shaped like Thrum's: `core` at the bottom, `render` on it, `asset-gpu`
    /// on `render`, a game on everything, a model nothing depends on, and edges of each kind.
    fn graph() -> Graph {
        let package = |name: &str, folder: &str, dependencies: &[&str]| {
            Package::simple(name, folder, dependencies)
        };
        Graph {
            packages: vec![
                package("thrum-core", "crates/thrum-core", &[]),
                package("thrum-render", "crates/thrum-render", &["thrum-core"]),
                package(
                    "thrum-asset-gpu",
                    "crates/thrum-asset-gpu",
                    &["thrum-render"],
                ),
                package("thrum-cook", "crates/thrum-cook", &["thrum-asset-gpu"]),
                package("thrum-rain-model", "crates/thrum-rain-model", &[]),
                package("thrum-test-support", "crates/thrum-test-support", &[]),
                package("thrum-sea", "crates/thrum-sea", &["thrum-test-support"]),
                package(
                    "v1-game",
                    "examples/v1-game",
                    &["thrum-cook", "thrum-render"],
                ),
                package("v1-game-ios", "examples/v1-game-ios", &["v1-game"]),
                package("xtask", "tools/xtask", &[]),
            ],
        }
    }

    fn picked(paths: &[&str]) -> Selection {
        select(
            &graph(),
            &paths.iter().map(|p| (*p).to_owned()).collect::<Vec<_>>(),
        )
    }

    fn names(selection: &Selection) -> Vec<&str> {
        match selection {
            Selection::Packages(chosen) => chosen.keys().map(String::as_str).collect(),
            Selection::Whole(why) => panic!("expected packages, got the whole workspace: {why}"),
        }
    }

    fn whole(selection: &Selection) -> &str {
        match selection {
            Selection::Whole(why) => why,
            Selection::Packages(chosen) => panic!("expected the whole workspace, got {chosen:?}"),
        }
    }

    #[test]
    fn selection_of_a_package_nothing_depends_on_is_that_package() {
        let selection = picked(&["crates/thrum-rain-model/src/lib.rs"]);
        assert_eq!(names(&selection), ["thrum-rain-model"]);
        assert_eq!(
            nextest_filter(&selection).as_deref(),
            Some("package(=thrum-rain-model)")
        );
    }

    #[test]
    fn selection_of_a_package_others_depend_on_takes_every_dependant() {
        let selection = picked(&["crates/thrum-core/src/lib.rs"]);
        assert_eq!(
            names(&selection),
            [
                "thrum-asset-gpu",
                "thrum-cli",
                "thrum-cook",
                "thrum-core",
                "thrum-render",
                "v1-game",
                "v1-game-ios"
            ]
        );
        let Selection::Packages(chosen) = selection else {
            unreachable!()
        };
        assert_eq!(
            chosen["thrum-core"],
            "holds the changed path crates/thrum-core/src/lib.rs"
        );
        assert_eq!(chosen["thrum-render"], "depends on thrum-core");
        // The shortest chain: the game depends on render directly.
        assert_eq!(chosen["v1-game"], "depends on thrum-render");
        assert_eq!(chosen["v1-game-ios"], "depends on v1-game");
    }

    #[test]
    fn selection_follows_a_dev_and_a_build_dependency_from_cargo_metadata() {
        let metadata = r#"{"workspace_root": "/w", "packages": [
            {"name": "support", "manifest_path": "/w/crates/support/Cargo.toml", "dependencies": []},
            {"name": "gen", "manifest_path": "/w/crates/gen/Cargo.toml", "dependencies": []},
            {"name": "sea", "manifest_path": "/w/crates/sea/Cargo.toml", "dependencies": [
                {"name": "support", "kind": "dev", "path": "/w/crates/support"},
                {"name": "generator", "rename": "gen", "kind": "build", "path": "/w/crates/sea/../gen"},
                {"name": "serde", "kind": null}
            ]},
            {"name": "game", "manifest_path": "/w/examples/game/Cargo.toml", "dependencies": [
                {"name": "sea", "kind": null, "target": "cfg(target_os = \"macos\")", "path": "/w/crates/sea"}
            ]}
        ]}"#;
        let graph = Graph::from_metadata(metadata).unwrap();
        let sea = &graph.packages[2];
        assert_eq!(sea.folder, "crates/sea");
        assert_eq!(sea.dependencies, ["gen"]);
        assert_eq!(sea.dev_dependencies, ["support"]);
        let paths = |path: &str| vec![path.to_owned()];
        // Only a dev dependency joins sea to support: sea is selected, but game (which depends on
        // sea) does not compile sea's dev-dependencies and is not selected (GATE-TIME WP48).
        assert_eq!(
            names(&select(&graph, &paths("crates/support/src/lib.rs"))),
            ["sea", "support"]
        );
        assert_eq!(
            names(&select(&graph, &paths("crates/gen/src/lib.rs"))),
            ["game", "gen", "sea"]
        );
    }

    #[test]
    fn selection_takes_a_dev_dependency_edge_in_the_graph() {
        // thrum-sea uses thrum-test-support only in its tests.
        assert_eq!(
            names(&picked(&["crates/thrum-test-support/src/lib.rs"])),
            ["thrum-sea", "thrum-test-support"]
        );
    }

    #[test]
    fn selection_of_a_declared_edge_adds_the_reader_and_none_of_its_dependants() {
        let selection = picked(&["crates/thrum-asset-gpu/src/staging.rs"]);
        // render by the edge; asset-gpu, cook and the game by the graph. Nothing that depends on
        // render alone joins through the edge.
        assert_eq!(
            names(&selection),
            [
                "thrum-asset-gpu",
                "thrum-cook",
                "thrum-render",
                "v1-game",
                "v1-game-ios"
            ]
        );
        let Selection::Packages(chosen) = &selection else {
            unreachable!()
        };
        assert!(
            chosen["thrum-render"]
                .starts_with("a declared edge: crates/thrum-asset-gpu/src/staging.rs"),
            "{}",
            chosen["thrum-render"]
        );
        // A file of asset-gpu outside the scanned folder is not under the edge.
        assert!(
            !names(&picked(&["crates/thrum-asset-gpu/tests/mapped_indices.rs"]))
                .contains(&"thrum-render")
        );
        // A package that depends on render and not on asset-gpu is not selected by the edge.
        let mut graph = graph();
        graph.packages.push(Package::simple(
            "thrum-clouds",
            "crates/thrum-clouds",
            &["thrum-render"],
        ));
        let selection = select(&graph, &["crates/thrum-asset-gpu/src/lib.rs".to_owned()]);
        assert!(!names(&selection).contains(&"thrum-clouds"));
        // Each edge names a path outside the package it selects.
        for edge in declared_edges() {
            assert!(!edge.path.is_empty(), "empty declared edge");
            let owner = rule(&graph, edge.path.trim_end_matches('/'));
            assert_ne!(owner, Rule::Package(edge.package.into()), "{}", edge.path);
        }
    }

    #[test]
    fn selection_runs_the_whole_workspace_for_each_shared_input() {
        for path in [
            "Cargo.toml",
            "Cargo.lock",
            "rust-toolchain.toml",
            "clippy.toml",
            ".cargo/config.toml",
            "dev",
            "dev.ps1",
            "tools/xtask/src/main.rs",
            "tools/xtask/Cargo.toml",
            ".config/nextest.toml",
        ] {
            let why = whole(&picked(&["crates/thrum-rain-model/src/lib.rs", path])).to_owned();
            assert!(
                why.starts_with(path) && why.contains("a shared input"),
                "{path}: {why}"
            );
        }
        // A package's own manifest is the package's, not the root manifest.
        assert_eq!(
            names(&picked(&["crates/thrum-rain-model/Cargo.toml"])),
            ["thrum-rain-model"]
        );
    }

    #[test]
    fn selection_runs_the_whole_workspace_for_a_path_with_no_rule() {
        let record = format!("{TRACKED_EVIDENCE}WATER/M2/record.json");
        for path in [
            record.as_str(),
            "newfolder/thing.rs",
            ".gitignore",
            "crates/orphan/src/lib.rs",
        ] {
            assert!(!whole(&picked(&[path])).is_empty(), "{path}");
        }
        assert!(whole(&picked(&["newfolder/thing.rs"])).contains("no path rule"));
        let evidence = |name: &str| format!("{TRACKED_EVIDENCE}{name}");
        assert!(whole(&picked(&[&evidence("a.png")])).contains("tracked evidence"));
        // Markdown in the tracked evidence folder still selects everything.
        assert!(whole(&picked(&[&evidence("WATER/M2.md")])).contains("tracked evidence"));
    }

    #[test]
    fn root_test_data_selects_only_its_declared_readers() {
        assert_eq!(
            names(&picked(&["tests/fixtures/game-ui/font-source/a.ttf"])),
            ["thrum-cook", "thrum-ui", "v1-game"]
        );
        assert_eq!(
            names(&picked(&["tests/fixtures/game-ui/status-wide/a.ttf"])),
            ["v1-game"]
        );
        assert_eq!(
            names(&picked(&["tests/fixtures/tripwires/cooked-edit.tsv"])),
            ["v1-game"]
        );
        for path in [
            "tests/fixtures/new-folder/data",
            "tests/fixtures/game-ui/font-source-other/a.ttf",
        ] {
            assert!(names(&picked(&[path])).is_empty(), "{path}");
        }
        assert_eq!(
            names(&picked(&[
                "crates/thrum-rain-model/src/lib.rs",
                "tests/fixtures/new-folder/data"
            ])),
            ["thrum-rain-model"]
        );
    }

    #[test]
    fn selection_takes_no_rust_test_for_documents_scripts_and_guard_data() {
        for path in [
            "README.md",
            "docs/plans/GATE-TIME/DONE.json",
            "docs/design/design-digests.json",
            ".agents/skills/thrum-engineering/SKILL.md",
            ".github/workflows/ci.yml",
            "scripts/repo_check.py",
            ".config/architecture.toml",
            ".config/sim2d-profile/profile.json",
        ] {
            assert_eq!(
                picked(&[path]),
                Selection::Packages(std::collections::BTreeMap::default()),
                "{path}"
            );
        }
        let empty = picked(&["scripts/repo_check.py", "AGENTS.md"]);
        assert_eq!(nextest_filter(&empty).as_deref(), Some("none()"));
    }

    #[test]
    fn selection_places_a_path_in_the_package_whose_folder_holds_it() {
        let graph = graph();
        // examples/v1-game is a prefix of examples/v1-game-ios's folder text, not its folder.
        assert_eq!(
            rule(&graph, "examples/v1-game-ios/src/lib.rs"),
            Rule::Package("v1-game-ios".into())
        );
        assert_eq!(
            rule(&graph, "examples/v1-game/src/lib.rs"),
            Rule::Package("v1-game".into())
        );
        assert!(matches!(
            rule(&graph, "examples/v1-gamex/a.rs"),
            Rule::Whole(_)
        ));
    }

    #[test]
    fn selection_of_a_change_holds_uncommitted_and_untracked_paths() {
        let dir = std::env::temp_dir().join(format!("xtask-selection-{}", std::process::id()));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        std::fs::create_dir_all(dir.join("crates/a/src")).unwrap();
        let git = |args: &[&str]| {
            let status = std::process::Command::new("git")
                .arg("-C")
                .arg(&dir)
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
            assert!(status.status.success(), "git {args:?}: {status:?}");
        };
        git(&["init", "--quiet", "--initial-branch=work"]);
        // No main branch yet: no merge base.
        std::fs::write(dir.join("crates/a/src/lib.rs"), "a").unwrap();
        std::fs::write(dir.join("crates/a/src/old.rs"), "old").unwrap();
        git(&["add", "."]);
        git(&["commit", "--quiet", "-m", "start"]);
        let no_base = change(&dir, MAIN_BRANCH).unwrap_err();
        assert!(no_base.contains("no merge base"), "{no_base}");
        git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        assert!(matches!(
            change(&dir, MAIN_BRANCH).unwrap(),
            Change::Equal { .. }
        ));
        // A commit, a rename, an uncommitted edit, a staged file and an untracked one all count.
        std::fs::write(dir.join("committed.rs"), "c").unwrap();
        git(&["add", "."]);
        git(&["commit", "--quiet", "-m", "c"]);
        git(&["mv", "crates/a/src/old.rs", "crates/a/src/new.rs"]);
        std::fs::write(dir.join("staged.rs"), "s").unwrap();
        git(&["add", "staged.rs"]);
        std::fs::write(dir.join("crates/a/src/lib.rs"), "changed").unwrap();
        std::fs::write(dir.join("untracked.rs"), "u").unwrap();
        let Change::Differs { base, paths } = change(&dir, MAIN_BRANCH).unwrap() else {
            panic!("the checkout differs from main");
        };
        assert_eq!(base.len(), 40);
        assert_eq!(
            paths,
            [
                "committed.rs",
                "crates/a/src/lib.rs",
                "crates/a/src/new.rs",
                "crates/a/src/old.rs",
                "staged.rs",
                "untracked.rs"
            ]
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!Path::new(&dir).exists());
    }

    #[test]
    fn selection_for_data_readers_selects_declared_readers_and_package_markdown() {
        let mut graph = graph();
        graph.packages.extend([
            Package::simple("thrum-matches", "crates/thrum-matches", &[]),
            Package::simple("clearing", "examples/clearing", &[]),
            Package::simple("thrum-cli", "tools/thrum-cli", &["thrum-cook"]),
            Package::simple("cli-consumer", "tools/cli-consumer", &["thrum-cli"]),
        ]);
        let pick = |path: &str| -> Vec<String> {
            match select(&graph, &[path.to_owned()]) {
                Selection::Packages(chosen) => chosen.into_keys().collect(),
                Selection::Whole(why) => {
                    panic!("expected packages, got the whole workspace: {why}")
                }
            }
        };

        // (1) docs/MATCH-HOSTING.md selects thrum-matches.
        assert_eq!(pick("docs/MATCH-HOSTING.md"), ["thrum-matches"]);

        // (2) tests/fixtures/fauna/strip.thanim selects thrum-cook and thrum-asset-gpu.
        assert_eq!(
            pick("tests/fixtures/fauna/strip.thanim"),
            ["thrum-asset-gpu", "thrum-cook"]
        );

        // (3) a file under examples/clearing/ selects thrum-animation and thrum-cook beside clearing itself.
        assert_eq!(
            pick("examples/clearing/assets/hero.thanim"),
            ["clearing", "thrum-animation", "thrum-cook"]
        );

        // (4) docs/SPRITE-SHEETS.md selects thrum-cli.
        assert_eq!(pick("docs/SPRITE-SHEETS.md"), ["thrum-cli"]);

        // (5) tools/thrum-cli/templates/AGENTS.md selects thrum-cli and what depends on it.
        assert_eq!(
            pick("tools/thrum-cli/templates/AGENTS.md"),
            ["cli-consumer", "thrum-cli"]
        );

        // (6) a Markdown file inside any other package selects that package and what depends on it.
        assert_eq!(
            pick("crates/thrum-render/README.md"),
            [
                "cli-consumer",
                "thrum-asset-gpu",
                "thrum-cli",
                "thrum-cook",
                "thrum-render",
                "v1-game",
                "v1-game-ios"
            ]
        );

        // (7) a Markdown file under docs/ that no edge names selects no Rust test.
        assert_eq!(pick("docs/UNDECLARED-GUIDE.md"), Vec::<String>::new());
    }
}
