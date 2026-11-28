# Cost of the shipped V1 frame

After the second full-refresh sitting the owner directed “Optimise, keep 67%” and asked for a cohesive performance pass.
On the integrated release at `b8df49131`, the GPU span at 67% was 10.41/13.37 ms p50/p95 on the valley and
12.63/18.99 ms on the exit. Both missed ordinary 8.33 ms intervals with both frame slots occupied. Matching
1158×749, tier 2 and common ticks to the older witness puts +3.48/+3.22 ms in forward opaque on the two routes.
The poses and host conditions differed. The separate WP13.8 control found a smaller change. These are leads for
a fresh baseline of current integrated V1, including its shipped Sun shadows.
[WP17 handoff](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP17-handoff.md) ·
[matched ticks](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP17/sitting-retry/forward-cost-follow-up.md) ·
[Sun cost and trials](../../../.orchestrate/evidence/ATMOSPHERE/WP13/cost.md)

## The comparison

The unit of comparison is a complete authored route on one recipe. Use the bare valley and populated exit from
their first through last authored ticks, with their own cooked roots, camera, motion, time of day and population.
Use release builds. Take all six baseline rows serially in one session on this M3 Max, then repeat in reverse order
to measure spread. Build before the session. Hold the display, power mode, thermal state, OS, browser version and
background workload comparable across the series. Sample host load throughout, including concurrent builds and
scheduled Metal checks. Retain interrupted or drifting runs as such and repeat the affected block with its control.
Project timing runs under load per the [target settings](../../../ORCHESTRATE.md#targets).

| Row | Output for both routes | Settings to verify in the game's record |
|---|---|---|
| Mac Apple tile | Full screen on the built-in panel, 67% forced, 2316×1497 | Request 120 Hz, MetalFX, EDR and live governor. Record headroom, actual drawn extent and tier per submission. |
| Mac Portable | Same panel, request and forced output step | Use the Portable TAAU, SDR and governor settings of the shipped exit row. |
| Chrome WebGPU Portable | Size the canvas backing store to 2316×1497. Chrome resolves 100% of that canvas. | Hardware WebGPU, Portable TAAU and the browser row's governor. Record actual backing, output and drawn sizes, timestamp resolution and callback intervals. |

Use the actual selections from the [exit configuration](../../../examples/v1-game/params/showcase-exit.json).
Keep the shipping governor behaviour in the route accounts. Where drawn size or tier differs, use separate
diagnostic arms at 1158×749 and tier 2 for the like-for-like feature comparison on each recipe. A forced tier,
extent or rate is labelled. In particular 50% *render scale* inside the 67% output was normal on the failed Apple
row. Preserve the 67% output floor throughout. Only WP17 promotes the output scale.

On the baseline, use WP18's launch controls to request 120 Hz as needed and record whether it was forced.
WP1 can run on main before WP17 removes the provisional full-screen rate rule.

Record the source difference from the failed sitting, including any WP17 render-worker changes that have
yet to reach main. Use the same admission and timing observers on parent and candidate.
Pin the evaluator, commands, route and asset hashes, source and release inputs, loaded native binary or Wasm
and shaders, capability digest, resolved recipe/provider/culling mode and generation. Verify the full tick
bounds and root from the run. Use the existing game launcher, Mac refresh account, renderer's named timings
and browser timing receipts. Separate startup, warmup and transitions from steady state while retaining the
route's spikes and skipped intervals.

For each row, pair the capture-off shipping control with a take that also records detailed CPU stages and
completed, submission-keyed pass timings. Both run with image capture off and the shipped governor setting.
Apple tile and Chrome keep feeding scene timings to their live governor even with the shell's timing request
off. Mac Portable keeps its governor off. Each receipt gives the resolved governor, effective scene timing,
completed timing batches and number of detailed submission records emitted (zero in the control, positive
in the measured take). Compare cadence and drawn extent/tier from both arms against repeat spread. The
delta covers the additional observation active on that row, including any additional queries. If the governor
selects different workloads, report that response and the resulting uncertainty. Collect images and detailed
draw counters separately. Only if timer cost could change a trial's rank, use a labelled fixed-workload
diagnostic with identical extent, tier and quality settings and verify that only one arm issued scene queries.

## Cost account and order of work

For each of the six rows, retain the submission and tick identities and produce these views of the same frames.

- Inventory the executed render, compute, copy, native reconstruction and output work from the graph and its
  provider. Count timed and unmeasured executions, skips and missing samples separately. Give execution
  frequency, timed sample count and p50/p95 over measured executions, including genuine zero deltas at
  clock resolution. For work executed without a counter, retain its name and execution count. Cite a measured
  group that encloses it or a cost bound with its derivation, naming the covered work, interval and unresolved
  share. For example, a bracket around several copies bounds each member, but enters the account only once.
  Apply the same rule to Chrome work below clock resolution. Show contributions over the route, aggregating
  measured feature work per submission before taking percentiles and carrying shared or bounded work separately.
  Report the first-to-last GPU span with its endpoints. Derive gaps only from uncovered intervals between
  comparable begin/end timestamps. Where only durations survive, mark gap time unresolved.
- Map each active feature to its producer, readers and passes. Separate the work inside shared passes, including
  lighting, shadow lookup, sky and geometry in forward opaque. Use matched, one-change diagnostic arms for
  material shared costs, for example changing only the four-position near-shadow lookup. Bound smaller or
  inseparable contributions with counts, cost ranges and the shared residual. Keep all features present in
  the shipping control. Report invocation rates, processed geometry, pixels, samples, attachment traffic or
  uploads as appropriate. Mark estimated bytes and costs. Per-feature deltas can overlap.
- Record CPU simulation, visibility/draw preparation, encode, submit, acquire, present and completion waits
  against callback and submission IDs. Relate the tails to GPU span, queue/slot occupancy and late or missed
  intervals on Mac. In Chrome keep callback spacing distinct from CPU work and GPU time. Report whole-frame
  p50/p95 and worst hitch with its tick and cause or uncertainty. Overlapping CPU and GPU intervals have
  separate clocks. Show the Apple tile cost on each route relative to the 8.33 ms interval.

Rank opportunities by recoverable *whole-frame* time on the constrained routes, including tails, reach across
the six rows, implementation effort and risk to the approved image. Give a range or upper bound, supporting
pass or counter, owner, affected consumers and cheapest discriminating trial for each. In the failed valley take, forward opaque
cost 4.74 ms at the median, chart updates 1.60 ms,
surface present 0.86 ms and MetalFX 0.78 ms. The exit also had 248 normal intervals classified as late encode/submit.
WP1 estimates how much of those costs can be recovered. [Pass and interval audit](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP17/sitting-retry/scale-decision-audit.txt)

The initial search order below is provisional. The measured ranking sets the implementation order, including cheap cumulative
savings. After WP1, give the lead the ranked list with a concrete title, mechanism,
owner and expected gain for each proposed package so its builder can start from the measurement.

| Where to look first | What would make the trial worthwhile |
|---|---|
| Forward shading and Sun work | Repeated texture reads, caster draws or height products dominate common ticks. Count reads and issued geometry, isolate the lookup from building its inputs, and check near contacts, moving shadows and cascade transitions. |
| Redundant passes, data transfers and effect updates | The graph shows a store immediately reloaded, a full-screen copy, or a product rebuilt with valid inputs. Check legal pass merging and tile-local attachment lifetime, reuse with explicit invalidation, or a smaller effect working extent or slower update rate where motion retains its approved look. |
| Visibility, geometry and CPU submission | Compare visible to submitted geometry and buckets, especially on the populated exit. Separate cull cost from saved draws. Inspect repeated preparation, uploads, encoder transitions and queue waits when they account for late requests. Include reconstruction and output where the account puts cost there. |

Each optimization package takes one independently provable change or one tightly coupled producer/consumer pair.
WP2 takes the first ranked opportunity. WP3 takes the best remaining opportunity on the integrated WP2 result.
An earlier rejected trial does not cancel the next opportunity. If further worthwhile changes remain, the lead
requests additional single-change packages before WP4. Split a large candidate at an independently measurable
boundary. Give each implementation package the owner and files, consumer and quality checks from its ranked row.
Serialize overlapping edits with that owner. Keep runtime state and subsequent maintenance in the owning module
under the [module ruling](../ARCHITECTURE.md#v1-frame-cost).

## What earns a landing

Pair the unchanged parent and candidate in both orders on one host state. Use matched ticks, extent, tier and
scene settings, repeat controls and name the sample counts and spread. For a shading delta near repeat spread,
match the submitted pose (including interpolation fraction) or use the same held view to isolate it.
On *both complete routes for each affected recipe* compare the pass and feature accounts above, critical CPU
stages, whole GPU span, frame time and misses. Show eliminated or merged passes alongside their replacements
and downstream costs. A scoped saving below frame-time noise can stand on directly observed work removed
and integrated non-regression. Record an inconclusive or losing trial, keep the shipping path, and re-rank.
Timing under load remains a tripwire.
Apply the [performance policy](../../design/AI-PERFORMANCE.md) and
[hardware-native decision](../../design/decisions/HARDWARE-NATIVE-ENGINE.md). A recipe-specific path goes through
the existing registry, with same-device comparison to Portable, working fallback and a measured reason for promotion.

Prove correctness at the changed seam. For example, visibility has the owner's Direct equality oracle, transient
attachments have graph last-reader and storage guarantees, and reuse has invalidation at changed inputs, cuts
and generation replacement. Preserve the [C4 contracts](../../design/CONTRACTS.md), including C04/C06/C07/C12 at
the device, frame and presentation seams. Retain the simulation and the two-frame limit. Use each affected
owner's existing guards, approved look, exact baselines and review cues. Follow the
[exact-baseline rules](../ARCHITECTURE.md#exact-baselines) for any proposed change to referenced output.

Inspect the whole scene at 1x from T2 realtime captures, then matched fixed frames for the feature touched.
Compare the same views on parent and candidate, with [the showcase cues](../SHOWCASE/DESIGN.md#cues) and the
owning feature's approved review open. Inspect the low Sun, contacts and moving balloons for shadows, the
lookout silhouette and time scrub for aerial work, thin props through movement for culling, and edges, stars,
exposure and trails for reconstruction. A purely internal change may carry its existing visual review forward
with evidence of identical submitted output on the affected views. Diagnostic feature-off images establish cost
only. Restore all shipped selections for qualification.

## Integrated handoff

WP4 repeats the six-row account on the integrated candidate against the WP1 baseline rebuilt in the same session.
Record deltas and spread, each retained and rejected change, interactions, outstanding bottlenecks and the cost
still to recover on both Apple routes. Re-open the ranking if integration loses a gain or a worthwhile candidate
remains. If the remaining gap has no supported fix within this pass, report the limiting stage, uncertainty and
what evidence would justify more work. Deliver the source, artifact hashes, route receipts and comparison to
WP17. Reconcile intervening changes that affect the measured frame before requesting the new sitting.

WP1 extends the existing showcase launcher's `frames` command with
`--check-cost <stage> --target <target>` to verify compact test data offline. It validates row coverage, run identity,
comparability, sample counts and recomputed summaries for the measured stage. A compact ordinary valley sample
preserves camera culling stats, contribution upload and timestamp query resolve/readback as executed and
unmeasured, each with its group or bound. Check the account against the source execution states. Reject a
missing row, mismatched workload, dropped executed entry, or a reported zero substituted for an unmeasured
entry. Verify the shipped governor setting and effective timing in both arms. Require zero detailed records
in the control and at least one from a measured submission in the instrumented take.
The six-row baseline and integrated pair serve subsequent comparisons. Raw run records, the ranked table and
captures live under `.orchestrate/evidence/V1-FRAME-COST/`. Compact inputs read by the check go under
`tests/fixtures/v1-frame-cost/`. At closeout move intermediate record-only inputs into the working folder
and remove any temporary tracked profiling controls. WP17 owns its own witnesses, fresh sitting and ledger entry.
