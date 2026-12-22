# RENDER-2D log

- 2026-11-13 Planned from the lead's task, "Plan module RENDER-2D. It needs: SHOWCASE, APPLE-TILE, CONTENT-LOOP"
  (row 18 of the module list); no words of the owner's were passed on, so the design quotes the owner's page of
  10 November. Five milestones replace the brief the module list carried, whose text is in git
  (`git show 54ab55bb:docs/plans/ARCHITECTURE.md`). M1 waits on `SHOWCASE:M8`, `APPLE-TILE:M12` and
  `EFFECT-GRAPH:M3`; M4 on `CONTENT-LOOP:M3`; M5 on `SIM-2D:M1`.
- 2026-11-13 Planner's decisions, all four left to the planner by that brief. Order is sorted rows on the CPU with
  a band against jitter, not depth. No reconstruction: a 2D scene is drawn at the surface's pixel size. Values
  above white are kept and handed to the output half; SDR clips, and the EDR look is not judged here. Text shares
  the path as rows: a glyph is a frame, and `GAME-UI` runs the pass at its own stage.
- 2026-11-13 Planner's decision on the asks of other modules. The module list said each ask "becomes a milestone
  of that module", and `CONTENT-LOOP`'s design says the same of the sheet product. The owner's 10 November task
  also said "Don't change V1 modules' plans", and builders are on those modules now. So the three asks this module
  needs are built by its own builder after V1, under seam rulings in the module list, as `CREATOR` M2 and
  `CONTENT-LOOP` M2 were. No V1 module's design, plan or done-when file changed. It is an assumption in the plan.
- 2026-11-13 Planner's probe, in [the evidence folder](../../../.orchestrate/evidence/RENDER-2D/planning-probe.md). Coverage
  sampling equals the exact box filter at every scale of 1 or more, to rounding error, while nearest sampling
  makes a texel 2 or 3 pixels wide by turns at a scale of 2.37. Ordering 10,000 rows costs 71 µs natively. All
  256 sRGB codes survive the half-float target. None of it ran on a GPU; M1 and M3 repeat it there.
- 2026-11-13 Planner's findings in the code. `FrameHost` holds one prepared 3D scene and its scene source returns
  a 3D view, so choosing a scene kind is a change to the host, not a flag. Both tone operators alter colours
  below white and the 8-bit output is dithered, so authored sprite colours need a display-referred transfer. The
  contribution seam's `rebuild` is given the 3D forward pass's layouts, so residency needs a leases-only form in
  a 2D scene. The iOS shell is tied to the V1 game, so the simulator is reached through a scene selection there.
- 2026-11-13 Researched: Bevy's sprite renderer (`bevy_sprite_render` 0.18.1, which breaks a batch at each image
  change), Godot's batching guide, Hargreaves on premultiplied alpha, d7samurai's antialiased point sampling, and
  WebGPU's limits table. No primary source was found for how Celeste, Vampire Survivors or Halls of Torment draw.
- 2026-11-13 Checks: the done-when file passes the loop's validator; every check was run by hand except the
  verifier and each fails, as it should before the work exists. The verifier items were not dry-run, because the
  GPU is shared.
- 2026-11-13 The design has not been reviewed. No builder starts until a design review returns Design Approved.
  The reviewer should also read the seam rulings in the module list, which this design depends on.
- 2026-11-13 [Design review](../../../.orchestrate/evidence/RENDER-2D/design-review.md): changes requested, two Must Fix findings
  and two Suggestions. The planner resolved all four in the entries below.
- 2026-11-13 Must Fix `sort-band-does-not-prevent-reversals`. The band held around each row's own sort value is
  gone: two rows that travel together use it up and then swap freely, as the review's trace shows. The order is
  now one list kept from tick to tick, in which two near rows exchange only when one has passed the other by more
  than the band. The design states what that guarantees, with the argument, and what it does not: rows that are
  not neighbours in the list can be further out of order through a chain, and no total order avoids that without
  exchanging a pair that has not passed. M2.2 now claims the exact order alone, M2.13 is new and claims the rule,
  M5.3 measures the crowd and no longer rests the guarantee on a trace, and M5.6 also asks that a clearly lower
  body is in front.
- 2026-11-13 Planner's probe 4, in [the evidence folder](../../../.orchestrate/evidence/RENDER-2D/planning-probe.md#4-does-a-kept-order-with-a-band-stop-reversals-and-what-does-it-cost).
  The rule held on the review's pair and on 144,000 ticks of random motion, where the old band failed 2,805 times.
  It first put the band between every two rows; in a packed crowd of 10,000 that left 1.2% of overlapping pairs
  more than a band out of order, growing with the crowd, so the rule applies the band to near rows only (0.04%).
  Researched: no published source for hysteresis in sprite order was found; shipped advice stops at a tie-break.
- 2026-11-13 Must Fix `c07-no-reconstruction-exception-unresolved`. C07 and the hardware-native frame contract now
  name two forms of the frame contract, full for every view of a 3D scene and no reconstruction for a view of a 2D
  scene, with a provider asked for a 2D scene refused by name. Seam ruling 1 in the module list states it, with
  the frame runtime as producer and `APPLE-PRESENTATION`'s registry and governor as consumer. No 3D view's
  obligations changed. M1.2 now also checks that no reconstructor is resolved, and M1.3 the refusal. The current
  design hashes in the maturity ledger were refreshed for the changed contract file.
- 2026-11-13 Both Suggestions taken, because each removes a wording a reviewer could fail a correct build on.
  M3.1 retains a pixel figure and a weight figure, measured apart, and M3.2 and M3.7 test the weight. M1.2 names
  the scene with no contribution, and M1.3 and mechanism 1 say what a contribution adds.
- 2026-11-13 The revised design has not been reviewed. No builder starts until a design review returns Design
  Approved. The reviewer should also read C07's new paragraph and seam ruling 1, which the design depends on.
- 2026-11-14 Owner: "Let's move the 2d engine side of things to before v1 and decouple them. But we don't want to start working on the swarm game till v1 lands." M1 no longer waits for `SHOWCASE:M8` or
  `APPLE-TILE:M12`; it waits for `EFFECT-GRAPH:M3` (the after-opaque stage it refuses) and
  `APPLE-PRESENTATION:M3` (the reconstruction a 2D scene declares none of). M4 waits for `CONTENT-LOOP:M1`, not
  M3: a sheet uses the lease and the publication, both M1's. No item changed. The design now says the rulings
  are built on what the owning modules have landed, and that the iPhone app for a second game is `GAME-UI` M6.
  It needs a design review.
- 2026-11-19 M1 adds a sprite scene half to the existing frame host and selects it from the V1 game on Mac and web.
  Both Metal recipes passed submitted-pixel, resource, admission and lifecycle checks. The V1 3D graph control
  matched its starting snapshots. Chrome matched the CPU rasterizer before and after resize and device replacement.
  The four fixed Metal stills and two release timing takes per target are in the [M1 evidence](../../../.orchestrate/evidence/RENDER-2D/M1.md).
  Chrome's sprite median crossed one timestamp step from 1080p to full backing size. The record flags both takes.
