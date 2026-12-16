//! Reuse one Nextest workspace build, including Cargo's fresh-artifact confirmations.
//! Nextest owns conversion of the Cargo stream, test discovery, setup and scheduling.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde_json::Value;

use crate::{CheckRecord, TaskResult, device_tests, nextest, selection::Selection};

const ADAPTER: &str = "THRUM_MERGE_BUILD_MESSAGES";
const REPLAY: &str = "THRUM_MERGE_BUILD_REPLAY";
const SETTLE: Duration = Duration::from_secs(2);
const EARLY_BATCH_LIMIT: usize = 3;

/// The launcher enables overlap only inside its verified, leased Mac cache.
pub(crate) fn enabled() -> bool {
    cfg!(target_os = "macos") && std::env::var_os("THRUM_MERGE_BUILD_OVERLAP").is_some()
}

/// Nextest invokes this executable as Cargo. Forward everything except its no-run build
/// unmodified. For that one command, save the live JSON stream (or serve a frozen prefix).
pub(crate) fn cargo_adapter(args: &[String], messages: &Path) -> TaskResult {
    let capture = args.iter().any(|arg| arg == "test") && args.iter().any(|arg| arg == "--no-run");
    if capture && std::env::var_os(REPLAY).is_some() {
        io::copy(&mut File::open(messages)?, &mut io::stdout().lock())?;
        return Ok(());
    }
    let mut command = crate::cargo_command();
    command
        .args(args)
        .env_remove(ADAPTER)
        .env_remove(REPLAY)
        .env_remove("CARGO");
    let status = if capture {
        let mut file = File::create(messages)?;
        let mut child = CargoChild(command.stdout(Stdio::piped()).spawn()?);
        let stdout = child.0.stdout.take().ok_or("missing Cargo pipe")?;
        let mut out = io::stdout().lock();
        let mut last_test_target = None;
        for row in BufReader::new(stdout).split(b'\n') {
            let mut row = row?;
            let arrived = now();
            if let Ok(artifact) = serde_json::from_slice::<Value>(&row)
                && artifact["reason"] == "compiler-artifact"
                && artifact["profile"]["test"] == true
                && artifact["executable"].is_string()
            {
                last_test_target = Some(arrived);
            }
            row.push(b'\n');
            file.write_all(&row)?;
            out.write_all(&row)?;
            out.flush()?;
        }
        let status = child.0.wait()?;
        fs::write(messages.with_extension("ended"), now().to_string())?;
        if let Some(last) = last_test_target {
            fs::write(
                messages.with_extension("last-test-target"),
                last.to_string(),
            )?;
        }
        status
    } else {
        command.status()?
    };
    if status.success() {
        Ok(())
    } else {
        Err(format!("Cargo {} failed ({status})", args.join(" ")).into())
    }
}

/// A reader/report failure must still join the build before the launcher can clean its target.
struct CargoChild(Child);

