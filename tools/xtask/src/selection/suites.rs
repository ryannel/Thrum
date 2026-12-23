//! Script-suite selection for the contributor check. Unknown inputs fail open towards running tests.

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

use super::{Graph, PackageSpec, git, matches, nul_paths};
use crate::script_suites::GAME_RULES;

/// Inputs outside scripts/ of suites whose repository reads are established. A folder ends in '/'.
/// Workspace packages name their folders and their transitive workspace dependencies. A suite with
/// no entry here runs in every check, so a new one needs none.
const DECLARED_INPUTS: &[(&str, Inputs)] = &[
    (
        "test_exact_baselines.py",
        Inputs {
            paths: &[".config/exact-baselines.json"],
            packages: &[],
        },
    ),
    (
        "test_forest_terrain.py",
        Inputs {
            paths: &["examples/v1-game/assets/forest-terrain/"],
            packages: &[],
        },
    ),
    (
        "test_game_rules.py",
        Inputs {
            paths: &[
                ".config/architecture.toml",
                ".config/sim2d-profile/clippy.toml",
                "tools/thrum-cli/support/rules-rustc.rs",
                "tools/thrum-cli/support/rules-rustdoc.rs",
            ],
            packages: &[PackageSpec {
                package: "thrum-engine",
                default_features: false,
                features: &[],
            }],
        },
    ),
    (
        "test_capture_unjudged.py",
        Inputs {
            paths: &[],
            packages: &[],
        },
    ),
    (
        "test_repo_check.py",
        Inputs {
            paths: &["docs/design/maturity.json"],
            packages: &[],
        },
    ),
    (
        "test_shape_rules.py",
        Inputs {
            paths: &[".agents/skills/thrum-engineering/references/patterns.md"],
            packages: &[],
        },
    ),
    (
        "test_apple_presentation.py",
        Inputs {
            paths: &["examples/v1-game/routes/moving-v1.json"],
            packages: &[],
        },
    ),
    (
        "test_apple_tile_matrix_selection.py",
        Inputs {
            paths: &[
                "examples/v1-game/routes/moving-v1.json",
                "examples/v1-game/params/",
                "examples/v1-game/tests/fixtures/exact-images/native/",
            ],
            packages: &[],
        },
    ),
    (
        "test_background_launch.py",
        Inputs {
            paths: &[
                "scripts/",
                "tests/fixtures/platform-runtime-mac/colorsync-readings.json",
                "tests/fixtures/platform-runtime-mac/lease-sites.json",
                "tests/fixtures/platform-runtime-mac/lease-sleep-measurement.json",
                "docs/CAPTURE.md",
                "AGENTS.md",
            ],
            packages: &[],
        },
    ),
    (
        "test_browser_capture_shutdown.mjs",
        Inputs {
            paths: &[],
            packages: &[],
        },
    ),
    (
        "test_browser_capture_upload.mjs",
        Inputs {
            paths: &[
                "examples/v1-game/web/capture_upload.mjs",
                "examples/cooked-cliff/source/capture_limits.mjs",
            ],
            packages: &[],
        },
    ),
    (
        "test_cloud_cadence_capture.py",
        Inputs {
            paths: &[],
            packages: &[],
        },
    ),
    (
        "test_cloud_cost.py",
        Inputs {
            paths: &["tests/fixtures/clouds/"],
            packages: &[],
        },
    ),
    (
        "test_game_gate.py",
        Inputs {
            paths: &[],
            packages: &[],
        },
    ),
    (
        "test_host_lifecycle.py",
        Inputs {
            paths: &[],
            packages: &[],
        },
    ),
    (
        "test_mac_m2_window.py",
        Inputs {
            paths: &[],
            packages: &[],
        },
    ),
    (
        "test_mac_numbered_window_audit.py",
        Inputs {
            paths: &[],
            packages: &[],
        },
    ),
    (
        "test_panel_sitting.py",
        Inputs {
            paths: &[],
            packages: &[],
        },
    ),
    (
        "test_release_page.mjs",
        Inputs {
            paths: &["crates/thrum-app/web/release/release.js"],
            packages: &[],
        },
    ),
    (
        "test_render2d.py",
        Inputs {
            paths: &["tests/fixtures/render-2d/"],
            packages: &[],
        },
    ),
    (
        "test_scene_package.py",
        Inputs {
            paths: &[],
            packages: &[],
        },
    ),
    (
        "test_sdk_guides.py",
        Inputs {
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
        },
    ),
    (
        "test_session_match.py",
        Inputs {
            paths: &[],
            packages: &[],
        },
    ),
    (
        "test_shape_ratchet.py",
        Inputs {
            paths: &[],
            packages: &[],
        },
    ),
    (
        "test_showcase_frames.py",
        Inputs {
            paths: &[],
            packages: &[],
        },
    ),
    (
        "test_sim2d_conformance.py",
        Inputs {
            paths: &[
                ".config/architecture.toml",
                "crates/thrum-core/src/profile/vectors.json",
                "examples/crowd-2d/retained/crowd.txt",
                "examples/crowd-2d/retained/mixed.txt",
                "tests/fixtures/sim-2d/prior-costs-mac-metal.json",
            ],
            packages: &[],
        },
    ),
    (
        "test_sim3d_conformance.py",
        Inputs {
            paths: &[
                "tests/fixtures/sim-2d/costs-mac-metal.json",
                "tests/fixtures/sim-2d/costs-chrome-webgpu.json",
            ],
            packages: &[],
        },
    ),
    (
        "test_simulator_lifecycle.py",
        Inputs {
            paths: &[],
            packages: &[],
        },
    ),
    (
        "test_status_cost_shutdown.mjs",
        Inputs {
            paths: &[],
            packages: &[],
        },
    ),
    (
        "test_t2_capture.py",
        Inputs {
            paths: &[],
            packages: &[],
        },
    ),
    (
        "test_vegetation_cost.py",
        Inputs {
            paths: &["examples/v1-game/assets/forest-family-source/family-pins.json"],
            packages: &[],
        },
    ),
    (
        "test_wasm_receipt.mjs",
        Inputs {
            paths: &[],
            packages: &[],
        },
    ),
    (
        "test_water_cost.py",
        Inputs {
            paths: &[
                "examples/water/tests/fixtures/shallow-beams-wp16.json",
                "examples/water/tests/fixtures/surf-cache-investigation.json",
                "examples/water/tests/fixtures/surf-cost-wp13.json",
            ],
            packages: &[],
        },
    ),
];

