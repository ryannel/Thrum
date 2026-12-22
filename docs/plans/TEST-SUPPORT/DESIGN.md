# Test support: one GPU gate, one test device, shared fixtures

14 November 2026, revised 15 November after [the first design review](../../../.orchestrate/evidence/TEST-SUPPORT/design-review.md),
and on 20 November, when [the kit](#the-kit) and WP3 and WP4 were added from the cleanup review, and again that day
after the kit's design review and the hardening pass, when WP5 was added ahead of them. Revised once more that day
after WP2's third failed review: [other platforms](#other-platforms) is new, and WP2's items changed with it. Nothing
WP1 is held to changed. Revised 21 November, when [writing a test](#writing-a-test) and WP6 were added, and again
that day after WP3's first review: [Proof](#proof) says how a test another module removed counts. Revised 22
December, when [fast shader record reflection](#fast-shader-record-reflection-wp10) and WP10 were added, and again
that day after its design review.
[Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-4-the-code-review-and-the-games-separation) ·
[the code review](../../../.orchestrate/evidence/code-review-2026-11-14/CODE-REVIEW.md), theme T6 ·
[patterns: tests](../../../.agents/skills/thrum-engineering/references/patterns.md#tests)

## The request

The owner asked for the review's fixes to be planned and driven. The lead's task for this module: "test support
and one GPU gate (T6)", after the confirmed bugs and the typed records, and before the device recipe.

On 21 November the owner approved a set of test guard rules for planning: "Yes, plan it." Their purpose is that
the fast-test habits (small worlds, CPU first, few binaries, long runs off the merge path) hold "without anyone
remembering them". The rules a merge's check enforces are [GATE-TIME](../GATE-TIME/DESIGN.md#the-guard-rules)'s.
This module's part is the lead's task for the engineering skill: "one short block on writing a test that
replaces the "Unit tests" and "GPU tests" rows rather than adding to them, with pattern entries the new rules'
messages link to". The block's five lines are given: "prove a behaviour on the smallest world that shows it;
test logic on the CPU and open a device only for what a GPU alone can show, at the test kit's small target; step
simulated time, never wait on the clock; add to an existing test binary; a full-size or long run is a main-tier
test and needs a plan's say." And: "The owner keeps always-loaded text short: the block stays about that size
and AGENTS.md gets nothing." The kit's small target did not exist, and is planned here.

## Purpose and who it is for

Tests are four fifths of the renderer's code, and they are where a new builder looks for a shape to copy. Today
they hold about 130 adapter requests and 15 local device helpers. GPU tests are gated four ways: a whole file
behind a macOS condition, which hides 13 CPU-only graph tests from Linux and Windows; a condition on each test; no
gate at all, which panics on a machine with no adapter; and a silent early return, which passes. `./dev check` runs
`cargo test --workspace` on every platform, and CI lists Ubuntu, macOS and Windows. This module gives tests one
answer. Its users are builders, and reviewers who need to know that a green run ran.

## Mechanisms

**1. Two packages, split by who may depend on them.**

| Package | Holds | May be depended on |
|---|---|---|
| `crates/thrum-test-support` | The GPU gate and the test device. It links wgpu | As a dev-dependency only, by any package |
| `crates/thrum-fixtures` | Fixtures: scene data that more than one package draws. It depends on nothing, wgpu and the workspace's packages included | As a dev-dependency by any package, and as a normal dependency by the proving ground alone |

The split is needed because the first fixture has a consumer that is not a test: the proving ground hosts the
mixed-mesh field in its library, on the Mac and in the browser, and `thrum-render`'s visibility tests draw the same
field. A dev-dependency cannot reach a library build, and the GPU gate must never reach one. Two packages make the
rule a fact about Cargo edges that manifests alone decide; one package with a feature for the gate would let
feature unification pull wgpu test code into a normal build.

Both packages are registered in `.config/architecture.toml` with a `test_role` (`"support"` or `"fixtures"`), and
the proving ground is named once under `[boundaries]` as `proving_ground`. One rule, `test-crate-edges`, reads that
registration and refuses every other edge: a normal or build dependency on the support package from anything; a
build dependency on the fixtures package; a normal dependency on it from any package but the proving ground. The
game gate's `boundary` runs the same rule on a game, so a game may use either in its tests and ship neither.

**2. The gate asks a question with one answer.** A GPU test starts by asking the gate for a GPU.

- With an adapter, the test runs.
- With none, the gate reports the skip and the test returns. The report is one line,
  `thrum-gpu-skip: <test>: <reason>`, written to the process's standard error handle and not through the print
  macros. Rust's test harness cannot report a skip at run time and it captures the print macros of a passing test,
  but it does not capture the handle: [a probe](../../../.orchestrate/evidence/TEST-SUPPORT/planning/skip-line-probe.md) on the
  pinned toolchain shows the line in an ordinary run. So a skip is visible in `cargo test`, `./dev check` and every
  pinned check, with no flag.
- With `THRUM_REQUIRE_GPU=1` and no adapter, the test fails with the same reason. `./dev check` sets the variable
  on macOS, the one platform every target runs on, so on the Mac a missing adapter can never pass for a run, and a
  run that passes with the variable set is a run in which no gated test skipped. The support package is a process
  edge, so it may read the environment; [REPO-RULES](../REPO-RULES/DESIGN.md)' `library-env` rule exempts a package
  registered with `test_role = "support"` and no other.
- A test that needs one backend says so to the gate (`Metal`, for the native segment), and is gated on the test,
  never on the file.

**3. The device comes from the recipe, and the gate is wgpu-level.** A crate that depends on `thrum-render` cannot
hand `thrum-render`'s own unit tests a value typed by `thrum-render`: Cargo builds the crate under test a second
time, and the two copies' types differ. So the gate itself deals only in wgpu types (instance, adapter, the skip),
and has no dependency on an engine crate. The device then comes from [HOST](../HOST/DESIGN.md)'s one recipe in
`thrum-render`: `thrum-render`'s tests call it directly, and every other crate gets gate and recipe together
through a `render` feature of the support package.

A test asks for its device as the recipe defines it: by profile, optionally with a **restriction**, which lowers
limits or removes features from what the profile asks and can add nothing. Restricted devices are test inputs that
exist today and must survive: `thrum-sea`'s `portable_limits_gpu` builds a device with seven storage buffers a
stage to prove that the sea refuses it before shader preparation, and the sea's harness runs once on WebGPU's
default limits and once on the adapter's. Those are the native profile restricted to seven buffers, the portable
profile, and the native profile.

Until `HOST` WP1 lands the recipe, WP1 here answers the same request (profile and restriction) from a stand-in in the
support package, with the features `DeviceCapabilities` already names. WP2 replaces the stand-in's body with the
recipe; no test changes again.

**4. Fixtures are plain data, and each exists once.** A fixture is data and the functions that build it, with no
type of any game or engine crate; each consumer converts it to its own types at its edge. This module owns the
fixtures package, its rule and what a fixture is. The first fixture is the mixed-mesh field: its entities,
materials, camera path, prop meshes and the day cycle its tests light it with, which `thrum-render`'s visibility
tests compile from the game's source today. [GAME-SPLIT](../GAME-SPLIT/DESIGN.md) WP2 creates the package with that
fixture, because the visibility tests are held until then; after it, the field's data is defined in
`thrum-fixtures` and nowhere else. A fixture that is one crate's own data stays in that crate behind its API.

**5. Rules hold the shape.** `device-request` (no adapter or device request outside the recipe and the gate),
`whole-file-gpu-gate` and `path-attribute` are [REPO-RULES](../REPO-RULES/DESIGN.md)' ratchets. This module brings
them to zero: first in the crates no builder is working in, then across the renderer and the examples.

<a id="the-kit"></a>

**6. The kit: a job every GPU test repeats is written once.** Added 20 November 2026 from section 5 of the
cleanup review, which is kept in the main checkout at `/Users/ryannel/Workspace/thrum/tmp/cleanup-2026-11-20/`
(`REPORT.md`, with each finding and its verifier's note in `results.json`). After WP2 every GPU test goes through
the gate, but each file still writes the same jobs by hand: about 44 staging readbacks, a gate-and-device
prologue at about 286 sites, five reflection tests of WGSL records, and its own frame waits, scratch folders and image
writers. The kit is in `thrum-test-support`, which every engine test already depends on. It covers tests under
`crates/` and the kit scenes; the game's own tests keep their helpers, because they leave with the game and may
use only the public API.

The kit is built before it is adopted. The copies were multiplying while the plan waited: hand-written readbacks
in test files went from 10 to 34 in a week, and hand-written deadline asserts from 64 to 145. So WP5 builds the
kit's functions and adds two rules through [REPO-RULES](../REPO-RULES/DESIGN.md)' rule engine, as WP1 added
`test-crate-edges`, each entered at the count of the commit it lands on: `test-readback`, a buffer mapped for
reading in a test file outside the kit, and `test-deadline`, a hand-written deadline assert in a test file. The
engine holds a count that can only fall, so from then on a new test uses the kit or fails `./dev check`, and WP3
converts what is already there.

- **Readback** (R4-01, L7-06, L3-01, R5-08), in wgpu types only: read a buffer, a whole mip of a 2D, 3D or array
  texture or one layer of it, or a byte range of either, with one bounded wait. It has two forms, because some
  tests must read inside the encoder under test: one submits its own copy, and one appends the copy to the
  caller's encoder and waits on that submission. When WP3 takes `test-readback` to zero under `crates/` and the kit
  scenes, a site that does a different job keeps its code and is exempted by name in the rule, with its reason: a
  test that yields to a browser timer on wasm, one that maps a range the engine copied into itself inside the
  host's retirement loop, and those that poll the host between submissions on purpose.
- **The prologue** (R4-03, R5-06): one call asks the gate for a GPU, on Metal where the test says so, opens the
  recipe's device by profile and restriction, and returns the device and queue, with the capabilities through
  the `render` feature. By mechanism 3 a value typed by `thrum-render` cannot reach `thrum-render`'s own unit
  tests, and those are 160 of the 286 prologues. So they get the same one call from the crate's own
  `test_device`, typed by the crate: it asks the kit's gate, which deals only in wgpu types, and opens this
  build's recipe. A local wrapper that differs for a real reason (a fresh adapter, a hardware override, a
  generation) shrinks to a call and stays. A test that asserted Metal keeps failing without it on this Mac: the
  prologue never turns that failure into a skip here.
- **Waiting, scratch and images** (G2-06, L1-08): one wait with a deadline, one scratch folder that removes
  itself, one PPM writer, and a counting allocator type. The wait serves a frame's completion and the deadline
  loops tests write by hand. WP3 converts the frame waits; the hand-written deadline asserts, in about 61 files,
  are not swept here. They stay under the frozen `test-deadline` count, a new test uses the kit's wait, and a
  conversion that removes one lowers the count. The allocator type counts allocations and bytes on the calling
  thread, behind a switch the test turns on, because the six copies it replaces count one or the other: a
  converted test counts what it counted before. A `#[global_allocator]` cannot live in a crate every test
  links, so each binary that counts declares its own static of the kit's type. Quantiles are not shared, because
  one rule would move recorded tripwire percentiles by a rank. A test that fails because the clock refuses under
  overload is not made to pass by a longer deadline, and is left as it is.
- **Record reflection** (L6-01, L3-02): one check that a crate's WGSL records match its Rust structs in member
  offset, size and scalar kind, built from the renderer's checker. It takes a declarations-only source and
  member aliases, because water's and the asset crate's shaders do not parse alone and name members differently.
  The renderer's own record test, the sea, the asset crate, water and clouds call it, and the three copies of
  the bound-struct walk and the sea's second layout type go. Each crate's `wgsl_records` test target keeps its
  name, which open and Done checks run. A check that does more stays: the view record's literal offsets, and naga
  validation of the cloud and weather shaders. The shared check is stricter than the sea's and the asset crate's
  were, and may find a record whose size or scalar kind is wrong. Fixing a record is engine code, which this
  module must not change: that crate's test keeps the comparison it made before for that record, and the log
  names the record and the module that owns it.
- **The cooked game** (G2-07): the proving ground's cooked tests build the same cooked game about twenty times,
  in two shapes. One fixture in the proving ground's test support makes the scratch store, the cook, the device
  for a draw path and the host. Each case keeps its assertions and the device it had: the generation it passed
  to the recipe and its assertion on the execution path. The fixture shares code, not a device or a lock, so no
  test that ran beside others now waits for one: the cleanup's purpose is a shorter check. The cooked fault
  test, which is behind a Cargo feature, is left as it is.

<a id="other-platforms"></a>

**7. Linux and Windows are checked from this Mac, by type.** Nothing runs Thrum's tests on Linux or Windows: no
target in the project settings is there, and CI is started by hand. But taking an OS condition off a test hands its file
to those platforms' compilers, and a compile of a few named targets, or one for another Apple target, does not
show what they will make of it: an Apple-only dependency or a macOS-only import is found only by compiling
everything for them. So the claim is made checkable here. One tracked command, `scripts/check_cross_target.sh`, type-checks every target
of every workspace package (libraries, binaries, examples, tests and benches, with default features) for
`x86_64-unknown-linux-gnu` and `x86_64-pc-windows-msvc`, and fails on an error in either. It links nothing. The
workspace's C and C++ build scripts cannot cross-compile from a Mac, so they get stand-in compilers that write
empty outputs, and the one binding generator among them gets the SDK's own headers.

It shows that the tests build on those platforms: each `cfg`, import and dependency resolves. It does not show
that they link, that the C and C++ build there, that doc tests build, or that anything passes when run. Warnings
do not fail it: helpers that only macOS-gated tests use are unused elsewhere, and a lint-clean build there is not
claimed. The two things a type-check cannot see are held by reading: that no OS condition hides a test that
needs no GPU, which `whole-file-gpu-gate` covers for files and modules, and that every GPU test asks the gate
first and asks for Metal where it needs Metal. A GPU test passing on another backend is not claimed anywhere,
because nothing is qualified there.

The check takes about a minute for both targets from cold, with no lock. It belongs to the main tier of
[the test tiers](../../../ORCHESTRATE.md#test-tiers) all the same. The merge tier holds what would stop every
builder, and a break here stops none: nobody builds for these platforms. The risk accepted is that a change which
breaks the Linux or Windows build of a test reaches main and sits there for up to an hour and one run, until the
lead gives its module the fix. WP2 adds this line under the settings' Rules, in these words:

```text
- **Main-branch check cross-target:** `bash scripts/check_cross_target.sh`; every 1h; timeout 15m  *(planner, 20 Nov 2026: the Linux and Windows type-check of the tests runs on main, not in a merge's check)*
```

<a id="shipped-configurations"></a>

**7a. The iPhone build and the game's shipped Mac feature set are linted by the same command (WP9).** Added 13
December 2026 from the [code review of 12 December](../ARCHITECTURE.md#track-12-the-code-review-of-12-december),
findings GR1-2 and GAP5-1. Two things a player is given were compiled by no check:

- **The iPhone build.** About 230 `target_os = "ios"` sites, the UIKit shell in `thrum-app`, the SDK's iPhone
  launcher and the iPhone branches of the audio output and the Apple tile path are compiled only when someone
  builds for the iPhone by hand. Breaks reached main twice before and were found by later work. On 13 December
  the build had been broken for eight days: `examples/v1-game/src/host/scene_source.rs` names a star catalogue
  that the iPhone build leaves out (`106cbe463`, 5 December), with eleven lint warnings behind the error.
- **The shipped Mac feature set.** Four packages' dev-dependencies turn on `thrum-render`'s `creation-counters`
  and `test-support`, and Cargo unifies features across one invocation. So every workspace-wide lint, test and
  type-check builds the renderer with them, and the code the game ships without them (the device site in
  `runtime/creation_off.rs` and about 150 `cfg(not(feature = "creation-counters"))` arms) is never compiled on
  the Mac. On 13 December it compiled, with one unfulfilled lint expectation in the pinned `wgpu-core`.

From WP9 `scripts/check_cross_target.sh` also lints these, with warnings denied, each in a Cargo invocation of
its own so that no other package's features are unified in:

| Configuration | Packages | For |
|---|---|---|
| The iPhone | `thrum-app`, `thrum-engine`, `v1-game-ios` | `aarch64-apple-ios` and `aarch64-apple-ios-sim` |
| The shipped Mac feature set | `v1-game` and `thrum-app`, libraries and binaries only, so no dev-dependency applies | the Mac host |
| Creation counters without pinned Metal (the medium finding GAP2-3) | `thrum-render`'s library | the Mac host: it compiles, or the crate refuses the pair with a `compile_error!` that names the missing feature |

The Linux and Windows type-check is unchanged and still allows warnings. `--list` prints one line for each
configuration the script checks, so a reader and a check can see what it covers. As built in WP9, the third
configuration compiles: the creation site's plain path is chosen by `native_pinned_metal`, not by the OS, so no
`compile_error!` is needed. The script uses rustup's toolchain, the one `rust-toolchain.toml` names; an older
`rustc` elsewhere on the path can report lints, such as an unfulfilled expectation in the pinned `wgpu-core`, that
the named toolchain does not.

These run on main in the `cross-target` check, every four hours, and not in a merge's check: each is a second
build of the renderer and what depends on it, and a merge's check is planned at about five minutes. The risk
accepted is that a break sits on main for about four and a half hours, where the iPhone's sat for eight days;
the script then traces it to its commit. This is an assumption in [the plan](PLAN.md). The SDK's Chrome code,
which changes weekly and shares the wasm build the merge already makes, is linted in the merge check by
[`GATE-TIME` WP44](../GATE-TIME/DESIGN.md#the-sdks-chrome-code-is-linted-before-a-merge-wp44).

<a id="writing-a-test"></a>

**8. How to write a test is said once, in five lines, and the kit has the target they name.** WP6 builds both. A
habit that lives only in the project settings is read by planners and reviewers; a builder about to write a test
reads the engineering skill. So the skill carries the habits, and the settings stay the authority for them.

- **The small target.** A GPU test that draws needs something to draw to, and each file makes its own today:
  the widths written in test files run from 1 texel to 640. The kit's `target` module gives it in one call, in
  wgpu types alone as mechanism 3 requires: a colour target, with a depth target where the test asks, at the
  kit's one small size. The size is a constant, so a test that drives a host passes the same size to it. The
  kit chooses the size once: 64 texels a side is, after a single texel, the commonest width in the test files
  today, and small enough that a clear, a draw and a readback cost milliseconds while a mip chain still has
  levels. A test whose subject is a size, such as a resize or a tiled recipe, says so and keeps its own. Existing tests are not moved to the target: that would
  change what they assert, which this module must not do. `GATE-TIME` WP9 and WP3 may use it where they make a GPU
  test's target smaller.
- **The block.** In the skill's adopted-shapes table the rows "Unit tests" and "GPU tests" go, and one block
  stands in their place with the five lines the owner approved, each a link to its entry in the patterns
  reference. What the two rows said, the unit-test layout and the GPU gate, is already in the patterns'
  Tests section and is one link from the block. The skill is loaded whenever an agent writes code here, so the
  block is about the size of the two rows it replaces, which were 57 words: the skill grows by no more than
  about forty words from its 1,657. `AGENTS.md` and `CLAUDE.md` get nothing.
- **The entries.** The Tests section of the patterns reference gains one entry for each line, under fixed
  anchors, because `GATE-TIME` WP12's rule messages link to them: `the-smallest-world`, `logic-without-a-device`,
  `simulated-time`, `an-existing-test-binary` and `a-main-tier-test`. An entry says what to write, with the call
  or command to copy, and what a builder does when the habit cannot hold. For a full-size or long run that is: it
  needs a done-when item that says what only it can show, so a builder with none writes the proposal in its
  module's log for a planner. The entries state no limit of their own. The ten-second bound, the tiers and the
  guard rules are in [the test tiers](../../../ORCHESTRATE.md#test-tiers), and an entry links there, so one
  place changes when a limit does. The entry on an existing test binary holds before and after `GATE-TIME` WP11:
  a test goes in a test file that exists, and where a package has the one test target `it`, a new file is a
  module of it. `GATE-TIME` WP12 adds each rule's name to the entry its message links to.
- **Simulated time.** The entry on time separates two waits. A test that needs the world to advance steps the
  engine's clock by ticks or frames, and never sleeps or polls the wall clock for it. A test that waits on the
  device, for a readback or a submission, uses the kit's `wait::until`, which `test-deadline` already holds.

WP6 is built before WP3, as WP5 was: it converts no test, so it can run beside any work package, and `GATE-TIME` WP12
waits for it.

## GPU test progress (WP7)

The 1 December workspace runs failed at two different observations. The sprite fixture had already submitted
a frame. Its eight-second `wait::until` expired before `try_submitted_image` delivered that frame. Its
generation and refusal loops also put ten seconds around whole draws. The mixed-mesh fixture stepped to
tick 30 and paused, then handed the world to `into_threaded(origin, …)`. After resume the worker sampled
`origin.elapsed()` and retained `Overload(24)`. At 60 Hz the fixed clock refuses newly due work that
exceeds the free space in its eight-tick queue, before applying its four-tick service limit. Polling health
later exposes the refusal. Extending the health wait cannot change that outcome.
At `34072c1919ca` the delayed-observation case likewise passed in the 07:20 workspace run and
reported `Overload(9)` in the 07:34 run, before it could compare the effect with the completed frame.

**Submitted work.** Provide one test-kit operation for awaiting an identified submission, capture or
retirement. The fixture submits once, keeps the pending operation and drives device callbacks until its
own result arrives. Block or yield while pending. Retain each required sample even when the image and
retirement arrive in different orders. Propagate device, mapping, capture and disconnected-producer errors.
Keep the existing bounded wait for callers that test a deadline. Use game-local adapters for game types.

**Hang guard.** Ordinary `cargo test` has no terminating watchdog. The kit arms an independent watchdog
before entering a wait for a named result, including a wait spanning several draws for one generation.
Give it the operation and last known frame, tick or generation before a call that can block. Use the
main-tier hang allowance (currently 120 seconds) for a direct run. Polls, unrelated completions and
intermediate draws cannot renew the allowance for the outstanding result. Completion or an explicit
error disarms that wait and returns its result. On expiry the watchdog writes the operation and last
known identity directly to standard error and terminates the test process unsuccessfully, even if the
test thread is blocked in a device poll. Scope each registration to its wait so concurrent tests and
successive field frames have independent lifetimes. Nextest keeps its enclosing test limits. Expose the
pending identity on standard error before blocking there so an earlier runner stop also identifies the wait.

**Progress across frames.** A generation, offer or refusal can require more submitted frames. Complete
each frame, check its pixels and state wherever the case checks them today, then advance to the next
fixture frame. Where the next assertion needs a specific loader step, synchronize with the producer for
that generation. A wall-time slice can expire while a test is descheduled. The mapped loader's
`fill_until` yields to check HEAD, and `staged` precedes mailbox posting and chunk filling. A recorder
can therefore copy zero bytes within its byte budget. [CONTENT-LOOP WP7](../CONTENT-LOOP/DESIGN.md#discarding-a-frame-during-a-cooked-upload-wp7)
owns the filled-chunk witness before paired submissions, both indexed paths, discard accounting and pixel
comparison. Its builder can proceed independently of WP7 here.

**Resident time.** Supply the actual world lane and the frame host with observations from the same
test-controlled monotonic clock. Start from the prepared tick's time. Hold time fixed during device work
and lifecycle acknowledgement. After the resume reply, advance by a due tick, await the healthy owner's
commit, then observe and draw it. Where a paused interval is part of the proof, advance time *while paused*
and assert the retained tick before resume. The fixture may admit several explicit steps where motion
requires them, acknowledging each. A scheduler pause cannot create due ticks. Expose the existing
game-local `GameHost::into_threaded_with_clock` under `all(not(target_arch = "wasm32"), feature = "proving")`
in both the trait and its implementation. The native integration tests can then reach
`WorldClient::start_with_clock` through the game host on every target where they run. In-crate unit
tests built without `proving` can use the private threaded constructor.
The optional elapsed CPU work slice in `ClockedWorld::advance` is checked after a tick. The game sets
its two-millisecond slice on web and iOS. Admitting one due tick at a time makes a service batch
independent of measured cost. Dedicated budget and overload tests retain their controlled exhaustion,
queue, refusal and drain assertions. Production clocks, budgets and recovery policies keep their semantics.

Apply these rules at the shared fixture, so every caller gets the correction.

| Fixture | What to drive explicitly |
|---|---|
| Sprite-sheet, font and interface-valley | Submitted image, retirement and, for edited assets, the requested generation or named refusal. Include the callers’ outer loops around whole draws. |
| Mesh-stage, view-volume, ray-tracing and valley-route test support | The pending copy, submitted image or frame retirement. Keep the sampled output and all existing comparisons. |
| Placed-cloud fixture | Submit and retire each fixture frame until the requested shapes report is observable. |
| Host GPU draw and lifecycle support | Use the controlled clock in mixed-mesh and paused recovery and in the pause/camera/resume test. Check the acknowledged tick and the pixels of the submitted target. |
| Host GPU integration fixture | For the autonomous-world case, allow the real worker to commit on the fixture clock while rendering is idle, then observe its published page, movement and upload. Use the same completion wait in the fixture’s frame reads. |
| Delayed observation in `tests/effect_display_phase_gpu.rs` | Save an observation before tick 1 is due. Advance the real worker one tick at a time and acknowledge at least tick 2 before driving the frame with the saved observation and zero lead. Await its completed sample. The effect and sample both report tick 0 and agree on phase and alpha. Keep the active-clock, due-time and display identity checks at their existing precision. |
| Surface copy in `tests/surface_gpu.rs` | For each surface format, finish the submitted copy and mapping callback, collect the completed sample and the SDR capture of that same presentation. Preserve their matching submission order, timestamp checks and existing letterbox, orientation, occupied-pixel and byte comparisons. |

The kit owns the reusable wait and clock. The game owns adapters for its own types. Update the engineering
patterns' simulated-time entry with the operation a new test should use. Convert the named direct
correctness callers along with the shared fixtures. Inventory remaining direct uses in native v1-game
GPU tests in the review record, distinguishing elapsed-time measurements from remaining correctness
waits. Real-time cadence and cost measurements still use elapsed time.

[CULLING WP4](../CULLING/DESIGN.md#waiting-for-a-field-frame-wp4) owns adoption in the field harness and
both full flythroughs. [PLATFORM-RUNTIME-MAC WP4](../PLATFORM-RUNTIME-MAC/DESIGN.md#running-world-recovery-under-load-wp4)
owns the exact tick committed between destruction and replacement. Both consume this support. Their
existing checks and reviews supply those two proofs once.

## Cooked scratch after a timeout (WP8)

[CONTENT-LOOP WP8](../CONTENT-LOOP/DESIGN.md#test-folders-left-behind-wp8) puts four cooked roots
under the kit's `Scratch` guard. On the Mac, the runner can terminate the case's process group while
a cooked store is still open. Cleanup on that exit needs an owner outside the group.

Give those four callers an opt-in form of `Scratch`. A helper outside the case's process group owns one
fresh directory and creates it before handing its path to the case. The guard holds the write end of
a private pipe for that directory. Dropping the guard closes the pipe and waits for removal. A forced
exit also closes the pipe, so the helper sees EOF, removes its own tree and exits. Only the guard holds
the writer. The helper uses its own I/O so it cannot keep the test runner's output pipes open.
Concurrent attempts get separate directories even when they exercise the same creation site.

The CPU regression runs two child cases under one temporary parent, each with a nested file in its
own guarded root. Once both report ready, the harness forcibly terminates the first process group
and reaps the case. Within five seconds its root must disappear while the second child can still
read its original bytes. Only then may the second child return. This exercises the termination that
leaked the leased-texels store without a GPU or a ten-second stall.

## Fast shader record reflection (WP10)

Since WP4 consolidated WGSL record reflection in `thrum_test_support::records`, `thrum_render::composed_sources()`
has grown across atmospheric, cloud, shadow, occlusion, bounce and probe combinations to over thirteen hundred
composed WGSL sources. Two CPU merge-tier tests in `thrum-render` walk that full list serially on one thread:

- `wgsl_records::all_production_buffer_structs_match_rust_records` (`crates/thrum-render/tests/wgsl_records.rs`),
  which parses every composed source with Naga, holds every bound uniform or storage struct (and every struct
  nested in one) to `thrum_render::record_layouts()` through `records::bound_module`, validates each whole
  composed shader with `naga::valid::Validator` (`ValidationFlags::all()`, `Capabilities::all()`), and checks
  that the union of reflected structs equals `thrum_render::record_layouts()` with no duplicate host registration.
- `wgsl_single_declaration::bound_records_have_one_declaration`
  (`crates/thrum-render/tests/wgsl_single_declaration.rs`), which parses every composed source with Naga, walks
  `records::bound_structs`, and checks from the `// thrum-wgsl-source: ` and `// thrum-wgsl-end` markers that no
  bound struct is declared in more than one WGSL source file across compositions, while allowing repeated
  composition of one file and unbound local namesakes.

Both fail merges. A merge check stops a test at 10 s side by side and retries it once alone under a 30 s wall
limit and a 10 s user-and-system processor-time bound per declared thread. In the merge checks of 22 December
they took 5.6 to 9.1 s when they passed side by side, exceeded 10 s in three of five checks, and in the check
that began at 05:58 CET (`5ac2de3ad09461f0b699f203`) both ran past 30 s alone while about 105 other threads were
runnable on 14 processors, failing the merge. Their sibling tests in `wgsl_records.rs` and
`wgsl_single_declaration.rs` take well under a second, or about 2 s at worst. (`thrum-asset-gpu`'s
`material::clock_tests::the_documented_scroll_and_a_legacy_hook_compile_in_every_hooked_variant`, which also
timed out in that check, was owned and fixed separately in `COOKED-DRAW` WP13, `5f261a069`, by single-threaded
scene-seam equivalence classes, and `COOKED-DRAW` WP6 is actively building in `crates/thrum-asset-gpu/`, so WP10
leaves `crates/thrum-asset-gpu/` untouched.)

**Measure before choosing a fix.** Before editing code, the builder times the two `thrum-render` tests in the
`[profile.test]` build `./dev check` uses and records where wall time and processor time go across: (1) assembling
`thrum_render::composed_sources()` and how many entries are byte-for-byte identical versus distinct, (2)
`naga::front::wgsl::parse_str` on whole composed shaders versus top-level declaration slices, (3)
`records::bound_module` (`Layouter` construction and member comparisons) and `wgsl_single_declaration`'s reverse
line scan for `// thrum-wgsl-source:`, and (4) `naga::valid::Validator` construction and whole-shader validation
in `wgsl_records`. The fix addresses the measured dominant costs under three constraints:

- **Every production shader and every record stays checked.** `thrum_render::composed_sources()` keeps every
  production shader and variant dimension; sampling a subset of variants is not a fix. In `wgsl_records`, every
  distinct whole composed shader from `composed_sources()` is still parsed and validated with
  `naga::valid::Validator` (`ValidationFlags::all()`, `Capabilities::all()`)—stripping function bodies is not
  valid there, because `wgsl_records` is also the CPU validation guard for every composed renderer shader—and
  every bound or nested struct across `composed_sources()` is still checked against `thrum_render::record_layouts()`
  in size, member count and each member's name, offset, size and scalar kind, with the checked set equal to
  `record_layouts()` and duplicate registrations refused. Deduplicating byte-for-byte identical composed shader
  strings, reusing `Validator` instances, avoiding repeated layout checks on identical declaration sets or
  repeated string work in `composed_sources()` are exact and preserve every check.
- **Exact declaration projection where only declarations are under test.** `wgsl_single_declaration` checks only
  bound struct declarations and their `// thrum-wgsl-source:` and `// thrum-wgsl-end` markers, never function
  bodies. Across the renderer's `.wgsl` files, line comments contain `"struct "` (as a suffix of `"Reconstruct "`)
  and `"@group("`, while bound structs reference top-level `const` array lengths, so a top-level declaration
  projection cannot reuse `records::declarations`'s unmasked substring scan: it must be comment-aware, keep
  top-level `enable`, `alias`, `const` and `override` items alongside struct and `@group` declarations, and
  preserve both `// thrum-wgsl-source: ` and `// thrum-wgsl-end` markers in source order. Projecting each composed
  source that way and/or deduplicating byte-for-byte identical declaration-and-marker projections before parsing
  with Naga checks every entry of `composed_sources()` with no loss of coverage and finishes well under two seconds
  on a single thread, while a missing `// thrum-wgsl-source:` marker (including a bound struct declared after
  `// thrum-wgsl-end` without a following source marker) and duplicate source-file origins still fail and unbound
  local namesakes remain allowed.
- **Processor time first, bounded and declared threads second.** Cutting redundant CPU work comes first, because
  under 105-thread load extra threads contend for the same 14 cores. `wgsl_single_declaration` validates no
  function bodies, so `bound_records_have_one_declaration` runs single-threaded (`W = 1`, with no
  `threads-required` or `--thrum-merge-weight` override in `.config/nextest.toml`) within 2.0 s of user-and-system
  processor time. `wgsl_records` must still parse and validate every distinct whole composed shader with Naga's
  `Validator`; if, after removing redundant work, `all_production_buffer_structs_match_rust_records` uses a worker
  pool (`W > 1`), bound it to a fixed width `W <= 4` (never `available_parallelism()`) and declare matching
  `threads-required = W` in `profile.default` and `--thrum-merge-weight=W` in `profile.merge-first` and
  `profile.merge-rerun` of `.config/nextest.toml` (in identical rule order, as `scripts/test_merge_verify.py`
  enforces), keeping processor time per declared thread at or below 2.5 s (at most a quarter of the merge retry's
  10.0 s per-thread bound) and total processor time across threads at or below 8.0 s.

## Interfaces

| Interface | For |
|---|---|
| The gate: ask for a GPU, optionally one backend; run, skip with a `thrum-gpu-skip:` line on standard error, or fail under `THRUM_REQUIRE_GPU=1` | Every GPU test and bench |
| The test device, from the recipe, by profile and optional restriction | Every GPU test outside `thrum-render` |
| `thrum-fixtures`: fixtures as plain data, one definition each | `thrum-render`'s tests (dev-dependency), the proving ground (normal dependency) |
| `test_role` and `proving_ground` in `.config/architecture.toml`, and the `test-crate-edges` rule | `REPO-RULES`' `library-env`, `GAME-SPLIT`'s boundary |
| The kit: readback, the prologue, the wait, scratch folders, the PPM writer and the counting allocator type; the record reflection check through the `render` feature | Every GPU test under `crates/` and in the kit scenes |
| The rules `test-readback` and `test-deadline`, each a count that can only fall | Every builder who writes a GPU test: read back and wait through the kit |
| The small target, `thrum_test_support::target`: a colour target, and a depth target where asked, at the kit's one small size, with the size as a constant | Every new GPU test that draws, and `GATE-TIME` WP9 and WP3 where they shrink a target |
| The block on writing a test in the engineering skill, and the five pattern entries under the anchors `the-smallest-world`, `logic-without-a-device`, `simulated-time`, `an-existing-test-binary` and `a-main-tier-test` | Every builder who writes a test. `GATE-TIME` WP12, whose rule messages link to the entries and which adds each rule's name to its entry |
| The cross-target type-check, `scripts/check_cross_target.sh`, and the main-branch check `cross-target` that runs it. From WP9 it also lints the iPhone build and the game's shipped Mac feature set, warnings denied ([mechanism 7a](#shipped-configurations)) | Every module that writes a test: a change that breaks the Linux or Windows build of one is its module's to fix. From WP9, every module with code under an iPhone condition or under `cfg(not(feature = "creation-counters"))`: a break there is found on main and is its module's to fix. `GATE-TIME`, which owns the tiers, names the check with the main tier's others |

## Files each work package touches

The lead confirms these against the builders at work before it starts a work package. A work package touches nothing
outside its row; a builder that finds it must writes the proposal in the log and ends `BLOCKED`. Three files are
everyone's: `.config/shape-baseline.json`, `docs/design/maturity.json` and `Cargo.lock`. Change them when your
landing moves them, whatever your row says. The rows are in build order: WP5 and WP6 are built before WP3.

| Work package | Files | Waits for | Who else is near |
|---|---|---|---|
| WP2 | Besides the conversion, which is in the tree: the type-check's script and its stand-in compilers, under `scripts/`; the test files and dev-dependencies of whichever package the type-check or WP2's questions name, which today are `crates/thrum-asset-gpu` and `examples/water/tests/`; one line of `ORCHESTRATE.md` | Nothing more | `GATE-TIME` WP1 edits `examples/water/tests/floating_gpu.rs` and the same list in `ORCHESTRATE.md`, and `WATERS` builds in the water scene's tests: whichever lands second rebases |
| WP5 | `crates/thrum-test-support/` (the kit's functions, their tests, the manifest); `crates/thrum-render/src/test_device.rs`; the two rules in `scripts/shape_matchers.py` and `scripts/shape_rules.py`, their fixtures in `scripts/test_shape_rules.py`; the Tests section of the engineering patterns | Nothing outside this module | It converts no test, so it can run beside any work package. `DEAD-TOOLS` WP6 adds four rules to the same rule files: whichever lands second rebases. Both scripts are imported through a pinned comparison file, so each keeps its name and what that file uses |
| WP6 | The new `target` module of `crates/thrum-test-support/` with its test; the adopted-shapes table and the new block of `.agents/skills/thrum-engineering/SKILL.md`; the Tests section of that skill's `references/patterns.md` | Nothing | It converts no test, so it can run beside any work package. `GATE-TIME` WP12 edits the same Tests section after it, and WP5 of that module the contributor guide, which says the same things for a person |
| WP3 | Test files only: the integration tests and unit-test modules of every crate under `crates/`, and the `tests/` folders of the kit scenes (`examples/water`, `mirror`, `starter`, `lighthouse` and `stones`); `crates/thrum-test-support/` and `crates/thrum-render/src/test_device.rs` where a conversion needs the kit extended; the exemptions of `test-readback` in `scripts/shape_matchers.py` with their fixtures | `GATE-TIME` WP2 and `DEAD-CODE` WP2, which delete tests and stubs in these files; `GATE-TIME` WP6, because some of these files hold tests behind a Cargo feature that no merge compiled before it | The widest set in track 6, so it runs beside work packages that touch no test file (`DEAD-TOOLS` WP1, WP2 and WP4, `DEAD-CODE` WP5, `GATE-TIME` WP5 and WP7) and not, where the lead can choose, beside one whose row names test files: `GATE-TIME` WP3 (`foam_scene_gpu.rs`, `support/island.rs`) and WP4 (the mirror's pool tests, `draw/tests.rs`, `scene_view_absent_gpu.rs`), `DEAD-TOOLS` WP3 (`atmosphere/gpu/tests/aerial_ground.rs`, a readback site), `DEAD-CODE` WP3 (two renderer test files), WP4 (the water scene's proof tests) and WP6. Where one of those is building anyway, whichever lands second rebases. `REVIEW-RENDER` and `HOST` build in the renderer's tests |
| WP4 | The reflection check in `crates/thrum-test-support/`; `crates/thrum-render/tests/wgsl_records.rs`; the `wgsl_records` tests and bound-struct walks of `thrum-sea`, `thrum-asset-gpu`, `thrum-water` and `thrum-clouds`; `examples/v1-game/tests/cooked_assets_gpu.rs`, `cooked_material_gpu.rs` and the test support they share | `REVIEW-RENDER` WP2, which owns the renderer's checker | `GATE-TIME` WP5 narrows the draw-probe pass that runs `cooked_assets_gpu`, in the check command only. `DEAD-CODE` WP5 edits `cooked_rows_gpu.rs`, which this leaves alone |
| WP7 | Test-kit progress helpers and their tests, the engineering patterns’ simulated-time entry, the proving clock entry in `examples/v1-game/src/host.rs`, the game fixtures and callers named in [GPU test progress](#gpu-test-progress-wp7) | No external prerequisite | CULLING WP4 and PLATFORM-RUNTIME-MAC WP4 consume these helpers. CONTENT-LOOP WP7 owns the cooked loader and discard test. |
| WP8 | Scratch ownership and the CPU child-process regression in `crates/thrum-test-support/`, plus the four constructor calls in `examples/v1-game/tests/lent_products_gpu.rs` and `crates/thrum-asset-gpu/tests/cooked_fault_gpu.rs` | `CONTENT-LOOP:WP8` | The content work package lands the four guards first. |
| WP10 | `crates/thrum-test-support/src/records.rs` (and tests in `crates/thrum-test-support/`); `crates/thrum-render/tests/wgsl_records.rs` and `crates/thrum-render/tests/wgsl_single_declaration.rs`; `crates/thrum-render/src/shaders.rs` only if measurement shows `composed_sources()` assembly or duplicate entries need work without changing any production shader or dropping a variant; `.config/nextest.toml` only to declare matching `threads-required` and `--thrum-merge-weight` (`<= 4`) if `wgsl_records::all_production_buffer_structs_match_rust_records` uses an explicit bounded worker pool; `.config/device-tests.tsv` for any new CPU test case | Nothing | `LIGHTING` WP3 (and WP4 next) builds in `crates/thrum-render/src/shaders.rs`: touch `shaders.rs` only if `composed_sources()` itself needs it, change no production shader, and rebase cleanly if `LIGHTING` lands there. `COOKED-DRAW` WP6 is actively building in `crates/thrum-asset-gpu/` (after `COOKED-DRAW` WP13 fixed `material::clock_tests`), which WP10 does not touch |

## Not built here

One unit-test layout for the whole repository. The adopted layout is in the patterns reference and a file moves
to it when a task already touches it; a mass move of test files would collide with every builder. Nor does this
module change what any test asserts.

## What it must not do

Change an assertion, a bound or a reference in any test; remove a test; turn a test that ran on this Mac into one
that skips; edit a registered baseline. Add test guidance to `AGENTS.md` or `CLAUDE.md`, or state a limit in the
skill that the project settings own.

WP7 replaces the fixtures’ elapsed-time assertions on progress with observations of the submitted work
or acknowledged tick. The bounds on engine behavior, the pixel and generation comparisons, GPU admission
and the enclosing test-runner limits continue to apply.

WP10 never raises a time limit, adds a `.config/nextest.toml` timeout override or exemption, adds retries, moves a
shader record test out of the merge tier, samples `thrum_render::composed_sources()`, or drops whole-shader Naga
validation in `wgsl_records`.

## Proof

The kit is proved as adoption was: by its rules' counts, by the tests' results from the same command before and
after with a GPU required, and by a reviewer reading that no assertion, bound or device changed in a converted
test. The kit's own functions have tests in the support package. `cargo test --workspace` does not run a long
test or a test behind a Cargo feature, so for those the proof is the main-branch check `long-tests`: its run
that covers WP3's commits, compared test by test with its last run on a commit that held none of them.

Both comparisons span other modules' commits, and the cleanup deletes tests on purpose: `GATE-TIME` WP2 and
`DEAD-CODE` WP5 did between WP3's two `long-tests` runs. So WP3 is held to its own commits. A test that passed in
the earlier run and is missing from the later one counts against WP3 unless a commit of another module took it
out of the run, by deleting it, renaming it or taking it off what the command runs. WP3's record names that commit
for each such test, and a reviewer confirms from its diff that it removes the test and that it is another
module's. Whether the removal was right is a question for the review of the work package that made it, so WP3's
review does not ask it again, and WP3 never restores such a test. A test that is missing with no such commit to
name is WP3's loss.

The small target is proved by the kit's own test, which draws to it and reads it back, and which a reviewer
reads. The block and the entries are proved by a check that the two rows are gone, the five links and anchors
exist and the skill has not grown past about forty words, and by a reviewer who reads each entry beside the test
tiers.

Linux and Windows are proved as [mechanism 7](#other-platforms) says: the type-check passing for both targets,
and two questions a reviewer answers by reading. No item claims a run there.

The iPhone build and the shipped Mac feature set are proved as [mechanism 7a](#shipped-configurations) says: the
script passing on the merged tip, and a scratch fault in each that fails it, kept as a record. Nothing is run on
an iPhone or its simulator for this.

WP10 is proved by its pre-fix stage breakdown, paired before-and-after wall and processor timings, the merge-tier
Nextest and per-declared-thread processor-time check (`W = 1` and `<= 2.0 s` for `bound_records_have_one_declaration`;
`1 <= W <= 4`, `<= 2.5 s` per thread and `<= 8.0 s` total for `all_production_buffer_structs_match_rust_records`), a
negative control in `wgsl_records` showing that a function-body validation fault in a single variant still fails the
batch check even when bound declarations match an earlier variant, a negative control in `wgsl_single_declaration`
showing that a bound struct declared after `// thrum-wgsl-end` without a following `// thrum-wgsl-source:` marker
still fails, and `thrum_test_support::records`'s public reflection interface staying compatible for all workspace
callers.

The gate is proved from outside: its tests run a child test process with the adapter forced absent and read the
child's exit code and output, in both modes. Adoption is proved by the rules at zero, and by what ran: the tests'
results from the same command before and after, the later run made with `THRUM_REQUIRE_GPU=1` and holding no skip
line. A list of test names shows that none was removed; it does not show that one ran, so it is never the only
evidence.