impl Drop for CargoChild {
    fn drop(&mut self) {
        drop(self.0.wait());
    }
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(store: &Path) -> Result<Self, io::Error> {
        fs::create_dir_all(store)?;
        let path = store.join(format!("overlap-{}", std::process::id()));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

fn interval(phase: &str, begin: f64, end: f64) -> TaskResult {
    writeln!(
        io::stdout().lock(),
        "merge build overlap: {phase} {begin:.6} {end:.6}"
    )?;
    Ok(())
}

fn metadata_command(
    cargo_metadata: &Path,
    messages: &Path,
    targets: &[String],
    replay: bool,
) -> TaskResultCommand {
    // Cargo sets CARGO again for subcommands. Invoke Nextest directly so the adapter
    // remains its chosen Cargo executable; the adapter itself uses the actual toolchain.
    let Some(path) = std::env::var_os("PATH")
        .into_iter()
        .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
        .map(|dir| dir.join("cargo-nextest"))
        .find(|path| path.is_file())
    else {
        return Err("cargo-nextest disappeared after the version check".into());
    };
    let mut command = crate::command(path);
    command
        .args(["nextest", "list", "--locked", "--offline"])
        .args(targets)
        .args([
            "--list-type",
            "binaries-only",
            "--message-format",
            "json",
            "--show-progress",
            "none",
            "--cargo-metadata",
        ])
        .arg(cargo_metadata)
        .env("CARGO", std::env::current_exe()?)
        .env(ADAPTER, messages)
        .env_remove(REPLAY);
    if replay {
        command.env(REPLAY, "1");
    } else {
        // Leave CPU headroom for the read-only test batch and isolated check lane.
        command.args(["--build-jobs", "12"]);
    }
    Ok(command)
}

type TaskResultCommand = Result<Command, Box<dyn std::error::Error>>;

fn read_json(path: &Path) -> Result<Value, Box<dyn std::error::Error>> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn test_binaries(
    document: &mut Value,
) -> Result<&mut serde_json::Map<String, Value>, Box<dyn std::error::Error>> {
    document["rust-binaries"]
        .as_object_mut()
        .ok_or_else(|| "Nextest did not return a binary inventory".into())
}

/// Only audited self-contained library harnesses go early. Integration harnesses,
/// helper executables, SDK setup and new or unclassified packages wait for the full build.
const EARLY_LIBRARIES: &[&str] = &[
    "thrum-asset",
    "thrum-cloud-model",
    "thrum-core",
    "thrum-engine",
    "thrum-network",
    "thrum-render",
    "thrum-sea-model",
    "thrum-sim2d",
    "thrum-sim3d",
    "thrum-water",
];

fn early_packages(
    metadata: &Value,
    selection: &Selection,
    cpu_cases: &[device_tests::TestCase],
) -> BTreeSet<String> {
    let cpu_packages: BTreeSet<&str> = cpu_cases
        .iter()
        .map(device_tests::TestCase::package)
        .collect();
    metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|package| {
            let name = package["name"].as_str()?;
            let id = package["id"].as_str()?;
            let standalone = package["targets"].as_array()?.iter().all(|target| {
                target["kind"].as_array().is_some_and(|kinds| {
                    !kinds
                        .iter()
                        .any(|kind| matches!(kind.as_str(), Some("bin" | "dylib" | "cdylib")))
                })
            });
            (standalone
                && EARLY_LIBRARIES.contains(&name)
                && cpu_packages.contains(name)
                && match selection {
                    Selection::Whole(_) => true,
                    Selection::Packages(packages) => packages.contains_key(name),
                })
            .then(|| id.to_owned())
        })
        .collect()
}

fn ready(lines: &[u8], eligible: &BTreeSet<String>) -> BTreeSet<String> {
    lines
        .split(|byte| *byte == b'\n')
        .filter_map(|row| {
            let artifact: Value = serde_json::from_slice(row).ok()?;
            let executable = artifact["executable"].as_str()?;
            (artifact["reason"] == "compiler-artifact"
                && artifact["profile"]["test"] == true
                && artifact["target"]["kind"] == serde_json::json!(["lib"])
                && eligible.contains(artifact["package_id"].as_str()?)
                && Path::new(executable).is_file())
            .then(|| executable.to_owned())
        })
        .collect()
}

type BatchResult = (TaskResult, Vec<nextest::TestTime>);
type Binaries = BTreeMap<String, Value>;

/// Do not retry until Cargo has succeeded and every first-pass batch has reported.
fn joined_first_pass(
    early: impl FnOnce() -> Result<Option<BatchResult>, Box<dyn std::error::Error>>,
    finish_build: impl FnOnce() -> TaskResult,
    late: impl FnOnce() -> Result<BatchResult, Box<dyn std::error::Error>>,
    retry: impl FnOnce(TaskResult, Vec<nextest::TestTime>) -> TaskResult,
) -> TaskResult {
    let early = early();
    finish_build()?;
    let (mut status, mut tests) = early?.unwrap_or((Ok(()), Vec::new()));
    let (last_status, last_tests) = late()?;
    if last_status.is_err() && !last_tests.iter().any(|test| test.failed) {
        return last_status;
    }
    status = status.and(last_status);
    tests.extend(last_tests);
    let mut unique = BTreeSet::new();
    if tests.iter().any(|test| !unique.insert(&test.name)) {
        return Err("duplicate case across workspace first-pass batches".into());
    }
    retry(status, tests)
}

fn pass(
    record: &CheckRecord,
    store: &Path,
    filter_args: &[String],
    phase: &str,
    metadata: &Path,
    binaries: &Path,
    threads: Option<&str>,
) -> Result<BatchResult, Box<dyn std::error::Error>> {
    let begin = now();
    let reused = reuse_args(metadata, binaries)?;
    let mut args = reused.to_vec();
    args.push("--no-tests=pass");
    args.extend(filter_args.iter().map(String::as_str));
    if let Some(threads) = threads {
        args.extend(["--test-threads", threads]);
    }
    let (status, xml, expected) =
        nextest::run_first_batch(store, record.first_profile(), &args, record.pool_width())?;
    let end = now();
    interval(phase, begin, end)?;
    if let Some(started) = nextest::first_execution_start(&xml) {
        writeln!(
            io::stdout().lock(),
            "merge build overlap: {phase}-first-case {started:.6}"
        )?;
    }
    let times = nextest::first_pass_times(&xml, true)?;
    if times.len() != expected {
        return Err(format!(
            "{phase}: Nextest reported {} cases for {expected} scheduled",
            times.len()
        )
        .into());
    }
    if status.is_err() && !times.iter().any(|test| test.failed) {
        return Err(status.expect_err("an unsuccessful Nextest status"));
    }
    Ok((status, times))
}

fn reuse_args<'a>(
    metadata: &'a Path,
    binaries: &'a Path,
) -> Result<[&'a str; 4], Box<dyn std::error::Error>> {
    Ok([
        "--cargo-metadata",
        metadata.to_str().ok_or("non-UTF-8 Cargo metadata path")?,
        "--binaries-metadata",
        binaries.to_str().ok_or("non-UTF-8 binary metadata path")?,
    ])
}

