//! The `scripts/test_*` suites and how the check runs them. A suite needs no entry here: every
//! `test_*.py` runs, and every `test_*.mjs` where node is installed.

use std::{
    io::Write,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

use crate::{TaskResult, python_cpu_only, run_cpu_only, selection::suites::Selection};

/// The external game rules suite, which has a step and a build folder of its own.
pub(crate) const GAME_RULES: &str = "test_game_rules.py";

const REPO_CHECK: &str = "test_repo_check.py";
/// Suites `test_repo_check.py` loads itself, so neither runs twice.
const IN_REPO_CHECK: &[&str] = &["test_shape_rules.py", "test_shape_ratchet.py"];

/// Every suite in `scripts/`, in filename order.
pub(crate) fn discover(root: &Path) -> std::io::Result<Vec<String>> {
    let mut suites = Vec::new();
    for entry in std::fs::read_dir(root.join("scripts"))? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        let extension = Path::new(&name).extension().and_then(|e| e.to_str());
        if name.starts_with("test_") && matches!(extension, Some("py" | "mjs")) {
            suites.push(name);
        }
    }
    suites.sort();
    Ok(suites)
}

fn selected(suites: Vec<String>, chosen: &Selection) -> Vec<String> {
    let repo_check = suites.iter().any(|name| name == REPO_CHECK) && chosen.includes(REPO_CHECK);
    suites
        .into_iter()
        .filter(|name| {
            name != GAME_RULES
                && chosen.includes(name)
                && !(repo_check && IN_REPO_CHECK.contains(&name.as_str()))
        })
        .collect()
}

/// Runs one Python suite. Discovery includes cases after a `__main__` guard.
pub(crate) fn python(name: &str, only: &[&str]) -> TaskResult {
    writeln!(std::io::stdout().lock(), "==> script suite: {name}")?;
    let mut args = vec!["-m", "unittest", "discover", "-s", "scripts", "-p", name];
    for case in only {
        args.extend(["-k", case]);
    }
    python_cpu_only(&args)
}

/// Runs the chosen suites in order; `all` adds the slow drills.
pub(crate) fn run(chosen: &Selection, all: bool) -> TaskResult {
    let node = Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success());
    let mut times: Vec<(Duration, String)> = Vec::new();
    for name in selected(discover(Path::new("."))?, chosen) {
        let started = Instant::now();
        if Path::new(&name).extension().is_none_or(|ext| ext != "mjs") {
            // The display-host drills start and kill hosts for minutes.
            let only: &[&str] = if !all && name == "test_background_launch.py" {
                &[
                    "LeaseCallerTests",
                    "VirtualDisplayPolicyTests",
                    "test_host_connection_stays_open_until_the_helper_accepts_the_grant",
                ]
            } else {
                &[]
            };
            python(&name, only)?;
        } else if node {
            writeln!(std::io::stdout().lock(), "==> script suite: {name}")?;
            run_cpu_only("node", &["--test", &format!("scripts/{name}")])?;
        } else {
            writeln!(
                std::io::stdout().lock(),
                "script suite {name} skipped: node is not installed"
            )?;
        }
        times.push((started.elapsed(), name));
    }
    times.sort();
    let slowest: Vec<String> = times
        .iter()
        .rev()
        .take(5)
        .map(|(time, name)| format!("{name} {:.1} s", time.as_secs_f64()))
        .collect();
    if !slowest.is_empty() {
        writeln!(
            std::io::stdout().lock(),
            "slowest script suites: {}",
            slowest.join(", ")
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn a_suite_repo_check_loads_does_not_run_twice() {
        let suites = || {
            [GAME_RULES, REPO_CHECK, "test_new.py", "test_shape_rules.py"]
                .map(str::to_owned)
                .to_vec()
        };
        let all = Selection::All(String::new());
        assert_eq!(selected(suites(), &all), [REPO_CHECK, "test_new.py"]);
        let rules = Selection::Suites(BTreeSet::from(["test_shape_rules.py".to_owned()]));
        assert_eq!(selected(suites(), &rules), ["test_shape_rules.py"]);
    }
}
