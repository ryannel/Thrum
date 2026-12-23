//! Which steps of `./dev check` a change runs (GATE-TIME WP38), as the Rust tests and the script
//! suites are chosen by what they read.
//!
//! The exact-baseline guard and the repository guards always run. rustfmt runs for a changed Rust
//! file. The three Clippy steps, the scoped test build and the doc tests of its packages
//! (GATE-TIME WP51) run for a change that reaches a package. The 2D and SDK guards follow package reads, script inputs and configuration.
//! A shared input selects every merge step. An unknown path or an unavailable diff also
//! selects every package for fast CPU tests and doc tests. Workspace-tests on main adds
//! guard controls. A new read by a guard belongs in [`GUARDS`].

use std::{collections::BTreeMap, path::Path};

use super::{Change, Graph, PackageSpec, Selection as Rust, matches, suites::Dependencies, under};
use crate::check_schedule::Step;

/// A part of a step that the selection can leave out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Part {
    /// rustfmt.
    Format,
    /// The three Clippy steps, the test build and the tested packages' doc tests.
    Compile,
    /// The 2D profile guard's check of the registered rule packages.
    Profile2dCheck,
    /// The 2D profile guard's controls, which prove it still refuses.
    Profile2dControls,
    /// The game SDK surface guard's check.
    SdkSurfaceCheck,
    /// The game SDK surface guard's controls.
    SdkSurfaceControls,
    /// The game SDK guide guard, which compiles the guides' examples.
    SdkGuidesCheck,
}

impl Part {
    pub(crate) const ALL: [Self; 7] = [
        Self::Format,
        Self::Compile,
        Self::Profile2dCheck,
        Self::Profile2dControls,
        Self::SdkSurfaceCheck,
        Self::SdkSurfaceControls,
        Self::SdkGuidesCheck,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Format => "rustfmt",
            Self::Compile => {
                "Clippy (workspace, wasm, feature tests), the test build and its packages' doc tests"
            }
            Self::Profile2dCheck => "2D profile guard check",
            Self::Profile2dControls => "2D profile guard controls",
            Self::SdkSurfaceCheck => "game SDK surface guard check",
            Self::SdkSurfaceControls => "game SDK surface guard controls",
            Self::SdkGuidesCheck => "SDK guide examples",
        }
    }
}

/// What a guard reads. Its script's reach by name under `scripts/` is derived, as a suite's is.
pub(crate) struct Guard {
    /// The guard's script, from the workspace root.
    pub(crate) script: &'static str,
    pub(crate) check: Part,
    /// Paths outside `scripts/` the check reads. A name that ends in `/` is a folder.
    pub(crate) paths: &'static [&'static str],
    /// Workspace packages the check reads or builds, with the Cargo features it enables.
    pub(crate) packages: &'static [PackageSpec],
    /// With the registered rule packages of `.config/architecture.toml` as well.
    pub(crate) rule_packages: bool,
    /// The controls and the paths outside `scripts/` they read: fixtures and configuration.
    pub(crate) controls: Option<(Part, &'static [&'static str])>,
}

