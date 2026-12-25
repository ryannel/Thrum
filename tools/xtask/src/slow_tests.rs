//! `./dev slow`: the tiers `./dev check` leaves out, in one run with one table, and again from what
//! failed.

use std::{error::Error, io::Write, path::Path, time::Instant};

use serde_json::{Value, json};

use crate::{
    check,
    device_tests::{self, EXIT_UNJUDGED},
    load, long_tests, pictures, python_executable, selection,
};

/// What a run of tests came to: its exit code and, where it can say, everything that did not pass,
/// entries it never reached included, in the words that run them again.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Judged {
    pub(crate) code: u8,
    pub(crate) not_passed: Vec<String>,
}

impl Judged {
    pub(crate) fn passed() -> Self {
        Self::default()
    }

    pub(crate) fn unjudged(code: u8) -> Self {
        Self {
            code,
            not_passed: Vec::new(),
        }
    }

    fn result(&self) -> &'static str {
        match self.code {
            0 => "passed",
            EXIT_UNJUDGED => "unjudged",
            _ => "FAILED",
        }
    }
}

const TIERS: &[(&str, &str)] = &[
    (
        "check-all",
        "every CPU test, script suite and guard control",
    ),
    ("gpu-tests", "every listed device test"),
    (
        "long-tests",
        "the long tests and the device tests behind a feature",
    ),
    ("pictures", "the reference pictures, on Metal and in Chrome"),
    (
        "cross-target",
        "Linux, Windows, iPhone and the shipped configurations",
    ),
    (
        "audio-module",
        "the Mac's and Chrome's sound mixes, sample for sample",
    ),
    (
        "pages",
        "exported games in Chrome: a flat one, and one with a model, listened to",
    ),
    ("book", "the programs of the book that have a main, run"),
    (
        "starter",
        "good and bad edits saved into the starter as it draws",
    ),
    (
        "tripwires",
        "the time from a saved asset to the picture, against its history",
    ),
];

/// The last result of each tier that was asked for, beside the build output it judged.
const STATE: &str = "target/slow-tests.json";
/// The result of a tier from the moment it is asked for until it ends, so a run cut short at any
/// point leaves it to `--continue`.
const UNFINISHED: &str = "unfinished";

fn run_tier(root: &Path, tier: &str, only: &[String]) -> Result<Judged, Box<dyn Error>> {
    let command = |program: &str, args: &[&str]| -> Result<Judged, Box<dyn Error>> {
        let status = crate::command(program)
            .args(args)
            .current_dir(root)
            .status()?;
        Ok(Judged::unjudged(
            status
                .code()
                .and_then(|code| u8::try_from(code).ok())
                .unwrap_or(1),
        ))
    };
    match tier {
        "check-all" => check::run(root, true, None).map(Judged::unjudged),
        "gpu-tests" => {
            // A case that has left the list may have moved, and nothing says where: all run.
            let listed = device_tests::Inventory::read(root)?.every_case(None);
            let gone = |name: &String| !listed.iter().any(|case| case.full_name() == *name);
            let args: Vec<String> = if only.is_empty() || only.iter().any(gone) {
                vec!["--workspace".to_owned()]
            } else {
                only.iter()
                    .flat_map(|case| ["--case".to_owned(), case.clone()])
                    .collect()
            };
            device_tests::run(root, &args)
        }
        "long-tests" => long_tests::run(root, only),
        "pictures" => pictures::run(root, only),
        "cross-target" => command("bash", &["scripts/check_cross_target.sh"]),
        "audio-module" => command(&python_executable(), &["scripts/audio.py", "module"]),
        "pages" => command(&python_executable(), &["scripts/exported_pages.py"]),
        "book" => command(
            &python_executable(),
            &["scripts/test_sdk_guides.py", "--programs"],
        ),
        "starter" => command(
            &python_executable(),
            &["scripts/check_starter_live_reload.py"],
        ),
        "tripwires" => command("sh", &["scripts/check_tripwires.sh"]),
        other => Err(format!("no slow tier is named {other:?}").into()),
    }
}

