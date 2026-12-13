# Baseline guard: a change to another module's exact reference images is found on main and traced to its commit

11 November 2026, planned again 15 November 2026; the Wasm record planned 25 November 2026. [Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#exact-baselines) · [the brief](../VISION.md). C12 in
[CONTRACTS](../../design/CONTRACTS.md) governs evidence.

## The requests

The owner's planning task of 11 November 2026 ended:

> APPLE-PRESENTATION WP1's jitter change broke APPLE-TILE's exact baseline comparisons, and nothing caught it
> before it merged (.orchestrate/evidence/APPLE-TILE/WP2-review.md MF1). Say in ARCHITECTURE.md or the affected designs
> how a module's change that alters another module's exact baselines gets caught before landing.

WP1 answered it with a verifier and a gate that refused any covered change without a proof of its exact content.
That gate stalled the build ([the report](../../../.orchestrate/evidence/BASELINE-GUARD/WP2-replan/proof-regime.md)), and on
15 November 2026 the owner approved the report's regime:

> Ok, let's get the script and skill changes done then once we've got orchestrate to where it needs to be, let's
> get the lead on Thrum working.

> We want all these fixes in place before I head to bed tonight.

In the lead's session that day the owner said "Go ahead" to a gate that only warns, an hourly verifier on main,
`gpu: 2, chrome: 1`, this module planned again, and an unintended image change sitting on main for about two
hours. That 15 November estimate used the hourly schedule. The owner moved the interval to four hours on
21 November. The check finds a moved image on main and traces it to its commit. The guard still refuses
unauthorized changes to the references before merge.

The lead's task for this plan, of 15 November 2026:

> The script now does the sentinel's shared run, retry, bisect and naming the culprit. Re-plan BASELINE-GUARD
> down to what remains Thrum's own (for example the verify command and the CPU ownership guard), and decide what
> happens to its in-flight WP2 on branch build/baseline-guard.

The lead's task of 25 November 2026, after three reviews of `GAME-SPLIT` WP3 found the verifier recording the
hashes of a Wasm file its captures did not run:

> Plan the fix in BASELINE-GUARD as a plan change or its next work package, with an item like: every registered
> Chrome capture's instantiated Wasm SHA-256 equals the Wasm SHA-256 in the verifier's artifact record. It must
> not change any retained reference bytes.

## Purpose and scope

[The module list](../ARCHITECTURE.md#exact-baselines) states the rules. This module builds the parts of them
that are Thrum's own.

**Built:**

1. **The verifier** (WP1): `python3 scripts/exact_baselines.py verify --full`. From a clean checkout it draws
   fresh output on the Mac and in Chrome and compares it with every registered baseline, byte for byte.
2. **The answer for a commit** (15 November, with the ruling): `python3 scripts/exact_baselines.py verify`. It
   draws nothing. It asks the main-branch check `exact-images` whether a passing run contains the commit.
3. **The gate as a notice** (15 November, with the ruling): `./dev check` prints a warning for a covered change
   that no proof names, and never refuses.

**Commissioned (WP2):**

4. **The reference guard.** `./dev check` refuses a commit that changes a registered reference, its comparison
   or its registration unless the same commit records the refresh in the registry. It needs no GPU.
5. **One proof.** The run on main is the only proof of the exact images, so the local proof file and the gate
   that read it are removed.
6. **Scratch that stays bounded** in the checkout the run on main uses.

**Commissioned (WP3):**

7. **A record that names what ran.** The record holds the hashes of the Wasm bundle the Chrome captures drew,
   and a run fails when a capture instantiated any other.

**Not commissioned:** changing any baseline, comparison or tolerance; toleranced baselines such as the G7
route's; visual judgement. Scheduling the run on main, its single flight, its retry, the bisect and naming the
first failing commit are the orchestrate script's, and nothing here repeats them.

**Owns:** the registry file, the verifier and the reference guard. The retained references, and the right to
refresh them, stay with each baseline's owner module.

## Research

- **Slow tests run after the merge, shared, with culprit finding.** Google's continuous testing runs the
  expensive suites on the trunk at intervals and bisects a failure to the change that caused it, because testing
  every change before submission does not converge at that rate of change (Memon and others, "Taming
  Google-Scale Continuous Testing", ICSE-SEIP 2017). Chromium's tree works the same way, with a revert as the
  first response. Cheap tests stay before the merge, as in Rust's bors and merge queues.
- **A pinned file changes only with its recorded digest.** Lockfiles (`Cargo.lock`, `go.sum`) and Bazel's
  `sha256` on a fetched archive make a change to pinned bytes fail until the recorded digest changes in the same
  commit, which turns a silent change into a reviewed one. `cargo build --locked` also refuses a lockfile that
  has lost an entry the manifest still needs, so dropping a pin is no way round it. The reference guard is
  both, for the references and for the set of baselines.
- **An artifact is named by a digest taken where it is used.** A container deployed by tag can run an image
  other than the one tested, so a deployment names `image@sha256:…` and the runtime checks what it pulled.
  SLSA provenance names its subject by digest for the same reason, and Subresource Integrity has the browser
  check the bytes it fetched against the hash the page states. The Wasm record is the same idea, with the
  digest taken from the bytes the page compiled.
- **A narrower proof key was designed and is set aside.** [Later work](#later-work) has the record.

## Mechanism

### The registry

One file, `.config/exact-baselines.json`, lists each registered baseline: its identity, its owner, its retained
reference files, how a fresh candidate is produced and compared, and the files that make the comparison. The
table in
[the module list](../ARCHITECTURE.md#exact-baselines) is the same registry for people; the two must agree. Its
`covered_paths` are the paths whose change the notice reports.

### The run on main

`ORCHESTRATE.md` declares the main-branch check `exact-images`. Before WP4 its command is `verify --full`. The script
runs it on main's tip in a checkout of its own, kept between runs so the builds stay warm, holding the `gpu` and
`chrome` locks. The verifier:

1. refuses a tree with uncommitted changes, and reports low disk space as its own named failure;
2. builds the release game, the cooker and the proving bundle of the Wasm page;
3. cooks the showcase valley fresh and runs `APPLE-TILE`'s native matrices unchanged;
4. captures the four Chrome `fixed` runs from that bundle, requires each to have instantiated the Wasm file the
   run recorded, and compares each with its retained manifest, record by record, by the SHA-256 of each frame's
   decoded bytes;
5. exits non-zero on any difference, naming the baseline, its owner and the comparison;
6. writes a record of the run, pass or fail: the revision, the content key of the covered paths, the binary and
   Wasm hashes, the Wasm hash each Chrome capture instantiated, and the cooked root.

It takes every input from the checkout and its own fresh outputs. One run takes about 16 minutes
([58 passing records](../../../.orchestrate/evidence/BASELINE-GUARD/WP2-replan/proof-regime.md#measured-this-session): native
matrices 410 s and 369 s, the four Chrome sets about 140 s).

### Scheduling exact images and motion (WP4)

After [APPLE-TILE WP14](../APPLE-TILE/DESIGN.md#fixed-comparisons-and-realtime-motion-wp14), `verify --full`
continues to draw every registered reference at its original size. Step 3 above selects the fixed comparisons
of both native matrices. The four Chrome captures still check all 481 records per set and their instantiated
Wasm hashes. The same entry serves planned refreshes and GAME-SPLIT WP4.7. The `verify` coverage query still
answers for exact images. Merges run the CPU reference guard.

Keep the four-hour schedule and the 45-minute command watchdog. The scheduler takes one exclusive
resource, `exact-images-result`, before it starts the command timer. Its FIFO queue lets a retry wait for
a specific comparison to finish. The verifier worker runs independently in a clean checkout pinned to
the requested commit and owns its scratch, GPU and Chrome capacity through cleanup. The quiet batch
counts the worker as competing work throughout. Direct callers of `verify --full` keep their lock convention.

The scheduled command normally returns the completed result in its first attempt. Two handoffs cover a slow run.

1. If the worker is still advancing near the watchdog, it queues for `exact-images-result` while the waiting
   command still holds that resource. Ticket acknowledgement is independent of GPU or Chrome admission.
   Once the worker acknowledges its live ticket, the command returns 75.
   The worker takes its turn ahead of the retry and releases the resource after it publishes its terminal
   record and cleans up. The retry then collects the result. While waiting for the resource the scheduler
   stays on the same commit, consumes no further timed attempts and grants no coverage.
2. On the first named failure, the collecting command queues a fresh worker on the same resource and waits
   for its ticket acknowledgement before returning 1. That worker repeats the whole verification on the
   same commit with fresh captures. The scheduler's next attempt collects this second result. A second
   mismatch gives the scheduler two failures and starts its bisect from the earlier pass. A passing
   confirmation returns 0. Each delivery identifies the scheduler flight, requested SHA and worker run,
   so collecting one failure twice cannot confirm it.

For example, a run yielding at minute 44 and finishing at 51 gives exits `75, 0` on success.
If its last comparison differs and the fresh run repeats it at minute 102, the exits are `75, 1, 1`
on the original SHA, even if main advances between observations. A worker must survive the timed
command's process-group cleanup. Supervise builds and captures for lack of progress. For fixed work,
only a newly completed sample or checkpoint renews that wait. A wedged or lost child, crash, unreadable
record or comparison failure gives its named failure, including between attempts. Only a complete
passing record for the requested revision can return 0.

At activation, pin the scheduled dispatcher independently of the checkout under test. For example, the
command in `ORCHESTRATE.md` can load a self-contained dispatcher by its tracked Git blob ID. Orchestrate
reuses that command and resource declaration at each bisect midpoint. For both sides of activation,
the dispatcher gives the worker the midpoint SHA and the worker supplies GPU and Chrome capacity before
calling that checkout's own `python3 scripts/exact_baselines.py verify --full`. A pre-WP4 midpoint
therefore runs its combined matrices and returns their historical verdict, including 75 for a validated
incomplete capture. At and after WP4 the same invocation selects fixed comparisons. Each checkout
supplies its own verifier, registry, inputs and comparisons. If the pinned dispatcher cannot be loaded,
the configured command reports the dispatch problem and exits 75. The scheduler owns verdicts and attribution.

The other entry takes a clean main revision, builds the native release binary and cooker and runs the two
matrices' realtime selections. It needs Metal and the full authored sequences because elapsed-time route
motion and recovery from a render stall can only be observed while the engine runs. Record the revision,
binary and cooked root, recipe, scenario, load and verdict for each arm, with the same source, timing and
cleanup records the combined run produced. The two tiers publish distinct results. A release needs passing
records from both on its release revision.

The current hourly `main-check --due` runs alongside builders. Give the lead's recurring daily quiet batch
a separate command for native motion and register its trigger and release invocation in the project settings.
Keep a pending changed main tip until the batch can run it. At release, select the release revision explicitly. The lead reserves the Mac for the batch,
drains builders and competing checks and holds new starts through completion. Acquire device capacity only
inside the reservation. A timer firing, low sampled load or a free GPU slot alone cannot admit a run.
A busy or interrupted window leaves a pending revision and reason visible for the next window. A validated
incomplete capture stays unjudged (75) with its named condition and retained evidence. A genuine difference,
process deadline or crash stays a failure. Never let a pending or unjudged run cover a release or trigger a
culprit bisect. Schedule and exercise the quiet entry before switching the ordinary verifier in the same
landing. The builder proves dispatch and outcomes on its own checkout with a controlled schedule and child
processes. The first scheduled live motion record is owned by the lead's batch and gates no builder.

The [tier ruling](../ARCHITECTURE.md#ruling-on-exact-images-and-realtime-motion) authorizes this scheduling
change. Keep comparison pins current and preserve the existing reference, disk-space and failed-capture guards.

### Scheduler loss during native motion (WP5)

The quiet-claim keeper owns admission through cleanup. Its PID can still be live after the scheduler
has died. Only the scheduler holds a separate lifetime lock for the admitted run. After validating both
realtime matrices, the verifier checks that lock and records the run token with the terminal pass. This
check orders completion against scheduler exit even if the operating system pauses the supervisor.
Recovery may publish that pass after scheduler exit. If the scheduler died during capture, recovery
publishes `unjudged` for the same run and revision, records the scheduler-loss reason and leaves the
revision pending. A pre-existing terminal comparison failure still carries its original reason.

A release may select an older checkout whose verifier does not supply this confirmation. The live scheduler
can publish its validated pass. During recovery an already published dispatch remains authoritative.
A passing verifier record alone from that checkout cannot establish the order, so recovery leaves the
revision pending. The quiet claim, module locks and device and merge tickets stay held through cleanup
and publication in either order.

The checks-only builder entry in `scripts/native_motion_schedule.py` shares admission with the motion
batch. An active checks-only builder makes the batch defer. A checks-only request arriving during
an admitted batch waits at the shared gate through publication and release, then uses the installed
orchestrate 3.5.0 scheduler's `quiet_wait(worktree)` before launching `run --checks-only`.

### The hourly runner in the quiet-window test (WP6)

The motion batch takes each main-branch check's run lock before it claims the window. A runner that has
reserved its check and not yet started, which orchestrate lists as `scheduled`, therefore defers the batch,
and a runner started during an admitted batch finds the check taken. Orchestrate 3.5.1 left that rule and
`scripts/native_motion_schedule.py` working. It broke only the test's way of making a `scheduled` runner.
The test called the script's runner function in a child process, patched its file writer to stop it, and
seeded an earlier run by writing a record. 3.5.1 spaces a runner only from earlier runs whose recorded
command matches the configured one, the seeded record had no command, and the runner never waited.

The test proves the rule on a real runner through what orchestrate documents for a project: the
`Main-branch check` settings line, the `main-check` command and the result line it prints.

- The fixture's settings declare the check with a `gap`. A first `main-check <name> --start` runs and
  passes. A second then stays `scheduled` until the test stops it.
- Orchestrate counts the gap from the first run's start and starts the runner when it ends, whether or not
  the test has released it. So each wait the test makes while it holds the runner has a deadline that fails
  the test, and the gap is longer than those deadlines together. The runner then cannot leave `scheduled`
  on its own while the test still judges it, on a loaded Mac too. The trial held with one hour against seconds.
- The test reads the runner's state and PID from the `in_flight` field `main-check <name>` prints, and the
  refusal from the `ALREADY_RUNNING` result of `--start`.
- For that runner the test calls and patches no function of the script, and writes or reads no run record
  or flight file itself.

The rest of the test still reaches orchestrate the way the scheduler does, through the functions
`native_motion_schedule.py` calls. That coupling belongs to the scheduler and stays as it is in WP6.

Orchestrate marks every item check it runs with `ORCHESTRATE_ITEM_CHECK` and refuses `main-check <name>`
asked under that mark, for a fixture repository as for the project's own
([marked and unmarked trial](../../../.orchestrate/evidence/BASELINE-GUARD/WP6-planning/item-marker.log)).
[The settings](../../../ORCHESTRATE.md) rule that an item check does not call `main-check`. So no WP6 item
has a `check`, and the test leaves the mark alone in the environment of the commands it runs. The test is
proved where no mark is set:

- The test command, `./dev check`, runs every test in `scripts/test_exact_baselines.py` in its script
  suites, against the script that runs the merge, on the merged work. A failing test refuses the merge.
- The builder runs the whole file on its candidate with the installed script and keeps the verbose output,
  with the commit and the script's version, in `.orchestrate/evidence/BASELINE-GUARD/WP6/` as both items'
  evidence.
- The reviewer runs the test and the file in its own shell on the checkout under review, and reads the
  hourly-runner part of the test.

### The Wasm a Chrome capture runs

Since `GAME-SPLIT` WP3 the browser build is two bundles. `examples/v1-game/web/build.sh` builds the **normal
bundle**, which holds no qualification page or hook, and `build.sh --proving` builds the **proving bundle**,
which holds them. The capture page is only in the proving bundle, so that is the build every registered Chrome
baseline draws ([the ruling](../ARCHITECTURE.md#ruling-on-the-wasm-a-chrome-capture-runs)). A capture given no
web root chooses and builds a bundle itself. The verifier as WP2 left it hashed the normal bundle and let the
capture choose, so a passing record named a file no capture ran. WP3 builds two things, and needs both.

- **One bundle, handed over.** The verifier builds the proving bundle once, records the SHA-256 of each of its
  files under `wasm_artifact_hashes`, and gives that folder to each of the four captures as its web root. It
  builds no other bundle, and the capture makes no choice.
- **The hash is taken where the Wasm is loaded.** Each capture reports the SHA-256 of the bytes its page handed
  to WebAssembly, hashed inside the page by `scripts/wasm_receipt.mjs`, which `HOST`'s lifecycle checks already
  use on this bundle. The verifier compares it with its recorded hash of `v1_game_bg.wasm` and writes it in the
  record as that comparison's `instantiated_wasm_sha256`. A hash that differs, or a capture that reports none,
  fails the run with exit 1, naming the baseline and its owner, whatever the pixels did. It is never exit 75: a
  different executable is a difference, not load.

Handing the folder over makes the two hashes agree today without the second part. The second part is there
because the fault was a silent choice made between the verifier's hash and the page. A default, a rebuild or a
cache anywhere on that path would bring it back, and only a hash taken in the page shows it.

Where the bundle is built is the builder's choice. A copy kept in a run's scratch is removed with that run's
captures, so [the scratch rule](#scratch) keeps its bound.

**Check that it can work.**

- *The fault as found.* The verifier hashes one folder and the capture serves another. The instantiated hash
  differs from the record's, and the run fails at the first Chrome baseline, by name.
- *A page that loads its Wasm by a route the receipt does not see.* The capture reports no hash and the run
  fails. The receipt observes `WebAssembly.instantiate` and `instantiateStreaming`, and
  [the third review of `GAME-SPLIT` WP3](../../../.orchestrate/evidence/GAME-SPLIT/WP3-review-3/proving-receipt-r3.json)
  took one from the proving bundle in Chrome. None has been taken from the capture page inside a verifier run,
  and [the builder's draft](../../../.orchestrate/evidence/GAME-SPLIT/WP3/round-3/exact-receipt-proposal.patch)
  ran only against stand-ins, so WP3 makes one real run and keeps its record.
- *Every other caller of the capture.* It reports the hash only when asked, so a capture another module runs
  builds, serves, draws and writes what it did before.
- *Cost.* The page hashes one file of under 11 MB, four times a run. The run makes one Wasm build where it made
  two, the verifier's normal bundle and the capture's own proving bundle.

### The answer for a commit

`verify` hands the question to the script, `main-check exact-images`, and returns its exit status. It passes
once a passing run exists on a main commit that contains HEAD, waiting for the run under way or starting one.
It fails when main fails at or before HEAD, and on a branch that main does not contain. It exits 75 when the
run has not finished inside the wait the script allows a check. It is the `check` of an item in most modules'
done-when files, with no `lock`: an item lock held while it waits would take a `gpu` slot from the run it waits
for.

### The reference guard

With the gate only a notice, one hole opens. A builder whose change moves an image can make the run on main pass
again without fixing it, in three ways: regenerate the reference, loosen the comparison, or take the baseline
out of the registry. Rule 1 forbids each, but only a reviewer would find it, later. The guard makes each fail at
the merge.

**What is protected.** For each baseline the registry lists its **comparison files**: the files that choose
which comparisons run, read the reference and decide whether a candidate equals it. Today they are:

| Baseline | Comparison files |
|---|---|
| Every one | `scripts/exact_baselines.py`: the verifier, which reads the registry, runs each comparison and turns the results into the exit status |
| `apple-tile-native` | `scripts/exact_baselines_native.py`; the matrices `scripts/apple_tile_m1.py` and `scripts/apple_tile_m2.py`; `scripts/apple_tile_m0.py`, which both are built from; and `scripts/compare_v1_pixels.py`, whose `compare` is the byte equality both call |
| The four Chrome baselines | `scripts/apple_tile_m1_compare_browser.py` |

The list is written out in the registry, not traced from imports. A comparison file that gains an import has
itself changed, so the change arrives with a refresh, and that refresh is where the list gains the new file.

A baseline's **protected files** are every tracked file of its reference and every one of its comparison files.
Its **definition** is every field of its registry entry but the pin and the refresh: its identity, owner,
reference path, candidate, comparison, record count and list of comparison files.

**The pin and the refresh.** For each baseline the registry holds:

- a **pin**: a SHA-256 over the definition and over the path and Git object ID of every protected file, at the
  commit;
- a **refresh**: the ruling in the module list that allowed the last change, by its anchor, and the module and
  work package that made it.

A baseline that a ruling ends leaves the list of baselines and enters the registry's **retired** list, as its
identity, its owner and a refresh.

**What the guard checks.** `python3 scripts/exact_baselines.py guard`, a step of `./dev check`, reads the
commit's tree, its registry and the registry at the merge base with main. It fails, naming the baseline, its
owner and rule 1, when:

1. a pin differs from the one computed at the commit. It names each protected file and each definition field
   that differs from the merge base;
2. a protected file has an uncommitted change;
3. a pin differs from the merge base's and its refresh does not;
4. a baseline is new since the merge base and has no refresh;
5. a baseline of the merge base is no longer among the baselines and is not retired;
6. a refresh, a retirement's included, names an anchor the module list does not hold.

So the registered set changes by four recorded routes and no other: a protected file changes, a definition
changes, a baseline is added, a baseline is retired. Each is a commit that edits `BASELINE-GUARD`'s registry and
names a ruling, which is one place for a reviewer to look and an edit rule 1 allows only under that ruling.
`covered_paths` is outside the pins: it selects no comparison, and only keys the verifier's record.

**Check that it can work.** [A model of the pins](../../../.orchestrate/evidence/BASELINE-GUARD/WP2-replan/guard-scope.json) at
`81138094` has the figures; `guard_scope.py` beside it reproduces them.

- *The culprit that regenerates.* Main fails, and the named module regenerates the reference to pass.
  `./dev check` fails at its merge: the pin differs. To merge it must write a refresh that names a ruling. If
  there is none, it has no anchor to name. Writing one into the module list is a builder changing a planner's
  file, in plain sight of the work package's reviewer.
- *The culprit that unregisters.* It removes `chrome-night-scene-linear` and leaves the rest alone. Every
  remaining pin is still right, so checks 1 to 4 pass. Check 5 fails and names the baseline: the merge base
  registers it and the commit neither registers nor retires it.
- *The culprit that redefines.* It lowers a Chrome baseline's record count from 481 to 480, or points a
  reference at another file. The definition is in the pin, so that baseline's pin differs and check 1 fails.
- *The culprit that loosens the comparison.* It edits the equality in `scripts/compare_v1_pixels.py`: the native
  pin differs. It makes the verifier skip an entry: all five pins differ.
- *A planned refresh* (`ATMOSPHERE` WP9, `CULLING` WP3). The ruling exists. The builder regenerates, runs
  `verify --full` on the candidate, updates the pin and the refresh, and merges all of it in one landing.
- *A comparison file edited by its owner* changes the pin, so the owner updates it in the same commit and names
  the ruling or the rule that makes the file its own. The verifier is a comparison file of all five baselines,
  so `BASELINE-GUARD` pays five pins for an edit of its own. The files listed above changed in ten commits in
  the first two weeks of November, five of them the verifier's.
- *What it reads.* Git object IDs from the commit's tree and two versions of one registry file: no build, GPU
  or browser. The tree and all five pins take under a tenth of a second, over 57 protected files for the native
  baseline and 3 for each Chrome one.
- *The founding case.* The jitter change edited exact tests in crates, not a registered reference. The guard
  does not see that; the run on main does, because every pixel moved.

### Scratch

Each run leaves its record and logs under `tmp/baseline-guard/` in the run's checkout, and a failed run keeps
its captures for diagnosis. With up to 48 runs a day and about a quarter failing before any retry, that grows
without limit, and the verifier itself refuses to start under 16 GiB free. So at its start the verifier keeps
the records of its latest runs and the captures of its latest failed run, and removes older ones. The numbers
kept are the builder's, set from the measured size of a failed run.

## What other modules use

- `python3 scripts/exact_baselines.py verify`: the answer for a commit. The item text in their done-when files
  does not change.
- `python3 scripts/exact_baselines.py verify --full`, under the `gpu` lock: a planned refresh's run on its
  candidate. `GAME-SPLIT` WP4 runs it with `THRUM_GAMES` pointing at nothing.
- A verifier record's `content_key`, `revision` and hashes, which the rulings on a frame that varies under load
  and a fixed capture that stalls compare. From WP3 its `wasm_artifact_hashes` are the proving bundle's, and
  each Chrome comparison holds `instantiated_wasm_sha256`. A record of a commit from `c33723d47` on, made
  before WP3, names the normal bundle there, which Chrome did not draw.
- The registry's pins and refreshes, which a planned refresh edits for its own baseline under its ruling, and
  which an owner edits when it changes one of its comparison files. Its retired list, for a baseline a ruling
  ends.
- After WP2, `gate`, `proof_path` and the proof file are gone. The scripts that called them
  (`.orchestrate/evidence/WATERS/finish_m1.py`, `.orchestrate/evidence/SEA/qualify_m2_baselines.py` and others like them) are
  retained evidence of a procedure the ruling ended, and nothing runs them.

## What it does not stop

- An exact test in a crate changed to absorb another module's output. Rule 1 forbids it, a reviewer finds it,
  and the run on main still catches the moved image.
- A builder that writes a refresh naming a ruling that does not allow its change. The guard checks that the
  anchor exists, not what it says.
- A helper that a comparison file calls from a file other modules edit daily. Today that is one function:
  `read_png` in `scripts/run_v1_showcase.py`, which decodes the ten 8-bit native references before
  `compare_v1_pixels.py` compares them. That file is `SHOWCASE`'s and changed in 19 commits in the first two
  weeks of November. Pinning it would ask a refresh of each, and a refresh written by reflex guards nothing. A
  decoder changed to return other pixels is a breach of rule 1 that a reviewer finds.
- A candidate that is not drawn. The files that only produce a candidate (the game, the cooker, the capture
  scripts) are what the run on main tests, and no pin covers them. One changed to emit the reference instead of
  drawing is a reviewer's to find.
- A capture changed to report a Wasm hash it did not take from the page. The comparison of the two hashes is in
  the verifier, which is pinned. The measurement is in the capture script and `scripts/wasm_receipt.mjs`, which
  produce the candidate and are not. A reviewer finds it.
- A fault in the normal bundle. No registered baseline draws it; what it ships is `GAME-SPLIT`'s to check.
- A change outside the repository: macOS, the GPU driver, Chrome, Node or `wasm-bindgen`. Main then fails for a
  cause no commit holds, and the script cannot tell. Its bisect trusts the last recorded pass without running it
  again and halves the commits after it, so when every one of them now fails it names the first commit after
  that pass. The name is a lead, and the lead reads the failure log before acting on it. When the cause is
  outside, the baseline's owner refreshes under rule 1, cause recorded.
- An unintended image change on main until the next four-hourly check completes.

## Cost

The 15 November estimate of 4 to 6 hours of one `gpu` slot and of the `chrome` slot on a busy day used
16-minute runs and a 30-minute interval. The four-hour schedule superseded that interval on 21 November. A landing pays the
guard in `./dev check`, a tree read and two reads of the registry. The times are recorded, not budgeted.

## Risks

1. **The run on main fails for a cause that is not a commit** (a flake that holds twice, low disk, a Chrome
   update). Every work package's verifier item then fails at its claim until a run passes. The lead reads the
   run's log first; the script retries once and the scratch rule keeps disk from being the cause.
2. **Two regressions overlap while main is red.** The second shows only after the first is fixed, on the next
   run.
3. **Holding `chrome` for the whole run** makes Chrome items wait up to 16 minutes. If `flow` shows a queue,
   [later work](#later-work) narrows it.
4. **Under the former 30-minute schedule,** a claim could exceed its 55-minute wait for a run and retry.
   The scheduled main check now gates no work package.
5. **An item's check that runs `scripts/test_exact_baselines.py` whole, as `./dev check` does, fails** once
   WP6 lands, because the quiet-window test asks `main-check` and orchestrate refuses that inside an item
   check. No open item's check ran the file or `./dev check` on 2 December 2026. The test command covers
   the file at every merge, so no item needs to.

## Later work

- **A two-minute tier of the native matrix** for routine runs on main, with the full matrix daily. It would cut
  a run by about two thirds and needs a ruling with `APPLE-TILE`, whose sampling it is.
- **`chrome` held only for the Chrome captures**, taken by the verifier around those steps, with the settings
  line reduced to `lock gpu`.
- **A run that skips unchanged content.** The record already holds the content key; a run on a tip whose key
  equals the last pass's could answer at once.
- **The PNG decoder inside the pins.** Moving `read_png` into the comparison's own file would close the first
  helper listed under [what it does not stop](#what-it-does-not-stop). It changes `APPLE-TILE`'s comparison and
  `SHOWCASE`'s script, so it needs a ruling with both.
- **The narrower key.** WP2 as first planned took the files of crates the game does not link out of the proof's
  key, and nine commits of it are on the branch `build/baseline-guard`, unmerged. It spared 18 of 204 lapses.
  With no proof asked before a merge it saves nothing, so it is not merged. It would matter again only for the
  skip above. Its design is this file at `4101a7cf`, and the fuller derived key it withdrew is recorded there
  with [the planner's measurements](../../../.orchestrate/evidence/BASELINE-GUARD/WP2-plan/README.md).

## The scheduled exact test (WP7)

Use the fixture's checkpoints as logical minutes. In the configured command's test scope, drive the
dispatcher's yield clock from progress in the first activation capture. Hold at 44 until the test
releases that capture. Keep the clock below yield for the legacy midpoint and both verdict-only cases.
Let the real dispatcher observe receipts and live FIFO tickets. At each handoff observe the new worker's
live request while the collector still holds the result lock, for example at the acknowledgement itself.
A later log message alone cannot prove that order.

After exit 75, wait for the requested flight to be retrying with the checkpoint worker holding
`exact-images-result` and the runner queued behind it. Advance main and cross minute 45 while the
checkpoint stays held. Prove the watchdog boundary by observing actual timed command starts and budgets.
The first command has ended, the retry has no running timer during the wait and gets its full configured
45 minutes only after publication and cleanup release the lock. A forwarding observer at the scheduler's
command launch can record this without changing its decisions. Check pending records and coverage before
release, then let the same worker reach 51. Keep the real four-hour settings check, device lock assertions,
confirmation and legacy bisect. Match observations by flight, revision and worker so a stale event cannot
release a later run.

Use bounded failure guards for hangs only. A missing event or early runner exit must fail with the last
flight, tickets and worker logs. Release barriers and clean up workers on errors. No participant should
race a short independent deadline against the parent, including at checkpoint 44 or ticket acknowledgement.
Keep simulated time local to the fixture so process supervision and lock liveness use real clocks.

## Limits on builders

- Never refresh, regenerate or edit a file under a registered baseline, except under a ruling in the module list
  that names your work package.
- No tolerance, nearest-frame search, retry inside a run or skipped record, for any reason.
- Do not change `scripts/apple_tile_m0.py`, `apple_tile_m1.py` or `apple_tile_m2.py`,
  `scripts/compare_v1_pixels.py`, the byte mode of the Chrome comparator, `scripts/capture_v1_browser.mjs` or
  `examples/v1-game/web/build.sh`. They belong to other modules. WP3 has one exception, by
  [the ruling](../ARCHITECTURE.md#ruling-on-the-wasm-a-chrome-capture-runs): the capture reports the
  instantiated Wasm hash when asked, and is otherwise as it was.
- In the registry, add to the existing baselines only their comparison files, pins and refreshes. Their other
  fields, and which baselines are registered, stay as they are. WP3 changes the five pins and refreshes and
  nothing else there.
- Preserve the coverage answer from `verify` and the item text other modules carry. WP4 updates the
  `exact-images` command and lock handoff in `ORCHESTRATE.md` and registers its quiet batch trigger and
  release procedure. The scheduled exact check still selects every registered image.
- Tests of the guard and any demonstration of a merge run against a scratch repository whose remote is a local
  bare repository, never the real remote.

## Proof and builder handoff

`mac-metal` and `chrome-webgpu`. A `verify --full` run a builder makes holds the `gpu` lock. Scratch goes in
`tmp/baseline-guard/`; selected evidence in `.orchestrate/evidence/BASELINE-GUARD/`. The guard's tests build small Git
repositories of their own, so they run offline and need no GPU. A work package that changes what the verifier
runs, as WP3 does, makes one `verify --full` run on its candidate before it merges, as a planned refresh does,
and keeps that run's record in the evidence folder.
