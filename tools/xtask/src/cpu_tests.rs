//! Which test binaries a check builds and which of their cases it runs.
//!
//! Every test is a CPU test unless `.config/device-tests.tsv` lists it, so a new one needs no entry
//! anywhere. A test that opens a device without being listed fails here, because these runs refuse
//! one (`THRUM_FORBID_GPU=1`), and its message gives the command that lists it.
//!
//! A test binary that holds nothing a run would start is not built. A library or program with no unit
//! test says `test = false` (the shape rule `test-flags`). For the feature lines [`accounted_for`] counts the
//! tests in a target's source and leaves out one that holds device cases alone.

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    io::Write,
    path::Path,
};

use crate::{
    TaskResult, cargo_command,
    check::CheckRecord,
    device_tests::{Inventory, TestCase},
    lane,
    long_tests::MainTierList,
    selection::{DECLARED_EDGES, Graph, Package, Rule, SHARED_INPUTS, TestTarget, matches, rule},
};

/// Tells a test which build it is in, for the line it prints when it must be listed.
const CONFIGURATION_ENV: &str = "THRUM_TEST_CONFIGURATION";

/// Gives the setup script of the cases that start the SDK's programs the build that has them: its folder,
/// then one Cargo argument a line.
const FEATURE_BUILD_ENV: &str = "THRUM_FEATURE_BUILD";

/// The name of that setup script in `.config/nextest.toml`, and the package it takes the programs from.
const SDK_PROGRAMS: &str = "sdk-programs";
const SDK: &str = "thrum-engine";

/// Which of the feature lines a run builds apart from the workspace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Depth {
    /// `./dev quick`: none, because its one build has their features on.
    Quick,
    /// `./dev check`: those of the chosen packages that don't wait for `./dev check-all`.
    Check,
    /// `./dev check-all`: every line.
    All,
}

/// The packages that own the changed paths, with the declared readers of those paths. `None` means
/// the path rules cannot tell, and the whole workspace is tested.
pub(crate) fn packages(graph: &Graph, paths: &[String]) -> Option<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for path in paths {
        match rule(graph, path) {
            Rule::Package(name) => {
                names.insert(name);
            }
            Rule::NoTest(_) => {}
            Rule::Whole(_) if SHARED_INPUTS.iter().any(|(input, _)| matches(path, input)) => {
                // A shared input is linted and compiled everywhere; its tests are the runner's own.
                names.insert("xtask".to_owned());
            }
            Rule::Whole(_) => return None,
        }
        for edge in DECLARED_EDGES {
            if matches(path, edge.path) {
                names.insert(edge.package.to_owned());
            }
        }
    }
    Some(names)
}

/// Each workspace package's features as the workspace build turns them on, from Cargo's own tree.
/// Building one package with the same features reuses the workspace's output.
fn workspace_features() -> Result<BTreeMap<String, BTreeSet<String>>, Box<dyn Error>> {
    let output = cargo_command()
        .args(["tree", "--locked", "--offline", "--workspace"])
        .args(["--prefix", "none", "--depth", "0", "--format", "{p}\t{f}"])
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "cargo tree failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(tree_features(std::str::from_utf8(&output.stdout)?)?)
}

fn tree_features(tree: &str) -> Result<BTreeMap<String, BTreeSet<String>>, String> {
    let mut found = BTreeMap::new();
    for row in tree.lines().filter(|row| !row.trim().is_empty()) {
        let (package, features) = row
            .rsplit_once('\t')
            .ok_or_else(|| format!("unexpected Cargo tree row {row}"))?;
        let name = package
            .split_whitespace()
            .next()
            .ok_or("missing package name")?;
        let features = features
            .split(',')
            .filter(|feature| !feature.is_empty())
            .map(str::to_owned)
            .collect();
        if found.insert(name.to_owned(), features).is_some() {
            return Err(format!("ambiguous Cargo tree row for {name}"));
        }
    }
    Ok(found)
}

