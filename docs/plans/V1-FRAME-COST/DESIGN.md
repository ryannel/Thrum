# Cost of the shipped V1 frame

After the second full-refresh sitting the owner directed “Optimise, keep 67%” and asked for a cohesive performance pass.
On the integrated release at `b8df49131`, the GPU span at 67% was 10.41/13.37 ms p50/p95 on the valley and
12.63/18.99 ms on the exit. Both missed ordinary 8.33 ms intervals with both frame slots occupied. Matching
1158×749, tier 2 and common ticks to the older witness puts +3.48/+3.22 ms in forward opaque on the two routes.
The poses and host conditions differed. WP1's held single-lookup control on the exit accounted for only
0.06–0.10 ms and its valley result changed sign with run order. WP2 rejected the 16 m outline change on look.
WP3's horizon-height reuse remains under review. WP5 identified mapped Sun visibility as the dominant measured forward cost to address.
WP6 repairs that lookup and measures how much time the shipping frame recovers.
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
calculation. WP5 compares that difference with the measured cost of the mapped Sun lookup. WP6 measures
the actual whole-frame return from the repair. WP1 and WP5 measure cost. WP2 contributes zero. Budget zero whole-frame gain from WP3.

| Apple tile at 67% output | Failed GPU span p50 / p95 | Recovery needed to reach 8.33 ms at p50 / p95 | Historical forward increase at common ticks | Planning case if that entire increase comes off the median span |
|---|---:|---:|---:|---|
| Bare valley | 10.41 / 13.37 ms | 2.08 / 5.04 ms | 3.48 ms | 6.93 ms, with 1.40 ms of median headroom |
| Populated exit | 12.63 / 18.99 ms | 4.30 / 10.66 ms | 3.22 ms | 9.41 ms, still 1.08 ms over |

WP6 targets the mapped Sun visibility lookup. WP7 targets the remaining critical work, provisionally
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

Resume from the unmerged `build/v1-frame-cost-wp5` checkpoint `c3363b762ee8`. It holds the residual
evaluator and compact fixture for the reviewed WP3 redraw parent. WP7.1, .2, .4 and .5 have builder passes
on that release. Keep those receipts as the control. The Sun blocker-read trial earns zero. Extending the
offline residual check must retain the original control and verify the *candidate* release, shaders, actual
horizon redraw, cooked roots, workload and matched arms separately. Reuse visual or Portable evidence only
where the release inputs and submitted views still match. The candidate gets fresh comparisons everywhere
its execution changed. [WP7 handoff](../../../.orchestrate/evidence/V1-FRAME-COST/WP7-handoff.md)

| Complete governed Apple tile route | Lighter repeat GPU p50 / p95 | GPU reduction to reach 8.33 ms at p95 | Ordinary capture-off slot / encode-submit misses |
|---|---:|---:|---:|
| Valley | 7.345 / 8.712 ms | 0.382 ms | 29 / 0 |
| Exit | 7.380 / 10.015 ms | 1.685 ms | 103 / 46 |

The first repeats overlapped heavy builder load. The lighter repeat also had other work running. At exit tick
69 a request arrived 7.60 ms before its deadline. Policy and extent coordination took 4.027 ms and encoding
4.350 ms, or 8.377 ms elapsed before submission. The adjacent GPU spans were 9.726 and 7.749 ms. A worker
stage includes preemption, deliberate pacing and driver waits. Its wall time sizes the deadline problem.
Scheduled CPU and the wait breakdown determine what to move or remove. GPU and CPU clocks overlap.

