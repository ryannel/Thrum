# Cost of the shipped V1 frame

After the second full-refresh sitting the owner directed “Optimise, keep 67%” and asked for a cohesive performance pass.
On the integrated release at `b8df49131`, the GPU span at 67% was 10.41/13.37 ms p50/p95 on the valley and
12.63/18.99 ms on the exit. Both missed ordinary 8.33 ms intervals with both frame slots occupied. Matching
1158×749, tier 2 and common ticks to the older witness puts +3.48/+3.22 ms in forward opaque on the two routes.
The poses and host conditions differed. WP1's held single-lookup control on the exit accounted for only
0.06–0.10 ms and its valley result changed sign with run order. WP2 rejected the 16 m outline change on look.
WP3's horizon-height reuse remains under review. The next work is to explain the forward regression and
repair any remaining frame-side deficit on the shipped path.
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

## Recovery budget on the M3 Max

The budget below uses the failed sitting and the median differences at common ticks. It is a sizing
calculation. WP5 must determine how much of that difference is causal and WP6 must measure how much reaches
the whole frame. WP1 and WP5 measure cost. WP2 contributes zero. Budget zero whole-frame gain from WP3.

| Apple tile at 67% output | Failed GPU span p50 / p95 | Recovery needed to reach 8.33 ms at p50 / p95 | Forward increase to explain at common ticks | Planning case if that entire increase comes off the median span |
|---|---:|---:|---:|---|
| Bare valley | 10.41 / 13.37 ms | 2.08 / 5.04 ms | 3.48 ms | 6.93 ms, with 1.40 ms of median headroom |
| Populated exit | 12.63 / 18.99 ms | 4.30 / 10.66 ms | 3.22 ms | 9.41 ms, still 1.08 ms over |

WP6 targets the reproducible forward increase. WP7 targets the remaining critical work, provisionally
**at least 1.08 ms more on the exit** even with full forward recovery in that planning case. Reconcile
the failed sitting's median GPU deficits of **2.08 ms valley and 4.30 ms exit** with measured code
recovery and any reproduced difference in conditions. Credit each to its observed cause.
Rebudget from measured spans after each change. The optional 0.163 ms is median exit *producer* work,
with zero valley skips. Give it frame credit only if the integrated comparison resolves that gain.
Tails and frame-side misses have their own account. Adding median pass savings cannot predict either.
[Failed interval audit](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP17/sitting-retry/scale-decision-audit.txt) ·
[WP1 held control](../../../.orchestrate/evidence/V1-FRAME-COST/WP1/review-fix/ranking.md)

## Forward regression first

**WP5 finds the cause.** Reconstruct three release points from the game and take receipts. The earlier
67% valley sitting served 722/722 intervals twice on `deaab2512`. Its exit still had a shared interval.
The 1.49 ms valley forward median and the common-tick pairs come from the subsequent optimized witnesses
(`ba6b9843f` take revision). The failed sitting ran the game built at `b8df49131` with the launcher at
`6448d15e5`. Pin the current integration tip as a fourth point, including later forward changes and the
actual WP3 state. Record binary, shader and cooked input identities. Replay with equivalent admission,
observers and release settings across branches. Diff the built trees and their merge bases, including
merged side branches. Narrow the changing interval by bisection or testing candidate changes on the same
base. Check the later changes separately so an intervening repair or a new regression is visible.
[Earlier sitting](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP17/sitting/README.md) ·
[Compared optimized witnesses](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP17/optimization/README.md)

On both Apple tile routes, locate expensive common ticks in the pass timings and reproduce the submitted
poses, including interpolation, lighting and caster state. Hold 2316×1497 output, 1158×749 drawn, tier 2,
Frustum, MetalFX and EDR equal. Use Metal GPU counters or a Metal frame capture with GPU timing per draw
inside `synthetic forward opaque`. Map draw labels or command indices to the producer, geometry,
pipeline and shader variant. Compare the same draws on both sides, including draws added or removed.
Show elapsed GPU time, draw/instance counts and a counter relevant to the suspected cost, such as shaded
fragments or texture traffic where available. Charge pass-wide attachment work and unresolved intervals
separately. Run the same instrumentation on both arms and repeat the pass and frame measurements with
capture off. A capture replay can change scheduling.

For a source contribution, name the commits, changed execution and owning module. Revert or reapply
the isolated change in both orders and show the draw and pass delta follows it. Reconcile the two historical deltas with the measured
contributions, interactions, residual and repeat spread per route. If workload, observer or host conditions
explain part or all of the apparent jump, vary the identified condition on the same binary to reproduce
its effect and bound the remaining source delta. Different historical loads, a source diff, or a ranking
alone cannot settle attribution. Repeat a drifting block with its control. If spread is wide enough to hide the original multi-millisecond difference, the comparison is
inconclusive. A material unexplained share keeps WP5 open. If a frame-side deficit persists, identify the
largest reproduced current cause, its repair owner, affected consumers and expected pass and frame return.
If conditions explain the entire historical increase, use the current governed routes to establish whether
there is a repair to make.

