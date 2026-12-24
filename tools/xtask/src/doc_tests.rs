//! The doc tests. Rustdoc joins the examples of a package in one program. When that program does not
//! compile it names no example, and then compiles every example alone, which took the SDK's 2,400
//! thirteen minutes. So xtask stands in for rustdoc here: it stops at the joined program and names each
//! example that the compiler refused, by its file and line.

use std::{
    collections::BTreeSet,
    env,
    ffi::OsString,
    fs,
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
};

use crate::{TaskResult, cpu_tests::package_selection, long_tests::MainTierList, selection::Graph};

/// Set on the Cargo that runs the doc tests, to the rustdoc that this program then stands in for.
const STANDS_FOR: &str = "THRUM_XTASK_RUSTDOC";

/// The packages with doc tests among `names`, or in the whole workspace.
pub(crate) fn packages(graph: &Graph, names: Option<&BTreeSet<String>>) -> BTreeSet<String> {
    graph
        .packages
        .iter()
        .filter(|package| package.doc_tests)
        .map(|package| package.name.clone())
        .filter(|name| names.is_none_or(|names| names.contains(name)))
        .collect()
}

/// Which examples to run: those behind a feature need a build of their own.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Examples {
    /// Those of the features the workspace build has, which the other tests have built already.
    OfTheWorkspace,
    /// Those of the packages' feature lines as well.
    All,
}

/// The doc tests of `names`, or of every package that has any.
pub(crate) fn run(
    root: &Path,
    graph: &Graph,
    names: Option<&BTreeSet<String>>,
    examples: Examples,
) -> TaskResult {
    let with_docs = packages(graph, names);
    if with_docs.is_empty() {
        writeln!(
            io::stdout().lock(),
            "the selected packages have no doc tests"
        )?;
        return Ok(());
    }
    let mut args: Vec<String> = ["test", "--locked", "--offline", "--doc"]
        .map(Into::into)
        .into();
    args.extend(package_selection(&with_docs)?);
    let lines = match examples {
        Examples::OfTheWorkspace => Vec::new(),
        Examples::All => MainTierList::read(root)?.features,
    };
    for line in &lines {
        if with_docs.contains(&line.package) && !line.cpu_later {
            args.extend(
                line.named_features()
                    .flat_map(|name| ["--features".into(), name]),
            );
        }
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut cargo = crate::cpu_only(env!("CARGO"), &args);
    cargo.env("RUSTDOC", env::current_exe()?).env(
        STANDS_FOR,
        env::var_os("RUSTDOC").unwrap_or_else(|| "rustdoc".into()),
    );
    crate::finish(&mut cargo, "cargo", &args)
}

/// Rustdoc's own work, when Cargo started this program in its place.
pub(crate) fn stand_in() -> Option<io::Result<ExitStatus>> {
    let rustdoc = env::var_os(STANDS_FOR)?;
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    let mut command = Command::new(rustdoc);
    command.args(&args).env_remove(STANDS_FOR);
    if !args.iter().any(|arg| arg == "--test") {
        return Some(command.status());
    }
    let kept = env::temp_dir().join(format!("thrum-doc-tests-{}", std::process::id()));
    let ran = joined(&mut command, &kept);
    drop(fs::remove_dir_all(&kept));
    Some(ran)
}

/// Runs the examples as one program or not at all. `kept` is a folder for what rustdoc writes.
fn joined(rustdoc: &mut Command, kept: &Path) -> io::Result<ExitStatus> {
    // The two options are unstable, so this one process may use them.
    let mut running = rustdoc
        .env("RUSTC_BOOTSTRAP", "1")
        .args(["-Zunstable-options", "--merge-doctests=yes"])
        .arg("--persist-doctests")
        .arg(kept)
        .stderr(Stdio::piped())
        .spawn()?;
    let mut refused = Vec::new();
    if let Some(errors) = running.stderr.take() {
        for line in BufReader::new(errors).lines() {
            let line = line?;
            if Refusal::read(&line).is_some() {
                refused.push(line);
            } else {
                writeln!(io::stderr().lock(), "{line}")?;
            }
        }
    }
    let ended = running.wait()?;
    let mut out = io::stderr().lock();
    // Rustdoc writes the list of examples after the compiler has spoken.
    for line in &refused {
        let named = Refusal::read(line).and_then(|refusal| refusal.in_its_source());
        writeln!(out, "{}", named.as_ref().unwrap_or(line))?;
    }
    if !refused.is_empty() {
        writeln!(
            out,
            "An example that is right alone and wrong beside the others, such as one that declares \
             prefabs, opens with ```standalone_crate."
        )?;
    }
    Ok(ended)
}

/// What the compiler said of a line of the joined program.
struct Refusal<'a> {
    program: PathBuf,
    line: usize,
    said: &'a str,
}

