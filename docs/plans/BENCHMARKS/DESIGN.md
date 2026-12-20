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

One row for each run: what was changed (a parameter, a material, a rule, a shader, an asset, or nothing for
a cold start), cold or warm, the device, the scene, and a span for each stage. For an edit the stages are
save, seen by the watcher, compile, cook, publish and first changed submission. The spans partition the
total, and what no stage covers is a named remainder, never spread across the others. A stage with no
stamp is `not_measured` with its reason and is never zero. Beside the engine's wait the row has two more
columns, the model's time and the person's time, which a scripted run leaves empty.

The loop round an edit has rows of its own: time to run an experiment, to make a comparison, to diagnose,
to recover after a refused save and to present a playable result.

### 2. Runs that can be compared (WP1 and WP2)

A measurement is a set of runs of baseline and candidate in alternating order, with the load on the Mac
recorded beside each. A report gives the median and the tail, the worker count, resident bytes and the
work that was repeated. A candidate is rejected if it changes an outcome or a digest, omits a frame or
lowers quality. A run the load spoiled is marked unjudged and repeated, and blames nothing.

Three classes of motion are never compared with each other: the built-in panel's presentation, submitted
frames, and a fixed-rate film.

### 3. The driver uses the public tool

It makes a game from a template in a scratch folder, starts it with `thrum`, makes each edit as a file
save, and reads the stages from what the tool reports. A stopwatch round a wrapper would add its own wait
and hide the engine's, so no stage is timed that way.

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

The first range is the 2D starter and five edit types, cold and warm, on `mac-metal` and `chrome-webgpu`.
The record's arithmetic is proved on synthetic spans. A run on a device is a record: it fails only when a
measurement is missing without a reason. The last work package of each stretch carries a reviewer's
question, and no other timing does.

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

- **A stage the tool does not stamp.** It shows as not measured, and the fix is the owning module's.
- **Load hides a regression or invents one.** Alternating runs and the recorded load are the defence, and
  an unjudged run is repeated.
- **A comparison with a peer is unfair by setup.** Versions, source assets, compromises and manual steps
  are part of the record.

## Proof and builder handoff

Register the crate in `.config/architecture.toml`. Records are evidence in the working folder, never
tracked. Write each landing's ledger line by [the five rules](../../design/MATURITY.md#what-a-landing-writes).

## Open questions

None for the owner. Publishing any comparison with another engine is the owner's.
