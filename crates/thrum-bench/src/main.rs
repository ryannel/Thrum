//! Command-line helper for validating raw benchmark bundles and emitting grouped reports.

use std::{
    env, fs,
    io::{self, Write as _},
    path::PathBuf,
    process::ExitCode,
};

use thrum_bench::{BenchError, BenchmarkReport, RawRunBundle};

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
    if args.is_empty() || args[0] != "report" {
        return Err(BenchError::InvalidArgument(
            "usage: thrum-bench report <raw-bundle.json> [--record-out <path>] [--report-json <path>] [--report-md <path>]".to_owned(),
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
