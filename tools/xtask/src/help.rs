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
        usage: "quick",
        line: "While you work: format, lint and test what your edit reaches",
        detail: "\
quick                 What is not committed yet, or in a clean checkout what the branch changed
quick --since <rev>   What differs from another revision

Formats what changed, lints and tests the changed packages with incremental compilation and the
features .config/long-tests.txt names on, such as the SDK's dev and multiplayer, runs their doc
tests when the change rewrites documentation or a public item, runs the guards that read a changed
file, and says in one line what it left for ./dev check, such as a build without those features.",
    },
    Entry {
        usage: "check",
        line: "Once before you push: everything a change needs, on the CPU alone",
        detail: "\
check
check --replay <filterset>   Run just the workspace tests a nextest filterset matches

Runs side by side every guard, rustfmt, Clippy on the workspace, Wasm and feature builds, the
Windows type-check on a Mac, and the CPU tests, doc tests and script suites the branch can reach.
It prints what it selected and why, each step's time and the slowest tests. No test may open a GPU:
run ./dev gpu-tests for those. ./dev slow runs everything it leaves out.",
    },
    Entry {
        usage: "check-all",
        line: "The same with every CPU test, script suite and guard control",
        detail: "\
check-all
check-all --replay <filterset> Run just the workspace tests a nextest filterset matches",
    },
    Entry {
        usage: "slow [<tier>...]",
        line: "The slower tiers that check leaves out, in one table",
        detail: "\
slow                        check-all, gpu-tests, long-tests, pictures, cross-target,
                            audio-module, pages, book, starter and tripwires
slow <tier>...              Only these
slow --continue [<tier>...] What did not pass the last time",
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
gpu-tests --case '<binary-id> <case>'...   Exactly these cases, a long or ignored one too
gpu-tests --workspace                      Every device test

Options: --paths (read changed paths on standard input) or --path <p>..., and --list.

The cases are in .config/device-tests.tsv, and --short's in .config/shared-gpu-checks.tsv.",
    },
    Entry {
        usage: "long-tests [<package>...]",
        line: "Run the long tests and the device tests behind a Cargo feature",
        detail: "\
long-tests                 Every line of .config/long-tests.txt
long-tests <package>...    Only the lines of these packages

Needs a GPU, and minutes to build. ./dev check-all names the packages that a branch changed.",
    },
    Entry {
        usage: "pictures",
        line: "Draw the reference pictures and show what changed, or --accept it",
        detail: "\
pictures [<picture>...]            Draw and compare these pictures, or all of them
pictures --accept [<picture>...]   Make what the last run drew the reference

Draws the proving ground, the SDK's standard look and an animated animal on Metal, and the proving
ground in Chrome too. Ends in a table of what changed, with the old picture, the new one and the
difference side by side in target/pictures/changes. ./dev slow pictures is the same run.",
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
        usage: "compiler [<version>]",
        line: "Say which Rust everything here uses, or move it to another",
        detail: "\
compiler             Which compiler rust-toolchain.toml names, and whether every tool agrees
compiler 1.101.0     Put another on this computer and name it here and in new games
compiler install     Put the named one on this computer, which ./dev does when it is missing

One that rustup already has under another name, such as stable, is copied instead of downloaded.",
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
starter, and compiles the SDK as the export of a 2D game does. ./dev check runs it when Rust
changes.",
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
and then everything is built twice.

build, check, clippy, test and nextest of the packages you name with -p use what ./dev quick has
built, so the engine has the features of .config/long-tests.txt on. With --release, --profile,
--target or --no-default-features, and for run and bench, Cargo gets what you type.",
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
