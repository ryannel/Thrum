# Orchestrate project settings: Thrum

Work runs from [the roadmap](docs/plans/ROADMAP.md) by [AGENTS.md](AGENTS.md)'s rules, and the orchestrate loop is not running.
This file keeps its settings for the day the owner starts it again. It also names the targets and says what is proved,
and how hard.

- **Purpose:** [the vision document](docs/plans/VISION.md); priorities in [the roadmap](docs/plans/ROADMAP.md).
- **Quality bar:** shipped high-end game quality named per work package (e.g., sea and wakes as in *Sea of Thieves*,
  skies as in *Red Dead Redemption 2*), smooth at the display's full refresh. Judged in motion in the running game
  against an inspection list, never against target images or a physical reference. See
  [What is proved, and how hard](#what-is-proved-and-how-hard).
- **Plans:** docs/plans
- **Evidence:** .orchestrate/evidence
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

## Targets

| Target | What it is | Run | Capture | Edge conditions |
|---|---|---|---|---|
| mac-metal | This M3 Max, 120 Hz ProMotion, Metal | `scripts/run_v1_showcase.py`, `./dev` scenarios | [T2 engine capture](docs/plans/T2-CAPTURE/DESIGN.md): `still`, `fixed`, or `realtime`; active-panel rows separate | Low sun, storm, distance, fast camera, full refresh |
| chrome-webgpu | Chrome, portable WebGPU recipe | the browser showcase | [T2 engine capture](docs/plans/T2-CAPTURE/DESIGN.md): `fixed` or `realtime`; DOM/browser chrome separate | Same scenarios as mac-metal |
| ios-sim | iPhone 18 Pro simulator (function only, never speed) | the iOS route | [T2 engine capture](docs/plans/T2-CAPTURE/DESIGN.md) + `simctl` for UI/lifecycle | Rotation, background and foreground |

- Name a target in the [maturity ledger](docs/design/MATURITY.md) by these words, plus `linux-host`. Label a Mac stand-in for
  the iPhone `proxy:iphone`. There is no physical iPhone.
- A claim about submitted output or motion uses T2 engine capture, which needs no screen recording. Engine pixels are
  not display swaps. Built-in-panel cadence and OS-window captures need the panel, under
  `python3 scripts/panel_sitting.py --record <folder> -- <command>`.
- Take a lock only around the part that needs the device, and never nest one: `python3 scripts/device_lock.py gpu -- <command>`.
  The `./dev` commands take their own.
- A timing taken while others work is a tripwire: write the load beside it, and fail only on collapse or missing data.

## What is proved, and how hard

Thrum aims for the most plausible result as fast as possible, not physical accuracy for its own sake.

- **Visual work passes on the whole look and on speed.** Watch it in motion as a player first: would this pass as the same
  feature in a shipped high-end game? A "no" names what reads wrong, and is asked again after each fix.
- **Physical and `f64` references diagnose; they never gate.** No test holds a shader within a bound of one. Tune by eye
  where the look fails, and say what changed.
- **Exact images catch unintended changes.** A deliberate shader change refreshes them in the same landing
  ([how](CONTRIBUTING.md#exact-image-baselines-and-the-reference-guard)).
- **Prove strictly where a silent failure is costly:** networking, simulation determinism, cooked formats, module
  contracts, and regressions such as culled against unculled output.
- **Match proof to risk.** No proof costs more than the fault it would catch.

<a id="what-keeps-the-merge-tier-fast"></a>

## Test tiers

`./dev check` runs before a push and opens no GPU. `./dev slow` runs the rest on demand. The loop's lines below run the same
tiers on a schedule. A change that `./dev check` cannot see, such as a driver fault, reaches `main` until one of them runs.
[How a change is checked](docs/plans/GATE-TIME/DESIGN.md) has the ten-second limit, the three answers and the rules that
keep tests quick.

- **Exclusive resources:** simulator (the one booted iPhone simulator; an `ios-sim` check takes it)
- **Shared resources:** gpu: 3, chrome: 3
- **Lock hold limit:** 30 minutes
- **Main-branch check exact-images:** `python3 scripts/exact_baselines.py verify --full`; every 4h; timeout 60m
- **Main-branch check long-tests:** `grep -q THRUM_GPU_SLOT tools/xtask/src/gpu_slot.rs 2>/dev/null || { echo "long-tests takes no GPU slot of its own at $(git rev-parse --short HEAD); unjudged" >&2; exit 75; }; THRUM_GPU_SLOT=take THRUM_GPU_SLOT_WAIT_SECS=3600 ./dev long-tests`; every 4h; timeout 210m
- **Main-branch check cross-target:** `bash scripts/check_cross_target.sh`; every 4h; timeout 15m
- **Main-branch check gpu-tests:** `THRUM_GPU_SLOT=take THRUM_GPU_SLOT_WAIT_SECS=900 ./dev gpu-tests --workspace`; every 1h; timeout 45m
- **Main-branch check workspace-tests:** `./dev check-all`; every 4h; timeout 60m
- **Human decides:** changing the vision; spending; publishing, licensing, or deploying; irreversible actions. The lead decides priorities, release scope and order within the vision.
- **Licences and paths not to touch:** no GPL or share-alike code or data; never modify Broadsides
  ([the port decision](docs/design/decisions/SEA-AND-CLOUD-PORT.md)); preserve the owner's uncommitted files.
- **Antigravity permissions:** skip-permissions
- **Claude permissions:** bypassPermissions
- **Pre-queue check:** cargo fmt --all --check && (git diff --quiet origin/main...HEAD -- crates/thrum/src crates/thrum-render/src crates/thrum-app/src || CARGO_BUILD_JOBS=4 CARGO_INCREMENTAL=0 ./dev check-web)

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