/// The guards of `./dev check`. Inputs found by reading each script and the scripts it reaches;
/// see the GATE-TIME WP38 audit.
pub(crate) const GUARDS: &[Guard] = &[
    Guard {
        script: "scripts/sim2d_profile.py",
        check: Part::Profile2dCheck,
        // The registry of rule packages, the profile and its fixtures, and the rules compiler
        // wrapper that `game_rules.py` builds for the SDK rules modules.
        paths: &[
            ".config/architecture.toml",
            ".config/sim2d-profile/",
            "tools/thrum-cli/support/rules-rustc.rs",
            "tools/thrum-cli/support/rules-rustdoc.rs",
            "crates/thrum-derive/support/portable-profile.toml",
        ],
        // The SDK package name (headless closure, default-features = false), and the crates a
        // rule package may depend on.
        packages: &[
            PackageSpec {
                package: "thrum-engine",
                default_features: false,
                features: &[],
            },
            PackageSpec {
                package: "thrum-core",
                default_features: true,
                features: &[],
            },
            PackageSpec {
                package: "thrum-sim2d",
                default_features: true,
                features: &[],
            },
        ],
        rule_packages: true,
        controls: Some((Part::Profile2dControls, &[".config/sim2d-profile/"])),
    },
    Guard {
        script: "scripts/sdk_surface.py",
        check: Part::SdkSurfaceCheck,
        paths: &["tools/thrum-cli/support/rules-rustdoc.rs"],
        // The rustdoc JSON of the SDK and its derive crate.
        packages: &[
            PackageSpec {
                package: "thrum-engine",
                default_features: true,
                features: &[],
            },
            PackageSpec {
                package: "thrum-derive",
                default_features: true,
                features: &[],
            },
        ],
        rule_packages: false,
        // The controls build a scratch crate written by the script alone.
        controls: Some((Part::SdkSurfaceControls, &[])),
    },
    Guard {
        script: "scripts/test_sdk_guides.py",
        check: Part::SdkGuidesCheck,
        paths: &[
            "docs/sdk/",
            "docs/GAME-INTERFACE.md",
            "docs/SOUND.md",
            "docs/SPRITE-SHEETS.md",
            "docs/SPRITE-SCENES.md",
            "docs/SIM3D.md",
            "docs/SESSION.md",
            "docs/SIM2D-RULES.md",
            "docs/TRANSPORT.md",
            "docs/MATCH-HOSTING.md",
            "README.md",
            "tools/thrum-cli/templates/AGENTS.md",
        ],
        // The book's examples compile against the SDK with `default-features = false` and the
        // features whose names it teaches; its rustdoc and the tool's surface are read too.
        packages: &[
            PackageSpec {
                package: "thrum-engine",
                default_features: false,
                features: &["play", "ui", "sound", "multiplayer", "dev"],
            },
            PackageSpec {
                package: "thrum-cli",
                default_features: true,
                features: &[],
            },
        ],
        rule_packages: false,
        controls: None,
    },
];

/// What the SDK book's examples are written against, as `./dev check-docs` judges it. The merge's
/// own selection, [`GUARDS`], also follows the crates beneath the SDK.
const BOOK_INPUTS: &[&str] = &[
    "docs/sdk/",
    "crates/thrum/",
    "crates/thrum-derive/",
    "tools/thrum-cli/templates/",
    "tests/fixtures/sdk-guides/",
    "scripts/test_sdk_guides.py",
    "scripts/sdk_book.py",
    "scripts/sdk_surface.py",
    "scripts/sdk_release_name.py",
];

/// Why `./dev check-docs` compiles the book's examples for this change, or `None` when it reaches
/// none of their inputs. A change that cannot be read compiles them.
pub(crate) fn book_changed(change: &Result<Change, String>) -> Option<String> {
    match change {
        Ok(Change::Differs { paths, .. }) => path_touched(BOOK_INPUTS, paths),
        Ok(Change::Equal { .. }) => None,
        Err(why) => Some(why.clone()),
    }
}

/// Whether the Windows type-check runs (GATE-TIME WP49): on macOS, and only when the change
/// compiles Rust. Linux and Windows hosts already compile the workspace off Apple.
pub(crate) fn windows_type_check_runs(on_macos: bool, compiles: bool) -> bool {
    on_macos && compiles
}

/// The steps a change runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Selection {
    /// Every step, and why.
    All(String),
    /// The parts that run, each with why. A part that is absent does not run.
    Parts(BTreeMap<Part, String>),
}

impl Selection {
    pub(crate) fn runs(&self, part: Part) -> bool {
        match self {
            Self::All(_) => true,
            Self::Parts(parts) => parts.contains_key(&part),
        }
    }

