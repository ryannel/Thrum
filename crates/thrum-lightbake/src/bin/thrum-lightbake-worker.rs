//! Out-of-process worker, detached supervisor, and controlled-request CLI for `thrum-lightbake`.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use thrum_lightbake::{
    BakeConfig, BakeRequest, BakeService, JobRef, SceneInput, WorkerMode, run_job_dir,
    run_wp3_preview_suite, supervise_job_dir,
};

const USAGE: &str = "usage: thrum-lightbake-worker --version | supervise <job-dir> | run <job-dir> | render-wp3-preview --out <dir> [--spp <n>] [--diag-spp <n>] [--unbaked-spp <n>] | request-controlled --store <dir> --scene <id> --mode <stall|stall-ignore-term|crash|exceed-scratch|complete> [--allowance <bytes>] [--chunk <bytes>] [--chunks <n>] [--exit-code <code>] | status --store <dir> --job <id> --scene <id> --revision <hex> [--pid <pid>] | cancel --store <dir> --job <id> --scene <id> --revision <hex> [--pid <pid>]";

fn main() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version") if args.len() == 1 => {
            let mut out = std::io::stdout().lock();
            writeln!(out, "thrum-lightbake-worker {}", env!("CARGO_PKG_VERSION"))?;
            Ok(ExitCode::SUCCESS)
        }
        Some("supervise") if args.len() == 2 => {
            supervise_job_dir(&PathBuf::from(&args[1]))?;
            Ok(ExitCode::SUCCESS)
        }
        Some("run") if args.len() == 2 => {
            run_job_dir(&PathBuf::from(&args[1]))?;
            Ok(ExitCode::SUCCESS)
        }
        Some("render-wp3-preview") => {
            let out_dir = PathBuf::from(require_flag(&args, "--out")?);
            let spp = optional_flag(&args, "--spp")
                .map(str::parse::<u32>)
                .transpose()?
                .unwrap_or(1024);
            let diag_spp = optional_flag(&args, "--diag-spp")
                .map(str::parse::<u32>)
                .transpose()?
                .unwrap_or(2048);
            let unbaked_spp = optional_flag(&args, "--unbaked-spp")
                .map(str::parse::<u32>)
                .transpose()?
                .unwrap_or(288);
            let exe = std::env::current_exe()?;
            let report = run_wp3_preview_suite(&exe, &out_dir, spp, diag_spp, unbaked_spp)?;
            let mut out = std::io::stdout().lock();
            writeln!(out, "{}", serde_json::to_string_pretty(&report)?)?;
            out.flush()?;
            Ok(ExitCode::SUCCESS)
        }
        Some("request-controlled") => {
            let store = PathBuf::from(require_flag(&args, "--store")?);
            let scene = require_flag(&args, "--scene")?.to_owned();
            let mode_name = require_flag(&args, "--mode")?;
            let allowance = optional_flag(&args, "--allowance")
                .map(str::parse::<u64>)
                .transpose()?
                .unwrap_or(64 * 1024);
            let chunk_bytes = optional_flag(&args, "--chunk")
                .map(str::parse::<usize>)
                .transpose()?
                .unwrap_or(4096);
            let chunks = optional_flag(&args, "--chunks")
                .map(str::parse::<u32>)
                .transpose()?
                .unwrap_or(8);
            let exit_code = optional_flag(&args, "--exit-code")
                .map(str::parse::<i32>)
                .transpose()?
                .unwrap_or(42);
            let worker_mode = match mode_name {
                "stall" => WorkerMode::Stall,
                "stall-ignore-term" => WorkerMode::StallIgnoreTerm,
                "crash" => WorkerMode::Crash {
                    exit_code,
                    write_partial_scratch: true,
                },
                "exceed-scratch" => WorkerMode::ExceedScratch {
                    chunk_bytes,
                    chunks,
                },
                "complete" => WorkerMode::Complete {
                    delay_ms: 0,
                    chunks,
                    chunk_bytes,
                },
                _ => return Err(USAGE.into()),
            };
            let exe = std::env::current_exe()?;
            let service = BakeService::new(BakeConfig {
                store_root: store,
                worker_binary: exe,
                default_scratch_allowance_bytes: allowance,
                default_chunk_bytes: chunk_bytes.max(1),
            })?;
            let input = SceneInput::new(scene, "wp1-controlled-v1")
                .with_metadata(format!("mode={mode_name};allowance={allowance}").into_bytes());
            let job_ref = service.request(BakeRequest {
                input,
                scratch_allowance_bytes: Some(allowance),
                worker_mode,
            })?;
            let mut out = std::io::stdout().lock();
            writeln!(out, "{}", serde_json::to_string(&job_ref)?)?;
            out.flush()?;
            Ok(ExitCode::SUCCESS)
        }
        Some("status") => {
            let (service, job_ref) = service_and_ref(&args)?;
            let status = service.status(&job_ref)?;
            let mut out = std::io::stdout().lock();
            writeln!(out, "{}", serde_json::to_string(&status)?)?;
            out.flush()?;
            Ok(ExitCode::SUCCESS)
        }
        Some("cancel") => {
            let (service, job_ref) = service_and_ref(&args)?;
            service.cancel(&job_ref)?;
            Ok(ExitCode::SUCCESS)
        }
        _ => Err(USAGE.into()),
    }
}

fn service_and_ref(args: &[String]) -> Result<(BakeService, JobRef), Box<dyn std::error::Error>> {
    let store = PathBuf::from(require_flag(args, "--store")?);
    let job_id = require_flag(args, "--job")?.to_owned();
    let scene_id = require_flag(args, "--scene")?.to_owned();
    let lighting_revision = require_flag(args, "--revision")?.to_owned();
    let worker_pid = optional_flag(args, "--pid")
        .map(str::parse::<u32>)
        .transpose()?;
    let service = BakeService::new(BakeConfig {
        store_root: store,
        worker_binary: std::env::current_exe()?,
        default_scratch_allowance_bytes: 64 * 1024,
        default_chunk_bytes: 4096,
    })?;
    Ok((
        service,
        JobRef {
            job_id,
            scene_id,
            lighting_revision,
            worker_pid,
        },
    ))
}

fn optional_flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].as_str())
}

fn require_flag<'a>(args: &'a [String], name: &str) -> Result<&'a str, &'static str> {
    optional_flag(args, name).ok_or(USAGE)
}
