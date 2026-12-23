# Cost of the shipped V1 frame

After the second full-refresh sitting the owner directed “Optimise, keep 67%” and asked for a cohesive performance pass.
On the integrated release at `b8df49131`, the GPU span at 67% was 10.41/13.37 ms p50/p95 on the valley and
12.63/18.99 ms on the exit. Both missed ordinary 8.33 ms intervals with both frame slots occupied. Matching
1158×749, tier 2 and common ticks to the older witness puts +3.48/+3.22 ms in forward opaque on the two routes.
The poses and host conditions differed. WP1's held single-lookup control on the exit accounted for only
0.06–0.10 ms and its valley result changed sign with run order. WP2 rejected the 16 m outline change on look.
WP3 restored horizon redraw and earns zero recovery. WP5 identified mapped Sun visibility as the dominant measured forward cost to address.
WP6 reduced matched forward time. Its governed whole-frame return was within repeat spread on both routes.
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

Use the actual selections from the showcase exit configuration (`showcase-exit.json` in `/Users/ryannel/Workspace/thrum-projects/thrum-games/v1-game/params/`).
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
calculation. WP5 compares that difference with the measured cost of the mapped Sun lookup. WP6 measures
the actual whole-frame return from the repair. WP1 and WP5 measure cost. WP2 contributes zero. Budget zero whole-frame gain from WP3.

| Apple tile at 67% output | Failed GPU span p50 / p95 | Recovery needed to reach 8.33 ms at p50 / p95 | Historical forward increase at common ticks | Planning case if that entire increase comes off the median span |
|---|---:|---:|---:|---|
| Bare valley | 10.41 / 13.37 ms | 2.08 / 5.04 ms | 3.48 ms | 6.93 ms, with 1.40 ms of median headroom |
| Populated exit | 12.63 / 18.99 ms | 4.30 / 10.66 ms | 3.22 ms | 9.41 ms, still 1.08 ms over |

WP6 targeted the mapped Sun visibility lookup. The original WP7 planning estimate was
**at least 1.08 ms more on the exit** even with full forward recovery in that planning case. Reconcile
the failed sitting's median GPU deficits of **2.08 ms valley and 4.30 ms exit** with measured code
recovery and any reproduced difference in conditions. Credit each to its observed cause.
Rebudget from measured spans after each change. The historical 0.163 ms is median exit *producer* work,
with zero valley skips. Give it frame credit only if the integrated comparison resolves that gain.
Tails and frame-side misses have their own account. Adding median pass savings cannot predict either.
[Failed interval audit](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP17/sitting-retry/scale-decision-audit.txt) ·
[WP1 held control](../../../.orchestrate/evidence/V1-FRAME-COST/WP1/review-fix/ranking.md)

## Forward regression first

**WP5 measures the cost of the lookup.** The optimized witness (`ba6b9843f`) and failed game
(`b8df49131`, launcher `6448d15e5`) give the historical change in `synthetic forward opaque`.
Matching submitted interpolation as well as route tick leaves the phase-1.0 samples below.
On the later integration (`c0572d0b7`), the diagnostic bypasses the mapped Sun visibility lookup
while the Sun-map producers still execute. The fixed pairs match camera, solar state, cooked inputs,
2316×1497 output, 1158×749 drawn extent and tier 2 on Apple tile with Frustum, MetalFX and EDR.
The timings below are medians of paired forward-time differences over each route’s historical tick set.

| Route | Matched ticks | Historical increase | Stock minus bypass, complete repeat 1 | Complete repeat 2 |
|---|---:|---:|---:|---:|
| Bare valley | 153 | +3.386 ms | 2.199 ms | 2.233 ms |
| Populated exit | 61 | +2.922 ms | 3.655 ms | 4.227 ms |

These repeats identify the dominant measured repair target on both routes. The optimized historical
source already used Sun maps, so the share of the historical increase caused by a particular change
remains unresolved. The bypass changes lighting and measures the full cost of the current lookup.
WP5 closes on the completed pass-timing receipts. The interrupted exit attempt and partial Metal
profile remain labelled in the handoff. Per-draw replay repeats and further historical bisection
are outside the closeout. The roughly 46 GiB of trace bundles in `tmp/v1-frame-cost/wp5/` may be
discarded. The retained timings, identities and diagnostic patch suffice for review.
[Builder handoff](../../../.orchestrate/evidence/V1-FRAME-COST/WP5-handoff.md) ·
[Exact-phase method](../../../.orchestrate/evidence/V1-FRAME-COST/WP5/exact-phase-method.md) ·
[Historical timings](../../../.orchestrate/evidence/V1-FRAME-COST/WP5/exact-phase-account.txt) ·
[Stock/bypass repeats](../../../.orchestrate/evidence/V1-FRAME-COST/WP5/controlled-condition-account.txt)

