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
- **One quiet-machine sitting.** [WP10](#7-the-release-scenes-on-a-quiet-mac-wp10) measures the first release's scenes with
  nobody else working. Every other run is taken while builders work and records the load, as the settings say.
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

From WP2, the record and report extend to three more workloads, resource and repeated-work columns,
alternating baseline-versus-candidate comparisons and naming the largest avoidable wait:

- **Checkpoint restore, comparable capture and simulation throughput:**
  - *Checkpoint restore (`restore`):* `session_rewind` (marking tick 12 in a started solo MCP session
    on `PLAYTEST`'s course game, stepping forward, rewinding to the mark and verifying the restored
    committed tick, world digest and submitted `picture`) and `take_restore` (in a fresh session,
    resolving a `PLAY-REVIEW` marker or retained take for tick 12 of the course and restoring from the
    retained start to its verified matching committed tick, world digest and submitted `picture`),
    kept in separate groups so in-memory rewind is never pooled with cross-session take restore.
  - *Comparable capture (`capture`) and measurement classes:* Every capture or motion row carries an
    explicit `measurement_class` (`submitted_frames`, `fixed_playback`, `realtime_submitted`,
    `realtime_browser_callbacks` or `panel_presentation`), and `thrum-bench` refuses to pool or
    compare rows of different classes. On the course turn, WP2 measures three separate groups:
    `comparison_pair` (`submitted_frames`, producing matched before-and-after comparison stills at
    tick 12 across two steering settings via `experiment` `pairs: true` and `PLAY-REVIEW` WP3's
    matched-still comparison, verifying paired camera identity, preserved baseline hash and distinct
    candidate submission while refusing or marking unpaired camera views), `fixed_playback`
    (`fixed_playback`, the deterministic one-frame-per-tick sequence over the turn with zero omitted
    ticks, as `PLAY-REVIEW` WP3 labels fixed playback), and `realtime_capture` (`realtime_submitted`
    on offscreen `mac-metal`, `realtime_browser_callbacks` on `chrome-webgpu`, an elapsed-time
    running sequence recording submitted frames, omitted opportunities and host-time span separately
    from `fixed_playback` and never claiming built-in-panel `panel_presentation` cadence).
  - *Simulation throughput (`simulation_throughput`):* Headless `PLAYTEST` WP1 trials on
    `examples/helm-course` across repeated batches at `workers = 1` (`throughput_scope:
    single_worker`) and at multiple workers (`workers >= 4`, `throughput_scope: aggregate`, reported
    beside per-worker throughput), naming hardware, measured machine load, work per tick (scene,
    entity/body count, fixed tick `dt`, seed count and completed ticks excluding any failed worker),
    batch count, `workers`, `resident_bytes` and `repeated_work`, and reporting `ticks_per_second`
    and `realtime_multiple` (`simulated_world_seconds / elapsed_wall_seconds`) with median and tail
    while verifying identical per-seed digests across worker counts.
- **Resources, repeated work, alternating pairs and the largest avoidable wait:** Every row and group
  from WP2 records `workers`, `resident_bytes` (observed process RSS in bytes, kept apart from
  logical content bytes under C05 and C12) and structured `repeated_work` observed from public stamps
  and process outputs (such as recompiled units or lint runs, recooked unchanged assets, ticks
  re-stepped from tick 0 versus restored from a mark, or fresh worker spawns versus reused workers).
  Baseline and candidate runs execute in strictly alternating pair order (`A, B, A, B, ...`) under
  recorded load on the same target, scene, workload and `measurement_class` (refusing non-interleaved
  block runs or mismatched classes). A candidate is rejected by name if it changes any simulation
  outcome or committed world/trial digest (`outcome_mismatch` or `digest_mismatch`), omits a
  requested frame (`omitted_frames`), pairs mismatched camera views (`unpaired_view`), or lowers
  quality (`quality_lowered`: smaller render extent, `fallback: true` adapter or reduced quality
  setting). When load on either arm exceeds the stated load limit, that pair is marked `unjudged`
  with its measured times and loads retained and retried up to a stated finite retry cap, blaming
  nothing if the machine stays busy. From the measured stage spans and `repeated_work` across the
  edit, restore, capture and simulation records, `thrum-bench` identifies the largest avoidable wait
  with its stage, workload, median and tail ms, share of `total_ms`, `repeated_work`, owning module
  and a bounded change proposal that preserves outcomes, digests, frames and quality.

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
  value edit inside an existing prepared file (such as `src/rules.rs` or an existing `.ron` record) while
  no `reload` is running so `src/art.rs` stays current and the Cargo target directory lock is uncontested,
  making every sample in the `presentation` group a comparable warm export.
- **Course staging in WP2:** When WP2 runs takes, markers, restores, captures and alternating
  workflow trials on `PLAYTEST`'s course (`examples/helm-course`), the driver operates on an isolated
  scratch copy pinned to this checkout's revision so builds, retained takes and negative equivalence
  controls leave the repository working tree clean.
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

Before any automatic local bake scheduling is considered (decision 98) or agent bake commands are
added in `LIGHT-BAKING` WP6, WP3 runs identical foreground launches and bursts on `mac-metal`
(`offscreen`) and `chrome-webgpu` across six controlled bake states — `disabled`, `queued`,
`active`, `interrupted`, `stuck` and `competing` — alternating each state with `disabled`
(`disabled`, `<state>`, `disabled`, `<state>`, ...) under recorded machine load:

- **Out-of-process baker isolation:** Foreground project creation, reloads, active play and captures
  run strictly through public `thrum` and `thrum mcp` (which emit no bake signals and do no bake work
  before `LIGHT-BAKING` WP6). Every workspace package keeps zero Cargo dependencies (normal, build
  or dev) onto `thrum-lightbake`, preserving `.config/architecture.toml` and `LIGHT-BAKING` WP1.3's
  reverse-dependency guard, and `crates/thrum-lightbake` is left unmodified. To exercise
  `LIGHT-BAKING` WP1's out-of-process job service and stand-in worker (`crates/thrum-lightbake`,
  which does no light transport yet; real transport enters in WP7), the driver invokes whatever CLI
  `crates/thrum-lightbake` or `scripts/bake_isolation.py` exposes, or compiles a small
  out-of-workspace helper binary in `tmp/` (cleaned up at closeout so the repository tree stays
  clean):
  - in `queued`, a pending job sits in `LIGHT-BAKING` WP1's 1-running/1-pending queue behind one
    held running slot;
  - in `active`, a low-priority controlled worker executes bounded scratch chunks in a separate bake
    store when the foreground is idle and pauses at chunk boundaries when the benchmark driver
    non-blockingly asserts foreground activity around its `thrum` / `thrum mcp` actions (`input`,
    `save`, `compile`, `cook`, `simulation`, `capture` or observed resource pressure, never waiting
    for the worker to reach a chunk boundary so `wait_on_bake_ms` stays zero) — using
    `thrum-lightbake`'s foreground-signal hook if already present, or `BENCHMARKS`'s own controlled
    chunked stand-in worker before `LIGHT-BAKING` WP3.4 and WP6 land (real lightmap-worker yielding
    and tool-integrated bakes are proved in `LIGHT-BAKING` WP3.4, `LIGHT-BAKING` WP6 and
    `BENCHMARKS` WP7);
  - in `interrupted`, active jobs in `LIGHT-BAKING` WP1's job service are superseded by newer
    revisions and cancelled mid-burst while an idle or running controlled bake is interrupted by
    active play and rapid agent saves;
  - in `stuck`, `LIGHT-BAKING` WP1's running worker process is frozen by `SIGSTOP` before and
    throughout the launch or burst so it holds forever whatever it holds; and
  - in `competing`, `BENCHMARKS`'s harness runs a deliberately non-yielding competing worker that
    ignores foreground activity and applies sustained CPU/disk/memory contention so detection and
    automatic suspension are tested without modifying `crates/thrum-lightbake`.
