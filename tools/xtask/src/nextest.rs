//! Runs cargo-nextest and reads its JUnit report, for the check, the quick loop and the device tier.

use std::{error::Error, io, path::Path, process::Command, time::Duration};

use crate::{NEXTEST_STORE, TaskResult};

/// Rayon's default pool width for a test process. `./dev check` and `./dev quick` run every test
/// one thread wide, so a loaded Mac does not stall a pool's joins on workers it has not scheduled;
/// a test that proves a many-thread route asks for its width itself. The other test commands keep
/// the machine's width, so the default pool is still exercised.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PoolWidth {
    One,
    Machine,
}

pub(crate) const POOL_WIDTH_VARIABLE: &str = "RAYON_NUM_THREADS";

impl PoolWidth {
    pub(crate) fn apply(self, command: &mut Command) {
        match self {
            Self::One => command.env(POOL_WIDTH_VARIABLE, "1"),
            Self::Machine => command.env_remove(POOL_WIDTH_VARIABLE),
        };
    }
}

/// One test's result from cargo-nextest's JUnit report.
pub(crate) struct TestTime {
    /// `<package>::<binary> <test>`, as cargo-nextest names it.
    pub(crate) name: String,
    pub(crate) seconds: f64,
    pub(crate) timed_out: bool,
    /// Failed in any way, a stop by the limit included.
    pub(crate) failed: bool,
}

/// The value of `attribute="..."` in one XML start tag, unescaped.
fn xml_attribute(tag: &str, attribute: &str) -> Option<String> {
    let start = tag.find(&format!(" {attribute}=\""))? + attribute.len() + 3;
    let value = &tag[start..start + tag[start..].find('"')?];
    let mut text = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(at) = rest.find('&') {
        text.push_str(&rest[..at]);
        rest = &rest[at..];
        let entity = [
            ("&lt;", '<'),
            ("&gt;", '>'),
            ("&quot;", '"'),
            ("&apos;", '\''),
            ("&amp;", '&'),
        ]
        .into_iter()
        .find(|(entity, _)| rest.starts_with(entity));
        let (skip, character) = entity.map_or((1, '&'), |(entity, c)| (entity.len(), c));
        text.push(character);
        rest = &rest[skip..];
    }
    text.push_str(rest);
    Some(text)
}

/// Every test case of a cargo-nextest JUnit report. A case whose failure says it timed out was
/// stopped by the slow-test limit of `.config/nextest.toml`.
pub(crate) fn junit_times(xml: &str) -> Vec<TestTime> {
    cases(xml).map(|(time, _)| time).collect()
}

/// Every test case of a cargo-nextest JUnit report together with whether its body reported a
/// `thrum-gpu-skip:` marker (or a JUnit `<skipped` element).
pub(crate) fn junit_cases_with_skip(xml: &str) -> Vec<(TestTime, bool)> {
    cases(xml)
        .map(|(time, body)| {
            let gpu_skipped = body.contains("thrum-gpu-skip:") || body.contains("<skipped");
            (time, gpu_skipped)
        })
        .collect()
}

fn cases(xml: &str) -> impl Iterator<Item = (TestTime, &str)> {
    xml.split("<testcase ").skip(1).filter_map(|case| {
        // The leading space lets the first attribute match like the others.
        let tag = format!(" {}", &case[..case.find('>').unwrap_or(case.len())]);
        let body = &case[..case.find("</testcase>").unwrap_or(case.len())];
        let (Some(name), Some(class)) = (
            xml_attribute(&tag, "name"),
            xml_attribute(&tag, "classname"),
        ) else {
            return None;
        };
        // A setup script is reported as a JUnit case. Nextest itself handles its exit status.
        if class.starts_with("@setup-script:") {
            return None;
        }
        Some((
            TestTime {
                name: format!("{class} {name}"),
                seconds: xml_attribute(&tag, "time")
                    .and_then(|time| time.parse().ok())
                    .unwrap_or(f64::NAN),
                // Nextest can put a panic message before the type when the
                // timeout kills a child while the test waits for its reply.
                timed_out: body
                    .split_once("<failure")
                    .and_then(|(_, attrs)| attrs.split_once('>'))
                    .and_then(|(tag, _)| xml_attribute(tag, "type"))
                    .as_deref()
                    == Some("test timeout"),
                failed: body.contains("<failure")
                    || body.contains("<error")
                    || body.contains("<skipped"),
            },
            body,
        ))
    })
}