/// Which features the crates of a build have. Cargo compiles a crate once for each set, so every command
/// that names packages asks for one of these two, whatever the packages are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Features {
    /// Those that building the whole workspace turns on.
    OfTheWorkspace,
    /// Those of the lines of `.config/long-tests.txt` as well, such as the SDK's `dev`.
    WithTheLines,
}

/// The package that turns them on. Cargo joins the features of every package a command selects, and this
/// one names them all and has nothing to build.
const DEV_FEATURES: &str = "dev-features";

impl Features {
    /// Cargo's arguments that give a build these features, beside the packages it is about.
    pub(crate) fn args(self) -> Vec<String> {
        let mut args = vec!["-p".to_owned(), DEV_FEATURES.to_owned()];
        if self == Self::WithTheLines {
            args.extend(["--features".to_owned(), format!("{DEV_FEATURES}/lines")]);
        }
        args
    }
}

/// The arguments that select `names`, each with the features the workspace gives it.
fn package_args(
    names: &BTreeSet<String>,
    features: &BTreeMap<String, BTreeSet<String>>,
) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    for name in names {
        let on = features
            .get(name)
            .ok_or_else(|| format!("package {name} is absent from Cargo's tree"))?;
        args.extend(["-p".to_owned(), name.clone()]);
        if name == "xtask" {
            // `./dev` itself runs without the creator tool. This flag reaches every selected
            // package, so the others name their default feature below.
            args.push("--no-default-features".to_owned());
            continue;
        }
        for feature in on {
            args.extend(["--features".to_owned(), format!("{name}/{feature}")]);
        }
    }
    Ok(args)
}

/// The arguments that build `names`, and every crate beneath them with `build`'s features.
pub(crate) fn package_selection(
    names: &BTreeSet<String>,
    build: Features,
) -> Result<Vec<String>, Box<dyn Error>> {
    let mut args = package_args(names, &workspace_features()?)?;
    args.extend(build.args());
    Ok(args)
}

/// The tests a target's source declares that run without `--ignored`, following its modules.
/// `None` when a line it cannot count is in the way.
fn declared_tests(file: &Path) -> Option<isize> {
    let text = std::fs::read_to_string(file).ok()?;
    if text.contains("macro_rules!") || text.contains("include!(") {
        return None;
    }
    let folder = file.parent()?;
    let stem = file.file_stem()?.to_str()?;
    let nested = if matches!(stem, "main" | "mod" | "lib") {
        folder.to_owned()
    } else {
        folder.join(stem)
    };
    let mut count = 0;
    let mut path = None;
    let mut lines = text.lines().map(str::trim).peekable();
    while let Some(line) = lines.next() {
        if line.starts_with("//") || line.starts_with("use ") {
        } else if line.starts_with("#[test]") || line.contains("macos_gpu_test!") {
            count += 1;
        } else if line.starts_with("#[ignore") {
            count -= 1;
        } else if line.starts_with("#[cfg_attr") {
            // Many device tests are ignored away from a Mac, which changes nothing on one.
            let elsewhere = lines
                .peek()
                .is_some_and(|next| next.starts_with("not(target_os = \"macos\")"));
            if !(elsewhere && cfg!(target_os = "macos")) {
                return None;
            }
        } else if let Some(rest) = line.strip_prefix("#[path = \"") {
            path = Some(folder.join(rest.split('"').next()?));
        } else if let Some(name) = ["pub(crate) ", "pub(super) ", "pub ", ""]
            .iter()
            .find_map(|public| line.strip_prefix(public)?.strip_prefix("mod "))
            .and_then(|rest| rest.strip_suffix(';'))
        {
            let module = path.take().or_else(|| {
                // A test target's root file finds its modules beside it.
                [&nested, folder.to_owned().as_path()]
                    .iter()
                    .flat_map(|base| {
                        [
                            base.join(format!("{name}.rs")),
                            base.join(name).join("mod.rs"),
                        ]
                    })
                    .find(|candidate| candidate.is_file())
            })?;
            count += declared_tests(&module)?;
        }
    }
    Some(count)
}

