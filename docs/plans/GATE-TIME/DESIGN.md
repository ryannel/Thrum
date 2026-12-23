# How a change is checked

[CONTRIBUTING](../../../CONTRIBUTING.md#tests-and-the-check) gives the commands. This page says how they are built and
why, for whoever changes `tools/xtask`. The module's work packages and measurements are in Git
(`git log -- docs/plans/GATE-TIME/DESIGN.md`).

<a id="mechanisms"></a>

## The three commands

| Command | For | Runs |
|---|---|---|
| `./dev quick` | While working | Only what the edit can reach, with incremental compilation, and says what it left out |
| `./dev check` | Once, before a push | Every guard and lint, the CPU tests and doc tests of the packages the branch changed, and the suites that read a changed file |
| `./dev slow` | On demand | The tiers `./dev check` leaves out: the GPU tests, the long tests, every CPU test, the exact images and the cross-target builds |

- **Selection** (`selection/`) compares the tree with `origin/main`, or with `HEAD` for `quick`. It picks the changed
  packages, with their doc tests and feature builds, and the script suites whose inputs changed. The packages that
  depend on a changed one are linted, so a broken interface shows; their tests wait for `./dev slow check-all`. A test
  that reads a file outside its package needs an entry in `DECLARED_EDGES`, and a guard refuses a read without one, so
  a change to that file reaches the test.
- **One process a test, ten seconds each.** cargo-nextest runs the tests side by side. One stopped at ten seconds runs
  once more, alone, with thirty.
- **Three answers.** 0 is a pass, 1 a failure and 75 unjudged: the Mac was too busy when a test was stopped a second
  time, or a device was not to be had. Load never turns into a failure or a pass.
- **GPU tests are listed; nothing else is.** `.config/device-tests.tsv` names the tests that need a device. Every other
  test is a CPU test. `./dev check` runs those with `THRUM_FORBID_GPU=1`, so an unlisted test that opens a device
  fails there and prints the command that lists it.
- **One heavy GPU run at a time.** The commands that draw take a file lock (`scripts/device_lock.py`,
  `gpu_slot.rs`) around the part that draws, so two checkouts never measure or stall each other.
- **Incremental compilation** is on in `./dev cargo` and `./dev quick`. `./dev check` turns it off: an
  incremental build has crashed the compiler after a checkout changed revision, and its output cannot be shared through
  sccache. `scripts/incremental_bound.py` bounds the space it takes.

## The guard rules

`./dev check` and `./dev check-docs` run `scripts/repo_check.py`, whose shape rules are described in
[REPO-RULES](../REPO-RULES/DESIGN.md). Those that keep tests quick: the names exempt from the ten-second limit may only
fall; a package's integration tests build into one `it` target; `#[ignore]` needs a reason, and a long test needs a line
in `.config/long-tests.txt`, which names the build that runs it; and every feature-gated test is in a build that runs.

<a id="the-sdks-chrome-code-is-linted-before-a-merge-wp44"></a>

`./dev check` lints the SDK's Chrome code for `wasm32-unknown-unknown`, and type-checks the workspace for Windows, because
neither shows on a Mac. A failing test is fixed or deleted; there is no list of tests held out.
