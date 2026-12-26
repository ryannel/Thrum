//! What `./dev check` and `./dev quick` run for a change: the packages whose tests it reaches, by
//! Cargo's own graph, the path rules and the declared edges, and the guards and script suites that
//! read what changed. A path no rule places selects everything.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::Path,
    process::Command,
};

pub(crate) mod reads;
pub(crate) mod steps;
pub(crate) mod suites;

/// The branch a checkout's change is measured from.
pub(crate) const MAIN_BRANCH: &str = "origin/main";

/// Shared inputs select every guard, lint and script suite plus the runner's own tests.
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

/// Folders that select no Rust tests except through a declared edge.
const NO_TEST_FOLDERS: &[&str] = &[
    "docs/",
    ".agents/",
    ".github/",
    "scripts/",
    ".config/",
    "tests/fixtures/",
    // The website, which `scripts/test_site.py` builds. Its games are no members of the workspace.
    "site/",
    // The two crates of a release, which are in no workspace.
    "crates/sdk/",
    "tools/thrum-start/",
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

// Edges for dependency reach and the undeclared-read guard. A change here does not choose the CLI's tests.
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
        path: "crates/sdk/",
        package: "thrum-cli",
        reader: "the tool compiles that crate's engine.rs, and the one_engine test builds games with it",
    },
    Edge {
        path: "tools/thrum-start/",
        package: "thrum-cli",
        reader: "the tool compiles that program's fetch.rs, and the arrival test starts the program",
    },
    Edge {
        path: "crates/thrum-asset-gpu/src/",
        package: "thrum-render",
        reader: "every_cooked_pipeline_goes_through_the_seam_and_escapes_nothing scans that folder",
    },
    Edge {
        path: "docs/sdk/",
        package: "thrum-cli",
        reader: "the tool embeds the book, and its tests hold what it says a game can do to the SDK's items",
    },
    Edge {
        path: "docs/DEV-LINK.md",
        package: "thrum-cli",
        reader: "page_requests_match_the_dev_link_in_both_directions reads its table",
    },
    Edge {
        path: "tests/fixtures/people/",
        package: "thrum-cli",
        reader: "the figure tests walk those people",
    },
    Edge {
        path: "tests/fixtures/people/",
        package: "thrum-cook",
        reader: "the figure recipe's tests cook those people",
    },
    Edge {
        path: "tests/fixtures/places/",
        package: "thrum-cook",
        reader: "the level tests read a place that Blender itself exported",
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
        path: "crates/thrum/tests/fixtures/sprite_looks/looks/post.gltf",
        package: "thrum-cook",
        reader: "the names of a model's parts are read beside its cooked parts",
    },
    Edge {
        path: "docs/MATCH-HOSTING.md",
        package: "thrum-matches",
        reader: "the guide tests verify the operator's guide tables and prose",
    },
    Edge {
        path: "tests/fixtures/people/",
        package: "thrum-cli",
        reader: "the figures test cooks these people and walks them by their clips",
    },
    Edge {
        path: "tests/fixtures/people/brawler/",
        package: "thrum-cook",
        reader: "the figure tests cook a person that keeps its motion in other files",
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
        path: "tools/thrum-cli/templates/3d/assets/person.glb",
        package: "thrum-animation",
        reader: "the cloak tests cook the 3D template's person and walk it",
    },
    Edge {
        path: "tools/thrum-cli/templates/3d/assets/person.glb",
        package: "thrum-asset-gpu",
        reader: "the cloak's GPU test cooks and draws the 3D template's person",
    },
    Edge {
        path: "tools/thrum-cli/templates/3d/assets/person.glb",
        package: "thrum-cook",
        reader: "the cloth tests cook the cloak of the 3D template's person",
    },
    Edge {
        path: "examples/starter/assets/meshes/",
        package: "thrum-cli",
        reader: "the scene store's test cooks two of the starter's meshes",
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
    /// Whether a target of the package has doc tests: `cargo test --doc` takes it.
    pub(crate) doc_tests: bool,
    /// The targets `cargo test` builds and runs.
    pub(crate) test_targets: Vec<TestTarget>,
}

/// One test binary of a package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TestTarget {
    /// cargo-nextest's binary ID, such as `thrum-render::visibility`.
    pub(crate) id: String,
    /// `lib`, `test`, `bin`, `example` or `bench`.
    pub(crate) kind: String,
    pub(crate) name: String,
    /// Its root file, from the workspace root.
    pub(crate) source: String,
    pub(crate) required_features: Vec<String>,
}