// Script-to-script reads whose filenames the source does not spell. These edges join the
// same transitive closure as import and filename links (including for deleted inputs).
const INDIRECT_SCRIPT_INPUTS: &[(&str, &[&str])] = &[(
    "scripts/exact_baselines_native.py",
    // The --matrix choices reach import_module by module name, without a filename.
    &["scripts/apple_tile_m1.py", "scripts/apple_tile_m2.py"],
)];

struct Inputs {
    paths: &'static [&'static str],
    packages: &'static [PackageSpec],
}

impl Inputs {
    fn touched(&self, graph: &Graph, paths: &[String]) -> bool {
        if paths
            .iter()
            .any(|path| self.paths.iter().any(|rule| matches(path, rule)))
        {
            return true;
        }
        for spec in self.packages {
            let Ok(closure) =
                graph.feature_closure(spec.package, spec.default_features, spec.features)
            else {
                return true; // A missing declaration target is not a reason to skip a suite.
            };
            for name in closure {
                let Some(package) = graph.packages.iter().find(|package| package.name == name)
                else {
                    return true;
                };
                if paths.iter().any(|path| super::under(path, &package.folder)) {
                    return true;
                }
            }
        }
        false
    }
}

#[derive(Debug)]
pub(crate) enum Selection {
    All(String),
    Suites(BTreeSet<String>),
}

pub(crate) fn main_only(name: &str) -> bool {
    name == GAME_RULES
}

impl Selection {
    pub(crate) fn includes(&self, name: &str) -> bool {
        match self {
            Self::All(_) => true,
            Self::Suites(names) => names.contains(name),
        }
    }

    pub(crate) fn report(&self) -> String {
        match self {
            Self::All(why) => format!("script suites: all in this tier ({why})"),
            Self::Suites(names) => {
                let chosen = names
                    .iter()
                    .map(String::as_str)
                    .filter(|name| !main_only(name))
                    .collect::<Vec<_>>();
                if chosen.is_empty() {
                    "script suites: none".to_owned()
                } else {
                    format!("script suites: {}", chosen.join(" "))
                }
            }
        }
    }
}

/// The scripts whose reach by name the selection reads: each suite with declared inputs.
pub(crate) fn roots() -> Vec<String> {
    DECLARED_INPUTS
        .iter()
        .map(|(name, _)| format!("scripts/{name}"))
        .collect()
}

