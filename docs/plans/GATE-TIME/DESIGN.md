# How a change is checked

The checks tell whoever edits the engine, within minutes and on a Mac that other people are using, whether the edit
broke something a game or a player relies on. They never turn a busy Mac into a red result. This page is for changing
the checks themselves: `tools/xtask`, the shape rules, the test kit and the reference pictures.
[CONTRIBUTING](../../../CONTRIBUTING.md#the-three-commands) gives the commands, and
[patterns](../../../.agents/skills/thrum-engineering/references/patterns.md#tests) says how to write a test.

## Shape

`./dev` picks the compiler and the environment and starts `tools/xtask`.

| File in `tools/xtask/src/` | What it owns |
|---|---|
| `quick.rs` | `./dev quick`: format, lint and test the packages an edit touches, and say what is left |
| `check.rs`, `check_schedule.rs` | `./dev check` and `check-all`: the steps, and which run side by side |
| `lane.rs` | What the steps of one lane share: a build folder, the Mac's compiler slots, and output kept until a step ends |
| `slow_tests.rs`, `long_tests.rs` | `./dev slow` and its tiers. Results stay in `target/slow-tests.json`, so `--continue` runs only what did not pass |
| `selection.rs`, `selection/` | Which packages, script suites and guards a set of changed files can reach |
| `nextest.rs`, `load_verdict.rs`, `load.rs` | The time limit, the second run and the measure of load |
| `cpu_tests.rs`, `device_tests.rs` | Which tests need a device, from `.config/device-tests.tsv` |
| `gpu_slot.rs` | The device locks, shared with `scripts/device_lock.py` |
| `shader_cache.rs` | The compiled Metal shaders that all GPU tests share |

`./dev check` runs its steps in lanes, all side by side. One lane holds the three guards that build nothing: the exact
images' references, the repository rules, and reads of undeclared files. If one fails, no lane starts another step.
Any other failed step ends its own lane only, so one run shows every kind of failure. The other lanes are `rustfmt`, the
script suites, the browser's lint, the Windows build, the workspace's lint, the SDK's guards and guide examples, the
tests, the doc tests and the build of the tests behind a feature. A new step is a `Step` in `check_schedule.rs`, with
its lane beside it, its work in `run_step` in `check.rs`, and when it runs in `selection/steps.rs`.

## Decisions that bind

- **A change is checked by what it touches.** `selection.rs` compares the tree with the merge base on `origin/main` and
  picks the tests of the changed packages, and the suites and guards whose inputs changed. Running everything made each
  check as slow as the slowest crate. A path that no rule places selects the whole workspace, so a gap in the rules
  costs time and never hides a fault. `./dev selection` prints the choice.
- **Files every build shares are the exception.** A change to `Cargo.toml`, `Cargo.lock`, the toolchain, `dev` or
  `.config/nextest.toml` (`SHARED_INPUTS`) runs every lint, guard and suite, but only xtask's own tests. After
  changing a dependency or the compiler, run `./dev check-all`.
- **A test's reads outside its package are declared.** Cargo cannot see them, so `DECLARED_EDGES` names each one, and a
  guard (`selection/reads.rs`) refuses a path out of a package that neither an edge nor a dependency covers.
- **Every command builds a crate one way.** Cargo gives a crate the features that the selected packages ask for, and
  compiles it again for each set, for each profile, and with and without incremental state. One checkout held 26 builds
  of the engine, and a change that grew by a package began again. So a command that names packages also selects
  `tools/dev-features`, which turns on what the whole workspace does and has nothing to build. With its feature `lines`
  the features of `.config/long-tests.txt` are on too. `quick`, `gpu-tests` of named packages or cases and `./dev cargo`
  build that way, incrementally. `check` and `slow` build without `lines` and once more with it, not incrementally.
  Tests, programs and lints share `[profile.dev]`. `scripts/dev_features.py` holds the package to what the rest of
  the workspace and the feature lines turn on, no less and no more. Cargo's own setting for this,
  `resolver.feature-unification`, is unstable in 1.100.
- **Three depths on the CPU.** `quick` lints and tests the changed packages, with the features of the lines on. What only
  a build without them holds is left to `check`. `check` takes the whole branch, lints the
  whole workspace, and adds the browser and Windows builds, doc tests, feature builds and suites. It also steps the
  example worlds whose timelines are kept when the change can reach their rules. Neither tests the other packages that
  depend on yours; `check-all` does, with each guard's own controls.
- **No test compiles the engine for itself.** Some cases of `thrum-cli` start a game built with the SDK, with the dev
  link or without. The check builds those games anyway, beside its own tests, and `build_sdk_programs.py` finds them
  before the cases start. When each kind had a build of its own, `check-all` compiled the engine five more times and
  no test ran for six minutes. `quick`, and a `check` whose change does not reach the SDK, leave these cases out.
- **One process a test.** cargo-nextest runs the tests (`.config/nextest.toml`), so one test that hangs or crashes takes
  nothing else with it. macOS gives programs that run side by side a shader cache each, so a GPU test starts with a copy
  of everything another one compiled (`shader_cache.rs`), and a changed shader is compiled once instead of in each.
- **Thirty seconds, then once more alone.** A test stopped at thirty seconds runs again by itself, while xtask
  samples the Mac's load every 250 ms. If it is stopped again, the answer is 75, unjudged, when more threads outside the
  test were running or waiting to run than the Mac has processors, and a failure otherwise. A failed assertion is always a failure.
  GPU tests have sixty and the device tests behind a feature two minutes, and a stopped one is run again and judged in
  the same way. An ignored long test has half an hour, and stops only when it hangs. Ten seconds
  is what a test should stay under, and the summary names each one that did not. Stopping there cost more than it
  saved: builds running beside a check made it stop 14 tests that needed two to four, and run them again one by one.
- **Three answers everywhere: 0 pass, 1 failure, 75 unjudged.** Load never becomes a failure or a pass.
- **Only GPU tests are listed.** The CPU commands set `THRUM_FORBID_GPU=1`, so an unlisted test that opens a device
  panics with the line to add. The GPU commands set `THRUM_REQUIRE_GPU=1` on the Mac, so a missing adapter fails and is
  never a silent skip.
- **Each lane that compiles has its own build folder,** under `target/lanes`. Cargo locks the folder it builds in, so
  steps that shared one took turns while most of the Mac stood idle. The folders cost a few gigabytes and one cold build
  a checkout. The lanes share one set of job slots, as GNU make's jobserver hands them out, so together they start one
  compiler for each processor and not seven.
- **The tests behind a feature are one build.** The lines of `.config/long-tests.txt` are compiled together, with every
  line's features on, while the workspace's own tests run. Their cases run last, without those the workspace's build
  has already run. The doc tests use it too, because an example may be behind one.
- **The doc examples of a library are one program.** Rustdoc joins them, so the SDK's two thousand take half a minute,
  with the features its line in `.config/long-tests.txt` adds. One example that cannot join makes rustdoc compile every
  one alone, a quarter of an hour, without a word. The rule `doc-example` finds the kind that did.
- **The long tests are one build and one run.** Every line of `.config/long-tests.txt` is compiled at once, and
  cargo-nextest runs the tests side by side while the run holds the GPU. When each line was a program of its own, its
  tests shared one process, and ten of them ran that process out of Metal's timers.
- **Test programs are compiled for the compiler's speed.** The seven large crates that an edit compiles again are not
  optimised, small crates lightly, and other people's fully (`[profile.dev]` in `Cargo.toml`). A crate whose tests
  compute for long belongs outside that list.
- **No empty test programs.** A library or program with no unit test says `test = false`, and a library with no doc
  example `doctest = false`. Cargo otherwise builds a program for each, and macOS scans every new program before it first
  starts, one at a time, at about a second for every 100 MB. The rule `test-flags` keeps the flags true.
- **Only what measures has the GPU to itself.** With twelve builders on one Mac, eleven runs once waited an hour for one
  lock while the processors idled, and nine of them timed nothing. A run of GPU tests fills the GPU by itself, so there is
  one of those at a time. A few captures, films, page checks and the pictures draw beside it. `quiet` waits for them
  all, lets nobody else begin, and holds Chrome and the simulator too, which draw on the same GPU. While both kinds
  wait they take turns of ten minutes, because at every change of turn the GPU idles until the last command has ended.
- **Builds come before a lock.** The locks are files in `~/Library/Application Support/Thrum/locks`, always taken in one
  order, so two runs cannot wait for each other for ever. A run waits fifteen minutes and then answers 75.
- **`check` does not compile incrementally; `quick` and `./dev cargo` do.** The compiler can crash on incremental
  state after a checkout changes revision. `scripts/build_folder.py` holds that state under 8 GiB a checkout, and keeps
  the build folder out of Spotlight's sight, which otherwise takes three of an M3 Max's cores while a checkout builds.
  It also removes the object files that rustc leaves on a Mac at each incremental build, which had grown to 25 GB in
  twelve checkouts. The `thrum` tool does the same after each build of a game.
- **Tests run one Rayon thread each in `quick` and `check`.** The runner already fills the processors. A test that
  proves work crosses threads asks for its own width.

<a id="the-guard-rules"></a>

## The repository rules

`scripts/repo_check.py` checks links and headings, the crate policy in `.config/architecture.toml`, the maturity ledger,
that every test file is built, and the **shape rules**. A shape rule finds a pattern the code is leaving behind, such as
an error passed as a string or a package that reads another's files. `RULES` in `scripts/shape_matchers.py` lists them,
each with the section of patterns that explains it and its remedy, which the failure prints.

Each rule is a ratchet, so nobody has to clean the codebase before a rule can hold and nobody is stopped by code they
did not write. `.config/shape-baseline.json` holds the count for each file, and the check has two halves:

- **The tree:** every file's count equals its entry. After you lower one, run `python3 scripts/shape_rules.py tighten`.
- **The history:** a rule's total may not exceed the lowest it has had on the first-parent history of `HEAD`. Adding a
  violation and editing the baseline to match is therefore refused. Moving code between files is free, because the total
  is what counts. A changed matcher raises the rule's version, which starts its history again.

A copy without Git history, as the game gate makes, gets the first half only. A shallow clone is refused. No flag skips
a rule: fix the code, or change the rule in front of a reviewer. State a rule in the code's terms, never as a demand for
a plan or a record.

`script-caller` has a catch. A script counts as used when `./dev`, CI, a suite, another used script or a tracked
document outside `docs/plans/` names it, so removing the last mention of a script from a guide fails the check. Delete
the script too.

<a id="the-kit"></a>

## The test kit

`crates/thrum-test-support` holds the jobs every GPU test repeats: the device, readback, waiting, a small target,
scratch folders, and the check that a WGSL record matches its Rust struct. `crates/thrum-fixtures` holds scenes that
more than one package draws, as plain data with no dependencies.

- **They are two packages** because the proving ground's library draws a fixture too. A dev-dependency cannot reach a
  library build, and wgpu test code must never reach one. `test-crate-edges` holds the edges, through `test_role` in
  `.config/architecture.toml`, and holds games outside the repository to the same rule.
- **One gate.** `gpu(test, backend)` gives a GPU, or prints `thrum-gpu-skip:` straight to standard error, where Rust's
  harness cannot swallow it, and the test returns. With `THRUM_REQUIRE_GPU=1` that skip is a failure.
- **One device recipe.** The kit opens the device the engine ships with, from `thrum-render`, and a test may only take
  limits or features away. `thrum-render`'s own unit tests use that crate's `test_device`: Cargo compiles a crate under
  test a second time, so its types would not match the kit's.
- **Waits have an end that shows.** `wait::until` fails the test at its deadline. `progress::Pending` is for one named
  result. A separate thread ends the process after 120 seconds and prints the last frame or tick seen, even when the
  test's own thread is stuck in the driver. Progress on other work never extends it.
- **Time is stepped.** `clock::ResidentClock` admits one due tick at a time. A test that read the wall clock while its
  world thread started late was refused for overload, and a longer deadline could not fix it.
- **A scratch folder goes even when its test is killed.** `Scratch::with_runner_cleanup` starts a helper outside the
  test's process group that removes the folder when the test is stopped by force. Large cooked folders need it, because
  destructors do not run then.

## Code this Mac never runs

- **Chrome and Windows, in `./dev check`.** It lints the SDK's Chrome code for wasm and type-checks Windows, because
  neither fault shows in a Mac build. The feature sets are linted one at a time, or Cargo would join their features and
  hide one.

<a id="other-platforms"></a>

- **Linux and Windows, in `./dev slow cross-target`.** `scripts/check_cross_target.sh` type-checks every target of the
  workspace. It links nothing and gives C and C++ build scripts stand-in compilers, so it proves that the code compiles
  there, not that it runs. Warnings are allowed.

<a id="what-ships"></a>

- **What ships, in the same command.** Dev-dependencies switch on the renderer's `creation-counters` and `test-support`,
  and Cargo joins features across a workspace build. So no workspace check compiles the code a player gets. The script
  lints the shipped Mac features, the iPhone build, and counters without pinned Metal, each in a build of its own.

## Reference pictures

`./dev pictures` (`tools/xtask/src/pictures.rs`) catches a change to the picture that nobody meant, and shows one that
somebody did. It builds the programs, takes the GPU and Chrome, draws every picture, and compares each with its PNG in
`tests/fixtures/pictures`. A run never stops at the first difference. [Where things live](../ARCHITECTURE.md#reference-pictures)
has the rulings on when a reference may change.

| Pictures | Drawn by | What they alone show |
|---|---|---|
| `valley-*`, 7 | the Mac's recipe, the portable recipe, Chrome | the proving ground by day, with a low Sun and at night: walking in, six ticks after a cut, and inside an object |
| `valley-letterbox` | both recipes, each with another surface format | the picture on a surface of another shape |
| `yard`, `street`, `room`, `doorway`, `template-3d`, `template-first-person` | both recipes | the standard look, which is what a maker sees |
| `clearing` | the Mac's recipe | skinned animals mid-stride, and trees far off |

- **A picture passes when nobody could tell it from its reference.** Three numbers say so, in `By::limits`. The average
  colour of any patch of 16 by 16 pixels may move by 0.75 of a step of 255. A hundred pixels in a million may move by more
  than four steps. The pixels may move by a quarter of a step on average. The patch is the measure that matters: rounding
  goes both ways and cancels in it, and light, shade, a shape or a shifted edge does not.
- **One reference serves every program that looks the same.** Both recipes of the proving ground and Chrome are held to the
  Mac's picture, Chrome with wider limits because its shaders and its texture filter round in other places. A program whose
  picture is meant to differ has a reference of its own, `<picture>.portable.png`.
- **The numbers come from planted faults.** Sums taken in another order, which change nothing but rounding, moved the worst
  patch by 0.34 of a step. A lamp 3% brighter moved it by 1.7 to 2.2, contact shade left out by 0.8 to 34, a
  shadow read one texel over by 6 to 45, a deer's joint that stopped turning by 20, one whose motion went unrecorded by 6,
  and one far post left out by 29. Chrome's own difference from the Mac is 1.9.
- **The pictures are the same to the bit from run to run,** because every program steps its clock by hand and draws
  off-screen. If one is not, that is the fault to find.
- **A run leaves the last one's pictures alone until its own are drawn.** It draws in a folder of its own, which then takes
  the place of `target/pictures`. A second run in the same checkout waits for the first before it builds anything.
- **`--accept` draws nothing.** It copies what the last run drew, so what is accepted is what somebody looked at, and
  names what that run did not draw. Git's difference and the commit message are the only record.

Until 24 December 2026 five sets of pictures had to be equal byte for byte, with a pinned hash for each. A change of
rounding in 51 pixels cost a refresh of all of them.

## Games outside the repository

`scripts/game_gate.py` builds a game against any engine checkout. The games repository is `thrum-projects/thrum-games`
beside the main checkout. `scripts/thrum_projects.py` finds it from Git's common directory, so every worktree finds the
same one, and `THRUM_GAMES` names another place. The gate works on a detached copy inside a folder of links, where
`thrum` and `thrum-games` sit side by side, so a game's `../../thrum/crates/…` paths need no edit and its lockfile is
not touched.

## What was tried and failed

- **One lane for everything that builds.** Seven builds in one folder ran one after another, and most of a check was
  spent waiting for a single compiler.
- **Apple's `footprint`, `sample` or a debugger in a test or a tool.** macOS may hold them until somebody at the Mac
  allows it, and an unattended run waits for ever. Read a process with a system call.
- **Running every test on every change** made each check as slow as the slowest crate.
- **Gating a whole test file on macOS** hid tests that need no GPU from Linux and Windows. `whole-file-gpu-gate` refuses
  it.
- **Returning early when there is no GPU** let a run pass that had tested nothing.
- **Raising a deadline** did not mend tests that lost their place on a busy Mac. Step the clock, or wait for a named
  result.

A slow test is made small and a failing one is fixed or deleted. There is no list of tests held out, and the names
exempt from the time limit may only fall (`limit-exempt`).

## Known limits

- No test runs on Linux, Windows or an iPhone.
- An edit that breaks the behaviour of a package that depends on yours shows only in `./dev check-all`, unless a kept
  timeline sees it.
- `./dev slow --continue` skips a tier that passed, even at an earlier commit. The table shows the commit of each
  result. After a fix, run the tiers it could touch again by name.
- The slower tiers run only when somebody asks, so a fault only they can see waits on `main` until then.