**Build the owners together.** APPLE-PRESENTATION WP20 reduces repeat policy work and isolates the saved
WP17 host admission change. APPLE-TILE WP16 reuses stable command preparation and moves independent recording
off the critical thread where the Metal path wins. ATMOSPHERE WP16 amortises chart and reflection work at
WP12 currency. They build against the reviewed redraw path in separate files, with no dependency on the
unmerged evaluator. Each compares an unchanged parent with its repair on both full routes under comparable
load and records work removed, waits, spread, downstream costs and any unresolved return. Shared observation
points retain the same clocks on parent and fix. [Ownership and integration order](../ARCHITECTURE.md#v1-frame-cost)

**Budget the GPU remainder by submission.** The loaded valley spent 1.055 ms at the median on charts and reflection.
In the lighter exit account, forward opaque, temporal exposure and surface present took 2.839, 1.579 and 1.146 ms respectively at their individual p95s. At integration, rank those producers,
their consumers and uncovered GPU intervals on the *same submissions* that put span over budget. If the chart
and encoding work leaves either route short, WP7 builds the remaining repair under the module's existing
cross-owner ruling. For example, reuse shared forward preparation or coalesce redundant exposure/output
traffic when the timed graph and its last readers permit. Choose the set that covers the measured remainder
on both routes, account for work moved across passes, keep luminance history and MetalFX/EDR output intact,
then repeat the combined comparison. A component saving alone cannot close WP7.
[Per-take pass accounts](../../../.orchestrate/evidence/V1-FRAME-COST/WP7/governed-account.json)

**Under builder load**, keep load, thermal and scheduler samples with each pair. Judge invalidation and
currency tests, execution counts, GPU work removed, scheduled CPU, slot ownership, present accounting and
matched deltas outside repeat spread. On the integrated release repeat complete governed capture-off and
detailed parent/fix takes in both orders at 67%, 2316×1497, with the shipped governor, MetalFX and EDR.
Pin admission on both sides when measuring renderer-only return. Compare the original redraw host against
the complete candidate for the combined return. Follow actual tier and drawn extent, and repeat comparisons
at fixed equal workload where they differ. Include the affected Portable rows under the existing landing
rules. Use the capture-off arm for ordinary interval counts and the detailed arm for stage attribution.

For each route report signed headroom (8.33 ms less the whole-route GPU p50 and p95), CADisplayLink
target-to-present timing, worst hitch, misses by cause and repeat spread. Link the occupying submission's
GPU completion, observed retirement and next slot admission, and link the requesting worker's policy,
command finish, submit, drawable and actual present to its deadline. Keep clock uncertainty, unmatched
events and loaded outliers visible. Replace a drifted comparison block with its control. Close WP7.3 only
when comparable repeated routes show positive frame-side headroom at both percentiles and resolve the
reproduced ordinary slot and encode/submit misses. Identify independent host delays from their timestamps.
If a frame-side loss repeats or the evidence cannot resolve the original miss pattern, WP7 stays open. Give no recovery
credit to a load change, addition of per-pass percentiles, or the sum of overlapping CPU and GPU savings.

**In the lead-run quiet sitting**, APPLE-PRESENTATION WP17 establishes the absolute full-refresh cadence,
served/missed interval counts and present timing used for scale selection. The lead pauses builders and
checks for competing Metal jobs in the measurement window. WP4 supplies the integrated release and its
under-load headroom and tail account first. WP17 tests eligible steps down to 67% and takes two unforced
closing runs per route at the selected step. Keep loaded headroom, miss counts and observed tail spans
labelled by host conditions. Use the sitting’s own receipts for quiet-machine figures.
[WP17 sitting and selection rule](../APPLE-PRESENTATION/DESIGN.md#reaching-the-full-refresh-at-full-screen-wp17)

Keep the saved parent verifiable with `--check-cost residual`. Extend its Mac and Chrome receipt checks
to verify the candidate pairs for each affected recipe, or the release identity and selection that
exclude it. Add `--check-cost frame-headroom` to the same offline evaluator for WP7.3. Recompute route
coverage, GPU distributions and signed headroom from completed candidate submissions, and ordinary miss counts
from capture-off refresh rows. Require both comparison
orders and join every claimed resolution to its submission and deadline. Exercise the saved parent alone,
an omitted exit order and a falsely relabelled slot miss as failing inputs. The reviewer checks the
attribution of contention and the actual code path against the raw account.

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