**WP6 repairs the mapped Sun visibility lookup.** Make the receiver lookup cheaper in ATMOSPHERE,
which supplies it to the ordinary, compacted and cooked opaque draws under the existing
[build ownership ruling](../ARCHITECTURE.md#v1-frame-cost). Use the shipping parent with mapped Sun visibility enabled
as the control. Hold WP3’s horizon path fixed across the comparison. At matched poses measure
the forward pass and any work shifted to a producer or consumer. Inspect both routes in motion and
at matched fixed frames for the approved shadow edges, contact at sunlit feet, and gradual loss of
small shadows with distance. Use ATMOSPHERE’s approved look and the parent at the same workload.
[Sun-shadow review](../../../.orchestrate/evidence/ATMOSPHERE/WP13-review.md)

On the complete governed Apple tile valley and exit routes at the 67% output floor, compare parent
and repair in both orders using the capture-off and detailed accounts. Report the whole GPU span
and cadence p50/p95, repeat spread, worst hitch, tails and ordinary misses against 8.33 ms. Where
the governor changes workloads, also compare fixed extent and tier. Check both routes on each
affected Portable recipe. Credit only whole-frame savings the paired shipping measurements resolve
on each Apple route. Report a return inside spread as unresolved and carry the measured remaining
deficit forward. A candidate that fails the approved look leaves the repair open.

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

## Combined frame repair at 67% (WP7)

WP7.1, .2, .4 and .5 pass on the builder checkpoint `3ae249583` on `build/v1-frame-cost-wp5`.
Close WP7 on those four items. The residual evaluator, compact fixtures, Mac and Chrome comparisons
and visual evidence are its deliverables. Preserve the original redraw control and label the build
used by each receipt. The qualified replay compares reviewed redraw parent `37c0cae74` and release
`9398194ef`, which includes the runtime change `ed2cf75ed` and the three owners' integrated work.
[Qualified replay](../../../.orchestrate/evidence/V1-FRAME-COST/WP7/exempt-replay/README.md) ·
[Owner contributions](../ARCHITECTURE.md#v1-frame-cost)

| Governed route and pair order | Parent GPU p50 / p95 (ms) | Candidate GPU p50 / p95 (ms) | Candidate ordinary slot / encode-submit misses, capture off |
|---|---:|---:|---:|
| Valley, parent first | 8.620 / 15.000 | 9.145 / 14.898 | 0 / 0 |
| Valley, candidate first | 7.083 / 8.377 | 6.957 / 8.534 | 0 / 131 |
| Exit, parent first | 8.436 / 13.005 | 8.441 / 10.476 | 12 / 506 |
| Exit, candidate first | 6.845 / 7.867 | 7.337 / 8.005 | 0 / 0 |

Both builds changed with order at the same 1158×749 drawn extent and tier 2. Within each order
they ran roughly level. Credit zero candidate whole-frame gain. Land runtime source only for a scope
whose existing both-order comparison shows it costs no more than the parent across its affected
routes and recipes, with byte-identical matched stills on that same scope. Record the build and still
digests supporting any such landing. The six byte-identical offscreen MetalFX/EDR stills cover the
matched-extent addressing trial. The six Apple tile exit pairs in the earlier integrated visual
comparison differed at the pixel level. On the evidence for the full patch, close WP7 on tooling,
fixtures and evidence and leave `ed2cf75ed` on its branch for WP8.
WP4 measures the release that actually lands. [Pixel certificate](../../../.orchestrate/evidence/V1-FRAME-COST/WP7/recovery/matched-edr-pixel-digests.json) ·
[Mac visual comparisons](../../../.orchestrate/evidence/V1-FRAME-COST/WP7/combined/README.md#submitted-look-on-mac-metal)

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
Compare the same views on parent and candidate, with [the six stops](../SHOWCASE/DESIGN.md#the-shape) and the
owning feature's approved review open. Inspect the low Sun, contacts and moving balloons for shadows, the
lookout silhouette and time scrub for aerial work, thin props through movement for culling, and edges, stars,
exposure and trails for reconstruction. A purely internal change may carry its existing visual review forward
with evidence of identical submitted output on the affected views. Diagnostic feature-off images establish cost
only. Restore all shipped selections for qualification.

## Integrated handoff

WP4 repeats the six-row account on the shipping release selected at WP7 closeout against the WP1 baseline rebuilt in the same session.
Keep the matched build and observer comparisons within each order on all six rows. For repeat
spread, compare the same build and arm across baseline-first and shipping-first orders only
when their traces pass the host screen. Both Apple tile routes require measured spread for WP17.
On Mac Portable and Chrome, allow up to three replacement attempts per route and recipe on the
shared Mac. If all three fail, retain the valid per-order measurements and mark the row’s repeat
spread unavailable. Hand WP8 the row, host traces and attempt records, including refusal reasons
and any failed launch logs.

Use the WP17-compatible admission path on both sides and identify any source difference from the failed
sitting. On both complete Apple routes compare capture-off calls in ordinary 8.33 ms intervals, GPU span
p50/p95, worst hitch, tails by tick, and CPU work versus waits. Show the measured cumulative recovery
against the table, each retained change, interactions, spread and signed headroom in each order. Distinguish host-side misses and phase changes from losses due
to the frame. Hand the measured result to APPLE-PRESENTATION WP17
even when headroom is negative or a miss remains unattributed. List the open deficits for WP8.
The 1 December WP17 sitting used this handoff. WP10 supplies the candidate for the next sitting.
It selects the registry scale and proves one present per interval in its four unforced closing takes.
[WP17 sitting and selection rule](../APPLE-PRESENTATION/DESIGN.md#full-screen-runs-at-60-hz-and-full-resolution-by-default)

WP1 extends the existing showcase launcher's `frames` command with
`--check-cost <stage> --target <target>` to verify compact test data offline. It validates row coverage, run identity,
comparability, sample counts and recomputed summaries for the measured stage. A compact ordinary valley sample
preserves camera culling stats, contribution upload and timestamp query resolve/readback as executed and
unmeasured, each with its group or bound. Check the account against the source execution states. Reject a
missing row, mismatched workload, dropped executed entry, or a reported zero substituted for an unmeasured
entry. Verify the shipped governor setting and effective timing in both arms. Require zero detailed records
in the control and at least one from a measured submission in the instrumented take.
For WP5, a compact fixture is useful if the existing receipts yield it cheaply. Limit it to the matched
historical and stock/bypass pass samples needed to recompute the table above. The retained route
receipts also suffice for direct review. In later work packages extend offline verification for the `repair`,
`horizon-decision`, `residual` and `integrated` stages. Recompute deltas from identified pairs and reject
unmatched workloads used as equal-work proof and reuse credit on a dropped trial. For retention, verify both
arms share the WP6 integration and the control's horizon execution counts show redraw throughout. Verify WP6’s credited
return against the parent and repaired whole-frame accounts on each shipping Apple route. Match residual
receipts to the selected horizon path before accepting headroom. Check the integrated
candidate against the exact release in both Apple route receipts. Raw run records, the ranked table and
captures live under `.orchestrate/evidence/V1-FRAME-COST/`. Compact inputs read by the check go under
`tests/fixtures/v1-frame-cost/`. At closeout move intermediate record-only inputs into the working folder
and remove any temporary tracked profiling controls. WP17 owns its own witnesses, fresh sitting and ledger entry.

## Run order and the frame-time tail (WP8)

WP8 follows the WP4 handoff. Its target is positive whole-route GPU-span headroom at p50 and p95
against 8.33 ms on both complete governed Apple tile routes, in both orders at 67% output, and
resolution of the first-order exit slot and encode/submit misses. Keep the two slots, WP3 redraw,
WP12 chart currency, live governor, MetalFX, EDR and approved look. Use the qualified replay above
as the starting account and identify any difference from the WP4 shipping release.

Allow at most **three attempts in total** for the Apple tile tail, including diagnosis. Each attempt tests one explanation
in a defined comparison block. Both orders and the capture-off and detailed arms belong to that
block. An interrupted or inconclusive block counts. Use the retained receipts first.

1. **Isolate run order on one binary.** Replay the same binary in both block positions. Reverse
   which order opens the session while holding the route, output, admission, observer and starting
   conditions comparable. Compare route ticks, drawn extent, tier, warmup, display cadence,
   thermal and host-load samples across the slow and fast tails. Report which measured difference
   follows position or session state, how much of the roughly 15 versus 8.4 ms valley p95 split
   it accounts for, and what remains unexplained. Keep parent/candidate deltas within each order.
2. **Locate the wait on tail submissions.** Use the slow and fast cohorts identified above.
   For scene, MetalFX and trailing work, join each native command buffer's CPU commit to GPU start
   and end by submission and buffer identity. Compare queue wait, GPU execution and gaps between
   buffers. Report clock bounds, unmatched buffers and the cost of observing them. The earlier
   grouped exit traces found the later groups committed before the preceding group finished.
   They supply a starting control. For the parent-first exit pattern (12 slot and 506 encode/submit
   misses), connect the occupying submissions' completion, retirement and next admission to the
   request deadline. Connect worker phase, scheduled CPU, encode, submit and actual present to that
   deadline. State which missed deadlines the evidence explains. The separate policy trace had a
   different phase distribution, so its joins establish causes only for the requests it observed.
   [Existing buffer timings](../../../.orchestrate/evidence/V1-FRAME-COST/WP7/reserved-window/README.md#exit-buffer-timing) ·
   [Qualified exit and policy trace](../../../.orchestrate/evidence/V1-FRAME-COST/WP7/exempt-replay/README.md#exit-policy-trace)
3. **Try one repair if the joins identify an actionable cost.** Compare the scoped change to its
   shipping parent in both orders on both complete governed routes. Use the existing landing rules
   for affected recipes. Report signed headroom from detailed submissions and ordinary misses from
   capture-off ledgers. A success shows positive headroom in all four route/order rows at both
   percentiles and accounts for the first-order exit misses with matched deadline evidence.

Close the Apple tile tail investigation early when the target is met or the evidence gives no supported next experiment, and close it
after the third attempt in all cases. For a stop short of target, name the attempted explanations,
link their receipts, give the last supported headroom and miss counts per route and order, and
identify unresolved causes or missing joins and the source that ships. Preserve adverse and
inconclusive results. An unresolved deficit is a valid stopping result and receives zero unproved
recovery credit.

WP8 also owns the three failed Mac Portable launches and the four unavailable repeat spreads.
Use the retained launch logs to diagnose and fix the target/readback generation, grid or exposure
mismatch. Verify the failing condition against the fix with the identity checks active.
When the shared Mac supports comparable orders, measure the valley and exit spread for each
build and arm on Mac Portable and hardware Chrome. Apply WP4’s cross-order host screen and
identify the release used on each side, including any change needed for the launch fix.
For each Chrome route, compare the baseline Wasm across orders and the shipping Wasm across
orders. For each build and arm, report the absolute difference between the two p50 values and
between the two p95 values. Use intervals between presented submissions for the control and
completed GPU spans for the detailed and fixed-workload arms. WP4.2 reports callback spacing separately.
These measurements remain pending while the host screen refuses the repeats. The Apple tile
stopping rule applies only to its tail investigation.

## The 1 December GPU tail (WP9)

The owner moved full-screen 120 Hz after the V1 exit on 1 December. WP9 starts after `SHOWCASE:WP8`.
WP10 uses its findings to deliver the 67% candidate to Apple presentation WP17. [Owner decision](../VISION.md)

The WP17 branch at `4680422f5c42` records the sitting. Its tested release was `ca5656818b2a`, containing the
WP4 integration and WP17's rate change. At 67% output the valley served 631/721 intervals and the exit
2,121/2,696. The separate detailed takes held tier 2 at 1158×749 drawn into 2316×1497. A workspace-test
checkout and compilers were active despite the admission hold. WP8's order and native-buffer investigations
established 0 ms repeatable recovery.
[Builder handoff](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP17-handoff.md) ·
[Per-submission joins](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP17/quiet-wp4-01/gpu-tail-by-submission.md) ·
[WP8 stopping record](../../../.orchestrate/evidence/V1-FRAME-COST/WP8/stopping.md)

| Detailed route | GPU span p50 / p95 | Submissions over 1/120 s | p95 excess |
|---|---:|---:|---:|
| Bare valley | 7.681 / 12.690 ms | 188 of 498 | 4.36 ms |
| Populated exit | 7.117 / 8.840 ms | 274 of 2,518 | 0.51 ms |

Start with the raw frames, refresh accounts and host samples linked from those joins. On the valley the forward
opaque median rose from 1.711 to 2.489 ms across the two cohorts. Surface present rose by 0.205 ms, chart
stages by 0.151 ms and MetalFX by 0.106 ms. At tick 314, submission 327 spanned 370.938 ms with 8.595 ms in
timestamped passes and 0.700 ms in MetalFX. On exit, submission 2089 spanned 84.310 ms with expensive Sun
outlines and height passes. These observations prioritize investigation. Recovery requires a matched
measurement on the critical path.

Repeat the shipping path on the built-in panel with the full authored inputs, WP20 admission, 120 Hz and 67%
output. Identify the loaded binaries, cooked roots, route bounds, selections, effective timings, observer,
power/thermal state and concurrent work. Use the existing capture-off and detailed observers. For
parent/candidate comparisons hold the request policy identical, using the existing forced 120 Hz launch when
the unforced rate change is absent. For a contaminated block, retain the evidence and repeat its control with
comparable host conditions. Compare within each take by submission ID and across takes by tick, interpolation,
drawn extent, tier and due work.

Profile all executed passes on the tail frames and the matched within-budget frames, with counts, p50/p95,
slowest ticks and GPU span. Reuse WP8's buffer joins for scene, MetalFX and trailing work. Account for
intervals by timestamp coverage, including overlap, queue waits and uncovered gaps with clock uncertainty.
Correlate individual missed targets to callback, request, both slots’ submissions, completion, retirement,
drawable and actual present in that same take. Report unmatched events. A common tick in a different observer
arm cannot identify the submission that occupied a slot. Do not sum pass percentiles or assign uncovered span
to a pass. If gaps dominate, narrow the missing interval with a targeted Metal trace or bracket before choosing
a shader change.

Rank work by repeatable time recoverable on missed deadlines, frequency, overlap, affected readers, risk to the
approved look and cost to implement. Test the leading explanation with a same-pose one-change experiment or GPU
counters that distinguish shader, geometry, attachment traffic and scheduling costs. Use the exit as a
cross-check. Record the owning code, numerical range and first repair WP10 can try. A correlation between long
spans and a pass or an unexplained residual needs another discriminating measurement.

## The candidate for the next sitting (WP10)

Implement the highest supported change at the [owning seam](../ARCHITECTURE.md#v1-frame-cost). Choose the
technique from the measured work. For fragment cost, trial eliminating redundant receiver samples or shading
invocations with the same coverage. For bandwidth, use the graph's last-reader information to fuse compatible
work or discard a transient attachment on tile. For a chart spike, batch due independent stages if the trace
shows dispatch overhead. For an exposure spike, test whether an existing producer can write the 1×1 texture
before its first reader, saving an encoder boundary. Charge every shifted read and write. For a repeatable
queue bubble, change preparation or encoding only where the joined timeline shows work becoming available late.
Preserve WP12 chart currency, graph dependencies, temporal history and the two in-flight slots. Use the
existing capability registry and Portable fallback for an Apple-specific change.

Follow [what earns a landing](#what-earns-a-landing). Compare the pinned parent and integrated candidate in
both orders, with separate capture-off cadence, detailed GPU and T2 image takes. Include both routes and each
affected recipe. Keep the approved scene, cooked assets, camera, rendering features, governor policy and
quality floors throughout. Report pass and whole-frame deltas, signed headroom, worst hitch and ordinary
deadlines. For a residual miss, rejoin its deadline, re-rank the remaining work, and implement the next
supported cut. A rejected trial earns zero and leaves the delivery item open.

**Candidate proof at the floor.** Prebuild the integrated release and run a capture-off cadence take on each
complete route at forced 67% output and requested 120 Hz, Apple tile, MetalFX, EDR and live governor. Use the
existing WP17 interval accounting from `4680422f5c42` or its integrated equivalent. A request-rate override is
permitted for this candidate proof and recorded. From the first route tick through the last, count actual present
calls by timestamp in each target interval, including targets with no callback. Every interval must contain
exactly one call. In the retained valley take, submission 194 crossed its request target by 8.7 μs. Its
requesting interval was empty, and its call served the following interval. At the warm-up boundary, the same
crossing serves the first measured interval if it contains only that call. Request lateness helps explain
an empty interval. [WP17 refresh account](../APPLE-PRESENTATION/DESIGN.md#full-screen-runs-at-60-hz-and-full-resolution-by-default)

The lead can batch these two takes in a reserved
candidate sitting for 1× smoothness after profiling and repairs. Drain already-running checkouts, tests and
compilers under the admission hold before quiet takes and verify process/load samples through each route.
Retain all attempts. Repeat host-only interruptions in comparable conditions. Route a frame-side miss back to
repair. Use GPU percentiles to guide the next trial and actual present calls to qualify the candidate.

Hand WP17 the integrated revision and executable SHA-256, reproduction commands, route hashes and bounds,
resolved settings, both raw ledgers, load traces and matched timing/image evidence. Extend the existing offline
cost checker with `full-refresh-candidate` and compact route-clock, interval and call inputs in the module's
fixtures. Independently reconstruct interval coverage from the route clock and call timestamps. Accept the
warm-up crossing when every measured interval contains one call. Reject an omitted target, an empty interval,
an interval with multiple calls, curtailed bounds, wrong settings or mismatched builds. Keep bulk traces in
the evidence folder. WP17 then runs fresh selection and unforced closing takes under its own rules and owns
registry promotion.

## Settling the 9 December candidate (WP11)

Added 22 December 2026 from the [22 December review](../NORTH-STAR.md#where-the-additions-come-from), item 3. WP10's commit `474f1d82a` skips parts of the mapped Sun lookup with a pyramid of
farthest depths. It reported 8.77 to 7.08 ms on the valley from runs that didn't take turns, and has waited since 9 December
for a cadence sitting. `2a54df887` has since landed an analytic bound for distant shadow that may already hold part of the gain.

The sitting decides whether full-screen 120 Hz holds. It never decided whether this change is worth having, so WP11 separates
the two. WP10 keeps its items for the 120 Hz goal and takes whichever lookup is on `main`.

**The trial comes first.** Rebuild the lookup on `main` and time it in turns before the image comparisons, because the timing can
end the work. The bound on `main` uses the largest depth a texel could hold. The pyramid reads the depths that were drawn, so it can
skip more, and it costs a pass each frame. Time the valley at dawn, because the water crossing's
[pairs](../../../.orchestrate/evidence/CLOUDS/crossing-light/lab/pairs/README.md) found the lookup dearest at a dawn Sun, and at its own
starting hour, 17.3 h, where the reported saving came from. Apple tile is the recipe that has to gain, because the Mac ships on it.

**Metal only.** The commit adds a compute pass and a texture to the forward shader wherever Sun shadows are on, Chrome included.
Chrome allows 16 sampled textures in a shader stage, and the fullest forward scenes
[already use all 16](../PUDDLES/DESIGN.md#single-texture-gpu-packing-and-chrome-webgpu-binding-fit). Without a view volume the change
makes 17, and the scene is refused. Paired timing can't show a gain in Chrome either, and
[a recipe is promoted only on a measured win](../../design/decisions/HARDWARE-NATIVE-ENGINE.md). So the pass, the binding and
the skip belong to the gather filters that `MappedSunFilter::for_main_view` picks off the browser. Chrome keeps the scalar filters with
the shader text, bindings and passes they have now. A Metal device opened with the browser's limits has the same 16, so there the parent's
lookup is drawn wherever the extra texture doesn't fit. No scene that opens today may be refused.

**What it touches.** Besides `wide_mapped_sun.wgsl` and `shadow.rs`, the commit edits the forward view bindings, scene preparation, the
frame graph, the render target, pass keys, frame statistics and the shader catalogue, and adds `shadow/distant_bounds.rs` and its
shader. `LIGHTING` WP18 and WP19 work in some of the same files, and
[whichever lands second](../ARCHITECTURE.md#rulings-for-the-first-release) takes `main` and repeats its image comparison.
WP10's checker, `scripts/showcase_cost_candidate.py` with its hook in `showcase_cost.py`, isn't part of WP11. It stays for WP10.