/// Which tiers a run takes and what it repeats of each, from the last results. A continued run takes
/// what the table shows as not passed, or every tier when none was ever asked for.
fn plan(names: &[String], again: bool, last: &Value) -> Result<Vec<(String, Vec<String>)>, String> {
    for name in names {
        if !TIERS.iter().any(|(tier, _)| tier == name) {
            let known: Vec<&str> = TIERS.iter().map(|(tier, _)| *tier).collect();
            return Err(format!(
                "no slow tier is named {name:?}; there are {}",
                known.join(", ")
            ));
        }
    }
    let asked = |tier: &str| last["tiers"][tier]["result"].is_string();
    let any = TIERS.iter().any(|(tier, _)| asked(tier));
    Ok(TIERS
        .iter()
        .map(|(tier, _)| (*tier).to_owned())
        .filter(|tier| {
            if names.is_empty() {
                !again || !any || asked(tier)
            } else {
                names.contains(tier)
            }
        })
        .filter_map(|tier| {
            let row = &last["tiers"][&tier];
            if !again {
                return Some((tier, Vec::new()));
            }
            if row["result"] == "passed" {
                return None;
            }
            let not_passed = strings(&row["not_passed"]).map(str::to_owned).collect();
            Some((tier, not_passed))
        })
        .collect())
}

fn strings(list: &Value) -> impl Iterator<Item = &str> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

/// `./dev slow [--continue] [<tier>...]`.
pub(crate) fn run(root: &Path, args: &[String]) -> Result<u8, Box<dyn Error>> {
    let again = args.iter().any(|arg| arg == "--continue");
    let names: Vec<String> = args
        .iter()
        .filter(|arg| *arg != "--continue")
        .cloned()
        .collect();
    let path = root.join(STATE);
    let mut state: Value = std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_else(|| json!({"tiers": {}}));
    let commit = String::from_utf8(selection::git(root, &["rev-parse", "--short=12", "HEAD"])?)?
        .trim()
        .to_owned();
    let tiers = plan(&names, again, &state)?;
    let code = run_tiers(&path, &mut state, &commit, &tiers, |tier, only| {
        run_tier(root, tier, only)
    })?;
    writeln!(std::io::stdout().lock(), "\n{}", table(&state, &commit))?;
    Ok(code)
}

/// Runs `tiers` in order, keeping the state on disk true at every moment, and gives the exit code
/// they come to. An earlier result of another tier decides nothing here.
fn run_tiers(
    path: &Path,
    state: &mut Value,
    commit: &str,
    tiers: &[(String, Vec<String>)],
    mut run: impl FnMut(&str, &[String]) -> Result<Judged, Box<dyn Error>>,
) -> Result<u8, Box<dyn Error>> {
    let save = |state: &Value| -> Result<(), Box<dyn Error>> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        Ok(std::fs::write(path, serde_json::to_vec_pretty(state)?)?)
    };
    for (tier, only) in tiers {
        // Whatever an earlier run said of it, except what a continued run has left to repeat.
        state["tiers"][tier] = json!({"result": UNFINISHED, "not_passed": only, "commit": commit});
    }
    save(state)?;
    let mut code = 0;
    for (tier, only) in tiers {
        writeln!(std::io::stdout().lock(), "\n==> slow tier: {tier}")?;
        let started = Instant::now();
        let mut judged = run(tier, only).unwrap_or_else(|error| {
            drop(writeln!(std::io::stderr().lock(), "{tier}: {error}"));
            Judged::unjudged(1)
        });
        if judged.code != 0 && judged.not_passed.is_empty() {
            // It judged nothing, so what was left to repeat still is.
            judged.not_passed.clone_from(only);
        }
        code = match (judged.code, code) {
            (0, code) => code,
            (EXIT_UNJUDGED, 0 | EXIT_UNJUDGED) => EXIT_UNJUDGED,
            _ => 1,
        };
        state["tiers"][tier] = json!({
            "result": judged.result(),
            "not_passed": judged.not_passed,
            "seconds": started.elapsed().as_secs_f64().round(),
            "load": load::average().map(f64::round),
            "commit": commit,
        });
        save(state)?;
    }
    Ok(code)
}

