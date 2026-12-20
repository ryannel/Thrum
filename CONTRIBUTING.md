# Contributing to Thrum

Use stable Rust and Python 3.11+. `./dev` selects the stable rustup toolchain even if a standalone
Cargo comes first on PATH. PowerShell users can use `./dev.ps1` with the same commands. The workspace lockfile is committed. Run `rustup run stable cargo fetch --locked` once on a clean copy; checks then use locked offline Cargo commands.

The Bash `./dev` launcher defaults to an empty `RUSTC_WRAPPER`, overriding machine-wide Cargo wrapper configuration.
Set `RUSTC_WRAPPER` explicitly when opting into a compiler wrapper for a particular invocation.
Both launchers set `CARGO_INCREMENTAL=0` for `check`, including the xtask build and its child Cargo
commands. The pinned compiler has failed verification with unstable incremental trait-obligation
fingerprints after revision changes; the check therefore does not reuse that query cache.

| Command | What it does |
| --- | --- |
| `./dev help` | List implemented contributor commands |
| `./dev check` | Before every merge, run repository guards, selected build and lint steps, selected CPU script suites and fast CPU tests of changed packages and declared readers. See [the tiers](ORCHESTRATE.md#test-tiers). |
| `./dev check-all` | The same with every workspace and feature-line CPU test and every CPU script suite, whatever changed; the main-branch check `workspace-tests` runs it on main after merges, at most every four hours (without a GPU lock). From GATE-TIME WP40 a change since its nearest passing ancestor that reaches no package, shared input or test list runs only what `./dev check` runs for it, plus the touched guards' controls |
| `./dev long-tests` | The main tier from `.config/long-tests.txt`, with a GPU required. Runs ignored long tests one binary at a time through Cargo, each device case alone and the binary's CPU cases together, and non-ignored feature-line device tests one case per process through cargo-nextest 0.9.150 or newer |
| `./dev gpu-tests` | Run displaced device tests from `.config/device-tests.tsv` (`--workspace`, `--changed`, `-p <package>`) or the under-one-minute shared render/GPU crate check (`--short`, from `.config/shared-gpu-checks.tsv`) outside merge admission, with `--record` / `--check-proof` for pre-review proof reuse |
| `./dev selection` | What `./dev check` would select for this checkout's change, and why |
| `./dev check-docs` | Local Markdown links/anchors, skill metadata, the maturity ledger's shape, design digests and dependency policy |
| `./dev check-web` | Lint the SDK, AudioWorklet, transport, V1 game, app and starter for `wasm32-unknown-unknown` |
| `./dev check-windows` | Type-check every target of every workspace package for `x86_64-pc-windows-msvc` with stable C/C++ stand-ins outside the checkout, as `./dev check` does on macOS when the change compiles Rust (macOS) |
| `./dev check-mobile-core` | Compile the portable core for ARM64 iOS device, iOS simulator and Android, plus the starter facade for iOS simulator |
| `./dev fmt` | Apply rustfmt |
| `./dev starter` | Cook and watch the [starter](examples/starter/README.md)'s assets and open its window (macOS) |
| `./dev scene <folder>` | The same for any scene package, such as your copy of the starter (macOS) |
| `./dev refresh-design-hashes` | Explicitly refresh current design digests after reviewing a design edit |

To rerun the offline finite-disk shadow diagnostic from the repository root, use
`python3 scripts/atmosphere_finite_disk.py`. It reports projected-chord and direct-ray coverage
on reconstructed terrain and caster cases, plus the work spent under each case's cap.

Before `./dev check`, run
`rustup target add --toolchain stable wasm32-unknown-unknown aarch64-apple-ios-sim x86_64-pc-windows-msvc`
to install the check's cross-compilation targets (the rule guard's, and on macOS the Windows type-check's), and `cargo install --locked cargo-nextest`:
`./dev check` runs its tests side by side through cargo-nextest 0.9.150 or newer, and stops before
any step with that command when it is missing or older.
For actual Chrome function: build with `sh examples/v1-game/web/build.sh`, then run
`node scripts/check_v1_browser.mjs --case all --output tmp/browser-check` (new output directory, Node 24, this M3 Max).
The material hook reload is compiled only into the development page: build it with `build.sh --dev`, then run
`--case material --web-root target/v1-game-web-dev`.
The compile alone proves no browser runtime behavior. The GitHub Actions
workflow is manual-only by owner decision; it describes Linux, macOS and Windows checks, plus Wasm
compilation. Run `./dev check` locally before committing. A configured job is not evidence it has run.
On macOS with Xcode, `./dev check-mobile-core` needs the pinned Rust targets
`aarch64-apple-ios`, `aarch64-apple-ios-sim` and `aarch64-linux-android` installed with `rustup target add --toolchain stable`.
It compiles only `thrum-core`; app packages, native activity/UI, devices and lifecycle remain separate checks.
`THRUM_PYTHON` can select the Python executable. Build products use `target/`, or an explicitly
owned `CARGO_TARGET_DIR`. `cargo clean` affects that build directory; inspect ownership before cleanup.

**Module build cache.** Orchestrate's `Build output:` line in `ORCHESTRATE.md` names the cache root,
`.git/orchestrate/build-output` in the main checkout, with one folder per module. In a builder's turn
(`ORCHESTRATE_ROLE=build` with a module folder set) in a builder worktree, `./dev` makes the checkout's
`target` a link to an output folder in `<root>/<MODULE>` before it runs any command, so plain `cargo` and every tool that builds
under `target/` use the cache; `./dev build-cache` does the same by hand. The main checkout, reviewers' and
planners' turns, merge verification's cache and merged batches keep a plain `target/`. Leased scheduled
checkouts of `workspace-tests`, `gpu-tests`, `long-tests` and `cross-target` each have a separate dependency
cache. A recreated checkout at the same path also has to take over and scrub workspace artifacts. One
checkout owns a module's cache. The next run's new worktree takes it over: the old checkout's link goes, only
registry and Git dependency output stays, because Cargo would run another checkout's workspace output as fresh, and
the output folder gets a new name, so no older link, such as a moved worktree's, leads into the new owner's output.
So a new worktree reuses the third-party build and compiles the workspace crates once; a turn in the same
worktree reuses everything. A held Cargo lock or a running program from the cache refuses a takeover, and that
checkout builds in its own `target/`. Each cache is capped at 24 GiB, trimmed by whole output folders, least
recently built first, and a cache unused for 48 hours goes when another module attaches; under 30 GB free, idle
caches of other modules go oldest first. `./dev build-cache report` lists the caches, their owners and output
folders, and `./dev build-cache release` gives up this checkout's link until its next `./dev`. To clear a module, delete
`<root>/<MODULE>` while none of its builders runs; the next attach starts cold under a new output folder name, so an
attached worktree's link leads nowhere until its next `./dev`, which takes the cache over. To turn the cache off, set the
`Build output:` line to `none` and fast-forward the main checkout; attached worktrees keep their links until
released or removed.

From an engine checkout, run `python3 scripts/game_rules.py /path/to/game` to check an external game's
portable rule sources. The command builds the rules in isolation and reports a conflicting root declaration
or a profile violation at its source line.

The SDK package name is set in `crates/thrum/Cargo.toml`, independently of the Rust
library name `thrum`. If the release name changes, run `python3 scripts/sdk_release_name.py`
to refresh the workspace references and the copy shipped inside the standalone CLI.

To reproduce the SDK's MCP target proof, run `python3 scripts/sdk_mcp.py <target>` from the engine
checkout. Use `offscreen` or `mac-metal` under the GPU lock, or `chrome-webgpu` under the Chrome
lock. The driver installs the tool, creates an outside 2D game, and saves its transcript and submitted
pictures under `.orchestrate/evidence/GAME-SDK/WP32/`.

To reproduce the SDK's two-build match admission proof on Mac, commit the candidate locally and run
`python3 scripts/sdk_match_build_identity.py`. It builds a disposable checkout twice, changes only the
collision sweep in the second build, then uses the real Mac carrier to check refusal before play and
advancing, equal confirmed state with a matching peer.

## Change the smallest complete interaction

Start from [the vision and scope document](docs/plans/VISION.md), your module in [the module list](docs/plans/ARCHITECTURE.md), the owning specification and affected contracts.
Describe the behavior, its state owner and observable result before adding APIs. Keep simulation rules
independent of rendering, transport and platform I/O. Local and remote inputs use the same validation
and authority; transport does not become a second gameplay implementation.

Use idiomatic Rust: modules express ownership, types distinguish identities/units/lifetimes where useful,
`Result` carries expected failure, and public APIs document invariants and error behavior. Avoid hidden
global state, unchecked assumptions at external boundaries and blanket lint suppression. Workspace lints
forbid unsafe code by default; a future necessary adapter must justify a narrow exception and its safety
invariants in review. The [Thrum engineering rules](.agents/skills/thrum-engineering/references/building.md) record how
to choose work, match rigour to state and shape code.

Add a crate only for a demonstrated boundary, reuse or platform/build need. Register it in
[architecture policy](.config/architecture.toml); all workspace crates inherit common package/lint settings.
The dependency guard checks direct workspace edges of every dependency kind, including renamed and
target-specific edges. It does not prove semantic authority or validate all optional feature combinations.
Every `Cargo.toml` under `crates/`, `tools/` or `examples/` must join the workspace and architecture registry. Direct
third-party dependencies require an exact `=version` registry requirement and a policy entry with declared
license, purpose and target/build cost; the guard cannot verify the upstream license or transitive closure.
Record dependency purpose, exact version/license and target costs before adding external libraries. Do
not vendor third-party engine code without source revision, applicable license/notices and a maintenance rationale.

`./dev check` must pass before a merge and runs pinned rustfmt, workspace Clippy, Rust tests and repository checks.
Clippy runs `all` and `pedantic` plus selected restriction lints (`Cargo.toml`, thresholds in `clippy.toml`)
with every warning denied. Suppress only with `#[expect(lint, reason = "...")]` on the narrowest item;
`#[allow]` is rejected and an unfulfilled expectation fails. Production code does not `unwrap` or print,
keeps `pub` for exported items only, and documents every unsafe block of an approved exception.

The repository check also keeps `#[cfg(test)]` to test modules in production files and requires a reason
on every `#[ignore]`. The size limits are generous backstops: a function fails above 200 lines, a
production file notes above 1,000 code lines and fails above 2,500, and a test file notes above 2,000 and
fails above 4,000 (blank, comment and inline-test lines excluded). A note asks whether the file still holds
one responsibility; split by responsibility, never to satisfy a count. Folder file counts and argument
counts have no limit.

For capability design and performance-sensitive implementation, use the owning design's
[cost account](docs/design/AI-PERFORMANCE.md#the-cost-account-in-each-owning-design). Consider repeated cheap work,
scaling, data movement and waiting before choosing representations. AI-manageable specialization, generated code
and target-specific paths can justify substantial internal complexity; document invariants, dispatch/validity and
regeneration, with relevant correctness and integration checks. Preserve the small public model. No new unsafe-code
allowance follows from this policy. Build verification alongside the selected implementation and report the scope of
any performance claim. Routine fixes need only their affected cost/behavior checks.

Test behavior and plausible failure, not implementation shape. For authority work cover rejected/stale
input and complete committed outcomes; for lifecycle work cover interruption and recovery. Keep small
fixtures deterministic within a stated envelope. No timing/performance claim follows from unit tests.
Run the affected target/feature combinations when added; whole-engine optimization needs the named
integrated workload and unchanged quality/correctness constraints in [AI performance](docs/design/AI-PERFORMANCE.md).

## Tests and the check

[The test tiers](ORCHESTRATE.md#test-tiers) say which tests run when, and the risk each tier accepts. This section
is how to work with them.

| Command | When it runs | What it runs | How long it takes |
| --- | --- | --- | --- |
| `./dev check` | Before every merge via `THRUM_MERGE_VERIFY=1 ./dev check`, and by hand | CPU guards, applicable lints and script suites, fast CPU tests of changed packages and declared readers, and, from GATE-TIME WP51, the same packages' doc tests and their feature lines' CPU cases that the workspace build lacks (a dependant's stay on main, and a line's device cases with `long-tests`). On macOS, when the change compiles Rust, `type-check, windows` type-checks every workspace target for `x86_64-pc-windows-msvc` (warnings allowed), so an Apple-only or Unix-only item in un-gated code fails before merge | Target about five minutes for a typical Rust change, p90 below ten minutes over a day |
| `./dev check-all` | Every four hours on main after merges (`workspace-tests`) | Every workspace and feature CPU case, every CPU script suite, refusal controls and doctests. A second stop under load with no other fault returns 75 (unjudged). | Check the scheduled attempts for the current load, including the first attempt |
| `./dev gpu-tests --workspace` | On main after merges, at most once an hour (`gpu-tests`); a GPU-only regression is found within about two hours | Every displaced fast device test and the game's draw-probe pass from `.config/device-tests.tsv`. From GATE-TIME WP41 it builds first and then takes a shared `gpu` slot itself, through the orchestrate script's `lock` command, for the device pass only. A case stopped by its 60-second guard runs once more alone. Exits 0 on a pass, 1 on a fault and 75 (unjudged) for a case stopped twice on a busy Mac or an unavailable device | Measure build, setup and execution separately. The 45-minute schedule limit covers the build, the 15-minute slot wait and the device pass; a slot not granted in the wait exits 75. |
| `./dev long-tests` | On main after merges, at most every four hours (`long-tests`) | Ignored long tests use their listed build, with overflow checks on in release. Non-ignored feature-line device tests use the debug build and Nextest's `main-tier` profile, with a 120-second limit per case; a case it stops runs once more alone after every line. A GPU is required. Exits 0 on a pass, 1 on a fault and 75 (unjudged) for a feature-line case stopped twice on a busy Mac or an unavailable device | Every binary is built first. The ignored binaries then run one at a time, each, like each feature line with a device case, under a shared `gpu` slot of its own that is released before the next (GATE-TIME WP41); a binary the inventory shows has no device case takes none. Include build time, slot waits and all attempts when comparing with the two-hour schedule limit. |
| `bash scripts/check_cross_target.sh` | On main after merges, at most every four hours (`cross-target`) | A type-check, with nothing linked, of every target of every workspace package for Linux and Windows (warnings allowed; Windows is already type-checked before each merge that compiles Rust on macOS, so Linux is what this adds); and Clippy with warnings denied, each in its own Cargo invocation, for the iPhone (`thrum-app`, `thrum-engine`, `v1-game-ios` on `aarch64-apple-ios` and `aarch64-apple-ios-sim`), the game's shipped Mac feature set (`v1-game` and `thrum-app` libraries and binaries, so the renderer has neither `creation-counters` nor `test-support`) and `thrum-render` with `creation-counters` but not `pinned-metal`. `--list` names every configuration | About three and a half minutes warm and six from cold, on this Mac under builder load |

**What `./dev check` runs.** After selection, the guards and selected CPU script suites can run alongside the
workspace build and lints. Each step runs when the change reaches what it reads (GATE-TIME WP38):

| Step | Runs when the change |
|---|---|
| Exact-baseline guard, repository guards, docs checks | Always |
| rustfmt | Touches a Rust file or a shared input |
| Workspace, Wasm and feature Clippy and the scoped test build | Reaches a package or a shared input |
| Doc tests and the feature lines' CPU cases of the packages the test build takes (GATE-TIME WP51) | Reaches a package or a shared input; the packages are the test build's, never a dependant of them |
| 2D profile guard and the game SDK surface and guide guards: the check itself | Reaches a package the guard reads (following normal and build dependencies within the Cargo features it enables, and registered `rule_package` entries with `default-features = false`), the guard's script or the files that script reaches, or its configuration |
| The same guards' refusal controls (`sim2d_profile.py controls`, `sdk_surface.py controls`) | Main only (`./dev check-all` / `workspace-tests`), never in `./dev check`; `steps::select` still marks touched guard-control inputs |
| A merge-tier script suite | Touches its inputs |

When a change reaches no package, the check skips the Rust test build, and says that neither the doc tests nor
the feature lines ran. Otherwise the doc tests of the packages the test build takes run with the Cargo features
the workspace build gives each, so an example passes or fails as it does on main, and each feature line of those
packages in `.config/long-tests.txt` builds only the binaries that hold a `cpu` case the workspace build lacks and
runs those cases, a process each under the ten-second stop and retry. So a planner no longer plans a hand run of
a package's doc tests before a merge. Each guard's reads are declared in
`tools/xtask/src/selection/steps.rs`. Add new reads there. `./dev` starts the check runner with its creator CLI
dependency disabled. `./dev play` and the default Cargo build enable it.

Both CPU checks forbid device acquisition with `THRUM_FORBID_GPU=1`. Nextest lists each selected build
including ignored cases. The check compares exact names and ignored flags with the inventory and the
selected CPU cases with the run report. Missing, unexpected or duplicate results fail.
`workspace-tests`, every four hours, includes the full downstream graph, CLI and prediction sound setup groups, every
package's doc tests, additional CPU cases on all feature lines (a dependant's, which a merge leaves out, included), the 2D and SDK refusal controls, and all CPU script suites including
`test_game_rules.py`, `test_exact_baselines.py`, `test_merge_verify.py`, `test_module_build_cache.py`,
`test_merge_window.py` and `test_verification_admission.py`. It runs the whole synthetic display suite.
Merge keeps its lease caller, policy and handoff cases. The exact-reference guard runs before every
merge. Run `python3 scripts/device_tests.py sdk-fixtures` to see which CPU cases require the
main-only SDK application fixtures. Nextest prepares the five dependency graph checks separately
so they stay on both CPU paths.

For registered SDK games the merge profile guard checks the macro expansion and compiled
declaration without default features. It still checks all six isolated profiles and the digest.
The hourly check runs the normal game with its defaults. The headless guard cannot issue a play receipt.

Wasm, native and feature lints precede the 2D and SDK probes. Both SDK guards use the CLI's
rustdoc wrapper to request JSON only in the rustdoc child. Their Cargo dependencies can stay
in the normal build directory.

The main-branch jobs share Cargo's workspace feature graph. They select test targets by name before
linking. `gpu-tests` lists and checks target names with device cases and `workspace-tests` covers
all remaining names, plus shared CPU targets and new or empty targets. Each compares the discovered
names and ignored flags to the same inventory. `./dev long-tests` lists every feature build with
a device case and checks the exact device results. The CPU job on main lists every other feature
build. For mixed builds it lists the targets with additional CPU cases, keeping the complete
listing if the line specifies no target names. The default of eight compiler jobs for scheduled
checks can split into five for release soaks and three for debug feature discovery. The device
tests wait for all release soaks and listings. A merge that needs all packages uses the same
CPU target names as the main-branch listing. This includes a control on a checkout equal to main.

[The case inventory](.config/device-tests.tsv) classifies device use by exact test case and build, not by
test names. When adding, renaming or moving a test or changing where it runs, update its inventory row.
Rows are order-free: Git combines rows that two branches add by union (`.gitattributes`), so they do not
conflict, and the repository guard still refuses a row whose case is gone and a case with no row.
Run `python3 scripts/device_tests.py discover tmp/device-inventory` and
`python3 scripts/device_tests.py verify tmp/device-inventory` to reconcile classifications against the Mac
harness lists without running the tests. The repository guard checks source anchors on every merge and
holds the workspace-wide distinct device case count at or below its historical low. Use
`python3 scripts/shape_rules.py tighten` after a count falls. Scripts that launch device proofs are
[listed separately](.config/device-test-paths.tsv).

**Merge Cargo cache on macOS.** Orchestrate's configured command can check an equivalent committed candidate in
one detached worktree under `$(git rev-parse --git-common-dir)/orchestrate/merge-cargo-v3/checkout`. Cargo keeps its
normal `target/` there. The cache holds an exclusive lease through the check and cleanup, with one candidate
at a time. Every check reruns its guards and selected tests. Cargo decides which builds are fresh.

Admission reserves 14 GiB for build growth above a 30 GB free-space floor, with room for a measured full-debug
check alongside any retained artifacts. When the cache exceeds 18 GiB, cleanup
drops obsolete SDK outputs and other disposable products. Among linked test units it then prefers to
discard device-only integration targets, followed by other executables in order of age. Shared names and
ignored-only targets stay in the latter group. An interrupted run or disk pressure can still require a reset. The command logs the candidate, merge base, disk accounting and
the reason for cleanup or fallback. A busy cache, insufficient space, local changes or different checkout
inputs send verification to the caller's worktree. Both routes use line tables when neither the dev nor the test
profile sets a debug level. An explicit setting leaves Cargo to resolve the debug levels and their inheritance.
Set `THRUM_MERGE_CACHE=0` in the orchestrate runner's environment to bypass reuse. Plain `./dev check` uses its checkout's build directory. Scheduled checks
use separate dependency caches as described above, with incremental builds and debug symbols off by default.

**Retained Mac merge verification.** The configured launcher streams the check output to orchestrate and to the
shared `.orchestrate/evidence/GATE-TIME/merge-verification/` archive. The archive keeps compressed stdout and stderr,
candidate and base, load samples, and the check's exit. A collector binds the emitted invocation ID to orchestrate's
timed row while its log paths exist and retains the push, merge and success memo history. An interrupted capture
remains incomplete. Routine compressed output is retained for up to 28 days or 512 MiB, with recent active runs
excluded from eviction.

For current performance, read the rolling day of `flow.checks.test_command` and `flow.merges` with
`python3 "$ORCHESTRATE_SCRIPT" flow --worktree .`. Inspect failures and successful Rust runs separately.
The original WP5 audit uses `scripts/verify_merge_window.py` with the `WP5/post-WP32` evidence folder
and `--archive .orchestrate/evidence/GATE-TIME/merge-verification`. A gap leaves that window incomplete.
Keep its activation marker intact.

**How it selects.** The change is every path that differs from the merge base with `origin/main`, including
uncommitted and untracked paths. A changed file in a package, including Markdown, selects that package's
fast CPU tests. Declared readers also run. Dependency reach still determines device proof reuse and the
inputs of guards and suites. `workspace-tests`, every four hours, covers the downstream packages. Outside every package, Markdown and
files under `docs/` or the root `tests/fixtures/` select only the tests a declared edge names for them. If you
add a Rust test reading `docs/`, `tests/fixtures/` or another package's files, add its edge to
`tools/xtask/src/selection.rs` in the same landing; `./dev check` runs the undeclared-read guard in preflight
and refuses any path literal that leaves its package with no declared edge or workspace dependency. Merge-tier script suites run when their own files or any of their
inputs change (walking suite package inputs over normal and build dependencies within their active Cargo
features, and running `test_shape_rules.py` and `test_shape_ratchet.py` once through `test_repo_check.py`
when `test_repo_check.py` is selected). The check derives inputs under `scripts/` from Python imports and spelled file names in the
suite and the files it reaches. If you add a suite that reads outside `scripts/` or reaches a script another
way, declare those inputs in `tools/xtask/src/selection/suites.rs` in the same landing.
A merge-tier suite with unknown inputs runs on every merge.

A shared input adds all merge guards, lints and script suites plus the runner's fast CPU tests. Shared
inputs are the root `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `clippy.toml`, `.cargo/`, `dev`, `dev.ps1`,
`tools/xtask/` and `.config/nextest.toml`. A path with no rule or a checkout with no merge base selects
every package for fast CPU tests. Run `./dev selection` to see the dependency reach,
selected steps and merge CPU packages. To check a proposed path, pipe one path per line to
`./dev selection --paths`. A read assembled at run time can escape the literal guard. The workspace
run every four hours covers it, so allow one interval plus admission and runtime for detection.

**The pass record.** Every `./dev check` that exits 0 on a clean committed tree, with no uncommitted or
untracked path, writes one entry, keyed by the command and the tree, in
`$(git rev-parse --git-common-dir)/thrum-pass-record/`. Every worktree, merge verification's own checkout and
the main-branch checks share it. A failed, stopped or unjudged run and `--replay` write
none, and an entry that cannot be read counts as absent. A check on a checkout that does not differ from main
judges only what differs from its nearest ancestor with an entry, searching 2000 commits back, and runs nothing
when the tip's own tree has one, printing the entry it relied on. With no entry in reach it runs the whole
workspace and says why. A checkout that differs from main still takes its change from the merge base. So a
check on main's tip judges what differs from its nearest passing ancestor: a test failing on main outside a
merge's selection no longer fails other modules' Ready for Review, and `workspace-tests`, every four hours, is where such a
test is found. Deleting the folder is safe: every command then runs whole once.

From GATE-TIME WP40 the three main-branch commands, `./dev gpu-tests --workspace`, `./dev long-tests` and
`./dev check-all`, keep entries of their own in the same store and judge what differs from their own nearest
passing ancestor, whatever main is. When that change reaches no package, no shared input and none of the test
lists in `.config/` they read, `gpu-tests --workspace` and `long-tests` exit 0 at once, build nothing and name
the ancestor, and `check-all` runs only the steps `./dev check` runs for the change plus the refusal controls of a
guard whose inputs it touches, and no Rust test. Otherwise each runs everything, as before; no main-branch check
selects by package. A run of one of them that fails leaves a failure record beside the store,
`thrum-failure-record/<command>/<commit>.json`. While it is in force, a run of that command on the failing commit
or on an ancestor of it takes nothing from the pass record and runs whole, so a confirming run on the last passing
commit really runs; a pass on the failing commit or a descendant of it drops the record. An unjudged run (exit 75)
leaves neither.

**Confirming and tracing a failure on main** (GATE-TIME WP42). The failure record also holds what failed: the
device cases of `gpu-tests --workspace`; the long-test binaries, their cases and the feature lines of `long-tests`;
and the steps of `check-all`, with the workspace tests step named by its failed CPU cases. It also says whether
that run ran everything else. A later run of the same command on the failing commit, or on any ancestor of it,
runs only those, and its first line says so (`retrace: ... this run takes only what failed there`). That is how
the script confirms a failure (the same command again on the same commit) and traces it (the command on earlier
commits, the last passing commit first), each step taking minutes where it took the whole command:

- On the failing commit a pass exits 0 and, when the first run there ran everything else, writes the commit's
  pass entry and drops the record. A failure exits 1 and leaves the record as it was.
- On an ancestor the run exits by what it ran, even where the ancestor has a pass entry of its own, so a fault
  that came from the machine still fails on the last passing commit and no commit is blamed. It writes no pass
  entry, changes none and leaves the record as it was. A recorded case, binary, line or step that does not exist
  at the ancestor counts as passing there and is named, so a trace ends on the commit that added it.
- A commit that is neither the failing commit nor an ancestor of it ignores the record. A record that names
  nothing, such as one left by a build error or by a run before WP42, makes a run on that commit or an ancestor
  run whole, as above.

To run the whole command by hand, whatever either record holds, add `--whole`: `./dev gpu-tests --workspace
--whole`, `./dev long-tests --whole` or `./dev check-all --whole`. Such a run writes its pass entry or failure
record as any whole run does. Deleting `thrum-failure-record/` in Git's common directory drops every record.

**Tests run side by side.** Each test runs in a process of its own, as many at once as the machine has cores,
across every test binary. So a test can't rely on another test having run first, or on a static it shares with
another test, and a mutex in a test file no longer makes tests take turns. A test that needs a device to itself
joins a test group in `.config/nextest.toml`, and one that starts a thread pool is given `threads-required`
there, in the landing that adds it. An assertion failure fails the check. Only a timeout qualifies for the isolated retry.

**Overlapping Mac merge checks share 14 slots during their first test passes.** The configured
merge command uses the same admission on the shared-cache and caller-local routes, for package
and whole-workspace CPU tests. Nextest keeps its groups and local thread count. Each test
waits for its configured weight before it starts, and a wait for a heavier case may leave slots
idle until enough are free. Admission counts toward the command's wall time. The ten-second
limit starts at launch. Serial retries, standalone checks and scheduled main-branch checks use
their usual scheduling.

**A test takes about ten seconds or less, or is a long test.** Ten seconds is measured with the test run alone,
in the build the check uses. The check stops a test still running at ten seconds and runs each stopped test once more alone after the
others. On the Mac the retry stops the test and its process group at thirty seconds of wall time. It passes
when the test passes its assertions and uses at most ten seconds of user and system processor time per
declared thread (one by default), including the work of processes it started and waited for. The report
gives both wall times, processor time, its bound and any observed load or overlap. Off the Mac a merge
retry keeps its ten-second wall limit. In `./dev check-all` the initial limit is also ten seconds and every
serial rerun has thirty seconds, with the main-branch verdict rule described below.

**A test in `./dev check` runs one thread wide.** The check starts every test process with Rayon's default
pool one thread wide (`RAYON_NUM_THREADS=1`), on both passes, so a loaded Mac does not stall a pool's joins on
workers it has not scheduled. A test that proves a route across threads builds its own pool of an explicit
width and declares that weight in `.config/nextest.toml`, through the default, `merge-first` and `merge-rerun` profiles.
`./dev check-all`, `./dev long-tests` and `./dev gpu-tests` keep the machine's width, so main still runs the
default pool. A test that can't be made fast
is a long test: it is marked `#[ignore = "long: …"]`, its binary is listed in `.config/long-tests.txt` with the
fault it leaves unguarded before a merge written beside it, and only `./dev long-tests` runs it. A new long test
needs a plan's done-when item that asks for it, and no shortened copy of it stays in the merge tier.
When a test is held out for failure, a planner writes its open fix package before the line lands.
A `not-run` entry carries `owner=<MODULE>:WP<n>`. A long line for a failure carries
`# held-for-failure owner=<MODULE>:WP<n>` and the fault. `./dev check-docs` fails either line when it names no
work package, one its module's done-when file does not hold, or one that is Done. A test held for its length alone keeps its plain line.

**A test proves its behaviour on the smallest world that shows it, and tests logic without a device.** The world
is the grid, valley, cooked store, count of entities, ticks or frames the test builds to run on. Use the
smallest one on which each assertion could still fail. What a CPU can decide, such as a selection, a layout, a
state machine, a record's bytes or a refusal, is tested without a GPU, and a GPU test covers only what a device
alone can show, at the smallest target and for the fewest frames that show it. [The test
tiers](ORCHESTRATE.md#test-tiers) give the full rules, and [the engineering
patterns](.agents/skills/thrum-engineering/references/patterns.md#tests) show how.

**A package's test files are modules of one test binary.** A package's integration tests build into one test
target, `it`, whose root is `tests/it.rs`, so the check links and starts one binary for the package rather than one
for each file. To add a test file, write `tests/<file>.rs` and add `mod <file>;` to `tests/it.rs`; its tests are
then named `<file>::<test>`. A file under `tests/` that no target compiles fails the repository guards, and a new
test target that no plan names fails the check, so in a package with no `it` yet, such as `thrum-render`, add the
test to a file that exists. The `[[test]]` entries left in a package's `Cargo.toml` are files that something names
by binary or that have to run apart, each with its reason beside it.

**After the merge, on main.** The script runs the main-branch checks on main's tip, as the `Main-branch check`
lines of [ORCHESTRATE.md](ORCHESTRATE.md#rules) say: `workspace-tests` runs `./dev check-all` (CPU workspace),
`gpu-tests` runs `./dev gpu-tests --workspace` (displaced device tests, which take a `gpu` slot themselves for the device pass), `long-tests` runs
`./dev long-tests`, and `cross-target` runs `bash scripts/check_cross_target.sh`, which type-checks the workspace for
Linux and Windows from the Mac (`./dev check` already type-checks Windows on macOS when it compiles Rust, so this adds
Linux) and lints the iPhone build and the game's shipped Mac feature set with warnings
denied (it needs `rustup target add x86_64-unknown-linux-gnu x86_64-pc-windows-msvc aarch64-apple-ios
aarch64-apple-ios-sim`, and uses rustup's toolchain ahead of any other `rustc` on the path). Both share the C and C++
stand-ins `./dev cross-target-env` keeps in one folder outside the checkout, so a warm run reruns no build script. A code change under
`target_os = "ios"` or `cfg(not(feature = "creation-counters"))` is compiled by no merge check, so a break there
can sit on main for about four and a half hours before this check finds it. A
failure there is run again once, then traced to the first commit that fails, and that commit's module fixes it. A
merge doesn't wait for any of them.

**A main-branch check has three verdicts** (`GATE-TIME` WP37). In `./dev gpu-tests`, the feature lines of
`./dev long-tests` and `./dev check-all`, a case stopped by its time limit runs once more, alone, after the others,
under the same limit (thirty seconds in `./dev check-all`), while the runner measures the Mac's load: the mean of
the runnable threads outside the retry, against the processor count. A pass there passes the run, and the closing
lines name the case and both times. Stopped again on a busy Mac (more runnable threads than processors), the case is
*unjudged*: the command exits 75 and names it with the measured value, and the script runs the check again without
blaming a commit. Stopped again on a quiet Mac it *fails* (exit 1), as does any assertion or runner error, whatever
else was unjudged. The ignored long tests, which have no limit, are not run again. A script suite that fails on its
own wait under load is its owner's to fix.

**Running tests by hand.** From the repository root, with the toolchain `./dev` uses:

- one file's tests: `cargo nextest run --locked --offline -p thrum-core --test it -E 'test(/^clock::/)'`;
- one test: `cargo nextest run --locked --offline -p thrum-core --test it -E 'test(=clock::display_callbacks_do_not_set_simulation_rate)'`;
- one long test, the way `./dev long-tests` runs it:
  `CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=true THRUM_REQUIRE_GPU=1 cargo test --locked --offline --release -p v1-game --test exit_scene -- --ignored --exact movers_keep_their_authored_loops_after_a_stepped_hour`.
  Leave out `--release` for a binary the list builds `debug`;
- the whole main tier: `./dev long-tests`;
- touched-crate or module GPU tests: `./dev gpu-tests --changed` or `./dev gpu-tests -p <package>` (add `--record <path.json> --module <MOD> --item-proof <desc>` to write a pre-review proof record, and `./dev gpu-tests --check-proof <path.json>` to verify reuse when only unrelated files changed);
- under-one-minute shared render/GPU crate check before review (outside merge admission): `./dev gpu-tests --short` (mapped in `.config/shared-gpu-checks.tsv`, reporting admission, build, setup and execution times separately).

`cargo test -p <package> --test it <file>::` also runs one file's tests, but in one process on several threads,
not side by side as the check runs them.

On this Mac, broad `./dev check` and `./dev check-all` commands queue in arrival order within each
caller worktree, before Cargo bootstrap. Checks in independent worktrees can overlap, including a
configured merge and the whole-workspace check on main. The detached Cargo cache has its own exclusive
lease. A configured merge that finds it busy checks in its caller worktree, and both configured merges
share the same 14 units of test capacity. A checkout stays leased through its last delegated test,
even if the driver exits. Admission time counts toward the command's elapsed time, not a test's
execution limit. If a queued checkout's inputs change or cannot be verified, the command returns 75
without starting the check. Focused replays keep their existing scheduling.

**Reading the check times.** The exact-baseline and repository guards run first. After rustfmt,
script suites run beside the workspace Cargo steps. On main the external game rules suite also runs
in parallel with its own build directory. A local `./dev check` lets every lane finish and reports
every failed step. A queue check (`THRUM_MERGE_VERIFY=1`) stops the other processes at the first
failure. Fix that step and rerun the check locally to see the rest.

- Read the total for elapsed wall time. Individual steps overlap. The tests step includes building,
  listing and running the binaries.
- The report lists the ten slowest tests and shows the first attempt and isolated retry for every
  test stopped at ten seconds.
- The sum of individual test times measures work across cases. The device share is zero in both CPU
  commands, `./dev check` and `./dev check-all`.

The check imposes limits on individual attempts. The scheduler can also impose an outer deadline.
Compare the same step across checks under similar builder load.

## Review and evidence

Evidence is never committed. A run record, a review capture or a log goes in the working folder,
`.orchestrate/evidence/<MODULE>/`, which every worktree on this Mac shares and Git does not hold; keep its
reproduction record (command, revision, tool versions, SHA-256) beside it. Data a check reads is test data,
tracked in `tests/fixtures/<module>/` or beside the crate's tests. A module's record of what it copied, from
where and under what licence is tracked at `docs/provenance/<MODULE>.md`. The merge refuses a new or changed
file under `docs/evidence/`. Large captures stay in `tmp/<task>/`. If a reviewer on another worktree must watch
a 60 MB capture that cannot sit in the working folder, run
`python3 scripts/evidence_store.py put tmp/<task>/capture.mp4 --path docs/evidence/MODULE/capture.mp4`: the
logical path is a name, never a tracked file, and the bytes go to the local store. Commit only the manifest it
updates, `.config/evidence-manifest.json`; the reviewer runs
`python3 scripts/evidence_store.py restore docs/evidence/MODULE/capture.mp4` for an ignored copy. Verify
recovery before cleaning your scratch source. The shared local store, in `thrum-projects` beside the main checkout, has no remote
backup; a lost disk loses new local captures. Historical entries restore from Git in any full clone.
[Bulk review evidence](docs/ASSET-LIFECYCLE.md#bulk-review-evidence) explains missing local files, overrides
and hash verification.

For unattended submitted-output images and elapsed-time motion on Mac, use the [capture runbook](docs/CAPTURE.md).

For GAME-SDK solo save and replay, run the target cases in
[sdk_recording.py](scripts/sdk_recording.py) with the locks named by WP13.
It installs the candidate tool outside the checkout and uses
[sdk_recording_browser.mjs](scripts/sdk_recording_browser.mjs) for the two Chrome cases.

Explain the result, rationale, tests actually run and remaining limits. Update the owning specification when
behavior changes, and the capability's row in the maturity ledger only when the landing changes what the row says
([the five rules](docs/design/MATURITY.md#what-a-landing-writes)); most landings write nothing there. Visible output is captured and checked as in the
[Thrum engineering rules](.agents/skills/thrum-engineering/references/building.md#which-claim-needs-which-evidence). The lead runs
orchestrate's `review` command for work packages marked Ready for Review ([project settings](ORCHESTRATE.md)).
Owner feedback is asynchronous and never blocks work. Current design digests, in
`docs/design/design-digests.json`, are refreshed by `./dev refresh-design-hashes` after reviewing the diff; this
changes no maturity row.
Documentation-only changes need `./dev check-docs`, not an unrelated engine test campaign.

Keep compact reproducible evidence, in the working folder, with exact source/build/fixture identity. Do not commit generated
build trees, transcripts, every rejected asset or bulk captures. [Storage rules](docs/ASSET-LIFECYCLE.md)
cover promotion and closeout. There is no remote or release configuration implied by this scaffold;
package publication is disabled pending a deliberate distribution and licensing decision.

The macOS V1 game accepts the comma-separated `THRUM_HARDWARE` launch list. A bare name
such as `ray-query` is required. A trailing `?` makes it preferred, as in
`THRUM_HARDWARE='ray-query?'`. Captures require all listed hardware. For a window launch,
the registry can decline an unavailable preference or retry a failed request once without
preferences. A host can supply typed requests through `Game::hardware_requests`.
Enabling ray queries admits the device feature. Scene preparation separately decides whether
to allocate and rebuild a ray structure.

## Exact image baselines and the reference guard

No exact-image proof is needed before a merge. After merges, the main-branch check `exact-images` runs
`python3 scripts/exact_baselines.py verify --full` on main's tip, in a clean checkout of its own. It needs
this Mac's Metal device, Chrome and at least 16 GiB free. It builds release native and Wasm outputs, cooks
fresh content, and compares both native matrices and all four Chrome sets exactly. One run covers every
commit merged since the last. A failure that holds on a second attempt is traced to the first failing
commit, and that commit's module fixes it or the commit is reverted. A mismatch names the baseline and its
owner; only that owner can refresh retained references under
[the baseline rules](docs/plans/ARCHITECTURE.md#exact-baselines).

Orchestrate's `main-check exact-images` command reports the run status.
The scheduled check runs independently of work-package completion.

The [registry](.config/exact-baselines.json) lists references, comparison files and covered paths.
`./dev check` runs the CPU-only `python3 scripts/exact_baselines.py guard`. It refuses changed references,
comparison files or baseline definitions unless their pins and refreshes are updated. Each pin hashes the
definition and the paths and Git object IDs of all protected files in HEAD. The guard prints the computed
pins; copy them into the registry after committing the protected changes. A refresh records `anchor` (an
existing anchor in `docs/plans/ARCHITECTURE.md`), `module` and the work package ID in the registry's `milestone` field.
A changed pin needs a changed refresh. Commit the registry update before checking; uncommitted protected changes fail.
A full run keeps compact records
with revision, binary/Wasm hashes, cooked root, comparisons and elapsed time; successful bulk frames are
removed after the owner publishes their comparisons or complete motion verification; source manifests and
sample identities are archived first. Failed captures remain for diagnosis.

A planned refresh needs a ruling in the baseline rules: regenerate and commit the references on the candidate,
hold the `gpu` lock for `verify --full`, update the pin and refresh, commit, and merge everything in one
landing with `agent_loop.py merge`. An owner editing a comparison file also updates each affected pin and
refresh, naming its ruling or the rule assigning ownership. Adding or redefining a baseline needs a correct
pin and refresh. To retire one, a planner moves its identity and owner to the registry's `retired` list with
a refresh naming the ruling that ends it. Removing an entry without retirement fails against the registry
at the merge base with main. Covered paths key the run's record; they impose no pre-merge image run.
The verifier keeps 48 completed runs' compact records and the latest failed run's captures in its own
`tmp/baseline-guard/`, pruning older completed runs at startup; incomplete runs are preserved for diagnosis.
