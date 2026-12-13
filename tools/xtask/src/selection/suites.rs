//! Script-suite selection for the contributor check. Unknown inputs fail open towards running tests.

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

use super::{Graph, git, matches, nul_paths};

// The repo-check suite's load_tests hook also executes the entire shape-rules suite.
const SHAPE_RULE_INPUTS: &[&str] = &[
    "docs/plans/",
    ".agents/skills/thrum-engineering/references/patterns.md",
];

/// Inputs outside scripts/ of suites whose repository reads are established. A folder ends in '/'.
/// Workspace packages name their folders and their transitive workspace dependencies. Other
/// suites run on every merge. See the input audit in the GATE-TIME WP24 evidence.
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
            ],
            packages: &["thrum-engine"],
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
            paths: SHAPE_RULE_INPUTS, // Its dev launcher input is already shared.
            packages: &[],
        },
    ),
    (
        "test_shape_rules.py",
        Inputs {
            paths: SHAPE_RULE_INPUTS,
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
    packages: &'static [&'static str],
}

impl Inputs {
    fn touched(&self, graph: &Graph, paths: &[String]) -> bool {
        if paths
            .iter()
            .any(|path| self.paths.iter().any(|rule| matches(path, rule)))
        {
            return true;
        }
        let mut seen = BTreeSet::new();
        let mut pending = self.packages.to_vec();
        while let Some(name) = pending.pop() {
            if !seen.insert(name) {
                continue;
            }
            let Some(package) = graph.packages.iter().find(|package| package.name == name) else {
                return true; // A missing declaration target is not a reason to skip a suite.
            };
            if paths.iter().any(|path| super::under(path, &package.folder)) {
                return true;
            }
            pending.extend(package.dependencies.iter().map(String::as_str));
        }
        false
    }
}

#[derive(Debug)]
pub(crate) enum Selection {
    All(String),
    Suites(BTreeSet<String>),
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
            Self::All(why) => format!("script suites: all ({why})"),
            Self::Suites(names) if names.is_empty() => "script suites: none".to_owned(),
            Self::Suites(names) => format!(
                "script suites: {}",
                names
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
        }
    }
}

pub(crate) fn select(dir: &Path, graph: &Graph, paths: &[String]) -> Selection {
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
    let dependencies = match script_dependencies(dir, &changed) {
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

type Dependencies = BTreeMap<String, Option<Vec<String>>>;

fn script_dependencies(
    dir: &Path,
    changed: &BTreeSet<&str>,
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
    let roots: Vec<_> = DECLARED_INPUTS
        .iter()
        .map(|(name, _)| format!("scripts/{name}"))
        .collect();
    read_dependencies(dir, &candidates, &roots, INDIRECT_SCRIPT_INPUTS)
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