/// Above this a CPU test is reported as slow. `.config/nextest.toml` stops it at three times this, which
/// a busy Mac needs.
pub(crate) const SLOW_TEST_SECONDS: f64 = Duration::from_secs(10).as_secs_f64();

/// The limit of a stopped CPU test's second run, alone: the `workspace-rerun` profile's.
pub(crate) const RERUN_SECONDS: f64 = Duration::from_secs(30).as_secs_f64();
pub(crate) const RERUN_PROFILE: &str = "workspace-rerun";

/// `args` without any `-E <filter>`, for a second run that selects its own tests.
fn strip_filters<'a>(args: &[&'a str]) -> Vec<&'a str> {
    let mut kept = Vec::new();
    let mut rest = args.iter();
    while let Some(&arg) = rest.next() {
        if arg == "-E" {
            rest.next();
        } else if arg != "--no-tests=pass" {
            kept.push(arg);
        }
    }
    kept
}

pub(crate) fn serial_args<'a>(args: &[&'a str], filter: &'a str) -> Vec<&'a str> {
    let mut serial = strip_filters(args);
    serial.extend_from_slice(&["-E", filter, "--test-threads", "1"]);
    serial
}

/// A run's outcome and its JUnit report.
pub(crate) type NextestResult = Result<(TaskResult, String), Box<dyn Error>>;

/// Builds test binaries for `./dev gpu-tests` without running tests, so build time is measured
/// apart from the device tests, and the GPU lock is not held while compiling.
pub(crate) fn build(args: &[&str]) -> TaskResult {
    let mut full = vec!["nextest", "run", "--locked", "--offline", "--no-run"];
    full.extend_from_slice(args);
    let status = crate::lane::status(crate::cargo_command().args(&full))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("cargo nextest --no-run exited with {status}").into())
    }
}

pub(crate) fn command(profile: &str, args: &[&str], width: PoolWidth) -> Command {
    let mut command = crate::cargo_command();
    command
        .args(["nextest", "run", "--locked", "--offline"])
        .args(["--profile", profile, "--retries", "0", "--no-fail-fast"])
        .args(args);
    // The device tiers need a GPU; every other run refuses one.
    if matches!(profile, "gpu-tests" | "main-tier" | "long-tests") {
        command
            .env_remove("THRUM_FORBID_GPU")
            .env("THRUM_REQUIRE_GPU", "1");
        // scripts/shader_cache.sh starts each test through it.
        if let Ok(xtask) = std::env::current_exe() {
            command.env("THRUM_XTASK", xtask);
        }
        PoolWidth::Machine.apply(&mut command);
    } else {
        command
            .env_remove("THRUM_REQUIRE_GPU")
            .env("THRUM_FORBID_GPU", "1");
        width.apply(&mut command);
    }
    command
}

/// Runs nextest and reads its profile's JUnit report. Only exit 100 (failed tests) lets the
/// caller read the report for a second run. A build, configuration or runner error is returned.
pub(crate) fn run(
    store: &Path,
    profile: &str,
    args: &[&str],
    width: PoolWidth,
    env: &[(&str, &str)],
) -> NextestResult {
    let junit = store.join(profile).join("junit.xml");
    // A report left by an earlier run must not be read as this one's.
    match std::fs::remove_file(&junit) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    let mut command = command(profile, args, width);
    command.envs(env.iter().copied());
    let status = command.status()?;
    let ran = if status.success() {
        Ok(())
    } else if status.code() == Some(100) {
        Err("a test failed; its output is above".into())
    } else {
        return Err(format!("cargo nextest run failed ({status})").into());
    };
    if status.success() && !junit.exists() && args.contains(&"--no-tests=pass") {
        return Ok((ran, String::new()));
    }
    let xml = std::fs::read_to_string(&junit).map_err(|error| {
        format!(
            "cargo-nextest wrote no readable JUnit report at {} ({error}); \
             .config/nextest.toml's [store] dir must be {NEXTEST_STORE}",
            junit.display()
        )
    })?;
    Ok((ran, xml))
}
