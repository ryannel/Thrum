# V1 frame cost plan

## Open for the user

- Assumption: Chrome matches the Mac’s 67% pixel workload by using the same output dimensions for its canvas. Its shipped output scale remains 100%.
- Assumption: “Lands cheaply” gives horizon reuse one focused repair and comparison. If either the contracts or integrated non-regression remain unresolved, restore redraw and assign zero recovery.
- Assumption: If the shadow search’s saving lands, it lands on the Mac only, and Chrome keeps today’s search. Chrome’s fullest scenes have no texture slot left for it, and a gain there can’t be timed in turns.

## WP1 The cost of both routes is accounted for on all three V1 rows at the 67% workload: done

[Baseline review](../../../.orchestrate/evidence/V1-FRAME-COST/WP1-review.md)

## WP2 The largest affordable saving is tried in the module that owns the work: done

[16 m Sun outline trial review](../../../.orchestrate/evidence/V1-FRAME-COST/WP2-review.md)

## WP5 The cost of mapped Sun visibility is measured on both Apple routes

Resume from `build/v1-frame-cost-wp5` at `02f1b11bdfba`. Close from the exact-phase historical receipts and the completed stock/bypass pairs on the pinned integration. Record the two repeat values per route and what they establish about ATMOSPHERE’s receiver lookup. A compact fixture can be extracted from these receipts if cheap. Per-draw Metal replay and exact attribution of the historical increase are retired. The roughly 46 GiB of Metal traces under `tmp/v1-frame-cost/wp5/` may be discarded. [Builder handoff](../../../.orchestrate/evidence/V1-FRAME-COST/WP5-handoff.md) · [Measurement and limits](DESIGN.md#forward-regression-first)

## WP6 A cheaper mapped Sun lookup preserves the approved look and shows its whole-frame return

Repair ATMOSPHERE’s mapped Sun visibility lookup for the ordinary, compacted and cooked opaque draws. Compare the shipping parent and repaired frame on the complete governed Apple tile valley and exit routes at the 67% output floor. Credit the whole-frame return measured on each route and carry its remaining deficit to WP7. [Repair and visual cues](DESIGN.md#forward-regression-first)

## WP3 Horizon reuse earns its scoped saving or the shipped frame redraws the layer

For the one retention attempt, compare repaired reuse with pre-trial redraw on the same WP6 integration. The control bypasses reuse bookkeeping. Verify submitted readback and per-slot storage on the shipping choice. [WP3 findings](../../../.orchestrate/evidence/V1-FRAME-COST/WP3-review.md)

## WP7 The residual comparison records what can land at 67% output

Close on the existing WP7.1, .2, .4 and .5 passes at checkpoint `3ae249583`. The qualified replay
earns zero whole-frame gain. Land runtime source only where the existing evidence shows
non-regression against the parent and byte-identical matched stills. Otherwise land the tooling,
fixtures and evidence and keep the source on `build/v1-frame-cost-wp5` for WP8.
[WP7 closeout and replay](DESIGN.md#combined-frame-repair-at-67-wp7)

## WP4 WP17 receives the integrated frame and its measured cost on both routes

Hand WP17 the six-row comparison on the shipping release, including measured repeat spread on
both Apple tile routes, signed 67% headroom and remaining misses. Both Mac Portable routes and
both Chrome routes exhausted their three replacement attempts. Retain their per-order accounts
and give WP8 the unavailable rows, host traces and attempt records. WP17 owns the quiet
full-refresh sitting and scale selection.
[Reviewed attempts](../../../.orchestrate/evidence/V1-FRAME-COST/WP4/recheck/repeat/README.md) · [Integrated handoff](DESIGN.md#integrated-handoff)

## WP8 Both routes have a measured outcome for the 8.33 ms tail at 67% output

After WP4, diagnose the same-binary order effect, then join native buffer commits to GPU starts
on the tail and trace the first-order exit deadlines. Allow three attempts for the Apple tile tail, including
those diagnostics and at most one supported repair. Close on both-order headroom and resolved exit
misses, or on stopping evidence with the measured shortfall. Diagnose and fix the Mac Portable
launch mismatch recorded by WP4. Measure the four outstanding Mac Portable and Chrome repeat
spreads when host conditions allow. The 1 December sitting used WP4. WP9 takes up the remaining Apple tile tail.
[Attempts and stopping rule](DESIGN.md#run-order-and-the-frame-time-tail-wp8)

## WP9 The valley GPU tail has a measured repair target at 67% output

Begin immediately after `SHOWCASE:WP8` closes V1. Start with the 1 December per-submission joins and WP8’s stopping record. Profile the repeated valley tail against matched in-budget work, check the exit, and isolate the first cost worth removing. [Tail attribution](DESIGN.md#the-1-december-gpu-tail-wp9)

## WP11 The Sun shadow search either lands with its saving or is dropped

Ahead of WP10, which stays blocked for full-screen 120 Hz. Fetch `474f1d82a` from
`/Users/ryannel/Workspace/thrum/tmp/branch-archive/worktree-branches-2026-12-12.bundle` or `origin/build/v1-frame-cost-wp9`.
Expect conflicts in `wide_mapped_sun.wgsl` and `shadow.rs`. Carry over the lookup and leave WP10’s checker behind. [Design](DESIGN.md#settling-the-9-december-candidate-wp11)

## WP10 An integrated Apple tile release serves every 120 Hz interval on both routes at 67% output

Start from `main` with whichever Sun lookup WP11 left there, not from the lookup in `474f1d82a`. Take only the
`full-refresh-candidate` checker from that commit: `scripts/showcase_cost_candidate.py` and its hook in `scripts/showcase_cost.py`.

Implement the measured repair, reprofile the integrated release and follow the remaining bottleneck until both complete routes serve every interval at the floor. Give WP17 the qualified revision, build and receipts for its fresh sitting. [Repair and candidate proof](DESIGN.md#the-candidate-for-the-next-sitting-wp10)
