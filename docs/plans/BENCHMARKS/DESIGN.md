# BENCHMARKS: how long a change takes to become playable, and what a scene costs, measured the same way twice

20 December 2026. [Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics) ·
[the brief](../../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md#measure-speed-and-quality-fairly), whose labels
B1 to B4, U6, I9, I13 and H30 the work packages carry. C12 in [CONTRACTS](../../design/CONTRACTS.md),
[the performance decision](../../design/decisions/PERFORMANCE-PHILOSOPHY-2026-11-06.md) and
[the settings' rule on timings](../../../ORCHESTRATE.md#targets) bind it.

## The request

The owner, in chat on 20 December 2026: "Trying to get that workflow working as FAST as possible so
designers can work with their agents and iterate at incredible speed around concepts and ideas." The vision
and scope document asks to "time first playable, save to first changed frame, checkpoint restore,
comparable capture and simulation throughput. Separate cold and warm runs, edit types, device and scene.
Publish distributions and work repeated, then remove the measured bottleneck and repeat with equivalent
content and correctness. Distinguish recorded playback from live cadence. Establish baselines before
setting targets."

## Purpose and scope

Anyone can say where the wait is between an idea and a playable change, by stage, with its spread, and can
show that a fix made it shorter without changing what the game does. The same method compares a bake that
is off, queued and stuck, physics at rising loads, devices, and in the end Thrum with other engines on the
same task.

**Consumers.** Every module that is told its stage is the largest avoidable wait. The owner, for the
comparisons. `LIGHT-BAKING`, whose worker may run locally only where WP3 here shows it does not slow
iteration.

**What exists.** The dev loop stamps a change from save to promotion (`GAME-SDK` WP45 and WP90). Frame
costs come from the frame timing feed (`CREATOR`, `GAME-SDK` WP85). [`V1-FRAME-COST`](../V1-FRAME-COST/PLAN.md)
holds the valley's frame records. `GATE-TIME` measures the Mac's load beside a run.

**Commissioned.** A new crate, `thrum-bench`, holding the record's format and arithmetic, a driver that
runs the public tool as a game maker would, and this module's folder in the tool.

**Not built:**

- **No budget and no gate.** A figure here is a baseline or a tripwire for a collapse. The questions the
  brief lists (a parameter change within 100 ms, a rule within a second, 1,000 times realtime) are
  questions, and a record answers them with hardware and work named.
- **No quiet-machine sitting.** Runs are taken while builders work and record the load, as the settings
  say.
- **No ranking of engines.** A comparison is restricted to the task tested, with empty cells where a peer
  lacks support.
- **No instrumentation of its own inside another module.** A stage that has no stamp is reported as not
  measured, and the owning module is asked for the stamp.

## Mechanisms

### 1. The record (WP1)

One row for each completed run: what was changed (`parameter`, `material`, `rule`, `shader`, `asset`, or
`none` for a cold start), cold or warm, the device, the scene, a required finite outer `total_ms` between
comparable start and end stamps, evidence of the resulting submitted frame, and a span for each stage. For
an edit the stages are `save`, `seen by the watcher`, `compile`, `cook`, `publish` and `first changed
submission`. Every completed row requires a measured `total_ms`; only an intermediate stage that lacks a
tool or engine stamp on that path may be `not_measured` with a non-empty reason, and an unstamped stage is
never reported as zero. Measured stage spans (with any concurrent overlap merged or split so shared wall
time is counted once) and a named `remainder` partition `total_ms` without double-counting overlap, and no
unmeasured time is spread across other stages. Failed, unconfirmed or `waiting_for_tab` attempts are retained
in a separate failed-attempts list with their error or state, never dropped and never folded into completed
rows. Beside the engine's wait (`total_ms`) the row has two more columns, the model's time and the person's
time, which a scripted run leaves empty.

The loop round an edit has separate rows of its own, each with a required measured `total_ms` and machine
load:

- `experiment`: running a multi-frame turn from a marked tick and rewinding;
- `comparison`: pairing a candidate turn against a pinned baseline;
- `diagnosis`: from saving a faulty edit to receiving a structured diagnostic from the tool (`reload` or
  `check`) that names both the fault's cause and its source location (file and line) while the live session
  remains intact at its prior tick and digest (a refusal without cause and location does not complete a
  diagnosis row);
- `recovery`: starting after diagnosis has reported the cause and location, from saving a valid replacement
  on disk to receiving the verified changed submitted frame on the kept session; and
- `presentation`: producing a playable result ready to inspect on the target (before `PLAY-REVIEW` WP3 and
  WP5 land, a standalone playable [export](../GLOSSARY.md#export) via `thrum export --mac` on `mac-metal`
  and `thrum export --web` on `chrome-webgpu`, verified by its `.thrum-export.json` and bundle).

### 2. Runs that can be compared (WP1 and WP2)

From WP1, repeated runs record the Mac's load beside every row and produce a grouped distribution report
separated by `(cold or warm, edit type, device, scene)` for cold and warm rows and by
`(loop action, device, scene)` for surrounding-loop rows — never pooling cold with warm, across edit types,
across targets or across scenes. Each group reports its median, tail, completed count, which individual
observations (and whether the group) were marked `unjudged` because their recorded load exceeded the
record's stated load limit, and the separate count of failed attempts. On the shared machine, observations
above the load limit keep their measured times and load values and appear as unjudged under load in the
report without failing a baseline run or pausing builders.

From WP2, baseline and candidate runs alternate in order under recorded load, and the report adds worker
count, resident bytes and repeated work, identifying the largest avoidable wait. A candidate is rejected if
it changes an outcome or a digest, omits a frame or lowers quality. A run the load spoiled is marked
unjudged and boundedly retried, and blames nothing.

Three classes of motion are never compared with each other: the built-in panel's presentation, submitted
frames, and a fixed-rate film.

### 3. The driver uses the public tool

The driver exercises only the public `thrum` and `thrum mcp` interfaces as a creator or agent uses them,
measuring each row's outer `total_ms` on one monotonic clock between comparable endpoints on `mac-metal`
and `chrome-webgpu`. Because WP1 measures submitted `picture`s on the Mac's Metal GPU rather than AppKit
window presentation (which Mechanism 2 keeps separate from submitted frames), `mac-metal` sessions start
through `thrum mcp` `start` with `{"target": "offscreen"}` (live `Metal` adapter with `fallback` false, no
AppKit window, no background display lease, no `lease_build` shims and no display-sleeper wait during cold
Cargo builds), while `chrome-webgpu` sessions start through `thrum mcp` `start` with
`{"target": "chrome-webgpu"}` (live headless `BrowserWebGpu` adapter with `fallback` false, never
`waiting_for_tab`):

- **Cold start (`thrum new` to first playable frame):** Each cold run creates a fresh unmodified project
  from the 2D template (`thrum new --template 2d`) in an isolated scratch folder with an empty Cargo target
  directory. The start stamp is taken immediately before `thrum new`; the driver then starts `thrum mcp`,
  calls `start` (`{"target": "offscreen"}` for `mac-metal`, `{"target": "chrome-webgpu"}` for
  `chrome-webgpu`), steps at least one tick, and takes the end stamp when `picture` returns the first
  submitted PNG with a live hardware adapter (`Metal` with `fallback` false on `mac-metal`,
  `BrowserWebGpu` with `fallback` false on `chrome-webgpu`), capture `session` and `submission`, committed
  `tick`, `digest` and non-zero `extent`. Neither `status` alone nor a server waiting for a browser tab
  satisfies first playable.
- **Warm save (completed file save to first changed submission):** On a warm 2D starter scratch project
  prepared once before the baseline submitted `picture` with the five edit surfaces — `parameter` as a
  [content](../GLOSSARY.md#content) `.ron` gameplay-tuning record under `assets/content/` read by a
  [rule](../GLOSSARY.md#rule) (the file-saved counterpart to a live [setting](../GLOSSARY.md#setting)),
  `material` as a data-backed surface-look [content](../GLOSSARY.md#content) `.ron` record under
  `assets/content/` read by a [frame function](../GLOSSARY.md#frame-function) to set sprite tint or
  `ShaderInputs` (before 3D materials enter in WP4), `rule` in `src/rules.rs`, `shader` as a `.wgsl`
  `shade_sprite` hook under `assets/`, and `asset` as a sprite-sheet `.png` under `assets/` — each warm
  observation writes a distinct new edit value to disk (so earlier checked receipts or build artifacts for
  the same content are not reused), takes its start stamp when the file save closes on disk, promotes
  through `thrum mcp` (`reload`, rejecting `waiting_for_tab` and `unconfirmed`), steps one input and tick
  when the edit changes simulation (`rule` and `parameter`), requests `picture`, and takes its end stamp
  when the submitted `picture` arrives. Each completed warm row proves that the submitted frame uses that
  edit: a new `submission` with a PNG hash distinct from the pre-edit frame, plus an advanced drawn
  `assets` generation and manifest for `asset`, a changed committed world state and digest at the stepped
  tick for `rule` and `parameter`, and an unchanged world digest for presentation-only `shader` and
  `material` edits (with zero compiled Rust units on data, shader and asset reloads).
- **Surrounding-loop actions:** On the warm project, each of the five surrounding-loop actions
  (`experiment`, `comparison`, `diagnosis`, `recovery` and `presentation`) is repeated `--runs` times so
  each `(loop action, device, scene)` group reports a multi-sample distribution rather than a single
  observation. For `presentation`, the export cache is warmed once on the scratch project before timing
  `--runs` `thrum export` runs (`--mac` on `mac-metal`, `--web` on `chrome-webgpu`), each after a distinct
  edit, so every sample in the `presentation` group is a comparable warm export.
- **Inner stage spans:** Inner promotion timings (`cook`, `compile` and `check`, `publish` / `handoff`) are
  read strictly from the stamps the public tool and engine report (`step_ms`, `observed_ms`). Because
  `reload` runs the isolated rules check (`check_ms`) and compilation (`compile_ms`) concurrently on two
  threads inside `warm::build`, their raw sum can exceed `step_ms.total_ms`; the record maps `cook_ms` to
  `cook`, maps the concurrent check-and-compile step to `compile` by its single wall-clock envelope
  (`max(check_ms, compile_ms)` bounded by `step_ms.total_ms - cook_ms - handoff_ms`, while retaining both
  raw `check_ms` and `compile_ms` stamps on the row), and maps `handoff_ms` to `publish`. No internal
  sub-step is wrapped in an extra shell stopwatch; promotion metadata/verify overhead, pre-promotion
  save-to-promote time, post-promotion step-and-picture readback time, and any unstamped cold-start
  sub-spans sit in the outer `total_ms`'s named `remainder`, with unstamped intermediate stages marked
  `not_measured` and given their reason.

### 4. Controlled interference (WP3)

For baking, the same burst of edits runs with baking disabled, queued, active, interrupted and stuck, and
with a worker made to compete on purpose, which the detection must find and suspend. The run reports
command response, first playable, save to visible, capture delay, input-to-frame latency, frame tails,
memory, disk and GPU pressure. Any wait on a bake is a failure.

### 5. Peers (WP4 and WP5)

One portable scene, lighting intent, route, capture points, quality setting and device, reproduced in
Thrum and one available peer first, native with native and browser with browser. Then the same task
(the steering correction and one scene edit) given to fresh agents with the same model, effort, context
and budget, recording attempts, first success, regressions and unfinished runs.

## Range and proof

The first range is the 2D starter across repeated cold starts (at least three fresh scratch builds per
target), five distinct warm file saves for each of the five edit types (`parameter`, `material`, `rule`,
`shader`, `asset`), and five observations for each of the five surrounding-loop rows (`experiment`,
`comparison`, `diagnosis`, `recovery`, `presentation`), on `mac-metal` (via `thrum mcp` `start`
`{"target": "offscreen"}`) and `chrome-webgpu`, with a grouped distribution report separated by cold or
warm, edit type, device and scene (and by loop action, device and scene) showing unjudged-under-load
observations. The record's partition
arithmetic, grouping, diagnosis validation and load-limit judgement are proved on synthetic inputs on the
CPU. A device run is a baseline record with no speed threshold: it fails when a required observation, outer
`total_ms`, changed-submission or diagnosis proof, grouped distribution, or intermediate-span reason is
missing. The last work package of each stretch carries a reviewer's question, and no timing figure is a
gate.

## Interfaces

**Provided.**

| Interface | To | What it is |
|---|---|---|
| **Benchmark records** | Every module, the owner | Mechanisms 1 and 2, and the report |
| **The largest avoidable wait** | The owning module's planner | A stage, its share and a bounded change to try, from WP2 |

**Used.** `GAME-SDK`'s tool, dev loop stamps and command table. `PLAY-REVIEW`'s takes and `PLAYTEST`'s
trials from WP2. `T2-CAPTURE`'s time records. `GATE-TIME`'s load measure. This module's files in the tool
are `tools/thrum-cli/src/bench/`. No contract's text changes.

## Risks

- **An intermediate stage the tool does not stamp.** Outer start-to-playable and save-to-changed-submission
  totals are always measured; an unstamped intermediate stage shows as not measured with a reason inside
  the remainder, and adding the internal stamp is the owning module's.
- **Load hides a regression or invents one.** Alternating runs and the recorded load are the defence, and
  an unjudged run is repeated.
- **A comparison with a peer is unfair by setup.** Versions, source assets, compromises and manual steps
  are part of the record.

## Proof and builder handoff

Register the crate in `.config/architecture.toml`. Records are evidence in the working folder, never
tracked. Write each landing's ledger line by [the five rules](../../design/MATURITY.md#what-a-landing-writes).

## Open questions

None for the owner. Publishing any comparison with another engine is the owner's.
