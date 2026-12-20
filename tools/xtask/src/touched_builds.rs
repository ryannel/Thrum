//! The other builds of the tests of the packages a merge tests (GATE-TIME WP51): their doc tests
//! and the CPU cases of their feature lines in the main-tier list.
//!
//! One set of packages decides the fast CPU cases of the workspace build, the doc tests and the
//! feature lines: the set the tests step takes (`scoped::packages`). A package that only depends
//! on a touched one is not in it, so its doc tests and feature cases stay with `workspace-tests`
//! on main. Where the set is the whole workspace, as in `./dev check-all`, for a path with no
//! rule or for a change that cannot be computed, every package's doc tests and every feature
//! line's CPU cases are selected.

use std::collections::BTreeSet;

use crate::{
    FeatureTests,
    device_tests::{Inventory, TestCase},
    selection::Graph,
};

/// The doc tests and feature lines a check runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Builds {
    /// Every package's doc tests and every feature line's CPU cases.
    Whole,
    /// The doc tests of `docs` and the feature lines of the packages in `packages`.
    Packages {
        packages: BTreeSet<String>,
        docs: BTreeSet<String>,
    },
}

impl Builds {
    /// The builds of `set`, the packages the tests step takes, where `None` is the whole
    /// workspace. Only a package with a doc-tested target has doc tests to run.
    pub(crate) fn for_set(graph: &Graph, set: Option<&BTreeSet<String>>) -> Self {
        let Some(packages) = set else {
            return Self::Whole;
        };
        let docs = graph
            .packages
            .iter()
            .filter(|package| package.doc_tests && packages.contains(&package.name))
            .map(|package| package.name.clone())
            .collect();
        Self::Packages {
            packages: packages.clone(),
            docs,
        }
    }

    /// Whether a doc test or a feature line can run: false only for an empty set.
    pub(crate) fn any(&self) -> bool {
        match self {
            Self::Whole => true,
            Self::Packages { packages, .. } => !packages.is_empty(),
        }
    }

    /// The packages whose doc tests run, or `None` for the whole workspace's.
    pub(crate) fn docs(&self) -> Option<&BTreeSet<String>> {
        match self {
            Self::Whole => None,
            Self::Packages { docs, .. } => Some(docs),
        }
    }

    /// Whether the CPU cases of `line` run.
    pub(crate) fn runs_line(&self, line: &FeatureTests) -> bool {
        match self {
            Self::Whole => true,
            Self::Packages { packages, .. } => packages.contains(&line.package),
        }
    }

    /// Each selected feature line with the `cpu` cases it runs: those the workspace build does
    /// not hold (`held`), each once across lines, without a device case and, for a merge, without
    /// an SDK setup case (`setup`, full names), which runs in `workspace-tests` on main.
    pub(crate) fn feature_cases<'a>(
        &self,
        lines: &'a [FeatureTests],
        inventory: &Inventory,
        held: &[TestCase],
        setup: &BTreeSet<String>,
    ) -> Vec<(&'a FeatureTests, Vec<TestCase>)> {
        let mut scheduled: BTreeSet<TestCase> = held.iter().cloned().collect();
        lines
            .iter()
            .filter(|line| self.runs_line(line))
            .map(|line| {
                let cases = inventory
                    .select_cases(&line.variant(), false, None)
                    .into_iter()
                    .filter(|case| !setup.contains(&case.full_name()))
                    .filter(|case| scheduled.insert(case.clone()))
                    .collect();
                (line, cases)
            })
            .collect()
    }

    /// The lines `./dev selection` and `./dev check` print for these builds; `lines` is the
    /// main-tier list's feature lines.
    pub(crate) fn report(&self, lines: Result<&[FeatureTests], &str>) -> Vec<String> {
        let packages = match self {
            Self::Whole => {
                return vec![
                    "doc tests: every package's; feature lines: every line's CPU cases \
                     (the whole workspace)"
                        .to_owned(),
                ];
            }
            Self::Packages { packages, .. } if packages.is_empty() => {
                return vec![
                    "doc tests and feature lines: neither runs, because the change reaches no \
                     package; workspace-tests on main runs them"
                        .to_owned(),
                ];
            }
            Self::Packages { packages, .. } => packages,
        };
        let docs = self
            .docs()
            .into_iter()
            .flatten()
            .cloned()
            .collect::<Vec<_>>();
        let mut report = vec![if docs.is_empty() {
            "doc tests: none; no package the merge tests has a doc-tested target".to_owned()
        } else {
            format!("doc tests: the packages [{}]", docs.join(", "))
        }];
        report.push(match lines {
            Err(why) => format!("feature lines: cannot be read ({why})"),
            Ok(lines) => {
                let chosen: Vec<_> = lines
                    .iter()
                    .filter(|line| packages.contains(&line.package))
                    .map(FeatureTests::variant)
                    .collect();
                if chosen.is_empty() {
                    "feature lines: none; no package the merge tests has one".to_owned()
                } else {
                    format!(
                        "feature lines: the CPU cases the workspace build lacks of [{}]; \
                         their device cases stay with long-tests",
                        chosen.join(", ")
                    )
                }
            }
        });
        report.push(
            "the doc tests and feature lines of packages that depend on these run in \
             workspace-tests on main"
                .to_owned(),
        );
        report
    }
}

#[cfg(test)]
mod tests;
