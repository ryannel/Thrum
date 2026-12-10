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

Resume the unmerged `build/showcase-29afac37` checkpoint at `ccf6279a8b7a`. Its release captures
used `6212c6c7f46a`, layout `552bb1dfb470`, flythrough `fd863ed9a176`, held day `2f36f685474d`
and generation 1 of root `3e048177f1de58d8a1d1893bd035817be7027b18d1ea863f352450f4a7d6ef08`.
Recover its Chrome admission/export work, route clock, TAAU edge repair, reviewed scatter and eight
builder passes. Reconcile renderer changes with the versions landed by their owners.
[Builder handoff](../../../.orchestrate/evidence/SHOWCASE/WP8-handoff.md) ·
[Release build identities](../../../.orchestrate/evidence/SHOWCASE/WP8/integrated-release/fixed/builds.json)

Two steps remain for the five open items after APPLE-PRESENTATION WP24 and WP25, ATMOSPHERE WP21
and WP22, and APPLE-TILE WP18 land. Verify the integrated cook and storage allowance and run
`THRUM_MERGE_VERIFY=1 ./dev check` before the retake.

1. For WP8.1, WP8.3 and WP8.4, retake all six fixed stops on Apple Metal at headroom two, Portable
   Metal SDR and hardware Chrome SDR. Read the actual submitted disks, night depth and the foreground
   sphere at sunrise and twilight. Its base already intersects the terrain by 2.5 cm. Compare the
   contact shadow and adjacent ground on the same lit receiver. If the sphere still appears to float,
   correct the exit's authored contact cue and verify it at both stops on all three rows.
2. For WP8.2, WP8.3 and WP8.5, review the complete T2 realtime flythrough and held day at 1× on
   **each** release row in the WP8 sitting. Retain the full-rate dawn ridge at 345–346, dusk
   foreground at 915–917, distant Chrome scatter near 964 and 968, and the Portable first-light
   intervals. Join any perceived hitch to the submitted sequence, timestamps and load. The previous
   32.8–33.2 ms Portable gaps were measured during capture with Gemini running. Use the capture-off
   panel witnesses for claims about presentation timing.
   [Retained stills](../../../.orchestrate/evidence/SHOWCASE/WP8/integrated-release/fixed/README.md) ·
   [Retained motion](../../../.orchestrate/evidence/SHOWCASE/WP8/integrated-release/motion/README.md)

For the exit comparison, review the five failed Mac per-row thresholds, including the clear and hidden
Apple sunset differences that survive comparison to the prior checkpoint. Compare the layout and each
reviewed renderer change at matching stops. Once the full frames pass review and each moved grid has an
explained cause, use the [WP7 refresh](DESIGN.md#the-route-check-sees-a-missing-prop) at matching identity
and fixed thresholds. Require the cross-row comparison and separation controls to pass. Retain the
per-row deltas and old/new hashes with the build identity for each comparison. The linked comparison records commit `ccf6279a8b7a` and the cook, native executable and Wasm hashes used for those results. An unexplained difference stays open.
[Integrated comparison](../../../.orchestrate/evidence/SHOWCASE/WP8/integrated-release/exit-comparison.json)

For WP8.8, identify the integrated exit build and hash its exit layout and flythrough. For each row,
cite a culling receipt with that build identity and both hashes. Rerun the comparison on the release
for any row without a matching receipt.

| Release row | Required equality to Direct |
|---|---|
| Apple Metal and Portable Metal, each measured separately | Frustum, Occlusion and DirectControl match bucket-ordered Direct on every submitted exit flythrough frame. |
| Hardware Chrome | Default, Frustum and Occlusion match Direct at all six exit flythrough checkpoints. |

For each arm, including Direct, retain the manifest hash and generation reported by its draws alongside
the equality result. Both values must match the publication pinned by the release flythrough.

Carry WP8.6–WP8.10 and WP8.12–WP8.14 forward from the checkpoint at their measured revisions.
The two qualified ordinary-window Apple takes, both full-screen and startup records, the Chrome page
clock and the WP8.13 carry have separate receipts. Repeat a proof where integration changes the
behaviour it qualifies. Refresh the release-specific visual digest, exit record, README and maturity
ledger. WP12 and WP14 retain the two deferred terrain findings. Full-screen 120 Hz remains due after V1.
[Window pair](../../../.orchestrate/evidence/SHOWCASE/WP8/integrated-release/WINDOW-120.md) ·
[Full screen and startup](../../../.orchestrate/evidence/SHOWCASE/WP8/integrated-release/FULLSCREEN.md)

## WP18 Sunlight dims inside fog again on WebGPU's portable limits, and the forest river still draws in Chrome

The hourly `gpu-tests` check on the main branch fails until this merges. Follow [the receiver's choice](DESIGN.md#the-receiver-chooses-whether-it-reads-the-ground-band-wp18). Declare the WP18.2 test in `water-scene` and add it to the main tier, not the merge check. WP18.2's river is the one the forest declares, without standing film; the engine fix and the test are merged at `9c5e4276c` and the check passed there.

## WP15 Explore a forest river at sunset

Retain the bank and overlook takes with each viewer's resolved manifest and loaded product hashes from the same walk. [Forest design](DESIGN.md#the-forest-valley-after-the-v1-exit-wp15-to-wp17)

## WP16 Watch weather and wildlife change through a day in the forest

Use the bank viewpoint from WP15 for the [weather and time-lapse run](DESIGN.md#the-riverbank-weather-and-time-lapse-run). Supply the engine and game revisions, asset pins, camera and viewer edits with the native and browser launch instructions so the owner can repeat the transition.

## WP17 Run the finished forest at display refresh on Mac and Chrome

Before booking the sitting, use the retained Chrome trace and runtime counters to try the link from a canvas submission to a compositor presentation. Check the link on a fresh submission and on an opportunity where the presented counter held. Use the surface and display trace IDs as starting points. If that trace cannot distinguish a fresh scene from a repeated canvas frame, establish the link on a short capture-off Chrome run first. WP17 measures the finished forest in the sitting. [WP8 Chrome trace and runtime](../../../.orchestrate/evidence/SHOWCASE/WP8/integrated-release/visible-chrome/README.md)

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
