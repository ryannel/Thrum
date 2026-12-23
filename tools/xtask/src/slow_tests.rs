//! `./dev slow`: the tiers `./dev check` leaves out, in one run with one table, and again from what
//! failed.

use std::{error::Error, io::Write, path::Path, time::Instant};

use serde_json::{Value, json};

use crate::{
    check,
    device_tests::{self, EXIT_UNJUDGED},
    load, long_tests, python_executable, selection,
};

/// What a run of tests came to: its exit code and, where it can say, what did not pass, in the
/// words that run it again.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Judged {
    pub(crate) code: u8,
    pub(crate) failed: Vec<String>,
}

impl Judged {
    pub(crate) fn passed() -> Self {
        Self::default()
    }

    pub(crate) fn unjudged(code: u8) -> Self {
        Self {
            code,
            failed: Vec::new(),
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
    ("exact-images", "every registered image, drawn and compared"),
    (
        "cross-target",
        "Linux, Windows, iPhone and the shipped configurations",
    ),
    (
        "audio-module",
        "the Mac's and Chrome's sound mixes, sample for sample",
    ),
];

/// The last run's results, beside the build output they judged.
const STATE: &str = "target/slow-tests.json";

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
            let args: Vec<String> = if only.is_empty() {
                vec!["--workspace".to_owned()]
            } else {
                only.iter()
                    .flat_map(|case| ["--case".to_owned(), case.clone()])
                    .collect()
            };
            device_tests::run(root, &args)
        }
        "long-tests" => long_tests::run(root, only),
        "exact-images" => command(
            &python_executable(),
            &["scripts/exact_baselines.py", "verify"],
        ),
        "cross-target" => command("bash", &["scripts/check_cross_target.sh"]),
        "audio-module" => command(&python_executable(), &["scripts/audio.py", "module"]),
        other => Err(format!("no slow tier is named {other:?}").into()),
    }
}

/// Which tiers a run takes and what it repeats of each, from the last run's results. A continued run
/// that names no tier takes those the last run was asked for.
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
    Ok(TIERS
        .iter()
        .map(|(tier, _)| (*tier).to_owned())
        .filter(|tier| {
            if !names.is_empty() {
                return names.contains(tier);
            }
            let asked = last["asked"].as_array().filter(|_| again);
            asked.is_none_or(|asked| asked.iter().any(|name| name == tier))
        })
        .filter_map(|tier| {
            let row = &last["tiers"][&tier];
            if !again {
                return Some((tier, Vec::new()));
            }
            if row["result"] == "passed" {
                return None;
            }
            let failed = row["failed"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect();
            Some((tier, failed))
        })
        .collect())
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
    if !again {
        // A tier this run never reaches has no result, whatever an earlier run said of it.
        for (tier, _) in &tiers {
            state["tiers"][tier] = Value::Null;
        }
        state["asked"] = tiers.iter().map(|(tier, _)| tier.as_str()).collect();
    }
    for (tier, only) in tiers {
        writeln!(std::io::stdout().lock(), "\n==> slow tier: {tier}")?;
        let started = Instant::now();
        let judged = run_tier(root, &tier, &only).unwrap_or_else(|error| {
            drop(writeln!(std::io::stderr().lock(), "{tier}: {error}"));
            Judged::unjudged(1)
        });
        state["tiers"][&tier] = json!({
            "result": judged.result(),
            "failed": judged.failed,
            "seconds": started.elapsed().as_secs_f64().round(),
            "load": load::average().map(f64::round),
            "commit": commit,
        });
        // Written after each tier, so a run cut short continues from there.
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(&path, serde_json::to_vec_pretty(&state)?)?;
    }
    let (table, code) = table(&state, &commit);
    writeln!(std::io::stdout().lock(), "\n{table}")?;
    Ok(code)
}

/// The table of every tier's last result, and the exit code they come to.
fn table(state: &Value, commit: &str) -> (String, u8) {
    let mut lines = vec![format!(
        "{:<14} {:<9} {:>8} {:>5}  at",
        "slow tier", "result", "seconds", "load"
    )];
    let mut code = 0;
    let mut stale = false;
    for (tier, what) in TIERS {
        let row = &state["tiers"][tier];
        let Some(result) = row["result"].as_str() else {
            lines.push(format!("{tier:<14} not run    ({what})"));
            continue;
        };
        let at = row["commit"].as_str().unwrap_or("?");
        stale |= at != commit;
        lines.push(format!(
            "{tier:<14} {result:<9} {:>8} {:>5}  {at}",
            row["seconds"].as_f64().unwrap_or_default(),
            row["load"].as_f64().unwrap_or_default(),
        ));
        for item in row["failed"].as_array().into_iter().flatten() {
            lines.push(format!("  {}", item.as_str().unwrap_or("?")));
        }
        code = match (result, code) {
            ("FAILED", _) | (_, 1) => 1,
            ("unjudged", _) => EXIT_UNJUDGED,
            (_, code) => code,
        };
    }
    if code != 0 {
        lines.push("./dev slow --continue runs what did not pass".to_owned());
    } else if stale {
        lines.push("some passes are of an earlier commit; ./dev slow judges this one".to_owned());
    }
    (lines.join("\n"), code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_continued_run_takes_what_did_not_pass() {
        let mut last = json!({"tiers": {
            "check-all": {"result": "passed"},
            "gpu-tests": {"result": "FAILED", "failed": ["p::it draws"]},
            "exact-images": {"result": "unjudged", "failed": []},
        }});
        let tiers = |last: &Value, again, names: &[&str]| {
            let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
            plan(&names, again, last).map(|plan| {
                plan.into_iter()
                    .map(|(tier, only)| format!("{tier} {}", only.join(",")).trim().to_owned())
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(
            tiers(&last, true, &[]).unwrap(),
            [
                "gpu-tests p::it draws",
                "long-tests",
                "exact-images",
                "cross-target",
                "audio-module"
            ]
        );
        assert_eq!(tiers(&last, false, &["gpu-tests"]).unwrap(), ["gpu-tests"]);
        assert_eq!(tiers(&last, false, &[]).unwrap().len(), TIERS.len());
        assert!(tiers(&last, false, &["gpu"]).is_err());
        last["asked"] = json!(["check-all", "exact-images"]);
        assert_eq!(tiers(&last, true, &[]).unwrap(), ["exact-images"]);
        assert_eq!(tiers(&last, true, &["long-tests"]).unwrap(), ["long-tests"]);
    }

    #[test]
    fn the_table_gives_every_result_and_the_worst_decides() {
        let mut state = json!({"tiers": {
            "check-all": {"result": "passed", "seconds": 900.0, "load": 12.0, "commit": "abc"},
            "gpu-tests": {"result": "unjudged", "seconds": 4.0, "load": 40.0, "commit": "abc"},
        }});
        let (text, code) = table(&state, "abc");
        assert_eq!(code, EXIT_UNJUDGED);
        assert!(text.contains("long-tests     not run"), "{text}");
        state["tiers"]["long-tests"] =
            json!({"result": "FAILED", "failed": ["sea it"], "commit": "abc"});
        let (text, code) = table(&state, "abc");
        assert_eq!(code, 1);
        assert!(
            text.contains("\n  sea it\n") && text.contains("--continue"),
            "{text}"
        );
        state["tiers"] = json!({"check-all": {"result": "passed", "commit": "abc"}});
        assert_eq!(table(&state, "abc").1, 0);
        assert!(table(&state, "def").0.contains("an earlier commit"));
    }
}
