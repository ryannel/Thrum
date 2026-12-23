//! `./dev help`: one short line for each command, with the rest behind `./dev help <command>`.

use std::fmt::Write as _;

/// One command: what to type, what it does in one line, and what else a contributor may need.
struct Entry {
    usage: &'static str,
    line: &'static str,
    detail: &'static str,
}

impl Entry {
    fn name(&self) -> &'static str {
        self.usage.split(' ').next().unwrap_or(self.usage)
    }
}

const COMMANDS: &[Entry] = &[
    Entry {
        usage: "check",
        line: "Check a change before it merges, on the CPU alone",
        detail: "\
check
check --replay <filterset>   Run just the workspace tests a nextest filterset matches

Runs side by side the exact-image reference guard, repository guards, compiled SDK guide examples,
rustfmt, Clippy (workspace, Wasm and feature lines), the Windows type-check on a Mac, the script
suites the change selects, and the fast CPU tests, doc tests and feature lines of the packages it
changes and of their declared readers. It prints what it selected and why, each step's time and the
slowest tests. No test may open a GPU: run ./dev gpu-tests for those.

A test stopped at 10 s runs once more alone. On the Mac that run has 30 s of wall time and 10 s of
processor time for each thread it declares, elsewhere 10 s of wall time.

Main runs the rest: tests of packages that depend on the changed ones (workspace-tests), device
tests (gpu-tests) and exact images (exact-images). Ask about an image yourself with
python3 scripts/exact_baselines.py verify. To refresh one, see CONTRIBUTING.md, \"Exact image
baselines and the reference guard\".",
    },
    Entry {
        usage: "check-all",
        line: "Check everything on the CPU, whatever changed",
        detail: "\
check-all
check-all --whole              Run everything, whatever a failure record names
check-all --replay <filterset> Run just the workspace tests a nextest filterset matches

Everything ./dev check runs, with every workspace CPU test, every script suite and the guards'
refusal controls. On a commit whose failure record names what failed, or an ancestor of it, only
that runs.

A test stopped at 10 s runs once more alone with 30 s while the Mac's load is measured. Exits 0 on
a pass, 1 on a failure or a test stopped again on a quiet Mac, and 75 (unjudged) when the only
problem is a test stopped again on a busy Mac.",
    },
    Entry {
        usage: "check-docs",
        line: "Check links, the ledger, crate policy and the SDK book",
        detail: "\
check-docs

Runs the repository guards and the checks that read the SDK book. The book's examples compile, and
the book is compared with the built SDK and tool, only when docs/sdk, crates/thrum,
crates/thrum-derive, the thrum new templates or the book's scripts differ from the merge base with
origin/main. ./dev check-all compiles them for every whole run.",
    },
    Entry {
        usage: "gpu-tests",
        line: "Run tests that need a GPU: --changed, -p <package>, --short or --workspace",
        detail: "\
gpu-tests --changed            The packages this checkout changes
gpu-tests -p <package>...      These packages
gpu-tests --short              The shared render and GPU crates' cases, in under a minute
gpu-tests --case '<binary-id> <case>'...   Exactly these cases
gpu-tests --workspace [--whole]            Every device test
gpu-tests --check-proof <path>             Whether a recorded proof still holds

Options: --paths (read changed paths on standard input) or --path <p>..., --list,
--record <path> [--module <MOD>] [--item-proof <text>...] to write a proof that a review can reuse.

The cases are in .config/device-tests.tsv, and --short's in .config/shared-gpu-checks.tsv. Prints
admission, build, setup and execution times and a verdict for each case. A case stopped at 60 s
runs once more alone. Exits 1 on an assertion or a case stopped again on a quiet Mac, and 75
(unjudged) for an unavailable device or a case stopped again on a busy one.

--workspace on a commit whose failure record names what failed, or an ancestor of it, runs only
those cases, and --whole runs every one. With THRUM_GPU_SLOT=take it builds first and takes a gpu
slot for the device pass alone, and exits 75 when none is granted within THRUM_GPU_SLOT_WAIT_SECS.",
    },
    Entry {
        usage: "long-tests",
        line: "Run the long tests and the device tests behind a Cargo feature",
        detail: "\
long-tests
long-tests --whole   Run everything, whatever a failure record names

Runs .config/long-tests.txt and needs a GPU: it exits 75 without one. A feature-line case stopped
at 120 s runs once more alone. Stopped again, it exits 75 (unjudged) on a busy Mac or 1 on a quiet
one. On a commit whose failure record names what failed, or an ancestor of it, only that runs. With
THRUM_GPU_SLOT=take it builds first and takes a gpu slot for each binary or line with a device
case, and exits 75 when none is granted within THRUM_GPU_SLOT_WAIT_SECS.",
    },
    Entry {
        usage: "selection",
        line: "Show what ./dev check would run for this change, and why",
        detail: "\
selection
selection --paths   For the paths on standard input, one to a line, instead of this checkout",
    },
    Entry {
        usage: "fmt",
        line: "Format the Rust code",
        detail: "fmt\n\nApplies rustfmt to the workspace.",
    },
    Entry {
        usage: "scene <folder>",
        line: "Build, cook and open a scene package, and watch its assets",
        detail: "\
scene <folder>         Open the scene's window (macOS)
scene <folder> --web   Serve it to Chrome

Such as ./dev scene examples/starter. Edits to the scene's assets/ are cooked while it is open.
THRUM_SCENE_ASSETS cooks another source folder.",
    },
    Entry {
        usage: "starter",
        line: "Open the starter scene",
        detail: "starter         ./dev scene examples/starter (macOS)\nstarter --web   Serve it to Chrome",
    },
    Entry {
        usage: "play <command>",
        line: "Run the thrum game tool from this checkout",
        detail: "\
play <command>

Builds the thrum tool and passes it the rest of the line, such as ./dev play docs effects.",
    },
    Entry {
        usage: "check-web",
        line: "Lint the browser builds",
        detail: "\
check-web

Runs Clippy for wasm32-unknown-unknown on the SDK, AudioWorklet, transport, V1 game, app and
starter. ./dev check runs it when Rust changes.",
    },
    Entry {
        usage: "check-windows",
        line: "Type-check the Windows build (macOS)",
        detail: "\
check-windows

Type-checks every workspace target for x86_64-pc-windows-msvc. ./dev check runs it when Rust
changes.",
    },
    Entry {
        usage: "check-mobile-core",
        line: "Compile the portable core for iOS and Android",
        detail: "\
check-mobile-core

Compiles thrum-core for ARM64 iOS, the iOS simulator and Android, and the starter's facade for the
simulator.",
    },
    Entry {
        usage: "cross-target-env",
        line: "Print the C and C++ stand-ins a cross-target check needs (macOS)",
        detail: "\
cross-target-env

Prepares the stand-ins outside the checkout and prints their environment variables.",
    },
    Entry {
        usage: "cargo <command>",
        line: "Run Cargo with the compiler the checks use",
        detail: "\
cargo <command> [...]   For example: ./dev cargo test -p thrum-render

Builds incrementally: an edit to the renderer takes a seventh of the work. Each ./dev start keeps
that state within 8 GiB a checkout (THRUM_INCREMENTAL_CAP). A plain cargo can be another compiler,
and then everything is built twice.",
    },
    Entry {
        usage: "build-cache",
        line: "Attach, report or release a module's build cache",
        detail: "\
build-cache attach    Link this checkout's target to its module's cache (./dev does so on start)
build-cache report    List the module caches
build-cache release   Remove this checkout's link

See CONTRIBUTING.md, \"Tests and the check\".",
    },
];