/// Selects the suites for a change of `paths`, where `closures` holds what [`roots`] reach by
/// name, from [`script_closures`].
pub(crate) fn select(
    dir: &Path,
    graph: &Graph,
    paths: &[String],
    closures: &Result<Dependencies, String>,
) -> Selection {
    let available = match crate::script_suites::discover(dir) {
        Ok(suites) => suites,
        Err(error) => {
            return Selection::All(format!("the script suites cannot be listed: {error}"));
        }
    };
    let changed: BTreeSet<_> = paths
        .iter()
        .filter(|path| path.starts_with("scripts/"))
        .map(String::as_str)
        .collect();
    let dependencies = match closures {
        Ok(dependencies) => dependencies,
        Err(error) => {
            return Selection::All(format!("script inputs cannot be read: {error}"));
        }
    };
    Selection::Suites(
        available
            .into_iter()
            .filter(|suite| {
                let inputs = DECLARED_INPUTS.iter().find(|(name, _)| *name == suite);
                inputs.is_none_or(|(_, inputs)| {
                    inputs.touched(graph, paths)
                        || dependencies
                            .get(&format!("scripts/{suite}"))
                            .and_then(Option::as_ref)
                            .is_none_or(|paths| {
                                paths.iter().any(|path| changed.contains(path.as_str()))
                            })
                })
            })
            .collect(),
    )
}

/// The suites that read one of `paths`, for `./dev quick`. A suite nobody declared inputs for runs
/// when it, or a script it reaches by name, changed.
pub(crate) fn select_read(dir: &Path, graph: &Graph, paths: &[String]) -> Selection {
    let suites = match crate::script_suites::discover(dir) {
        Ok(suites) => suites,
        Err(error) => {
            return Selection::All(format!("the script suites cannot be listed: {error}"));
        }
    };
    let roots: Vec<String> = suites
        .iter()
        .map(|name| format!("scripts/{name}"))
        .collect();
    let reached = match script_closures(dir, paths, &roots) {
        Ok(reached) => reached,
        Err(error) => return Selection::All(format!("script inputs cannot be read: {error}")),
    };
    let declared = |suite: &str| {
        DECLARED_INPUTS
            .iter()
            .any(|(name, inputs)| *name == suite && inputs.touched(graph, paths))
    };
    Selection::Suites(
        suites
            .into_iter()
            .filter(|suite| {
                declared(suite)
                    || reached
                        .get(&format!("scripts/{suite}"))
                        .and_then(Option::as_ref)
                        .is_some_and(|reads| reads.iter().any(|read| paths.contains(read)))
            })
            .collect(),
    )
}

pub(crate) type Dependencies = BTreeMap<String, Option<Vec<String>>>;

/// What each of `roots` reaches by name under `scripts/`, for a change of `paths`: the guards of
/// `./dev check` are selected by their scripts' reach as the suites are.
pub(crate) fn script_closures(
    dir: &Path,
    paths: &[String],
    roots: &[String],
) -> Result<Dependencies, Box<dyn Error>> {
    let changed: BTreeSet<_> = paths
        .iter()
        .filter(|path| path.starts_with("scripts/"))
        .map(String::as_str)
        .collect();
    // This graph contains only paths under scripts/. With no changed
    // script, none of its transitive edges can select a guard or a suite.
    // External reads still go through DECLARED_INPUTS and steps::GUARDS.
    if changed.is_empty()
        && INDIRECT_SCRIPT_INPUTS
            .iter()
            .flat_map(|(_, paths)| *paths)
            .all(|p| p.starts_with("scripts/"))
    {
        return Ok(roots
            .iter()
            .map(|name| (name.clone(), Some(vec![name.clone()])))
            .collect());
    }
    script_dependencies(dir, &changed, roots)
}

fn script_dependencies(
    dir: &Path,
    changed: &BTreeSet<&str>,
    roots: &[String],
) -> Result<Dependencies, Box<dyn Error>> {
    let files = git(
        dir,
        &[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            "scripts/",
        ],
    )?;
    let candidates: BTreeSet<_> = nul_paths(&files)
        // Keep deleted/renamed helpers (and paths supplied explicitly to selection --paths).
        .chain(changed.iter().copied().map(str::to_owned))
        .collect();
    read_dependencies(dir, &candidates, roots, INDIRECT_SCRIPT_INPUTS)
}

fn read_dependencies(
    dir: &Path,
    candidates: &BTreeSet<String>,
    roots: &[String],
    declared: &[(&str, &[&str])],
) -> Result<Dependencies, Box<dyn Error>> {
    // Python is already a toolchain requirement. Use its parser so package imports
    // are syntax. Separately scan literal filenames in source, including comments.
    let declared: BTreeMap<_, _> = declared.iter().copied().collect();
    let input = serde_json::to_vec(&(candidates, roots, declared))?;
    let mut child = Command::new(crate::python_executable())
        .args(["-c", include_str!("suites/script_inputs.py")])
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let sent = child
        .stdin
        .take()
        .ok_or("script input reader has no stdin")?
        .write_all(&input);
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(format!(
            "Python exited {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    sent?;
    Ok(serde_json::from_slice(&output.stdout)?)
}

#[cfg(test)]
mod tests;