- 2026-11-19 M1 review follow-up. The native sprite launch refuses traced geometry and explicit 3D shadows.
  On Metal, upload and simulate projected the known world point to the submitted sprite pixel with a displaced view.
  The cost checks accepted both retained target records and rejected missing build, storage and load observations.
  Timing excursions are still reported without failing a complete record. [Evidence](../../../.orchestrate/evidence/RENDER-2D/M1.md#review-follow-up)
- 2026-11-19 M1 named-refusal follow-up. Sprite startup identifies each rejected content option on Mac and
  Chrome. A Mac release capture reproduced the silent acceptance of explicit shadow maps and the rebuilt
  launch refused that request by name. All 19 Mac startup probes refused before submission, and the Metal
  scene admission and contribution checks passed. [Evidence](../../../.orchestrate/evidence/RENDER-2D/M1/launch-refusals.md)
- 2026-11-19 M1's native sprite launch refuses enabled native witness selections by name. Release checkpoints
  rejected all eight selections before submission on both Metal recipes, and the launch regression and Metal
  scene checks passed. [Evidence](../../../.orchestrate/evidence/RENDER-2D/M1/launch-refusals.md)
- 2026-11-19 M2 maps V1 tick publications to slot-indexed sprite poses and keeps overlap order across ticks.
  The sprite pass uses eight sheet slots and one draw, with frame rows, tint, flash and additive blending.
  Metal readback checks passed for pose and animation, exact and retained order, changed-row uploads and the
  CPU blend oracle. The V1 field drew 10,000 world rows and two frame rows with one draw and no drops on
  Metal and Chrome. The 22-second Chrome realtime capture showed the cyan sprite staying in front of the
  purple sprite through the crossing, with fractional-alpha motion and zero world-clock overloads.
  The [M2 evidence](../../../.orchestrate/evidence/RENDER-2D/M2/README.md) includes both realtime sequences,
  two release cost takes per target, and tripwires observed under load.
- 2026-11-20 M2.9 now extracts adjacent poses from the tick page when Chrome misses a publication.
  Metal readback verified the pose pair and the committed-pose fallbacks after rewind and slot reuse.
  Chrome replayed the original crossing and verified a 22-second realtime take against hashes saved
  before the browser spool write. The [evidence](../../../.orchestrate/evidence/RENDER-2D/M2/chrome-realtime-adjacent/inspection.md)
  includes the crossing, elapsed-time playback and the download-integrity control.
- 2026-11-23 M3 adds coverage filtering, linear-light box mips with per-frame gutters, and tile edge ownership
  to the one sprite pass. Both Metal recipes preserved authored SDR bytes at whole-number scales. In the retained
  scene-linear sweep, the largest colour error was 0.00298 and the largest single-texel area error was 0.01363
  output pixels. Both sampling controls had greater colour error at each fractional scale.
- 2026-11-23 M3's window proof matched the aligned card at all three Retina sizes and at the first presented
  extent after resize. Chrome matched both CSS grids before and after resize at DPR 1 and 2 and measured
  the same 0.01363-pixel weight bound. The original engine taps verified six Metal and eight Chrome motion
  takes. The [M3 evidence](../../../.orchestrate/evidence/RENDER-2D/M3/README.md) includes the full frames,
  native-size crops, playback and source submission hashes.
- 2026-11-23 M3.11 passed in the shared exact-image run on main at `d1ef5f918792`, which includes
  the M3 source at `e764c0ea7f34`. The verifier passed both Metal matrices and all four Chrome captures
  after APPLE-PRESENTATION M14 refreshed the references for the corrected spatial mip bias.
  [Coverage receipt](../../../.orchestrate/evidence/RENDER-2D/M3/exact-images-covered.json) ·
  [Verifier record](../../../.orchestrate/evidence/RENDER-2D/M3/exact-images-d1ef5f918-record.json)
- 2026-11-23 M3 diagnosis of [review 1](../../../.orchestrate/evidence/RENDER-2D/M3-review.md). M3.8 and
  M3.10 exposed a conflict in the design. Exact box coverage shifts the SDR contrast of the one-texel stripes
  and checker at 1.5× even with constant integrated scene-linear weight. Both targets show it. The lead
  assumes visible pulsing during an ordinary scroll is a defect at the owner's shipped-game bar. PLAN.md
  records that assumption. The atlas and camera findings describe two independent gaps in the proofs.
- 2026-11-23 M3.1 replaces the box-error qualification with a review of the bounded box-and-tent sampler.
  A CPU sweep integrated the original card's two reds through the kernels at 64 phases per axis. At 1.5×,
  the stripe's within-period SDR red standard deviation ranged from 52.7 to 93.7 codes with the box and
  from 30.5 to 36.7 with the proposed filter. The checker went from 39.8–78.0 to 12.9–13.5. This models a
  smaller swing and a softer pattern. The real-time and still inspections decide whether both are acceptable.
- 2026-11-23 M3.2 and M3.7 retire the retained Metal and Chrome weight thresholds. Both now check the
  submitted motion of a fixed marker under the same camera sweep, with a frozen-view control. The original
  Chrome coverage grid moved copies of the sprite while leaving the camera fixed. M3.7 keeps the DPR and
  resize checks.
- 2026-11-23 M3.4 now requires four contrasting neighbours on the same uploaded page at every tested mip.
  The source grid surrounded frame 4, while the packed shelf placed it against the left page edge. The outline
  and shared-edge checks still cover both sheet kinds.
- 2026-11-23 M3.8 and M3.10 now judge visible contrast stability and retained detail in the original stripes
  and checker at normal playback size and speed, with the original seams, outlines and capture matrix.
  M3.9 replaces the one-output-pixel transition limit with a fixed-view check for legible fine marks and
  clean edges. M3.3, M3.5, M3.6 and M3.11 retain their exact checks.
- 2026-11-23 Diagnosis validation. The documentation check passed. The item dry run exercised the existing
  native test commands for M3.2–M3.5. The window, browser and exact-image checks reached the dry run's
  45-second limit. The revised sampling and submitted-camera proofs are for the M3 build.
- 2026-11-23 Trimmed the plan to current milestones and open assumptions. The M1 handoff pointed to the
  existing shell and capture routes and introduced `scripts/render2d.py`. The M2 handoff used extraction
  and changed-row upload in the 3D instance field as precedents. The completed milestones now link to their
  reviews. The design carries cooker parity, ownership and proof guidance.
- 2026-11-23 M3.12 goes first and lands as a test-only checkpoint. The focused `creation-counters` check
  reproduced the stale 1×1 and 16-byte expectations. The inventory reports a 12×12 atlas with gutters and
  a 32-byte frame table after `67abaa0ab` and `909111165`. Keep the live generation checks and 3D control.
  This is the failing `long-tests` case blocking WATERS M17 and RAY-TRACING M3.
- 2026-11-23 [Design review](../../../.orchestrate/evidence/RENDER-2D/design-review.md) Must Fix 1.
  Mechanism 6 and M3.1 now specify a compact kernel near 2×. It changes off-grid edge weights and its
  support fits within the aligned texel at 2×. A CPU sweep of the card's reds at 64 phases per axis
  reproduced exact aligned bytes and showed stronger typical stripe and checker contrast than the box.
  The midpoint mix stays equal. M3.8 still judges whether the result holds up during the retained pan,
  and M3.3 states grid alignment explicitly for the same exact-image check.
- 2026-11-23 Took the timing suggestion. M3.1 points to the existing 1.5× Metal and Chrome before-and-after
  sprite-pass record so the reviewer can find the measured cost of the filter.
- 2026-11-23 Revision validation. The documentation check and the existing native sprite and window
  checks passed. The item dry run reproduced M3.12's inventory failure and stopped at the queue for
  the unchanged Chrome check. Visual acceptance of the compact kernel belongs to the M3 build.
- 2026-11-23 [Final design review](../../../.orchestrate/evidence/RENDER-2D/design-review.md) Must Fix 1.
  The compact tent still loses checker contrast near texel-edge crossings. Mechanism 6 and M3.1 now cover
  the full off-grid 2× transition with frame-local spatial sampling. The revision removes the mandatory
  compact footprint, quarter-pixel edge mix and off-grid sample-count ceiling. It allows phase-dependent
  or neighbourhood-dependent sampling within the existing gutter. M3.3 keeps the exact aligned blocks.
  M3.8 still judges the original stripes and checker in motion at normal size and speed.
- 2026-11-23 Final design review Must Fix 2. M3.12 retains its focused Metal inventory check and lands
  first as a test-only checkpoint for WATERS M17 and RAY-TRACING M3. M3.13 requires a shared
  `long-tests` pass covering the completed M3 landing on main. The final review raised no new
  suggestions. M3.1 retains the agreed before-and-after timing record.
- 2026-11-23 Final revision validation. The documentation and done-when checks passed. The M3 item
  dry run reproduced the stale inventory expectations and reused the existing Metal passes. It stopped
  in the Chrome queue. A separate M3.13 probe reached the shared check, which reported an in-flight
  run and no covering pass. The completed M3 landing and its realtime captures supply the remaining proof.
- 2026-11-23 M3.12 updates the existing creation-counters inventory for the padded 12×12
  one-frame atlas and the 32-byte frame record. The focused test passed on portable Metal and
  Apple tile, including its live allocations, graph, pipeline and submitted-frame checks against
  the 3D control. [Focused Metal run](../../../.orchestrate/evidence/RENDER-2D/M3/M3.12-generation-inventory.log)
- 2026-11-24 M3 widens the sprite filter around 1.5×, reconstructs local texel edge crossings
  near 2×, and leaves aligned texels exact. The Metal and Chrome camera proofs drive a fixed marker
  through 256 submitted poses and reject replays of its first frame. The Metal atlas upload and
  edge tests share the same four-neighbour fixture. The 1920×1080 timing record covers both Metal
  recipes and Chrome WebGPU. [Filter and timings](../../../.orchestrate/evidence/RENDER-2D/M3/M3.1-filter-review.md)
- 2026-11-24 M3 responds to the second review with a symmetric 2× crossing, luminance-guided
  weight transfers and retained coverage alpha. The submitted two-colour edge test exercises the
  former discontinuity beside transparency on both Metal recipes. The shared pixel-filter radius
  fixes the clipped coverage estimate, and the rotated outline witness now runs at all ten named
  scales over a white panel that contains its footprint.
  [Metal edge suite](../../../.orchestrate/evidence/RENDER-2D/M3/review-fixes/sprite-edges.log)
- 2026-11-24 M3 keeps the 2× weights separable and narrows the projected transition to preserve the
  original checker during simultaneous crossings. The 1920×1080 realtime trial on Apple tile and
  portable Metal kept the checker square and retained the mean through the old flash phases.
  [Metal screening](../../../.orchestrate/evidence/RENDER-2D/M3/review-fixes/separable-screen/README.md)
- 2026-11-24 At merged renderer `e0aeaf6be`, all six Metal realtime takes retained both stripe
  orientations, square checks, closed ground joins and clean rotating outlines. The 2× crossings
  briefly soften without the previous dark flash. The 1.5× timing record covers both Metal recipes
  and Chrome WebGPU, with GPU timestamps, overdraw estimates and shared machine load.
  [Filter and timings](../../../.orchestrate/evidence/RENDER-2D/M3/review-fixes/M3.1-merged-filter-review.md) ·
  [Metal motion](../../../.orchestrate/evidence/RENDER-2D/M3/review-fixes/M3.8-merged-motion-review.md)
- 2026-11-24 Both shared checks cover `e0aeaf6be`. The merged-revision milestone check passed the
  repository gate and every target command except the AppKit window rerun, which exited while
  the graphical session was locked. The earlier passing window capture supplies M3.6 evidence.
  [Exact images](../../../.orchestrate/evidence/RENDER-2D/M3/review-fixes/e0aeaf6be8acad28f2c9046e789a33ca26126dc8/main-exact-images.json) ·
  [Long tests](../../../.orchestrate/evidence/RENDER-2D/M3/review-fixes/e0aeaf6be8acad28f2c9046e789a33ca26126dc8/main-long-tests.json) ·
  [Milestone check](../../../.orchestrate/evidence/RENDER-2D/M3/review-fixes/separable-milestone-check.json)
- 2026-11-24 [Design review](../../../.orchestrate/evidence/RENDER-2D/design-review.md) Must Fix 1. Mechanism 4
  specifies that a frame row goes before the first world row with a greater value on the layer. It explains the
  A, B, F inversion and the zero-band tie. WP5.11 carries the rule into public guidance. WP5.14 checks overlap
  pixels with the band on and off and on a higher layer. The completed WP2 proofs stay as recorded.
- 2026-11-24 Must Fix 2. Mechanism 8 anchors cooked frames at the original-frame pivot through trim, scale,
  flip and rotation. Existing embedded frames keep their top-left anchor. WP4.3 compares the submitted
  positions for two trimmed animation frames and the default-centre and embedded controls. WP4.10 explains
  the conventions for artists.
- 2026-11-24 Must Fix 3. Mechanism 8 keeps frame progress during cooking, fetch and budgeted staging.
  WP4.8 and WP4.9 judge elapsed-time motion across the save and switch, using actual submission times and the
  run's pre-save motion. The existing atomic-switch proofs still cover the pictures. No timing budget was added.
- 2026-11-24 Must Fix 4. WP3.6 retains the actual-window card and first resized submission witness. Its
  unattended check can report observed AppKit geometry alone when the surface reports occlusion and supplies no
  drawable. The reviewer needs a complete presented record covering the landed path. Console state is metadata.
- 2026-11-24 Must Fix 5. WP5.4 and WP5.5 use a separate crowd cost command. Each take ties timings and
  overdraw to submissions of the packed Crowd replay, with the retained tick 120 and 240 digests checked at
  each size. WP2 keeps the V1 field cost command. This review included no Suggestions.
- 2026-11-24 Revision validation. The done-when schema, mixed-row ordering examples and retained Crowd
  checkpoints checked out. The item dry runs reached the unimplemented window option, sheet test and Chrome
  case, and crowd cost action. WP5.14 stopped in the GPU queue. The repository guard reproduced existing
  diagnostics in a clean checkout. Three stale links in this design were corrected.
- 2026-11-24 WP3.6 now distinguishes an occluded window geometry receipt from a presented card.
  The real Metal window matched the authored card at all three Retina sizes. The first resized submission
  matched the new viewport, sprite target and drawable by submission ID.
  [Window receipt](../../../.orchestrate/evidence/RENDER-2D/WP3/WP3.6-window.json)
- Restored target evidence cleared by the plan revision, including the merged separable renderer's
  Metal motion and exact images. Verified new Metal stills at all three backing sizes.
  [Still review](../../../.orchestrate/evidence/RENDER-2D/WP3/WP3.9-fixed-stills.md)
- Fresh Chrome WebGPU captures cover both scales, scroll speeds and device pixel ratios. Each take
  retains 198 submitted images with the recorded timestamps. The merge command reproduced the migrated-plan
  repository-guard failure on clean main. Orchestrate 3.0.4 also refuses the WP3.13 command in an item check.
  [Chrome inspection](../../../.orchestrate/evidence/RENDER-2D/WP3/WP3.10-chrome-motion.md) ·
  [Merge result](../../../.orchestrate/evidence/RENDER-2D/WP3/WP3-window-and-proof-merge.log) ·
  [Item refusal](../../../.orchestrate/evidence/RENDER-2D/WP3/WP3.13-orchestrate-refusal.json)
- The verified merge at `abffdf252` landed the AppKit proof and passed the repository gate. On that
  commit, the shared `long-tests` run passed with the feature-gated 2D generation inventory. A fresh
  Retina window run matched all three backing sizes and the first resize. The WebGPU sweep passed on
  retry after a Chrome shutdown error.
  [Long-tests receipt](../../../.orchestrate/evidence/RENDER-2D/WP3/WP3.13-main-long-tests.json) ·
  [Window receipt](../../../.orchestrate/evidence/RENDER-2D/WP3/WP3.6-merged-window.json) ·
  [Chrome receipt](../../../.orchestrate/evidence/RENDER-2D/WP3/WP3.7-merged-chrome/sprites-crisp.json)
- Orchestrate 3.0.7 refuses the pinned WP3.13 command in the post-merge item checker. For the planner,
  an inspection of a covering shared-run receipt would preserve the proof without invoking the
  refused item command.
  [Orchestrate refusal](../../../.orchestrate/evidence/RENDER-2D/WP3/WP3.13-orchestrate-3.0.7-refusal.json)
- 2026-11-24 The authorized replan removed WP3.11 and WP3.13 as item gates. Restored the remaining
  11 builder results against their target evidence. The Metal inventory, sweep and edge tests passed.
  The real Retina window returned all three exact card sizes and the first resized submission. Chrome
  passed both DPR sweeps and exited cleanly after the check awaited WebGPU page unload.
  [Metal tests](../../../.orchestrate/evidence/RENDER-2D/WP3/continuation-2b2a2dc10/metal-submitted-tests.log) ·
  [Window receipt](../../../.orchestrate/evidence/RENDER-2D/WP3/continuation-2b2a2dc10/WP3.6-window.json) ·
  [Chrome receipt](../../../.orchestrate/evidence/RENDER-2D/WP3/continuation-2b2a2dc10/chrome-after-fix/sprites-crisp.json)
- A fresh Metal T2 still capture exposed a 2D panic in the shared quality controls query. The frame host
  now queries and stages 3D controls only on the 3D renderer and retains the contribution path for either
  scene kind. The 2D regression test passed. Fresh stills matched the prior reviewed frames byte for byte.
  [2D regression and inventory](../../../.orchestrate/evidence/RENDER-2D/WP3/continuation-2b2a2dc10/scene-2d-quality-and-inventory.log) ·
  [Still review](../../../.orchestrate/evidence/RENDER-2D/WP3/continuation-2b2a2dc10/WP3.9-still-review.md)
- 2026-11-25 WP3.6's deadline receipt now identifies stale surface epochs skipped before acquisition
  and counts actual drawable acquisition attempts. Geometry-only evidence requires every acquisition
  to report occlusion. Device loss, configuration errors, timeouts and any other acquire result still
  fail the check. The unattended run passed all three sizes and resize on Metal.
  [Window evidence](../../../.orchestrate/evidence/RENDER-2D/WP3/WP3.6-unattended/README.md)
- 2026-11-25 WP3.8 staggers the narrow near-2× colour transition along each sprite edge and
  redistributes weight between diagonals where the two shoulders overlap. The slow Metal checker
  held red-channel contrast between 107.7 and 111.5 versus a low of 56.3 in the review take.
  Both Metal recipes passed the submitted continuity and exact alignment checks. All seven
  automated item checks passed, including the three presented Mac windows and first resize.
  [Motion](../../../.orchestrate/evidence/RENDER-2D/WP3/metal-contrast/motion.md) ·
  [Item checks](../../../.orchestrate/evidence/RENDER-2D/WP3/metal-contrast/automated-checks.json)
- 2026-11-25 WP3.7 now unconfigures each sprite canvas and waits for the WebGPU device's
  destruction before navigating away. The exact Chrome check passed both DPRs in a fresh
  checkout, recorded eight device retirements and exited with code 0.
  [Chrome shutdown evidence](../../../.orchestrate/evidence/RENDER-2D/WP3/chrome-shutdown/README.md)
- 2026-11-25 WP3.8 reconstructs the 2× colour phase from the sprite projection at the output pixel
  centre. Straight edges cross together, and the blend retains the dominant texel at an exact tie.
  The six Metal takes show straight stripes, joined ground tiles and clean rotating outlines.
  Each 2× repeat retained 570 frames. Eight isolated crossing blends held for 7.6–8.8 ms.
  All seven automated item checks passed. [Metal motion](../../../.orchestrate/evidence/RENDER-2D/WP3/tie-crossings/motion.md) ·
  [Sampling, timing and checks](../../../.orchestrate/evidence/RENDER-2D/WP3/tie-crossings/sampling.md)
- 2026-11-25 WP3.8 narrows the simultaneous colour blend near axis-aligned 2× and computes the
  phase relative to the nearest edge from the split pivot. Both Metal recipes preserve straight
  stripes and distinct checks through the submitted pans. An additional fast take contains one
  8.24 ms dip versus the repeated fading in review. Refreshed Chrome motion, fixed Metal stills
  and the real-window resize on the repair build.
  [Metal motion](../../../.orchestrate/evidence/RENDER-2D/WP3/phase-precision/motion.md) ·
  [Sampling and timings](../../../.orchestrate/evidence/RENDER-2D/WP3/phase-precision/sampling.md) ·
  [Chrome motion](../../../.orchestrate/evidence/RENDER-2D/WP3/phase-precision/chrome-motion.md)

## WP4 Cooked sprite sheets

- 2026-11-25 Built the sheet product, its validated page array and frame table, and named handles
  connected through the content lease. Authored folders use `sheet.json`, with row-major grid suffixes.
  Cooked rows preserve their original-frame pivot through trim, and the separate embedded upload keeps
  its top-left anchor. The cooker builds mips beside the atlas before encoding and shares the format's
  mip and gutter constants with the renderer.
  [Author guide](../../SPRITE-SHEETS.md)
- The cooker and hostile input checks passed on Mac. The Metal tests passed for discarded
  recordings, pivot placement, repacking, name removal and restoration, five last-good refusals,
  and device replacement. The native and Chrome realtime captures verified whole switches with
  advancing ticks and views. Chrome fetched the changed sheet once and reused the unrelated product.
  [Package checks](../../../.orchestrate/evidence/RENDER-2D/WP4/check-9615a6717.json) ·
  [Metal tests](../../../.orchestrate/evidence/RENDER-2D/WP4/metal-tests.md) ·
  [Mac motion](../../../.orchestrate/evidence/RENDER-2D/WP4/mac/inspection.md) ·
  [Chrome motion](../../../.orchestrate/evidence/RENDER-2D/WP4/chrome/inspection.md)
- The public sprite page now follows the watched sheet store and refuses 3D selections.
  The Chrome check verified the guide URL, a save on the ordinary animation loop and an independent
  T2 realtime switch, with only the changed product fetched in each run.
  [Chrome proof](../../../.orchestrate/evidence/RENDER-2D/WP4/review-repair/chrome/inspection.md)
- The public ordering time now includes the cooked world's retained-order update and the frame-row
  merge. A fresh Metal take verified both live switches and recorded ordering on changed and
  repeated source ticks. An independently authored guide example cooked, and its field configuration
  drew all three submitted art generations.
  [Metal motion and ordering](../../../.orchestrate/evidence/RENDER-2D/WP4/review-repair/mac/inspection.md) ·
  [Guide proof](../../../.orchestrate/evidence/RENDER-2D/WP4/review-repair/guide/inspection.md)

## WP5 Crowd view, simulator and creator guide

- 2026-11-25 Added the Crowd view on the shared window and browser shells. It consumes immutable
  SIM-2D body components and their checked previous poses. All retained checkpoints and timeline folds
  matched on Metal and Chrome at 2,000, 5,000 and 10,000 bodies with one sprite draw per tick.
  The independent overlap sweep selected the 0.06 band and verified all 9,014 near-pair rank changes.
- The packed release takes matched both timed checkpoints. One full-size Metal take crossed the
  120 Hz tripwire under shared load. Metal and Chrome captures retained over twenty seconds in each
  view. The violet projectile and gold hit flash follow the retained Crowd events. Crops and the
  worst geometric ordering pair accompany the inspection.
- The V1 sprite card matched the CPU texels on the iPhone 18 Pro simulator in portrait and landscape.
  Drawing resumed after rotation and backgrounding. The Metal checks cover mixed-row ordering and
  independent sprite passes in one submission. A fresh reader exercised the creator guide and the
  revised walkthrough produced a viewable submitted still.
  [Target evidence](../../../.orchestrate/evidence/RENDER-2D/WP5/README.md)
- The post-merge simulator check timed out reading the host process table after boot. A bounded
  retry preserves the ancestor lock check. Regression tests cover both recovery and a repeated
  timeout. The unchanged simulator command passed with a minimal environment and verified shutdown.
  [Simulator rerun](../../../.orchestrate/evidence/RENDER-2D/WP5/ios-admission.log)
- The creator guide now lists the import, manifest and workspace edits for a renamed copy.
  A fresh `my-crowd` built and ran on Metal. Tick-360 images with and without the guide's
  frame row differ only where the violet mark projects. The copied Wasm library generated
  the import named by its page. [Renamed game proof](../../../.orchestrate/evidence/RENDER-2D/WP5/guide-renamed/inspection.md)
- 2026-11-25 Planner: WP6 added, because `GAME-UI:WP1` ended `BLOCKED needs_dependency`
  ([handoff](../../../.orchestrate/evidence/GAME-UI/WP1-handoff.md)). Mechanism 7 promised that a value above white
  reaches an EDR display, but the EDR surface (`APPLE-PRESENTATION:WP6`) landed after WP1 and serves a 3D host
  only: a 2D frame is 8-bit codes decoded onto the float drawable, the EDR tap refuses a 2D host, and so does
  the change of mode. The planner read the code at `05437b579` and confirmed all three.
- 2026-11-25 Planner's decisions for WP6. It is built here under seam ruling 1, extended, and not as a work
  package of `APPLE-PRESENTATION`: the transfer is this design's, that module's queue holds the `long-tests` fix,
  and a changed design there would hold that fix for a design review. The float form clips at the headroom and
  has no highlight curve (an assumption in the plan). A float-mode generation holds no 8-bit display image.
  The checks select tests by `float_mode` in existing binaries; each failed for want of a test when written.
  The changed design needs a design review.
- 2026-11-25 Planner: the design review of WP6 asked for three changes, all settled in mechanism 7 and WP6's
  items. A 2D game makes the game contract's EDR declaration (WP6.7). A named 8-bit capture of a float-mode host
  is served (WP6.6, WP6.8). The clip is at the greatest half-float not above the headroom (WP6.1, WP6.3).
  [Review](../../../.orchestrate/evidence/RENDER-2D/design-review.md) ·
  [What changed](../../../.orchestrate/evidence/RENDER-2D/design-revision-2026-11-25.md)
- 2026-11-25 Planner: the second design review of WP6 asked for two changes, both settled in mechanism 7 and
  WP6's items. The 8-bit stage of a float-mode host is the 8-bit mode's output, whole, so `GAME-UI`'s interface
  stage draws into it (WP6.6, with an `ask`). A disable ends the stage and releases its storage (WP6.4).
  This was the last round, so no reviewer read these before building.
  [Review](../../../.orchestrate/evidence/RENDER-2D/design-review.md) ·
  [What changed](../../../.orchestrate/evidence/RENDER-2D/design-revision-2026-11-25-2.md)
- 2026-11-25 Proposal to `GAME-UI`'s planner, before `GAME-UI:WP1` starts: on a float-mode host with an 8-bit
  capture enabled its stage must draw its 8-bit form into the display image too, and WP1 needs the comparison
  of a recording with a visible overlay against the 8-bit mode's frame. `GAME-UI`'s files are unchanged.
  [Detail](../../../.orchestrate/evidence/RENDER-2D/design-revision-2026-11-25-2.md)

## WP6 Float display and submitted capture

- 2026-11-25 The 2D present pass writes scene-linear sprite colours to the float drawable up to
  the display's stored half-float ceiling. The default tap reads that drawable. A named 8-bit tap
  uses the ordinary display-referred transfer and readback point on the sprite target. After
  disable, the temporary image retires with its frame slot.
- Both Mac Metal recipes passed the colour, headroom, transition and inventory proofs. Forced
  EDR and SDR launches of V1 and the Crowd view selected their respective surfaces. The V1
  observer recorded clipped 8-bit frames before and after replacing its float surface.
  [Target evidence](../../../.orchestrate/evidence/RENDER-2D/WP6/README.md)

- 2026-11-30 WP7 supplies the picture-local appearance requested by GAME-SDK WP3.10. The renderer keeps
  the world row and its pose pair, and the SDK resolves the clip and other screen state for each picture.
  [Builder’s handoff](../../../.orchestrate/evidence/GAME-SDK/WP3-handoff.md)

- 2026-11-30 WP7 design review, finding 1. Marked rows now use a committed-pivot circle covering their
  selectable frames. WP7.1 reads a pixel where only the wider clip reaches the neighbour, through three
  ticks of jitter and a fourth tick that must exchange the pair.
- 2026-11-30 WP7 design review, finding 2. WP7.2 traces a picture's sheet slot and stable named handle
  through the base-row resolver to the repacked frame and its pivot-relative trim on the bound publication.
- 2026-11-30 WP7 design review, finding 3. WP7.3 traces view-only validation at creation, resize and device
  replacement, and one callback per encoded picture, including a subsequent discard. Both operations retain
  defaults for existing sprite sources.
- 2026-11-30 WP7 design review 2, finding 1. Moved B from six to 14 units right of A in WP7.1.
  Both spacings leave an opaque overlap with A's selected frame. At 14 units the CPU exchange calculation
  gives B, A, B, A with A's padded base bound and B, B, B, A when its bound includes the selected frame.
- 2026-11-30 [GAME-SDK design review](../../../.orchestrate/evidence/GAME-SDK/design-review.md), finding 1.
  WP7 carries the picture's flash colour and amount, scale multiplier and pivot offset on the retained draw.
  Extraction marks rows that may move or grow for a picture. Their same-layer neighbours use the band even
  before a frame function supplies a transform. WP7.1 reads the flash on black and adds the 52-unit overlap
  to the existing clip case. WP7.2 traces both pose endpoints and the overrides to the draw.

## WP7 Appearance for one picture

- 2026-11-30 Retained world rows accept picture-local art, flash and transforms. The GPU applies scale and
  pivot offset after interpolating the published endpoints. Extraction marks decide the retained order bound.
  Host creation, resize and replacement validate the view through a separate source method.
- Both Mac Metal recipes passed the submitted-pixel fixture, including the two overlap distances, discard
  isolation and the callback lifecycle. The cooked Metal fixture proved that a selected name follows its
  new packed rectangle and pivot-relative trim. [Builder evidence](../../../.orchestrate/evidence/RENDER-2D/WP7/README.md)
- 2026-11-30 WP7 design review 3, Must Fix 1. Quad placement and pixel-art reconstruction now share the
  final picture pivot and signed scale in the design. WP7.1 requires a submitted pixel on an opaque yellow
  marking in the existing aligned 2× picture. The displaced pivot selects column 1 there. The extracted
  pivot selects blue column 13. The same picture still supplies the overlap read at B.
- 2026-11-30 The 2× shader now uses the final picture pivot and signed scale to choose the
  texel and reconstruct its phase. The old shader read blue at the revised WP7.1 sample.
  Both Metal recipes now read the displaced yellow marking, including both pixels in its
  column and the mirrored case, and still give B, B, B, A at both overlap distances.
  [Metal results and code trace](../../../.orchestrate/evidence/RENDER-2D/WP7/revised-proof.md)
- 2026-11-30 Investigated the intermittent Water field-overlay comparison attributed to the first WP7 commit.
  The parent reproduced the same pixel mismatch. Metal captures from both revisions followed the same 3D
  submission clock and exposure, and the usual disabled frame was byte-identical across revisions.
  [Water overlay investigation](../../../.orchestrate/evidence/RENDER-2D/WP7/water-overlay-investigation.md)
- 2026-11-30 WP7.3 review repair. `SceneSource::sprite_picture` now takes `&mut self`, so a source can
  refill and lend its existing buffers for each picture. Both Metal recipes drew distinct flash amounts
  from successive callbacks on the same pair, including endpoint capture, with one callback for a
  skipped encoding. View validation and the legacy sprite tests passed.
  [Metal results and call trace](../../../.orchestrate/evidence/RENDER-2D/WP7/picture-callback-proof.md)

## WP8 to WP10 Sprite essentials

- 2026-12-19 The lead's task, from the owner: "The owner wants 2D sprite essentials planned and built now. The
  swarm game […] asked for them in its ENGINE-FEEDBACK.md (around entries R18 to R30): sprites that rotate,
  scale, flip and fade (alpha), and sprites drawn without being entities, such as effects, decals and UI-like
  world marks. […] Write the work packages that give a 2D game these through the SDK's public API on Mac and
  Chrome, at the 10,000-sprite crowd's cost or better. Coordinate with GAME-SDK where the public API surface
  lives, keeping one authority per kind of state. Done means a game maker, or an agent, can do each of these
  from the SDK without a workaround, proven in the engine's own tests or kit games, never in the swarm game's
  repository." The vision and scope document carried no line for it when this was planned.
- 2026-12-19 Planner's reading of the swarm game's `ENGINE-FEEDBACK.md` and of the code at `4fe460209`. The
  five entries are R18, R20, R21, R22 and R30, and nothing has been built for them since. The renderer
  already has most of it: a row's rotation, signed scale on two axes and RGBA tint, frame rows, and on a
  picture's change a tint with alpha, a two-axis scale multiplier and `flip_x` as a sign. It lacks a turn and
  a vertical mirror on the change. The SDK has none of the calls: `Color` offers only `rgb`, `ShownSprite`
  one scale and `flip_x`, and `Draw2d` only `burst`.
- 2026-12-19 Planner's decisions. Three work packages: WP8 in `thrum-render` and the Crowd view, WP9 the
  SDK's calls, WP10 a kit scene, the cost through the SDK, the look and a fresh reader. A turn, a mirror and
  an alpha need no transform mark, because mechanism 4's circle already covers them, and they are folded on
  the CPU into values a row already uploads, so no record grows. A drawn sprite is a frame row: no emitter is
  built, and a moving effect is a frame function that draws it again. The scene's sprite shader leaves a
  drawn sprite alone, as it leaves every frame row.
- 2026-12-19 Planner's decision on the seam. `crates/thrum`, its guide and its kit games are `GAME-SDK`'s, so
  WP9 and WP10 are built there by this module's builder under a new seam ruling 4 in the module list, as
  WP6 was built in `APPLE-PRESENTATION`'s files under ruling 1. No file of `GAME-SDK`'s plan changed.
  Rejected: a public sprite API of this module's own beside the SDK's, which would be a second authority for
  what a game writes.
- 2026-12-19 Proposal to `GAME-SDK`'s planner: add to its reference the words
  [mechanism 9](DESIGN.md#9-what-a-game-reaches-through-the-sdk) proposes (`turn`, `scale_xy`, `flip_y` and
  `alpha` on a dressed sprite; the same with `flip_x` and `layer` on `draw.sprite`; `Color::rgba`), or its own
  names for them before WP9 starts, and the test screen's answers for a picture's dressing and drawn sprites.
  Left for it to plan: R19, R23, R29, R31, R34 within one layer and R36.
- 2026-12-19 Planner's reading of "at the 10,000-sprite crowd's cost or better", an assumption in the plan:
  equal draws, passes and row record as pass conditions, and no picture dearer to prepare than a picture of
  the plain crowd that carries a new tick, measured beside the plain crowd in one run because WP5's records
  were cleared with its evidence. Timings follow the settings' rule: flagged above 1.25, failed above 2.
- 2026-12-19 Reference for WP10's look: Halls of Torment and Vampire Survivors, which are this design's bar
  for a crowd already, here for how weapon sweeps, death effects and ground rings move, layer and blend in a
  horde. It is named and never an image, as the vision and scope document asks, and it is not a bar for the
  art.
- 2026-12-19 Checks: the documentation check passed. The script tried every new item check: the four test
  selections found their binaries and no test of the new names, and the five record scripts are not written
  yet, so each fails as it should before the work exists. The plan file now shows WP3 to WP7 as done, which
  the record already said.
- 2026-12-19 The changed design has not been reviewed. No builder starts WP8 until a design review returns
  Design Approved. The reviewer should also read seam ruling 4 in the module list.

- 2026-12-19 WP8 built and merged at `73e744ee7`; every item passed on the merged tip. A picture's change now
  carries `turn` (counterclockwise radians about the picture pivot, added to both interpolated endpoints) and
  `flip_y` beside `flip_x`; both fold on the CPU into values the row already uploads, so no record, binding,
  pipeline or draw changed (WP8.5's answer). A change whose turn is not finite is dropped and counted.
  `SpriteFrameStats::appearance_changes` is new CPU telemetry counting the changes applied in a picture.
  WP8.2's cooked-sheet proof uses `image` (PNG only) as a macOS dev-dependency of `thrum-render`.
- 2026-12-19 Finding from WP8.3, verified: a picture that changes every row wrote each changed row with its own
  `write_buffer` call, which cost about 17 ms a picture at 10,000 rows on the Mac. Changed rows are now staged
  and written as one call per run of adjacent slots, with the same bytes and `world_upload_rows`; the dressed
  arm's pictures between ticks fell to about 1.2 ms.
- 2026-12-19 Cost records at `73e744ee7`, 10,000 bodies at 1920×1080, three arms alternated twice, digests
  matched at ticks 120 and 240, nothing flagged. Mac (release with `creation-counters`, so creations after the
  first pictures are counted; none were): plain tick picture 1.39 ms CPU and 0.51 ms GPU; dressed 1.07 CPU,
  1.02 GPU; drawn 0.98 CPU, 1.02 GPU. Chrome: plain tick picture 3.09 ms CPU and 0.48 ms GPU; dressed 0.91 CPU,
  0.69 GPU; drawn 0.86 CPU, 1.16 GPU. Chrome's GPU ratios move between runs (drawn read 0.58 at `aa5dbecc5`),
  so they are noise around 1 rather than an arm being cheaper; the Mac's are steady.
- 2026-12-19 The workspace device count is ratcheted at 903, so the two new device cases fit by running
  `sprite_rows`' three world-row proofs that no plan item names alone as one case,
  `world_rows_interpolate_bridge_pairs_and_upload_only_changes`; their assertions are unchanged. The Crowd
  view's `prepare_crowd_scene` now boxes its inner preparation, because the arm storage pushed
  `crowd-2d-status`'s future over Clippy's `large_futures` bound.

- 2026-12-19 WP9 built. A frame function now turns (`ShownSprite::turn`), scales on each axis (`scale_xy`),
  mirrors top to bottom (`flip_y`) and fades (`alpha`) a sprite. `Color::rgba` gives the entity's own colour
  an alpha. `Draw2d::sprite(asset, at)` returns a `SpriteDraw` with `turn`, `scale`, `scale_xy`, `flip_x`,
  `flip_y`, `tint`, `alpha`, `layer` and `lasting`. The test screen reads them through `sprite_look`
  (a `SpriteLook`) and `drawn_sprites` (each a `DrawnSprite`). These are mechanism 9's proposed names,
  because GAME-SDK's reference doesn't name them; the test screen's names and types are mine.
- 2026-12-19 The values live in the SDK's `Looks`, and `Looks::begin` clears them for each picture. A lasting
  drawn sprite runs from its first submitted picture on the screen's clock. The play host passes dressing
  to the WP8 change fields, and the alpha is folded into the change's tint. Drawn sprites become frame rows
  of the one sprite draw. The proof game is `crates/thrum/src/game/play/hosted/sprite_looks_tests/`, and the
  Chrome record builds the same files.
- 2026-12-19 Verified: all six WP9.1 tests pass. The WP9.2 Metal device test passes with exact readings: 188
  over black, the linear blend within one code, the mover 0.000 px off at 0.25 and 0.75, and the followed
  dot 0 px from the entity. The WP9.3 Chrome record reads the same readings in Chrome WebGPU. The
  digest comparison only holds when both games register the same columns, so the bare game also has a
  camera and the `Ghost` component.
- 2026-12-19 The device count holds at 903: `scene_2d`'s two admission cases, which no plan item names, now
  run as one device case. Probably true, not proven: a draw past the scene's limit is counted and named in
  the screen's diagnostics, but not in the frame's trace record. `Looks::sprites` keeps its capacity between
  pictures, so it allocates only while it grows. A drawn sprite whose asset isn't in the catalog is skipped
  with no diagnostic.
- 2026-12-19 WP9.2's case timed out in the script's clean checkout. It built `thrum-cook` with `cargo run`
  inside its ten-second limit. A Nextest setup script, `crates/thrum/tests/cook_sprite_looks.py`, now builds
  the cooker with the test profile and cooks the sheet before the case starts. The case reads the result
  through `THRUM_SPRITE_LOOKS_COOKED`, and now runs in under a second.
- 2026-12-19 WP10: `examples/horde-sweep` draws the essentials through the SDK. The Mac host has
  `--thrum-costs`, the page has `window.thrum.costs`, and Mac capture takes an extent and long realtime runs.
  Verified: the dressed arm first cost 2.36 times the plain scene's tick pictures, spent in ordered-map
  dressing lookups and per-picture re-insertion. Slotted `Dressings` (one slot per entity, found once per
  `Shown::of`) bring it to about 1.45 on Mac (flagged) and 1.23 in Chrome. Probably true, not measured: the
  rest is the sprite pass's path for 10,000 changes a picture, the next place to cut.
  Notes: `.orchestrate/evidence/RENDER-2D/WP10/notes.md`.
- 2026-12-19 WP10.5: the lead's fresh reader (Opus 5.5, medium, main `4d4311dc5761`) built all five from
  the guides. Verified: its file-access log shows reads only of the guides, its own game and its scratchpad.
  On its retained game, `thrum check`, its 6 tests and `thrum shot` (ring under the ship, mark over it) pass.
  It guessed in five places, and all five are now fixed in `sprites.md`, `rules.md` and `numbers.md`. The
  sweep example starts from an event, frame functions read each event once, the example's `Hero` no longer
  hides `Player`, there is a mote-burst example, and `vec2` takes `f32`. The new examples compile and pass
  against the game. Record: `.orchestrate/evidence/RENDER-2D/WP10/reader/judgement.md`.
- 2026-12-19 Main regression, diagnosed by a planner on the lead's task. `workspace-tests` failed at
  `b2d76f9f1` in doc tests: `TestScreen::sprite_look`'s example, added by WP9 (`e5aade265`), spawns a `Sprite`
  in a test game where nothing registers `Sprite`, and is refused with T0301. Verified at `21b621539`: of the
  57 packages' doc tests, run without stopping at the first failure, it is the only failure, and it passes
  once the game registers `Sprite` (tried on a copy of the example, then restored). The fault was the plan's:
  the design and WP9.4 asked only that doc examples compile, and `./dev check` runs none, so nothing ran the
  example before `workspace-tests` did.
- 2026-12-19 WP11 added for the fix, with no dependency, so it can start now. WP11.1 is the workspace's doc
  tests passing with the example still run. WP11.2 is the guides' examples of the same calls matching it,
  with the sprites guide's test example run once as printed, because it too has only been compiled here. The
  design's handoff now asks for doc examples that pass when run. WP8 to WP10 are Done and shrink to their
  headings in the plan file. No item of a Done work package changed.
- 2026-12-19 WP11 built. `TestScreen::sprite_look`'s example now registers `Sprite` with
  `Game::component::<Sprite>()` and still spawns a sprite, takes a picture and reads its look; `llms-full.txt`
  is regenerated to match. `scripts/test_sdk_guides.py --run PAGE` runs a chapter's Rust blocks as tests
  exactly as printed, beside the existing compile-only mode. Verified: the workspace's doc tests pass with GPU
  acquisition forbidden, and the sprites guide's "Read them in a test" example passes as printed (its frame
  function's `Shown<Sprite>` names `Sprite`). The only other examples of these calls in `docs/sdk` are that
  guide example and the reference copies in `llms-full.txt`. SDK public names and T0301 are unchanged.
  Records: `.orchestrate/evidence/RENDER-2D/WP11/`.
- 2026-12-19 Owner, of the demo games' engine requests, as the lead gave it: "be careful to assess each feature request and test to see if it belongs in the Thrum engine. Test this against whether it belongs in the game or in the engine, use leading game engines as your reference for how to decide and lean on a planner to help you make the call." The story-led 2D game's
  entry 3, light and darkness, is this module's. Judged by Godot, Unity, Unreal and Bevy: 2D lights with an
  ambient dark, and values a game gives its shader, are engine work and are planned as WP12 to WP15
  (mechanisms 10 and 11, cues C11 and C12, seam rulings 5 and 6). Cast shadows, normal maps, lights by layer,
  more blend modes and a whole-screen shader are engine work that waits for a game to ask. What light means
  in play is the game's. Entry 1's seven-sheet limit is answered by `GAME-SDK` WP100's packing, so the eight
  slots stay. No item of a Done work package changed.
- 2026-12-20 Second batch of the demo games' requests, on the owner's words above. Drawn shapes (story 15,
  systems 7) and particle effects (story 16, systems 7) are engine work by Godot, Unity, Unreal and Bevy:
  WP16 and WP17 after WP15 (mechanisms 12 and 13, cues C13 and C14, seam ruling 7). Particles in a 3D scene
  stay `PARTICLES`'. No item of WP12 to WP15 changed.
- 2026-12-20 Chosen for particles: born once and worked out by a closed form for each picture, as frame rows
  on the CPU; a vertex-stage path only by a measured win. References for C14: the rain of Hollow Knight's
  City of Tears and the dust of Celeste's dash. Vampire Survivors was set aside: its effects are sprite clips.
- 2026-12-19 Planning check for mechanism 10's dither, with the standard library: every 8-bit code survives the
  half-float target and a dither of plus or minus 0.45 of a code (the half-float's own error is 0.037 of a
  code), and on a dark ramp from code 1.6 to 12.9 the error of a 64-pixel average falls from 0.42 of a code
  with no dither to 0.19 with it. So a lit scene can dither without moving an authored colour under white light.
- 2026-12-19 References chosen for C11: Hollow Knight's lamplit dark (the Forgotten Crossroads' lamps, Deepnest
  by lantern) for how light falls and glows with no cast shadows, and Celeste's Mirror Temple for pixel art
  that stays crisp inside the light. Sea of Stars and Dead Cells were set aside: their look rests on shadows
  or normal maps, which are not built.

- 2026-12-20 WP12 built. A scene opts in with `SpriteScene::set_lighting(Some(SpriteLighting { sharp, capacity }))`,
  and each picture gives its `SpritePicture::lighting` (an ambient colour and `SpriteLight`s, each round or with a
  `SpriteCone`); a row's `unlit` amount skips the multiply. The light pass draws into a half-extent Rgba16Float
  light buffer, or a full-extent one when `sharp`. The falloff I chose is (1 − t²)², with t running from the inner
  radius to the radius. A cone uses the same curve on angle, from `CONE_FULL_FRACTION` = 0.5 of its half-angle to
  the half-angle. The lit 8-bit transfer dithers by ±0.45 of a code. `SpriteView` moved into `sprite/view.wgsl`,
  shared by both passes, because the one-declaration check refused the copy.
- 2026-12-20 Verified on mac-metal, both recipes: WP12.1's CPU tests, WP12.2's nine readings and WP12.3, built
  with and without `creation-counters`. The unlit 2D graph record equals the one taken at `1f83f22d3`, and
  `./dev check` passes. At half scale the cone-axis reading starts 6 px out, because the buffer's texel centres
  sit up to 1.5 px off the axis nearer the centre.
- 2026-12-20 The workspace device count stays at its ratchet of 903. To fit, WP12.2's readings run as one device
  case in `sprite_colour` and WP12.3 as one in `scene_2d`, because a new test target needs a check with
  `--test`. Two pairs of device cases that no plan item names alone were also merged, with their assertions
  unchanged: `sprite_crisp`'s fractional scroll pair and `sprite_order`'s pair. The v1-game capture checkpoint
  future is boxed, because it grew past Clippy's `large_futures` bound.
- 2026-12-20 For a planner: WP12.3's check runs without `--features creation-counters`, so as written it doesn't
  run the creation-counter assertions. The evidence includes a run with the feature. The check should add it,
  as the other creation-counter items in this plan do. Probably true, not proven: a light whose quad only
  grazes the view's edge is packed, even when its falloff there rounds to nothing.
- 2026-12-20 WP12 round 2, after the review's Must Fix 1. Established: `SpritePass::bind` built a group without the
  light buffer against the lit layout before it built the right one. Unscoped, wgpu logged that and carried on;
  the scoped detached extent build refused every lit scene. `bind` now builds the one group with the light buffer.
  Verified: every lit device reading and WP12.3 case fail on any uncaptured device error. Reading (9) also runs the
  detached resize and the float switch, and the device replacement runs under the error watch. Both pass on both
  recipes. Two controls on the old binding fail, one at the error watch and one at the detached build. Probably
  true, not run: the app's render actor resizes, switches and recovers a lit scene, because it calls these same
  paths.

- 2026-12-20 WP13 built. A scene is night with `scene.lighting(Lighting2d::ambient(..))` and a lamp is one
  `Light2d` component. `Light2d` is a world component, published as a picture column beside `Sprite`.
  `Screen<Lighting2d>` holds this screen's ambient colour. `Shown<Light2d>` dressing and `Draw2d::light` are kept
  in the screen's `Looks` as `ScreenLights`, and the play host hands each picture's ambient colour and lights to
  WP12's pass only through `SpritePictureLighting`. `Sprite`, `SpriteDraw` and `BurstDraw` gained `unlit`;
  `Sprite` and `SpriteDraw` gained `glow`, which sets the row's `additive`. The book has a new chapter,
  `docs/sdk/lights.md`, placed after Add effects.
- 2026-12-20 Verified on mac-metal: WP13.1's eight CPU tests pass. `lights_on_metal` passes all six readings at
  fractions 0.25 and 0.75, with the lamp's centre of brightness under 0.01 px from the mover's pivot and its
  brightest pixels within 1.3 px. The WP13.3 Chrome WebGPU record reads the same values and pictures, and
  WP9's `sprite_looks_on_metal` still passes.
- 2026-12-20 Design choices of mine. One game has one `SpriteScene`, so the host prepares the light pass once:
  lit when any scene is lit, sharp when any lit scene is sharp, holding the largest light count. A scene that is
  not lit, in a game that is, draws with white ambient light and no lights; reading (6) shows its pictures are
  byte-equal with and without a `Light2d`. The picture's light set is found through an index of the slots that
  hold `Light2d`, kept from each publication's differences, so a picture does not visit the whole world.
- 2026-12-20 Found while building, not WP13's to fix. `Entities::insert` of a `Light2d` onto an entity spawned
  in the same `on_enter`, in a game that registers `Light2d` nowhere else, left it off the hosted page with no
  error the host showed. `TestGame` refuses the same insert with T0301. The proof game now spawns the light
  with its entity. Probably true, not traced: the host drops the refusal of an `on_enter` rule's write.
- 2026-12-20 The device count holds at its ratchet. To fit `lights_on_metal`, `sprite_crisp`'s smooth-checker
  case and its 2× colour-crossing case now run as one device case, with their assertions unchanged. No plan
  item names either case.
- 2026-12-20 The merge's `./dev check` failed on `thrum-cli`'s
  `named_commands::game_maker_commands_use_the_installed_parser`. The reason is main's `game/camera.rs`
  (GAME-SDK WP103): its module comment says "`thrum shot`'s", and that test reads it as a bare `thrum shot`
  with no file. Main's own check passes because it doesn't select the test there; WP13's `docs/sdk` change
  selects it. The comment now names `thrum shot frame.png`, and the test passes.

- 2026-12-20 WP14 built. `examples/night-street` is a side-on street of tiles under a dark sky, written
  against `thrum`'s public API alone. A figure carrying a flickering ember walks it. Three lamps come on as
  rules light them when the figure reaches each one, each with an unlit flame and a glowing halo. A tower's cone
  sweeps, and one strike of lightning raises `Screen<Lighting2d>` to a pale blue and draws its light and bolt.
  The `Lit { lights }` and `Unlit` scenes are the cost account's arms. `SpriteFrameStats` gained
  `light_pixels`, the light-buffer pixels its lights cover inside the view, along with `light_draws` and
  `light_buffer`. The cost row of `--thrum-costs` and `window.thrum.costs` reports them with the light pass's
  GPU time and the dropped and out-of-view counts.
- 2026-12-20 Verified at 1920×1080, alternating arms twice each, with equal digests per arm, every light
  counted with none dropped, and no resource created after the warm pictures. WP14.1 (Metal) medians:

  | Arm | Frame (ms) | Light pass (ms) | Light pixels |
  |---|---|---|---|
  | Not lit | 0.544 | – | – |
  | 1 light | 0.782 | 0.015 | 65,536 |
  | 16 lights | 0.905 | 0.036 | 910,224 |
  | 256 lights | 0.972 | 0.233 | 13,812,288 |

  The buffer is 960×540, at scale 0.5. WP14.2 (Chrome WebGPU) medians, with creations counted by a WebGPU
  counter injected into the page, not the canvas's own views:

  | Arm | Frame (ms) | Light pass (ms) |
  |---|---|---|
  | Not lit | 0.76 | – |
  | 1 light | 0.93 | 0.067 |
  | 16 lights | 0.88 | 0.086 |
  | 256 lights | 1.72 | 0.903 |

  From 16 lights to 256 the light pass grew 6.4× on Metal and 10.4× in Chrome, against 15.2× more pixels covered.
  Neither run flagged anything. The Mac record was taken on the working tree before `a6b9dd0e0`, whose committed
  code it matches.
- 2026-12-20 Why the arm that is not lit is a separate build. WP13 prepares a game's light pass once, when any
  of its scenes is lit, so `Unlit` in the full game still draws the pass with white light. Built with
  `NIGHT_STREET_UNLIT` set, the game has only `Unlit`, and its pass list is a scene with no lighting.
  Probably true, not measured: the sprite pass's own GPU time rises with the light count on both targets
  (in Chrome, 0.47 ms at 16 lights and 1.28 ms at 256). This is likely the light pass's work landing between
  pass timestamps on a tiled GPU rather than the sprite pass reading more. Worth a timing split before tuning.
- 2026-12-20 WP14.3 and WP14.4 inspected in words against their nine questions, from T2 realtime runs and fixed
  stills, whole and in native crops. Notes: `.orchestrate/evidence/RENDER-2D/WP14/inspection-mac.md` and
  `inspection-chrome.md`. One note on the look, not a fault: the tower beacon's blue tint on a warm halo sheet
  reads tan. WP14.5 waits for the lead's fresh reader.
- 2026-12-20 `./dev check` found two things that WP14's new package caused. The four new tests now have their CPU
  classification in `.config/device-tests.tsv`. xtask's `narrow_merge_reach_on_workspace_graph_and_proof_reuse` caps
  how many packages a thrum-render change selects. `night-street` is a true dependant of thrum-render and brought
  the count to 40 of 68, so the cap rises from under 40 to under 45, with the reason in the test. Its named
  exclusions are unchanged.
- 2026-12-20 WP14.5: the lead's fresh reader (Opus 5.5, medium, main `a3e6ed4c1`) built all five from the guides.
  Verified: its file-access log shows reads only of the guides, its own game and its scratchpad. On its retained
  game, rerun at the same revision, `thrum check`, its 5 tests and `thrum shot --replay` (one lamp lit, sky dark)
  pass. It guessed in eleven places, and the guides now teach each. Found by probe: the guide's own light test
  example failed as printed (T0301, then no lights with no camera). It was only ever compiled. It now
  registers `Light2d` and has a camera, and passes when run. The eleven places and the record:
  `.orchestrate/evidence/RENDER-2D/WP14/reader/judgement.md`.
- 2026-12-20 Main regression, diagnosed by a planner on the lead's task. `workspace-tests` failed at
  `99fd123ce` in doc tests: `TestScreen::lights`'s example spawns a `Light2d` in a test game where nothing
  registers `Light2d`, and is refused with T0301. WP13's `949ae4cc8` broke it, by writing the example as it
  stands. `GAME-SDK` WP114 did not: it changed pausing alone, and nothing since `949ae4cc8` touches the
  example or how a component is registered. Inferred from the code and the logs, not rerun at `949ae4cc8`.
  Detail: `.orchestrate/evidence/RENDER-2D/main-regression-2026-12-20.md`.
- 2026-12-20 Why it came back a day after WP11. The handoff asks a work package that writes a doc example in
  `crates/thrum` to run that package's doc tests before it merges. WP13 wrote about forty, and neither its
  records, its items' checks nor its review show a run. The merge check ran none, as the settings have it,
  and it should run the doc tests of the packages a change reaches: the handoff's rule has failed twice in
  two days, and the step is cheap. That change is `GATE-TIME`'s and the settings', not made here. Until it
  lands, WP15 to WP17 are exposed the same way, and their items are unchanged.
- 2026-12-20 WP18 added for the fix, placed before WP15 so it lands first, with no dependency. Its one item
  is the workspace's doc tests passing with `TestScreen::lights`'s example still run and still spawning a
  lamp, by a check and a reviewer's three questions. The design is unchanged. WP12 to WP14 are Done and
  shrink to their headings in the plan file. No item of another work package changed.
- 2026-12-20 WP18 built. `TestScreen::lights`'s example now declares a camera. Verified at `7b9cc4d99` with
  GPU acquisition forbidden: the workspace's doc tests exit 0 across every package, the example runs and passes,
  and llms-full.txt is fresh. Cause, verified by a scratch test: a scene with neither a camera nor a frame function
  counts as not shown, so `Light2d` is neither registered (T0301) nor published to pictures. Registering it by
  hand only turned the refusal into an empty `lights()`. Probably worth a planner's look: a lit scene with no
  camera reads lights as empty with no diagnostic. Evidence: `.orchestrate/evidence/RENDER-2D/WP18/WP18.1.md`.
- 2026-12-20 WP15 built. A sprite shader reads `thrum.time`, `thrum.scene_time` and its own `Inputs`, which a game sets
  through `Screen<ShaderInputs>` with typed constants from the catalog. Verified at `53b3d41cc` on offscreen
  Metal and in hardware Chrome: every reading of WP15.2 and WP15.3, no GPU object created after the first
  picture, and a shader edit promoted with 0 units compiled. Two changes outside the sprite code. A paused
  offscreen dev game's screen clock now runs, as a window's does. Before, `thrum.time` and every screen effect
  froze in a paused MCP picture. The compile-failure proof moved from a tool test, which could not find the
  SDK library under `./dev check`'s build layout, to `compile_fail` examples on `ShaderInputs::set`. Probably
  worth a planner's look: `thrum mcp`'s Chrome has no DevTools, so WP15.3's creation count and GPU name come
  from the same game exported and driven in the same headless Chrome. Record:
  `.orchestrate/evidence/RENDER-2D/WP15/WP15.md`.
- 2026-12-20 WP15 review repair. Games import typed catalog constants. Existing hooks that own
  `thrum` keep their source. Each prepared shader binds only its clocks and declared inputs.
  The SDK installs the screen slot on demand. Verified the compiler failures, mixed-slot uploads
  and first pixels across six reloads on Metal and hardware Chrome. Chrome recorded the cooked
  frame table arriving during startup. The following 120 setter pictures created only canvas
  views. Mac buffer and layout figures are settled live counts. See
  `.orchestrate/evidence/RENDER-2D/WP15/repair.md`.
- 2026-12-21 WP16 built. `Draw2d` gains `rect`, `line`, `polyline`, `circle`, `ring` and `shape`
  returning `ShapeDraw`, `LineDraw` and `RingDraw`, kept as screen state in `Looks` (`ScreenShapes`)
  and reported by `TestScreen::drawn_shapes`. Shapes expand into frame rows of the scene's one sprite
  draw on slot 0's `shape_sheet()` with a 1×1 centred frame for crisp rects, pixel-snapped hairlines,
  polylines and rings (<=128 segments), and an analytic `SPRITE_DISC` frame kind in `pass.wgsl`.
  To hold the device-test ratchet, `sprite_colour`'s SDR/float device cases run as one case.
  Verified: WP16.1 (6/6 CPU), WP16.2 (8 Metal readings), WP16.3 (Chrome WebGPU), WP16.4 (outside game,
  `test_sdk_guides.py` 13/13, 1,610 doc tests). Evidence: `.orchestrate/evidence/RENDER-2D/WP16/`.
- 2026-12-21 WP16 review repair (`a73ec37d6`). Added analytic per-axis 1-output-pixel box coverage
  (`SPRITE_BOX` + 1.5-px per-axis vertex padding in `pass.wgsl`) for `FRAME_PIXEL`, shared one
  `shape_sprite_scene` constructor across `Hosted::new` and `install_program` (live reload), closed
  interior vertex notches on dashed polylines, and added direct empty-shapes row unit tests. Re-verified
  WP16.1–WP16.4 on Metal and Chrome WebGPU including clipped dashes, 1.5-px strokes, zoomed-out subpixel
  shapes, dashed polyline corners, and scene-rebuilding live reload.
- 2026-12-22 WP17 built (`522a4c66d`, rebased onto `eaa1ae385`). Authored `assets/effects/<name>.effect.ron`
  files validate in `thrum-cook`, generate `EffectAsset` constants in `src/art.rs`, and hot-reload with 0
  Cargo units via `reload_effects`. Closed-form CPU particle evaluation emits frame rows into the scene's
  one sprite draw (16×16 soft dot on slot 0 when no sprite is named), with `Draw2d::emit`/`EmitDraw`,
  `BurstDraw` overrides, `Scene::max_particles`, `Particles` setting, and `TestScreen::particles()`.
  Verified WP17.1–WP17.5 on Metal, Chrome WebGPU, outside game, SDK guide guard and `night-street`
  `Effects` scene (960 frames, 22.09 s realtime 1920×1080). Evidence: `.orchestrate/evidence/RENDER-2D/WP17/`.
- 2026-12-22 WP17.4's check timed out on the script's checkout: at a load of about 140 its cold tool build took
  15 minutes and the outside game's first `thrum check` took 7, all under the `gpu` lock. No assertion failed. The
  outside game's script now keeps its builds in `$TMPDIR/thrum-wp17-builds`, and its `warm` command fills that
  folder with no lock held. A run reuses the installed tool only at the same revision, and always makes the
  game, its cooked store and its pictures afresh. Engine code is unchanged. Log:
  `.orchestrate/evidence/RENDER-2D/WP17/warm.log`.
- 2026-12-22 WP17.5 recaptured, and its scene repaired. The earlier inspection passed wrongly: the rain read as snow,
  started below the view's top edge, and the tail broke into beads. Rain is now slanted streaks born above the view.
  Only `examples/night-street` changed. Verified: `inspection-mac.md` and a CPU test of even rain.
  - Proposal for a planner: an effect file has no way to point a particle along its path, so the scene needs five rain
    files and five turned drawings for one gust. A `facing` field that turns a particle to its velocity would need one.
  - Seen: `thrum run` writes an asset constant longer than 100 columns on one line and rustfmt splits it, so the
    catalog then reads as stale (T0612). The scene uses a shorter name.