/// What `./dev help` prints, or `./dev help <command>` for one command.
pub(crate) fn text(command: Option<&str>) -> Result<String, String> {
    let Some(command) = command else {
        let mut out = "Thrum contributor commands, each run as ./dev <command>:\n".to_owned();
        for entry in COMMANDS {
            writeln!(out, "  {:<22} {}", entry.usage, entry.line)
                .map_err(|error| error.to_string())?;
        }
        out.push_str("\n./dev help <command> gives its forms, options and exit codes.");
        return Ok(out);
    };
    COMMANDS
        .iter()
        .find(|entry| entry.name() == command)
        .map(|entry| format!("{}.\n\n{}", entry.line, entry.detail))
        .ok_or_else(|| format!("unknown command {command:?}; see ./dev help"))
}

#[cfg(test)]
mod tests {
    use super::{COMMANDS, text};

    /// The longest line, so the list reads at a glance in a terminal.
    const LIST_WIDTH: usize = 100;

    #[test]
    fn help_lists_each_command_in_one_short_line() {
        let list = text(None).unwrap();
        for entry in COMMANDS {
            let lines: Vec<&str> = list
                .lines()
                .filter(|line| line.trim_start().starts_with(&format!("{} ", entry.usage)))
                .collect();
            assert_eq!(lines.len(), 1, "{}", entry.usage);
            assert!(lines[0].len() <= LIST_WIDTH, "{}", lines[0]);
        }
    }

    #[test]
    fn help_for_a_command_gives_its_forms_and_refuses_an_unknown_one() {
        for entry in COMMANDS {
            let detail = text(Some(entry.name())).unwrap();
            assert!(detail.starts_with(entry.line), "{detail}");
            assert!(entry.detail.starts_with(entry.name()), "{detail}");
            assert!(
                detail.lines().all(|line| line.len() <= LIST_WIDTH),
                "{detail}"
            );
        }
        assert!(
            text(Some("no-such-command"))
                .unwrap_err()
                .contains("./dev help")
        );
    }

    /// Every command the runner dispatches is listed. The source is read so that an arm added
    /// without its entry fails here.
    #[test]
    fn help_lists_every_command_the_runner_dispatches() {
        let source = include_str!("main.rs");
        let arms = source
            .split_once("match args.first().map_or(\"help\", String::as_str) {")
            .unwrap()
            .1
            .split_once("other =>")
            .unwrap()
            .0;
        let mut found = 0;
        for line in arms
            .lines()
            .filter_map(|line| line.strip_prefix("        \""))
        {
            let name = line.split('"').next().unwrap();
            if name != "help" {
                assert!(COMMANDS.iter().any(|entry| entry.name() == name), "{name}");
                found += 1;
            }
        }
        assert!(found > 10, "{found}");
    }
}