- **Nine measured foreground and pressure metrics across cold-launch pairs and warm bursts:** Device
  runs separate empty-cache cold-launch pairs from warm bursts so warm bursts do not rebuild from an
  empty Cargo target directory on every sample. Each empty-cache cold-launch observation (`--cold-pairs
  2`: two cold pairs total per target, one `disabled` versus `active` pair and one `disabled` versus
  `stuck` pair, i.e. four empty-cache builds before any bounded load retry) records
  `first_playable_ms` (cold launch in a fresh scratch folder with an empty Cargo target directory and
  empty cook store to the first verified submitted `picture`) alongside `memory_bytes`, `disk_bytes`,
  `wait_on_bake_ms` and the Mac's measured load. Each warm-burst observation (`--pairs 3` per
  non-disabled state) records the eight warm foreground and pressure metrics alongside
  `wait_on_bake_ms` and measured load: `command_response_ms` (foreground tool/MCP status
  round-trips), `save_to_visible_ms` (rapid distinct warm file saves to verified changed submitted
  `picture`s), `capture_delay_ms` (request-to-receipt latency of verified submitted `picture`s),
  `input_to_frame_ms` (admitting a control `input` and stepping to the first submitted `picture`
  showing the committed response), `frame_tail_ms` with `missed_frames` (median and tail submission
  intervals and omitted frames across an active-play burst), `memory_bytes` (foreground and baker
  resident bytes plus memory-pressure state), `disk_bytes` (foreground cook/target writes and bake
  scratch usage against its allowance), and `gpu_pressure` (`frame_costs` GPU span or submission
  delay plus confirmation that the CPU baker opens zero GPU queues). Together, the cold-launch and
  warm-burst observations validate all nine metrics across the interference record.
