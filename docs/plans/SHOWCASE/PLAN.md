# SHOWCASE plan

WP10 supplies the retained textured exit for WP8 to review on both Mac recipes and in hardware Chrome.
WP8 closes G7 and V1. WP12, WP13 and WP14 are parked after the exit.

Use the [done-when file](DONE.json) for each package's criteria and the [module list](../ARCHITECTURE.md)
for its interfaces. Before building, read the [mechanisms](DESIGN.md#mechanisms),
[limits](DESIGN.md#limits-for-every-work-package), [proof and builder handoff](DESIGN.md#proof-and-builder-handoff)
and [exact baselines](../ARCHITECTURE.md#exact-baselines). Previous decisions and reviews are in the [log](LOG.md).

## Open for the human

- Assumption: agent reviews and records from the built-in display close the exit under brief decisions 2 and 4.
- Assumption: the exit has 8,500 desert props and 1,500 drifting hot-air balloons. Prop detail is sized for the Mac's 120 Hz interval at 1920×1080. Chrome's frame time is recorded separately.
- Assumption: MetalFX, EDR and the quality governor remain part of the exit, with the paired proof from APPLE-PRESENTATION WP11.
- Assumption: all three rows share the publication, layout, route and controls. The exit record identifies each row's texture variant, reconstructor and display range. Apply the [row comparison criteria](DESIGN.md#what-the-three-rows-are-held-to-wp75).
- Assumption: WP8 judges real-time stutter at 1× in the quiet sitting and resolves the identifiable late frames carried from WP7.
- Assumption: the exit record takes the iPhone simulator's status from the modules that proved it.

## WP5 The valley is populated: 10,000 props drawn from cooked meshes, 1,500 of them adrift, on Mac and in Chrome: done

[review](../../../.orchestrate/evidence/SHOWCASE/WP5-review.md)

## WP6 The populated valley is culled on the GPU with no pixel changed, on Mac and in Chrome: done

[review](../../../.orchestrate/evidence/SHOWCASE/WP6-review.md)

## WP9 From the lookout at sunset the ground runs to its rim with no bright band along it, and at the sunrise stop the sphere and the rock cast long shadows: done

[review](../../../.orchestrate/evidence/SHOWCASE/WP9-review.md)

## WP7 One command runs the same showcase on the Mac's Apple recipe, on its portable recipe and in Chrome, and each run says exactly what it ran: done

[review](../../../.orchestrate/evidence/SHOWCASE/WP7-review.md)

## WP11 The exit scene draws its own terrain west of the lookout, and its props, balloons, Ground weather and setting Sun follow it: done

[review](../../../.orchestrate/evidence/SHOWCASE/WP11-review.md)

## WP10 The retained textured exit passes its layout, binding, comparison and culling checks

Resume the retained textured checkpoint on `build/showcase-960859df` at `381164862ff3`, generation 1
of `3e048177f1de58d8a1d1893bd035817be7027b18d1ea863f352450f4a7d6ef08`. Carry forward the
builder's proofs for WP10.1 and WP10.4–WP10.6. Use the successful locked Chrome retry for WP10.6.
Verify those four items and the branch checks before handing WP10 back for merge and review.
[Builder handoff](../../../.orchestrate/evidence/SHOWCASE/WP10-handoff.md) ·
[Selected build's receipts](../../../.orchestrate/evidence/SHOWCASE/WP10/retained-current/README.md)

## WP8 The showcase passes review on the Mac and in Chrome, its motion on the built-in display is on record, and the V1 exit record is written

Resume `build/showcase-f70e1611` at `ed06237cfac9`. Its eight builder passes, Chrome admission and
export repairs, route witnesses and day sweep are in the checkpoint. Reconcile that work with the
landed owner fixes and current plan. The generation-1 cook, evidence by item and remaining five
claims are in the [WP8 handoff](../../../.orchestrate/evidence/SHOWCASE/WP8-handoff.md).

Wait for **all six owner work packages to be Done** before requesting the follow-up sitting. On the
integrated release, verify the cook and evidence storage allowance and run `THRUM_MERGE_VERIFY=1 ./dev check`.
Retake the six stops on Apple Metal, Portable Metal and hardware Chrome ahead of the sitting. With
other builders paused in the sitting, review the complete Portable and Chrome
flythrough and held day at 1×, including the distant edges and both low-Sun windows. Take WP8.6 twice at
the ordinary unforced window settings on the awake built-in display. The release identity, OS-reported
intervals for every submission, route positions and load belong with those capture-off takes.
[Motion on the built-in display](DESIGN.md#motion-on-the-built-in-display)

WP10’s culling receipt is historical. It covers layout `e97c2b1981d4`. The resumed WP8 checkpoint
uses layout `552bb1dfb470` with the same flythrough, cooked root and generation.
[WP10 receipt](../../../.orchestrate/evidence/SHOWCASE/WP10/retained-current/culling-build-layout-route.json) ·
[WP8 checkpoint receipt](../../../.orchestrate/evidence/SHOWCASE/WP8/culling-integrated/build-layout-route.json)

For WP8.8, identify the integrated exit build and hash its exit layout and flythrough. For each row,
cite a culling receipt with that build identity and both hashes. Rerun the comparison on the release
for any row without a matching receipt.

| Release row | Required equality to Direct |
|---|---|
| Apple Metal and Portable Metal, each measured separately | Frustum, Occlusion and DirectControl match bucket-ordered Direct on every submitted exit flythrough frame. |
| Hardware Chrome | Default, Frustum and Occlusion match Direct at all six exit flythrough checkpoints. |

For each arm, including Direct, retain the manifest hash and generation reported by its draws alongside
the equality result. Both values must match the publication pinned by the release flythrough.

Carry the other checkpoint receipts forward with their build identities and repeat affected evidence
where integration changes its subject. Retain the prior Chrome callback, full-screen and startup
records at their measured revisions. Update the
digest, README and maturity ledger with the final independent review and outstanding device evidence.
WP12 and WP14 retain the two deferred terrain findings. Full-screen 120 Hz remains due after V1.

## WP12 From the lookout the cliff and banks to the west read as weathered desert rock, by day and at dusk

Parked until the lead takes up the hard visual work. Read [the west view's rock](DESIGN.md#the-west-views-rock-wp12-and-wp13)
and [WP11's third review](../../../.orchestrate/evidence/SHOWCASE/WP11-review.md) first. Write WP12.1's
research record and select a technique before changing any land. Judge the whole frame before any part of it.
Log the GPU time at `sunset-sun` before and after on both Mac recipes, with the load. Calibrate nothing and
run no culling command: WP13 does both.

## WP13 The exit's row comparisons and culling receipts are retaken on the reshaped rock's root

Parked with WP12. Follow WP10's calibration and culling steps on the root WP12 shipped, and bring the maturity
ledger's note of the west rock defect up to date.

## WP14 The near slope reads as stony desert ground throughout the ordinary departure on both Mac recipes and in hardware Chrome

Parked after WP8 with the west-rock work. WP14.1 and WP14.2 carry the former WP10.2 and WP10.3
inspections in full. Judge the whole ordinary departure at playback size first on each row.
[Design and trial result](DESIGN.md#readable-scatter-and-balloons-wp10) ·
[Retained three-row evidence](../../../.orchestrate/evidence/SHOWCASE/WP10/final/README.md)
