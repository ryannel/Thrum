# Orchestrate project settings: Thrum

Thrum uses the orchestrate lead, planner, builder and reviewer skills. The lead runs the `plan`, `review`
and `build` commands with the project settings below.

- **Purpose:** [the vision and scope document](docs/plans/VISION.md): goal, the V1 exit and its milestones.
- **Quality bar:** looks as good as a shipped high-end game of this kind, named per work package, e.g. sea and wakes as
  in Sea of Thieves, skies as in Red Dead Redemption 2, and runs fast, smooth at the display's full refresh. Judged in
  words against an agent-written inspection list, never against target images or a physical reference.
  [What is proved, and how hard](#what-is-proved-and-how-hard) says what that asks of a plan, a build and a review.
  *(owner, 17 Nov 2026: "Ok let's lower the bar.")*
- **Plans:** docs/plans
- **Evidence:** .orchestrate/evidence
- **Graded examples:** docs/design/GRADED-EXAMPLES.md  *(loop: past verdicts the owner agreed with or overturned)*
- **Test command:** THRUM_MERGE_VERIFY=1 ./dev check  *(loop: CI is manual-only, so this check must pass before a merge; documentation-only work may run ./dev check-docs while building)*
- **Merge:** push  *(loop: owner allows verified checkpoints straight to main)*
- **Branch:** main  *(loop)*
- **Remote:** origin  *(loop)*
- **Builders:** ten builders
- **Codex model:** gpt-6.3-astra low
- **Claude model:** claude-opus-5-6
- **Default host:** antigravity
- **Claude reviewer:** high  *(loop: owner, 10 Nov 2026; Opus 5.5; used only when a review is sent to Claude by hand)*
- **Codex sandbox:** danger-full-access  *(owner, 14 Nov 2026: agents get full access; the Mac stays unlocked)*
- **Writable roots:** ~/.cargo  *(loop)*
- **Build output:** .git/orchestrate/build-output  *(loop: GATE-TIME WP34; a builder's `./dev` links its checkout's `target` to its module's folder, see CONTRIBUTING.md)*

## Starting from a clean clone
`./dev help` lists the commands; `./dev check` builds and tests the workspace. Builders work in their own worktree on
a `build/<module>` branch and push `HEAD:main`. Large captures and recordings go in `tmp/<task>/` under
[the storage rules](docs/ASSET-LIFECYCLE.md). Evidence is never committed: run records, reviews and captures go in
the working folder, `.orchestrate/evidence/<MODULE>/`, and the merge refuses a new or changed file under
`docs/evidence`. Data that a check reads is test data, kept in `tests/fixtures/<module>/` or beside the crate's
tests. A record a person must read to use or publish the code is not evidence either: a module's provenance
record, which lists each file copied or translated from elsewhere with its source and licence, is tracked at
`docs/provenance/<MODULE>.md`, and a design or item that names `PROVENANCE.md` in a module's evidence folder
means that tracked record. *(owner, 20 Nov 2026: provenance records are tracked in Git)*

## Targets

| Target | What it is | Run | Capture | Edge conditions |
|---|---|---|---|---|
| mac-metal | This M3 Max, 120 Hz ProMotion, Metal | `scripts/run_v1_showcase.py`, `./dev` scenarios | [T2 engine capture](docs/plans/T2-CAPTURE/DESIGN.md): fixed-time images and elapsed-time motion, lossless sources/contact sheets; active-panel rows separate | Low sun, storm, distance, fast camera, full refresh |
| chrome-webgpu | Chrome, portable WebGPU recipe | the browser showcase | [T2 engine capture](docs/plans/T2-CAPTURE/DESIGN.md) WP1: submitted fixed checkpoints, realtime output and time records; DOM/browser chrome separate | Same scenarios as mac-metal |
| ios-sim | iPhone 18 Pro simulator; function only, never speed | the iOS route | [T2 engine capture](docs/plans/T2-CAPTURE/DESIGN.md) WP2: engine output/time records; `simctl` screenshots/video corroborate simulator function/UI/lifecycle within recorded timing limits | Rotation, background and foreground |

Rules for proof on these targets:
- The maturity ledger's `device` states name these targets and `linux-host`. An item written before 19 December
  2026 that asks the ledger to list, carry figures or link records is met by the capability's row, with its states,
  what it waits on, its note and its pointer to the record that holds the rest; "the `E1.water` row" or "the water
  row" in such an item means the rows of that responsibility. A landing writes to the ledger only by
  [the five rules](docs/design/MATURITY.md#what-a-landing-writes).
- A visual work package that claims submitted output or elapsed-time engine motion uses T2 engine capture on its
  target and names the capture mode it selects: `still`, `fixed` or `realtime` on the Mac, `fixed` or `realtime` in
  Chrome. Chrome endpoint images and `simctl` captures alone cannot prove submitted temporal output or elapsed-time
  engine motion. Simulator evidence is function only.
- Engine capture needs no OS Screen Recording grant, by design. A check that claims independence from desktop
  capture requires denied, attributed read-only Screen Recording preflights. Console state is recorded as a
  witness, never an admission or pass condition and never a manual-lock wait. Evidence accepted from locked runs
  stays valid history.
- Built-in-panel cadence is **attended setup**: an unlocked active panel and any Instruments authorization, with
  the agent's actions and review automated. Cadence is qualified with capture OFF; capture-ON arms show content
  and observer cost separately.
- OS-window capture, as in `APPLE-TILE`'s actual-window checks, separately needs attended unlocked setup and Screen
  Recording permission for its observer. That grant is not required by the engine tap and is not inferred from Mac
  panel setup. Native or compositor UI and physical output checks name their own attended reason.
- Never treat engine pixels or movie PTS as display swaps or photons.

Rules for when a proof runs ([why](docs/plans/ARCHITECTURE.md#proofs-run-once-on-main), 15 November 2026):
- **The proof of record** is the script's run of `./dev check` and every item's check on the merged tip. Prove a
  thing on your branch once, merge, and don't prove it again after a rebase: rerun only what the script says
  failed. A visual work package takes one capture pass, after its last merge.
- **Exact images** are verified after merges by the scheduled main-branch check `exact-images`.
  `./dev check` runs the reference guard before a merge. Planned refreshes follow
  [the baseline rules](docs/plans/ARCHITECTURE.md#exact-baselines).
- **Main-branch checks** guard the merged branch. An item check must prove what the work package can show
  on its own checkout. Orchestrate refuses item checks that call `main-check`, including through a wrapper.
- **A lock is about capacity.** A command takes one lock, for the device it loads most, around the part that needs
  it. It never takes a second lock and never runs `merge` inside one. `gpu.alone` is only for a run that needs the
  whole GPU, such as all its memory. It doesn't make a timing trustworthy, because builds elsewhere take no lock.
  The `locks` command lists only the runs that took a lock. Before WP32 the legacy check can load the GPU without occupying a slot. From WP32 the check is CPU-only. Builder and scheduled GPU proofs reserve their device time outside the merge.
  From GATE-TIME WP41 the main-branch checks `gpu-tests` and `long-tests` take their own `gpu` slot: their lines
  name no lock and set `THRUM_GPU_SLOT=take`, so each command builds first and then holds a slot, through the
  script's `lock` command, only while device cases run. `long-tests` takes one slot for each device case of a listed
  binary, run alone, one for each feature line with a device case, and one for a retry, releasing each before the
  next; a listed binary's CPU cases run together with no slot. A slot
  not granted within the line's `THRUM_GPU_SLOT_WAIT_SECS`, or no `lock` command to reach, exits 75.
- **Nothing waits for a person under a lock.** Before an attended run, check that the console is unlocked and the
  panel awake, and only then take the lock. If they aren't, end `BLOCKED needs_access` at once. A measurement on
  the built-in panel in the quiet window runs as `python3 scripts/panel_sitting.py --record <evidence folder> --
  <command>`, never as a bare `lock quiet`: it refuses with exit 75 before asking for the window when the panel
  can't be used, and again once the window opens. *(lead, 6 Dec 2026: `WATERS` WP11 queued a sitting after an
  ineligible preflight, and seven builders waited 35 minutes for a measurement that then refused)*
- **Timing is a tripwire, in a module's last work package too.** It is taken while other builders work, under the
  lock its run needs, records the load, and fails only on a collapse or a missing measurement. Nobody is paused
  for a timing, and no builder ends `BLOCKED` asking for a quiet machine. The evidence and the maturity ledger
  call the figures taken under load. Figures for a quiet machine, where they are still wanted, wait for one
  window the lead batches for every module, and no work package waits for it. The one exception is a sitting that
  a module's design asks for by name, because smoothness at 1x is judged in it, as `SHOWCASE` WP8's is: that
  builder ends `BLOCKED` asking the lead for it, and the lead keeps the others paused until the work package is
  Ready for Review. *(lead, 18 Nov 2026, on the owner's bar of 17 Nov; from 15 Nov every last work package asked
  for a paused sitting, and `CULLING` WP3 and `SCENE-VIEWS` WP3 each stopped on it)*

- **A Done item's check is its record.** Nothing runs a Done work package's item checks again: the script compares
  only what the item asks for, and `./dev check` runs no item's check. So later work may move, rename,
  merge or delete a file, a test target or a script that only Done items name, and it leaves the Done item's
  text as it was. Nobody edits a Done item to follow a move, because a changed item un-Dones its work package.
  Three things still bind: a name an open item's check uses, a registered exact baseline with its comparison
  files, and what `./dev check` runs. A test that `./dev check` runs is still a proof, so deleting or
  shortening one is planned as an item that says what guards the behaviour afterwards. *(planner, 20 Nov 2026,
  from the cleanup review: about 770 path mentions in Done items were being treated as frozen)*

Label Mac stand-ins for iPhone `proxy:iphone`. No physical iPhone is available, so don't wait for one.

## What is proved, and how hard

Owner decision, 17 November 2026: "Ok let's lower the bar." Thrum is a game engine. The aim is the most plausible
result as fast as possible, not physical accuracy. Planners write items to these rules, builders prove to them and
reviewers judge by them.

- **Rendering and visual work passes on look and speed.** The look is judged in the running game against the
  work package's inspection list and its shipped-game bar. Speed is a tripwire record: no budget is invented.
- **Every visual review judges the whole look first.** *(owner, 28 Nov 2026, after RIVERS WP6's waterfall passed
  item reviews while looking like a glass wall: "No full review sounds like a massive shortsight.")* Before any
  item, the reviewer looks at the feature in motion as a player would and answers one question in the review:
  would this pass as the same feature in a shipped high-end game? A no is a Must Fix that names what reads wrong,
  whatever the items say, and it is asked again in every fix round, since a fix can pass its item and still look
  wrong. A planner writes the inspection list so that the whole look is on it, not only its parts.
- **A physical or f64 reference is a diagnostic.** Use one when output looks wrong, to find the cause. No item
  holds a shader, a GPU product or a light model to a reference within a bound, and a plan never asks a builder
  to measure a bound first and then assert it. A miss against a reference is not a finding. A builder may tune
  by eye where the list fails, and says in the evidence what was changed.
- **An exact image baseline guards against a change nobody meant.** A deliberate shader change refreshes the
  references in its own landing, under [the refresh procedure](CONTRIBUTING.md#exact-image-baselines-and-the-reference-guard),
  and no review asks it to justify
  the new pixels by a model.
- **Correctness proofs stay where a failure is silent and costly.** Those are networking and transport; simulation
  determinism; asset and cooked formats; and the contracts between modules, which are the frame contract's
  outputs, one owner for each kind of state, lifecycle through pauses, hitches and a replaced device, a capability
  left out costing nothing, and what a query answers a game. GPU state that a game or another module reads through
  a CPU query (where water lies, where cloud stands) is tested against that query at a tolerance the test states.
  Output that must equal a simple statement of itself, such as a sprite's texels or a culled image against the
  unculled one, is a regression guard and stays.
- **Proof is proportional to risk.** New rendering work gets a full inspection. A fix round is reviewed on what
  the last review found and what the fix touched, plus the whole-look question above. A tripwire record passes on its check alone, with a reviewer's
  question only in a module's last work package. An evidence item that costs
  more than the fault it would catch is not written.

Three rules for how a planner words an item *(planner, 20 Nov 2026, from the cleanup review)*:

- **An item names a behaviour, not a place.** It says what must be true of the engine, a tool or a record, and
  names a file only where that file is the thing delivered. `SHOWCASE` WP9.6 failed review over a move that kept
  every byte, because its items named folders.
- **A check that asserts absence fails when its subject is missing.** `! grep X path` and `test ! -e path` pass
  when `path` has moved, so the check proves nothing from then on. Search the whole of `crates` and `examples`
  with `git grep`, count what must exist exactly once, or test first that the thing searched is there.
- **No item asks for a tracked file under `docs/evidence`.** The merge refuses one. A record a reviewer reads is
  evidence for the work package, in the working folder. A file that a later check reads is test data, and the
  item says so. A provenance record is neither: it is tracked under `docs/provenance`.

Three rules for the tests a plan adds *(owner, 21 Nov 2026: "Yes, plan it"; they bind an item written or
re-planned from that day)*:

- **A check is a guard or a record, and the item says which.** A guard is a test or a rule that stays in the tree
  and runs in `./dev check` from then on, so it meets [the test tiers](#test-tiers)' limits like any other test. A
  record runs once, to show the work package: a capture, a measurement, a before and after. Its script and data are
  the work package's evidence where they can run from there. What has to be tracked for the script's own run is
  deleted by the module's last work package, which carries an item for it. The item's statement closes with
  `Guard:` or `Record:` and what it is.
- **A plan that adds a GPU test or a main-tier test says what only that test can show**: what a device alone
  shows, or what full size or a long run shows that the smallest world cannot. An item that cannot say so asks
  for a CPU test on a small world. A main-tier test is added only by such an item.
- **A reviewer reruns the tests a change touches, not the whole check**, which the merge already ran, and puts
  [the two questions](#test-tiers) to any new test that takes over about a second. No lint can tell that a GPU
  test should have been a CPU test, so that judgement is the reviewer's.

A work package that was In Progress or Ready for Review on 17 November 2026 keeps the items it was approved with.

## Test tiers

Owner decisions, 20 November 2026. On the ten-minute gale: "we can't have tests that run for this long in the
regular test suite. We need to think carefully about what risks we're willing to take and when we run everything
vs when our tests can be more targeted. I think it has to stay off every merge check." And later that day, as the
lead gave it to the planner: the merge tier is targeted. "Every merge runs only the tests for what the change
touches, and the full workspace runs on main." So a test runs in the cheapest tier that still catches its fault
before the fault costs more than the test. And once more that day, with the long tests gone and a merge's check
still over twenty minutes: "A 20min merge check still sounds crazy. Tests are meant to be fast." So a merge's
check is planned to take about five minutes for a typical landing, and a test in it about ten seconds or less.
*(five minutes is the planner's assumption until the owner answers; the owner accepted ten seconds on
21 November)* And on 21 November, of four changes to
make tests faster: "These all sound really reasonable." Three are rules below: a test uses the smallest world that
shows its behaviour, logic is tested without a device, and a package's tests are one binary. The fourth is a
measurement of where a builder's session goes, `GATE-TIME` WP10, which changes no rule. And later that day, of
guard rules so that those habits hold without anyone remembering them: "Yes, plan it." What must hold every time
is in the merge check, under [What keeps the merge tier fast](#what-keeps-the-merge-tier-fast).

[GATE-TIME](docs/plans/GATE-TIME/DESIGN.md#mechanisms) builds the tiers. Each part below binds from the work package
that builds it: the long tests' move (WP1), the tests behind a Cargo feature (WP6), the side-by-side run and the
limit on one test (WP8), the selection with the whole run on main (WP7), the guard rules (WP12), the ten-second
bound (WP9, and WP3 for the water scene), the stop at ten seconds (WP13), one test binary a package (WP11),
selection by test data and script-suite inputs (WP24), and the selection of each step by its inputs (WP38). The 7 December changes below take effect with WP28–32.
Until its work package is Done, `./dev check` runs what it ran
before. The two rules for how a test is written need nothing built: they bind a test written or changed from
21 November 2026, and WP9 and WP3 apply them to the tests over ten seconds that exist.

| Tier | When | What runs | Risk it accepts | How a fault gets back to its cause |
|---|---|---|---|---|
| **Merge** | Before every merge | Always check exact-reference pins, repository policy, documentation and test inventories. Select formatting, workspace, Wasm and feature lints, SDK and 2D guard checks, script suites and the fast CPU tests of changed packages and declared readers. From GATE-TIME WP51 the same packages' doc tests, built with the features the workspace build gives each, and the CPU cases of their feature lines that the workspace build lacks run too; a dependant's stay on main. On macOS a change that compiles Rust also type-checks every workspace target for Windows (`type-check, windows`, from GATE-TIME WP49), which refuses Apple-only and Unix-only items in un-gated code. The check opens no device and takes no GPU slot. | A downstream CPU regression, including in a dependant's doc tests or feature cases, a feature configuration no line lists, a slow integration failure or a driver fault can reach main. | The failing merge names the branch. The CPU check every four hours and the hourly device check cover the omitted cases on a pinned main revision. |
| **Main** | After merges | Hourly `gpu-tests` runs the device cases under the GPU lock. Every four hours `workspace-tests` runs the complete CPU partition including downstream packages, SDK fixtures, every package's doc tests and every feature line's CPU cases (dependants' included, which a merge leaves out), all CPU script suites and guard refusal controls. From GATE-TIME WP40 `gpu-tests`, `long-tests` and `workspace-tests` each judge what differs from their nearest passing ancestor in the pass record: a change that reaches no package, shared input or test list ends `gpu-tests` and `long-tests` at once, and runs in `workspace-tests` only the steps `./dev check` runs for it with the touched guards' controls. A run that fails leaves a failure record, and a run on that commit or an ancestor of it runs whole. Exact images, long and feature tests retain their scheduled proofs. Every four hours `cross-target` type-checks the workspace for Linux (and Windows again, which `./dev check` already type-checks before a merge that compiles Rust on macOS) and, from TEST-SUPPORT WP9, lints the iPhone build and the game's shipped Mac feature set with warnings denied. | The owner accepts about two hours from merge to detection of a GPU-only regression. A test the merge selection missed can sit on main for about four and a half hours before `workspace-tests` finds it. A busy or unavailable device can delay a verdict. A break in the iPhone build or the shipped Mac feature set, which no merge check compiles, can sit on main for about four and a half hours. | Record the first failure immediately. Retry to confirm, bisect from the last pass and route the first failing commit to its owning module for a fix, or revert it. Attribution and repair may take longer. The lead follows up overdue or unjudged runs. |
| **Work package and release** | During development, before Ready for Review, and at release | Builders select GPU tests only for touched crates. Before review they prove the module's GPU tests on the candidate and retain its required captures, inspections, cost records and sittings. A shared render or GPU crate change also requires a targeted real-device check under one minute, outside merge admission. At release, run the workspace check, all scheduled checks and release items on one revision. | A local sample can miss a downstream GPU consumer. | Keep the case names, revision, duration and verdict with the work package. The scheduled run covers the downstream consumers. |

**Owner decision, 7 December 2026.** The [GATE-TIME rollout](docs/plans/GATE-TIME/DESIGN.md#gpu-free-merge-check) qualifies each replacement before retiring existing coverage. New proofs start on CPU. Use the synthetic renderer's device-independent paths and the smallest world that crosses the shared contract. A test that fails under load and passes in isolation moves to the main tier with its exact case, exposed fault and a fix package for the owning module. A planner writes the fix package before the exception lands. In `.config/long-tests.txt`, a `not-run` line carries `owner=<MODULE>:WP<n>` and a long line for a failure carries `# held-for-failure owner=<MODULE>:WP<n>` and the fault. The check rejects a missing or Done package. A repeat failure in isolation goes to the owning module for diagnosis. Failure to acquire a required device leaves the GPU proof outstanding. The merge ratchets include a count of device-requiring test cases that can only fall. Converting a case to CPU lowers the ceiling once the CPU assertion and any remaining device proof are accounted for.

**Hourly `gpu-tests` incidents (from GATE-TIME WP29).** The hourly `gpu-tests` check runs `./dev gpu-tests --workspace` on a pinned main revision under the shared `gpu` lock, while `workspace-tests` (`./dev check-all`) runs the complementary CPU partition every four hours without a GPU lock (from GATE-TIME WP40; hourly before). A run with nothing new to judge since its command's nearest passing ancestor ends at once with exit 0 and names that ancestor; a failure record makes a run on the failing commit or an ancestor of it run whole, so confirming on the last passing commit really runs. Pre-enabling revisions where `gpu-tests` does not exist exit `75` (`unjudged`) so a missing old command cannot be blamed on an earlier commit.
- *Empty history (before the first passing ancestor):* publish the first failure immediately, retry to confirm, and route a confirmed failure with its failing case and logs to the owning module with attribution pending for lack of a passing ancestor. Keep existing merge GPU coverage until repaired main records a complete passing tip run under `gpu-tests` covering every displaced device case and variant (including the extra game draw-probe pass).
- *After a passing ancestor exists:* record the first failure immediately while attribution proceeds, retry to confirm, bisect from the last passing ancestor to the first failing commit, and route that commit to its owning module for a fix or revert. Record merge time, scheduled revision, admission delay, run duration and age at detection against the ~2-hour detection budget (1h cadence + queue/admission + execution).
- *Deferred runs and unavailable hardware:* if a slot is missed or the required GPU is unavailable (exit `75`), preserve the last passing revision, leave the run due and visible as overdue/unjudged, and report the gap to the lead. A missed or unavailable window never supplies a passing verdict.
- *Three verdicts (from GATE-TIME WP37):* `./dev gpu-tests`, the feature lines of `./dev long-tests` and `./dev check-all` exit `0` (pass), `1` (fail) or `75` (unjudged). A case stopped by its time limit runs once more, alone, after the others, under the same limit, while the runner measures the Mac's load (WP35's measure: the mean of runnable threads outside the retry against the processor count). A pass there passes the run, and the closing lines name the case and both times. A case stopped again while the Mac was measured busy is unjudged: the command exits `75` and names the case and the measured value, and the run is repeated without blaming a commit. A case stopped again on a quiet Mac, any assertion and any runner error fail the run (exit `1`), whatever else was unjudged, and only a failure starts a trace. Accepted risk: a real hang introduced while the Mac stays busy reads as unjudged until a quiet run; the run stays due and names the same case each time, and the lead follows up repeated unjudged runs. The ignored long tests and a script suite that fails on its own wait are unchanged; the suite is its owner's.

- **A test in the merge tier is fast: about ten seconds or less**, run alone on this Mac in the build the check
  uses. A test that takes longer is made fast where the time comes from how it was written or built: one case to
  a test, setup made once, a smaller fixture that keeps every assertion. Otherwise it is a **long test**. It is
  marked `#[ignore]` with a reason that starts `long:`, is named in the main-tier list, `.config/long-tests.txt`,
  with the fault it leaves unguarded before a merge written beside it, and runs in the main tier through
  `./dev long-tests`; a test is marked only once a `Main-branch check` line under Rules runs that command. No
  shortened run of it stays in the merge tier for comfort. One stays only where a design shows it is fast and
  catches a kind of fault nothing else catches, in any tier. A proof of a fault that is silent and costly is
  the last to move: it is made fast where it can be. Until `GATE-TIME` WP9, and WP3 for the water scene, a long test is one over
  about a minute, and the tests between ten seconds and that are on `GATE-TIME`'s exempt list.
  *(owner, 21 Nov 2026: accepted the ten-second limit, and that a new long test needs a plan's decision)*
- **A merge-tier test uses the smallest world that shows its behaviour.** A world is what the test builds to
  run on: a grid, a valley, a cooked store, a count of entities, ticks or frames. The test proves its behaviour
  on the smallest one where the behaviour appears and each assertion could fail: a rule about a solver's step
  budget needs a grid whose solve takes more than a few steps, not the showcase valley solved forty times. A
  run at full size belongs to the main tier. It is kept only where full size shows a fault the small world
  cannot, as a long test with that fault written beside it. The small test stays in the merge tier beside it,
  because it proves the behaviour itself and is not a slice of the long run.
  *(owner, 21 Nov 2026: "These all sound really reasonable")*
- **Logic is tested without a device.** What a CPU can decide is tested in a test that asks for no GPU: a
  selection, a layout, a state machine, a record's bytes, a refusal, arithmetic a model shares with a shader. A
  GPU test covers only what a device alone can show: that a shader compiles and a pipeline is accepted under the
  limits it names, that submitted output or GPU state equals what the CPU side states, that a device's
  lifecycle holds. It draws to the smallest target, for the fewest frames, that show it.
  *(owner, 21 Nov 2026, with the rule above)*
- **Who holds those two rules.** Whoever writes or changes a test writes it to them, and a planner writes items
  to them. A reviewer who reads a new or changed test asks two questions of it, once: what is the smallest
  world that would show this, and what here needs a device? A test already in the tree is held to them only when
  it is changed or when the check reports it as slow. From `TEST-SUPPORT` WP6 the engineering skill says how to
  write a test to them, in one block, and the test kit has the small target a GPU test draws to.
- **A package's integration tests are one test binary**, from `GATE-TIME` WP11. macOS checks every newly linked
  binary the first time it runs, about a third of a second each, and Cargo makes each file in a `tests/` folder
  a binary. So a test file is a module of its package's one test target, `it`, and its tests run as
  `cargo test -p <package> --test it <file>::`. A new test file is declared there, and the repository guards
  fail a file under `tests/` that no target compiles. A file is a target of its own only while something names
  its binary or it has to run apart: an open item's check, the main-tier list, a long test or a test behind a
  Cargo feature in it, a `required-features` or `harness = false` entry, a build for another target, or a
  script. From WP11 a planner's new item runs a file's tests through `it`, and a planner who re-plans a module
  writes the checks of its unstarted work packages the same way. An item approved before WP11 keeps its check: its
  file is a target of its own, and joins `it` in the first landing that edits it after the item's work package is
  Done. Until WP11 a new test goes in a test file that exists. *(owner, 21 Nov 2026, approving the lead's
  proposal of fewer test binaries, from 265 towards one a package)*
- **The merge tier is targeted.** The change is the set of paths that differ from the merge base with
  `origin/main`, including uncommitted and untracked paths. Every file inside a workspace package selects
  that package. Declared edges in `tools/xtask/src/selection.rs` add the packages whose tests read the
  changed fixtures, documents or other package sources. Declare a reader in the landing that adds it.
  The undeclared-read guard checks literal paths in every package. A dependency can also justify a read.
  `./dev selection` prints dependency reach separately from the direct CPU selection. Device proof reuse
  still checks transitive normal and build dependencies and one dev-dependency hop through `package_inputs`.
- **Each step runs when the change reaches its inputs.** Exact reference pins, repository guards, documentation
  and undeclared-read checks always run. A Rust or shared input selects rustfmt. Reaching a package or a
  shared input selects workspace, Wasm and feature Clippy, and a scoped test build. From `GATE-TIME` WP51
  the packages that build takes decide two more builds: their doc tests, with the Cargo features the
  workspace build gives each package and with GPU acquisition forbidden, and, for each feature line of
  `.config/long-tests.txt` whose package is among them, the line's `cpu` cases that the workspace build lacks,
  each a process under the merge's ten-second stop and retry. A line's device cases stay with `long-tests`,
  an SDK setup case stays on main, and a line with no such case builds nothing. A package that only depends
  on a touched one is not among them. A change that reaches no package runs neither, and the check says so.
  `./dev selection` names the packages whose doc tests run and the feature lines whose CPU cases run. The SDK and 2D guard
  checks follow the package features and input files declared in `tools/xtask/src/selection/steps.rs`.
  The merge profile guard probes SDK game declarations without default features. The main-branch
  guard probes their normal defaults. Both check every isolated rules profile and the compiled
  declaration digest. Only the normal check can issue a receipt for play.
  Profile configuration parity stays in the repository guard. Script suite selection follows Python imports,
  file names and declared package inputs in `tools/xtask/src/selection/suites.rs`. Declare other reads there.
  A merge suite with unknown inputs always runs. The repository suite incorporates both shape suites.
- **Shared and unknown inputs.** A change to the root `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`,
  `clippy.toml`, `.cargo/`, `dev`, `dev.ps1`, `tools/xtask/` or `.config/nextest.toml` selects all merge
  guards, lints and script suites plus the runner's fast CPU tests. Direct owners and readers of other
  changed files stay selected. The long, draw-probe and short GPU lists select the runner and their
  declared consumers. An unknown path or a checkout with no computable difference selects all packages
  for fast CPU tests. `./dev check-all` always selects the complete workspace.
- **CPU coverage on main.** `workspace-tests`, every four hours from `GATE-TIME` WP40, runs the full workspace CPU suite, including every downstream
  consumer and the SDK setup groups in `.config/nextest.toml` (CLI dev and match rehearsals and the
  engine prediction sound case). It also runs every package's doc tests and every feature line's additional
  CPU cases, the dependants' ones that a merge leaves out included (`GATE-TIME` WP51), and the refusal controls of `sim2d_profile.py` and `sdk_surface.py`. The guards themselves stay before merge.
  The CPU job runs every eligible CPU script suite. It owns `test_game_rules.py`,
  `test_exact_baselines.py`, `test_merge_verify.py`, `test_module_build_cache.py`,
  `test_verification_admission.py` and `test_merge_window.py`. It also runs all of
  `test_background_launch.py`. Merge checks the lease callers, policy and helper handoff.
  Both CPU commands compare discovered cases and ignored flags to the inventory in both directions for
  every selected build. They reconcile the exact CPU identities with the test report. Feature-line cases
  already exercised in the workspace run once. The two main-branch jobs both use workspace Cargo features.
  `gpu-tests` lists and checks target names with runnable device cases. `workspace-tests` lists and
  checks all other names plus those with runnable CPU cases, including new and empty targets.
  `./dev long-tests` lists and checks each feature build with a device case and runs those cases.
  The CPU job lists every other feature build. In a mixed build with named targets, it
  also lists each target adding a CPU case. The five SDK dependency tests still run in both CPU tiers.
  Resolve their common Cargo queries in Nextest setup before starting their case timers.
  The docs check rejects a feature-gated test without a line in `.config/long-tests.txt`.
- **The risk the selection accepts.** A path assembled at run time, an undeclared guard or script input,
  a downstream behaviour change, including a broken doc example or feature case of a package that depends on
  the changed one, or a feature combination no line lists can escape a merge. A touched package's own doc
  examples and feature lines' CPU cases do not, from `GATE-TIME` WP51. The next CPU run on
  main, `workspace-tests` every four hours from `GATE-TIME` WP40, covers these, so such a fault can sit on
  main for about four and a half hours where it sat for about one and a half; a GPU-only regression is
  still found within about two hours by hourly `gpu-tests`. Detection time includes admission and execution. Attribution can take longer.
  From `GATE-TIME` WP39 a check on main's tip judges only what differs from its nearest passing ancestor,
  the nearest commit with an entry in the shared pass record, and runs nothing when the tip's own tree has
  one. So a test that fails on main outside a merge's selection no longer fails other modules' Ready for
  Review, and the script's run on main after a failed merge no longer finds it: `workspace-tests` is where
  such a test is found. If a failing test is outside the change's reach, inspect
  `python3 "$ORCHESTRATE_SCRIPT" main-check workspace-tests`. A confirmed main failure belongs with the first
  failing commit. Follow the main-broken procedure and leave the unrelated test intact.
- <a id="what-keeps-the-merge-tier-fast"></a>**What keeps the merge tier fast.** `./dev check` runs tests side by side and ends with the time of each of
  its steps and its ten slowest tests, and from `GATE-TIME` WP12 with the summed time of its tests and of its GPU
  tests. Those are reports: nothing fails on how long a check takes, because checks run beside builders. The following
  rules do fail a merge, beside the other counts that only fall. *(owner, 21 Nov 2026: "Yes, plan it")*
  - *The GPU test count only falls*, from WP28. Compare distinct device-requiring cases across the workspace with the ratchet baseline, including feature-gated and long cases. Touched-crate or merge selection never sets the ceiling. Moving or renaming a case leaves its device requirement intact.
  - *The limit on one test.* A test still running at ten seconds is stopped, and the check runs it once more,
    alone, after the others. On the Mac the retry has a thirty-second wall limit and must pass its assertions
    within a bound of ten seconds of user and system processor time per thread declared in
    `.config/nextest.toml` (one by default). This includes any processes the case started and waited for.
    At the wall limit the runner stops the case and its process group. Load and overlap appear in the report
    alongside both wall durations, the processor time, its bound and the verdict. Off the Mac the merge
    retry has a ten-second wall limit. `./dev check-all` uses its own thirty-second serial retry and main-branch
    verdict rule above. Assertion failures and runner errors fail the check.
  - *One thread wide*, from `GATE-TIME` WP35. `./dev check` runs every test process, on both passes and as
    the merge's check, with Rayon's default pool one thread wide (`RAYON_NUM_THREADS=1`). A test that proves a
    many-thread route asks for its width itself and declares that weight in `.config/nextest.toml`.
    `./dev check-all`, `./dev long-tests` and `./dev gpu-tests` keep the machine's width.
  - *The exempt list only shrinks*, from WP12. A test is exempt from the limit only by its exact name in
    `.config/nextest.toml`. `GATE-TIME` empties the list, and no landing adds a name or loosens the limit.
  - *A main-tier test is added only by a plan*, from WP12. The entries of the main-tier list and the tests marked
    `long:` are counted, and the count only falls. The one exception is a landing that a done-when item asks
    for, [as above](#what-is-proved-and-how-hard): it raises the rule's version, which starts the count again.
    A builder with no such item makes the test fast, or writes the proposal for a planner in its module's log.
  - *No new test binary unless a plan names it*, from WP12. A plan names an integration test target when a
    done-when item's check runs it with `--test`, open or Done, or the main-tier list names it. The targets no
    plan names are listed in `.config/unplanned-test-binaries.txt`, which only shrinks, and a target that is
    neither named nor listed fails. So a new test goes in a test file that exists, and a planner who wants a
    new binary names it in an item's check. A planner does not drop the last check that names a binary which
    exists: the next merge in any module would fail on it.

  The docs check also fails when a test marked `long:` sits in a binary the main-tier list does not name.
- **A test runs in a process of its own, beside others**, from `GATE-TIME` WP8. It relies on no other test of its binary having run and
  on no static shared with one, so a mutex in a test file does not make tests take turns. A test that needs a
  device to itself joins a group in `.config/nextest.toml`, and one that starts a thread pool is counted there as
  heavy, in the landing that adds it. The merge runner gives a timed-out case one serial retry. `./dev check` needs cargo-nextest installed, and says so where it is missing.
- **A change is tested where it is made.** A builder runs the tests of what it touched while it works, and
  `./dev check` once, to merge. When a work package changes what a long test or a test behind a feature
  guards, its item runs the affected test or a focused check of that behaviour. The scheduled `long-tests`
  check runs the full main tier on main.
- **A diagnostic runs in no tier.** A physical or f64 reference is run by hand, when output looks wrong.

## Rules
- **Exclusive resources:** simulator (the one booted iPhone simulator; an `ios-sim` check takes it), exact-images-result (the scheduled verifier’s FIFO handoff)
- **Shared resources:** gpu: 3, chrome: 3  *(lead, 22 Dec 2026: chrome 2 to 3, because four proofs queued for Chrome at load 11 with 76% of memory free; go back to 2 if Chrome runs start timing out. 16 Dec: gpu 2 to 3 so builders get a slot beside main checks. 1 Dec: gpu halved to 2 after load-only GPU failures. Owner delegated lock tuning to the lead)*
- **Lock hold limit:** 30 minutes
- **Main-branch check exact-images:** `git cat-file blob 11dd85ded9eb26b0d98369cbde8e7dc9c35724ae | python3 -c 'import sys; source=sys.stdin.buffer.read(); scope={"__name__":"pinned_dispatch"}; exec(compile(source,"exact-images dispatcher","exec"),scope) if source else sys.exit(75); sys.exit(scope.get("main")(source))'`; every 4h; lock exact-images-result; timeout 45m  *(the lead runs `main-check --due` each hour; the dispatcher is a pinned Git blob so it also runs across earlier bisect revisions)*
- **Quiet-batch check native-motion:** `python3 scripts/native_motion_schedule.py due`; daily in the lead’s quiet batch
- **Main-branch check long-tests:** `grep -q THRUM_GPU_SLOT tools/xtask/src/gpu_slot.rs 2>/dev/null || { echo "long-tests takes no GPU slot of its own at $(git rev-parse --short HEAD); unjudged" >&2; exit 75; }; THRUM_GPU_SLOT=take THRUM_GPU_SLOT_WAIT_SECS=3600 ./dev long-tests`; every 4h; timeout 210m  *(owner, 20 Nov 2026: long tests stay off every merge check; every 4h from 21 Nov, owner, for the same GPU starvation and accepted risk as exact-images. GATE-TIME WP41, 18 Dec 2026: the command takes a `gpu` slot for each device case of a listed binary and each feature line with a device case, so the line names no lock; a revision before WP41 is unjudged because it would run device cases with no slot; 210m = up to two hours of device cases and builds seen under load plus the hour of slot waits: each device case asks for its own slot, and on 18 Dec a run's queue waits reached 1,091 s by its twelfth request)*
- **Main-branch check cross-target:** `bash scripts/check_cross_target.sh`; every 4h; timeout 15m  *(TEST-SUPPORT WP9, 13 Dec 2026: also lints the iPhone build and the shipped Mac feature set; 6m07s from cold at load 60, so 15m stands. Lead, 11 Dec 2026: every 4h, from 1h, to cut machine load; gpu-tests stays hourly because GATE-TIME's ~2-hour detection budget and scripts/test_gpu_tests_schedule.py pin it; workspace-tests every 4h from GATE-TIME WP40. planner, 20 Nov 2026: the Linux and Windows type-check of the tests runs on main, not in a merge's check)*
- **Main-branch check gpu-tests:** `grep -q '"gpu-tests"' tools/xtask/src/main.rs || { echo "gpu-tests command absent at $(git rev-parse --short HEAD); unjudged" >&2; exit 75; }; if grep -q THRUM_GPU_SLOT tools/xtask/src/gpu_slot.rs 2>/dev/null; then THRUM_GPU_SLOT=take THRUM_GPU_SLOT_WAIT_SECS=900 ./dev gpu-tests --workspace; else python3 "$ORCHESTRATE_SCRIPT" lock gpu -- ./dev gpu-tests --workspace; fi`; every 1h; timeout 45m  *(GATE-TIME WP41, 18 Dec 2026: the command takes its own `gpu` slot for its device pass, so the line names no lock; a revision before WP41 runs whole under `lock gpu`, as the line used to; 45m = builds of up to 15 minutes, the 15-minute slot wait and the device pass. Owner, 7 Dec 2026: hourly GPU device suite. Owner, 8 Dec 2026, gave the lead the mandate to manage checks for risk and throughput. Lead, 8 Dec: hourly again because scripts/test_gpu_tests_schedule.py pins the hourly schedule and the backtick-less 4h line broke it; the lead stops runs while merges are queued until that test reads the declared schedule)*
- **Main-branch check workspace-tests:** `./dev check-all`; every 4h; timeout 60m  *(owner, 20 Nov 2026: a merge runs the tests its change touches, and the full workspace runs on main; narrowed to the complementary CPU selection from GATE-TIME WP29 without a GPU lock; every 4h from GATE-TIME WP40, which ends a run with nothing new to judge at once; scripts/test_gpu_tests_schedule.py holds it to at most 4h)*
- **Human decides:** changing purpose or the V1 exit; spending; publishing, licensing or deploying; irreversible
  actions. Milestone order within the V1 exit is the agents' call.
- **Licences and paths not to touch:** no GPL or share-alike code or data (restrictive-licence code may inform ideas
  only); never modify Broadsides (ported module by module under [the port decision](docs/design/decisions/SEA-AND-CLOUD-PORT.md));
  preserve the owner's uncommitted files.
- **Antigravity permissions:** skip-permissions
- **Claude permissions:** bypassPermissions
- **Pre-queue check:** cargo fmt --all --check && (git diff --quiet origin/main...HEAD -- crates/thrum/src crates/thrum-render/src crates/thrum-app/src || CARGO_BUILD_JOBS=4 CARGO_INCREMENTAL=0 ./dev check-web)

## Native motion qualification

The lead runs the daily trigger on main with the installed orchestrate script in `ORCHESTRATE_SCRIPT`.
The trigger claims the shared quiet window, checks for competing work and defers an occupied window with
the revision and reason still due. An hourly runner that already holds its run lock makes the window busy,
including while the runner is waiting for its scheduled start. New hourly runners wait for their next
trigger when the quiet batch already holds their run locks.
An admitted batch runs the two realtime matrices on one pinned main revision under the exclusive GPU
reservation. A separate process keeps the quiet claim live while either the scheduler or supervisor
holds it. Either the scheduler or supervisor can drain capture groups, including stages that start
separate sessions and inherit the run token. If the scheduler exits early, the supervisor publishes
the recorded verdict before releasing admission and GPU capacity.
For checks-only builder starts, the lead uses
`python3 scripts/native_motion_schedule.py checks --module MODULE --worktree WORKTREE` with the same
installed orchestrate script and the remaining arguments from the scheduler's checks-only invocation.
This entry waits before starting the scheduler when a quiet motion batch holds the Mac.
The batch holds the scheduler's hourly, module and merge admission locks through publication.

For a release, run `python3 scripts/native_motion_schedule.py release-run --revision "$REVISION"` in the
reserved quiet batch. Qualify exact images on that revision through the scheduled exact-image check. For a release
revision away from the scheduled tip, run the revision's own `verify --full` with GPU and Chrome capacity,
then supply its record with `--exact-record` to the release check.
`python3 scripts/native_motion_schedule.py release-check --revision "$REVISION"` requires passing exact-image
and motion records on the same release revision.

## Project guidance
[thrum-engineering](.agents/skills/thrum-engineering/SKILL.md) holds the engine rules for planning, building and
reviewing. The [engine requirements](docs/design/ARCHITECTURE-BRIEF.md) map engine responsibilities. The
shared contracts are [docs/design/CONTRACTS.md](docs/design/CONTRACTS.md), and capability status is
[docs/design/maturity.json](docs/design/maturity.json): one row for each capability, with implementation,
correctness, visuals and device kept apart. A landing writes to it by
[the five rules](docs/design/MATURITY.md#what-a-landing-writes).
Scratch goes in `tmp/<task>/`, under [the storage rules](docs/ASSET-LIFECYCLE.md).

Some items need a fresh reader, for example CREATOR's WP3.1: an agent that has opened only the documents the item
names. A reviewer cannot be that reader, because the review skill and these settings load engineering guidance
before any item is read. The lead commissions the fresh reader as a separate new session, never the builder or the
reviewer, with the task the module's design specifies. The builder retains its record as evidence, and the reviewer
judges the record and reruns what it retains.

## Agents

| Role            | Codex              | Antigravity          | Claude               |
|-----------------|--------------------|----------------------|----------------------|
| Planner         | gpt-6.3-astra high | gemini-4-carbon high | claude-opus-5-6 high |
| Builder         | gpt-6.3-astra low  | gemini-4-neon medium | claude-opus-5-6 low  |
| Reviewer        | gpt-6.3-astra high | gemini-4-carbon high | claude-opus-5-6 high |
| Design reviewer | gpt-6.3-astra high | gemini-4-carbon high | claude-opus-5-6 high |

This table says how each model is used, and stays filled in. The Routing table says where work goes.

## Routing

| Work | Goes to | When |
|------|---------|------|
| Everything | claude, then antigravity | |
| Planner, Reviewer for visual-battery, PUDDLES | antigravity, then codex | |

Codex gets only plans and reviews of what the visual test battery's Codex session asks for, once Antigravity is out;
that session builds those features itself. Its requests are planned with `--label visual-battery`. PUDDLES is named
because its open work packages were planned before labels existed. *(owner, 22 Dec 2026)*