/// Whether `cases` hold every test `target` declares, so a run that leaves them out has nothing to
/// build it for.
fn accounted_for<'a>(
    root: &Path,
    target: &TestTarget,
    cases: impl Iterator<Item = &'a TestCase>,
) -> bool {
    let known: BTreeSet<&str> = cases
        .filter(|case| case.binary == target.id)
        .map(|case| case.name.as_str())
        .collect();
    target.kind == "test"
        && !known.is_empty()
        && declared_tests(&root.join(&target.source)) == isize::try_from(known.len()).ok()
}

/// The nextest filter of the cases a CPU run leaves out: the listed device cases of `names` and, without the
/// build that has the SDK's programs, the cases that start one.
fn filter(
    inventory: &Inventory,
    names: Option<&BTreeSet<String>>,
    has_programs: bool,
    also: &[TestCase],
) -> Result<String, Box<dyn Error>> {
    let mut left_out: Vec<String> = Vec::new();
    let device = inventory.every_case(names);
    left_out.extend(crate::device_tests::nextest_filters(
        device.iter().chain(also),
    ));
    if !has_programs {
        let config = std::fs::read_to_string(".config/nextest.toml")?;
        left_out.extend(
            starting_programs(&config)
                .into_iter()
                .map(|filter| format!("({filter})")),
        );
    }
    Ok(if left_out.is_empty() {
        "all()".to_owned()
    } else {
        format!("not ({})", left_out.join(" | "))
    })
}

/// The filters of the cases that start a program of the SDK.
fn starting_programs(config: &str) -> Vec<String> {
    let mut filters = Vec::new();
    let mut last = None;
    for line in config.lines() {
        if let Some(filter) = line.strip_prefix("filter = '") {
            last = filter.strip_suffix('\'');
        } else if let Some(setup) = line.strip_prefix("setup = \"")
            && setup.strip_suffix('"') == Some(SDK_PROGRAMS)
        {
            filters.extend(last.take().map(str::to_owned));
        }
    }
    filters
}

/// Runs the CPU cases of `names`, or of the whole workspace. `./dev quick` has the feature lines' features
/// on, so its one build holds their cases too. The others run in the workspace's build.
pub(crate) fn run(
    record: &mut CheckRecord,
    root: &Path,
    graph: &Graph,
    names: Option<&BTreeSet<String>>,
    depth: Depth,
) -> TaskResult {
    let inventory = Inventory::read(root)?;
    let mut args = match names {
        Some(names) => package_selection(
            names,
            if depth == Depth::Quick {
                Features::WithTheLines
            } else {
                Features::OfTheWorkspace
            },
        )?,
        None => vec!["--workspace".to_owned()],
    };
    let chosen = |package: &&Package| names.is_none_or(|names| names.contains(&package.name));
    let mut packages = graph.packages.iter().filter(chosen);
    if packages.all(|package| package.test_targets.is_empty()) {
        writeln!(
            std::io::stdout().lock(),
            "the selected packages have no CPU test"
        )?;
        return Ok(());
    }
    let programs = match FeatureBuild::of(root, graph, &inventory, names, depth)? {
        Some(build) if build.packages.contains(SDK) => Some(build.named()?),
        _ => None,
    };
    // The targets that don't say `test = false`. Naming one, as `--lib`, builds it in every package.
    args.extend(["--tests".into(), "-E".into()]);
    args.push(filter(&inventory, names, programs.is_some(), &[])?);
    // A package may have test targets and no case in them.
    args.push("--no-tests=pass".into());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut env = Vec::new();
    if let Some(build) = programs.as_deref() {
        env.push((FEATURE_BUILD_ENV, build));
    }
    let both = (depth == Depth::Quick)
        .then(|| in_both_builds(root, names))
        .transpose()?;
    if let Some(builds) = both.as_deref() {
        env.push((CONFIGURATION_ENV, builds));
    }
    record.nextest(root, &args, &env)
}