struct Build<'a> {
    child: CargoChild,
    messages: &'a Path,
    targets: &'a [String],
    begin: f64,
}

impl Build<'_> {
    fn collect_early(
        &mut self,
        metadata: &Path,
        eligible: &BTreeSet<String>,
        already_dispatched: &BTreeSet<String>,
        directory: &Path,
    ) -> Result<Binaries, Box<dyn std::error::Error>> {
        let mut first_ready = None;
        while self.child.0.try_wait()?.is_none() {
            if eligible.is_empty() {
                break;
            }
            // Only complete newline-terminated messages belong to the snapshot.
            let mut stream = match fs::read(self.messages) {
                Ok(stream) => stream,
                Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
                Err(error) => return Err(error.into()),
            };
            stream.truncate(
                stream
                    .iter()
                    .rposition(|b| *b == b'\n')
                    .map_or(0, |i| i + 1),
            );
            let mut paths = ready(&stream, eligible);
            paths.retain(|path| !already_dispatched.contains(path));
            if !paths.is_empty() && first_ready.get_or_insert_with(Instant::now).elapsed() >= SETTLE
            {
                let prefix = directory.join("prefix.jsonl");
                fs::write(&prefix, stream)?;
                let output = metadata_command(metadata, &prefix, self.targets, true)?.output()?;
                if !output.status.success() {
                    return Err(format!(
                        "Nextest could not convert the Cargo prefix: {}",
                        String::from_utf8_lossy(&output.stderr)
                    )
                    .into());
                }
                let mut document = serde_json::from_slice(&output.stdout)?;
                let binaries = test_binaries(&mut document)?;
                binaries.retain(|_, binary| {
                    binary["binary-path"]
                        .as_str()
                        .is_some_and(|path| paths.contains(path))
                });
                let early = binaries.clone().into_iter().collect();
                fs::write(directory.join("early.json"), serde_json::to_vec(&document)?)?;
                return Ok(early);
            }
            thread::sleep(Duration::from_millis(200));
        }
        Ok(Binaries::new())
    }

    fn finish(&mut self) -> TaskResult {
        let status = self.child.0.wait()?;
        let end = fs::read_to_string(self.messages.with_extension("ended"))
            .ok()
            .and_then(|line| line.parse().ok())
            .unwrap_or_else(now);
        interval("workspace-build", self.begin, end)?;
        if let Ok(last) = fs::read_to_string(self.messages.with_extension("last-test-target")) {
            writeln!(
                io::stdout().lock(),
                "merge build overlap: workspace-last-test-target {last}"
            )?;
        }
        if !status.success() {
            return Err(format!("workspace test build failed ({status})").into());
        }
        Ok(())
    }
}