    /// Whether `step` runs at all (including main-tier guard controls).
    #[cfg_attr(not(test), expect(dead_code, reason = "used by step_selection tests"))]
    pub(crate) fn runs_step(&self, step: Step) -> bool {
        self.runs_step_for(step, true)
    }

    /// Whether `step` runs for the current tier (`run_controls == false` in `./dev check`,
    /// `true` in `./dev check-all` on main).
    pub(crate) fn runs_step_for(&self, step: Step, run_controls: bool) -> bool {
        match step {
            Step::ExactBaseline
            | Step::RepoGuards
            | Step::UndeclaredReads
            | Step::ScriptSuites
            | Step::DrawProbe => true,
            Step::GameRulesSuite => run_controls,
            Step::Format => self.runs(Part::Format),
            Step::CheckWindows => {
                windows_type_check_runs(cfg!(target_os = "macos"), self.runs(Part::Compile))
            }
            Step::ClippyWorkspace
            | Step::ClippyWasm
            | Step::ClippyFeatureTests
            | Step::WorkspaceTests
            | Step::DocTests => self.runs(Part::Compile),
            Step::Profile2d => {
                self.runs(Part::Profile2dCheck)
                    || (run_controls && self.runs(Part::Profile2dControls))
            }
            Step::SdkSurface => {
                self.runs(Part::SdkSurfaceCheck)
                    || (run_controls && self.runs(Part::SdkSurfaceControls))
            }
            Step::SdkGuides => self.runs(Part::SdkGuidesCheck),
        }
    }

    /// The lines `./dev selection` and `./dev check` print, starting `steps:`.
    pub(crate) fn report(&self) -> Vec<String> {
        match self {
            Self::All(why) => vec![format!("steps: all ({why})")],
            Self::Parts(parts) => {
                let mut lines = vec![
                    "steps: the exact-baseline reference guard and the repository guards, always"
                        .to_owned(),
                ];
                for part in Part::ALL {
                    if matches!(part, Part::Profile2dControls | Part::SdkSurfaceControls) {
                        lines.push(format!("  {}: main only (./dev check-all)", part.name()));
                        continue;
                    }
                    lines.push(match parts.get(&part) {
                        Some(why) => format!("  {}: runs, because {why}", part.name()),
                        None => format!(
                            "  {}: not run; the change reaches none of its inputs",
                            part.name()
                        ),
                    });
                }
                lines
            }
        }
    }
}

/// What each guard script reaches by name under `scripts/`, by script, or `None` where its inputs
/// cannot be read; and the registered rule packages, or why they cannot be read.
pub(crate) struct GuardReads {
    pub(crate) scripts: BTreeMap<String, Option<Vec<String>>>,
    pub(crate) rule_packages: Result<Vec<String>, String>,
}

impl GuardReads {
    pub(crate) fn read(dir: &Path, closures: &Result<Dependencies, String>) -> Self {
        let scripts = GUARDS
            .iter()
            .map(|guard| {
                let reach = closures
                    .as_ref()
                    .ok()
                    .and_then(|closures| closures.get(guard.script).cloned().flatten());
                (guard.script.to_owned(), reach)
            })
            .collect();
        let rule_packages = std::fs::read_to_string(dir.join(".config/architecture.toml"))
            .map_err(|error| format!(".config/architecture.toml cannot be read: {error}"))
            .map(|text| rule_packages(&text));
        Self {
            scripts,
            rule_packages,
        }
    }
}

/// The packages `.config/architecture.toml` registers with `rule_package = true`.
pub(crate) fn rule_packages(text: &str) -> Vec<String> {
    let mut current: Option<&str> = None;
    let mut found = Vec::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if let Some(header) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = header
                .strip_prefix("packages.")
                .map(|name| name.trim_matches('"'));
        } else if let (Some(name), Some((key, value))) = (current, line.split_once('='))
            && key.trim() == "rule_package"
            && value.trim() == "true"
        {
            found.push(name.to_owned());
        }
    }
    found
}

