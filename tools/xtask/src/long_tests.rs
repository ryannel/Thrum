//! `./dev long-tests`: the ignored long tests and the device tests behind a Cargo feature, from
//! `.config/long-tests.txt`. Everything is built first; each binary or line that uses a device then
//! takes the GPU for its own run and gives it back.

use std::{collections::BTreeSet, error::Error, io::Write, path::Path, process::Command};

use crate::{
    NEXTEST_STORE,
    check::require_nextest,
    device_tests::{self, CaseOutcome, EXIT_UNJUDGED, Inventory, TestCase},
    gpu_slot, load_verdict,
    nextest::{self, PoolWidth},
    selection::TestTarget,
    slow_tests::Judged,
};

const LIST: &str = ".config/long-tests.txt";

/// One test binary of the list, or one module of it: `<package> <test binary>[::<module>] release|debug`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LongTestBinary {
    package: String,
    binary: String,
    release: bool,
}

impl LongTestBinary {
    fn label(&self) -> String {
        format!("{} {}", self.package, self.binary)
    }

    /// Its configuration in the device-test list.
    fn variant(&self) -> String {
        let build = if self.release { "release" } else { "debug" };
        format!("long:{}:{}:{build}", self.package, self.binary)
    }

    /// The test binary, and the module of it this line runs. No module means the whole binary.
    fn target(&self) -> (&str, Option<&str>) {
        self.binary
            .split_once("::")
            .map_or((&self.binary, None), |(binary, module)| {
                (binary, Some(module))
            })
    }

    /// What follows `--`: the ignored tests of the binary, or of its one module.
    fn case_args(&self) -> Vec<String> {
        let module = self.target().1.map(|module| format!("{module}::"));
        ["--ignored".to_owned()].into_iter().chain(module).collect()
    }

    fn command(&self) -> Command {
        let mut command = crate::cargo_command();
        command.args(["test", "--locked", "--offline"]);
        if self.release {
            command.arg("--release");
        }
        command.args(["-p", &self.package, "--test", self.target().0]);
        PoolWidth::Machine.apply(&mut command);
        command
            .env_remove("THRUM_FORBID_GPU")
            .env("THRUM_REQUIRE_GPU", "1")
            // Release keeps overflow checks; debug assertions stay off, as the flythroughs
            // choose their length by them.
            .env("CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS", "true");
        command
    }
}

/// One feature line of the list: `<package> features=<feature>[,...] [cpu-later] [<test binary>...]`.
/// With no binary named it covers every test binary of the package; `lib` names the library's tests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FeatureTests {
    pub(crate) package: String,
    pub(crate) features: Vec<String>,
    binaries: Vec<String>,
    /// `./dev check` does not build this line, which has no CPU case of its own today.
    /// `./dev check-all` does, and runs any that appear.
    pub(crate) cpu_later: bool,
}

impl FeatureTests {
    /// Its configuration in the device-test list.
    pub(crate) fn variant(&self) -> String {
        format!("feature:{}:{}", self.package, self.features.join(","))
    }

    /// Its features as a command that builds several packages names them.
    pub(crate) fn named_features(&self) -> impl Iterator<Item = String> {
        self.features.iter().map(|feature| {
            if feature.contains('/') {
                feature.clone()
            } else {
                format!("{}/{feature}", self.package)
            }
        })
    }

    pub(crate) fn package_args(&self) -> Vec<String> {
        vec![
            "-p".into(),
            self.package.clone(),
            "--features".into(),
            self.features.join(","),
        ]
    }

    pub(crate) fn covers(&self, target: &TestTarget) -> bool {
        self.binaries.is_empty()
            || self
                .binaries
                .iter()
                .any(|binary| match target.kind.as_str() {
                    "lib" => binary == "lib",
                    "test" => *binary == target.name,
                    _ => false,
                })
    }

    fn device_args(&self, cases: &[TestCase]) -> Vec<String> {
        let mut args = self.package_args();
        if self.binaries.is_empty() {
            args.push("--tests".into());
        }
        for binary in &self.binaries {
            if binary == "lib" {
                args.push("--lib".into());
            } else {
                args.extend(["--test".into(), binary.clone()]);
            }
        }
        args.extend(["--ignore-default-filter", "--no-tests=fail"].map(Into::into));
        args.extend(device_tests::nextest_filter_args(cases));
        args
    }
}

pub(crate) struct MainTierList {
    long: Vec<LongTestBinary>,
    pub(crate) features: Vec<FeatureTests>,
}

impl MainTierList {
    pub(crate) fn read(root: &Path) -> Result<Self, Box<dyn Error>> {
        Ok(Self::parse(&std::fs::read_to_string(root.join(LIST))?)?)
    }