impl TestTarget {
    fn read(package: &str, root: &Path, target: &serde_json::Value) -> Option<Self> {
        if target.get("test")?.as_bool() != Some(true) {
            return None;
        }
        let name = target.get("name")?.as_str()?.to_owned();
        let kind = match target.get("kind")?.get(0)?.as_str()? {
            kind @ ("test" | "bin" | "example" | "bench") => kind,
            _ => "lib",
        };
        let id = match kind {
            "lib" => package.to_owned(),
            "test" => format!("{package}::{name}"),
            _ => format!("{package}::{kind}/{name}"),
        };
        let source = Path::new(target.get("src_path")?.as_str()?);
        Some(Self {
            id,
            kind: kind.to_owned(),
            name,
            source: folder_text(source.strip_prefix(root).unwrap_or(source)),
            required_features: target
                .get("required-features")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|feature| feature.as_str().map(str::to_owned))
                .collect(),
        })
    }

    /// The Cargo arguments that select it.
    pub(crate) fn selector(&self) -> Vec<String> {
        if self.kind == "lib" {
            vec!["--lib".to_owned()]
        } else {
            vec![format!("--{}", self.kind), self.name.clone()]
        }
    }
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
            test_targets: Vec::new(),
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
                test_targets: package
                    .get("targets")
                    .and_then(serde_json::Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|target| {
                        TestTarget::read(package.get("name")?.as_str()?, root, target)
                    })
                    .collect(),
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
    /// This package.
    Package(String),
}