impl<'a> Refusal<'a> {
    /// Reads `<folder>/doctest_bundle_2024.rs:<line>:<column>: <what is wrong>`.
    fn read(text: &'a str) -> Option<Self> {
        let (program, rest) = text.split_once(".rs:")?;
        let (line, rest) = rest.split_once(':')?;
        let (_, said) = rest.split_once(": ")?;
        let program = PathBuf::from(format!("{program}.rs"));
        let name = program.file_name()?.to_str()?;
        name.starts_with("doctest_bundle").then_some(())?;
        Some(Self {
            line: line.parse().ok()?,
            said,
            program,
        })
    }

    fn in_its_source(&self) -> Option<String> {
        let name = self.program.file_name()?.to_str()?;
        let runner = self
            .program
            .with_file_name(name.replace("bundle", "runner"));
        let example = Example::holding(
            &fs::read_to_string(&self.program).ok()?,
            &fs::read_to_string(runner).ok()?,
            self.line,
        )?;
        Some(format!(
            "{}:{}: {} (in the example of {})",
            example.file,
            example.line,
            self.said,
            if example.item.is_empty() {
                "the file"
            } else {
                &example.item
            }
        ))
    }
}

/// A line of an example, in its source. `item` is empty for an example of the file itself.
#[derive(Debug, PartialEq, Eq)]
struct Example {
    file: String,
    item: String,
    line: usize,
}

impl Example {
    /// Finds line `at` of the joined `program`. `runner` lists the examples:
    /// `"src/tile.rs - tile::Tile (line 12)"` for the one whose fence is there.
    fn holding(program: &str, runner: &str, at: usize) -> Option<Self> {
        let lines: Vec<&str> = program.lines().take(at).collect();
        let opens = lines
            .iter()
            .rposition(|line| line.starts_with("pub mod __doctest_"))?;
        let module = lines.get(opens)?.strip_prefix("pub ")?;
        let title = runner
            .lines()
            .skip_while(|line| *line != module)
            .find_map(|line| line.strip_prefix('"'))?;
        let (name, rest) = title.split_once(" (line ")?;
        let (fence, _) = rest.split_once(')')?;
        let (file, item) = name.split_once(" -")?;
        // A blank line and then the example, in a `main` unless it has its own.
        let wrapped = lines.get(opens + 2)?.starts_with("fn main()  {");
        let inside = (at - 1).checked_sub(opens + 1 + usize::from(wrapped))?;
        Some(Self {
            file: file.into(),
            item: item.trim_start().into(),
            line: fence.parse::<usize>().ok()? + inside,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROGRAM: &str = "\
#![allow(unused_extern_crates)]

pub mod __doctest_0 {

fn main()  {
use demo::Tile;
let tile = Tile::new();
tile.gone();
}
pub fn __main_fn() -> impl std::process::Termination { main() }
}

pub mod __doctest_1 {

fn main() {
    demo::gone();
}
pub fn __main_fn() -> impl std::process::Termination { main() }
}
";
    const RUNNER: &str = "\
mod __doctest_0 {
pub static TEST: test::TestDescAndFn = test::TestDescAndFn::new_doctest(
\"src/tile.rs - tile::Tile<'a, T>::new (line 12)\", false, \"src/tile.rs\", 12, false, false,
));
}
mod __doctest_1 {
pub static TEST: test::TestDescAndFn = test::TestDescAndFn::new_doctest(
\"src/lib.rs - (line 40)\", false, \"src/lib.rs\", 40, false, false,
));
}
";

    #[test]
    fn a_refused_line_of_the_joined_program_is_named_by_its_example() {
        let at = |text: &str| {
            let line = PROGRAM.lines().position(|line| line.contains(text));
            Example::holding(PROGRAM, RUNNER, line.expect("the line") + 1)
        };
        // The fence is line 12, so the example's third line is 15.
        assert_eq!(
            at("tile.gone()"),
            Some(Example {
                file: "src/tile.rs".into(),
                item: "tile::Tile<'a, T>::new".into(),
                line: 15,
            })
        );
        assert_eq!(at("demo::gone()").map(|example| example.line), Some(42));
        assert_eq!(at("allow"), None);
    }

    #[test]
    fn only_a_line_about_the_joined_program_is_read_as_a_refusal() {
        let refusal = Refusal::read("/tmp/a/doctest_bundle_2024.rs:8:6: error[E0599]: no `gone`");
        let refusal = refusal.expect("a refusal");
        assert_eq!((refusal.line, refusal.said), (8, "error[E0599]: no `gone`"));
        assert!(Refusal::read("crates/demo/src/lib.rs:8:6: error[E0599]: no `gone`").is_none());
        assert!(Refusal::read("error: aborting due to 1 previous error").is_none());
    }
}