    fn parse(text: &str) -> Result<Self, String> {
        let mut list = Self {
            long: Vec::new(),
            features: Vec::new(),
        };
        for (index, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or_default();
            let fields: Vec<&str> = line.split_whitespace().collect();
            match fields.as_slice() {
                [] => {}
                [package, features, rest @ ..] if features.starts_with("features=") => {
                    list.features.push(FeatureTests {
                        package: (*package).into(),
                        features: features["features=".len()..]
                            .split(',')
                            .map(Into::into)
                            .collect(),
                        binaries: rest
                            .iter()
                            .filter(|word| **word != "cpu-later")
                            .map(|&binary| binary.into())
                            .collect(),
                        cpu_later: rest.contains(&"cpu-later"),
                    });
                }
                [package, binary, build @ ("release" | "debug")] => {
                    list.long.push(LongTestBinary {
                        package: (*package).into(),
                        binary: (*binary).into(),
                        release: *build == "release",
                    });
                }
                _ => {
                    return Err(format!(
                        "{LIST}:{}: expected `<package> <test binary>[::<module>] release|debug` or \
                         `<package> features=<feature>[,...] [cpu-later] [<test binary>...]`",
                        index + 1
                    ));
                }
            }
        }
        Ok(list)
    }

    /// Keeps the entries `only` names, as an earlier run names those it did not pass. A name the
    /// list no longer has keeps every entry, for nothing says where its tests went.
    fn narrow(&mut self, only: &[String]) {
        let named = |name: &String| {
            self.long.iter().any(|entry| entry.label() == *name)
                || self.features.iter().any(|entry| entry.variant() == *name)
        };
        if !only.is_empty() && only.iter().all(named) {
            self.long.retain(|entry| only.contains(&entry.label()));
            self.features
                .retain(|entry| only.contains(&entry.variant()));
        }
    }
}

/// The entries of a run that did not pass.
#[derive(Default)]
struct Outcome {
    failed: BTreeSet<String>,
    /// Never ran because the GPU stayed in use, or stopped twice on a busy Mac.
    unjudged: BTreeSet<String>,
    gpu_busy: bool,
}

impl Outcome {
    /// The GPU for `entry`, or `None` with the entry unjudged. Once a wait has run out, no later
    /// entry waits again.
    fn gpu<Slot>(
        &mut self,
        entry: &str,
        take: impl FnOnce(&str) -> Result<Result<Slot, u8>, Box<dyn Error>>,
    ) -> Result<Option<Slot>, Box<dyn Error>> {
        if !self.gpu_busy
            && let Ok(slot) = take(entry)?
        {
            return Ok(Some(slot));
        }
        self.gpu_busy = true;
        self.unjudged.insert(entry.to_owned());
        Ok(None)
    }

    fn judged(self) -> Judged {
        let code = if !self.failed.is_empty() {
            1
        } else if !self.unjudged.is_empty() {
            EXIT_UNJUDGED
        } else {
            0
        };
        Judged {
            code,
            not_passed: self.failed.union(&self.unjudged).cloned().collect(),
        }
    }
}