/// The path rules, in order: a shared input runs everything; a package's folder selects the package
/// (Markdown included); outside every package, Markdown and
/// the folders no Rust test reads run nothing; anything else runs everything.
pub(crate) fn rule(graph: &Graph, path: &str) -> Rule {
    if let Some((_, what)) = SHARED_INPUTS.iter().find(|(name, _)| matches(path, name)) {
        return Rule::Whole(format!("{path} is {what}, a shared input"));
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
/// The undeclared-read guard holds each test's reads to it.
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

/// What `./dev check` runs for a change, with the lines that say so.
pub(crate) struct CheckSelection {
    /// The packages whose tests run, or `None` for the whole workspace's.
    pub(crate) packages: Option<BTreeSet<String>>,
    pub(crate) suites: suites::Selection,
    pub(crate) steps: steps::Selection,
    pub(crate) lines: Vec<String>,
}

const LATER: &str = "left for ./dev check-all: the tests of other packages that depend on these, SDK \
     fixture cases, guard controls and the display-host drills";

impl CheckSelection {
    /// The selection for this checkout's change against `main`. A checkout with no change, or
    /// whose change cannot be read, runs everything.
    pub(crate) fn for_checkout(dir: &Path) -> Self {
        match change(dir, MAIN_BRANCH) {
            Ok(Change::Differs { base, paths }) => {
                let whence = format!(
                    "differ from {}, the merge base with {MAIN_BRANCH}",
                    base.get(..12).unwrap_or(&base)
                );
                Self::for_change(
                    dir,
                    &paths,
                    &whence,
                    crate::device_tests::unlisted(dir, &base),
                )
            }
            Ok(Change::Equal { .. }) => Self::whole(format!("nothing differs from {MAIN_BRANCH}")),
            Err(why) => Self::whole(why),
        }
    }

    pub(crate) fn for_paths(dir: &Path, paths: &[String], whence: &str) -> Self {
        Self::for_change(dir, paths, whence, BTreeSet::new())
    }

    /// `unlisted` holds the packages whose tests left the list of those that need a GPU.
    fn for_change(dir: &Path, paths: &[String], whence: &str, unlisted: BTreeSet<String>) -> Self {
        let graph = match Graph::read() {
            Ok(graph) => graph,
            Err(error) => {
                return Self::whole(format!("the dependency graph cannot be read: {error}"));
            }
        };
        Self::with_graph(dir, &graph, paths, whence, unlisted)
    }

    /// The scripts whose reach by name the selection reads: the declared suites and the guards.
    fn script_roots() -> Vec<String> {
        let mut roots = suites::roots();
        roots.extend(steps::GUARDS.iter().map(|guard| guard.script.to_owned()));
        roots
    }

    pub(crate) fn with_graph(
        dir: &Path,
        graph: &Graph,
        paths: &[String],
        whence: &str,
        unlisted: BTreeSet<String>,
    ) -> Self {
        let packages = crate::cpu_tests::packages(graph, paths).map(|mut packages| {
            packages.extend(unlisted);
            packages.extend(steps::rules_reached(dir, graph, paths));
            packages
        });
        let whole = paths.iter().find_map(|path| match rule(graph, path) {
            Rule::Whole(why) => Some(why),
            _ => None,
        });
        let (suites, steps) = if let Some(why) = whole {
            (
                suites::Selection::All(why.clone()),
                steps::Selection::All(why),
            )
        } else {
            // One reading of `scripts/` serves the suites and the guards.
            let closures = suites::script_closures(dir, paths, &Self::script_roots())
                .map_err(|error| error.to_string());
            (
                suites::select(dir, graph, paths, &closures),
                steps::select(
                    graph,
                    paths,
                    packages.as_ref(),
                    &steps::GuardReads::read(dir, &closures),
                ),
            )
        };
        let mut lines = change_lines(graph, whence, paths);
        lines.push(match &packages {
            None => "tests: the whole workspace's CPU tests".to_owned(),
            Some(names) if names.is_empty() => {
                "tests: none; the change reaches no package".to_owned()
            }
            Some(names) => format!(
                "tests: the CPU tests, doc tests and feature lines of [{}]",
                names.iter().cloned().collect::<Vec<_>>().join(", ")
            ),
        });
        lines.push(suites.report());
        lines.extend(steps.report());
        lines.push(LATER.to_owned());
        Self {
            packages,
            suites,
            steps,
            lines,
        }
    }

    pub(crate) fn whole(why: String) -> Self {
        let lines = vec![format!("everything, because {why}")];
        Self {
            packages: None,
            suites: suites::Selection::All(why.clone()),
            steps: steps::Selection::All(why),
            lines,
        }
    }
}

/// How many changed paths the report lists by name.
const LISTED_PATHS: usize = 12;

/// The changed paths and what each selects.
fn change_lines(graph: &Graph, whence: &str, paths: &[String]) -> Vec<String> {
    let mut lines = vec![format!("the change: {} paths {whence}", paths.len())];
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
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph() -> Graph {
        Graph {
            packages: vec![
                Package::simple("thrum-core", "crates/thrum-core", &[]),
                Package::simple("thrum-render", "crates/thrum-render", &["thrum-core"]),
                Package::simple("v1-game", "examples/v1-game", &["thrum-render"]),
                Package::simple("v1-game-ios", "examples/v1-game-ios", &["v1-game"]),
            ],
        }
    }

    #[test]
    fn a_path_selects_by_its_rule() {
        let graph = graph();
        for shared in [
            "Cargo.toml",
            "Cargo.lock",
            ".cargo/config.toml",
            "dev",
            "tools/xtask/src/main.rs",
            ".config/nextest.toml",
        ] {
            let Rule::Whole(why) = rule(&graph, shared) else {
                panic!("{shared} is shared");
            };
            assert!(why.contains("a shared input"), "{why}");
        }
        for unknown in ["newfolder/thing.rs", ".gitignore", "examples/v1-gamex/a.rs"] {
            let Rule::Whole(why) = rule(&graph, unknown) else {
                panic!("{unknown} has no rule");
            };
            assert!(why.contains("no path rule"), "{why}");
        }
        for none in [
            "README.md",
            "docs/design/maturity.json",
            "scripts/repo_check.py",
            ".config/architecture.toml",
            "tests/fixtures/new-folder/data",
            "crates/sdk/Cargo.toml",
        ] {
            assert!(matches!(rule(&graph, none), Rule::NoTest(_)), "{none}");
        }
        // examples/v1-game is a prefix of examples/v1-game-ios's folder text, not its folder.
        for (path, package) in [
            ("examples/v1-game-ios/src/lib.rs", "v1-game-ios"),
            ("examples/v1-game/README.md", "v1-game"),
            ("crates/thrum-core/Cargo.toml", "thrum-core"),
        ] {
            assert_eq!(rule(&graph, path), Rule::Package(package.into()));
        }
        // Each edge names a path outside the package it selects.
        for edge in declared_edges() {
            let owner = rule(&graph, edge.path.trim_end_matches('/'));
            assert_ne!(owner, Rule::Package(edge.package.into()), "{}", edge.path);
        }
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
        // A dev dependency is a test's input, and never its dependants'.
        assert!(package_inputs(&graph, "sea").packages.contains("support"));
        assert!(!package_inputs(&graph, "game").packages.contains("support"));
        assert!(package_inputs(&graph, "game").packages.contains("gen"));
    }

    #[test]
    fn selection_of_a_change_holds_uncommitted_and_untracked_paths() {
        let dir = std::env::temp_dir().join(format!("xtask-selection-{}", std::process::id()));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        std::fs::create_dir_all(dir.join("crates/a/src")).unwrap();
        let git = |args: &[&str]| {
            let status = Command::new("git")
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
}