- **Zero-wait failure, automatic suspension and conservative eligibility:** Any positive
  `wait_on_bake_ms` (a foreground join, shared lock wait, pipe read or bounded poll on a bake job) or
  any incomplete foreground action while a job is `queued`, `active`, `interrupted` or `stuck` fails
  immediately. When the contention monitor observes sustained competing pressure or a reproducible
  foreground latency or frame-tail regression beyond baseline variation on judged pairs (as in
  `competing`), it automatically suspends the competing worker so the foreground burst completes
  intact, records the suspension reason and marks that path ineligible
  (`local_auto_bake_eligible: false`). Load-spoiled pairs are marked `unjudged` and boundedly
  retried; where judged pairs cannot establish isolation (or show a reproducible regression), the
  report defaults conservatively to `local_auto_bake_eligible: false` ("prefer no local bake"), and
  never enables local automatic baking by itself (decision 98).

### 5. Peers (WP4 and WP5)

One portable scene, lighting intent, route, capture points, quality setting and device, reproduced in
Thrum and one available peer first, native with native and browser with browser. Then the same task
(the steering correction and one scene edit) given to fresh agents with the same model, effort, context
and budget, recording attempts, first success, regressions and unfinished runs.

### 6. Two versions in turns (WP9)

Added 22 December 2026 from the [22 December review](../NORTH-STAR.md#where-the-additions-come-from), item 19. Two separate runs of one build differ by 5 to 7 ms on the river walk on a
working Mac, which is more than most of the fixes in the first release are worth. When two versions take turns, both meet the
same load.

- **Two programs.** Each version is a program of its own, prepared once and kept ready. The driver passes the turn between them by a small
  documented exchange on standard input and output: prepare, draw frame N, finished, stop. Two builds are two programs. One
  build with two settings is the same program launched twice, so there is no second way to run a comparison.
- **Turns.** Both draw the same frame number at the same pose and size, first one leading and then the other. The GPU finishes one
  before the next starts. Pairs are spread over several launches of the two programs, because the lab's two copies of one build
  differed by +0.2 ms at dawn in one launch and by -0.6 ms in another.
- **The figure.** The gap is the median of the paired differences in whole-frame GPU time, with the 95% confidence interval of that
  median. The interval comes from resampling runs of neighbouring pairs, because load comes in stretches. The spread of the single
  differences is not used: at dawn it was up to 6 ms wide while the median was known to within about 1 ms.
- **What it can resolve.** Every run also times the first version against a second copy of itself, in launches mixed among the
  others. What the run can resolve is the end of that comparison's interval that lies further from zero, so it covers both the noise
  and any lean between two copies.
- **The answer.** Faster or slower, when the whole interval lies beyond what the run can resolve. Everything else is "cannot tell", and
  gives what the run could resolve. Applied to the lab's tables, this rule finds the dawn gains in both orders and gives "cannot
  tell" for the crossing in both orders, as the lab concluded.
- **How long it runs.** It takes pairs until it can resolve half a millisecond, or until its time runs out, and says which. It
  decides this from the self-comparison alone and never from the answer, so it can't stop on a lucky lead. The release's fixes
  are worth about 0.3 to 3 ms each, so a gain near the bottom of that range may stay undecided.
- **What a report holds.** The answer, the gap with its interval, and what the run could resolve. For each version, its build, its settings, its
  own median GPU and processor time and its draw calls. Then the frames counted, the load, and the memory of both programs. Versions that drew a
  different number of frames, or a frame at another pose or size, are refused by name. Draw calls are reported and never
  refused, because fewer draws is often the change being timed.
- **The walks it brings.** The table lists what the first speed fixes time. Each is chosen by name, with the recipe and the Sun's hour as launch
  choices. The default is 2560 × 1440 output drawn at 50% on each axis, as in the lab. The code sits in files of its own in the two examples.

| Walk | Program | Route |
|---|---|---|
| Forest walk | `v1-game` | The walk of `VEGETATION` WP20 (`examples/v1-game/src/vegetation/walk.rs`), 25 seconds along the bank |
| Valley route | `v1-game` | `examples/v1-game/routes/moving-v1.json` |
| Exit route | `v1-game` | `examples/v1-game/routes/exit-flythrough.json` |
| River walk | `examples/water` | The 191 poses of the bend in `scripts/valley_cost.py` |

- **What it doesn't say.** Its memory figures aren't a game's, and it says nothing about how steadily
  frames reach a display. Chrome isn't timed this way, because a page can't wait for its GPU without changing the result.
  Chrome is measured by completed frames, as WP10 does.
- **Rejected:** more repeats of separate runs. The review's own pairs show that load drifts between runs by more than
  the effect. A quiet machine for each comparison would stop every other builder many times a day. Two versions held in one
  program, as the lab did, can't compare two builds, which is what every waiting module needs.

The lab showed this method inside one program. Nobody has yet shown it across two, so WP9.2 proves that on the GPU before
any module relies on it. A game outside this repository first follows the exchange in WP10.

It is a tool and not a gate: no result fails another module's check. `PLAY-REVIEW`'s
[paired comparison](../GLOSSARY.md#paired-comparison) is about pictures and is a different thing. This is
[paired timing](../GLOSSARY.md#paired-timing).

### 7. The release scenes on a quiet Mac (WP10)

The first release promises a steady 60 frames a second and never below 30, on this Mac and in Chrome. The last figures for
River Bend, about 10 to 16, are from a busy machine and an older engine. WP10 is the sitting this design names for
`"alone": true`. It measures and ranks. The fixes are work packages of the modules that own the costs, in the kept places of
[the north star](../NORTH-STAR.md).

**The release engine** here is one revision of `main` that holds `CULLING` WP6 and `COOKED-DRAW` WP14. All three scenes are measured on
it, and a record from an older engine is refused.

**River Bend is measured from a scratch copy.** The valley project is pinned to a mid-December engine, and its measuring program runs
one scene with no exchange. WP10 copies that program and its built world into `tmp/`, builds the copy on the release engine, and adds the
exchange and a switch for each of six parts: clouds, water, air and mist, plants, shadows and the camera's effects. The project's
template already takes the engine from a local checkout. Nothing in the valley project changes, and WP10 waits for no work there.
If the project has moved by then, the copy is taken from the moved version. The copy changes only what the engine's calls
require, and the record lists those changes. With no switch thrown, it draws the scene the project draws.

Frames are counted in the worst rolling second of each walk, as `RIVERS` WP19 counts them. The clouds-off pair is
the evidence for whether `CLOUDS` WP54, WP55 or what follows WP56 returns to the release. Costs are named on the Mac, where versions
can take turns. If a scene holds 60 there and not in Chrome, the record compares Chrome's completed frames with the
Mac's largest named part on and off, and says whether that part explains it.

## Range and proof

The first range (WP1) is the 2D starter across repeated cold starts (at least three fresh scratch
builds per target), five distinct warm file saves for each of the five edit types (`parameter`,
`material`, `rule`, `shader`, `asset`), and five observations for each of the five surrounding-loop
rows (`experiment`, `comparison`, `diagnosis`, `recovery`, `presentation`), on `mac-metal` (via
`thrum mcp` `start` `{"target": "offscreen"}`) and `chrome-webgpu`, with a grouped distribution
report separated by cold or warm, edit type, device and scene (and by loop action, device and scene)
showing unjudged-under-load observations. WP2 widens the range to `PLAYTEST`'s course game
(`examples/helm-course` in scratch copies) across repeated in-session rewinds and cross-session
`PLAY-REVIEW` take/marker restores at tick 12, class-separated `comparison_pair`, `fixed_playback`
and `realtime_capture` captures, single-worker versus multi-worker headless simulation throughput
batches, alternating baseline-versus-candidate comparisons (with negative controls proving rejection
of changed digests, omitted frames, unpaired camera views and lowered quality), and naming the
largest avoidable engine or tool wait with its owning module and bounded change proposal. WP3 tests
controlled bake interference across `disabled`, `queued`, `active`, `interrupted`, `stuck` (`SIGSTOP`)
and `competing` worker states in alternating pairs on `mac-metal` (`offscreen`) and `chrome-webgpu`,
covering empty-cache cold launches, rapid warm saves, active-play input-to-frame and frame-tail
bursts, capture delay and resource pressure, proving zero foreground wait on a stuck worker and
automatic detection and suspension of a competing worker.

The record's partition arithmetic, grouping, diagnosis validation, measurement-class separation,
alternating equivalence guards, bake-interference zero-wait and suspension rules, and load-limit
judgement are proved on synthetic inputs on the CPU. A device run is a baseline or interference
record with no speed threshold: it fails when a required observation, outer `total_ms`,
changed-submission or diagnosis proof, equivalence refusal, zero-wait or competing-worker suspension
proof, grouped distribution, largest-avoidable-wait proposal or intermediate-span reason is missing.
The last work package of each stretch carries a reviewer's question, and no timing figure is a gate.

## Interfaces

**Provided.**

| Interface | To | What it is |
|---|---|---|
| **Benchmark records** | Every module, the owner | Mechanisms 1 and 2, and the report |
| **The largest avoidable wait** | The owning module's planner | A stage, its share and a bounded change to try, from WP2 |
| **The paired timing command** | `CULLING`, `COOKED-DRAW`, `LIGHTING`, `V1-FRAME-COST`, `CLOUDS` | [Mechanism 6](#6-two-versions-in-turns-wp9): two builds or two settings on a named walk, and the report, from WP9 |
| **The paired timing exchange** | Any program that draws frames, such as a trial of `CLOUDS` WP56 or River Bend's copy | Mechanism 6: the messages a program answers to be timed, from WP9 |

**Used.** `GAME-SDK`'s tool, dev loop stamps and command table. `PLAY-REVIEW`'s takes and `PLAYTEST`'s
trials from WP2. `LIGHT-BAKING`'s bake jobs out-of-process from WP3 (with no workspace Cargo
dependency). `T2-CAPTURE`'s time records. `GATE-TIME`'s load measure. This module's files in the tool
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