/// Runs the list, or the entries `only` names. A GPU is required. A feature-line case its time
/// limit stopped runs once more, alone, after every line; the ignored long tests have no limit.
pub(crate) fn run(root: &Path, only: &[String]) -> Result<Judged, Box<dyn Error>> {
    require_nextest()?;
    let mut list = MainTierList::read(root)?;
    list.narrow(only);
    let inventory = Inventory::read(root)?;
    if let Some(code) =
        device_tests::unavailable_device_exit("long-tests", device_tests::check_device_available())
    {
        return Ok(Judged::unjudged(code));
    }
    let lines: Vec<(&FeatureTests, Vec<TestCase>)> = list
        .features
        .iter()
        .map(|line| (line, inventory.device_cases(&line.variant(), None)))
        .filter(|(_, cases)| !cases.is_empty())
        .collect();
    let mut outcome = Outcome {
        failed: build(&list, &lines)?,
        ..Outcome::default()
    };
    for entry in &list.long {
        if outcome.failed.contains(&entry.label()) {
            continue;
        }
        let slot = if inventory.device_cases(&entry.variant(), None).is_empty() {
            None
        } else {
            let Some(slot) = outcome.gpu(&entry.label(), gpu_slot::take)? else {
                continue;
            };
            Some(slot)
        };
        let status = entry.command().arg("--").args(entry.case_args()).status()?;
        drop(slot);
        if !status.success() {
            outcome.failed.insert(entry.label());
        }
    }
    let mut stopped = Vec::new();
    let store = root.join(NEXTEST_STORE);
    for (index, (line, cases)) in lines.iter().enumerate() {
        if outcome.failed.contains(&line.variant()) {
            continue;
        }
        let Some(_slot) = outcome.gpu(&line.variant(), gpu_slot::take)? else {
            continue;
        };
        let args = line.device_args(cases);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        match nextest::run(&store, "main-tier", &args, PoolWidth::Machine, &[]) {
            Ok((ran, xml)) => match feature_line(index, ran.is_ok(), &xml, cases) {
                Ok(cases) => stopped.extend(cases),
                Err(why) => {
                    writeln!(std::io::stderr().lock(), "{}: {why}", line.variant())?;
                    outcome.failed.insert(line.variant());
                }
            },
            Err(error) => {
                writeln!(std::io::stderr().lock(), "{}: {error}", line.variant())?;
                outcome.failed.insert(line.variant());
            }
        }
    }
    let retried = retry(&store, &lines, stopped)?;
    let mut out = std::io::stdout().lock();
    for text in load_verdict::lines("long-tests", &retried) {
        writeln!(out, "{text}")?;
    }
    for case in &retried {
        match case.verdict() {
            load_verdict::Verdict::Pass => {}
            verdict => {
                let line = lines[case.stopped.run].0.variant();
                if verdict == load_verdict::Verdict::Fail {
                    outcome.failed.insert(line);
                } else {
                    outcome.unjudged.insert(line);
                }
            }
        }
    }
    let judged = outcome.judged();
    if judged.code == 0 {
        writeln!(
            out,
            "long-tests: {} binaries and {} feature lines passed",
            list.long.len(),
            lines.len()
        )?;
    } else {
        writeln!(
            out,
            "long-tests did not pass: {}",
            judged.not_passed.join(", ")
        )?;
    }
    Ok(judged)
}

/// Builds every binary the run needs before it asks for the GPU. Returns the entries that did not.
fn build(
    list: &MainTierList,
    lines: &[(&FeatureTests, Vec<TestCase>)],
) -> Result<BTreeSet<String>, Box<dyn Error>> {
    let mut failed = BTreeSet::new();
    for entry in &list.long {
        if !entry.command().arg("--no-run").status()?.success() {
            failed.insert(entry.label());
        }
    }
    for (line, cases) in lines {
        let args = line.device_args(cases);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        if nextest::build(&args).is_err() {
            failed.insert(line.variant());
        }
    }
    Ok(failed)
}

/// Each stopped feature-line case once more, alone, under the `main-tier` profile's own limit.
fn retry(
    store: &Path,
    lines: &[(&FeatureTests, Vec<TestCase>)],
    stopped: Vec<load_verdict::Stopped>,
) -> Result<Vec<load_verdict::Retried>, Box<dyn Error>> {
    if stopped.is_empty() {
        return Ok(Vec::new());
    }
    let Ok(_slot) = gpu_slot::take("the stopped long-test cases")? else {
        // Left as stopped once: no result alone, so each fails and is named.
        return Ok(stopped
            .into_iter()
            .map(|stopped| load_verdict::Retried {
                stopped,
                alone: None,
                limit: MAIN_TIER_LIMIT,
                load: None,
            })
            .collect());
    };
    let mut rerun = load_verdict::NextestRerun {
        junit: store.join("main-tier").join("junit.xml"),
        command: |case: &load_verdict::Stopped| {
            let (line, cases) = &lines[case.run];
            let args = line.device_args(cases);
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let filter = load_verdict::exact_filter(&case.name);
            Ok(nextest::command(
                "main-tier",
                &nextest::serial_args(&args, &filter),
                PoolWidth::Machine,
            ))
        },
    };
    load_verdict::retry_stopped(
        stopped,
        MAIN_TIER_LIMIT,
        &mut rerun,
        &mut load_verdict::MacProbe::new(),
    )
}

/// The `main-tier` profile's limit in `.config/nextest.toml`.
const MAIN_TIER_LIMIT: f64 = 120.0;

