//! Script-suite selection for the contributor check. Unknown inputs fail open towards running tests.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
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
        "test_game_rules.py",
        Inputs {
            paths: &[".config/architecture.toml"],
            packages: &["thrum"],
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
    let available = match crate::script_suite_names(dir) {
        Ok(names) => names,
        Err(error) => {
            return Selection::All(format!("the script suites cannot be listed: {error}"));
        }
    };
    let files = match git(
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
    ) {
        Ok(files) => files,
        Err(error) => return Selection::All(format!("script inputs cannot be listed: {error}")),
    };
    let candidates: BTreeSet<_> = nul_paths(&files)
        // Keep deleted/renamed helpers (and paths supplied explicitly to selection --paths).
        .chain(
            paths
                .iter()
                .filter(|path| path.starts_with("scripts/"))
                .cloned(),
        )
        .collect();
    let by_name = script_names(&candidates);
    let mut dependencies = BTreeMap::new();
    let mut chosen = BTreeSet::new();
    let changed: BTreeSet<_> = paths.iter().map(String::as_str).collect();
    for suite in available {
        let inputs = DECLARED_INPUTS.iter().find(|(name, _)| *name == suite);
        let path = format!("scripts/{suite}");
        if inputs.is_none_or(|(_, inputs)| inputs.touched(graph, paths))
            || reaches_change(&path, &changed, &mut dependencies, |path| {
                script_references(dir, path, &by_name)
            })
        {
            chosen.insert(suite);
        }
    }
    Selection::Suites(chosen)
}

/// Index literal file names and Python module names in the local script inventory.
fn script_names(paths: &BTreeSet<String>) -> BTreeMap<&str, Vec<&str>> {
    let mut names: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for path in paths {
        let file = Path::new(path);
        if let Some(name) = file.file_name().and_then(|name| name.to_str()) {
            names.entry(name).or_default().push(path);
        }
        if file.extension().is_some_and(|ext| ext == "py")
            && let Some(stem) = file.file_stem().and_then(|stem| stem.to_str())
        {
            names.entry(stem).or_default().push(path);
        }
    }
    names
}

fn script_references<'a>(
    dir: &Path,
    path: &str,
    names: &BTreeMap<&str, Vec<&'a str>>,
) -> Option<BTreeSet<&'a str>> {
    // Leaf data files can be inputs themselves but cannot supply source references.
    if !Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| matches!(ext, "py" | "mjs" | "js" | "sh" | "rs" | "swift" | "c"))
    {
        return Some(BTreeSet::new());
    }
    Some(references(
        &std::fs::read_to_string(dir.join(path)).ok()?,
        names,
    ))
}

fn references<'a>(source: &str, names: &BTreeMap<&str, Vec<&'a str>>) -> BTreeSet<&'a str> {
    // Retain names even in strings: subprocess arguments, dynamic imports and embedded
    // fixture programs use the same local names as imports. Ambiguous basenames choose both.
    source
        .split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')))
        .filter_map(|token| {
            let token = token.trim_matches('.');
            names
                .get(token)
                .or_else(|| names.get(token.strip_prefix("scripts.")?))
        })
        .flatten()
        .copied()
        .collect()
}

fn reaches_change<'a>(
    root: &str,
    changed: &BTreeSet<&str>,
    dependencies: &mut BTreeMap<String, Option<BTreeSet<&'a str>>>,
    read: impl Fn(&str) -> Option<BTreeSet<&'a str>>,
) -> bool {
    let mut pending = vec![root];
    let mut visited = BTreeSet::new();
    while let Some(path) = pending.pop() {
        if !visited.insert(path) {
            continue;
        }
        if changed.contains(path) {
            return true;
        }
        let inputs = dependencies
            .entry(path.to_owned())
            .or_insert_with(|| read(path));
        let Some(inputs) = inputs else { return true };
        pending.extend(inputs.iter().copied());
    }
    false
}

#[cfg(test)]
mod tests;