/// The table of every tier's last result.
fn table(state: &Value, commit: &str) -> String {
    let mut lines = vec![format!(
        "{:<14} {:<10} {:>8} {:>5}  at",
        "slow tier", "result", "seconds", "load"
    )];
    let mut outstanding = false;
    let mut stale = false;
    for (tier, what) in TIERS {
        let row = &state["tiers"][tier];
        let Some(result) = row["result"].as_str() else {
            lines.push(format!("{tier:<14} not asked for ({what})"));
            continue;
        };
        let at = row["commit"].as_str().unwrap_or("?");
        outstanding |= result != "passed";
        stale |= at != commit;
        lines.push(format!(
            "{tier:<14} {result:<10} {:>8} {:>5}  {at}",
            row["seconds"].as_f64().unwrap_or_default(),
            row["load"].as_f64().unwrap_or_default(),
        ));
        lines.extend(strings(&row["not_passed"]).map(|item| format!("  {item}")));
    }
    if outstanding {
        lines.push("./dev slow --continue runs what did not pass".to_owned());
    } else if stale {
        lines.push("some passes are of an earlier commit; ./dev slow judges this one".to_owned());
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn planned(last: &Value, again: bool, names: &[&str]) -> Result<Vec<String>, String> {
        let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        Ok(plan(&names, again, last)?
            .into_iter()
            .map(|(tier, only)| format!("{tier} {}", only.join(",")).trim().to_owned())
            .collect())
    }

    #[test]
    fn a_continued_run_takes_exactly_what_the_table_shows_as_not_passed() {
        let last = json!({"tiers": {
            "check-all": {"result": "passed"},
            "gpu-tests": {"result": "FAILED", "not_passed": ["p::it draws"]},
            "pictures": {"result": UNFINISHED, "not_passed": []},
        }});
        assert_eq!(
            planned(&last, true, &[]).unwrap(),
            ["gpu-tests p::it draws", "pictures"]
        );
        assert_eq!(
            planned(&last, true, &["long-tests"]).unwrap(),
            ["long-tests"]
        );
        assert_eq!(
            planned(&last, true, &["check-all"]).unwrap(),
            Vec::<String>::new()
        );
        assert_eq!(
            planned(&last, false, &["gpu-tests"]).unwrap(),
            ["gpu-tests"]
        );
        assert_eq!(planned(&last, false, &[]).unwrap().len(), TIERS.len());
        let none = json!({"tiers": {}});
        assert_eq!(planned(&none, true, &[]).unwrap().len(), TIERS.len());
        assert!(planned(&last, false, &["gpu"]).is_err());
    }

    #[test]
    fn a_run_cut_short_at_any_point_leaves_the_rest_to_continue() {
        let folder = std::env::temp_dir().join(format!("thrum-slow-{}", std::process::id()));
        let path = folder.join("state.json");
        let saved = || -> Value { serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap() };
        let mut state = json!({"tiers": {
            "gpu-tests": {"result": "FAILED", "not_passed": ["p::it draws"]},
            "cross-target": {"result": "passed"},
        }});
        let tiers = plan(&["long-tests".into(), "cross-target".into()], false, &state).unwrap();
        let mut left = Vec::new();
        let code = run_tiers(&path, &mut state, "abc", &tiers, |tier, _| {
            // What a kill during this tier would leave on disk.
            left.push(planned(&saved(), true, &[]).unwrap());
            Ok(if tier == "long-tests" {
                Judged {
                    code: EXIT_UNJUDGED,
                    not_passed: vec!["sea it".into()],
                }
            } else {
                Judged::passed()
            })
        })
        .unwrap();
        assert_eq!(
            left,
            [
                vec!["gpu-tests p::it draws", "long-tests", "cross-target"],
                vec!["gpu-tests p::it draws", "long-tests sea it", "cross-target"],
            ]
        );
        assert_eq!(code, EXIT_UNJUDGED);
        // Another tier's earlier failure stays to be continued and does not fail this run.
        let code = run_tiers(
            &path,
            &mut state,
            "abc",
            &[("cross-target".into(), Vec::new())],
            |_, _| Ok(Judged::passed()),
        );
        assert_eq!(code.unwrap(), 0);
        assert!(table(&saved(), "abc").contains("--continue"));
        // A repeat that breaks before it judges anything still has the same to repeat.
        let tiers = plan(&[], true, &saved()).unwrap();
        let code = run_tiers(&path, &mut state, "abc", &tiers, |_, _| {
            Err("no build".into())
        });
        assert_eq!(code.unwrap(), 1);
        let code = run_tiers(&path, &mut state, "abc", &tiers, |_, _| {
            Ok(Judged::unjudged(EXIT_UNJUDGED))
        });
        assert_eq!(code.unwrap(), EXIT_UNJUDGED);
        assert_eq!(
            planned(&saved(), true, &[]).unwrap(),
            ["gpu-tests p::it draws", "long-tests sea it"]
        );
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_table_gives_every_result() {
        let mut state = json!({"tiers": {
            "check-all": {"result": "passed", "seconds": 900.0, "load": 12.0, "commit": "abc"},
            "gpu-tests": {"result": "FAILED", "not_passed": ["sea it"], "commit": "abc"},
        }});
        let text = table(&state, "abc");
        assert!(text.contains("long-tests     not asked for"), "{text}");
        assert!(
            text.contains("\n  sea it\n") && text.contains("--continue"),
            "{text}"
        );
        state["tiers"] = json!({"check-all": {"result": "passed", "commit": "abc"}});
        assert!(!table(&state, "abc").contains("--continue"));
        assert!(table(&state, "def").contains("an earlier commit"));
    }
}