/// One feature line's first run: the cases its time limit stopped, or why the line failed.
fn feature_line(
    run: usize,
    ran: bool,
    xml: &str,
    expected: &[TestCase],
) -> Result<Vec<load_verdict::Stopped>, String> {
    let result = device_tests::reconcile_junit("feature", expected, xml);
    let only_stops = result.failed + result.missing + result.skipped == 0
        && result.unexpected.is_empty()
        && (ran || result.timed_out > 0);
    if !only_stops {
        return Err(format!(
            "{} failed, {} missing, {} skipped, {} stopped, unexpected {:?}",
            result.failed, result.missing, result.skipped, result.timed_out, result.unexpected
        ));
    }
    Ok(result
        .verdicts
        .into_iter()
        .filter(|case| case.outcome == CaseOutcome::Timeout)
        .map(|case| load_verdict::Stopped {
            name: case.case.full_name(),
            first: case.seconds.unwrap_or(f64::NAN),
            run,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load_verdict::fixture::{Ended, junit};

    const TEXT: &str = "# words\nsea it release # why\nmodel it::blend debug\n\n\
                        render features=counters cpu-later\ngame features=draw,render/x lib rays\n";

    #[test]
    fn the_list_names_long_binaries_and_feature_lines() {
        let mut list = MainTierList::parse(TEXT).unwrap();
        assert_eq!(list.long[0].variant(), "long:sea:it:release");
        assert_eq!(list.long[0].case_args(), ["--ignored"]);
        assert_eq!(list.long[1].label(), "model it::blend");
        assert_eq!(list.long[1].variant(), "long:model:it::blend:debug");
        assert_eq!(list.long[1].target(), ("it", Some("blend")));
        assert_eq!(list.long[1].case_args(), ["--ignored", "blend::"]);
        assert!(!list.long[1].release);
        assert_eq!(list.features[0].variant(), "feature:render:counters");
        assert!(list.features[0].cpu_later && !list.features[1].cpu_later);
        let target = |kind: &str, name: &str| TestTarget {
            id: String::new(),
            kind: kind.into(),
            name: name.into(),
            source: String::new(),
            required_features: Vec::new(),
        };
        assert!(list.features[0].covers(&target("test", "anything")));
        for (kind, name, covered) in [
            ("lib", "game", true),
            ("test", "rays", true),
            ("bin", "rays", false),
        ] {
            assert_eq!(list.features[1].covers(&target(kind, name)), covered);
        }
        list.narrow(&[
            "model it::blend".into(),
            "feature:game:draw,render/x".into(),
        ]);
        assert_eq!((list.long.len(), list.features.len()), (1, 1));
        // A repeat of an entry that left the list repeats everything, never nothing.
        list.narrow(&["model blend".into(), "sea gone".into()]);
        assert_eq!((list.long.len(), list.features.len()), (1, 1));
        assert!(MainTierList::parse("sea it\n").is_err());
    }

    #[test]
    fn entries_the_gpu_never_reached_are_run_again_with_those_that_failed() {
        let mut outcome = Outcome::default();
        outcome.failed.insert("sea it".into());
        let free = |_: &str| Ok(Ok(()));
        assert_eq!(outcome.gpu("model blend", free).unwrap(), Some(()));
        assert_eq!(outcome.gpu::<()>("field", |_| Ok(Err(75))).unwrap(), None);
        // The wait is not repeated for each entry after it.
        let again = |_: &str| -> Result<Result<(), u8>, Box<dyn Error>> { panic!("waited again") };
        assert_eq!(outcome.gpu("feature:game:draw", again).unwrap(), None);
        let judged = outcome.judged();
        assert_eq!(judged.code, 1);
        assert_eq!(judged.not_passed, ["feature:game:draw", "field", "sea it"]);

        let unjudged = Outcome {
            unjudged: BTreeSet::from(["field".to_owned()]),
            ..Outcome::default()
        };
        assert_eq!(unjudged.judged().code, EXIT_UNJUDGED);
        assert_eq!(Outcome::default().judged(), Judged::passed());
    }

    #[test]
    fn a_feature_line_passes_stops_or_fails() {
        let expected = ["slow", "fast"].map(|name| TestCase {
            binary: "p::it".into(),
            name: name.into(),
        });
        let line = |ran, cases: &[(&str, &str, f64, Ended)]| {
            feature_line(3, ran, &junit(cases), &expected).map(|stopped| {
                stopped
                    .into_iter()
                    .map(|case| (case.name, case.run))
                    .collect::<Vec<_>>()
            })
        };
        let fast = ("p::it", "fast", 1.0, Ended::Pass);
        let passed = ("p::it", "slow", 1.0, Ended::Pass);
        let stopped = ("p::it", "slow", 120.0, Ended::Stopped);
        let wrong = ("p::it", "slow", 1.0, Ended::Assertion);
        assert_eq!(line(true, &[passed, fast]).unwrap(), []);
        assert_eq!(
            line(false, &[stopped, fast]).unwrap(),
            [("p::it slow".to_owned(), 3)]
        );
        assert!(line(false, &[wrong, fast]).is_err());
        assert!(line(true, &[fast]).unwrap_err().contains("1 missing"));
        assert!(line(false, &[passed, fast]).is_err());
    }
}
