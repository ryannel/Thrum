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

## WP6 The owning module removes the cost identified by the regression hunt

Prove the isolated repair in the draws WP5 identified and measure its whole-frame return with the shipped features on. A full recovery of the historical forward increase would cover the valley median deficit and leave 1.08 ms on the exit. [Recovery budget](DESIGN.md#recovery-budget-on-the-m3-max)

## WP3 Horizon reuse earns its scoped saving or the shipped frame redraws the layer

Resolve the submitted readback, per-slot storage and unmatched pairs from review in the bounded disposition above. Credit only measured integrated savings. [WP3 findings](../../../.orchestrate/evidence/V1-FRAME-COST/WP3-review.md)

## WP7 Both routes cover the remaining frame cost at 67% output

Use the measured remainder after WP6 and the WP3 decision. Repair the limiting work in its owner. The combined target relative to the failed sitting is at least 2.08 ms of median GPU span on the valley and 4.30 ms on the exit. Follow ordinary missed intervals and tails to their cause even if the medians fit.

## WP4 WP17 receives the integrated frame and its measured cost on both routes

Repeat the matched six-row comparison. A reproducible frame-side deficit on either Apple route requires another scoped repair before the handoff. WP17 retains the scale decision and its full-refresh sitting. [Integrated handoff](DESIGN.md#integrated-handoff)