/// The value of [`CONFIGURATION_ENV`] for one build that stands for the workspace's and every line's.
fn in_both_builds(root: &Path, names: Option<&BTreeSet<String>>) -> Result<String, Box<dyn Error>> {
    let lines = MainTierList::read(root)?.features.into_iter();
    let lines = lines.filter(|line| names.is_none_or(|names| names.contains(&line.package)));
    Ok(std::iter::once("workspace".to_owned())
        .chain(lines.map(|line| line.variant()))
        .collect::<Vec<_>>()
        .join(" "))
}

/// The feature lines a run covers, as one build with all their features on.
struct FeatureBuild {
    /// What cargo-nextest is told to build.
    args: Vec<String>,
    packages: BTreeSet<String>,
    /// The lines' configurations in the device-test list, for [`CONFIGURATION_ENV`].
    variants: String,
}

/// The folder under `target/lanes` that build goes to, so it is made while the workspace's tests run.
pub(crate) const FEATURES_FOLDER: &str = "features";

impl FeatureBuild {
    /// The lines of `names`' packages, or every line's. `None` when they hold no CPU case to build for.
    fn of(
        root: &Path,
        graph: &Graph,
        inventory: &Inventory,
        names: Option<&BTreeSet<String>>,
        depth: Depth,
    ) -> Result<Option<Self>, Box<dyn Error>> {
        let mut packages = BTreeSet::new();
        let mut variants = Vec::new();
        let mut targets = BTreeSet::new();
        for line in &MainTierList::read(root)?.features {
            let now = match depth {
                Depth::Quick => false,
                Depth::Check => !line.cpu_later,
                Depth::All => true,
            };
            if !now || names.is_some_and(|names| !names.contains(&line.package)) {
                continue;
            }
            let package = graph
                .packages
                .iter()
                .find(|package| package.name == line.package)
                .ok_or_else(|| format!("{} is not a workspace package", line.package))?;
            let cpu = package.test_targets.iter().filter(|target| {
                let device = inventory.unignored_cases(&target.id);
                line.covers(target) && !accounted_for(root, target, device.iter())
            });
            let mut cpu = cpu.map(TestTarget::selector).peekable();
            if cpu.peek().is_none() {
                continue;
            }
            targets.extend(cpu);
            packages.insert(line.package.clone());
            variants.push(line.variant());
        }
        if packages.is_empty() {
            return Ok(None);
        }
        let mut args: Vec<String> = packages
            .iter()
            .flat_map(|name| ["-p".to_owned(), name.clone()])
            .collect();
        args.extend(Features::WithTheLines.args());
        args.extend(targets.into_iter().flatten());
        Ok(Some(Self {
            args,
            packages,
            variants: variants.join(" "),
        }))
    }

    /// The value of [`FEATURE_BUILD_ENV`] that names this build.
    fn named(&self) -> Result<String, Box<dyn Error>> {
        let folder = lane::folder(FEATURES_FOLDER)?;
        let folder = folder
            .to_str()
            .ok_or("the build folder's path is not text")?;
        Ok(format!("{folder}\n{}", self.args.join("\n")))
    }
}

/// Builds what [`run_feature_lines`] runs.
pub(crate) fn build_feature_lines(
    root: &Path,
    graph: &Graph,
    names: Option<&BTreeSet<String>>,
    depth: Depth,
) -> TaskResult {
    let inventory = Inventory::read(root)?;
    match FeatureBuild::of(root, graph, &inventory, names, depth)? {
        Some(build) => {
            crate::nextest::build(&build.args.iter().map(String::as_str).collect::<Vec<_>>())
        }
        None => Ok(()),
    }
}