**WP6 accounts for the current deficit.** For a reproduced deficit, land the change in the existing owner, following the
[build ownership ruling](../ARCHITECTURE.md#v1-frame-cost). The emitting draw and its consumers determine
whether the fix belongs in forward shading, the feature producer, cooked draw, visibility or the frame
runtime. Preserve intervening features and any independent WP17 admission change. Verify the predicted
draw and pass change on the isolated parent/fix pair, then measure the complete governed routes. If the
owning fix already landed, identify its commit and establish the same causal and integrated comparisons.
Book only the observed whole-frame return. A rejected visual compromise leaves the repair open.

WP6 may close with zero code recovery when WP5 reproduces the full historical increase from workload,
observation or host conditions within repeat spread and the current build already fits. Establish this on
both complete Apple tile routes at 67% with the shipping governor, capture-off cadence and submission timings.
Show headroom against 8.33 ms, GPU span p50/p95 and worst hitch, and trace the tails and ordinary misses to
CPU work, GPU work or host timing. A repeatable frame-side miss on either route requires an owner repair.
For zero code recovery, identify the unchanged shipping paths on Mac Portable and Chrome. The existing
look reviews apply to the same shipping builds and inputs on each recipe.

**WP3 gets one bounded disposition on the WP6 integration.** The reuse candidate is in the integrated
tree and failed review. Hold its state fixed across a WP6 repair pair. For the one retention attempt,
compare two arms built on the same WP6 result, including any forward fix. The control runs the pre-trial
redraw path on every eligible submission on both routes, bypassing the trial's caster-revision tracking and
reuse-key construction, lookup and commit. The candidate runs repaired reuse. Keep the rest of the frame
identical and tie the source paths and draw/skip counts to each build. If reuse drops, restore that redraw
path on the WP6 integration.
For either disposition, read the actual Sun map from an eligible in-flight submission through
`FrameHost::submitted_shadow_witness`. Verify that each frame slot counts the map once in
`storage_report` and `FrameExtent` on both Mac recipes (2048×2048×20 Depth32Float is 320 MiB at the
reviewed settings). For retention, replace the drifting Apple tile valley block with its control in the
missing order, verify the opposite order on the same pair, and keep the governed Chrome results
alongside both-order 1158×749/tier 2 pairs on valley and exit. Compare CPU encode/submit on the zero-skip
valley, air/forward consumers, span, tails and misses against repeat spread. Inconclusive non-regression,
a broken contract or further repair means ship redraw and credit zero. A drop needs evidence of the
restored shipping path and contracts. The rejected candidate needs no further timing campaign.
[WP3 review](../../../.orchestrate/evidence/V1-FRAME-COST/WP3-review.md)

**WP7 closes the measured remainder.** Start with both complete governed Apple tile routes at 67% on
the shipping path WP3 selected. Reuse WP6 or WP3 receipts only where their release inputs and executed
horizon path match that integration. Take a fresh whole-route account for missing coverage, including
restored redraw on the exit if the earlier take skipped draws. Apply the same identity rule to Portable
comparisons. Fresh measurements after a drop cover the shipping redraw build alone.
Join ordinary missed intervals and tail submissions to the limiting CPU or GPU stage. On the failed exit, 996 ordinary intervals missed with
both slots occupied and 248 at encode/submit. Trace whether the latter did CPU work or waited on the GPU.
Choose the largest independently recoverable contribution on the limiting route. Show its measured ceiling
against the residual before changing its owner. Compare one change at a time under the same landing rules
as WP6. If both routes already have headroom, the account explains the tails and neither has a reproducible frame-side miss, retain that evidence and
make no further change. If a material frame-side deficit survives a repair, return the measured residual to the lead to schedule the next
owner fix ahead of the open recovery gate, with its expected return. The WP1 ranking is evidence for this choice
only where the remaining critical path supports it.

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
Use the WP17-compatible admission path on both sides and identify any source difference from the failed
sitting. On both complete Apple routes compare capture-off calls in ordinary 8.33 ms intervals, GPU span
p50/p95, worst hitch, tails by tick, and CPU work versus waits. Show the measured cumulative recovery
against the table, each retained change, interactions, spread and remaining headroom. Distinguish
host-side misses and phase changes from losses due to the frame. A repeatable frame-side shortfall
at 67% on either route sends the limiting stage back for repair ahead of WP4. An unmatched pair must
be replaced. The lead requests the new WP17 sitting only with evidence that both routes fit the interval
and the earlier frame-side misses have been addressed. WP17 alone selects the registry scale and proves
one present per interval in its four unforced closing takes.

WP1 extends the existing showcase launcher's `frames` command with
`--check-cost <stage> --target <target>` to verify compact test data offline. It validates row coverage, run identity,
comparability, sample counts and recomputed summaries for the measured stage. A compact ordinary valley sample
preserves camera culling stats, contribution upload and timestamp query resolve/readback as executed and
unmeasured, each with its group or bound. Check the account against the source execution states. Reject a
missing row, mismatched workload, dropped executed entry, or a reported zero substituted for an unmeasured
entry. Verify the shipped governor setting and effective timing in both arms. Require zero detailed records
in the control and at least one from a measured submission in the instrumented take.
In their respective work packages, extend the same offline verification for the `regression`, `repair`,
`horizon-decision`, `residual` and `integrated` stages. Recompute deltas from identified pairs and reject missing draw timings for attribution,
unmatched workloads used as equal-work proof, and reuse credit on a dropped trial. For retention, verify both
arms share the WP6 integration and the control's horizon execution counts show redraw throughout. Verify a
zero-recovery repair record against WP5 attribution and both shipping Apple route accounts. Match residual
receipts to the selected horizon path before accepting headroom. Check the integrated
candidate against the exact release in both Apple route receipts. Raw run records, the ranked table and
captures live under `.orchestrate/evidence/V1-FRAME-COST/`. Compact inputs read by the check go under
`tests/fixtures/v1-frame-cost/`. At closeout move intermediate record-only inputs into the working folder
and remove any temporary tracked profiling controls. WP17 owns its own witnesses, fresh sitting and ledger entry.
