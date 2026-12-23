//! Script-suite selection for the contributor check. Unknown inputs fail open towards running tests.

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

use super::{Graph, PackageSpec, git, matches, nul_paths};

// Select the suite that actually reads the plans. When repo-check is
// separately selected its load_tests hook already includes both shape suites.
const SHAPE_RULE_INPUTS: &[&str] = &[
    "docs/plans/*/DONE.json",
    ".agents/skills/thrum-engineering/references/patterns.md",
];

const REPO_CHECK_INPUTS: &[&str] = &["scripts/module_build_cache.py", ".config/long-tests.txt"];

/// Inputs outside scripts/ of suites whose repository reads are established. A folder ends in '/'.
/// Workspace packages name their folders and their transitive workspace dependencies. Other
/// suites run on every merge. See the input audits in the GATE-TIME WP24 and WP38 evidence.
const DECLARED_INPUTS: &[(&str, Inputs)] = &[
    (
        "test_exact_baselines.py",
        Inputs {
            paths: &[
                "ORCHESTRATE.md",
                ".config/exact-baselines.json",
                "tests/fixtures/baseline-guard/quiet-motion.py",
                "tests/fixtures/baseline-guard/scheduled-verifier.py",
            ],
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
        "test_gpu_tests_schedule.py",
        Inputs {
            paths: &[
                "ORCHESTRATE.md",
                ".gitattributes",
                ".config/device-tests.tsv",
                ".config/draw-probe-tests.txt",
                ".config/shared-gpu-checks.tsv",
                ".config/long-tests.txt",
            ],
            packages: &[],
        },
    ),
    (
        "test_module_build_cache.py",
        Inputs {
            paths: &["dev", ".gitignore"],
            packages: &[],
        },
    ),
    (
        "test_merge_verify.py",
        Inputs {
            paths: &[".config/nextest.toml"],
            packages: &[],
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
            // Its dev launcher input is already shared; `dev help` runs module_build_cache.py.
            paths: REPO_CHECK_INPUTS,
            packages: &[],
        },
    ),
    (
        "test_shape_rules.py",
        Inputs {
            paths: SHAPE_RULE_INPUTS,
            packages: &[],
        },
    ), // GATE-TIME WP38: the suites that ran on every merge for lack of established inputs. Its
    // audit gives each suite's reads and how they were found; `dev` is a shared input already.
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
        "test_evidence_store.py",
        Inputs {
            paths: &[],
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
        "test_merge_window.py",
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
        "test_verification_admission.py",
        Inputs {
            paths: &["ORCHESTRATE.md"],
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
        if paths.iter().any(|path| {
            self.paths.iter().any(|rule| match *rule {
                "docs/plans/*/DONE.json" => {
                    path.starts_with("docs/plans/") && path.ends_with("/DONE.json")
                }
                _ => matches(path, rule),
            })
        }) {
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
    matches!(
        name,
        crate::GAME_RULES_SUITE
            | "test_exact_baselines.py"
            | "test_merge_verify.py"
            | "test_verification_admission.py"
            | "test_module_build_cache.py"
            | "test_merge_window.py"
    )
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
    let available = match crate::ScriptSuites::discover(dir) {
        Ok(suites) => suites.runnable,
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

pub(crate) type Dependencies = BTreeMap<String, Option<Vec<String>>>;

/// What each of `roots` reaches by name under `scripts/`, for a change of `paths`: the guards of
/// `./dev check` are selected by their scripts' reach as the suites are (GATE-TIME WP38).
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