/// Runs the CPU cases that only the feature lines' build has.
pub(crate) fn run_feature_lines(
    record: &mut CheckRecord,
    root: &Path,
    graph: &Graph,
    names: Option<&BTreeSet<String>>,
    depth: Depth,
) -> TaskResult {
    let inventory = Inventory::read(root)?;
    let Some(build) = FeatureBuild::of(root, graph, &inventory, names, depth)? else {
        return Ok(());
    };
    // The workspace's build has already run these.
    let ran: Vec<TestCase> = record
        .tests
        .iter()
        .filter_map(|test| TestCase::from_full_name(&test.name))
        .filter(|case| build.packages.contains(case.package()))
        .collect();
    let mut args = build.args;
    args.extend([
        "-E".into(),
        filter(&inventory, Some(&build.packages), true, &ran)?,
        "--no-tests=pass".into(),
    ]);
    writeln!(
        std::io::stdout().lock(),
        "the CPU cases only a build with these features has: {}",
        build.variants
    )?;
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let folder = lane::folder(FEATURES_FOLDER)?;
    let folder = folder
        .to_str()
        .ok_or("the build folder's path is not text")?;
    let env = [
        (CONFIGURATION_ENV, build.variants.as_str()),
        ("CARGO_TARGET_DIR", folder),
    ];
    record.nextest(root, &args, &env)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_tests_its_own_packages_and_declared_readers() {
        let graph = Graph {
            packages: vec![
                Package::simple("thrum-core", "crates/thrum-core", &[]),
                Package::simple("downstream", "crates/downstream", &["thrum-core"]),
            ],
        };
        let of = |paths: &[&str]| {
            packages(
                &graph,
                &paths
                    .iter()
                    .map(|path| (*path).to_owned())
                    .collect::<Vec<_>>(),
            )
        };
        let set = |names: &[&str]| Some(names.iter().map(|name| (*name).to_owned()).collect());
        assert_eq!(of(&["crates/thrum-core/src/lib.rs"]), set(&["thrum-core"]));
        assert_eq!(of(&["docs/sdk/guide.md"]), set(&["thrum-cli"]));
        // The crate a game names is no package of the workspace: the tool compiles it and builds games with it.
        assert_eq!(of(&["crates/sdk/Cargo.toml"]), set(&["thrum-cli"]));
        assert_eq!(
            of(&["crates/thrum-core/src/lib.rs", "dev"]),
            set(&["thrum-core", "xtask"])
        );
        assert_eq!(of(&["mystery/input"]), None);
    }

    #[test]
    fn a_package_is_built_with_the_features_the_workspace_gives_it() {
        let features =
            tree_features("core v0.1.0 (a path)\tdev,extra\n\ncli v0.1.0\t\nxtask v1\tdefault\n")
                .unwrap();
        let args = |names: &[&str]| {
            package_args(
                &names.iter().map(|name| (*name).to_owned()).collect(),
                &features,
            )
        };
        assert_eq!(
            args(&["core", "cli"]).unwrap(),
            [
                "-p",
                "cli",
                "-p",
                "core",
                "--features",
                "core/dev",
                "--features",
                "core/extra"
            ]
        );
        assert_eq!(
            args(&["xtask"]).unwrap(),
            ["-p", "xtask", "--no-default-features"]
        );
        assert!(args(&["gone"]).is_err());
    }

    #[test]
    fn only_a_binary_whose_every_test_is_listed_is_left_unbuilt() {
        let root = std::env::temp_dir().join(format!("thrum-device-only-{}", std::process::id()));
        std::fs::create_dir_all(root.join("tests/it")).unwrap();
        let write = |path: &str, text: &str| std::fs::write(root.join(path), text).unwrap();
        let target = |name: &str| TestTarget {
            id: format!("sdk::{name}"),
            kind: "test".into(),
            name: name.into(),
            source: format!("tests/{name}.rs"),
            required_features: Vec::new(),
        };
        let inventory =
            Inventory::parse("sdk::it\tgpu::draws\tworkspace\nsdk::it\tshows\tworkspace\n")
                .unwrap();
        let cases = inventory.device_cases("workspace", None);
        let only = |name: &str| accounted_for(&root, &target(name), cases.iter());
        write(
            "tests/it.rs",
            "pub(crate) mod gpu;\n#[test]\nfn shows() {}\n",
        );
        write("tests/it/gpu.rs", "    #[test]\n    fn draws() {}\n");
        assert!(only("it"));
        // An ignored test does not run here either way. One more test is a CPU test, or a device
        // test nobody listed: both have to run.
        write(
            "tests/it/gpu.rs",
            "#[test]\nfn draws() {}\n#[test]\n#[ignore = \"long: x\"]\nfn soaks() {}\n",
        );
        assert!(only("it"));
        write(
            "tests/it/gpu.rs",
            "#[test]\nfn draws() {}\n#[test]\nfn adds() {}\n",
        );
        assert!(!only("it"));
        write(
            "tests/it/gpu.rs",
            "#[test]\n#[cfg_attr(\nnot(target_os = \"macos\"),\nignore = \"Metal\"\n)]\nfn draws() {}\n",
        );
        assert_eq!(only("it"), cfg!(target_os = "macos"));
        write("tests/it/gpu.rs", "macro_rules! case { () => {} }\n");
        assert!(!only("it"));
        write("tests/plain.rs", "#[test]\nfn adds() {}\n");
        assert!(!only("plain"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_feature_lines_with_a_cpu_case_make_one_build() {
        let root = std::env::temp_dir().join(format!("thrum-feature-lines-{}", std::process::id()));
        let write = |path: &str, text: &str| std::fs::write(root.join(path), text).unwrap();
        for folder in ["mix", "sdk", ".config"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        write(
            ".config/long-tests.txt",
            "sdk features=probe,mix/trace it\nmix features=loop it\nsea features=x cpu-later\n",
        );
        let package = |name: &str| {
            let mut package = Package::simple(name, "", &[]);
            package.test_targets = vec![TestTarget {
                id: format!("{name}::it"),
                kind: "test".into(),
                name: "it".into(),
                source: format!("{name}/it.rs"),
                required_features: Vec::new(),
            }];
            package
        };
        let graph = Graph {
            packages: vec![package("mix"), package("sdk")],
        };
        let inventory = Inventory::parse("mix::it\tplays\tworkspace\n").unwrap();
        let build = |names: Option<&BTreeSet<String>>| {
            FeatureBuild::of(&root, &graph, &inventory, names, Depth::Check).unwrap()
        };
        write("sdk/it.rs", "#[test]\nfn adds() {}\n");
        write(
            "mix/it.rs",
            "#[test]\nfn plays() {}\n#[test]\nfn adds() {}\n",
        );
        let both = build(None).unwrap();
        assert_eq!(
            both.args.join(" "),
            "-p mix -p sdk -p dev-features --features dev-features/lines --test it"
        );
        assert_eq!(
            both.variants,
            "feature:sdk:probe,mix/trace feature:mix:loop"
        );
        // A target whose every test needs a device is no reason to build its line.
        write("mix/it.rs", "#[test]\nfn plays() {}\n");
        let sdk = build(None).unwrap();
        assert_eq!(
            sdk.args.join(" "),
            "-p sdk -p dev-features --features dev-features/lines --test it"
        );
        assert!(build(Some(&BTreeSet::from(["mix".to_owned()]))).is_none());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_cpu_run_leaves_out_listed_device_cases_and_those_that_start_a_program_it_lacks() {
        let config = "filter = 'package(a) & test(/^x::/)'\nsetup = \"sdk-programs\"\n\
                      filter = 'package(b)'\nsetup = \"thrum-cli-warm-launch\"\n";
        assert_eq!(starting_programs(config), ["package(a) & test(/^x::/)"]);
        let config = std::fs::read_to_string("../../.config/nextest.toml").unwrap();
        assert_eq!(starting_programs(&config).len(), 1);
        let inventory = Inventory::parse(
            "sdk::it\tdraws\tworkspace\nsdk\tnew\tfeature:sdk:dev\nother\tshows\tworkspace\n",
        )
        .unwrap();
        let sdk = BTreeSet::from(["sdk".to_owned()]);
        assert_eq!(
            filter(&inventory, Some(&sdk), true, &[]).unwrap(),
            "not ((binary_id(=sdk) & (test(=new))) | (binary_id(=sdk::it) & (test(=draws))))"
        );
        let none = BTreeSet::from(["plain".to_owned()]);
        assert_eq!(filter(&inventory, Some(&none), true, &[]).unwrap(), "all()");
    }
}
