//! `./dev long-tests [<package>...]`: the ignored long tests and the device tests behind a Cargo feature, from
//! `.config/long-tests.txt`. Everything is built first. Each build's cases then run side by side, each in
//! a process of its own, while the run holds the GPU.

use std::{collections::BTreeSet, error::Error, io::Write, path::Path};

use crate::{
    NEXTEST_STORE,
    check::require_nextest,
    cpu_tests,
    device_tests::{self, EXIT_UNJUDGED, Inventory, TestCase},
    gpu_slot,
    lane::Builds,
    load_verdict,
    nextest::{self, PoolWidth, TestTime},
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

    /// The test binary, and the module of it this line runs. No module means the whole binary.
    fn target(&self) -> (&str, Option<&str>) {
        self.binary
            .split_once("::")
            .map_or((&self.binary, None), |(binary, module)| {
                (binary, Some(module))
            })
    }

    /// The cargo-nextest filter of the line's tests.
    fn filter(&self) -> String {
        let (binary, module) = self.target();
        let binary = format!("binary_id(={}::{binary})", self.package);
        module.map_or(binary.clone(), |module| {
            format!("({binary} & test(/^{module}::/))")
        })
    }

    /// Whether the test `name`, as cargo-nextest names it, is one of the line's.
    fn holds(&self, name: &str) -> bool {
        let (binary, module) = self.target();
        name.strip_prefix(&format!("{}::{binary} ", self.package))
            .is_some_and(|test| {
                module.is_none_or(|module| test.starts_with(&format!("{module}::")))
            })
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

    /// The packages of the list among `changed`, or all of them where it is not known what changed.
    fn packages(&self, changed: Option<&BTreeSet<String>>) -> BTreeSet<&str> {
        let long = self.long.iter().map(|entry| &entry.package);
        let packages = long.chain(self.features.iter().map(|entry| &entry.package));
        let kept = packages.filter(|name| changed.is_none_or(|changed| changed.contains(*name)));
        kept.map(String::as_str).collect()
    }

    /// The lines of these packages, or why there is one with none.
    fn lines_of(&self, packages: &[String]) -> Result<Vec<String>, String> {
        let known = self.packages(None);
        if let Some(name) = packages.iter().find(|name| !known.contains(name.as_str())) {
            let known: Vec<&str> = known.into_iter().collect();
            return Err(format!(
                "{name} has no line in {LIST}; those that have are {}",
                known.join(", ")
            ));
        }
        let long = self
            .long
            .iter()
            .filter(|entry| packages.contains(&entry.package));
        let features = self
            .features
            .iter()
            .filter(|entry| packages.contains(&entry.package));
        Ok(long
            .map(LongTestBinary::label)
            .chain(features.map(FeatureTests::variant))
            .collect())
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

/// The profile of `.config/nextest.toml` that runs the ignored long tests.
const LONG_PROFILE: &str = "long-tests";
/// The profile that runs the feature lines' device cases, and its limit on one.
const FEATURE_PROFILE: &str = "main-tier";
const FEATURE_LIMIT: f64 = 120.0;

/// A line of the list, as the run of its build answers for it.
enum Entry<'a> {
    Long(&'a LongTestBinary),
    Feature(&'a FeatureTests, Vec<TestCase>),
}

impl Entry<'_> {
    fn label(&self) -> String {
        match self {
            Self::Long(entry) => entry.label(),
            Self::Feature(line, _) => line.variant(),
        }
    }

    /// The cases that the limit stopped among the line's own in a report, or why the line failed. A
    /// long test the hang guard stopped has failed.
    fn judge(&self, report: &[(TestTime, bool)]) -> Result<Vec<(String, f64)>, String> {
        let own: Vec<_> = report
            .iter()
            .filter(|(case, _)| match self {
                Self::Long(entry) => entry.holds(&case.name),
                Self::Feature(_, expected) => {
                    expected.iter().any(|known| known.full_name() == case.name)
                }
            })
            .collect();
        let missing = match self {
            Self::Long(_) => usize::from(own.is_empty()),
            Self::Feature(_, expected) => expected.len() - own.len(),
        };
        let stopped = |case: &TestTime| case.timed_out && matches!(self, Self::Feature(..));
        let failed: Vec<&str> = own
            .iter()
            .filter(|(case, skipped)| (case.failed || *skipped) && !stopped(case))
            .map(|(case, _)| case.name.as_str())
            .collect();
        if failed.is_empty() && missing == 0 {
            let stopped = own.iter().filter(|(case, _)| stopped(case));
            return Ok(stopped
                .map(|(case, _)| (case.name.clone(), case.seconds))
                .collect());
        }
        Err(format!(
            "{missing} did not run, {} failed: {}",
            failed.len(),
            failed.join(", ")
        ))
    }
}

/// The lines one build serves, run together by one cargo-nextest that holds the GPU once.
struct Batch<'a> {
    profile: &'static str,
    /// The build folder under `target/lanes`; without one it builds in `target` itself.
    folder: Option<&'static str>,
    args: Vec<String>,
    entries: Vec<Entry<'a>>,
}

impl<'a> Batch<'a> {
    /// The ignored tests of `entries`, all built one way.
    fn long(entries: Vec<&'a LongTestBinary>, release: bool) -> Result<Self, Box<dyn Error>> {
        let packages = entries.iter().map(|entry| entry.package.clone()).collect();
        let mut args = cpu_tests::package_selection(&packages)?;
        // Built as the profile says, `release` keeps overflow checks and no debug assertions, as the
        // flights choose their length by them.
        let build = if release { LONG_PROFILE } else { "test" };
        args.extend(["--cargo-profile".into(), build.into()]);
        let binaries: BTreeSet<&str> = entries.iter().map(|entry| entry.target().0).collect();
        args.extend(
            binaries
                .into_iter()
                .flat_map(|binary| ["--test".into(), binary.into()]),
        );
        args.extend(["--run-ignored", "only", "--no-tests=fail"].map(Into::into));
        args.extend(
            entries
                .iter()
                .flat_map(|entry| ["-E".into(), entry.filter()]),
        );
        Ok(Self {
            profile: LONG_PROFILE,
            folder: None,
            args,
            entries: entries.into_iter().map(Entry::Long).collect(),
        })
    }

    /// The device cases of `lines`, from one build with all their features on.
    fn features(lines: Vec<(&'a FeatureTests, Vec<TestCase>)>) -> Self {
        let mut args: Vec<String> = lines
            .iter()
            .flat_map(|(line, _)| ["-p".into(), line.package.clone()])
            .collect();
        let features: Vec<String> = lines
            .iter()
            .flat_map(|(line, _)| line.named_features())
            .collect();
        args.extend(["--features".into(), features.join(",")]);
        args.extend(["--tests", "--ignore-default-filter", "--no-tests=fail"].map(Into::into));
        for (_, cases) in &lines {
            args.extend(device_tests::nextest_filter_args(cases));
        }
        Self {
            profile: FEATURE_PROFILE,
            folder: Some(cpu_tests::FEATURES_FOLDER),
            args,
            entries: lines
                .into_iter()
                .map(|(line, cases)| Entry::Feature(line, cases))
                .collect(),
        }
    }

    /// Runs `work` with the batch's arguments, where its build goes.
    fn with<T>(
        &self,
        work: impl FnOnce(&[&str]) -> Result<T, Box<dyn Error>>,
    ) -> Result<T, Box<dyn Error>> {
        let _builds = Builds::here(self.folder, None)?;
        work(&self.args.iter().map(String::as_str).collect::<Vec<_>>())
    }

    fn labels(&self) -> impl Iterator<Item = String> {
        self.entries.iter().map(Entry::label)
    }
}

/// The lines of a run that did not pass.
#[derive(Default)]
struct Outcome {
    failed: BTreeSet<String>,
    /// Never ran because the GPU stayed in use, or stopped twice on a busy Mac.
    unjudged: BTreeSet<String>,
}

impl Outcome {
    /// Takes one batch's report. Returns the cases its limit stopped, which run once more.
    fn read(
        &mut self,
        run: usize,
        batch: &Batch<'_>,
        ran: bool,
        xml: &str,
    ) -> Vec<load_verdict::Stopped> {
        let report = nextest::junit_cases_with_skip(xml);
        let mut stopped = Vec::new();
        let mut explained = false;
        for entry in &batch.entries {
            match entry.judge(&report) {
                Ok(cases) => stopped.extend(
                    cases
                        .into_iter()
                        .map(|(name, first)| load_verdict::Stopped { name, first, run }),
                ),
                Err(why) => {
                    drop(writeln!(
                        std::io::stderr().lock(),
                        "{}: {why}",
                        entry.label()
                    ));
                    explained = true;
                    self.failed.insert(entry.label());
                }
            }
        }
        if !ran && !explained && stopped.is_empty() {
            self.failed.extend(batch.labels());
        }
        stopped
    }

    fn settle(&mut self, batches: &[Batch<'_>], retried: &[load_verdict::Retried]) {
        for case in retried {
            let lines = batches[case.stopped.run].entries.iter().filter(|entry| {
                matches!(entry, Entry::Feature(_, expected)
                    if expected.iter().any(|known| known.full_name() == case.stopped.name))
            });
            match case.verdict() {
                load_verdict::Verdict::Pass => {}
                load_verdict::Verdict::Fail => self.failed.extend(lines.map(Entry::label)),
                load_verdict::Verdict::Unjudged => self.unjudged.extend(lines.map(Entry::label)),
            }
        }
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

/// `./dev long-tests [<package>...]`: the whole list, or the lines of these packages.
pub(crate) fn command(root: &Path, packages: &[String]) -> Result<u8, Box<dyn Error>> {
    let only = MainTierList::read(root)?.lines_of(packages)?;
    Ok(run(root, &only)?.code)
}

/// What a check that ran every CPU test of `changed` packages leaves to the long tests, which take
/// minutes to build and the GPU to run.
pub(crate) fn left_out(
    root: &Path,
    changed: Option<&BTreeSet<String>>,
) -> Result<Option<String>, Box<dyn Error>> {
    let list = MainTierList::read(root)?;
    let packages: Vec<&str> = list.packages(changed).into_iter().collect();
    Ok((!packages.is_empty()).then(|| {
        let names = packages.join(" ");
        let names = if changed.is_none() { "" } else { &names };
        format!("not run: the long tests of what changed. Run ./dev long-tests {names}")
            .trim_end()
            .to_owned()
    }))
}

/// Runs the list, or the lines `only` names. A GPU is required. A feature line's case that its time
/// limit stopped runs once more, alone, after every other.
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
    let mut batches = Vec::new();
    for release in [true, false] {
        let built_so = list.long.iter().filter(|entry| entry.release == release);
        let entries: Vec<_> = built_so.collect();
        if !entries.is_empty() {
            batches.push(Batch::long(entries, release)?);
        }
    }
    let lines: Vec<(&FeatureTests, Vec<TestCase>)> = list
        .features
        .iter()
        .map(|line| (line, inventory.device_cases(&line.variant(), None)))
        .filter(|(_, cases)| !cases.is_empty())
        .collect();
    if !lines.is_empty() {
        batches.push(Batch::features(lines));
    }

    let mut outcome = Outcome::default();
    let mut built = Vec::new();
    for batch in &batches {
        let result = batch.with(nextest::build);
        if let Err(error) = &result {
            writeln!(std::io::stderr().lock(), "{error}")?;
            outcome.failed.extend(batch.labels());
        }
        built.push(result.is_ok());
    }
    let store = root.join(NEXTEST_STORE);
    let mut stopped = Vec::new();
    let mut gpu_busy = false;
    for (index, batch) in batches
        .iter()
        .enumerate()
        .filter(|(index, _)| built[*index])
    {
        // Once a wait for the GPU has run out, no later batch waits again.
        let slot = if gpu_busy {
            None
        } else {
            gpu_slot::take("long-tests")?.ok()
        };
        let Some(_slot) = slot else {
            gpu_busy = true;
            outcome.unjudged.extend(batch.labels());
            continue;
        };
        match batch.with(|args| nextest::run(&store, batch.profile, args, PoolWidth::Machine, &[]))
        {
            Ok((ran, xml)) => stopped.extend(outcome.read(index, batch, ran.is_ok(), &xml)),
            Err(error) => {
                writeln!(std::io::stderr().lock(), "{error}")?;
                outcome.failed.extend(batch.labels());
            }
        }
    }
    let retried = retry(&store, &batches, stopped)?;
    let mut out = std::io::stdout().lock();
    for text in load_verdict::lines("long-tests", &retried) {
        writeln!(out, "{text}")?;
    }
    outcome.settle(&batches, &retried);
    let judged = outcome.judged();
    if judged.code == 0 {
        let lines: usize = batches.iter().map(|batch| batch.entries.len()).sum();
        writeln!(out, "long-tests: {lines} lines passed")?;
    } else {
        writeln!(
            out,
            "long-tests did not pass: {}",
            judged.not_passed.join(", ")
        )?;
    }
    Ok(judged)
}

/// Each stopped case once more, alone, under the `main-tier` profile's own limit.
fn retry(
    store: &Path,
    batches: &[Batch<'_>],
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
                limit: FEATURE_LIMIT,
                load: None,
            })
            .collect());
    };
    let mut rerun = load_verdict::NextestRerun {
        junit: store.join(FEATURE_PROFILE).join("junit.xml"),
        command: |case: &load_verdict::Stopped| {
            let filter = load_verdict::exact_filter(&case.name);
            batches[case.run].with(|args| {
                Ok(nextest::command(
                    FEATURE_PROFILE,
                    &nextest::serial_args(args, &filter),
                    PoolWidth::Machine,
                ))
            })
        },
    };
    load_verdict::retry_stopped(
        stopped,
        FEATURE_LIMIT,
        &mut rerun,
        &mut load_verdict::MacProbe::new(),
    )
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
        assert_eq!(list.long[0].filter(), "binary_id(=sea::it)");
        assert!(list.long[0].holds("sea::it waves::long") && !list.long[0].holds("sea::other a"));
        assert_eq!(list.long[1].label(), "model it::blend");
        assert_eq!(
            list.long[1].filter(),
            "(binary_id(=model::it) & test(/^blend::/))"
        );
        assert!(list.long[1].holds("model::it blend::slow"));
        assert!(!list.long[1].holds("model::it shore_blend::slow"));
        assert!(list.long[0].release && !list.long[1].release);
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
        let whole = MainTierList::parse(TEXT).unwrap();
        let changed = BTreeSet::from(["model".to_owned(), "game".into(), "other".into()]);
        assert_eq!(
            Vec::from_iter(whole.packages(Some(&changed))),
            ["game", "model"]
        );
        assert_eq!(whole.packages(None).len(), 4);
        assert_eq!(
            whole.lines_of(&["game".into(), "sea".into()]).unwrap(),
            ["sea it", "feature:game:draw,render/x"]
        );
        assert!(
            whole
                .lines_of(&["other".into()])
                .unwrap_err()
                .contains("game, model")
        );
        // A repeat of an entry that left the list repeats everything, never nothing.
        list.narrow(&["model blend".into(), "sea gone".into()]);
        assert_eq!((list.long.len(), list.features.len()), (1, 1));
        assert!(MainTierList::parse("sea it\n").is_err());
    }

    /// The list as two batches: the long lines, and the feature lines with the cases they expect.
    fn batches(list: &MainTierList) -> [Batch<'_>; 2] {
        let expected = |name: &str| TestCase {
            binary: "game::it".into(),
            name: name.into(),
        };
        let long = Batch {
            profile: LONG_PROFILE,
            folder: None,
            args: Vec::new(),
            entries: list.long.iter().map(Entry::Long).collect(),
        };
        let lines = list.features.iter().skip(1);
        let lines = lines.map(|line| (line, vec![expected("slow"), expected("fast")]));
        [long, Batch::features(lines.collect())]
    }

    #[test]
    fn each_line_passes_stops_or_fails_by_its_own_cases() {
        let list = MainTierList::parse(TEXT).unwrap();
        let batches = batches(&list);
        let read = |run: usize, ran, cases: &[(&str, &str, f64, Ended)]| {
            let mut outcome = Outcome::default();
            let stopped = outcome.read(run, &batches[run], ran, &junit(cases));
            let stopped: Vec<_> = stopped
                .into_iter()
                .map(|case| (case.name, case.run))
                .collect();
            (outcome.failed.into_iter().collect::<Vec<_>>(), stopped)
        };
        let waves = ("sea::it", "waves", 9.0, Ended::Pass);
        let blend = ("model::it", "blend::slow", 9.0, Ended::Pass);
        assert_eq!(read(0, true, &[waves, blend]), (vec![], vec![]));
        // A line whose tests did not run has not passed, and a hung long test has failed.
        assert_eq!(read(0, true, &[waves]).0, ["model it::blend"]);
        let hung = ("sea::it", "waves", 1800.0, Ended::Stopped);
        assert_eq!(
            read(0, false, &[hung, blend]),
            (vec!["sea it".to_owned()], vec![])
        );

        let line = "feature:game:draw,render/x";
        let fast = ("game::it", "fast", 1.0, Ended::Pass);
        let passed = ("game::it", "slow", 1.0, Ended::Pass);
        let stopped = ("game::it", "slow", 120.0, Ended::Stopped);
        let wrong = ("game::it", "slow", 1.0, Ended::Assertion);
        assert_eq!(read(1, true, &[passed, fast]), (vec![], vec![]));
        assert_eq!(
            read(1, false, &[stopped, fast]),
            (vec![], vec![("game::it slow".to_owned(), 1)])
        );
        assert_eq!(read(1, false, &[wrong, fast]).0, [line]);
        assert_eq!(read(1, true, &[fast]).0, [line]);
        // The runner failed and no case says why.
        assert_eq!(read(1, false, &[passed, fast]).0, [line]);
    }

    #[test]
    fn a_line_that_never_ran_is_run_again_with_those_that_failed() {
        let judged = Outcome {
            failed: BTreeSet::from(["sea it".to_owned()]),
            unjudged: BTreeSet::from(["field".to_owned()]),
        }
        .judged();
        assert_eq!(judged.code, 1);
        assert_eq!(judged.not_passed, ["field", "sea it"]);
        let unjudged = Outcome {
            unjudged: BTreeSet::from(["field".to_owned()]),
            ..Outcome::default()
        };
        assert_eq!(unjudged.judged().code, EXIT_UNJUDGED);
        assert_eq!(Outcome::default().judged(), Judged::passed());
    }
}
