# Orchestrate project settings: Thrum

Work runs from [the roadmap](docs/plans/ROADMAP.md) by [AGENTS.md](AGENTS.md)'s rules, and the orchestrate loop is not running.
This file keeps its settings for the day the owner starts it again, and it still defines the targets, the proof rules and the
test tiers that the checks use.

- **Purpose:** [the vision document](docs/plans/VISION.md); priorities in [the roadmap](docs/plans/ROADMAP.md).
- **Quality bar:** shipped high-end game quality named per work package (e.g., sea and wakes as in *Sea of Thieves*,
  skies as in *Red Dead Redemption 2*), smooth at the display's full refresh. Judged in motion in the running game
  against an inspection list, never against target images or a physical reference. See
  [What is proved, and how hard](#what-is-proved-and-how-hard).
- **Plans:** docs/plans
- **Evidence:** .orchestrate/evidence
- **Graded examples:** docs/design/GRADED-EXAMPLES.md
- **Test command:** THRUM_MERGE_VERIFY=1 ./dev check  *(CI is manual-only; docs-only work may run `./dev check-docs` while building)*
- **Merge:** push
- **Branch:** main
- **Remote:** origin
- **Builders:** ten builders
- **Codex model:** gpt-6.3-astra low
- **Claude model:** claude-opus-5-6
- **Default host:** antigravity
- **Claude reviewer:** high
- **Codex sandbox:** danger-full-access
- **Writable roots:** ~/.cargo
- **Build output:** .git/orchestrate/build-output

## Starting from a clean clone

Run `./dev help` for commands and `./dev check` to build and test. Builders work on `build/<module>` worktrees and
push `HEAD:main`.

- **Where files live:** evidence (run records, reviews, captures) stays uncommitted in `.orchestrate/evidence/<MODULE>/`;
  large scratch goes in `tmp/<task>/` ([storage rules](docs/ASSET-LIFECYCLE.md)); test data read by checks lives in
  `tests/fixtures/<module>/` or beside crate tests; copied-file provenance records live in `docs/provenance/<MODULE>.md`.
  Merges refuse new or changed files under `docs/evidence/`.

## Targets

| Target | What it is | Run | Capture | Edge conditions |
|---|---|---|---|---|
| mac-metal | This M3 Max, 120 Hz ProMotion, Metal | `scripts/run_v1_showcase.py`, `./dev` scenarios | [T2 engine capture](docs/plans/T2-CAPTURE/DESIGN.md): `still`, `fixed`, or `realtime`; active-panel rows separate | Low sun, storm, distance, fast camera, full refresh |
| chrome-webgpu | Chrome, portable WebGPU recipe | the browser showcase | [T2 engine capture](docs/plans/T2-CAPTURE/DESIGN.md): `fixed` or `realtime`; DOM/browser chrome separate | Same scenarios as mac-metal |
| ios-sim | iPhone 18 Pro simulator (function only, never speed) | the iOS route | [T2 engine capture](docs/plans/T2-CAPTURE/DESIGN.md) + `simctl` for UI/lifecycle | Rotation, background and foreground |

Target and proof rules:
- **Maturity ledger:** `device` states use these targets plus `linux-host`. Update a row only by
  [the five rules](docs/design/MATURITY.md#what-a-landing-writes). Label Mac stand-ins for iPhone `proxy:iphone`; no
  physical iPhone is available, so never wait for one.
- **Engine capture:** visual claims about submitted output or elapsed-time motion use T2 engine capture (`still`,
  `fixed`, or `realtime` on Mac; `fixed` or `realtime` in Chrome) and need no OS Screen Recording grant. Never treat
  engine pixels or movie PTS as display swaps or photons.
- **Attended runs:** built-in-panel cadence (capture OFF, capture-ON cost separate) and OS-window captures require an
  unlocked active panel. Check console state before taking a lock; if unavailable, end `BLOCKED needs_access`. Run
  quiet-panel measurements via `python3 scripts/panel_sitting.py --record <evidence folder> -- <command>`, never bare
  `lock quiet`.
- **Prove once, verify on main:** prove a work package on its branch once, merge, and rerun only what failed after a
  rebase; take one visual capture pass after the last merge. Exact images are checked on `main` by `exact-images`;
  item checks must never call `main-check`.
- **Locks and capacity:** take one lock (for the device loaded most) around the part that needs it; never nest locks or
  run `merge` inside one. Reserve `gpu.alone` for runs needing the whole GPU. `gpu-tests` and `long-tests` take their
  own `gpu` slots (`THRUM_GPU_SLOT=take`) only while running device cases; missing a slot exits `75`.
- **Timing is a tripwire:** take timings under normal builder load and fail only on collapse or missing data. Never
  pause builders or end `BLOCKED` for a quiet timing unless a module's design explicitly names an attended smoothness
  sitting.
- **Done items are historical records:** never edit a Done item's check text (doing so un-Dones the package). Later
  work may rename or delete paths named only by Done items, as long as open items, registered exact baselines, and
  `./dev check` stay intact.

## What is proved, and how hard

Thrum is a game engine: aim for the most plausible result as fast as possible, not physical accuracy for its own sake.

- **Visual work passes on whole look and speed.** Every visual review judges the feature in motion as a player first:
  *would this pass as the same feature in a shipped high-end game?* A "no" is a Must Fix naming what reads wrong, asked
  again in every fix round. Speed is a tripwire record; do not invent budgets.
- **Physical / `f64` references are diagnostics, not gates.** Use them to diagnose flaws. Never assert a shader or GPU
  output within a bound of a physical reference; builders may tune by eye where an inspection fails and note what
  changed.
- **Exact image baselines guard against unintended changes.** Deliberate shader changes refresh their baselines in the
  same landing ([refresh procedure](CONTRIBUTING.md#exact-image-baselines-and-the-reference-guard)).
- **Keep strict correctness proofs where silent failure is costly:** networking and transport, simulation determinism,
  asset/cooked formats, module contracts (frame outputs, single state ownership, lifecycle/device-loss recovery, zero
  cost when disabled, CPU/GPU query agreement), and exact regression guards (e.g., culled vs. unculled equality).
- **Match proof to risk.** Full inspection for new rendering work; targeted review plus the whole-look check for fix
  rounds. Never write an evidence item that costs more than the fault it would catch.
- **Planner item rules:** name observable behaviour rather than file paths; make absence checks verify their target
  exists first; never ask for tracked files under `docs/evidence/`; end every check item with `Guard:` (stays in
  `./dev check`) or `Record:` (one-time proof, cleaned up by the module's final WP); justify any new GPU or main-tier
  test by what CPU tests on a small world cannot show. Reviewers rerun only touched tests and question any new test
  over ~1 second.

## Test tiers

Tests run in the cheapest tier that catches their fault before it becomes costly. See [CONTRIBUTING.md](CONTRIBUTING.md#tests-and-the-check)
for command mechanics, selection rules, pass/failure records, and build caches.

| Tier | When | What runs | Risk accepted | Attribution |
|---|---|---|---|---|
| **Merge** | Before every merge (`./dev check`) | Exact-reference pins, repo guards, docs, rustfmt, Clippy (workspace/Wasm/features), Windows type-check (on macOS when compiling Rust), selected CPU script suites, and fast CPU tests + doc tests + extra feature-line CPU cases of changed packages and declared readers. Opens no GPU device. | Downstream CPU regressions (including dependants' doc/feature tests), unlisted feature combos, slow integration faults, and GPU/driver faults can reach `main`. | Failing merge names the branch; `workspace-tests` (4h) and `gpu-tests` (1h) catch omitted cases on `main`. |
| **Main** | Scheduled after merges | Hourly `gpu-tests` (device suite, ~2h detection budget); 4-hourly `workspace-tests` (full CPU workspace, dependants' doc/feature tests, refusal controls, all CPU script suites); 4-hourly `long-tests`, `exact-images`, and `cross-target` (Linux/Windows type-checks, iOS & shipped-Mac Clippy). Runs diff against nearest passing ancestor unless a failure record is active. | Up to ~2h for GPU regressions and ~4.5h for downstream CPU, iOS, or shipped-Mac feature breaks to be detected on `main`. | Record failure, retry to confirm (retracing only failed cases), bisect from last passing ancestor, and route or revert the culprit commit. |
| **Work package & release** | Before Ready for Review; at release | Builders run touched-crate GPU tests (`./dev gpu-tests --changed` or `-p <pkg>`), plus `./dev gpu-tests --short` for shared render/GPU crates, and retain required captures/records. Releases run the full workspace check and all scheduled checks on one revision. | Local sample may miss a downstream GPU consumer until scheduled `gpu-tests`. | Keep case names, revision, duration, and verdict with the work package. |

- **Main-branch verdicts:** `./dev gpu-tests`, `./dev long-tests` feature lines, and `./dev check-all` exit `0` (pass),
  `1` (fail), or `75` (unjudged: unavailable hardware or a timed-out case that times out again on isolated retry while
  the Mac is busy). Unjudged runs never blame a commit and stay due.
- **How to write tests:**
  - **Smallest world:** test on the smallest grid, scene, or tick count where every assertion can still fail.
  - **CPU by default:** test all CPU-decidable logic without a GPU; use GPU tests only for what requires a device, at
    the smallest target and fewest frames.
  - **Fast (≤ 10 s) or `long:`:** keep merge tests ≤ 10 s alone. Move genuinely slow proofs to `#[ignore = "long: ..."]`
    and `.config/long-tests.txt` (requires a plan item; tests held for failure must name an open fix package via
    `owner=<MODULE>:WP<n>`). Never keep a shortened comfort copy in merge.
  - **One integration binary per package (`it`):** add new integration tests as modules of `tests/it.rs`. Each test runs
    isolated in its own process; declare device exclusivity or thread pools in `.config/nextest.toml`.
  - **Diagnostics run in no tier:** run physical/`f64` references by hand when diagnosing output.

<a id="what-keeps-the-merge-tier-fast"></a>

**What keeps the merge tier fast (enforced ratchets):**
- **GPU test count only falls:** distinct workspace device cases cannot exceed the recorded ceiling.
- **10 s per-test stop:** timed-out tests get one isolated retry (on Mac: 30 s wall, ≤ 10 s CPU time per declared thread).
- **Single-threaded Rayon:** `./dev check` runs with `RAYON_NUM_THREADS=1`; multi-thread tests must build their own pool
  and declare weight in `.config/nextest.toml`.
- **Shrink-only lists:** the timeout-exempt list, `.config/long-tests.txt` count (unless a plan item bumps its version),
  and `.config/unplanned-test-binaries.txt` can only shrink.

## Rules

- **Exclusive resources:** simulator (the one booted iPhone simulator; an `ios-sim` check takes it), exact-images-result (the scheduled verifier’s FIFO handoff)
- **Shared resources:** gpu: 3, chrome: 3
- **Lock hold limit:** 30 minutes
- **Main-branch check exact-images:** `git cat-file blob 11dd85ded9eb26b0d98369cbde8e7dc9c35724ae | python3 -c 'import sys; source=sys.stdin.buffer.read(); scope={"__name__":"pinned_dispatch"}; exec(compile(source,"exact-images dispatcher","exec"),scope) if source else sys.exit(75); sys.exit(scope.get("main")(source))'`; every 4h; lock exact-images-result; timeout 45m
- **Quiet-batch check native-motion:** `python3 scripts/native_motion_schedule.py due`; daily in the lead’s quiet batch
- **Main-branch check long-tests:** `grep -q THRUM_GPU_SLOT tools/xtask/src/gpu_slot.rs 2>/dev/null || { echo "long-tests takes no GPU slot of its own at $(git rev-parse --short HEAD); unjudged" >&2; exit 75; }; THRUM_GPU_SLOT=take THRUM_GPU_SLOT_WAIT_SECS=3600 ./dev long-tests`; every 4h; timeout 210m
- **Main-branch check cross-target:** `bash scripts/check_cross_target.sh`; every 4h; timeout 15m
- **Main-branch check gpu-tests:** `grep -q '"gpu-tests"' tools/xtask/src/main.rs || { echo "gpu-tests command absent at $(git rev-parse --short HEAD); unjudged" >&2; exit 75; }; if grep -q THRUM_GPU_SLOT tools/xtask/src/gpu_slot.rs 2>/dev/null; then THRUM_GPU_SLOT=take THRUM_GPU_SLOT_WAIT_SECS=900 ./dev gpu-tests --workspace; else python3 "$ORCHESTRATE_SCRIPT" lock gpu -- ./dev gpu-tests --workspace; fi`; every 1h; timeout 45m
- **Main-branch check workspace-tests:** `./dev check-all`; every 4h; timeout 60m
- **Human decides:** changing the vision; spending; publishing, licensing, or deploying; irreversible actions. The lead decides priorities, release scope and order within the vision.
- **Licences and paths not to touch:** no GPL or share-alike code or data (restrictive-licence code may inform ideas
  only); never modify Broadsides (ported module by module under [the port decision](docs/design/decisions/SEA-AND-CLOUD-PORT.md));
  preserve the owner's uncommitted files.
- **Antigravity permissions:** skip-permissions
- **Claude permissions:** bypassPermissions
- **Pre-queue check:** cargo fmt --all --check && (git diff --quiet origin/main...HEAD -- crates/thrum/src crates/thrum-render/src crates/thrum-app/src || CARGO_BUILD_JOBS=4 CARGO_INCREMENTAL=0 ./dev check-web)

## Native motion qualification

The lead runs `python3 scripts/native_motion_schedule.py due` daily on `main`. It claims the shared quiet window (deferring
if occupied) and runs both realtime matrices under the exclusive GPU reservation, holding scheduler locks through verdict
publication. For checks-only builder starts while a quiet batch may hold the Mac, use
`python3 scripts/native_motion_schedule.py checks --module MODULE --worktree WORKTREE`.

For a release revision, run `python3 scripts/native_motion_schedule.py release-run --revision "$REVISION"` in the quiet
batch, qualify exact images on that revision (passing `--exact-record` if away from the scheduled tip), and verify both
with `python3 scripts/native_motion_schedule.py release-check --revision "$REVISION"`.

## Project guidance

- [thrum-engineering](.agents/skills/thrum-engineering/SKILL.md) holds the engine rules for planning, building, and reviewing.
- [ARCHITECTURE-BRIEF.md](docs/design/ARCHITECTURE-BRIEF.md) maps engine responsibilities; [CONTRACTS.md](docs/design/CONTRACTS.md)
  owns shared invariants; [maturity.json](docs/design/maturity.json) tracks capability status under
  [the five rules](docs/design/MATURITY.md#what-a-landing-writes).
- **Fresh-reader items:** when an item requires an agent that has read only named public docs (e.g., `CREATOR` WP3.1),
  the lead commissions a separate new session (never the builder or reviewer, which load engineering guidance).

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

Codex handles plans and reviews for visual-battery (`--label visual-battery`) and `PUDDLES` once Antigravity is out;
the visual-battery Codex session builds those features itself.
