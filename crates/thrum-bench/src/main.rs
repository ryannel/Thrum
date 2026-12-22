//! Command-line helper for validating raw benchmark bundles and emitting grouped reports.

use std::{
    env, fs,
    io::{self, Write as _},
    path::PathBuf,
    process::ExitCode,
};

use thrum_bench::{BenchError, BenchmarkReport, RawRunBundle, paired};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            drop(writeln!(io::stderr().lock(), "thrum-bench: {error}"));
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), BenchError> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().is_some_and(|command| command == "pairs") {
        return pairs(&args[1..]);
    }
    if args.is_empty() || args[0] != "report" {
        return Err(BenchError::InvalidArgument(
            "usage: thrum-bench pairs <plan.json> <folder>, or thrum-bench report <raw-bundle.json> [--record-out <path>] [--report-json <path>] [--report-md <path>]".to_owned(),
        ));
    }
    let Some(input_path) = args.get(1).map(PathBuf::from) else {
        return Err(BenchError::InvalidArgument(
            "missing <raw-bundle.json> path".to_owned(),
        ));
    };

    let mut record_out: Option<PathBuf> = None;
    let mut report_json: Option<PathBuf> = None;
    let mut report_md: Option<PathBuf> = None;
    let mut index = 2;
    while index < args.len() {
        let flag = args[index].as_str();
        let value = args.get(index + 1).ok_or_else(|| {
            BenchError::InvalidArgument(format!("flag {flag} requires a path argument"))
        })?;
        match flag {
            "--record-out" => record_out = Some(PathBuf::from(value)),
            "--report-json" => report_json = Some(PathBuf::from(value)),
            "--report-md" => report_md = Some(PathBuf::from(value)),
            other => {
                return Err(BenchError::InvalidArgument(format!("unknown flag {other}")));
            }
        }
        index += 2;
    }

    let raw_bytes = fs::read(&input_path)?;
    let bundle: RawRunBundle = serde_json::from_slice(&raw_bytes)?;
    let record = bundle.into_record();
    let report = BenchmarkReport::from_record(&record);

    if let Some(path) = record_out {
        fs::write(path, serde_json::to_string_pretty(&record)? + "\n")?;
    }
    if let Some(path) = report_json {
        fs::write(path, serde_json::to_string_pretty(&report)? + "\n")?;
    }
    if let Some(path) = report_md {
        fs::write(path, report.to_markdown())?;
    }

    let summary = serde_json::to_string_pretty(&report)?;
    writeln!(io::stdout().lock(), "{summary}")?;
    Ok(())
}

/// Time a plan's versions in turns, and write `record.json`, `report.json` and `report.md` to the
/// folder. Each further version of the plan gets a folder of its own inside it, `2` for the first.
fn pairs(args: &[String]) -> Result<(), BenchError> {
    let [plan, folder] = args else {
        return Err(BenchError::InvalidArgument(
            "usage: thrum-bench pairs <plan.json> <folder>".to_owned(),
        ));
    };
    let plan: paired::run::Plan = serde_json::from_slice(&fs::read(plan)?)?;
    let folder = PathBuf::from(folder);
    let records = paired::run::time(&plan, &folder).map_err(BenchError::PairedTiming)?;
    for (index, record) in records.iter().enumerate() {
        let folder = match index {
            0 => folder.clone(),
            _ => folder.join((index + 1).to_string()),
        };
        fs::create_dir_all(&folder)?;
        let report = paired::report::Report::of(record);
        fs::write(folder.join("record.json"), serde_json::to_string(record)?)?;
        fs::write(
            folder.join("report.json"),
            serde_json::to_string_pretty(&report)? + "\n",
        )?;
        let text = report.to_string();
        fs::write(folder.join("report.md"), &text)?;
        write!(io::stdout().lock(), "{text}")?;
    }
    Ok(())
}