fn run_early_batches(
    build: &mut Build<'_>,
    record: &CheckRecord,
    store: &Path,
    metadata: &Path,
    eligible: &BTreeSet<String>,
    filter_args: &[String],
) -> Result<(Binaries, Option<BatchResult>), Box<dyn std::error::Error>> {
    let path = metadata.parent().ok_or("missing overlap directory")?;
    let mut dispatched = Binaries::new();
    let mut paths = BTreeSet::new();
    let mut status = Ok(());
    let mut tests = Vec::new();
    // A single active batch keeps Nextest's groups authoritative. Small additional
    // waves let the harnesses that link partway through the same build run early too.
    for index in 1..=EARLY_BATCH_LIMIT {
        let binaries = build.collect_early(metadata, eligible, &paths, path)?;
        if binaries.is_empty() {
            break;
        }
        let phase = if index == 1 {
            "first-early".to_owned()
        } else {
            format!("first-early-{index}")
        };
        for binary in binaries.values() {
            let path = binary["binary-path"]
                .as_str()
                .ok_or("early binary has no executable path")?;
            if !paths.insert(path.to_owned()) {
                return Err("Nextest repeated an early executable".into());
            }
        }
        for (id, binary) in binaries {
            if dispatched.insert(id, binary).is_some() {
                return Err("Nextest repeated an early binary ID".into());
            }
        }
        let (batch_status, batch_tests) = pass(
            record,
            store,
            filter_args,
            &phase,
            metadata,
            &path.join("early.json"),
            Some("4"),
        )?;
        status = status.and(batch_status);
        tests.extend(batch_tests);
    }
    let report = (!dispatched.is_empty()).then_some((status, tests));
    Ok((dispatched, report))
}

pub(crate) fn run(
    record: &mut CheckRecord,
    store: &Path,
    selection: &Selection,
    cpu_cases: &[device_tests::TestCase],
    inventory: &device_tests::Inventory,
) -> TaskResult {
    let scratch = Scratch::new(store)?;
    let path = &scratch.0;
    let metadata = path.join("cargo.json");
    let full = path.join("full.json");
    let rest = path.join("remaining.json");
    let messages = path.join("live.jsonl");
    let begin = now();
    let host = format!("{}-apple-darwin", std::env::consts::ARCH);
    let status = crate::cargo_command()
        .args([
            "metadata",
            "--locked",
            "--offline",
            "--all-features",
            "--format-version",
            "1",
            "--filter-platform",
            &host,
        ])
        .stdout(File::create(&metadata)?)
        .status()?;
    if !status.success() {
        return Err("Cargo metadata for the workspace build failed".into());
    }
    let eligible = early_packages(&read_json(&metadata)?, selection, cpu_cases);
    let cpu = crate::scoped::cpu_build(inventory)?;
    let child = CargoChild(
        metadata_command(&metadata, &messages, &cpu.args, false)?
            .stdout(File::create(&full)?)
            .spawn()?,
    );
    // The Cargo stream goes to a private file, and Nextest tees diagnostics to stderr.
    let mut build = Build {
        child,
        messages: &messages,
        targets: &cpu.args,
        begin,
    };
    let filter_args = if cpu_cases.is_empty() {
        vec!["-E".to_owned(), "none()".to_owned()]
    } else {
        device_tests::nextest_filter_args(cpu_cases)
    };
    let mut early = Binaries::new();
    let result = run_early_batches(
        &mut build,
        record,
        store,
        &metadata,
        &eligible,
        &filter_args,
    )
    .map(|(dispatched, batch)| {
        early = dispatched;
        batch
    });
    // Borrow one record for each callback only while that callback runs.
    let record = std::cell::RefCell::new(record);
    joined_first_pass(
        || result,
        || {
            build.finish()?;
            if let Some(release) = record.borrow_mut().test_build_release.take() {
                let _ = release.send(());
            }
            Ok(())
        },
        || {
            crate::harness::verify_scoped(
                inventory,
                "workspace",
                &reuse_args(&metadata, &full)?,
                cpu.listed.as_ref(),
            )?;
            let mut document = read_json(&full)?;
            let binaries = test_binaries(&mut document)?;
            for (id, dispatched) in early {
                if binaries.remove(&id).as_ref() != Some(&dispatched) {
                    return Err(format!(
                        "early binary {id} differs from the completed Cargo inventory"
                    )
                    .into());
                }
            }
            fs::write(&rest, serde_json::to_vec(&document)?)?;
            pass(
                &record.borrow(),
                store,
                &filter_args,
                "first-remaining",
                &metadata,
                &rest,
                None,
            )
        },
        |status, tests| {
            let begin = now();
            let result = record.borrow_mut().finish_nextest(
                store,
                false,
                &reuse_args(&metadata, &full)?,
                status,
                tests,
            );
            interval("workspace-verdict-and-retries", begin, now())?;
            result
        },
    )
}

#[cfg(test)]
mod tests;