/// The first changed path in `package` or in a workspace package it depends on within the
/// active Cargo features (normal and build dependencies only), or why the package cannot be
/// followed.
fn reached(
    graph: &Graph,
    paths: &[String],
    package: &str,
    default_features: bool,
    features: &[&str],
) -> Option<String> {
    let closure = match graph.feature_closure(package, default_features, features) {
        Ok(closure) => closure,
        Err(missing) => {
            return Some(format!(
                "it reads package {missing}, which the graph does not hold"
            ));
        }
    };
    for name in closure {
        let Some(found) = graph.packages.iter().find(|p| p.name == name) else {
            return Some(format!(
                "it reads package {name}, which the graph does not hold"
            ));
        };
        if let Some(path) = paths.iter().find(|path| under(path, &found.folder)) {
            return Some(if name == package {
                format!("{path} is in package {package}, which it reads")
            } else {
                format!("{path} is in package {name}, which {package} depends on")
            });
        }
    }
    None
}

/// The first changed path the guard's script reaches, or why its reach cannot be read.
fn script_touched(guard: &Guard, reads: &GuardReads, paths: &[String]) -> Option<String> {
    match reads.scripts.get(guard.script) {
        Some(Some(reach)) => paths
            .iter()
            .find(|path| reach.contains(path) || path.as_str() == guard.script)
            .map(|path| {
                if path == guard.script {
                    format!("{path} is its script")
                } else {
                    format!("{path} is reached by name from {}", guard.script)
                }
            }),
        _ => Some(format!("the inputs of {} cannot be read", guard.script)),
    }
}

fn path_touched(rules: &[&str], paths: &[String]) -> Option<String> {
    paths
        .iter()
        .find(|path| rules.iter().any(|rule| matches(path, rule)))
        .map(|path| format!("{path} is one of its inputs"))
}

/// The steps for a change whose Rust selection is `rust`.
pub(crate) fn select(
    graph: &Graph,
    paths: &[String],
    rust: &Rust,
    reads: &GuardReads,
) -> Selection {
    let chosen = match rust {
        Rust::Whole(why) => return Selection::All(why.clone()),
        Rust::Packages(chosen) => chosen,
    };
    let mut parts = BTreeMap::new();
    if let Some(path) = paths
        .iter()
        .find(|path| Path::new(path).extension().is_some_and(|e| e == "rs"))
    {
        parts.insert(Part::Format, format!("{path} is a Rust file"));
    }
    // Any path in a package reaches it, Markdown included: a crate's README can be its docs.
    let in_package = paths
        .iter()
        .find_map(|path| graph.owner(path).map(|package| (path, package)));
    if let Some((path, package)) = in_package {
        parts.insert(
            Part::Compile,
            format!("{path} is in package {}", package.name),
        );
    } else if let Some((name, why)) = chosen.iter().next() {
        parts.insert(
            Part::Compile,
            format!("the change selects the tests of package {name}, which {why}"),
        );
    }
    for guard in GUARDS {
        let script = script_touched(guard, reads, paths);
        let mut check = script
            .clone()
            .or_else(|| path_touched(guard.paths, paths))
            .or_else(|| {
                guard.packages.iter().find_map(|spec| {
                    reached(
                        graph,
                        paths,
                        spec.package,
                        spec.default_features,
                        spec.features,
                    )
                })
            });
        if check.is_none() && guard.rule_packages {
            check = match &reads.rule_packages {
                Ok(packages) => packages
                    .iter()
                    .find_map(|package| reached(graph, paths, package, false, &[])),
                Err(why) => Some(why.clone()),
            };
        }
        if let Some(why) = check {
            parts.insert(guard.check, why);
        }
        if let Some((controls, inputs)) = guard.controls
            && let Some(why) = script.or_else(|| path_touched(inputs, paths))
        {
            parts.insert(controls, why);
        }
    }
    Selection::Parts(parts)
}

#[cfg(test)]
mod tests;
