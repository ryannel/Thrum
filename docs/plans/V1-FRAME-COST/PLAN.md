# V1 frame cost plan

## Open for the user

- Assumption: Chrome matches the Mac’s 67% pixel workload by using the same output dimensions for its canvas. Its shipped output scale remains 100%.
- Assumption: “Lands cheaply” gives horizon reuse one focused repair and comparison. If either the contracts or integrated non-regression remain unresolved, restore redraw and assign zero recovery.

## WP1 The cost of both routes is accounted for on all three V1 rows at the 67% workload: done

[Baseline review](../../../.orchestrate/evidence/V1-FRAME-COST/WP1-review.md)

## WP2 The largest affordable saving is tried in the module that owns the work: done

[16 m Sun outline trial review](../../../.orchestrate/evidence/V1-FRAME-COST/WP2-review.md)

## WP5 The increase in forward opaque time is traced to its cause on both routes

Start with the earlier 67% sitting, the optimized witness pair and the failed WP17 release. Bisect the relevant commits, then reproduce the difference at the same submitted poses with per-pass and per-draw GPU timings. Carry the measured explanation through current main. [Regression design](DESIGN.md#forward-regression-first)

## WP6 Both Apple routes show the result of the regression hunt on the shipping frame

Measure the owner repair and its whole-frame return. If WP5 attributes the full historical increase to reproduced conditions, WP6 can record zero code recovery once both complete governed Apple routes show headroom at 67%, with tails accounted for and no repeatable frame-side miss. [Recovery budget](DESIGN.md#recovery-budget-on-the-m3-max)

## WP3 Horizon reuse earns its scoped saving or the shipped frame redraws the layer

For the one retention attempt, compare repaired reuse with pre-trial redraw on the same WP6 integration. The control bypasses reuse bookkeeping. Verify submitted readback and per-slot storage on the shipping choice. [WP3 findings](../../../.orchestrate/evidence/V1-FRAME-COST/WP3-review.md)

## WP7 Both routes cover the remaining frame cost at 67% output

Use receipts for the horizon path WP3 selected, taking a fresh whole-route account wherever coverage is missing. Trace ordinary missed intervals and tails even if the medians fit. Repair a reproduced deficit in its owner and reconcile the result against the failed sitting's 2.08 ms valley and 4.30 ms exit median deficits.

## WP4 WP17 receives the integrated frame and its measured cost on both routes

Repeat the matched six-row comparison. A reproducible frame-side deficit on either Apple route requires another scoped repair before the handoff. WP17 retains the scale decision and its full-refresh sitting. [Integrated handoff](DESIGN.md#integrated-handoff)
