# WATERS log

- 2026-11-15 Repaired the second M1 review's connected-fill finding. Seeding,
  flood propagation, exterior-sea validation and continuous lookup now share
  the bilinear saddle's strict wet connectivity. Margin growth starts at the
  waterline, keeping it out of chart-owned water. All 32 water-model tests,
  strict Clippy and documentation checks pass, including mirrored/translated
  seed cells, remote diagonal necks, reversible stages, surface answers and
  stage/sea spill refusals. [M1 evidence](../../../.orchestrate/evidence/WATERS/M1.md) identifies
  CPU and Mac/Chrome proofs; GPU water quality and performance remain unclaimed.

- 2026-11-15 Fixed both verified findings from the first M1 review. Triangle
  rasterization tracks actual intersections separately from the uncovered-cell
  fallback. Continuous map lookup now checks monotone reach inside a bilinear
  cell, so a supported crest cannot lend support downhill. All 26 water-model
  tests pass, including below-fallback overlap order and subcell sea, basin and
  chart ridge regressions. The retained [M1 proof](../../../.orchestrate/evidence/WATERS/M1.md)
  identifies CPU and exact-baseline source revisions; no water GPU visuals or
  device performance are claimed.

- 2026-11-15 Resumed the surviving integration job after its shared GPU wait.
  It rebased cleanly onto main as `2c2679be` and refreshed every CPU item check,
  the sea-model tests, strict Clippy and documentation checks; all passed.
  Re-read the independent map, gains, conformance, joins and swash oracles and
  the provenance declaration. The fresh exact verifier is running on this source;
  [the retained target record](../../../.orchestrate/evidence/WATERS/M1-baselines.json) identifies
  the complete pass once promoted, separately from the earlier failed captures.

- 2026-11-15 Resolved the older CREATOR, CULLING and CLOUDS link repairs by
  retaining their upstream replacements; documentation checks passed. Consolidated
  unpublished WATERS work onto the current main base to avoid replaying superseded
  integration repairs. CPU evidence is refreshed if its revision is no longer an
  ancestor of the work being merged. Target proof and official merge remain owed.

- 2026-11-15 CPU proofs passed on `32382d0a`. The exact verifier then stopped at
  an incomplete native route capture: 434 submissions, 292 images and 142 ring
  omissions, with host load near 100. This is not a fresh baseline pass.
  [Diagnostic record](../../../.orchestrate/evidence/WATERS/M1-runtime-admission.json) retains
  the identity and observed contention; references and comparisons are unchanged.

- 2026-11-14 Resumed M1 with 91 GiB free, inspected the CPU oracle tests and
  provenance, and resolved the integration-only handoff conflict on rebase.
  The GPU-locked driver refreshes target proofs before the official merge;
  [M1 evidence](../../../.orchestrate/evidence/WATERS/M1.md) retains the source identities.

- 2026-11-14 After owned cache cleanup, retry `20261114-142437-51691` rebuilt all
  verifier artifacts and cooked content on `3ec5e9f6`, then the first native
  capture refused less than 16 GiB free. The observed remainder was 15.9546 GiB.
  [Admission record](../../../.orchestrate/evidence/WATERS/M1-disk-admission.json) and
  [handoff](../../../.orchestrate/evidence/WATERS/M1-handoff.md) preserve the source and remaining
  requirement. Shared disk headroom is needed for M1.11 and integration; no fresh
  baseline pass or merge is claimed. Owned rebuilt cache is selected for cleanup.

- 2026-11-14 A strict retry stopped before capture at the 16 GiB disk-admission
  floor. Verified all 481 decoded frames in the earlier identity-only failure;
  kept its discrepant frame and metadata, releasing 1.49 GB of matching bulk.
  Selected the owned reconstructible build cache for cleanup before retrying.
  No reference, tolerance, criterion or other builder's scratch was changed.

- 2026-11-14 Rebased with SEA's new crate registered alongside the water model.
  Fresh verification on `7cb8dd05` passed both native matrices and three Chrome
  sets. The fourth matched every pixel hash and exposure word but refused ordinal
  62's tick/alpha identity (182/0 versus 181/1). This suggests an interpolation
  boundary variation; its cause is unconfirmed. The failed candidate is retained
  in `tmp/baseline-guard/verify-20261114T123313.738319Z/` for diagnosis; references
  and tolerances are unchanged. [Continuation](../../../.orchestrate/evidence/WATERS/M1-handoff.md).

- 2026-11-14 Resumed integration: both native baseline matrices and all four
  Chrome sets passed on `343e6bd3` in 910.41 seconds; retained the fresh record and
  CPU test log in [M1 evidence](../../../.orchestrate/evidence/WATERS/M1.md). The first merge gate
  found two upstream APPLE-TILE handoff links to evidence not yet retained on main.
  Preserved their paths as text so repository link checks can run without claiming
  those artifacts are present. M1 criteria and builder results are unchanged.

- 2026-11-14 M1 builder implemented the CPU map, stages, joined rows, wave limits,
  surface oracle, triangle bed and conformance harness. All 24 water-model and ten
  sea-model tests passed, with strict Clippy and documentation checks; an analytic
  plane test covers the corrected chart level slope. [Evidence](../../../.orchestrate/evidence/WATERS/M1.md).
  Both native matrices and all four Chrome baselines passed on `2aba4634`.
  No GPU water surface, visual quality or device-performance result is claimed.

- 2026-11-14 Integration resumed after CLOUDS registration conflicts and low-disk
  admission. The rebase preserves both crates and the new design; M1 criteria are
  unchanged. The next native attempt stopped before its night capture when free
  space reached 15.989 GiB. All preceding comparisons matched. Removed 32 owned
  duplicate reference copies and superseded scratch after checking retained proofs;
  free space was then 20.7 GiB. `finish_m1.py` aligns the branch before verification,
  promotes only matching target proofs and runs the GPU-locked full gate and merge.

- 2026-11-14 Owner, through the lead, about `SEA`: "Please make sure the sea work is actually thinking about water
  as a whole. So puddles, rivers, water falls, streams, lakes, and more. We want something that's built
  cohesively." Earlier the same day, of clouds: "The agent should look at that work from first principles and
  figure out how to design the best possible atmospheric system for the thrum game engine."
- 2026-11-14 Planned from the lead's task on those words: one design for all water, a plan and a done-when file
  with eleven milestones. The module is named `WATERS` because `.orchestrate/evidence/water` already holds the 1 November
  water evidence and this Mac's file system does not tell `WATER` from `water`.
- 2026-11-14 Planner's decisions. Water is a map (where it lies and how it moves in bulk), waves on it, material
  it carries and one optics, and each kind of water is data for those. Bodies are a sea, a basin or a chart.
  Every body reads `SEA`'s one wave field through four gains, from its fetch and its depth. Flow is prepared
  once, not simulated live. The surface is drawn body by body and shaded by the body the map names at each pixel.
- 2026-11-14 Changed from the sea design: the scene is copied wherever water is thin enough to see through or
  still enough to mirror (nothing on an open sea), water reflects what is on screen, interaction waves take the
  depth from a few computed depths blended per cell, die on dry ground and are carried by the current, and foam
  is born where the depth takes power from the waves. Kept: the query, eWave on two banded levels, the
  reaction-force source, four foam stocks, the frame contract, the two endpoints, capabilities, cost records.
- 2026-11-14 Milestones. M1 is the CPU map and needs `SEA:M1`. M2 to M11 carry `SEA`'s old M3 to M10: each item
  those claims reach was written again, and items were added for the map, a lake and a beach (M4), floating
  inland, rings at depth, shore foam, the bed and the shore's reflection, and a hand-made channel (M9) that
  proves the chart `RIVERS` will write. `CLOUDS` M11 now waits on M8 here.
- 2026-11-14 Planner's reproductions, in [the evidence folder](../../../.orchestrate/evidence/WATERS/design-proof/). Part H:
  depth bins a factor of two apart carry waves within 1.6% of the finite-depth speed and take under 0.3% of
  their height a second; one operator at a pond's mean depth is 23% fast in its shallows. Part I: at 10 m/s a
  lake with 1 km of fetch takes 0, 0.25, 1 and 1 of the four wave layers, and 1 m of depth holds a 2.1 m sea to
  0.28 of its height.
- 2026-11-14 Asks of other modules: the three seam rulings `SEA` had, now
  [rulings for `WATERS`](../ARCHITECTURE.md#seam-rulings-for-waters), and nothing new. The bed is the game's to
  give. `RIVERS` and `PUDDLES` have briefs in the module list; the wetness of ground will need a ruling with the
  forward pass's owner when `PUDDLES` is planned.
- 2026-11-14 Not read for the design: the Far Cry 5 water talk, Uncharted 4's rapids talk, Fluid Flux's
  documentation and Barnes 2014. Unreal's, HDRP's and Crest's pages were read as fetched summaries. Thornton and
  Guza's ratio and the JONSWAP growth relations are from memory; part I reproduces the second.
- 2026-11-14 [Design review](../../../.orchestrate/evidence/WATERS/design-review.md): Design Changes Requested, four Must Fix
  findings. Hard precedence left a step where two bodies meet; zeroing dry cells did not stop the FFT step
  crossing land; the depth limit pinned the waterline the items asked to move; and the depth bins neither
  covered a mixed window nor were the operator the proof measured.
- 2026-11-14 Re-planned for finding 1. Joins are in the map: a chart has a source end and a mouth, and its row is
  mixed toward the joined body's by a prepared weight and, at the mouth, by backwater. Stages have declared
  ranges, and preparation refuses a chart its banks do not hold and a basin that spills. M1.2, M1.3, M9.1, M9.3,
  M9.4 and M10.4 written again; M1.12 added. Part K: steps of 0.5 to 1.5 m become none.
- 2026-11-14 Re-planned for finding 2. Each connected region of a window's still water is solved alone, so
  nothing passes between two waters; thin land inside one region leaks up to 3%, declared. A level makes at most
  16 solves. M6.4, M6.10 and M6.12 written again. Part J reproduces the review's 3.2% and measures 0 with regions.
- 2026-11-14 Re-planned for finding 3. The depth limit takes a swash depth, the map names a shore margin, and
  the waterline runs up and back; sand the waves wash is drawn as a film that holds the foam. Run-up is kept, not
  deferred. M1.5, M1.6, M4.2, M4.5, M5.1 and M7.9 written again; M1.13, M4.10 and M7.15 added. Part L: 6.7 m of
  travel on a 1 in 10 beach in a 2.1 m sea, against none before.
- 2026-11-14 Re-planned for finding 4. The update carries the depth in its coefficients (`D = k tanh(kd)`); each
  level has a fixed ladder of depths a factor of two apart ending in the deep operator, blended per cell in the
  square root of depth, with a rest operator below. M6.2 written again from part H, which now measures that
  operator on fields: phase speed within 2.1%, group speed within 4.4%, no growth, steps of 1 and 8 ticks. A
  factor of three on the far level was tried and dropped: group speed off by 10%.
- 2026-11-14 The review's suggestions, both taken. Basin merging is a named seam question in `PUDDLES`' brief,
  and the plan's order now matches the module list (`RIVERS` is planned before M9). Foam on the lake's shore is
  in proportion to the power its waves lose, not none: M7.5 and M7.9 say so.
- 2026-11-14 Second [design review](../../../.orchestrate/evidence/WATERS/design-review.md): Design Changes Requested, two Must
  Fix findings. The swash depth, one number for each body, sat outside the join's mix, so the surface after its
  depth limit could step at a shallow mouth (0.21 m in its case); and M7.9 asked foam to ride the sheet up the
  sand while the transport said nothing carries it shoreward.
- 2026-11-14 Re-planned for finding 1. A reader takes nothing from a body but its row: the swash depth, the wave
  support and the depth limit follow from the row's gains at the point, so they meet across an end as the row
  does. M1.4 says what a swell adds to a body's own gains (nothing) in place of "enters no basin and no chart".
  M1.5, M1.12, M9.1 and M9.3 written again, with a shallow end in each join item. Part K now assembles the
  surface after the limit: the review's 0.21 m becomes none.
- 2026-11-14 Found while fixing finding 1, and fixed. Backwater measured from the sea's still level left the
  sea's swash sheet up to 0.10 m from the chart's on a low bank beside a mouth. It is now measured from the
  sea's reach, its level plus 0.175 of the margin height (part K, M1.12).
- 2026-11-14 Re-planned for finding 2, by adding the mechanism and keeping M7.9's words. While the swash's sheet
  rises at a place the foam's drift gains the velocity of its lines of equal thickness, bounded; while it falls,
  nothing, so foam is pushed up the sand and left. The transport keeps what it moves. M7.2 written again, M7.16
  added. Part M: a patch moves 3 m up a 1 in 10 beach in three waves, in steps of 1 and 8 ticks; with the
  current's and wind's drift alone, not at all. Not chosen: narrowing M7.9 to foam born under the sheet.
- 2026-11-14 The second review's suggestions, both taken. The film writes no scene depth, so M4.10's depth line
  is the sheet's alone (M4.10, M7.15). Part J's leak figures are stated with their cases and as examples, not a
  bound for every obstacle.
- 2026-11-14 The plan's note under M5 was removed to keep the plan inside its word limit: the design already
  says the craft and its physics are game code.
- 2026-11-14 Owner, through the lead, overturning three assumptions of this plan: "Scenery reflections we must
  have, that's a main stay in high quality modern games. That's the standard we're after. Camera being able to
  go under water we need to support as well. Breaking waves is something we'd like to have as well."
- 2026-11-14 Re-planned on those words. Replaced: "surf is not planned", "scenery off screen is not reflected;
  no module plans the probe", and "a camera that stays above the water". Kept: one water surface in a column,
  and no caustics, which the owner did not name. Cues W7 to W9 added, with their research and reproductions
  N to Q in [the evidence folder](../../../.orchestrate/evidence/WATERS/design-proof/) (`surf_view_proof.py`).
- 2026-11-14 Surf, decided. Each long wave carries a phase lag solved over the bed (an eikonal first arrival,
  for the lattice's eight directions, wavelengths a factor of two apart and stages 0.5 m apart), a shoaling
  height and an exposure, and a crest takes one breaker section by its breaking index, as Horizon bakes one. The depth
  limit and the swash stand. Not chosen: a shore wave train apart from the sea's own, a pointwise transform
  (crests drift), baked simulations along drawn fronts, and a live Boussinesq window, which stays the route
  if the section cannot reach the look. Tried in part N and dropped: blending stages 1 m apart (14% off).
- 2026-11-14 Mirrored scenery, decided. The scene is drawn again from the camera's mirror image, and the
  water reads it with two fixed-point corrections against its depth (part P: 0.09% median error, where the
  plain planar lookup is 11% off). The draw is a new module's, `SCENE-VIEWS`, with a brief and an interface
  in the module list; only M14 waits for it. Not chosen: a probe (parts a reflection from its foot), ray
  query (experimental on Metal in wgpu, absent from WebGPU), a screen trace alone.
- 2026-11-14 Under water, decided. A lens test for each pixel against the surface's own function, the surface
  drawn two-sided with Snell's window and total reflection, and the water between composed from the gather
  in the water's own pass (part Q).
- 2026-11-14 Milestones. Added M12 (surf on the CPU, after M1), M13 (surf drawn, after M7), M15 (under water,
  after M9) and M14 (mirrored scenery, after M10, on `SCENE-VIEWS:M1`). Existing numbers are kept because
  `CLOUDS` M11 and the briefs name them, so the file's order is the build order. Written again: M8.5, M10.8,
  M10.9, M10.12, M11.2, M11.8 and M11.9; M10.14 added. M1 to M7 and M9 are unchanged, word for word.
- 2026-11-14 M1 is not changed by this. Surf is a capability, so M1's model, items and tests stand without it,
  and M12 extends the crate M1 creates. The section fades out inshore of the draw-back depth so that M1.13's
  closed form holds with surf on (part O).
- 2026-11-14 `SEA` is asked for nothing and its files are unchanged: the transform extends its two crates in
  M13, after its last milestone. `CLOUDS` is unchanged.
- 2026-11-14 Not read for the revision: a frame study of Red Dead Redemption 2 or Sea of Thieves, and Abreu
  2010. Ruessink 2012, Komar and Gaughan's formula and McCowan's ratio are from memory or abstracts; part O
  holds the second.
- 2026-11-14 The lead, on the bar the owner's words of that day set ("Scenery reflections we must have ...
  That's the standard we're after. Camera being able to go under water we need to support as well."): "The
  WATERS re-plan of that day left out caustics, underwater light shafts and exposure that adapts under water,
  which are standard in high-end underwater views; bring the underwater view up to that bar in WATERS (or the
  owning module), and plan the new module SCENE-VIEWS that WATERS M14 depends on. Choose methods from first
  principles and current practice. Do not change WATERS M1, which is being built."
- 2026-11-14 Re-planned on that task. Replaced: "no caustics and no shafts of light", "the exposure scale is
  the sky's, so deep water is dark" and risk 24 as a declared defect. Cues W10 to W12 added, with their
  research and reproductions R to T in [the evidence folder](../../../.orchestrate/evidence/WATERS/design-proof/)
  (`under_light_proof.py`). Still not built, and now an assumption: drops on the lens, particles and bubbles.
- 2026-11-14 Light under water, decided: one caustic field. The surface's light is carried down its refracted
  rays onto thirteen depths a factor of √2 apart, each cell spread over where it lands, blurred by depth times
  the slope the cells do not resolve. What lies under water takes it on its direct Sun in the forward pass,
  so a shadow holds no net. Not chosen: a played texture, one plane for every depth (part R5: r = 0.30 at
  4 m), a backward one-sheet lookup (does not conserve light), ray tracing (not portable).
- 2026-11-14 Shafts, decided: the beam's once-scattered light, with the water type's phase function, as a
  closed form plus a march of what the field and the scene's Sun visibility change, in the water's own
  composition. Not chosen: screen streaks from the Sun, and `ATMOSPHERE`'s view volume, whose Sun path is
  straight. Under water the Sun's path bends once for every reader, so shadows on the bed, the dark under a
  hull and the beams agree.
- 2026-11-14 The meter, decided: V4's incident meter reads the light at the lens. The model gives the factor
  and the game puts it, raised to an adaptation share, in its camera request. Not chosen: a meter on the
  picture. The share starts at 0.75 and is tuned in M16; it is an assumption in the plan.
- 2026-11-14 Milestones. M16 added after M15 with thirteen items. Written again where the task's words reach:
  M15's quality bar, M10.12, M10.14 and M11.9. M14 now waits for `SCENE-VIEWS:M3`, the milestone with cooked
  placements and Chrome, in place of its M1. M1's items and its note are unchanged, word for word, and M16
  asks nothing of the crate M1 builds beyond new functions.
- 2026-11-14 Asks of other modules: [rulings 5 to 7](../ARCHITECTURE.md#seam-rulings-for-waters), a Sun-path
  factor and a lent Sun visibility with `ATMOSPHERE`, and a medium factor on the meter with
  `APPLE-PRESENTATION`. No item of either changes. The mirror section now says the water filters the view's
  one level itself and asks for a rigid camera, as [SCENE-VIEWS](../SCENE-VIEWS/DESIGN.md) lends it.
- 2026-11-14 Not read for the second revision: how Sea of Thieves or Subnautica draw caustics and shafts,
  Wallace's article itself (a search summary was read), and any measured caustic contrast. Cox and Munk's
  slope law and Petzold's mean cosine are from memory.
- 2026-11-14 `RIVERS` was planned ([design](../RIVERS/DESIGN.md)). [Seven rulings](../ARCHITECTURE.md#seam-rulings-for-rivers)
  say what its builder adds in this module's crates: brink ends, flow samples a gauge reads between, two flow
  bands, births from a chart's loss and at a plunge, a region's mean current weighted by its waves, a river
  selection in the example, and a fall's sheet drawn before the gather. Two replace what
  [this design](DESIGN.md#what-the-later-modules-build-on) expected of `RIVERS`: roughness as a gain on the
  wind's cascades, and a reach that keeps its prepared flow whatever its source's stage. No item, test or
  bound here changes, and M9's stand-in channel stays as built.
- 2026-11-14 `PUDDLES` planned. [Seven rulings](../ARCHITECTURE.md#seam-rulings-for-puddles) say what its
  builder adds in this module's crates: a hollows body in the map, a fine interaction level, rain bands, and
  the film drawn over standing rain water. Three replace what
  [this design](DESIGN.md#what-the-later-modules-build-on) expected of `PUDDLES`: a puddle as a basin whose
  stage rain raises, a drop as an impulse record, and a film only on a shore. The question this design left
  it, how basins that overflow merge and part, is settled without changing a basin: two basins that would
  merge are still refused. No item, test or bound here changes.
- 2026-11-14 `SCENE-VIEWS`' design review found that an image holding the air of the whole unfolded path cannot
  be undone by subtracting the camera's lent in-scatter: the phase angle, the Sun's visibility and any fog on
  the camera's stretch differ from the straight line's. Settled with `SCENE-VIEWS` and the module list: a
  mirror view's air starts at its plane, the image holds the water-to-body stretch alone, and the optics
  equation applies the camera-to-water stretch once. The mirror section's units, request and declared
  approximations and M14.2's question now say so. No other item changed.
- 2026-11-14 `PUDDLES`' design review found that a hollows body mirrored about the mean of its ground loses
  the foot of anything standing in a lower puddle. [Ruling 8 for `PUDDLES`](../ARCHITECTURE.md#seam-rulings-for-puddles)
  gives a hollows body bands of levels in the mirror's selection, built by `PUDDLES` M7. This module's rule
  for its own bodies is unchanged; the same cut applies to a channel that lies below the lake it shares a
  plane with, which M14.5's inspection of the channel's source end is the place to see.
- 2026-11-14 `RIVERS`' design review replaced the weighted mean current of its ruling 5 with a current ladder
  in the interaction step, and gave a chart's samples a wetting gauge (ruling 2). Both are built by `RIVERS`
  behind declarations no scene of this module makes.
- 2026-11-14 `SCENE-VIEWS`' second design review settled what a mirror view's air is held to: `ATMOSPHERE`'s
  aerial product for an observer where the line crosses the plane, drawn by the main view from that point
  ([its design](../SCENE-VIEWS/DESIGN.md#what-a-views-air-is-held-to)). M14.2's water-to-panel stretch can
  take its expected value the same way. `RIVERS`' second review had the solve write a chart's wetting gauges
  from each inflow as well as from the lower sample's water (ruling 2). No text, item or bound here changed.
- 2026-11-14 `SCENE-VIEWS`' third design review: air from the plane now needs a level plane, and a view's
  volume is `ATMOSPHERE`'s for an observer at the plane's height
  ([its design](../SCENE-VIEWS/DESIGN.md#what-a-view-owns-and-what-it-shares)). A mirror's plane here is a
  body's level, so no text, item or bound here changed. For M14's builder: near sea level `ATMOSPHERE`'s
  product thins haze just above the horizon, in the main view and in a mirror alike
  ([part F](../../../.orchestrate/evidence/SCENE-VIEWS/design-proof/README.md)), so M14.2's panel wants a line well above it.
- 2026-11-14 `ATMOSPHERE` planned its M9, [the air at the ground](../ATMOSPHERE/DESIGN.md#the-air-at-the-ground):
  the aerial pass carries a line of sight on under the model's ground, so the sea and whatever stands just
  above its horizon take the haze of their own lines. M2 now waits for `ATMOSPHERE:M9`, because M2.2 and M2.3
  judge the horizon and the far sea's haze from 2 m and 40 m, where the old stop took up to 72% of the sea's
  in-scatter, in bands that moved with the camera. No text, item or bound here changed. The note above for
  M14's builder holds only until M9 is Done.
- 2026-11-14 [The design review of the surf, mirror and underwater revisions](../../../.orchestrate/evidence/WATERS/design-review.md)
  asked for changes, three Must Fix. Re-planned; M1 is untouched. (1) Water that land encloses has no path to
  the bed's edge, so its long waves now start at its own waterline where that faces the wave, and their
  exposure is the share of the declared fetch upwind; the sea's rule and its lee shelter stand. M12.1 says
  which water its edge rule covers, M12.11 is new, and M13.1's bed gains such a lake. (2) Under a thrown
  crest the query, the model and the lens find the highest surface by a bounded scan of the throw, held to
  a cut of the section made in the test; M12.6, M13.3 and M15.1 rewritten. Continued below.
- 2026-11-14 The same re-plan, continued. (3) The two blends together are 4.1% and 9.3% out against the
  dispersion relation, and the first-order solve adds up to 6%, so M12.2 now holds the blend to a lag solved
  for the component's own wavelength and stage, within 7% and 13% where the design measured 5.0% and 8.0%,
  and a component with no blend must fail. Suggestions taken: the foam's conservation is scoped to cover
  under the cap, and the caustic mask's use of the level is declared. The figures are parts U to W of
  [the design proof](../../../.orchestrate/evidence/WATERS/design-proof/README.md).
- 2026-11-14 [The fifth design review](../../../.orchestrate/evidence/WATERS/design-review.md) asked for changes, one Must Fix:
  the scan of the throw inverts a straight section and not the assembled sheet, where a surface arrives from
  beside the line through the point and from an envelope larger than the point's. Re-planned; M1 is untouched.
  The highest surface is now a cut of the sheet: forward evaluation on a 0.25 m lattice of rest places fixed in
  the world, over the cells within a throw reach that needs no wave evaluated, refined on the assembled map.
  Part X of [the design proof](../../../.orchestrate/evidence/WATERS/design-proof/README.md) holds it to a cut eight times
  finer on three sheets, the review's among them. Continued below.
- 2026-11-14 The same re-plan, continued. M12.12 is new and takes the highest surface from M12.6; M13.3 and
  M15.1 put their lip under two crossing trains; M12.8 and M13.12 record the cut's cost, about 1,200 to 5,500
  nodes a point where the scan took 40; M13.2 names the bed's pyramid. The breaker's look, the lags and every
  seam with `SEA`, `RIVERS`, `PUDDLES`, `SCENE-VIEWS`, `ATMOSPHERE` and `CLOUDS` are unchanged. Neither
  Suggestion was taken: M16's waterline crossing and a lake's surf by eye stay as the review left them.
- 2026-11-14 M11 now waits for `APPLE-PRESENTATION:M7` and `M8`, the governor and MetalFX, which have done-when
  entries from today. M11.1 is unchanged. The design is unchanged.
- 2026-11-15 Built M12's CPU lag ladder, sector exposure, shoaling, breaker section and highest-sheet cut,
  with optional surf on the existing map and shared join weights. No GPU surf or game content was added.
  [CPU proof](../../../.orchestrate/evidence/WATERS/M12.md) records 59 passing model tests, strict Clippy and independent
  Snell, fetch, swash and fine forward-cut references, including the actual prepared surface and reach.
  [Cost](../../../.orchestrate/evidence/WATERS/M12-preparation.md) records preparation bytes/time and six column probes.
  Earlier incomplete baseline captures remain diagnostic history; the current shared main-branch
  `exact-images` check supplies M12.10's proof after integration. GPU surf and its appearance remain for M13.
- 2026-11-16 M12's post-merge gate exposed a watcher publication timeout. Added bounded stat-cache
  reconciliation to recover delayed or absent notifications, retaining the original debounce and test deadline.
  [Recovery proof](../../../.orchestrate/evidence/WATERS/M12-watch-recovery.md) records the native trace, no-notification
  edit/add/remove/idle regression, cooker regressions and strict Clippy. The water model is unchanged.
- 2026-11-16 Reconciled M12's retained watcher regression with creator's landed shared fixture and adaptive
  sweep API after the merge gate found duplicate helper types. The original ten-second watchdog remains.
  [Integration proof](../../../.orchestrate/evidence/WATERS/M12-watch-recovery.md#integration-with-the-creators-sweep)
  records eight watcher tests, four server/watch tests and strict cooker Clippy passing on the Mac.

- 2026-11-16 M2 stopped on M2.2: from 40 m up the crests were round and a smooth belt lay under the horizon, after
  eight tuning attempts ([handoff](../../../.orchestrate/evidence/WATERS/M2-handoff.md)). The lead's task was to settle the approach
  at the same bar, preferring what current engines ship. The planner read the branch's shaders and found two causes
  in the representation, not the tuning. The long-wave cache stores the map inverted onto a fixed world grid, and
  vertices move only vertically, so a crest turns over a texel. Every layer is read from storage buffers at mips
  0, 4 and 8, chosen by the footprint's longest side, which collapses the sea to one variance about 600 m out.
- 2026-11-16 Parts Y and Z of [the design proof](../../../.orchestrate/evidence/WATERS/design-proof/README.md) measure both. Part Y
  predicts the belt 61 rows under the horizon, where the opinions saw 50 to 70. In part Z, the forward form draws
  a 53 m crest within 1.3 to 2.3 times its width, where the world grid draws it 8 to 28 times too wide.
  Decided, in [the surface](DESIGN.md#the-surface-and-the-frame-contract): layers are drawn forward from the rest
  place, read as mipped LEAN textures through anisotropic filtering, keep everything they drop as covariance, take
  far light from the slope distribution's BRDF with no ground-side sky, and carry the thin-crest term from M2.
- 2026-11-16 The bar stands. Its "band" now has the meaning M2.2's inspection gives: a strip with an edge or a tone
  step, which excludes the last rows, where only statistics are physical. M2.10 is added, and `SEA`'s cache test
  changes its oracle to the forward evaluation, under the same bounds. M2's other items are unchanged, word for word.
  Risk 30 covers devices that admit less anisotropy. Not chosen: moving the long waves into FFT cascades, because
  the analytic layer is not what failed.
- 2026-11-16 The M2 continuation put M2.10 before the next M2.2 inspection. Its integration notes identified
  the concurrent `thrum-app` edits in `CREATOR` M2 and M3 and the `thrum-sea` transform repack in
  `REVIEW-ENGINE` M5.
- 2026-11-16 Built M2's open-sea contribution, ticking water example, depth-writing late pass and capture/cost tools.
  Mac Metal probes verify submitted depth, CPU-model motion on tick/repeat frames, history resets and live stage changes.
  Corrected coherent Fourier phases, shared Fresnel/exposure composition and world-space cascade normals.
  Three fresh builder opinions still find rounded crests; the design's three-look stop rule was reached.
  The profile diagnostic identifies an untried larger permitted choppiness, not a proof that the model cannot work.
  [Evidence](../../../.orchestrate/evidence/WATERS/M2.md) separates that visual finding from functional and device proof.
- 2026-11-16 Resumed M2 at `69a7ba617`; its scene, frame-contract and stage checks pass again on Metal.
  Preserved the selected rounded-crest failure and verified recovery from the local evidence store.
  The first paired cost run failed with missing GPU durations and timing faults; its cause is unconfirmed.
  No fourth visual attempt was made under the design's three-look stop rule.
  [Handoff](../../../.orchestrate/evidence/WATERS/M2-handoff.md) asks the lead/planner for direction and records both issues.
- 2026-11-16 The owner directed M2 to continue after the three-look stop. Testing the existing profile's
  larger permitted long-wave choppiness, 0.9 with the same 0.45 contraction budget.
  Diagnosed the missing cost times as Metal's invalid end timestamps on empty Sun-shadow passes.
  The paired scene now keeps the same calibration float and sky in both arms at the same world times;
  only water differs. Empty-caster timing reporting is a renderer follow-up, not a zero-duration claim.
- 2026-11-16 The larger choppiness and a developing-wind fetch each failed fresh opinions on crest shape.
  Diagnosed the spectrum's broad swell weighting: it spread its energy into crossing directions.
  Corrected directional weights inside the existing spectrum model, conserving each band's variance and
  swell height on rotation; the wind, swell, component count, phase identities and GPU evaluator remain shared.
  The angular regression and spectrum's independent energy checks pass; the next submitted look judges quality.
- 2026-11-16 Continued the numerical diagnosis under the owner's carry-on direction: the CPU oracle already
  admits contraction below one, but the GPU's old 24-iteration cap forced a 0.5 restriction and q≤1.
  Expanded the existing profile to q≤4 and contraction below 0.9, with a 256-iteration cap and the same early exit.
  Native and portable Metal probes at contraction 0.89 match the independent oracle; the old cap fails a
  near-crest slope control. The example selects a 0.85 bound. No wave mechanism or CPU oracle was replaced.
- 2026-11-16 Tightened that numerical account: the shared CPU model now owns the largest eigenvalue of
  sum(q*a/k · k*kᵀ), a uniform bound on every phase's symmetric displacement differential.
  This retains contractivity while avoiding the trace's false rejection of orthogonal trains.
  A separable crossing-wave closed form passes on the CPU; native/portable GPU probes include that case.
  Water's admission and the example's profile use that same authority, without an allocation in frame validation.
- 2026-11-16 Corrected the geometry-to-BRDF transition: sky reflection and transmission now use the visible
  unresolved slope distribution's mean dielectric reflectance, instead of a perfectly flat facet at the horizon.
  The full short-wave covariance is transported through the horizontal map before that average.
  A Metal probe agrees with independent Box-Muller integration and rejects the flat-mirror negative control;
  the zero-variance limit and lent record layouts pass. The same lent sky, Sun and exposure remain the only light.
- 2026-11-16 The paired diagnostic exposed 34–43 ms long-wave passes: fixed-point iterations were stalling
  at binary32's phase/coordinate precision after the cap increased. Reduced the base phase before adding the
  local inverse offset and stopped at a 10 micrometre plus relative residual. Compressed native/portable
  probes remain below 0.011 mm height error and 0.000059 slope error, with the old-cap control still failing.
  The scene now orbits one declared inspection area, so both wind bearings face the same wave train.
- 2026-11-16 Current source `ef259d1f1` passes scene, frame-contract, stage and paired-cost Metal checks.
  Fixed shared-light inspection and fresh elapsed-motion opinion support M2.3 and M2.5; M2.7 now has valid timings.
  Stronger swell and delayed cache LOD still fail fresh opinions on crest shape and the elevated horizon belt.
  M2.2 remains open; proposing planner diagnosis of geometric/cache-to-statistical transition without lowering its bar.
  [Handoff](../../../.orchestrate/evidence/WATERS/M2-handoff.md) retains attempts, current proofs and the unmerged checkpoint.
- 2026-11-16 Built the approved forward rest-sheet cache and full filterable LEAN pyramids, with 16x
  anisotropic reads, omitted-wave covariance and sky-only facet reflection. Native/portable texture errors
  stay below 0.932 mm height and 0.000122 slope; [proof](../../../.orchestrate/evidence/WATERS/M2-forward.md).
  Fresh opinions pass the named crest/horizon/light cues after height/compression crest in-scatter;
  rectangular near-field highlights remain a disclosed limitation. The motion proof selects jittered TAAU.
  [Cost](../../../.orchestrate/evidence/WATERS/M2-cost.md): forward cache about 0.354 ms, above the 0.2–0.3 ms estimate;
  qualified cadence and remaining optimization stay with M11. Integration runs the full project gate.
- 2026-11-16 Extended M2.10's readback to SEA's 20 m/s envelope: single-half displacement missed the
  height bound by 6.17 mm. Paired high/residual displacement in the same five texture planes now keeps
  every texel below 0.0392 mm height and 0.000244 slope on native/portable Metal, at both ages and winds.
  Full mip averages retain the residual carry; optional float16 arithmetic is unnecessary. The new
  frame-contract probe passes. Allocation is unchanged; [paired cost](../../../.orchestrate/evidence/WATERS/M2-cost.md)
  records the extra vertex read. The queued pre-correction merge was withdrawn before resubmission.
- 2026-11-17 Integrated M2's three remaining precision commits on current main after confirming the
  earlier checkpoint was already present under rewritten hashes. The full `./dev check` passed and
  `fa59e2679` merged. Refreshed six fixed views and a 310-frame realtime pan on that merged source,
  with zero omissions; [final evidence](../../../.orchestrate/evidence/WATERS/M2-merged.md) records recovery and inspection.
  Rectangular foreground highlights and concurrent-load cost tripwires remain disclosed; physical
  cadence stays unqualified. The script owns the milestone's next status and review.
- 2026-11-17 Corrected the first review's near-water lattice by reconstructing magnified LEAN moments
  with positive cubic weights. A Metal probe matches independent convolution, retains covariance and
  leaves minified reads unchanged; [proof and fresh opinion](../../../.orchestrate/evidence/WATERS/M2-reconstruction.md).
  The first new look passes the six spatial/light views. A one-second observer now fits its existing
  queues without writer progress; its 94-frame pan has zero omissions and sampled motion passes.
  Surface sampling costs about 26% more in the concurrent-load paired run; the named tripwires and
  M11 follow-ups are in [cost](../../../.orchestrate/evidence/WATERS/M2-cost.md). No physical cadence is qualified.
- 2026-11-17 Merged the reconstruction correction at `387d5a69d` after the full project gate passed.
  Rebuilt and captured that merged source: all six fixed views are pixel-identical to the fresh-opinion
  candidate; the final bounded pan has 101 frames and zero omissions. [Selected proof](../../../.orchestrate/evidence/WATERS/M2-r1.md)
  records source comparisons, recovery and inspection. Independent review and physical cadence remain separate.
- 2026-11-17 Built M3's Chrome route, hidden-world clock, graphics recovery and bounded submitted-output tools.
  Hardware Chrome passes the first-frame and seven-checkpoint CPU-oracle trace, including real tab visibility
  and destruction/replacement of its device, with no validation faults. [Numerical proof](../../../.orchestrate/evidence/WATERS/M3.md)
  keeps these target results separate from the fixed/motion inspections recorded after integration.
  The browser check is `scripts/check_water_browser.mjs`, following `scripts/check_v1_browser.mjs`.
- 2026-11-17 M3 merged at `07cecc854` after the full project gate passed for its integration batch.
  Captured four Chrome and six portable Metal fixed views, plus 62 contiguous Chrome pan frames with no omissions.
  Builder and fresh visual inspection pass the named cues; the clip's phase-sampling limit and page clock remain explicit.
  [Final proof](../../../.orchestrate/evidence/WATERS/M3.md) records pixel comparisons and verified archive recovery. Physical cadence is unqualified.
- 2026-11-17 Corrected M3's reviewed resume clock: pause discards the partial tick, and resume holds the
  committed endpoint until a new full tick commits. Rust regressions and ten hardware Chrome field checkpoints
  pass, including independent hold/commit expectations, a hitch and device replacement, with no validation faults.
  [Resume proof](../../../.orchestrate/evidence/WATERS/M3-resume.md) records exact source/Wasm identity and numerical bounds.
  The passed visual judgments remain scoped to their retained captures; physical cadence remains unqualified.
- 2026-11-17 M3's resume correction merged at `e5de7027e` after the full project gate passed.
  [Fresh submitted output](../../../.orchestrate/evidence/WATERS/M3-resume-visual.md) matches all retained Chrome and portable
  Metal fixed pixels exactly. All 53 consecutive Chrome pan crops were inspected, with zero capture omissions.
  A 99.9 ms page callback gap and 116.6 ms submission gap are recorded separately from field continuity;
  neither this capture-ON run nor its page clock qualifies physical cadence.
- 2026-11-17 Diagnosed M3.5's shared-check wait: Chrome capture failed before rendering because the
  repository-wide source listing exceeded Node's output buffer. The driver's owner already merged
  `8c6dc8847`; a CPU check confirms its scoped list preserves every hashed path at both historical commits.
  [Follow-up](../../../.orchestrate/evidence/WATERS/M3-exact-check-followup.md) separates that verified cause and fix from
  the shared runner's still-pending coverage proof. No baseline, comparison or WATERS runtime changed.
- 2026-11-17 Diagnosed the clean-checkout M3 gate's unstable rustc incremental fingerprints.
  Both verification launchers now disable the incremental query cache; other commands retain their setting.
  Chrome first-frame and lifecycle checks pass, and `clock_spans` executes without the compiler panic.
  The builder's full gate reached later GPU tests before its 600-second limit; the merge gate proves integration.
  [Compiler-cache evidence](../../../.orchestrate/evidence/WATERS/M3-compiler-cache.md) separates these results and limits.

- 2026-11-17 Human: "Ok let's lower the bar." The most plausible result as fast as possible, not physical accuracy; references become
  diagnostics. Plan, for M4 onward (M3, Ready for Review, is untouched): dropped M6.1, M6.2, M7.1, M7.16, M8.8, M15.2 and M16.3, which
  held CPU references and optics equations to closed forms. Rewritten without reference bounds: M4.1, M4.10, M6.3, M6.7, M6.11, M6.13,
  M7.2, M7.11, M7.13, M7.15, M9.1, M9.2, M13.1, M13.10, M14.1, M15.7, M16.1, M16.2, M16.4 and M11.4. Kept: the map, the long waves
  and the body query against the model, the frame contract and lifecycle. Ten cost records pass on their check alone. The design's
  handoff states the bar. No item of a Done milestone changed.

- 2026-11-18 Design review of `8de6cef92` asked for six changes; all taken, under the owner's bar (no item holds a look to a reference).
  M16.1 no longer asks the caustic field to fade with depth (its contrast rises; the receiver's falls), and new M16.14 holds the bed's
  shadow and the shafts' to one Sun-visibility point, named in M16.10. New M8.12 and M15.11 test exposure and each medium applied once.
  New M6.15, and M6.11 in Chrome, hold a query's wake height to the wake's own state. M7.13 states a hitch as one elapsed step, ageing
  included. M14.1 and M14.8 keep only the flat-water projection; M14.4 judges attachment as wind rises. The cue table marks diagnostics
  (the review's Suggestion). The see-through ray's down-path rate now reads `K`, as under water. M3 and Done milestones are untouched.

- 2026-11-18 Design review of `0fa0fb62710a` passed five of the six earlier findings and kept one: M16.14 found the shafts' shadow as
  water that "stores no marched light", which a correct march fails, because under a blocker the marched part is negative (−0.24 of
  `J_s p` at the item's 6 m and 20° Sun) and zero beside it. M16.14 now finds that patch, in a calm, as the water just above the bed
  that the shaft pass leaves darker than with the box taken away, and M16.10 names the same criterion for Chrome. The design states
  that the marched part is signed and kept signed to the sum. No brightness or displacement is held to a number. The review made no
  Suggestions. No other item changed.

- 2026-11-18 M3 now reads its browser frame clock directly from successful submissions.
  Hardware Chrome passed 11 oracle checkpoints and agreed with captured submission 632 after the
  completion history filled. The runtime merged at `e9a449b08` after `./dev check` passed.
  [Target evidence](../../../.orchestrate/evidence/WATERS/M3-frame-report.md) includes four new Chrome/Metal fixed
  pairs and a 62-frame Chrome pan on the merged runtime. Callback timing measures the page clock.

- 2026-11-18 Built M4's camera-independent map sampler, indexed body draws and the island's sea, lake and pond.
  Metal checks passed for map and gains, pixel ownership and hidden overlap, stage and history, and the submitted
  swash cut. Hardware Chrome drew all three bodies and passed the f64 map comparison inside its binding limits.
  [M4 evidence](../../../.orchestrate/evidence/WATERS/M4.md) links fixed and realtime inspections and the paired island cost.
  The thin sheet blends directly into the opaque colour. Refracted lookup and qualified device timing are later work.

- 2026-11-18 M4.6 compares submitted coverage against an opaque-depth control at the sill and bank.
  The Metal control confirmed that reset history makes dry ground reactive. The lake sweep still checks the
  submitted level and motion across the stage edits. [Target run](../../../.orchestrate/evidence/WATERS/M4-checks.txt).

- 2026-11-18 M4 review fixes sample stage and sill connectivity at presentation time and keep the
  previous submitted level for motion. Metal passed 40 fractional-stage samples. The calm shoreline
  uses an optical path fade at the depth cut and a rounded, locally refined pond bank.
  [Target captures and stage series](../../../.orchestrate/evidence/WATERS/M4-review-fixes.md).

- 2026-11-18 Built M5's tick query, mapped mailbox and example-owned hull dynamics.
  Metal passed query, expiry, refusal, draft, gale, sheltered-lake and current checks. Hardware Chrome
  delivered body replies and counted the unavailable station uses across a deliberate hitch.
  [M5 evidence](../../../.orchestrate/evidence/WATERS/M5.md) links twelve elapsed-time sequences and the capture-off cost.
  Empty Sun shadow timestamps prevented a complete native or portable GPU timing report.

- 2026-11-19 Preserved accepted query pages across catch-up frames and sampled authored stages and chart slopes at the use tick.
  The craft follows the encountered waterline rate. Metal passed ten minutes of the scene gale at each commanded speed.
  Chrome reconciled individual reply ages through the hitch. The Metal candidate records the wider beam-sea buoy course.
  [Review fixes and target evidence](../../../.orchestrate/evidence/WATERS/M5-r1.md).

- 2026-11-19 Recompose in-flight replies when a stage edit changes the use-tick map. Metal covered an edited chart,
  a late reply for the prior stage and a newly supported swash point. The launch has more freeboard.
  Twelve submitted Metal sequences and the extended gale clip show the deck clear through the reported crests.
  [Merged-build evidence](../../../.orchestrate/evidence/WATERS/M5-r2.md).

- 2026-11-19 Built M6's regional dispersive solver, submitted endpoints, body reactions and impulses.
  Metal verified isolation, current, impulses, frame lifecycle, craft draft, float response and query height.
  The lake views centre an untracked impact using any admitted tick of a hitch. Chase and overhead clips
  cover both speeds, a turn, a stop and restart, trade wind and the lake. The cost record includes both
  1440p views and the sea timestamp faults. Hardware Chrome verified the float, surviving wake, lake rings
  and 29 public query samples. [Target evidence](../../../.orchestrate/evidence/WATERS/M6/README.md).

- 2026-11-19 M6 review fixes tie the query's dent to admitted endpoint pressure and keep queued impulses until submission.
  Metal verified zero height for a refused source, the earliest of 33 future drops, and discard before initial publication.
  All eight floats near the moored craft measured under 0.24 mm of waterline variation after settling.
  The 1440p cost record adds water-absent arms and compares the two water-present arms with the prior same-view record.
  The sea timing diagnostic confirmed stale shadow end counters. [Target evidence](../../../.orchestrate/evidence/WATERS/M6/README.md).
  The endpoint test suite uses one Metal device at a time and collects no pass timestamps for its correctness assertions.

- 2026-11-20 M6 adds back the moored craft's static pressure from whichever wake bands admitted it.
  On Metal the settled draft moved 0.38 mm with the fine level alone and 1.16 mm with the coarse level alone.
  The body used all six public query replies on each step. The existing Metal tests also passed for the float,
  the island's isolated waters and the settled waterlines around the moored craft.
  [Target evidence](../../../.orchestrate/evidence/WATERS/M6/README.md).

- 2026-11-20 Built M7's transported foam stocks, shore film and cooked pattern lease.
  Metal verified endpoint rollover, drift, ageing, dry ground depth and pattern editing through device
  replacement. Hardware Chrome measured whitecaps and the trail after craft removal.
  The paired 1440p cost record retains the sea timestamp fault and completion brackets.
  [Target evidence](../../../.orchestrate/evidence/WATERS/M7/README.md).
- 2026-11-20 Planner, from the cleanup review (L8-07): M11.4 and M11.10 named files under `docs/evidence`, which the merge refuses; they now name this milestone's evidence and the provenance record in the module's evidence folder. Where provenance records are kept in Git is an open assumption in [DEAD-TOOLS' plan](../DEAD-TOOLS/PLAN.md). M11 was Not Started. [Track 6](../ARCHITECTURE.md#track-6-the-cleanup-of-20-november) moves the ten-minute gale and foam runs out of `./dev check`; no item of this module changed for it.
- 2026-11-20 Planner, on the owner's decision of that day as the lead gave it: provenance records are tracked in Git. M11.10 now names the module's provenance record tracked under `docs/provenance`, where `DEAD-TOOLS` M5 puts it. The design still names the working-folder file; `ORCHESTRATE.md` says that means the tracked record, and the design is corrected at this module's next re-plan.

- 2026-11-20 Fixed M7's shoreline wet support, air-to-film transfer, stranded foam coverage and powered stern trail.
  Metal read dry columns with zero births, drift and diffusion, and verified reactive coverage over unchanged
  ground depth and motion. Both Metal and Chrome retained the moving craft's trail after source removal.
  Captures show open turquoise between stern foam and a receding sheet leaving broken lace over the sand.
  A bounded wave inverse cut the direct film pass's measured cost. The 1440p record retains the remaining
  tripwires under shared load. [Target evidence](../../../.orchestrate/evidence/WATERS/M7/REVISION.md).

- 2026-11-21 Fixed M7.8's squared turquoise halo around the moving craft. A Metal readback showed the bow of the
  trailed craft at the 32 m fine window's front edge, where 2 m coarse cells drew the box. The foam windows are
  now 256 cells, so the fine level spans 64 m and holds the craft in the chase and 40 m views. The aerated tint
  is also broken by world-space bubble clouds. Verified on Metal: the foam suites pass and captures at both speeds
  and headings show no straight-edged tint. Not verified: the whitewater step's cost rises with the four-fold
  cell count, which the M7.12 record retakes. [Target evidence](../../../.orchestrate/evidence/WATERS/M7/HALO.md).

- 2026-11-21 Fixed M7.7's straight line where gale whitecaps met the coarse foam window. Past that window the
  estimator now carries the open-sea mean the coarse level holds, measured each step in a ring inside its edge,
  and hands over across 80 m rather than 28 m. Gale cover had also saturated near 73%; a breaking onset of 0.76
  holds it near 43%, with 36% in a strong breeze and 14% in a trade wind. Verified on Metal: all foam suites pass,
  and 40 m and 2 m captures show no line in any wind. Chrome's foam check passes. Design proposal: the design's
  stateless far estimator now carries that one measured mean per endpoint.
  Target evidence: `.claude/worktrees/waters/tmp/waters-m7-r4/README.md`.

- 2026-11-21 Fixed M7.7's steady gale, which saturated into a lace sheet and a white far sea. Only the most
  compressed crests now break, at a strong rate; fresh film spreads faster, and dense foam varies in density.
  Verified on Metal over 72 s: steady fine-level cover is 15% in a gale, about 9% in a strong breeze and 2% in a
  trade wind, ordered at every reading. Caps stand on open water from 2 m and 40 m, and the far sea is darker than
  the sky. The foam suites pass, and the trail and beach captures are unchanged in kind. Design proposal: the design's
  stateless far estimator now carries one measured mean per endpoint (earlier entry, open).
  Target evidence: `.claude/worktrees/waters/tmp/waters-m7-r5/README.md`.

- 2026-11-23 M13 paused at `0fa2c501e` on `build/waters`. The builder's handoff in
  `.claude/worktrees/waters/.orchestrate/evidence/WATERS/M13-handoff.md` records a 40 m wave with wet depth-limit
  loss below breaking index 1. M13.6 now covers that case and the breaking case. M13.14 records the fast-tier
  trail test requirement after the hourly workspace timeout. The isolated builder-branch run took 7.19 s.

## M17 workspace timing baseline

- 2026-11-23 These are the cases from the passing `747909d1c` workspace check, with seconds from that run.

| Seconds | Test |
|---:|---|
| 9.643 | `thrum-sea::it forward_cache_gpu::forward_fields_and_full_lean_pyramids_match_the_model_portable_high_wind` |
| 9.176 | `water-scene::it inland_floating_gpu::lake_remains_sheltered_in_the_gale_and_settles_in_calm` |
| 9.163 | `thrum-sea::it forward_cache_gpu::forward_fields_and_full_lean_pyramids_match_the_model_portable_light_wind` |
| 8.859 | `thrum-water::it query_gpu::chart_queries_keep_both_tick_pages_and_sample_their_own_stage` |
| 8.547 | `thrum-water-model::it shore_basin::enclosed_water_has_finite_lags_turning_and_exposure` |
| 8.456 | `water-scene::it inland_floating_gpu::query_current_carries_a_float_and_the_dry_bank_stops_it` |
| 8.048 | `thrum-water-model::it surf_cut::production_sheets_and_their_own_reach_match_forward_reference` |
| 7.425 | `water-scene::it scene_gpu::scene_ticks_and_declares_one_water_contribution` |
| 7.146 | `water-scene::foam_scene_gpu lake_beach_births_follow_its_share_of_lost_power` |
| 6.717 | `thrum-water::it foam_gpu::a_regular_wave_carries_foam_up_a_plane_beach` |

- 2026-11-23 M17 design review, Must Fix 1. Removed the proposed fast portable GPU case from the design and
  M17.3 because the two full sweeps already catch its faults. M17.3 checks that both sweeps keep their full coverage
  and move to the long tier. M17.4 still requires both cases to pass on main with the repair included. Took the
  provenance-path suggestion so the builder handoff points directly to the tracked record.

- 2026-11-23 M17 retained the basin and three production surf oracles in compact fixtures. CPU force tests keep
  the drift, bank and settling cases, with live Metal queries and submitted film and contribution checks. The
  focused batch passed all ten cases on its first run, with a 3.219 s maximum. Both unchanged portable sweeps
  passed in the release long tier on the branch.
  [Fast-tier evidence](../../../.orchestrate/evidence/WATERS/M17/M17.1-2-fast-tier.md).
  [Portable sweep evidence](../../../.orchestrate/evidence/WATERS/M17/M17.3-long-tier.md).

- 2026-11-23 M17's run started with the worktree still carrying M13's local `in_progress` status and evidence
  from `576a7a69c`. The switch to `build/waters-m17` restored M13's entry from main, so the run's guard reported
  a change outside M17. M13 on main is `not_started` with open items, as authorized in `896ab42c9` and present
  at the M17 design review in `1adcbf197`. M13 has no recorded milestone review. Its unmerged progress remains
  on `build/waters` at `2eda168cb`. Start a new M17 run from `build/waters-m17` so it takes the authorized M13
  entry as its starting point.

- 2026-11-24 The official Mac Metal `long-tests` run passed on main at `d10ed33175dd`, which contains the
  M17 repair. Both full portable sea sweeps passed in 3.43 s combined. The sprite inventory check also passed
  after the RENDER-2D fix. [Covering run](../../../.orchestrate/evidence/WATERS/M17/M17.4-main-long.md).

- 2026-11-24 The craft-trail guard reached the ten-second limit both in the workspace batch and alone
  at `299376222cb1`. It already timed out in the batch at `747909d1cd25` and retried in 5.112 s.
  The cost is the number of full wake-scene submissions. The M13 branch's 50 ms test tick kept all
  five submitted-stock reads through 60.1 s and passed in 1.827 s. M18 brings that fixture forward.
  [Metal trail run](../../../.orchestrate/evidence/WATERS/M13/trail-tick.log).

- 2026-11-24 M18 reduced the craft-trail test from 692 submissions to 182 with a 32 × 24 target and a 50 ms
  test tick. Metal verified all five submitted stock readings through 60.1 s with zero dropped foam ticks.
  The unchanged cover, width and peak bounds passed on the first attempt in default Nextest, in 2.532 s
  alone and 3.405 s within the foam binary under builder load.
  [Target evidence](../../../.orchestrate/evidence/WATERS/M18/README.md).

<a id="wp13-restart-decision"></a>

- 2026-11-24 Keep the approved phase-lag transform, breaker section and bounded, contour-driven swash. On
  `build/waters` the retained 16.0–17.8 s cut at `z = 0 m` shows two shoreward crests closing from 65.03 m
  to 55.49 m while both lose height. The narrow-swell take hid the second ridge in glints and showed a
  doubled lip. Diagnose the approach and the pitching lip separately.
  [Retained profile](../../../.orchestrate/evidence/WATERS/WP13/review1440-retained-profile.log) ·
  [Three takes](../../../.orchestrate/evidence/WATERS/WP13/bounded-swash-iteration.md)

- Tune the incident spectrum and start time of the island's roughly 10 s, 45° trade-wind swell to show two
  consecutive coherent ridges of unequal height. Track both across neighbouring shore-normal cuts. Read
  turn, normal spacing and each crest's elevation and trough relief before it breaks. Compare the transformed
  wave before the depth limit, after the limit and on the final sheet. Give refraction and shoaling room on
  the exposed shelf before depth limiting dominates. If reshaping the shelf, prepare the bed from the same
  terrain the scene draws. If more rise is needed, lift and sharpen the crest smoothly in the pre-throw rows
  of the existing section. Keep the phase, exposure and envelope-driven break distance.

- Compare a fine forward cut with submitted triangles at the same crest, time and stage, including a ring
  transition. If the cut is intact and the draw splits or facets, refine the mesh locally in the pitching
  band through the tested tide and sea states. Include the lip's reach, stitch in rest coordinates and sample
  both presentations for motion. Reuse the portable field cache. If the cut itself doubles, ease competing
  long-wave chop and smooth the throw ramp in the shared CPU and WGSL section. Keep a genuine overhang, the
  highest-surface query, connected bore, wet edge, wet lost-power foam source and the plane-beach regular-wave
  run-up and draw-back. [Guerrilla's wavefront tessellation](https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-Water-Malan.pdf)

- Start with submitted 2560 × 1440 trade-wind motion on portable Metal. Frame both ridges and the break zone
  from 40 m, and read rise and pitch from 2 m. Use an oblique view and Sun angle that separate the face from
  the trough. Judge the unmarked motion and use the cuts to diagnose it. Then complete the existing gale,
  offshore, foam handoff, lee, tide and matched Chrome inspections. Refresh the affected query and frame
  checks and paired cost record. If the controlled set and resolved mesh expose a remaining defect in the
  shared sheet, return the matched cuts and captures under the three-look rule to reconsider the live window.

- 2026-11-24 M13 design review, Must Fix 1. The 1 km camera's coarse foam window ends before the prepared bed.
  The whitewater design and M13.7 keep that view for distant surf and use a separate view of a breaking front
  crossing the coarse window's outer edge to judge the handoff. M13.11 requires both views at matching
  trade-wind settings on Chrome and portable Metal and retains the submitted-time receipt.

<a id="wp13-approach-decision"></a>

- 2026-11-25 WP13.4 blocked again after three Metal looks could not follow two ridges through both turning and
  narrowing. Keep the shared sheet. The live window is not selected for this cue: it takes the same swell at
  its border and draws the same approach, and as a height field it holds no thrown lip.
  [Reasons and figures](../../../.orchestrate/evidence/WATERS/WP13/approach-decision.md)

- 2026-11-25 The cause is the swell's scale. At 10 s and 1.5 m the two ridges steep enough to see differ by 2°
  and close by 7 m, and the ridge that turns and closes most is hidden by the wind sea. WP13.4 now takes a
  period inside the cue's 6 s to 14 s and judges three ridges in one frame. A 6 s to 7 s, 2 m swell is the
  starting point. This is the last look at the approach: a further miss goes to the lead as a question about
  the item or the bar.

- 2026-11-25 WP17's and WP18's builder notes left the plan file with their reviews passed. WP17 landed the
  fixture reductions ahead of the long tier and recorded each case's time; WP18 brought the compact Metal trail
  fixture forward from `52345b514`. Their designs and the entries above hold the detail.

<a id="wp19-query-decision"></a>

- 2026-11-25 Design review, Must Fix 1: the body query in a gale's breakers took 18.9 s a tick, so no running
  game could use it. Added WP19 after WP13, with the query's age contract as its criterion: ticks on the wall
  clock, the eight floats in the breakers, no answer unavailable. The design now makes the cut coarse to fine
  and says the two passes are the mechanism, with a risk, a cost row and a `water_cost.py running` command.
  WP13's items are unchanged.
  [Review](../../../.orchestrate/evidence/WATERS/design-review.md)

- 2026-11-25 Part AA, the planner's f64 study on the island's gale at `6bad9e6e8`: the reach is 87.5 m and the
  highest surface's rest place is 0.6 m from its column at the median, 16.6 m at the furthest. A coarse pass of
  2 m cells with a 0.5 m margin kept every surface over 1,600 columns, for about 73,000 nodes a tick where the
  whole cut is 24 to 47 million. Tighter ceilings were not tried, and the coarse pass does not need them.
  [Study](../../../.orchestrate/evidence/WATERS/WP19/query-reach-study.md)

- 2026-11-25 Took both of the review's suggestions. The cues are W1 to W12 again, as before the migration to
  work packages renamed them WP1 to WP12, restored token by token from `24aba8b80`. The builder handoff no
  longer gives every work package the exact-image verifier, which the ruling of 15 November moved to main.


<a id="wp19-coarse-rule-decision"></a>

- 2026-11-25 Design review, Must Fix 1: all 48 stations seven ticks late on every tick passed WP19.3, since
  each was inside the 8-tick maximum. WP19.3 now also needs nine answers in ten within two ticks of their
  post, in the breakers and in the open-water control, and a pair whose control delivers fewer does not
  pass. The 8-tick expiry, the fallback and blocking-read counts and the lateness record stay. The design's
  age contract and WP19's running run say the maximum age is for hitches and is not the delivery.
  [Review](../../../.orchestrate/evidence/WATERS/design-review.md)

- 2026-11-25 Design review, Must Fix 2: 2 m coarse cells with a fixed 0.5 m margin answered −0.806 m at the
  review's column in the island's gale, where the whole cut answers +1.103 m. A cell's landing margin is now
  0.5 m plus its corner spread, which lost no surface at 51,658 columns where the fixed margin lost the
  highest in 91. WP19.1 adds the island's gale: the review's column and 24 or more columns under folds.
  [Part AB](../../../.orchestrate/evidence/WATERS/WP19/coarse-rule-study.md)

- 2026-11-25 Design review, Must Fix 3: WP19.1 held the public answer to the highest triangle's interpolated
  height within 1 cm, and the existing cut refines that triangle on the sheet, 1.13 cm higher at one of the
  production columns. WP19.1 now compares the public answer with the whole cut after the same refinement,
  within 1 cm, and its question to the reviewer names the unrefined height as the wrong reference. The
  triangle stage is not a separate claim: the two passes change nothing after the highest triangle is found.

<a id="wp13-set-decision"></a>

- 2026-11-25 WP13.5 blocked after three Metal looks from 1 km could not rank two crests' heights at break onset.
  Chose a nearer view over refining the offshore mesh: a 1 m crest is a pixel or two from 1 km under a game's
  lens, so its height is not a cue a player reads. WP13.5 now judges from 1 km that fronts start at different
  distances and run in, in both winds, and judges the taller crest breaking farther out in the gale from a
  nearer view: the 3.0 m and 0.8 m crests with onsets near `x = −223 m` and `x = −126 m`.
  [Looks, cuts and mesh sampling](../../../.orchestrate/evidence/WATERS/WP13/break-distance-inspection.md)

- 2026-11-25 The lead asked whether the surf query's 47 million nodes and 18.1 s a tick need a plan change before
  WP19. They do not: the [WP19 decision](#wp19-query-decision) was taken on that measurement, and WP19 makes the
  cut coarse to fine and holds it to the age contract.

<a id="wp13-set-rank-retired"></a>

- 2026-11-25 WP13.5 blocked again after three nearer Metal looks at the gale's 3.0 m and 0.8 m crests, the sixth
  failed look at ranking two crests by height. The smaller crest breaks inside the surf zone, in water already
  39–43% white, so it has no first white to place against the outer crest's. Retired the cue from WP13.5 and
  from the work package's bar, on the lead's direction and the owner's park rule; moved to no later work package, since
  the same looks would be repeated there. WP12.4 still holds on the model that a set's highest crests reach
  breaking index 1 in deeper water, WP13.1 holds Metal's long waves to that model, and WP13.5 still judges
  from 1 km that fronts start at different distances. The gap is recorded as an assumption in the plan file.
  [Three nearer looks](../../../.orchestrate/evidence/WATERS/WP13/near-gale-set-inspection.md)

- 2026-11-25 Not taken: an optics change so a live breaking face reads over transported lace, and a different
  crest pair. Neither is certain. `foam_surface` takes the maximum of lace and face cover, so the first would
  retune the whitewater WP13.7 has passed, and an inner crest breaks in old foam on a real beach too. If the
  owner asks for the cue back, start a spike from the builder's patch-contrast reading.
  [Patch contrast](../../../.orchestrate/evidence/WATERS/WP13/gale-onset-brightness.log)
- 2026-11-24 Recovered the M13 surf build onto the current water test fixtures. Kept M17's
  compact fixtures, M18's trail guard and the current done-when criteria.
- 2026-11-24 Repeated the portable Metal elevated trade-wind view after the recovery, with a weaker throw and
  a wider taper into the bore. A fresh inspection still found angular whitewater on the crest and a fragmented
  transition into swash, as two earlier inspections had, so M13 reached the three-look stop. The wider taper is
  kept as an experiment. Chrome, the gale query and the trail guard were checked again on the recovered build.
  [Target inspection and diagnostic](../../../.orchestrate/evidence/WATERS/WP13/metal-crest-comparison.md) ·
  [Recovered target records](../../../.orchestrate/evidence/WATERS/WP13/recovered-device-checks.md)

- 2026-11-24 Kept the incoming phase through the swash and drove foam uprush from the
  transformed wave. A plane-beach test verifies that the section can fade while the
  incoming crest stays in phase. Metal verified the field, capability, float, frame
  and shore-birth checks. The sea shadow now recovers over the bed's border, with the
  interior sector rays retained. The existing round-island reference and a compact
  shadow-to-ambient transition both passed.
  [Metal guards](../../../.orchestrate/evidence/WATERS/WP13/continuous-metal-guards.log) ·
  [Model checks](../../../.orchestrate/evidence/WATERS/WP13/continuous-shadow-and-film-check.log).
- 2026-11-24 An asymmetric island section narrowed the fold in the f64 projection and the elevated Metal view.
  Neither it nor the optical edge trial removed the disconnected strip of water early in the sequence: the f64
  long-wave cut finds 30 alongshore rows with an exposed strip between two wet regions, which edge appearance
  cannot repair. A design decision should address the close-shore trough of a coherent set while keeping the
  regular-wave draw-back rule.
  [Long-wave cut](../../../.orchestrate/evidence/WATERS/WP13/continuous-swash-cut.log) · [Metal frame](../../../.orchestrate/evidence/WATERS/WP13/soft-edge-metal-0015.png)
- 2026-11-24 The Chrome capture spent part of its interval at tick zero, because the page's first visibility
  event set a clock origin before the harness's timestamps. The surf preview now warms cooked content and
  drives its capture from the page's animation timestamps: 117 frames over 12.0162 s, no faults or omissions.
  A wider 40 m Metal framing and the sand view showed the approaching ridge and the pitch but left crest
  spacing unclear, and the other lee view still showed a raised wave. Kept these cameras as experiments.
  [Chrome timing](../../../.orchestrate/evidence/WATERS/WP13/continuous-chrome-clock-receipt.json) · [Metal overview stills](../../../.orchestrate/evidence/WATERS/WP13/overview-fixed-receipt.json)

- 2026-11-24 Implemented the revised bounded swash with references on the prepared still-water contours. The
  CPU model and GPU share the shoreward phase, the wet floor under the displaced bore and the clearance taper
  for short geometry, and the plane beach keeps both regular-wave extrema with a resolved short wave. Chrome's
  fixed clock submits at the requested checkpoints and agrees with the model to 0.759 mm. The paired 1440p gale
  query took 19.02 s for 51.1 million cut nodes under concurrent load.
  [Target receipts and scope](../../../.orchestrate/evidence/WATERS/WP13/bounded-swash-iteration.md)

- 2026-11-24 Three fresh reads of submitted 40 m Metal motion could follow one breaking front into the wash.
  None could follow two adjacent ridges turning and packing together across the approach. The takes left a
  sand-colored patch, then a local facet, then, with an authored narrow swell, an isolated sand patch and a
  doubled lip. Kept the second take. Review the crest's visible scale and the combined displacement at the
  bore before tuning again.
  [Three takes and the measured positions](../../../.orchestrate/evidence/WATERS/WP13/bounded-swash-iteration.md)

- 2026-11-24 Raised native surf realtime capture to 2560 × 1440. Portable Metal submitted all fixed trade views
  and both tide sweeps with no observer omissions. The exposed beach breaks, the lee is quieter and a crest
  curves around the headland, but the stills leave downwind swell recovery unclear and gaps in the tide
  submissions limit the judgement of small waterline jumps, so M13.8 stays open. The retained model profile has
  two closer peaks without height gain across the approach. The three-look stop still applies.
  [Target inspection](../../../.orchestrate/evidence/WATERS/WP13/review1440-metal-controls.md) · [Model profile](../../../.orchestrate/evidence/WATERS/WP13/review1440-retained-profile.log)


- 2026-11-24 Rebased WP13 onto main, kept the proof for the eight unchanged items still in the package,
  and tried three trade-wind takes under the planner's restart. The wider shelf gives the two model
  crests room to rise and close during part of the approach. Three independent looks at 1440p Metal
  motion could not follow a pair through both turning and visible narrowing. The latest cut is wet
  continuously to its moving edge and has no displaced cross-shore fold in the sampled slices.
  The visible front travels along the break, but the pitch and the thin sheet draining off the sand
  remain unclear. The shared analytic sheet is at the three-look stop for WP13.4.
  [Three takes and matched model cuts](../../../.orchestrate/evidence/WATERS/WP13/restart-inspection.md).
- 2026-11-24 On the extended-shelf candidate, hardware Chrome compared 17,420 nodes with a maximum
  displacement error of 0.446 mm and zero faults. The capture-off 1440p Metal gale query returned all
  48 stations at tick 69, evaluating 47.43 million cut nodes in 20.71 s under shared load. The paired
  arm without surf took 0.316 ms. The query still exceeds the real-time budget by a wide margin.
  [Chrome target receipt](../../../.orchestrate/evidence/WATERS/WP13/shelf-chrome-conformance.json) ·
  [Metal cost and tripwires](../../../.orchestrate/evidence/WATERS/WP13/shelf-metal-cost-19ed85e67.json).

- 2026-11-25 WP13.4 reached the design's three-look stop on the extended shelf. The sampled sheet gives
  the two model ridges room to rise and close, while a second ridge is intermittently obscured in the
  submitted approach. The sampled forward cuts provide no displaced fold for mesh refinement to resolve.
  Planner decision requested on a revised shared-sheet approach or the live-window fallback. Preserve the
  shared surface for drawing, foam and highest-surface queries, the regular-wave run-up and draw-back, and
  the join to ambient swell. [Handoff](../../../.orchestrate/evidence/WATERS/WP13-handoff.md).
- 2026-11-25 Set Chrome surf motion capture to the design's 2560 × 1440 extent. The exposed-beach overhead
  take recorded 116 submitted frames over 11.98 s of advancing engine time on hardware WebGPU, with zero
  omissions and faults. WP13.11 still depends on passing the matching Metal and Chrome visual inspections.
  [Chrome receipt](../../../.orchestrate/evidence/WATERS/WP13/required-extent-chrome-overhead-receipt.json).

- 2026-11-25 WP13.4 passed on portable Metal with the 6.5 s trade swell and the 105 m approach view.
  The 2 m sequence shows a crest rise and steepen. The elevated sequence shows three ridges together
  and their direction and spacing change toward the break. A separate fresh inspection agreed.
  [Inspection and receipts](../../../.orchestrate/evidence/WATERS/WP13/short-swell-approach-inspection.md).

- 2026-11-25 WP13.8 passed on portable Metal. The exposed edge stays connected through the tide reversal,
  the lee laps with short waves, and the fixed views show swell turning around the point and growing
  downwind. A fresh inspection agreed at the submitted tide samples.
  [Inspection and receipts](../../../.orchestrate/evidence/WATERS/WP13/tide-motion-inspection.md).

- 2026-11-25 WP13.7 passed on portable Metal. Foam follows the wet face into the bore and stranded lace
  fades before rewetting. Breaking fronts remain visible at 1 km and cross the documented coarse-window
  edge. The calm shore stays clean. Ten Metal foam checks passed, including the craft trail in 8.140 s.
  [Inspection and receipts](../../../.orchestrate/evidence/WATERS/WP13/whitewater-motion-inspection.md).

- 2026-11-25 WP13.5 reached the three-look stop. After the bed-lattice and narrow-lens changes, two full
  1 km sets show different break positions and shoreward travel. Relative crest heights remain ambiguous
  at those visual break onsets, despite the larger crests breaking farther out in the cross-shore cuts.
  [Three looks and compared onsets](../../../.orchestrate/evidence/WATERS/WP13/break-distance-inspection.md).

- 2026-11-25 Repeated the paired 1440p gale cost record with the bed-lattice read accounting. The cache uses
  13,849,632 bytes. The surf cut used 47,425,760 nodes over 48 stations and took 18,117.774 ms. The paired
  surf-disabled query took 0.311 ms. The investigation is recorded for WP19.
  [Metal cost and tripwires](../../../.orchestrate/evidence/WATERS/WP13/surf-cost.json).

- 2026-11-25 The revised 2 m Chrome and Metal takes show matched crest, swash and fading lace at the
  tested times. Chrome submitted 118 frames from 1.0905 to 13.1066 s with zero omissions or faults.
  WP13.11 remains open on the offshore height comparison. All nine automatic worktree checks passed.
  [Chrome and Metal matches](../../../.orchestrate/evidence/WATERS/WP13/chrome-matched-inspection.md) ·
  [Worktree checks](../../../.orchestrate/evidence/WATERS/WP13/bed-grid-package-check.log).

- 2026-11-25 Compared the latest Chrome and Metal fixed captures at all 27 checkpoints within 1 µs of
  submitted engine time. The latest Chrome 1 km sequence advances for 21.95 s with zero omissions or faults.
  Reconstructing the CPU sheet at the offshore camera's 32 m mesh spacing reverses one trade crest-height
  comparison that holds in the 0.25 m cut. WP13.5 and WP13.11 still need a legible visual comparison.
  [Matched captures](../../../.orchestrate/evidence/WATERS/WP13/chrome-matched-inspection.md) ·
  [Offshore sampling diagnostic](../../../.orchestrate/evidence/WATERS/WP13/offshore-mesh-resolution.log).

- 2026-11-25 WP13.11 passed on hardware Chrome against the revised matching criteria. At 1 km in trade
  wind successive white fronts start at different distances and run shoreward on both targets. An
  independent inspection confirmed the matched approach, peel, connected swash, retreating lace and
  handoff. All six Chrome motion receipts advance throughout, with zero omissions or faults.
  [Inspection and receipts](../../../.orchestrate/evidence/WATERS/WP13/chrome-matched-inspection.md).

- 2026-11-25 The updated WP13.5 1 km cue is visible in both winds. Three nearer Metal views of the
  specified gale pair show a taller outer face and, from the reverse view, a shallow inner ridge. The
  inner ridge already carries whitewater before the diagnostic event, so its first white remains
  ambiguous. The builder and an independent inspection reached the same result.
  [Nearer views and receipts](../../../.orchestrate/evidence/WATERS/WP13/near-gale-set-inspection.md).

- 2026-11-25 Measured the background contrast around the submitted reverse-view gale onsets. The inner
  patch is already 39–42% neutral bright before the expected onset and about 43% across it. In the
  surface shader the breaker face has to exceed the overlapping transported lace to change coverage.
  [Submitted-pixel diagnostic](../../../.orchestrate/evidence/WATERS/WP13/gale-onset-brightness.log).

- 2026-11-25 WP13.5 passed on retained portable Metal motion under the revised checklist. The lip
  pitches and peels into a connected bore and retreating swash. At 1 km in both winds, successive
  fronts start at different distances and run in. The cut and regular-wave checks support the shared
  wet edge and retained run-up and draw-back.
  [Breaker inspection and receipts](../../../.orchestrate/evidence/WATERS/WP13/breaker-motion-inspection.md).

<a id="wp13-bend-flap-parked"></a>

- 2026-11-25 WP13 blocked on a short gray, straight-sided flap in the pitching face at the bend of the exposed
  beach, after three looks: the 0.5 m ring out to 120 m, which removed the review's row of teeth and is kept, then
  a continuous normal and face cover on the folded branch, both reverted. Parked as a known gap on the lead's
  direction and the owner's park rule. It is not foundational to the breaker: one or two patches of about
  60 × 25 px for a few frames, with the crest pitching, peeling and lowering into a connected bore around them.
  WP13.5's point 1 names the gap as WP20's, WP13.11 follows through that point, and the plan file has the
  assumption. [Three looks and receipts](../../../.orchestrate/evidence/WATERS/WP13/review-bend-followup.md)
- 2026-11-25 The flap's witness: `build/waters` at `dc1d21f5c` (captured at `e5d0612b0`, the same engine
  source), trade wind, the review's 40 m camera over the exposed beach (realtime view 1) at 2560 × 1440, native
  x = 2200–2260, y = 345–370, engine time 5.223–5.323 s on Metal and 5.216–5.316 s in Chrome.

- 2026-11-25 Added WP20 for the flap, after WP8, which remakes the shading of that face, and before WP10's motion
  review. Its first step is a reading of the submitted frame at the witness, not a fourth look: the branch
  drawn, the submitted depth beside the model's nearest surface, the face weight and the foam cover at the
  patch's pixels. Known so far: the forward model crosses one connected wet interval at the bend, and a CPU
  projection keeps a continuous three-hit strip there at 0.125 m, so overlapping branches are part of the shape
  and neither the mesh spacing, the normal nor the face cover alone makes the patch. The design is unchanged,
  because no cause is known yet.
- 2026-11-25 Not taken: the witness diagnostic as WP13's next step. It would hold the surf query and all of
  optics behind a patch a viewer sees for a fraction of a second.
- 2026-11-25 Shortened the plan file's assumptions and seven log entries to the script's limits. No assumption
  was removed: the swash profile's detail and the builder's licence to tune by eye are in the design.
- 2026-11-25 Design review, Must Fix 1: WP20.1 owed a pre-fix diagnostic naming a cause even if WP8 had already
  removed the patch, and the plan stopped the builder as blocked with no cause. WP20.1 now records a starting
  take first. The diagnostic, the fix it names and the `BLOCKED` stop are owed only if that take shows the patch.
  If it shows none, the check and the inspection settle the item and the ask is met with no diagnostic. The plan
  file's WP20 note says the same. WP20.2 and the design are unchanged.
- 2026-11-25 WP13.12 passed on a fresh paired 1440p Metal record. All 57 crossed pass-growth comparisons
  have investigations, including 35 against positive baselines below 0.05 ms. Replaying the reviewed
  input restored all 12 missing comparisons in its audit. The latest cache holds 26,752,032 bytes.
  [Record, replay and query investigation](../../../.orchestrate/evidence/WATERS/WP13/positive-baseline-cost-inspection.md).

- 2026-11-25 Finer surf triangles remove the reviewed repeating teeth in the 18.7, 19.6 and 20.5 s
  Metal and Chrome checkpoints. In motion a smaller straight-sided flap remains near the exposed
  bend around engine time 5.22 s. The normal and folded-face shading trials leave it in place and
  were reverted. WP13.5 and WP13.11 remain open at the three-look stop.
  [Fixed pairs, moving crops and branch projection](../../../.orchestrate/evidence/WATERS/WP13/review-bend-followup.md).

- 2026-11-25 WP13.5 and WP13.11 passed against the revised checklist on portable Metal and hardware
  Chrome. The retained bend captures show a pitching crest feeding connected swash and successive
  fronts breaking at different distances from the beach. Three Chrome views stamped with the reverted
  normal trial were recaptured on the retained surface with the same settings. All six Chrome motion
  receipts show advancing engine time and zero omissions or faults. The brief bend patch remains WP20's.
  [Metal inspection](../../../.orchestrate/evidence/WATERS/WP13/refined-metal-breaker-inspection.md) ·
  [Matched Chrome inspection](../../../.orchestrate/evidence/WATERS/WP13/refined-chrome-surf-inspection.md).

<a id="wp13-face-finish-parked"></a>

- 2026-11-25 WP13 blocked a second time on the pitching face, after three more looks: finer rings, a tapered
  island section and the throw faded where cells cannot resolve the fold, the last two kept at `757681030`. The
  review's long blades and dark opening are gone. Short tabs, strands and upright bands remain under the lip at
  2 m, on Metal and in Chrome. Lead's direction: no more blind looks at this face inside WP13.
  [Review](../../../.orchestrate/evidence/WATERS/WP13-review.md) ·
  [three looks](../../../.orchestrate/evidence/WATERS/WP13/fin-review/diagnosis.md) ·
  [what remains](../../../.orchestrate/evidence/WATERS/WP13/fin-review/remaining-witness.md)
- 2026-11-25 Chosen: how the pitching face is finished seen close is parked as WP20's, with the bend's flap, and
  WP13 passes on its other claims. WP13.5's point 1 now holds the crest line (an unbroken lip, no teeth, no long
  blade) and names the finish as WP20's, WP13.11 follows through it, and the quality bar and the plan file's
  assumption say the same. Six looks have failed on this face across two stops, and every other claim passes.
- 2026-11-25 The near-face diagnostic at `757681030` (job `20261125-064546-26938`, native Metal, foam warmed
  from the scene's start): the trade-wind tabs and bands and the gale's strands show as shipped, go with the
  foam left out, and sit on front-facing triangles. So the sand-height cues are the foam's cover on the face,
  not the mesh. The shader fits: the face weight is interpolated from mesh vertices and the stocks are read by
  horizontal position. No depth was read, and the bend's patch, the crest ends and Chrome have no reading.
  [Planner's reading and crops](../../../.orchestrate/evidence/WATERS/WP20/near-face-reading/README.md)
- 2026-11-25 WP20 rewritten around five cues: the bend's patch, tabs, strands, crest-end caps and bands. WP20.1
  is the attribution, on record before any change. WP20.2 and WP20.3 judge the repaired face on Metal and in
  Chrome. It stays after WP16 and before WP10, so another stop on this face holds only the motion review. The
  design is unchanged: the cause is a planner's reading until WP20.1 records it, and the repair follows that.
- 2026-11-25 Not taken: the attribution and the repair as WP13's next item. It would hold the surf query, optics,
  the channel and the underwater view behind a face that has already stopped the module twice.
- 2026-11-25 Not taken here, as outside this block: the WP13 review's suggestion that the Metal and Chrome
  conformance samplers still choose points by the former ring widths and miss the widened band of each ring.
- 2026-11-25 WP13's new review reproduced blade-like faces at the foam handoff and straight tabs at sand
  height. The tapered section and resolution-dependent throw clear the large handoff blades in the
  selected witnesses. Smaller tabs and a weak visible roll remain at sand height on the third look.
  [Diagnosis and target witnesses](../../../.orchestrate/evidence/WATERS/WP13/fin-review/remaining-witness.md).
- 2026-11-25 WP13.5 and WP13.11 passed the revised crest-line inspection at the retained taper
  and throw fade. Portable Metal showed connected swash in both winds and different onset distances
  at 1 km. Hardware Chrome and portable Metal matched across 27 fixed phases and six trade-wind views.
  The 641 Chrome submissions advanced in engine time with zero omissions or faults. The WP20
  diagnostic frames were retained unchanged.
  [Metal crest and swash](../../../.orchestrate/evidence/WATERS/WP13/crest-sweep/metal-inspection.md) ·
  [Matched Chrome inspection](../../../.orchestrate/evidence/WATERS/WP13/crest-sweep/chrome-inspection.md).
- 2026-11-25 The 300 m gale overview showed distant foam ending at the mapped bed boundary.
  The distant estimate now feathers across that boundary, and its sparse background shares the
  existing sampling weights with the phase-resolved bright fronts. Fresh native Metal and hardware
  Chrome captures show separate fronts without the stationary band. The offshore line and foam
  handoff passed the new sweep, and all eight item checks and the repository test command passed.
  [Overview repair and comparisons](../../../.orchestrate/evidence/WATERS/WP13/gale-overview/repair.md).

- 2026-11-25 WP13 keeps the coarse foam blend continuous across camera changes.
  The old window edge is clear from the first gale approach submission on Metal and hardware Chrome.
  All eight item checks, the repository gate, and the five visual inspections passed.
  [Camera cut](../../../.orchestrate/evidence/WATERS/WP13/camera-change/camera-cut-inspection.md) ·
  [Matched targets](../../../.orchestrate/evidence/WATERS/WP13/camera-change/chrome-inspection.md) ·
  [Item checks](../../../.orchestrate/evidence/WATERS/WP13/camera-change/target-checks.md) ·
  [Paired cost and investigations](../../../.orchestrate/evidence/WATERS/WP13/camera-change/cost-inspection.md).

<a id="wp19-tick-stage-decision"></a>
- 2026-11-25 Planner: WP19 ended `BLOCKED needs_dependency` with WP19.3 failing in both arms: open water 69%
  within two ticks and the breakers none, because the batch was recorded with a view and waited for the next
  one the frame host admitted. The query is now [admitted by the tick](DESIGN.md#bodies-and-the-query),
  through a tick stage that `EFFECT-GRAPH` WP6 builds and the frame host submits. WP19 depends on it and its
  four items are unchanged. What an answer holds does not change. A layer read from frame state is carried
  from the last submitted frame, and loses its support flag past the profile's carry bound.
  [Handoff](../../../.orchestrate/evidence/WATERS/WP19-handoff.md).
- 2026-11-25 Design review of the tick-stage revision asked for changes, four Must Fix
  ([review](../../../.orchestrate/evidence/WATERS/design-review.md)). The four entries below settle them.
- 2026-11-25 Must Fix 1, an ordinary float request passed the carry bound: on the stage the newest cascades
  are the view before's, a carry of more than three and at most four ticks for a post two ticks ahead. The
  first profile's [carry bound](DESIGN.md#bodies-and-the-query) is now five ticks, four for an ordinary post
  and one for a two-tick advance or a single view not submitted. New WP19.5 holds supported cascades at
  carries of 4, 3.5 and 5 ticks on a tick before its view, and the cleared flag at 6.
- 2026-11-25 Must Fix 2, no settled answer before a timeline's first view: chosen, the water makes no answer
  until a view of the post's world is submitted, and the float uses the conformance fallback. A marked
  answer would hold nothing the fallback lacks, because the map's products on the device are frame state
  too. A post waits in the mailbox and is answered at the first asking after that view, and the mailbox
  drops the former timeline's posts and results, pending and in flight
  ([whose state](DESIGN.md#bodies-and-the-query)). New WP19.6 holds a post before seeding, a post after it
  and a restore onto the same tick number. WP5.1's gale test moves its cascade comparison to a post answered
  after seeding.
- 2026-11-25 Must Fix 3, WP20 could find a Chrome defect it forbade repairing: WP20.1 now looks for each cue
  in every view where WP20.2 judges it, the handoff in both winds, and takes a diagnosis at whichever
  revision shows a cue. New WP20.4 is the same record in Chrome, from Chrome's own frames. The plan file's
  note lets a repair follow any diagnosis, on the target that shows the cue. A clean target owes only its takes.
- 2026-11-25 Must Fix 4, WP20.1 could give two causes to the same pixels and required one: a diagnosis now
  names every cause its frames support, and both where two observations hold at the same pixels. WP20.2
  holds each repair to a stage a diagnosis names. The stop stands where a diagnosis cannot tell which stage
  to repair. Risk 18 says the same.
- 2026-11-25 Suggestion taken: the design says a batch in a skipped view's tick is on the device in that tick
  except at the host's bound on outstanding tick submissions, where the host counts the refusal and asks again.
- 2026-11-25 Second design review of the tick-stage revision asked for changes, two Must Fix and no
  suggestion ([review](../../../.orchestrate/evidence/WATERS/design-review.md)). The two entries below
  settle them. It was the second in a row, so the plan is approved as left.
- 2026-11-25 Must Fix 1, WP19.6 passed a mailbox that drops the former timeline's results only when the new
  timeline posts, and the island drains and integrates before it posts: [the drain is now the
  gate](DESIGN.md#bodies-and-the-query). A drain is made on its tick's endpoint and hands over only that
  epoch and timeline's answers. WP19.6's restore case holds a former result one tick old with its body
  still live, drains on the new endpoint before the first post and gets no answer, so the float is on the
  fallback. Its checks on the in-flight result and the first answer from the reset wake stand.
- 2026-11-25 Must Fix 2, a depth repair only Chrome needs could not fail `surf_frame_gpu`, which opens Metal:
  a repair that changes which surface wins depth is now held on the target where it changes the winner
  ([risk 18](DESIGN.md#risks)). On Metal WP20.2 still asks for a `surf_frame_gpu` case that fails without
  it. In Chrome WP20.3 takes WP20.4's depth reading again on the repaired build, at the same view, engine
  time and pixels. A repair that changes the winner only in Chrome owes no Metal case. WP13.9's Metal
  check stays in WP20.2.
- 2026-11-25 WP19 builder candidate. The model and Metal dispatch cut the world-fixed lattice coarse to fine.
  The dispatch shares coarse nodes among stations of the same sheet and compacts the retained fine cells.
  WP19.1 and WP19.2 passed on the Mac. WP19.4 recorded 6,660 coarse and 4,050 fine nodes for the paired
  1440p fleet. [Guard results](../../../.orchestrate/evidence/WATERS/WP19/target-checks.md)
  [First tick-stage cost with the same node counts](../../../.orchestrate/evidence/WATERS/WP19/tick-stage-first-cost.json)
- The first WP19.3 candidate failed. In the island's 600-tick Metal runs, 69.33% of the open-water stations and none of the
  breakers stations arrived within two ticks. Fixed updates can post when the frame host skips a view, but
  water records and submits its query only on admitted frames. The planner needs to settle query admission
  and readback under render backpressure. [Frame-stage running record](../../../.orchestrate/evidence/WATERS/WP19/frame-stage-running.json)
  [Handoff](../../../.orchestrate/evidence/WATERS/WP19-handoff.md)
- 2026-11-25 WP19 builder. Water posts and drains on the world's endpoint. The tick stage reads submitted
  cascades and wake, and stages its own map products. Conservative depth ceilings skip unreachable cells,
  and groups of eight lanes accumulate component sums and refine the final stencil for an isolated sea sheet.
- All six Mac checks passed. At 192 × 108 with 30 view opportunities per second, both arms completed 600
  measured batches. Open water delivered 100% within two ticks and the breakers delivered 99.33%, with
  zero unavailable replies, fallbacks or blocking reads in either arm. The 1440p surf tick pass took 1.565 ms
  under shared load. [Metal proof](../../../.orchestrate/evidence/WATERS/WP19/delivery-proof.md)
- 2026-11-25 Planner, WP19's second block: "a delivery path that meets the two-tick requirement while the
  island's sand view draws". The stage is not the cause and is not reopened. wgpu has one queue, and the surf
  field cache held the device for 93 ms of every view at any extent (97 ms in WP13.12), so no order of
  submission delivers inside 33 ms. The cost is this module's. New WP21, ahead of WP19: the cache does each
  kind of work as often as it changes, and the control arm from the sand proves it.
  [Design](DESIGN.md#a-surf-view-a-running-game-can-afford-wp21).
- 2026-11-25 Planner, the held answer. The mailbox handed a result once and the island fell back on a drain
  with none, so one hitch failed WP19.3's "no float falls back": 528 station uses in the reviewer's healthy
  run. The contract's maximum age already says a hitch ages answers, so the mailbox hands the last result
  again, carried, until that age (WP21.2). WP19's items are unchanged, and its block stays recorded until
  WP21 is Done.
- 2026-11-25 Planner, for the lead. Every surf cost record from WP13's first tripped the refresh-interval
  wire, with the cache at 22, 40, 45, 97, 130 and 93 ms, and each passed on a sentence `water_cost.py` writes
  for every record. WP21.4 asks for measurements as the cache's investigation. The plan file's assumptions
  were reworded to stay inside its word limit; none was removed.
- 2026-11-25 Planner, the `cross-target` main-branch check, failing since `8d8340e65` (WP19). That commit
  declared `mod surf_running;` in `examples/water/tests/proof_gpu.rs` for every platform, while `support` and
  `surf_cost`, which it imports, and the driver that calls it are declared for the Mac alone: E0432 for Linux
  and for Windows, and no other error in the workspace. A merge's check builds for the Mac only, so it passed.
  New WP22, ahead of WP21, with the type-check as its one item. It waits for nothing of WP19's.
- 2026-11-25 Design review of WP21 asked for changes, six Must Fix and no suggestion
  ([review](../../../.orchestrate/evidence/WATERS/design-review.md)). The six entries below settle them.
  WP21's items are written again, WP21.6 is new, and no other work package's item changed.
- 2026-11-25 Must Fix 1, WP21 could pass with the distant breaking front gone: the design now names the
  pass's [two products](DESIGN.md#a-surf-view-a-running-game-can-afford-wp21), the mesh's nodes and the
  distant shore's lattice, and says the lattice holds what it held and is culled no further. New WP21.6
  puts `fixed` stills from before the pass changed beside the result's at WP13.7's 1 km and handoff
  views, at three engine times, on Metal and in Chrome, and a reviewer judges the front in the 12 pairs.
  WP21.4 counts the lattice's nodes apart.
- 2026-11-25 Must Fix 2, a held answer could outlive the device that made its wake: a held result is now
  its device's as well as its world's and its body's. The readback reset the water's rebuild makes ends
  it, and WP21.2's seventh case drains after that reset with the timeline, the generation and the age
  all still passing, and gets nothing until a result published after the reset.
- 2026-11-25 Must Fix 3, the quality bar asked for a view under one tick while WP21.3 judged delivery:
  delivery decides. The quality bar and the design's "whose it is" no longer set a time for a view.
  WP21.3 counts first delivery over every posted station, a station never handed over as late, and the
  fallback count. Its record has each batch's post, submission, publication and drain ticks, and
  [where a late answer waited](DESIGN.md#where-a-late-answer-waited) reads the queue, a pass or the
  drain from it. WP19's "after WP21" routes a failed control the same way. The plan file's assumption
  on two-tick answers is reworded to match.
- 2026-11-25 Must Fix 4, WP21.1 expected the model's sheet at a ring-edge node: the design states the
  blend there, the model's sheet at the two nodes of twice the ring's spacing mixed by the node's place
  between them. WP21.1 compares interior nodes with the model directly and 32 or more ring-edge nodes
  with that blend.
- 2026-11-25 Must Fix 5, one table footprint a node could not reproduce the swash: reuse is by place,
  footprint and stage. The design and the cost account list the reads a node's sheet makes beyond its
  rest cell: the contour's cell, the lags across a cell's edge, a ring edge's two coarser nodes, a
  previous presentation at another stage, and the distant lattice. WP21.4 records the count of each.
- 2026-11-25 Must Fix 6, the held answer broke WP5.1's repeat-drain guard: a body is handed one result
  a tick. A second drain of a tick hands nothing and changes no count, and the held result is handed at
  the first drain of a later tick. A held result that passes the maximum age is let go with no mailbox
  count, since the game counts the fallback it takes, which keeps the guard's count of one at tick 10.
  WP21.2 has both as cases and its check runs the guard unchanged.
- 2026-11-25 Planner, last round on WP21. The second design review
  ([review](../../../.orchestrate/evidence/WATERS/design-review.md)) read the revision before the six
  entries above were merged, so it found all six open. Each fix was checked against its finding in the
  shader, the mailbox and the guards, and four were changed further. WP21.2's statement and check
  changed; no other item did.
- 2026-11-25 Must Fix 1, checked, unchanged: `cache_shore_face` fills the lattice the design names, and
  WP21.6's pairs at the 1 km and handoff views fail an empty lattice on Metal and in Chrome. The Chrome
  script already takes `fixed` stills at its `offshore` and `handoff` views.
- 2026-11-25 Must Fix 2, checked, unchanged: `reset_readback` runs where the query's device state is
  rebuilt, and WP21.2's seventh case drains after it.
- 2026-11-25 Must Fix 3, checked, unchanged: no line of the design, the quality bar or an item sets a
  time for a view.
- 2026-11-25 Must Fix 4: the design now states the ring-edge blend as `fill_surf_cache` makes it, the
  model's displacement at the place rounded down and up in units of twice the spacing, mixed by the
  larger fractional part, so WP21.1's expected value is one a test can compute.
- 2026-11-25 Must Fix 5: risk 33 still said "read once a node". It now says once for each bed cell and
  stage a node's sheet reads, as the design and the cost account do.
- 2026-11-25 Must Fix 6: "one result a tick, new or held" broke a second guard. WP19.6's test drains
  tick 4, publishes a result and takes it at a second drain of tick 4. The rule is now narrower: a held
  result is handed only in a tick whose drains have handed the body nothing, and new results keep
  today's rules. The second drain of tick 5 in WP5.1's guard still hands nothing and changes no count.
  WP19.6's test also ends on an empty drain at tick 8, which now hands the tick-7 answer again, held;
  the design names that one assertion, and WP21.2's check runs both guards. Both pass today under the
  `gpu` lock. A held reply is marked, so the island and the running run count it apart.
- 2026-11-25 WP19 review follow-up. The running proof now samples only the current drain at the island's sand
  camera and counts a fallback at each station the island would send to the conformance model. At 96 × 54,
  open water was within two ticks for 2.33% of stations. One view at a time took 117.9 ms median to complete
  in that arm. The paired 1440p record identified the surf field cache as the largest timed water pass at
  about 93 ms. The tick-stage dependency in the plan applies. The paired record now reports actual retained
  cut scratch, 8,388,672 bytes with the fleet query.
  [Smaller-extent run](../../../.orchestrate/evidence/WATERS/WP19/review-fix-sand-96.json) ·
  [Paired cost record](../../../.orchestrate/evidence/WATERS/WP19/review-fix-surf-cost.json).
- 2026-11-25 WP22. The running surf proof module now uses the same macOS guard as its driver and helpers.
  WP22.1 passed on the Mac. Cargo type-checked all workspace targets, including every water scene test target,
  for both Linux and Windows. [Cross-target record](../../../.orchestrate/evidence/WATERS/WP22/cross-target.md).
- 2026-11-25 WP21. The surf field cache shares packed shore reads across components and evaluates both
  presentations in one component loop at equal stage. The mesh cache skips nodes outside the displaced
  triangle and normal footprint. The query mailbox marks held answers and carries each height from its
  use tick, with expiry at the configured age and invalidation on world, body or readback reset.
- 2026-11-25 WP21 proof. Both Metal mailbox guards, the first-frame mesh comparisons and the Chrome
  surf check passed. All 28,800 open-water stations arrived within two ticks. There were 48 held uses
  and zero fallbacks. The 1440p paired record measured 6.48 ms for the cache on tick frames, beside
  93.45 ms in WP19's review fix and 96.74 ms in WP13. All 12 fixed still pairs retained the offshore
  front and foam handoff by eye. [Target records](../../../.orchestrate/evidence/WATERS/WP21/README.md).
- 2026-11-25 WP21 design review, second round: two Must Fix, both settled. A repeated drain now turns on
  whether an undelivered result waits (WP21.2, eight cases). A wait between submission and publication
  has no cause until evidence names one (WP21.3 counts late stations by interval). No Suggestions.
  [What changed](../../../.orchestrate/evidence/WATERS/design-review-25-fixes.md).
- 2026-11-25 WP21 follow-up. The CPU mailbox guard exercises repeated drains with the next answer
  published both before and after the first drain. Both Metal mailbox guards pass. The 60 Hz open-water
  run delivered all 28,800 stations at age one with zero fallback, unavailable answers or blocking reads.
  The record counts late stations by wait interval, with zero in each interval on this run.
  The Metal cache guard, paired 1440p cost check and Chrome surf guard passed again. The rendering
  sources still match the result used for the 12 Metal and Chrome still pairs, which were reviewed again.
  [Updated target records](../../../.orchestrate/evidence/WATERS/WP21/README.md).
- 2026-11-25 WP21.4 review follow-up. The paired 1440p Metal record puts the old per-component
  read accounting with the pre-change ablations and records the current dispatch's instrumented
  work. The checker requires a measured cache time for both phases from each comparison.
  The fresh capture passed. Replaying it with either WP19 timing null or absent failed before
  writing a record. [Metal record and replay](../../../.orchestrate/evidence/WATERS/WP21/cost-review-fix.md).
- 2026-11-25 WP19 after WP21. The paired checker counts where late answers waited in both arms.
  At the island's sand camera, 99.83% of open-water stations and 100% of breakers stations arrived
  within two ticks. Both 60 Hz arms drew at 192 × 108 for 600 measured ticks with zero unavailable uses,
  fallbacks or blocking reads. The breakers cut every tick. The largest model witness error was 9.55 mm.
  The separate 1440p query took 1.770 ms for 1,110 coarse and 4,050 fine nodes in shared load.
  [Metal proof and paired records](../../../.orchestrate/evidence/WATERS/WP19/post-wp21-proof.md).
- 2026-11-25 WP8. Water gathers private opaque colour and depth for bounded reflection and refraction,
  with contact fades, physical sky lighting and direct Sun transmission from the cloud optical-depth
  field. The Metal target checks passed for gather coverage, aerial transport and exposure, cloud shade
  and the paired 1440p cost record. Fixed and realtime Metal views cover the sea, craft and lake.
  Chrome hardware WebGPU reproduces the shoreline colour, submerged hull tint, crest glow and lake mirror
  in the target stills. The formal visual review remains open.
  [WP8 evidence](../../../.orchestrate/evidence/WATERS/WP8/README.md).
- 2026-11-25 Planner, the `cross-target` main-branch check, failing since `8af523d28` (WP8's first commit).
  It declared `mod support;` for every platform in `examples/water/tests/proof_gpu.rs` (the Mac's condition
  moved onto `optics_cost`, which now has two) and in the new `gather_gpu.rs`, `cloud_shade_gpu.rs` and
  `optics_once_gpu.rs`. `support.rs` calls the sky game's `prepare`, `poll_status`, `controls_mut`,
  `take_edits` and `apply`, which `thrum-app` has for the Mac and the browser only: E0599 five times in each
  of the four targets, for Linux and for Windows, and no other error in the workspace. New WP23, after WP8,
  whose items are unchanged, with the type-check as its one item. Main's `cross-target` fails until it merges.
- 2026-11-25 Planner, stopping the third. WP19 and WP8 each left a Mac-only helper declared for every
  platform, and a merge's check builds for the Mac alone. `whole-file-gpu-gate` refuses a condition on a
  whole test file, so no layout removes the mistake; only the type-check shows it. The plan file now tells
  every builder to run it after changing the water scene's tests. The design is unchanged, so WP8's build
  is not held for a design review. For the lead: the type-check in a merge's check is `TEST-SUPPORT`'s and
  `GATE-TIME`'s to plan (20 to 85 s warm in today's runs; three breaks since 24 November).
- 2026-11-25 WP8 review fixes. The gather clips body source rectangles against the frustum and skips
  the registered off-screen case on Metal. The lake trace continues the bank across narrow
  occlusions, and dry hillside relief reflects from both heights. The submitted Metal and Chrome
  sea views retain glint gradients and show no pure-white or pure-black water pixels. Sun elevation
  and camera pitch now vary independently. The corrected 1440p record verifies the visible body
  counts and keeps the caster out of frame. [Target evidence](../../../.orchestrate/evidence/WATERS/WP8/review-fix/README.md).
- 2026-11-25 WP8 hidden bank sources. The lake lookup checks opaque depth at the mapped crossing
  and drops a scenery hit past a hidden crossing. Adjacent depths feather the visible edge of the
  bank reflection. The Chrome witness found sky where the bank was hidden and no bank colour or
  scenery hit at or beyond those crossings. Native Metal stills cover dawn and noon at two heights,
  and the pan and breeze replays each retain 112 submissions with zero omissions.
  [Target evidence](../../../.orchestrate/evidence/WATERS/WP8/bank-visibility/README.md).
- 2026-11-25 WP8 lake reflection transition. The mapped bank uses a depth-only estimate of
  foreground silhouette coverage to fade to sky. Occluded rays use a subdued sky lookup, including
  upper-sky light at low Sun. A genuine depth hit in front of the bank still contributes its own
  radiance. Metal and Chrome show the bank and joined tree reflections at both heights without the
  hard sky cutouts. The Chrome observer found no bank or later depth contribution at hidden crossings.
  The paired 1440p-cost record includes the extra silhouette work and the concurrent load.
  [Target evidence](../../../.orchestrate/evidence/WATERS/WP8/lake-transition/README.md).

<a id="wp8-diagnosis"></a>
- 2026-11-26 Planner, diagnosing WP8 after four failed reviews, each on WP8.5 and WP8.9. The plan was at fault.
  WP8.5 asked for the sky where a source is hidden and for no hole, and behind a pine the sky is the hole. The
  design gave the fades and no rule for composing them, so each fix added a case and review 4's seam is where two
  met. The design now composes every screen-space reflection as [one colour by one weight](DESIGN.md#optics), and
  inspections are judged at the frame's own pixel size. WP8.5's history: it read "the water shows the sky with no
  hole, streak or stretched edge"; it now reads "gives way gradually to the sky or to the ground beside it", on
  a list of five lines. Two assumptions in the plan file were shortened to fit its limit.
  [The diagnosis](../../../.orchestrate/evidence/WATERS/WP8-diagnosis.md).
- 2026-11-26 Planner, after the design review at `67c44f317259` (three Must Fix, none against a decision).
  WP8.5 holds contact to the bank and to a trunk at the waterline, and an inland pine reflects beyond the bank.
  [One colour by one weight](DESIGN.md#one-colour-by-one-weight) is two layers, the first body over the scene
  over the environment, and the scene is traced behind a body. WP8.9 is its own list of what a Chrome still
  shows; motion stays on Metal. [What changed for each finding](../../../.orchestrate/evidence/WATERS/design-revision-67c44f3.md).
- 2026-11-26 Planner, after the design review at `9c0730bc8020` (two Must Fix, neither against a decision).
  In [one colour by one weight](DESIGN.md#one-colour-by-one-weight) the scene's march always runs up to a
  body's point, and a body of weight 1 saves only the march beyond it. WP8.9 judges the Sun's glitter at noon
  and low Sun, and the night sea for the sky's glow and dark water, on a list of ten lines.
  [What changed for each finding](../../../.orchestrate/evidence/WATERS/design-revision-9c0730b.md).
- 2026-11-26 WP8 reflection composition. The mapped bank and a depth hit resolve to a single
  validated scene source. Scenery and the first registered body blend in ray-depth order.
  A Metal test verifies a nearer unregistered panel covers a registered body visible to the
  camera. The dawn screen-edge seam is gone at native frame size. The Metal and hardware
  Chrome retakes show the shore and pines fading into the sky across the updated inspection views.
  [Target evidence](../../../.orchestrate/evidence/WATERS/WP8/composed-reflections/README.md).
- 2026-11-26 WP8 hidden-bank follow-up. The scene reflection resolves hidden ground from one nearby
  verified source. The search runs only after opaque depth confirms a foreground obstruction at the
  mapped crossing. Builder inspection on native Metal and hardware Chrome shows ground continuity
  around the pines and a gradual screen-edge fade. The Metal pan and breeze use 1440p submitted
  output. The matched cost record retains the concurrent-load tripwire investigations.
  [Target evidence](../../../.orchestrate/evidence/WATERS/WP8/ground-continuity/README.md).
- 2026-11-26 WP8 crown continuity. The reflection march resolves nearby foreground depth only at a
  verified occluder. Depth agreement controls the foreground weight continuously. Ordinary 1440p
  Metal and hardware Chrome frames show the 10 m crowns without the diagonally exposed bank.
  The sky contribution is limited behind the foreground, clearing the bright fringe during the
  low-Sun pan. The screen margin and breeze transitions were retaken on Metal.
  [Target evidence](../../../.orchestrate/evidence/WATERS/WP8/crown-coverage/README.md).
- 2026-11-26 WP8 gather and reflection review fixes. The gather admits a full-screen mirror only
  where visible mapped water can meet the unresolved slope limit. The split-bed regression verifies
  that the shallow source remains available without copying the deep tiles. A bank can support the
  single scene reflection weight. Partial hits blend over the original environment, as checked on
  hardware Chrome. Metal target checks, original-size Metal and Chrome inspections, elapsed Metal
  pans, and the paired 1440p cost record are retained.
  [Target evidence](../../../.orchestrate/evidence/WATERS/WP8/roughness-and-blending/README.md).
- 2026-11-26 WP8 basin gather admission. The gather uses the mapped depth of each visible basin tile
  to bound its unresolved slope, projecting the displaced surface separately from the see-through
  bed. Mac Metal checks distinguish a deep rough basin with a short wave, a calm basin, a visible
  mirror-capable shelf and a registered panel. All four WP8 checks pass. The paired 1440p Metal
  record retains the shared-load tripwires.
  [Target evidence](../../../.orchestrate/evidence/WATERS/WP8/basin-admission/README.md).

<a id="wp8-chart-cases-split"></a>
- 2026-11-26 Owner, on WP8, Blocked with nine of ten items passing. Asked "split off the chart cases (WP8 passes
  on what it proved, the two chart-water cases of WP8.7 become a small follow-up work package) or reopen for one
  more try?", the owner answered "Yes" to splitting them off. WP8.7 now names the sea and basin cases its reviews
  passed. New WP24 holds the last review's two chart findings. WP23 moves ahead of WP8, so main's `cross-target`
  check is repaired first. [What changed and why](../../../.orchestrate/evidence/WATERS/WP8-chart-cases-split.md).
- 2026-11-26 WP23. The reflection and shade tests and proof driver compile the shared Metal
  fixture only on macOS. The test entries still use the shared macOS GPU test macro on each platform.
  The workspace cross-target check passed on the Mac for Linux and Windows, including all water
  scene test targets. [WP23 evidence](../../../.orchestrate/evidence/WATERS/WP23/README.md).
- 2026-11-26 WP8 reproof after the chart cases moved to WP24. The existing optics passed the
  revised sea and basin scope on Metal. Fixed Metal and hardware Chrome captures, elapsed Metal
  motion, cloud shade, the single application of camera air and exposure, and the repeated 1440p
  cost runs are recorded against the tested revision.
  [WP8 target evidence](../../../.orchestrate/evidence/WATERS/WP8/reopened-58cc6775/README.md).
- 2026-11-26 WP24. Level charts use the basin's surface projection for scene mirrors and the
  existing shallow-tile projection for refraction. On a joined chart the lowest shortest-band
  gain of the chart and its joined bodies bounds the mix. The admission assumes zero minimum
  depth there because weight changes can move the depth minimum between samples. This can admit
  a mirror conservatively near a join or elsewhere on a joined chart. The Mac tests reproduce
  both original failures and verify calm reflection on Metal and shallow-only copy bounds.
  [WP24 target evidence](../../../.orchestrate/evidence/WATERS/WP24/README.md).
- 2026-11-26 WP24 review fix. Chart tiles now bound depth and shortest-band gain from the
  rows that can reach them, including shore continuations and backwater at the displayed
  stage. A level chart joined to a basin offscreen matches the basin's shallow-only mask
  and skips the Metal gather in the deep-only view. The calm Metal reflection and the
  existing sea and basin cases pass again.
  [WP24 review-fix evidence](../../../.orchestrate/evidence/WATERS/WP24/review-fix/README.md).
- 2026-11-26 WP24 partial joins. Join admission uses both ends of the tile's weight interval
  and bounds the normalised mix of overlapping ends. A full join retains declaration order.
  The long-join reproduction on Metal skips the gather in the deep-only view and runs it
  with the shelf in view. The split-bed mask matches the basin and the calm panel still reflects.
  [WP24 partial-join evidence](../../../.orchestrate/evidence/WATERS/WP24/partial-joins/README.md).
- 2026-11-26 WP9. The example's hand-authored chart and cut terrain run from lake to sea.
  The draw shares a near lattice across the tidal join. A shallower lower grade spreads the
  backwater transition. Current carries the ripple and foam
  detail, and each foam reading renews at zero weight. Metal submitted depth and queries
  check the joins, and elapsed takes cover the stage changes and held low tide. The float
  reached wet sea ownership on Metal and hardware Chrome. The paired 1440p Metal record
  keeps the concurrent-load tripwire investigations.
  [WP9 target evidence](../../../.orchestrate/evidence/WATERS/WP9/README.md).

- 2026-11-26 WP9 review follow-up. The two displaced readings of the same cascade cancelled
  and reversed its phase during the blend. Renewal stays for the foam pattern; the cascades are carried
  continuously, and steady parallel reaches use a prepared travel coordinate. Source and mouth blend the
  running and receiving waves by the joined current. Metal follows the marker through the former renewal
  cycle and matches the float's courses with the current on and off. The cost record now investigates
  comparable scene and output passes. The widened source footprint keeps the flared bank wet at high stage.
  [Review follow-up evidence](../../../.orchestrate/evidence/WATERS/WP9/revision-1/README.md).

- 2026-11-26 WP9 second review follow-up. A general chart carries a coherent
  ripple pattern and renews its local current offset before the departure coordinates
  accumulate distortion. Metal tracks the varying-current marker through the old
  25-second collapse and past one minute. The public query applies the parallel
  travel coordinate's derivative to its slope and horizontal displacement. Metal
  compares both speed sections with neighbouring heights at the sampled frame time.
  The Chrome course and the paired 1440p cost check also pass.
  [Target evidence](../../../.orchestrate/evidence/WATERS/WP9/revision-2/README.md).

- 2026-11-26 WP9 third review follow-up. General charts prepare reference current by
  same-direction runs on each map axis. The draw and query use the same reference at a
  chart-to-chart join and scale it with the joined row's current. Steady parallel travel
  continues through still sections at a finite derivative and blends to the still field.
  On a single connected chart, the Metal depth marker tracks each running lane through
  renewal and past 60 seconds. The still lane and the all-still control measure within
  0.019 m/s of zero. The earlier varying-current height and parallel-query slope regressions
  pass. [Target evidence](../../../.orchestrate/evidence/WATERS/WP9/revision-3/metal-carriage.md).

<a id="wp9-diagnosis"></a>

- 2026-11-26 WP9 diagnosis (planner), after four failed reviews: the plan was at fault. WP9.2 named no chart,
  so each review made a new one, and the design's two cross-faded samples cannot carry a wave. The design now
  states the three ways a cascade is carried, the third a declared approximation left to `RIVERS`. WP9.2 was
  "the detail moves downstream where the chart's current is 0.5 m/s, moves faster where it is 1.5 m/s, and in
  still water does not move"; it now names four charts, held to direction, order and stillness. WP9.8 is new:
  the query's slope on a sheared chart, the finding outside the items in reviews 2 and 4. The rest stand.
  [Diagnosis](../../../.orchestrate/evidence/WATERS/WP9-diagnosis.md).

- 2026-11-26 WP9 diagnosis follow-up. The query applies the spatial derivatives of both carried cascade
  readings and their blend to height and horizontal displacement. Metal checks direction, speed order,
  stillness and retained height on the four named carriage fixtures. It compares both mailbox slope
  components at eight stations on each of the three named charts after four seconds. The sheared case
  fails when its cross-channel derivative is removed.
  [Target evidence](../../../.orchestrate/evidence/WATERS/WP9/revision-4/README.md).

- 2026-11-26 WP9 bank-flow review fix. Both varying reaches now have
  transverse flow at one bank. The submitted Metal marker moved downstream
  in both reaches and farther in the faster one in every window. All four
  carriage fixtures retained more than half the marker's initial height.
  [Metal readings](../../../.orchestrate/evidence/WATERS/WP9/review-bank/README.md).

## WP25 workspace timing

- 2026-11-26 Main's `workspace-tests` check failed at `ba611f39c2a7` with nothing asserted wrong: on a loaded
  Mac `surf_gpu many_component_metal_cut_matches_the_model_with_grouped_or_single_stations` was stopped at
  ten seconds and again at 30 s alone. No commit broke it. Alone it uses 3.3 s to 3.6 s of CPU, nearly all
  in the CPU model. New WP25, ahead of WP15, keeps the device's proof on 12 stations.
  [Measurements](../../../.orchestrate/evidence/WATERS/WP25/workspace-timing.md).
- 2026-11-26 For the lead, not planned in WP25: two more surf tests ran near the 30 s cap in that run, and a
  fresh GPU test binary waited 14 s on Metal shader compiles while its frame host prepared, which is
  `thrum-render`'s or the test kit's.
  [Both](../../../.orchestrate/evidence/WATERS/WP25/workspace-timing.md#for-the-lead-not-planned-in-wp25).
- 2026-11-26 The rule that merges build for the Mac alone moved from the plan file to
  [the design's handoff](DESIGN.md#proof-and-builder-handoff), to keep the plan file short.
- 2026-11-26 WP25 design review, two Must Fix. (1) Cut-node counts are summed over each tick's replies, not
  asked of every reply. (2) The sheet must reach the many-component pipelines by the query's own selection.
  Suggestion taken: "alone" became "however the stations are grouped into bodies".
  [What changed](../../../.orchestrate/evidence/WATERS/WP25/design-review-fixes.md).
- 2026-11-26 WP25.1 passed on M3 Max Metal with the shared 64-wave sheet and 12 stations. Each posting made one
  dispatch and both cut passes. The test process used 1.03 s of CPU, down from 3.16 s in a fresh baseline run.
  Selecting the lower hit or omitting half the wave lanes each failed a folded station's height comparison.
  The companion surf tests passed in `it`. [Target proof](../../../.orchestrate/evidence/WATERS/WP25/README.md).

## WP15 unblocked

- 2026-11-26 WP15 stopped `NEEDS_CONTEXT` on three questions, with `build/waters` at `eb9042bce` unmerged
  ([handoff](../../../.orchestrate/evidence/WATERS/WP15-handoff.md)). The lead ruled by the owner's bar of
  17 November. (1) Overhead views stay 0.01° off the vertical, 0.096 px at 1440p; no up vector for the
  camera. (2) The trade sea's wedge of 182 to 184 rows is a visible defect: one cut of the summed sheet for
  the lens and its reference. (3) Under a wake or on a current the CPU needs a bound that never leaves a dry
  hole, not exact dry admission.
- 2026-11-26 Planner, on the lead's ruling 2: the body query stays layer by layer. Moving it to the summed
  sheet would change answers WP5, WP6, WP13, WP19, WP21 and WP25 proved, for about 33 mm a float does not
  show. [The design](DESIGN.md#bodies-and-the-query) names who keeps it. No interface changed.
- 2026-11-26 WP15.1 rewritten: the reference is the model's cut of the summed sheet, the sea's case is in a
  trade wind, and the line is held within two pixels where it was one, because the builder's f64
  reconstruction met Metal's drawn edge within two rows and the meniscus is wider. Strict dry admission
  became the bound, with a stone's ring over a lens as the wake's case: the branch's bound has no wake term.
  New profile value, the wake ceiling, 1 m.

- 2026-11-26 Design review at `0533854229df`, three Must Fix on [admission and the lens cut](DESIGN.md#under-water).
  (1) The bound is taken over the rest places that can reach the lens. (2) The 1 m wake ceiling is gone: a
  live wake admits the lens, and WP15.9 records that cost. (3) On a current the lens cut reads the draw's
  carried place. WP15.1 and WP15.9 rewritten.
  [What changed](../../../.orchestrate/evidence/WATERS/WP15/design-review-fixes.md).

## WP15 branch checkpoints before the revised plan

- 2026-11-26 WP15 checkpoint. The optional water view reuses the opaque gather, classifies
  points on the jittered near plane and draws the underside with the surface's depth and
  history. Metal fixture tests cover the per-column line through a three-surface lip,
  water transport and exposure, and the temporal attachments. The current lens samples
  still need qualification on short waves and at capture resolution.
  [WP15 evidence](../../../.orchestrate/evidence/WATERS/WP15/README.md).
- 2026-11-26 WP15 needs a camera seam ruling. The shared sky kit rejects an eye below
  world sea level and a vertical view by design. Its lighting path also uses the
  eye's world height as the atmosphere's nonnegative altitude. Permit below-sea view
  positions and an explicit up axis while keeping the atmosphere's altitude valid, or
  approve an inspection route with separately authored water levels and views.
  The existing island lake also needs an authored deep inspection spot for the 5 m look.
  [WP15 handoff](../../../.orchestrate/evidence/WATERS/WP15-handoff.md).

- 2026-11-26 WP15 checkpoint. Optics unprojects copied depth and lens points with the inverse raster
  projection. On Metal a stationary camera sees the meniscus move across the centre texel with jitter.
  Restoring the unjittered inverse makes that test fail. The draw blends the two surface compositions across
  the first submerged pixel, and underwater traces preserve the gather's viewport fade. Both hosts can
  capture a held waterline or a submerged view in elapsed time. The 1440p folded-lip witness and swash
  crossing are still open. The shared sky camera still needs a vertical basis decision for the overhead
  inspection. [Target results](../../../.orchestrate/evidence/WATERS/WP15/resume-diagnostic/README.md).

- 2026-11-26 WP15 lens proof. At the flagged folded-lip pixels, the Metal frame's uploaded
  strip height agrees with the model to within 0.001 of a vertical pixel. The folded sheet
  can hide the near-plane witness even inside the model's wet region. Near-plane panel pairs
  now use the brightest ordinary witness for each pixel and compare its matching underwater
  arm. All four 1440p lens cases agree beyond one pixel with full witness coverage. Dry
  admission with active short waves is still open.
  [Metal evidence](../../../.orchestrate/evidence/WATERS/WP15/seam-diagnosis/README.md).

- 2026-11-26 WP15 offshore admission. A uniform, uncarried sea row now bounds the realized
  short-wave height over the near-plane footprint and its texture taps. The bound uses the
  strongest 64 modes per band and the full amplitude of the remaining modes. The Metal
  trough reproduced earlier skips the gather on both open and mapped water. The same lens
  at the crest still gathers. Transport, wakes, shallow gain changes and uncertain offshore
  bounds retain conservative admission. WP15.1 still needs strict dry admission there.
  [Target evidence](../../../.orchestrate/evidence/WATERS/WP15/short-admission/README.md).
- 2026-11-26 WP15 admission follow-up. The 64-mode bound stays above 17 m on the sample
  offshore Trade footprint, while the direct short-wave height at its centre stays within
  0.4 m. A CPU prototype groups the complete spectrum by temporal frequency and computes
  only the interpolation taps near the lens. It agrees with the f64 reference at those taps.
  A fixed footprint is cheap once warm. Moving the footprint introduces cold rebuilds that
  need further work before the approach can be used on a frame's submission path.
  [Spectrum and timings](../../../.orchestrate/evidence/WATERS/WP15/short-admission/README.md#trade-spectrum-follow-up).

- 2026-11-26 WP15 Trade admission. The offshore short-wave bound now reads the full
  spectrum at the near-plane footprint's periodic texture taps. The CPU groups
  coefficients by temporal frequency, reuses taps as the lens moves and retains a
  bounded cache. On Metal the dry Trade lens skips the gather at six poses, including
  a move longer than the shortest patch. On Chrome the dry Trade lens encodes neither
  underwater pass. Both targets still gather when the lens is under. Static inshore
  gains, transport and wakes need separate qualification.
  [Trade evidence](../../../.orchestrate/evidence/WATERS/WP15/trade-admission/README.md).

- 2026-11-26 WP15 swash alignment. Matched Metal frames put the old lens cutoff
  0.197 m above the drawn shore sheet at the centre column. The lens now applies
  the model's short-wave contour weight and includes the short-band power when
  solving the long-wave sheet. The ten matched Metal views lose the wide detached
  dark band. A thin line and darker underside patches still need the crossing
  inspection. Chrome's trade lake hold still has dark and pale waterline bands.
  The exact overhead views need an opt-in up vector in the shared sky camera.
  [Metal and Chrome evidence](../../../.orchestrate/evidence/WATERS/WP15/trade-admission/README.md).

- 2026-11-26 WP15 target rerun. All five configured commands passed on the clean
  swash renderer at `53d6dcf14`. Chrome submitted its 13 lens frames with zero
  validation faults. Metal recorded the paired 1440p sea and lake costs.
  [Configured commands](../../../.orchestrate/evidence/WATERS/WP15/trade-admission/swash-items.json) ·
  [Chrome](../../../.orchestrate/evidence/WATERS/WP15/trade-admission/chrome-swash-exact/run.json) ·
  [Metal costs](../../../.orchestrate/evidence/WATERS/WP15/dive-cost-53d6dcf14304.json).

- 2026-11-26 WP15 near-clip handoff. The tagged 1440p Metal comparison places
  the narrow swash stripe on the drawn underside, beside a fullscreen ray
  with an opaque bed sample. The two water paths now blend at the near clip
  around the lens line. The strong stripe becomes a faint line in the matched
  views. Darker underside patches remain visible in motion.
  [Metal comparison](../../../.orchestrate/evidence/WATERS/WP15/residual-line/README.md).

- 2026-11-26 WP15 Trade sea gap. The fixed 1440p Metal tags leave 182–184
  centre-column rows of bare bed between the dry sheet and the underwater
  draw. The drawn rest grid cuts the summed displacement, and the lens adds
  short waves in world coordinates to a long-wave cut, as the body query
  does. The builder proposes one combined cut for the lens and its model,
  with the body-query contract the planner's. Checks pass at `237ffe0bd`.
  [Target evidence](../../../.orchestrate/evidence/WATERS/WP15/residual-line/README.md).

- 2026-11-26 WP15 mapped admission. The dry proof now bounds the short-wave
  gains across a footprint within mapped still water. A Metal fixture over
  a sloping bed skips the work while wholly dry and gathers when lowered
  two centimetres into the attenuated trough. The model checks both pixel
  sets. Disabling the mapped proof makes the dry check fail.
  [Metal evidence](../../../.orchestrate/evidence/WATERS/WP15/mapped-admission/README.md).

- 2026-11-26 WP15 mapped admission evidence. All five configured commands
  passed at `32a3d8367`. Chrome's dry mapped frames match with the capability
  enabled and disabled. The moving Metal Trade fixture now records timing
  and colour from one submission at the same frame clock as its ordinary
  arm. The synchronized supplemental 1440p run passes all seven tests.
  [Target evidence](../../../.orchestrate/evidence/WATERS/WP15/mapped-admission/README.md).

- 2026-11-26 WP15 lake window. At 5 m and 45° off vertical, Metal tags
  show direct refracted sky inside the lake window and the bank compressed
  at its left edge. An arm omitting only the water path to the eye makes
  both readable. The declared lake attenuation accounts for their muted
  appearance in the ordinary frame. The diagnostic stays in evidence.
  [Window comparison](../../../.orchestrate/evidence/WATERS/WP15/window-traces/README.md).

- 2026-11-26 WP15 live wake admission. Metal submits no gather over the reset
  wake window. After an impulse, a dry lens five metres above sea level
  admits the gather on the impact tick and the next tick. A camera moved
  clear of both windows skips it. Admission tracks sources recorded into
  the same wake endpoints the shader samples. The vertex draw now calls
  a shared displaced-vertex function for the forthcoming summed cut.
  [Live wake control](../../../.orchestrate/evidence/WATERS/WP15/live-wake-ground.log).

- 2026-11-26 WP15 rest cells. The lens now obtains the wake's horizontal
  admission bounds from the draw's own mesh grids. The CPU fixture
  proves clipping across a nested sea ring join and skipping the coarser
  ring's unused interior. Metal's lens suite still passes all eight
  existing cases. The per-pixel summed cut remains open.
  [CPU bounds](../../../.orchestrate/evidence/WATERS/WP15/rest-lattice.log) ·
  [Metal lens](../../../.orchestrate/evidence/WATERS/WP15/rest-lattice-metal.log).

- 2026-11-26 WP15 summed lens cut. The lens and sheet share the submitted
  displaced vertices and carriage. Metal matches the f64 reference to
  two pixels at 1440p and composes the trough, carried crest and stone
  ring witnesses. Chrome passes the corresponding lens cases. The 1440p
  cost record includes the dry craft view with and without a live wake.
  [Lens evidence](../../../.orchestrate/evidence/WATERS/WP15/lens-proof.md) ·
  [Paired cost](../../../.orchestrate/evidence/WATERS/WP15/dive-cost-316a8b7139c0.json).

- 2026-11-26 Inspected the underwater windows, lighting and lens crossings on
  Mac Metal and checked the noon lake views on Chrome WebGPU against the Metal
  portable recipe. The [visual proof](../../../.orchestrate/evidence/WATERS/WP15/visual-proof.md)
  indexes the stills and elapsed sequences, including the Trade swash foam and
  the held crossing. The deep inclined lake view retains the compressed bank
  on both targets.

- 2026-11-26 Repaired WP15.1's dry comparison. The mapped trough differed at
  four pixels with matching clocks and the lens unadmitted. Two ordinary Trade
  hosts also differed with composition disabled in both. The Metal fixtures
  now compare the opaque near-plane panel bit for bit and check the omitted
  passes on those same frames. They run serially to fit the Metal timestamp
  pool. [Lens proof](../../../.orchestrate/evidence/WATERS/WP15/lens-proof.md)

- 2026-11-26 Repaired the reviewed lens cut and dry admission. The solved
  river and lens share the final depth refinement. Zero-rate rain preserves
  wind displacement, active rings admit the lens, and independent cases
  exercise carried gain and weight. Metal verifies actual GPU exposure words.
  Chrome and Metal show the bank, moving whitecaps and a coherent hull at the
  crossing. The 1440p cost comparison now tracks a pass across renumbering.
  [Lens](../../../.orchestrate/evidence/WATERS/WP15/review-lens-proof.md) · [Views](../../../.orchestrate/evidence/WATERS/WP15/review-visual-proof.md) · [Cost](../../../.orchestrate/evidence/WATERS/WP15/review-cost-proof.md).

- 2026-11-27 Repaired the WP15 optical source and admission findings.
  The underside takes opaque light along the optical rays, and the lake
  window shows the drawn bank. Metal proves independent carried-gain and
  carried-weight admission. Reviewed the crossings and overhead windows
  on Metal and hardware Chrome, and refreshed the paired 1440p cost record.
  [Radiance](../../../.orchestrate/evidence/WATERS/WP15/optical-repair-source-proof.md) · [Admission](../../../.orchestrate/evidence/WATERS/WP15/optical-repair-admission-proof.md) · [Views](../../../.orchestrate/evidence/WATERS/WP15/optical-repair-visual-proof.md).

- 2026-11-27 Kept mixed-map water vertex positions invariant across the
  regular and refined draws. Metal's tidal join returned within its original
  depth tolerance and all 26 lens tests passed.
  [Join and lens checks](../../../.orchestrate/evidence/WATERS/WP15/river-join-invariant-final.log).

- 2026-11-27 Restored the real bank in the ordinary lake's overhead window for WP15.3 and WP15.8. The 1 m camera uses the raised-stage route's widening above 45°, which keeps the bank in the opaque gather. The matching capped-terrain shots remove the terrain strip on both targets. All five configured item checks passed, and the paired 1440p cost record includes the shared-load tripwire investigations.
  [Target stills, elapsed captures and checks](../../../.orchestrate/evidence/WATERS/WP15/bank-repair/README.md).

## WP15 diagnosis

- 2026-11-27 Planner, after four failed reviews, three on WP15.3 and WP15.8. The plan was at fault in one
  clause: WP15.3 asked for the bank inside the sky window. Cue W9 asks for the sky through the window, and
  [the window's refracted ray](DESIGN.md#under-water) is traced on screen, where a straight-up view never
  holds a far bank: 76° off the axis of a view that reaches 69°. Each repair went round that. Review 2 found
  a bank colour made up from the bed's slope. Review 3 found the bank only where the camera had been widened
  to 154°. Review 4 found the ordinary lake widened too, and strips of sky across the hull where the march,
  stretched to 128 m for the bank, stepped over hits 2 to 12 cm along the ray. With the camera at 105°,
  review 3 passed every line but the bank's.
- 2026-11-27 WP15.3 rewritten, from "the sky, the bank and the craft's hull at its waterline show inside a
  bright disc": the bank is gone, the hull in the disc is one unbroken shape, the views are at 105°, and the
  inspection is five numbered questions. WP15.8 reads WP15.3's list and is unchanged. The design declares
  that the window shows what the camera's own view holds, gives the refracted ray the reflected ray's rule
  for registered bodies, and fixes the inspected field of view.
  [Finishing WP15](DESIGN.md#finishing-wp15-after-its-diagnosis) replaces the note on resuming its branch.
  The other seven items stand as written and passed reviews 3 and 4.

## WP15 hull and window repair

- 2026-11-27 Restored the 105° dive camera. The underwater air ray searches
  registered bounds from the interface and refines the copied hull depth
  before choosing its colour. The near-face control, the five configured checks
  and the native Metal, portable Metal and Chrome inspections passed. The
  raised-lake crest still produces pale overhead foam after its authored modes
  were adjusted to clear the angular edge. The paired 1440p record covers the
  shared-load cost. [Target proof](../../../.orchestrate/evidence/WATERS/WP15/hull-repair/README.md).

## WP16 caustic draw

- 2026-11-27 Planner, after WP16's builder ended `BLOCKED needs_dependency`
  ([handoff](../../../.orchestrate/evidence/WATERS/WP16-handoff.md)): `simulate` gave an effect a compute pass
  only, and the caustic field is drawn. The field stays a draw, as the design has it, and
  [`EFFECT-GRAPH` WP7](../EFFECT-GRAPH/DESIGN.md#a-simulate-pass-that-draws-wp7) lets a `simulate` pass draw
  into its effect's own textures. WP16 now waits for `EFFECT-GRAPH:WP7`. No item and no word of the design
  changed.
- 2026-11-27 Planner, for WP16's next builder. Declare each rung's draw as a `simulate` pass on that stage,
  with its attachment and the forward pass's read in the graph, and record no draw from a callback that
  holds the encoder. A rung's pass may be skippable, which is how the field's cadence and its count of
  rungs stay knobs. If the stage as built lacks something the field needs, write the proposal here and end
  `BLOCKED`. The meter on `build/waters` at `e67b55584` stands. WP16.8's 20 m is reached in the example's
  own scene: its dive site and the height it lifts the sea to are the example's, and the sky's altitude
  range is not changed for it.

## WP16 shallow beams

- 2026-11-27 Planner, after WP16's builder ended `BLOCKED needs_context` on the three-look rule: WP16.7's
  beams from 1 m at noon are narrowed to a glow, and no technique is added. Part S3 puts the streaks under 1%
  of the picture there, against about 10% from 3 m. Beams stay asked from 3 m and 10 m and from 1 m with the
  Sun low, and the hull line is the design's: its shadow darker than the lit water beside it. WP16.6, WP16.8
  and WP16.11 are unchanged.
  [The decision](../../../.orchestrate/evidence/WATERS/WP16-shallow-beams-decision.md).

## WP16 noon lake beams

- 2026-11-27 Planner, for Must Fix 1 of the design review at `2054bb2a03f9`: WP16.7 now names 3 m under the
  lake at noon as a station where separate beams must stand and sweep, so neither it nor WP16.11, which
  takes the view by reference, can pass on a noon lake that is a glow all the way down. The design gives
  part S3's figure for the view.
  [The change](../../../.orchestrate/evidence/WATERS/WP16-noon-lake-beams.md).

## WP16 shallow stations parked

- 2026-11-27 Lead's ruling, after WP16's builder ended `BLOCKED needs_context` at the three-look limit on
  WP16.7 a second time, six looks in all
  ([handoff](../../../.orchestrate/evidence/WATERS/WP16-handoff.md), `build/waters` at `37bd113a3`): park
  the two failing beam stations, keep in WP16.7 what reads, and move the two to a later work package that
  first settles the optics mismatch by a study of shipped games, modern techniques only, then builds.
- 2026-11-27 Planner. WP16.7 is written again without those two stations. WP16.11 is unchanged, so Must
  Fix 1 of the design review at `2054bb2a03f9`, the lake's separate beams at noon in Chrome, moves to
  WP26.4. WP26 is new, after WP14 and before the close, and no other module waits for it. Resume
  `build/waters` at `37bd113a3` and tune nothing toward the two parked views.
  [Its design](DESIGN.md#beams-in-shallow-water-wp26) ·
  [The change](../../../.orchestrate/evidence/WATERS/WP16-parked-stations.md).
- 2026-11-27 Planner: the assumption that only WP14 and the close wait for `SCENE-VIEWS` and
  `APPLE-PRESENTATION` left the plan file; those dependencies are Done and `depends_on` holds them.
- 2026-11-27 Planner, a risk for WP16's review. Part S3's share in the example's water does not tell the
  parked stations from those that stay: the sea from 3 m at noon is 4.1% to 5.2%, below the parked lake's
  6.2% to 7.9%, and the builder's inspection found weak separation at several stations it did not name. If
  a review fails a kept station on this cue, the remedy is to move that station to WP26, not another look.
  [Figures](../../../.orchestrate/evidence/WATERS/design-proof/shaft-stations-by-water.txt).

## WP26 design review

- 2026-11-27 Planner, for the four Must Fix findings of the design review at `2f7280906364`. Only WP26
  and [its section](DESIGN.md#beams-in-shallow-water-wp26) changed.
  [The changes](../../../.orchestrate/evidence/WATERS/WP26-design-review-fixes.md).
- 2026-11-27 Planner, Must Fix 1: bound 4 and WP26.3 have a profile with caustics and without shafts
  keep the net on the bed, with no shaft, shaft pass or shaft-only resource; it no longer draws WP15's
  frame.
- 2026-11-27 Planner, Must Fix 2: bounds 3 and 6, WP26.2 and WP26.4 judge WP16.6's receivers again when
  the remedy changed the caustic field, on Metal and at noon in Chrome, and a reviewer question settles
  whether it did from the diff.
- 2026-11-27 Planner, Must Fix 3: WP26.1's study adds the water's scattered light alone and the caustic
  field for each view, and names a cause, of four, only with the pictures that show it.
- 2026-11-27 Planner, Must Fix 4: WP26.5 has its own check, `--scene shallow-beams`, whose record holds
  each pass's time at the starting revision and trips a wire 25% over it. Still a tripwire.
- 2026-11-27 Planner, the review's suggestion taken: a note that a reference game's beams move rests on
  a clip or frames in time order.
- 2026-11-27 Planner, for WP26's builder. Take WP26.5's figures at the starting revision before any
  change, under the load the later record will have. Bound 4's test wants a view of open water with no
  receiver in it, since the net on a panel is the one thing caustics alone add to the frame.
- 2026-11-27 Planner, for the two Must Fix findings of the design review at `a40862cb2b73`, the last
  round: the script approves this design without another review. Only WP26 and
  [its section](DESIGN.md#beams-in-shallow-water-wp26) changed.
- 2026-11-27 Planner, Must Fix 1, a remedy in the composition could dim the net with the field and the
  water untouched: bound 6 now has three paths to a receiver, and the new one is what the frame draws
  between a receiver and a lens under water, the receiver's light that reaches the lens and the light
  added in front of it, the shafts' included. A change to code the receiver's view shares with the view
  of the surface from below counts as reaching the receiver, and has WP16.6 judged at its views from
  under water, in WP26.2 (question 10) and at noon in Chrome in WP26.4 (question 5). A change only the
  surface's view runs stays at the two stations and WP16.7's views. WP26.2's reviewer question settles
  which of the three from the diff.
- 2026-11-27 Planner, Must Fix 2, one depth of the field cannot tell the field from the march: the
  study's picture of the field at the rung nearest the lens is gone. WP26.1 keeps three pictures of each
  view, which settle the example's water and the composition. It names the field or the march only with
  evidence of what the field supplies along the view's rays over the whole path from the lens to the
  surface, beside what the march returns: the field where that supply, summed, holds no separate beams,
  the march where the sum holds them and its output does not. The builder chooses the diagnostic.
- 2026-11-27 Planner, the review's suggestion taken: WP26.5 passes on its check alone, as the project's
  proof policy has a tripwire record pass, and its reviewer question is gone. A pass the remedy adds is
  marked absent at the starting revision and counts in the shafts' passes taken together.

## WP16 hull and float net parked

- 2026-11-27 Lead's ruling, after WP16's builder ended `BLOCKED needs_context` at the three-look limit on
  WP16.6 ([handoff](../../../.orchestrate/evidence/WATERS/WP16-handoff.md), `build/waters` at
  `d072eb924`): park the joined net on the hull and the float, as the shallow beams were. Keep in WP16.6
  what reads, and move the hull's and the float's net to WP26 with the beams, as one study of underwater
  light on receivers and in shafts that researches shipped high-end games, modern techniques only, before
  building. `SHOWCASE` does not wait for it.
- 2026-11-27 Planner. WP16.6 is written again: the bed's net, moving light on the hull's sunlit side and
  the float with its shape not judged, none in a calm, at night, under cloud shade or in the hull's shadow,
  no repeat, no swim and no window edge, as nine numbered questions. WP16's name and bar say the same.
  WP16.11 is unchanged and takes the new list by reference. Resume `build/waters` at `d072eb924`.
- 2026-11-27 Planner. WP26 takes the joined net: WP26.6 is its part of the study and WP26.7 judges it on
  Metal, WP26.4 at noon in Chrome, and WP26.1's remedy is one for both cues.
  [Its design](DESIGN.md#light-under-water-that-wp16-left-wp26) has the beams' section under a new heading
  with [the net's](DESIGN.md#the-net-on-the-hull-and-a-sunk-float), three leads for the study, and the six
  bounds written for both cues. WP26.3 and WP26.5 are unchanged.
- 2026-11-27 Planner. Bound 6 lost its three conditional paths to a receiver. A remedy for the net reaches
  the field or the receivers' read of it, so WP16.6's list is judged again at all its views whatever the
  remedy changed, in WP26.7 and at noon in WP26.4. Only a body's changed water is still conditional, by
  WP16.8's descent in WP26.2. WP26.2's reviewer question now asks that alone.
- 2026-11-27 Planner, not changed here: WP16.7's dark water beside the hull, which the handoff leaves open
  with looks remaining. The builder's matched view of the signed march beside the frame is the next step.
  [The change](../../../.orchestrate/evidence/WATERS/WP16-parked-net.md).

## WP26 study design review

- 2026-11-27 Planner, for the three Must Fix findings of the design review at `9c3ae63a5`. Only WP26.1,
  WP26.6, WP26.4 and [WP26's section](DESIGN.md#light-under-water-that-wp16-left-wp26) changed, and all
  three findings were about the study that chooses the remedy.
- 2026-11-27 Planner, Must Fix 1, a level plane at one depth cannot tell the field from the read: WP26.6's
  picture of the level plane is replaced by what the caustic field supplies at the receiver's visible
  points, each at its own depth and Sun-ray exit, by a diagnostic the builder chooses that does not pass
  through the production read. The read is a cause where the net joins there and not in the factor. The
  level plane stays as a fifth picture for one question only, where that picture holds no net: a net on
  the level and none at the receiver's points is the light's shape on the face, and none in either is the
  field. The design has the upright face cutting sheets of light as a lead, with the handoff's rungs.
- 2026-11-27 Planner, Must Fix 2, a net lost in the water in front of the hull went to the forward
  lighting's owner: WP26.6 adds a picture of the receiver as the forward pass shaded it, with none of the
  water between it and the lens. The receiver's lighting is a cause only where the net joins in the factor
  and not on the shaded receiver. Joined on the shaded receiver and not in the frame names the water in
  front, which is the water's to remedy. The design's stop for a change to ruling 5's seam now holds for
  the first alone, and what the water draws in front of a receiver is on the list a remedy may change.
- 2026-11-27 Planner, Must Fix 3, the study could pass with every technical source only found: WP26.1 (d)
  asks for at least one account read on shafts and one on the net on a receiver that is not the bed, each
  with a note of how the pattern is made, how it reaches the receiver or the volume, what hardware it
  asks, and what the remedy takes from it. Each change names the account read it draws on, or says none.
  Nothing rests on an account only found, and how a named game draws a cue is cited or marked as an
  inference from its frames. The reviewer question opens each account read. A planner opened NVIDIA's
  account, Unity's HDRP caustics page and Unity's Unity 6 page for what they cover; the design says what.
- 2026-11-27 Planner, both reviewer questions are new or longer: WP26.6 has one, that its two diagnostics
  are what the record says, because a picture of the production read under another name would pass the
  inspection.
- 2026-11-27 Planner, the review's suggestion taken: WP26.4 adds the hull and the float under the lake
  in a trade wind with the Sun 15° up in Chrome, one question, as one of the two views on record with no
  net.
- 2026-11-27 Planner, for the one Must Fix of the design review at `9846c1572`, a net on a level plane and
  none on the hull could rule out a remedy to the field for the wrong reason: WP26.6 loses the fifth
  picture and names four causes. No joined net at the receiver's own points is the field's light at the
  receiver, left open between the field's resolution and the light's shape on the face.
- 2026-11-27 Planner, same finding: the record says which of the two, or rules a remedy out on either,
  only with further pictures at the receiver's points in which only the field's fineness differs. Only
  WP26.6 and [its design](DESIGN.md#the-net-on-the-hull-and-a-sunk-float) changed.
  [The change](../../../.orchestrate/evidence/WATERS/WP26-level-plane-fix.md).

## WP26 moved forward

- 2026-11-27 Owner, in chat, after the lead explained that WP26 was queued behind other water work: "Yes, move
  Waters WP26 forward now".
- 2026-11-27 Planner: WP26 now follows WP16 in the done-when file and the plan file, ahead of WP20, WP10, WP14
  and WP11. No item, quality bar or `depends_on` changed, so the study still comes first (WP26.1, WP26.6) and
  its accounts are still of engines and games from 2020 on. WP26 needs only WP16, which the file's order gives
  it. WP16 is untouched.
- 2026-11-27 Planner, what now waits for WP26: WP20, WP10, WP14 and WP11 here, and through WP10 and WP14
  `RIVERS` from WP7 and `PUDDLES` WP7. `SHOWCASE` waits for no water work package, directly or through another
  module. If WP26 ends `BLOCKED`, a planner can move it back behind WP14 to free them. The builder stops at
  the design's three-look stop, as before.
- 2026-11-27 Planner, left for the next change to the design: its line in
  [WP26's section](DESIGN.md#light-under-water-that-wp16-left-wp26) that inside the module only WP11 waits for
  WP26 is from before the move. Changing the design's text holds every unfinished work package, WP16's review
  included, until a design review passes, and the task bars a change that reaches WP16. The plan file's note
  under WP26 says what waits.
- 2026-11-27 Planner, to keep the plan file under 1,500 words, two assumptions about Done work left it. Both
  still hold, and the design has them ([the query's layers](DESIGN.md#bodies-and-the-query),
  [carriage](DESIGN.md#carriage-by-the-current)): "carried ripples are proved on four named charts (WP9.2);
  their speed on a sheared chart is a known gap, left to `RIVERS`", and "the lens alone is cut from the drawn
  sheet, floats staying 33 mm off; a dry camera over a live wake pays the gather".

## WP16 bed net and keel parked

- 2026-11-27 Lead's ruling, after WP16's builder ended `BLOCKED needs_context` again with nine of twelve items
  passing ([handoff](../../../.orchestrate/evidence/WATERS/WP16-handoff.md), `build/waters` at `da0e65a1d`):
  the bed's net and the light beside the keel are the underwater-light problem WP26 studies, and WP26 builds
  next, in line with the owner's "Yes, move Waters WP26 forward now". Move the open bed-net and keel cues from
  WP16.6, WP16.7 and WP16.11 into WP26, keep what reads, and have WP26's research cover bed nets too, with the
  builder's diagnosis: one bed view at one clock that reads the caustic field, the receiver's Sun factor and
  the composited picture apart.
- 2026-11-27 Planner. WP16.6 is written again as ten questions. It keeps a fine net in the pond and the beach's
  shallows, where a line with gaps passes; uneven light that travels on the lake's bed at both Suns and the
  sea's at noon, with its shape not judged; the hull's and the float's moving light; and the calm, night,
  shade, hull-shadow, tile, swim and window-edge controls. It asks nothing of the sea's bed with the Sun 15°
  up, where the crops show almost none. WP16.7 loses the water beside the keel and its view, and has six
  questions. WP16's bar says the same. WP16.11 is unchanged and takes both lists by reference. Resume
  `build/waters` at `da0e65a1d`.
- 2026-11-27 Planner. WP26 takes both cues. WP26.8 is new, the bed's part of the study: the hull's four
  pictures taken of the lake's and the sea's beds, whether the bed's Sun rays leave the water inside the
  window, and frames of beds in four shipped games. WP26.9 is new, the keel's part: the frame, the frame with
  the craft casting no shadow, their difference, the scattered light alone and part S3's water. WP26.7 judges
  the joined net on the two beds from 3 m under, and WP26.2 the dark water beside the keel, with a question
  that it lies where the hull stands before the Sun. WP26.4 judges both at noon in Chrome. WP26.1's accounts
  read cover the net on a bed, and its remedy is one for four cues. WP26.6, WP26.3 and WP26.5 are unchanged.
- 2026-11-27 Planner. [The design](DESIGN.md#light-under-water-that-wp16-left-wp26) has two new sections,
  [the net on the deeper beds](DESIGN.md#the-net-on-the-deeper-beds) and
  [dark water beside the keel](DESIGN.md#dark-water-beside-the-keel), with what is known, the leads and the
  study of each. Its line on what waits for WP26 now follows the move of WP26. A design review precedes the
  builders, as for any change to the design.
- 2026-11-27 Planner, from the images: the pond's and the beach's crops hold a net, and the lake's and the
  sea's hold soft patches (`WP16/resume/receivers/bed-*.jpg`). The planner opened Unity's HDRP caustics page
  for what it says of beds. Three searches found no talk from 2022 on about a shipped game's net on a sea bed.
- 2026-11-27 Planner, for WP26's builder: WP16's fresh Chrome capture beside the keel stalled the host while
  frames were exported and wrote no receipt, so try that route before WP26.4's captures. The keel is 1.37 m
  below the mean water, and the example's pose marked for it, at 0.82 m, is above it.
  [The change](../../../.orchestrate/evidence/WATERS/WP16-parked-beds-and-keel.md).

## WP26 beds and keel design review

- 2026-11-28 Planner, for the four Must Fix findings of the design review at `4c9728a1c`. Only WP26.4, WP26.7,
  WP26.8, WP26.9 and [WP26's section](DESIGN.md#light-under-water-that-wp16-left-wp26) changed. None went
  against a decision, and nothing was left out as beyond scope.
- 2026-11-28 Planner, Must Fix 1, the bed's net was judged from 3 m alone and the remedy could raise the bed:
  WP26.7 judges the bed at WP16.6's own views under water, from 0.5 m and from 3 m under the lake and the sea,
  looking down (question 7, each depth by its own views) and level (question 8), at each Sun and in each wind,
  the sea's offshore bed through all the water over it. The design no longer lets the remedy change the bed's
  depth under the stations: [it keeps the stations](DESIGN.md#the-net-on-the-deeper-beds) and leaves the bed
  under them no nearer the surface, and a new reviewer question on WP26.7 reads that from the diff. No item
  measures the bed's height.
- 2026-11-28 Planner, Must Fix 2, Chrome lost the fine net seen through the surface: WP26.4 judges it again
  from 2 m above the pond and the beach's shallows at noon (question 8), takes WP16.6's list at all its noon
  views (question 9), and takes the bed from both depths (question 6, WP26.7's questions 7 to 10).
- 2026-11-28 Planner, Must Fix 3, the difference of two frames could not name the view or the march: WP26.9
  names three causes. The example's water and the composition are as before. No darker water in the scattered
  light alone is the shadow's loss there, open among the view, the march and a shadow too slight in this water
  to see. The record says which, or rules a remedy out on one, only with evidence of which lines of sight
  through open water cross shadowed water, and for the march or the shadow's own light a finer sum of the
  march's own source beside the march's output. The difference picture stays and names no cause. WP26.9 has a
  reviewer question for those diagnostics, asked only where the record uses them.
- 2026-11-28 Planner, Must Fix 4, a failed trial read between two rungs said nothing of the waves' light:
  WP26.8 leaves the field's light at the bed open among five, the depths the rungs are stored at added (11.31 m
  and 16 m about the sea's bed at 13.44 m). One of the field's four is a cause where the net joins with that
  one thing changed. The waves' light is a cause only where the generator, run at the bed's own depths and not
  read from stored rungs, holds no net at two finenesses that agree. Any other picture in which the net stays
  apart names no cause and rules out no remedy. The fourth picture's line says whether it was read from rungs.
- 2026-11-28 Planner, the review's suggestion, taken in part: WP26.8 takes its four pictures and four causes
  from WP26.6 by reference, and its list has seven questions for nine. WP26.6 is unchanged, since the review
  found it settled and a change would give the next review more to read.
- 2026-11-28 Planner, for the two Must Fix findings of the design review at `b2ecef8bf2`, the last round
  before building. Only WP26.9 and [the keel's study](DESIGN.md#dark-water-beside-the-keel) with its line in
  [WP26's proof](DESIGN.md#proof-for-wp26) changed. Neither went against a decision, and nothing was left
  out as beyond scope. The review made no suggestions.
- 2026-11-28 Planner, Must Fix 1, a view could be blamed whenever all its lines of sight crossed some shadow:
  the cause is now read from how far each line passes through shadowed water. The view is a cause only where
  no line through the frame's open water passes through shadowed water for a different distance from the
  lines next to it, as when the shadow lies outside that water. Where neighbouring lines differ in that
  distance, whether or not either is clear of the shadow, a finer sum that holds darker water next to lighter
  names the march, and one that holds none names the shadow's own light. Evidence that shows none of the
  three leaves the cause open. The review's case, a lens 2 cm inside the edge with lines 0.077 m and 0.725 m
  in shadow, now reaches the finer sum and cannot name the view.
- 2026-11-28 Planner, Must Fix 2, the reviewer question asked for a finer sum of a record that named the view
  alone: WP26.9 names two kinds of evidence, the shadow's place and the finer sum. Saying the view, or ruling
  a remedy out on it, takes the first alone. Saying the march or the shadow's own light, or ruling a remedy
  out on either, takes both. The list asks them apart (questions 5 and 6, the later ones now 7 to 9), and the
  reviewer question asks of the shadow's place for any of the three and of the finer sum only for the march
  or the shadow's own light.
## WP16 meter and caustic pass dependency

- 2026-11-27 The dive camera takes its incident-meter factor from the water
  model at display time. On Metal the unit factor preserved the resolved
  exposure words and a half factor halved measured incident lux. The ordinary
  calm lake and Trade sea also submitted progressively lower incident lux at
  their deeper noon views. [Meter proof](../../../.orchestrate/evidence/WATERS/WP16/meter-proof.md).
- The caustic field needs one additive draw per rung in `simulate`, before
  opaque receivers sample it. [EFFECT-GRAPH](../EFFECT-GRAPH/DESIGN.md#effects-and-stages-wp2-wp3)
  defines `simulate` as compute, and the executor supplies a compute pass.
  The render stage with effect-owned colour attachments would need a seam
  ruling. Propose allowing a graph-declared render pass in `simulate`
  after wave simulation, with the rung attachment and the forward sampled read
  in the graph. This keeps the approved raster producer and its per-pass
  timing. [Builder handoff](../../../.orchestrate/evidence/WATERS/WP16-handoff.md).

- 2026-11-27 After rebasing onto main with EFFECT-GRAPH WP7, the water uses
  named additive draws for the 13 caustic rungs, then filters and reduces
  their irradiance for larger footprints. Metal verified exact unity on
  flat water and moving, depth-dependent patterns with near-unit means.
  [Field proof](../../../.orchestrate/evidence/WATERS/WP16/caustic-field-proof.md).
- The `deep-sea` route submitted Metal frames at 20 m with the eye 6 m
  above the sky datum. The noon bed has very low contrast in this baseline.
  [Route record](../../../.orchestrate/evidence/WATERS/WP16/deep-sea-fixed.json).

- 2026-11-27 The forward pass samples the caustic field on direct Sun at
  opaque receivers. The signed shaft pass uses the same refracted exit and
  the scene's lent point visibility. Metal proved the unchanged calm
  remainder, the low-Sun alignment of the bed and volume shadows, and live
  changes to all six quality controls without pipeline creation.
  [Target checks](../../../.orchestrate/evidence/WATERS/WP16/metal-checks.md).
- Metal compared the caustic receiver with both lens sides, in a shadow and
  with the panel facing down or above the level. The 1440p cost record paired
  the sea, lake and beach with the WP15 rendering path at the same camera poses.
  Shared-load GPU sums exceeded one refresh in both arms and each tripwire
  has its matching pass comparison in the record.
  [Receiver checks](../../../.orchestrate/evidence/WATERS/WP16/metal-checks.md) ·
  [Paired cost](../../../.orchestrate/evidence/WATERS/WP16/under-light-cost-42bdfa59ef17.json).
- Hardware Chrome confirmed unity in calm water, a moving normalized Trade
  ladder, a directly lit receiver and a zero signed march in calm without a
  blocker. Its east-lit box shadow darkened both the bed and the water just
  above it at the same stations. The unit and half-factor meter arms passed
  and the browser reported no validation faults.
  [Chrome WebGPU proof](../../../.orchestrate/evidence/WATERS/WP16/shadow-comparison/run.json).

## WP16 visual inspection checkpoint

- 2026-11-27 Three Metal looks at the deep-sea descent still left the twilight
  bed difficult to read at 3 m and 10 m. The baseline used the offshore dive
  and its incident meter. The next look added surveyed bed landmarks,
  lowered the adaptation share to 0.55, and slowed both waterline approaches.
  The third used clearer offshore water coefficients. At 20 m the foreground
  bed and rocks are visible. At the earlier depths the small shapes of the
  rocks are visible but the bed loses its detail. The dip in contrast needs a design decision before more tuning.
  [Twilight comparison](../../../.orchestrate/evidence/WATERS/WP16/visual-checkpoint/depth-clearer-pair.png).
- The example craft now casts a shadow and samples direct Sun through the
  water. The filtered refracted exit removes the broad diagonal self-shadow
  stripes on the hull and retains the low-Sun net. Sea-bed frames confirm
  the caustic window fade. The lake's close noon shadow still has a coarse
  silhouette, and the night and calm controls and motion must be judged alongside the final receiver views. WP16.6, .7, .8 and .11 remain open.
  [Sea hull](../../../.orchestrate/evidence/WATERS/WP16/visual-checkpoint/sea-hull-filtered-pair.png) ·
  [Lake hull](../../../.orchestrate/evidence/WATERS/WP16/visual-checkpoint/lake-hull-filtered-pair.png) ·
  [Handoff](../../../.orchestrate/evidence/WATERS/WP16-handoff.md).

- The lake's regular clusters persisted with a sparse disk kernel. Integrating the same focal spread over contiguous texels removed them from the matched
  lake view. The native and portable tests still hold the flat rung at exactly
  one. The new paired 1440p record includes the extra horizontal pass and its
  texture. The lake descent now turns toward the bed and stays above the surveyed terrain at maximum depth.
  [Matched captures](../../../.orchestrate/evidence/WATERS/WP16/inspection-round-3/)
  · [Metal tests](../../../.orchestrate/evidence/WATERS/WP16/continuous-caustic-rerun.log)
  · [Hardware Chrome](../../../.orchestrate/evidence/WATERS/WP16/shadow-comparison/run.json)
  · [Paired cost](../../../.orchestrate/evidence/WATERS/WP16/under-light-cost-42bdfa59ef17.json).

- Fixed capture in hardware Chrome now checks that each checkpoint has a
  fresh submission before reading it. The shared shade route exposed
  a thirteenth fragment uniform buffer. The optics record now carries the
  shaft extent for both readers, bringing the layout within the portable
  limit. At 1440p both shaded bodies submit without validation faults.
  [Sea shade](../../../.orchestrate/evidence/WATERS/WP16/portable-shaded/sea.json)
  · [Lake shade](../../../.orchestrate/evidence/WATERS/WP16/portable-shaded/lake.json).

- The contiguous filter removed the repeated clusters in the checked lake
  and sea views. A deeper draft, closed underside and separate receiver
  view expose the craft and float. Low-Sun sequences still show mostly
  elongated light on the hull and only a few highlights on the float.
  The receiver part of WP16.6 remains open.
- Widening the normalized scattering phase made rays clearer in the
  deeper sea and the low-Sun lake. The sea and lake at noon in a breeze
  still show a changing glow at 1 m. The independent inspection could
  see the rays moving in the deeper examples, but it could not verify
  standing beams in the shallow noon views or a dark gap between shafts
  around the keel. WP16.7 remains open.
- The shelf and offshore stations show detail at their fixed depths and
  the corrected lake tour stays above the bed. The dawn crossing keeps
  its exposure scale constant, while a dark interval still separates
  the visible hull in some split frames. A trial that let the moored
  craft heave brought caustics onto exposed surfaces through the mean
  level approximation. That trial was discarded. WP16.8 remains open.
- The bed and shaft visibility now use the same filtered depth comparison.
  Native Metal and hardware Chrome pass the shared shadow checks. The
  portable shade route submits at 1440p without validation errors.
  [Inspection records](../../../.orchestrate/evidence/WATERS/WP16/inspection-round-4/README.md)
  · [Chrome shade](../../../.orchestrate/evidence/WATERS/WP16/shadow-comparison/lake-shade.json).

- Three 2560×1440 Metal looks at the noon sea from 1 m in a breeze still leave WP16.7 open. The focal blur (`75f2e98a4`) shows a soft
  glow. The contiguous blur at the 0.90 phase (`70a563bdd`) still shows
  a glow in the tighter view. Widening the phase to 0.83 (`c94575d7a`) reveals transient streaks, while standing beams remain indistinct.
  The design's three-look rule stops tuning here. The planner needs to
  decide how to deliver the shallow breeze cue before the next build. WP16.6 still lacks a readable net on the float and low-Sun hull,
  WP16.8 still shows a discontinuity across the hull during the split-lens crossing, and WP16.11 depends on the open visual lists.
  [Metal frames and receipts](../../../.orchestrate/evidence/WATERS/WP16/noon-breeze-checkpoint/)
  · [Handoff](../../../.orchestrate/evidence/WATERS/WP16-handoff.md).

## WP16 visual inspection after the replan

- 2026-11-27 Rebased onto the revised WP16.7, preserving the builder
  log and the eight passes on unchanged items. All eight configured
  item commands passed at `bfc67b802`, including hardware Chrome and
  the 1440p paired cost record. The full repository check timed out
  during the serial test reruns. Linux and Windows cross-checks
  also report an upstream PUDDLES Metal-only test helper compiled without its target guard.
  [Configured replay](../../../.orchestrate/evidence/WATERS/WP16/rebased-target-checks/check.json)
  · [Cost](../../../.orchestrate/evidence/WATERS/WP16/under-light-cost-bfc67b802e18.json).
- The three Metal shaft looks since the replan retain the soft changing
  noon glow from 1 m. Contracting the jitter around the midpoint
  reduces the visible grain, while some 3 m noon lake rays still merge
  into the glow and the 1 m low-Sun sea still lacks clearly separated
  beams. The adjusted camera angle improves separation in the lake.
  The moving receiver light reads on the sun-facing float and the
  lit hull, while their low-Sun patterns remain soft and fragmented.
- Six Metal descent routes preserve the bed at depth. The sea's split
  lens still shows an abrupt change between the direct and refracted
  hull with smooth exposure. A fixed-time light-on/light-off comparison
  shows the same spatial split in both arms. Hardware Chrome completed
  the lake and sea travel captures with zero observer omissions.
  WP16.6, WP16.7, WP16.8 and WP16.11 remain open.
  [Target inspection](../../../.orchestrate/evidence/WATERS/WP16/replanned-visuals/README.md).

- 2026-11-27 Rechecked the eight executable target receipts and the Metal
  frames at the two weak shaft stations. Reusing part S3's synthetic
  wave section with the dive showcase's optics gives a 6.2–7.9% green
  visibility proxy for the 3 m noon lake, down from 12.7–18.8% with S3's optics. The 1 m low-Sun sea reaches 2.4–3.8% in green and
  1.3–2.0% in blue. This comparison measures sensitivity to the optical
  coefficients. The three-look limit leaves the design decision with the planner. WP16.6, WP16.7, WP16.8 and WP16.11 remain open.
  [Optics comparison](../../../.orchestrate/evidence/WATERS/WP16/replanned-visuals/README.md#s3-visibility-sensitivity)
  · [Handoff](../../../.orchestrate/evidence/WATERS/WP16-handoff.md).

## WP16 receiver and depth follow-up

- 2026-11-27 The final Metal tour holds the split-lens cases, the sea at
  20 m and the lake at its bed through dawn, noon and twilight. The dawn
  checkpoints at 1/30 s show the waterline advancing over a registered
  hull while its refracted image bends in the surface window. The
  elapsed-time tours keep their actual frame gaps. WP16.8 passed.
  [Depth and crossing evidence](../../../.orchestrate/evidence/WATERS/WP16/finish/waterline/README.md).
- The raised float, broader crown and finer-grid looks still leave
  separated marks on the hull and float. The finer grid was reverted.
  The 10 m translations confirm the window fade and the pattern's
  anchoring in both bodies. WP16.6 remains open after these looks.
- Metal shows the retained shaft and glow cues. Bounding the signed
  correction by the visible path's direct Sun removed the purple spot
  near the keel. The visual shadow beside lit water remains unproved
  in WP16.7. The latest Chrome tours completed with zero capture
  omissions. WP16.11 still takes the open receiver and keel lists.
- The eight configured target checks passed on the rendering candidate.
  The cross-target script passed. A configured repository run timed
  out the wet-shore test at its 10 s limit. The scoped retry passed its
  assertions in 10.45 s under load.
  [Inspections and checks](../../../.orchestrate/evidence/WATERS/WP16/finish/README.md).

## WP16 revised receiver and keel inspection

- 2026-11-27 Independent Metal inspection against the revised WP16.6
  found moving light on the hull and float in both winds and at both
  Sun angles. The beach shows joined lines. Lake and sea bed light
  moves as softer patches, with the joined lines still unclear,
  especially at low Sun. Closer bed views did not settle question 1.
  [Nine-question inspection](../../../.orchestrate/evidence/WATERS/WP16/resume/receivers/README.md).
- Matched Metal captures with and without the hull's shadow draw show
  that the caster attenuates the near-Sun glow. In the ordinary keel
  captures the most readable boundaries are the hull and the moving
  surface. The fresh opinion did not find the adjacent dark and lit
  water WP16.7 asks for. The temporary capture and diagnostic changes
  were removed.
  [Keel comparison](../../../.orchestrate/evidence/WATERS/WP16/resume/keel/README.md).
- WP16.8 retains its Metal pass. The eight executable WP16 target
  checks passed again. WP16.11 still depends on the open visual cues.
  [Target checks](../../../.orchestrate/evidence/WATERS/WP16/resume/target-checks.json).

## WP16 bed and keel follow-up

- 2026-11-27 The three Metal bed looks against the revised question covered
  the ordinary build, the finest caustic grid at every rung and a window
  aimed toward the refracted exit. The independent inspection could not
  trace joined bright lines in the lake or sea. Both trials were reverted.
- The moored craft's keel reaches 1.37 m below mean water. Ordinary Metal
  captures at that depth still show the silhouette and shifting surface
  as the clearest boundaries. The matched caster comparison establishes
  glow attenuation, while the adjacent water contrast remains unproved.
- WP16.6, WP16.7 and WP16.11 remain open. The prior target checks and Metal
  depth inspection retain their passes. The work package remains unmerged.
  [Frame comparisons and receipts](../../../.orchestrate/evidence/WATERS/WP16/continuation/README.md)
  · [Handoff](../../../.orchestrate/evidence/WATERS/WP16-handoff.md).


## WP16 revised inspection proofs

- 2026-11-28 The approved WP16.6 and WP16.7 lists pass on Metal. The
  shallow beds show fine moving lines, the retained deep beds show wider
  and softer moving light, and the retained shaft stations and controls
  meet the revised list. [Metal inspection](../../../.orchestrate/evidence/WATERS/WP16/revised/metal.md).
- Hardware Chrome noon captures cover the remaining receiver and shaft
  views, the translating window, and the depth and lens crossings. The
  native-pixel comparisons match the portable Metal cues across differing wave
  phases. The eight configured target checks passed.
  [Chrome inspection](../../../.orchestrate/evidence/WATERS/WP16/revised/chrome.md)
  · [Target checks](../../../.orchestrate/evidence/WATERS/WP16/revised/target-checks.json).

## WP16 review repair

- 2026-11-28 The receiver and the signed march take water ownership from
  the same world-space columns. The moving irradiance window fades the
  caustic factor to unity while the Sun visibility tap stays at the
  refracted exit. The floating mesh uses the same visibility tap. The
  Metal and Chrome probes each check the centre, fade and exterior.
- The pond's light ridges were barely visible with the original focus
  filter. Increasing the pond wave gains did little. A silt floor made
  the cells easier to see, and keeping finer grids and narrower blur
  through the shallow rungs made their outlines legible. The deeper
  filter still broadens the light. The independent readings differed on
  two low-Sun pond stills. The second reader found the connecting arcs
  and their movement in the 15° trade sequence.
- The cost fixture now checks the beach camera's downward ray. The Metal
  record compares repeated on/off batches to newly measured views from
  the WP15 revision and keeps the named pass timings and investigations
  beside their tripwires.
  [Evidence and reproduction](../../../.orchestrate/evidence/WATERS/WP16/review-repair/index.md).

## WP16 beach shadows and dry lens

- 2026-11-28 Refracted visibility compares each shadow texel at its
  water-plane depth. The diagonal bands on the distant beach bed are
  gone in the Metal calm, breeze and trade captures. The moving shallow
  ridges and the hull's bed shadow remain visible.
- The shaft pass reads the submitted lens cut. A wholly dry raster cut
  skips the per-texel classification and all march steps. The Chrome
  check reads zero signed radiance on the dry side and signed radiance on
  the wet side of the split. The floating box still aligns the bed and
  water shadows on both devices.
- Matched 1440p Metal cost arms retain the named timings and tripwire
  investigations. Both dry beach batches put the shaft-pass median
  below 1 ms under shared load.
  [Proof and reproduction](../../../.orchestrate/evidence/WATERS/WP16/shore-review/README.md).
- The workspace gate times the three refracted-shadow stations
  separately. Their station samples and centre-alignment assertions
  pass within the existing limit.
  [Metal station checks](../../../.orchestrate/evidence/WATERS/WP16/shore-review/metal-shadow-final.log).

## WP16 shadow cascade and waterfall integration

- 2026-11-28 The shared refracted comparison uses the new Sun cascade
  selection and blend. The shafts sample the gather after the waterfall
  draw when the sheet is present.
- The Metal and Chrome shore retakes keep the far beach free of diagonal
  bands. The caster stations and Chrome dry, split and submerged shaft
  controls pass. A targeted Metal frame exercised both effects together.
  [Integration evidence](../../../.orchestrate/evidence/WATERS/WP16/integration/README.md).
- The workspace gate now times mixed-field surface resize and device
  publication separately. The publication case still resizes the live
  hosts, confirms that slots are hidden, and compares the replaced hosts
  with fresh Direct. Both Metal cases pass the existing time limit.
  [Workspace fixture proof](../../../.orchestrate/evidence/WATERS/WP16/integration/visibility-buckets-final.log).

## WP16 cooked foam with underwater shafts

- 2026-11-28 The group built when a cooked foam pattern becomes
  resident now binds the same shaft image as the fallback group.
  The Metal regression submits with the fallback and the offered
  texture and checks both validation scopes. The reviewed code rejected the resident group with 14 entries for 15 bindings.
  The repair passes both scopes and records one residency invalidation.
  The existing lease-edit and device-replacement test also passes.
  The replay remains with the target evidence because its Metal startup can exceed the fast tier’s ten-second limit.
  [Metal regression and target receipts](../../../.orchestrate/evidence/WATERS/WP16/foam-residency/metal-checks.md).
- The eight configured target checks pass. New 1440p Metal and Chrome
  frames retain the shallow net, the wider lake highlights, the hull's
  shadow and the near-lens glow.
  [Target results and inspection](../../../.orchestrate/evidence/WATERS/WP16/foam-residency/index.md).

## WP26 underwater light study

- 2026-11-28 The Metal study at the WP16 baseline isolated the sea's surface composition
  and the lake's shaft march at the two shallow stations. The receiver readouts show
  broken highlights in the stored field and restricted offshore coverage at low Sun.
  [Pre-change study](../../../.orchestrate/evidence/WATERS/WP26/study.md).
- The first Metal look widened offshore coverage with a Sun-aligned aperture. The second
  improved the lake's shallow beams with a denser march. Both left streaks on the hull and
  patches on the float. The third drew separated contours on the hull and isolated loops on
  the float. The water beside the keel still graded into the lit water.
- The automated Metal and Chrome checks passed on the third experiment. Its paired cost
  record measured a larger shaft pass under shared load. The three Metal looks reached the
  design's stop for WP26.7, which sends the receiver-net remedy back to the planner.
  [Handoff and captured comparisons](../../../.orchestrate/evidence/WATERS/WP26-handoff.md).

- 2026-11-28 The lead stopped receiver looks. The follow-up compares the same hull and float points
  at two finer field resolutions. WP27 takes joined lines on those objects and the deeper beds after
  the planned close. WP26 keeps the shallow net and moving receiver light, and has one attempt at
  shallow beams and water shadow using WP16's shaft sample budget. Look 3's shaft pass cost about
  twice WP16's at the two shared-load stations. Its machine checks belong to that build.
  [Decision and sources](DESIGN.md#light-under-water-that-wp16-left-wp26).

- 2026-11-28 Design review, finding 1. WP26 clips the shaft march against the existing mean
  level plane and opaque gather before the surface draw. WP26.2 and its Chrome counterpart
  judge beam motion under passing crests and troughs at the 1 m sea station. Took the control
  suggestion so the ordinary game and cost run both use 64 steps and extent divisor 4.
- 2026-11-28 Design review, finding 2. WP26.5 rejects the candidate and restores WP16 when the
  matched 67% timings attribute a sustained increase incompatible with 120 Hz to the remedy.
  The 1440p tripwires still require investigation. A slow baseline alone cannot decide attribution.
- 2026-11-28 Design review, finding 3. A WP27 promotion recommendation requires the reviewer
  to trace both prototype consumers through the fine rungs and their transition to the ordinary
  field. A parked spike closes on the evidence for stopping.

- 2026-11-29 The lead closed visual iteration in WP26 after the fourth underwater-light look.
  The 64-interval candidate lost beam separation in the low-Sun sea and the keel shadow remained
  unresolved in the lake. WP26 resumes on the restored renderer at `4a94a3cdd370` with the four
  accepted studies, WP16 controls and support tooling. WP27 takes the three cues as one bounded
  diagnosis after WP11 and can close on negative or inconclusive evidence.
  [Builder handoff](../../../.orchestrate/evidence/WATERS/WP26-handoff.md) · [Spike decision](DESIGN.md#underwater-light-spike-wp27).
- 2026-11-28 The 2× and 4× Metal replays keep separate streaks on the hull at
  both stations. The sunk float has resolution-sensitive joins, but its finer
  fields disagree on closed cells. [Receiver diagnostic](../../../.orchestrate/evidence/WATERS/WP26/receiver-resolution/README.md).
- The approved volume attempt separates the shallow bands in fixed frames. In
  motion the low-Sun sea bands lose separation in both winds, and neither lake
  keel view shows a readable water-to-water shadow. The paired 67% results did
  not attribute a sustained cost increase to the remedy. WP16's renderer was
  restored under the design's stop. [Motion and cost receipts](../../../.orchestrate/evidence/WATERS/WP26/volume-candidate/README.md).

### WP26 restored renderer verification

- 2026-11-29 Replayed WP16’s 3 m noon sea checkpoint through the fixed route and
  confirmed the camera, engine time and separated shafts on Metal. The reviewed
  WP16 receiver and portable Chrome submissions supply the remaining visual controls.
  [Metal inspection](../../../.orchestrate/evidence/WATERS/WP26/restored/metal-visuals.md)
- All 11 configured Metal tests passed. The Metal and hardware Chrome probes read
  the active shaft rectangle at divisors 2 and 4 and kept the shadow tolerance and
  dry, wet and split controls.
  [Metal results](../../../.orchestrate/evidence/WATERS/WP26/restored/metal-machine.md) ·
  [Chrome results](../../../.orchestrate/evidence/WATERS/WP26/restored/chrome-visuals.md)
- The paired 1440p cost check passed at the restored lake and sea stations. Its
  shaft totals stayed below the 25% tripwire, and the record accounts for each
  frame over 8.33 ms under shared load.
  [Cost record and limits](../../../.orchestrate/evidence/WATERS/WP26/restored/cost.md)
- The merged Chrome check stalled at the dry beach as the Mac display went to
  sleep. The check now prevents idle sleep during Chrome's fixture run and
  records the pending route, frame and page diagnostics on failure.
  [Timeout and hardware reruns](../../../.orchestrate/evidence/WATERS/WP26/restored/chrome-visuals.md)

### WP20 pitching crest finish

- 2026-11-29 The unmerged `b8e28e789768` handoff reached the whole-beach stop on Metal and Chrome.
  One candidate follows the shipped cross-section and impact-to-wash techniques. It resolves the fold
  on the visible crest strip and deposits that crest’s swept footprint into the existing foam stocks.
  Its first failed whole look parks WP20. Passing both targets admits the unloaded 67% comparison.
  [Decision and sources](DESIGN.md#breaking-surf-seen-from-the-beach-wp20) ·
  [Section and mesh trials](../../../.orchestrate/evidence/WATERS/WP20/connected-front/strip-feasibility/README.md).

- 2026-11-29 Recorded the starting crest cues from same-state Metal and Chrome
  submissions. The bend patch traced a folded strip through the foam cover.
  Foam cover produced the close lip tabs, strands and bands and the square
  caps at the handoff.
- Carried foam around the resolved fold and tapered the distant cover along the
  modeled front. The original fixed bend and gale witnesses cleared. The
  five held Metal depth readbacks are byte-identical to the starting build,
  and the surf-frame contract test passed.
- The longer gale handoff still shows a square foam cap around 13.16 seconds
  on Metal and Chrome. The third look reached WP20's stop. WP20.2 and
  WP20.3 remain open, and the candidate checkpoint is local.
  [Matched failure](../../../.orchestrate/evidence/WATERS/WP20/look-three/gale-square-cap-metal-chrome.png) ·
  [Builder handoff](../../../.orchestrate/evidence/WATERS/WP20-handoff.md).

- On resumption, held Metal and same-submission Chrome replays isolated the
  gale shoulder to the broad distant foam profile. The narrow profile follows
  the crest and fades as its ends run into the swell. The patch keeps the
  crest's pitch, peel and connected bore.
- All five fixed views and realtime takes passed on portable Metal and
  hardware Chrome. The Metal surf-frame check passed. All five held Metal
  depth arrays match the starting build, and the late gale depth matches its
  diagnostic submission on both targets.
  [Repaired captures](../../../.orchestrate/evidence/WATERS/WP20/look-seven/README.md) ·
  [Paired cost](../../../.orchestrate/evidence/WATERS/WP20/look-seven/cost.md).

- 2026-11-29 The first review found hairline breaking fronts at the handoff
  in both winds and on both targets. The new foam profile spreads over the
  falling face and trails the lip in broken whitewater. Both layers narrow
  and fade as the front loses continuation.
- In all five views on portable Metal and hardware Chrome, the original cues
  stayed clear. The handoff shows a visible breaking face with a connected
  bore and tapered ends in both winds. The Metal frame contract passed and
  the six held depths match the prior run byte for byte.
  [Matched target proof](../../../.orchestrate/evidence/WATERS/WP20/review-repair-1/README.md).

- 2026-11-29 WP20 replanned after the third width repair moved the gale shoulder from 13.16255 s to
  3.263 s. The lead rejected the whole beach on both targets. WP20 now resolves a connected, peeling
  wavefront and carries its foam through the swash. The close lip and the diagnoses at `57a7594c9`
  provide regression controls. Every visual review starts with the beach in motion. The 67% cost
  comparison requires an unloaded M3 Max. [Design and shipped references](DESIGN.md#breaking-surf-seen-from-the-beach-wp20) ·
  [Builder handoff](../../../.orchestrate/evidence/WATERS/WP20-handoff.md).

- 2026-11-29 WP20 design review, Must Fix 1. Wet film moves seaward more slowly than the retreating edge.
  WP20.2 and WP20.3 follow one patch against a fixed beach point to distinguish its return from the lace
  that stays on exposed sand and fades.
- 2026-11-29 WP20 design review, Must Fix 2. Newly covered cells in either foam window inherit the
  bed-aligned stock at the matching tick endpoint. WP20.1 traces one spent breaker's patch from offshore
  through a cut to the fine window's centre and into the next tick, between arrivals.

- 2026-11-29 Parked WP20 at the first whole-beach rejection on portable Metal at 1×. The lead agreed
  that the gale handoff showed isolated folded white sheets along the shore, speckled shallows and
  no visible wash from impact through run-up and return. The unmerged `build/waters` checkpoint
  `4643da8d1450` retains the candidate and its findings for a later revisit. WP27 follows WP26
  directly and starts from its sealed underwater-light studies. The tested renderer was `4907a7425f26`.
  WP20.4 passed locally. WP20.1–3 and WP20.5 remained open when the stop ended the attempt before Chrome
  review and the unloaded 67% comparison. [Decision evidence](../../../.orchestrate/evidence/WATERS/WP20/bounded-strip/README.md). [WP20 handoff and captures](../../../.orchestrate/evidence/WATERS/WP20-handoff.md).

- 2026-11-29 WP28 precedes WP27. SEA handed the sea crates and their conformance tests to WATERS after SEA WP2. The workspace-tests retry at `17eb0a5b0165` exhausted its serial limit on the full native early-time sweep. WP28 adds that case to the release binary already registered by WP17.
  The original full-grid case passed once in 6.004 s, then timed out at 10.009 s in parallel and 30.020 s
  on the serial retry. The planner ran the exact case on Metal in release with overflow checks. Its full comparison passed in 5.25 s.

- 2026-11-29 WP28 moved the native early-time sea comparison into the existing release long-test entry.
  The exact ignored case passed on the M3 Max with a required Metal GPU and overflow checks. Source comparison
  verified the same independent queries, full long-wave cache and spectral cascade coverage and bounds.
  [WP28.1 proof](../../../.orchestrate/evidence/WATERS/WP28/WP28.1.md).
- 2026-11-29 WP27 closes on the underwater light diagnosis. Registered Metal readouts show open
  hull streaks at both finer resolutions, mixed recovery on the float and missing offshore bed
  exits. Low-Sun shaft and keel comparisons leave no single portable mechanism to take through
  the field and shaft budgets. The spike ends before a prototype. Submitted Chrome frames cover
  the stated browser views. [Diagnosis and target receipts](../../../.orchestrate/evidence/WATERS/WP27/diagnosis.md).
- 2026-11-30 WP10.10 places wind-cascade force admission on the prepared water profile. The default
  admits every band. The example's 0.30 m cutoff leaves the finest band to the display, so its cadence
  can change without a second evaluation for body queries.

- 2026-11-30 The WP10 builder recorded passes for WP10.10–12 at the unmerged checkpoint
  `af96a5af41e5` on `build/waters-wp28`. The plan assigns the tick-committed forcing transition to
  the sea field in `thrum-sea`. [Builder handoff](../../../.orchestrate/evidence/WATERS/WP10-handoff.md).

- 2026-11-30 WP10 design review, finding 1. Replay follows the physical publications admitted at live ticks.
  WP10.15 checks a drag that admits or coalesces its middle edit and compares the sheltered float's CPU
  fallback at the same use ticks under reversed preparation delays.
- 2026-11-30 WP10 design review, finding 2. The example's `wind.preset` selects the route's authored
  target for startup, clicks and parameter files. WP10.1–2 check the three short-mode powers and lake band
  gain that distinguish Trade from Strong on the high-lake dive with the craft, on Mac and Chrome.
- 2026-11-30 WP10.3 reached its third look with rounded gale crests, sparse whitecaps and a submerged
  twilight 1 m eye. From the builder's checkpoint `796ea49acafe`, WP10 now shapes resolved wind crests
  in the draw, feeds their compression into transported foam and crest spray, and measures the low eye
  from the drawn surface. The revised look has the same independent judgement and a three-look stop.
  [Builder's matrix](../../../.orchestrate/evidence/WATERS/WP10/live-sea-matrix/review.md) ·
  [Design](DESIGN.md#gale-crests-and-whitewater-wp10).
- 2026-11-30 WP10 design review, Must Fix 1. WP10.3 on portable Metal and WP10.8 on Chrome now use
  the same live wind turn from 0° to 90° with a fixed camera and swell. Once the wind settles, the
  inspection follows fresh spray from new breaks and the streaks their foam leaves along the new heading.

- 2026-11-30 The three ten-minute CPU fleet cases timed out together on the loaded Mac. WP29 schedules these whole runs beside the existing long Metal gale and preserves the fast controls.
  The tier move at `4538c06b0` covered the actual Metal gale in this binary. The three analytic runs
  still execute by default.
  All three passed together in 8.91 s in the overflow-checked release build during planning. The
  ignored-only selection currently runs zero of them.

- 2026-11-30 After the third planner round reached its three-look stop, the lead moved the exposed Gale
  portion of WP10.3 and WP10.8 to WP30, after WP14. WP10 resumes at `c31e686e4094` with its four
  non-Gale preset views and remaining temporal inspections. The lead saw real swell with whitecaps,
  flat-topped crowns, tiled cyan-white foam in rectangular patches and crumpled-foil near normals.
  WP30 starts with shipped-renderer research and an isolated prototype. [Lead's frame](../../../.orchestrate/evidence/WATERS/WP10/gale-look-3/metal/noon-10m.png) ·
  [Builder handoff](../../../.orchestrate/evidence/WATERS/WP10-handoff.md) · [WP30 design](DESIGN.md#gale-crests-and-whitewater-wp30).
- 2026-11-30 WP30 design review, Must Fix 1. WP30.3 and WP30.4 compare the settled live Trade-to-Gale
  selection with startup Gale at noon from 10 m on both hosts. The wind turn continues from live Gale.
- 2026-11-30 WP30 design review, Must Fix 2. Both target inspections now repeat the low-Sun Gale pan
  on the integrated treatment under portable TAAU, judging distant shimmer and glitter smear on consecutive
  submitted frames with valid water history.
- 2026-11-30 WP30 design review, Must Fix 3. WP30.5 compares the full body-query answers at radii 0 and
  0.2 m with the retained checkpoint at the same wet point and use tick while the integrated Gale draws.
- 2026-11-30 WP30 design review, Must Fix 4. WP30.6 repeats the capture-off 1440p sea and lake cost
  pairs, compares them with the accepted WP10.11 run and requires an investigation for each tripped wire.

- 2026-11-30 WP29 moved the complete rest, 5 m/s and 15 m/s CPU fleet cases to the existing
  release long-tier target. All three passed with overflow checks on the M3 Max. The default
  selection passed hydrostatic settling and the running Metal fleet and reported all four
  long cases as ignored. [Verification](../../../.orchestrate/evidence/WATERS/WP29/verification.md)
- 2026-11-30 WP10 resumes from `20fcb60203e8`. The lake retake skipped source ticks in 90 of 91
  submission intervals. WP10 supersedes WP2.4's cadence reset with submitted-sample correspondence,
  retains cut and profile resets, and rejects changed-medium pixels at the lens. WP10.11 compares
  surface, lens and shared caustic work against the 120 Hz whole-frame interval.
  [History decision](DESIGN.md#the-surface-and-the-frame-contract) · [Cost comparison](DESIGN.md#wp10-surface-lens-and-caustic-cost-at-1440p)
- 2026-11-30 WP10 design review, Must Fix 1. WATERS writes lens crossings to the reactive attachment
  on Metal and Chrome even on the first wholly dry submission. WP10.14 checks the exposed hull colour,
  depth and motion, full rejection at the newly dry pixel and continuing history at its dry neighbour.
- 2026-11-30 WP10's paired cost check passed on portable Metal. The sea and lake records repeat the
  2560×1440 gale views with the craft in each arm. The sea's completion brackets survived a timestamp
  refusal. The lake retained timestamps and named pass timings. Both retain the previous record and
  tripwire investigations. [WP10.11 cost](../../../.orchestrate/evidence/WATERS/WP10/gale-cost-c93e6f9666c4.json).
- The worktree adds five startup winds to the shared routes, lake stage views, a 1–40 m sea vista and
  live budgets for screen-space optics. Metal exercised the optics, caustics and shaft controls at both
  ends of their ranges with the same pipelines. WP10.10 also requires mirror-view count and extent,
  whose runtime consumer belongs to WP14. The full WP10 checks and visual review remain open.
  [WP10 handoff](../../../.orchestrate/evidence/WATERS/WP10-handoff.md).

## WP10 controls, quality and target proof

- 2026-11-30 Solar time moves the Sun through a complete day in the same typed controls on both hosts.
  The breeze sea submitted four 1440p solar checkpoints on portable Metal and Chrome WebGPU. Chrome also
  accepted both lake and tide endpoints at the bank, source and mouth. Live wind and swell remain open.
  [Metal solar](../../../.orchestrate/evidence/WATERS/WP10/solar-metal/fixed.json) ·
  [Chrome solar](../../../.orchestrate/evidence/WATERS/WP10/solar-chrome/run.json) ·
  [Chrome stage endpoints](../../../.orchestrate/evidence/WATERS/WP10/stage-chrome/run.json).
- 2026-11-30 Portable Metal verified the runtime gather, long-wave cache and foam controls.
  WP10.10 still needed a force-wavelength cutoff and a decision on which cascade product the query reads.
  [Checkpoint and Metal proofs](../../../.orchestrate/evidence/WATERS/WP10/field-cache-checkpoint.md)
- 2026-11-30 WP10.11 passed again on the changed renderer. The sea had Metal timestamp faults and reports
  completion brackets separately. The lake retained its timestamps. The record includes the same-view
  prior and the tripwire investigations.
  [Paired gale cost](../../../.orchestrate/evidence/WATERS/WP10/gale-cost-2c33871a5f0d.json).
- 2026-11-30 The full-resolution TAAU pan retained 148 submissions with no capture omissions. The host's
  transform history chained across the sequence. Seventy-five adjacent submissions still crossed more
  than one world tick, where the water invalidates its own history. The underwater shaft retake retained
  38 submissions, with 32 such intervals. Both are diagnostic takes.
  [Gale pan](../../../.orchestrate/evidence/WATERS/WP10/taau-pan-retake/realtime.json) ·
  [Sea shafts](../../../.orchestrate/evidence/WATERS/WP10/taau-shafts-dense/realtime.json).
- 2026-11-30 A 67% internal render retake kept the 1440p output and brought median submission spacing
  from 30.16 ms to 11.91 ms in those runs. Ninety adjacent submissions still crossed more than one
  tick, and the take hit its submission cap at 3.46 seconds of the four-second pan.
  [Reduced render take](../../../.orchestrate/evidence/WATERS/WP10/taau-pan-scaled/realtime.json).

- 2026-11-30 WP10.10 passed on portable Metal. The profile fixes force-band admission while
  the display can hold the finest band and the long field cache independently. Query answers at
  zero and positive radius matched at the same use tick, including the default with all bands
  admitted. The mesh density control changes the outer rings using prepared indices.
  [Runtime knob proof](../../../.orchestrate/evidence/WATERS/WP10/runtime-knobs.md).
- 2026-11-30 WP10.11 repeated the sea and lake cost check at 2560×1440 with the same comparison
  views and recorded each tripwire investigation.
  [Paired gale cost](../../../.orchestrate/evidence/WATERS/WP10/gale-cost-3a40ea2ed8a6.json).
- 2026-11-30 The wave-free profile prepared and submitted the map, body query, interaction waves
  and foam on portable Metal without ambient wave resources or validation errors. Optical paths
  admit the shared gather independently. The 8-bit wave-only and full open-sea comparison passed.
  [Capability check](../../../.orchestrate/evidence/WATERS/WP10/wave-free-validation-retake.log) ·
  [Independent optics paths](../../../.orchestrate/evidence/WATERS/WP10/wave-free-retake-metal.log).
- 2026-11-30 WP10.1, WP10.2 and WP10.6 need a live-forcing interface decision. The
  proposal is to publish one forcing transition and its sheltered gains at a committed
  world tick. The surface, query, fallback, foam and optics would share that version.
  SEA would blend resident endpoint powers at evaluation time. The Chrome host would
  prepare an edited target off its frame callback. This needs the planner to place the
  shared owner and accepted batch boundary. [Current handoff](../../../.orchestrate/evidence/WATERS/WP10-handoff.md).

- 2026-11-30 WP10 now carries accepted typed scene snapshots before fixed updates. The exposed sea commits
  prepared wind at a fixed tick and samples the published powers on Metal. A retarget updates the Fourier-power
  buffer alone after the first frame. The channel applies paired stage edits before advancing its float.
  [Metal controls witness](../../../.orchestrate/evidence/WATERS/WP10/open-sea-live-metal.log).
  The high-lake live path, tick-query and fallback replay, and overlay and motion qualifications remain open.

- 2026-11-30 WP10.6 passed on portable Metal at 1440p. The 30-second wind sweep submitted 788 frames
  with zero omissions. Small whitecaps developed as the wind passed a fresh breeze, and the largest
  edits carried the existing crests and foam. An independent visual reader agreed with the inspection.
  [Sweep review and receipt](../../../.orchestrate/evidence/WATERS/WP10/open-sea-wind-sweep/review.md).
- 2026-11-30 Hardware Chrome submitted every open-sea preset, a multi-key file and a custom wind
  through the browser worker. This check covers the exposed sea. WP10.1 and WP10.2 still require
  the high-lake craft route and field overlay. [Chrome witness](../../../.orchestrate/evidence/WATERS/WP10/open-sea-chrome-controls/run.json).

- 2026-11-30 WP10.3, third look at the gale crest cue. Warmed portable Metal submitted 45 fixed views.
  The first sea matrix and corrected low-eye retake showed rounded gale crests. With transported foam
  warmed, the new gale has whitecaps and some steep faces, but the breaking lips and progression remain
  weak at the required heights and light. The nominal twilight 1 m camera also fell below the local
  crest. A fresh independent reader agreed. The design's visual stop applies.
  [Three looks and native receipts](../../../.orchestrate/evidence/WATERS/WP10/live-sea-matrix/review.md).
- 2026-11-30 The shared high-lake authoring test confirms identical Trade and Strong physical values and
  phase identities, the three strengthened Trade mode powers, and Strong's ordinary powers. Live map
  energies and the high-lake control publication remain open. [Startup test](../../../.orchestrate/evidence/WATERS/WP10/high-lake-authored-powers.log).
- 2026-11-30 WP10.1 and WP10.2 now share route-aware wind target preparation with high-lake startup.
  The model tests confirm named Trade and Strong at the same control values, fixed wave identities across
  the wind range, and the authored startup powers and shelter gains. Portable Metal and hardware Chrome
  still submit all five exposed-sea presets. The live high-lake publication, per-tick consumers and overlay
  remain open. WP10.3 is at the three-look stop recorded above.
  [Model tests](../../../.orchestrate/evidence/WATERS/WP10/route-target-unit-final.log) ·
  [Metal controls](../../../.orchestrate/evidence/WATERS/WP10/route-target-metal-portable.log) ·
  [Chrome controls](../../../.orchestrate/evidence/WATERS/WP10/route-target-chrome.json).
- 2026-11-30 The workspace gate exposed two shoreline proofs whose body queries excluded the finest band
  while their foam read it. The shoreline probes now use all bands and both proofs pass on Metal.
  The river opt-out proof still compares the original passes and resource sizes and separately verifies
  the reduced outer-ring index range added by the density knob.
  [Shoreline proof](../../../.orchestrate/evidence/WATERS/WP10/shore-foam-regression-final.log) ·
  [Flow opt-out proof](../../../.orchestrate/evidence/WATERS/WP10/flow-opt-out-regression.log).
- 2026-11-30 Serial gate retries exposed the same missing finest band across the river's
  four trade-depth gauge proofs. The 0.30 m cutoff now belongs to the wind inspection
  profiles. Shared callers retain full force support. Six trade-depth and three shoreline
  tests passed on Metal after that change. The earlier workspace gate still ends in failure.
  [River rerun](../../../.orchestrate/evidence/WATERS/WP10/river-band-regression.log) ·
  [Shoreline rerun](../../../.orchestrate/evidence/WATERS/WP10/shore-profile-regression.log) ·
  [Earlier workspace gate](../../../.orchestrate/evidence/WATERS/WP10/dev-check-fc12bc9f9.log).
- 2026-11-30 WP10.3 resumed under the revised gale design. The fixed twilight Gale retake reads
  submitted water depth and reshoots at the same presentation time with the eye one metre above
  the local sheet. Metal and hardware Chrome show the corrected above-water view at about
  20.78333 seconds. The crests still read as rounded. The portable Metal noon section records the
  visible triangles before reconstruction and supplies the baseline for crest shaping.
  [Revised gale baseline](../../../.orchestrate/evidence/WATERS/WP10/gale-surface-relative/review.md).

- 2026-11-30 WP10.15 passed on portable Metal at `da5262ac4`. The recorded
  high-lake drag admits A, B, C with quick preparation and A, C when the first
  job is held. Replays reproduce the admitted targets, stages and ticks, and the
  counted fallback agrees bit for bit at the sheltered craft station.
  [Replay and query evidence](../../../.orchestrate/evidence/WATERS/WP10/high-lake-replay.md).
- 2026-11-30 High-lake Trade and Strong now share startup, worker preparation
  and fixed-tick publication on Mac and Chrome. The surface, optics, camera
  and meter read the prepared field at presentation time. Hardware Chrome
  checked both startup cases, named clicks and files on the cooked route.
  [Chrome endpoint evidence](../../../.orchestrate/evidence/WATERS/WP10/high-lake-live-chrome-retake.json).
- 2026-11-30 The continuous-field comparison for the original noon Gale
  checkpoint reaches 2.54 m at the crest, matching the drawn height. The
  resolved wind cascades contribute up to 0.48 m over the section. WP10.3
  still needs the revised crest, whitewater and spray treatment.
  [Drawn and sampled section](../../../.orchestrate/evidence/WATERS/WP10/gale-surface-relative/continuous-section.json).

- 2026-11-30 WP10.1 and WP10.2 passed on portable Metal and hardware Chrome.
  Startup, typed preset edits and files submitted the authored high-lake
  endpoints at the same five control values. The display overlay draws after
  reconstruction. Held height toggles restored the same pixels on both hosts.
  The full field and route inspection in WP10.9 remains open.
  [Typed controls and overlay receipts](../../../.orchestrate/evidence/WATERS/WP10/live-typed-controls.md).
- 2026-11-30 WP10.3 reached the three-look stop. Portable Metal and hardware
  Chrome both show the 40 m Trade/Gale separation, whitewater outside the
  glitter and a visible turn in detached spray. The dominant crowns remain
  broad and patterned. Ageing foam stays in broad patches through the turn.
  WP10.3 and WP10.8 remain open. The third renderer is the retained work
  package checkpoint, with the second look kept as a foam reference.
  [Three whole-Gale looks](../../../.orchestrate/evidence/WATERS/WP10/gale-whole-look-review.md).
- 2026-11-30 WP10.5 passed on portable Metal. The 40 m Trade and Gale frames
  at noon and low Sun locate the 1, 5 and 20 km bands from submitted depth.
  Whitecap contrast thins toward the clean horizon across the slow pan,
  with no observed repeat or level-of-detail edge. The close Gale cue
  remains open in WP10.3. [Vista proof](../../../.orchestrate/evidence/WATERS/WP10/continuation/vista/review.md).
- 2026-11-30 WP10.4 passed the portable Metal lake matrix and stage sweep.
  The Gale correction steepens the short resolved basin field. At the same
  low Sun presentation the steepest sampled face near the 2 m eye rose from
  0.187 to 0.311 m/m. Calm and Breeze retained their mirror and ruffles.
  The shore and both channel joins remained continuous through the stage cycle.
  [Lake proof](../../../.orchestrate/evidence/WATERS/WP10/continuation/lake/local-crown/review.md).
- 2026-11-30 WP10.9 passed the field matrix on portable Metal and hardware
  Chrome. The surf diagnostic shows the prepared breaking index. The scene
  depth clips the field at banks and hulls, and off/on/off restores the
  exact submitted pixels. The warmer craft route shows the four foam stocks
  and the query close-ups show pending posts and reported band support.
  [Overlay proof](../../../.orchestrate/evidence/WATERS/WP10/continuation/overlay-matrix/review.md).
- 2026-11-30 WP10.7 and WP10.14 have portable Metal motion and history receipts
  at a 1280×720 draw inside the 2560×1440 output. The first submitted frame
  resets after the camera cut and the profile replacement. Submission gaps
  still interrupt water history in the moving takes. Both inspections remain
  open. [Motion receipts and cost comparison](../../../.orchestrate/evidence/WATERS/WP10/continuation/metal-temporal/review.md).

- 2026-11-30 WP29 moved the complete rest, 5 m/s and 15 m/s CPU fleet cases to the existing
  release long-tier target. All three passed with overflow checks on the M3 Max. The default
  selection passed hydrostatic settling and the running Metal fleet and reported all four
  long cases as ignored. [Verification](../../../.orchestrate/evidence/WATERS/WP29/verification.md)
- 2026-11-30 The four-preset Metal progression and above-water motion checks passed. Both hosts recovered
  after cuts and profile changes. Skipped source ticks left the underwater motion inspection open on both.
  [Preset matrices and motion receipts](../../../.orchestrate/evidence/WATERS/WP10/resume/preset-motion-checkpoint.md)

- 2026-11-30 The dive's incident meter now evaluates wet height without computing
  unused derivatives. Its focused checks passed. The reserved-GPU portable Metal
  retakes kept global reconstruction through both lake crossings, with only
  one valid water-history image in each lens and submerged take. Hardware
  Chrome's lake crossing likewise retained one valid image. The reduced
  budgets weakened the bed light, and the lens bounds trial still left
  consecutive valid images unavailable.
  [Motion retakes and diagnostics](../../../.orchestrate/evidence/WATERS/WP10/resume-next/review.md).

- 2026-11-30 WP10.8 and WP10.14 passed the portable TAAU motion inspections on hardware Chrome
  and Metal. Submitted displacement spans forward tick gaps and ignores discarded attempts.
  Lake lens rejection preserves the history of opaque pixels that stay dry. The Calm retake
  proves the first wholly dry return beside the hull. The cut and profile change each recover
  on the next compatible submission. [Metal motion and attachment proof](../../../.orchestrate/evidence/WATERS/WP10/current/metal-motion-review.md) ·
  [Chrome motion and chronology](../../../.orchestrate/evidence/WATERS/WP10/current/chrome-motion-review.md)
- 2026-11-30 WP10.11 passed the capture-off comparison. Reusing the caustic rays across rungs
  takes the median Metal span from 36.06 to 18.66 ms at the lake split, 33.95 to 15.12 ms at
  the Breeze bed, and 39.94 to 21.36 ms in the Breeze shaft view. All retained routes exceed
  the 8.33 ms frame budget. The quiet timings price the caustic preparation, lens work, the
  surface draw and the matched water-absent controls. Face bins were removed after the comparison.
  [GPU timings and Gale tripwires](../../../.orchestrate/evidence/WATERS/WP10/current/timing-review.md)

- 2026-11-30 WP10.2 compares the reconstructed colour and both written
  history attachments within each held Chrome submission. The height overlay
  changes only the enabled display input, and disabling it restores exact
  pass-through. The former cross-run comparison could differ by one colour
  step even with the overlay off.
  [Clean-checkout failure and hardware Chrome retake](../../../.orchestrate/evidence/WATERS/WP10/current/controls-clean-fix/review.md)

- 2026-11-30 The Mac and Chrome panels draw wind choices from their shared declarations. AppKit
  menu actions and Chrome pointer clicks submit the same high-lake forcing as startup and files.
  The sea inspection eye follows the local drawn surface below world Y = 0 while atmospheric
  lighting samples sea level. The 16 s and 25 s Strong troughs clear by one metre on both hosts.
  Both portable Metal Gale chase runs at 12 m/s completed at 1 m and 6 m.
  [Controls, clearance and chase receipts](../../../.orchestrate/evidence/WATERS/WP10/review-fixes/deck-metal.md).
- 2026-11-30 The held-split Trade lake arms preserve the other surface work and isolate
  underside lighting and partial lens colour composition. Their matched samples put the
  added cost at 1.61–2.10 ms in the shared surface draw. The full lens frame's median GPU
  span is 21.26 ms at 1440p output, 12.93 ms over the tripwire.
  [Paired Metal timing and Gale baseline](../../../.orchestrate/evidence/WATERS/WP10/review-fixes/lens-cost-metal.md).

- 2026-11-30 The whitewater chase view prepares underwater composition at the
  actual camera. Lens history uses a read-only storage binding so the combined
  wake, foam and lens fit the portable fragment uniform limit. At 1 m and 12 m/s
  in Gale, 140 Metal and 121 Chrome submissions show the crest pass overhead
  and the surface return. Both takes had zero capture omissions.
  [Submitted crossing and target evidence](../../../.orchestrate/evidence/WATERS/WP10/chase-fix/README.md).

- 2026-11-30 The public floating-bodies view now prepares underwater
  composition for the live Side / Chase control. With the eye at 1 m in
  Gale, portable Metal and hardware Chrome show water around the hull and
  buoys as the crest passes overhead. The whitewater chase was retaken on
  both targets. [Submitted crossings and item evidence](../../../.orchestrate/evidence/WATERS/WP10/fleet-crossing/README.md).

- 2026-11-30 Every public floating camera prepares the underwater lens for
  its live optics height. Lowered Overhead crossed a Gale crest on portable
  Metal and hardware Chrome with and without foam. The authored 40 m framing
  returned when the control was restored. The live wake can conservatively
  admit a dry lens, and the capture-off pair records that cost.
  [Crossings, authored views and timing](../../../.orchestrate/evidence/WATERS/WP10/live-views/README.md).

- 2026-11-30 WP10.7 and WP10.8 retook the Trade craft pass with damped course
  feedback, a bounded vertical drag drive and buoyancy-dependent righting.
  The 45 s capture-off runs exercised the ordinary Trade course. Consecutive
  1440p TAAU views retain the deck and wake across forward tick gaps. Both
  targets also retook the Gale pan and lowered lens.
  [Target proofs and reproduction](../../../.orchestrate/evidence/WATERS/WP10/craft-stability/README.md).
- 2026-11-30 WP14. Water selects level planes from coverage in the displayed map, requests secondary views through
  SCENE-VIEWS, and filters their pre-exposed colour and coverage in a water-owned mip chain. The island mirror
  route uses the authored outlet and runs a craft across the lake at 3 m/s. The projection probe passed on Metal
  at 2 m and 10 m. Full-scene preparation exceeded the portable fragment uniform limit on both hosts until the
  filter packed the active secondary records into a single storage buffer.
- 2026-12-01 WP14 target proofs. The Metal and Chrome jittered texel checks pass. The Metal panel agrees with the
  reflected path quadrature at 20 m and 3 km under 16-times-apart storage exposures. The live controls preserve the
  same-tick body answers and pipeline count. The hill traverse switches the second slot from pond to lake once.
  Metal and Chrome captures show the lake during pans and increasing wind. The Metal TAAU cut clears the
  predecessor on its first new frame. The 1440p Metal record compares zero, one and two active views under load.
  [Target proofs and inspection notes](../../../.orchestrate/evidence/WATERS/WP14/README.md).
- 2026-12-01 WP14 rough reflection retake. A narrower 40 m sea view shows the island's broken olive and ochre
  reflection below the shallow rim. The filter keeps premultiplied colour and coverage paired at grazing angles.
  An independent inspection identified the reflection before seeing the matched zero-view control. The Metal and
  Chrome wind retakes recorded zero omissions.
  [Final reflection and wind captures](../../../.orchestrate/evidence/WATERS/WP14/README.md).

- 2026-12-01 WP31 precedes WP14. At 15 m/s, lifting the encounter-rate limit from `a967f29a4`
  changed contact at tick 12,555 from −0.0016 m to +0.3892 m with steering and ballast active.
  [Controlled Metal runs and CPU results](../../../.orchestrate/evidence/WATERS/WP31-diagnosis/contact-at-tick-12555.md)

- 2026-12-01 WP31. The wetted keel follows a falling wave face with more downward drag. The extra response
  fades on steep gradients and the hull's own vertical damping stays active. The full Metal fleet passed all
  36,000 ticks at each of 15, 5 and 0 m/s, and all five CPU cases passed. The 12 m/s Trade craft pass was
  retaken on portable Metal and hardware Chrome.
  [Target proofs and Trade captures](../../../.orchestrate/evidence/WATERS/WP31/README.md).

- 2026-12-01 WP14 review repair. Terrain occlusion now informs the mirror selector, and shallow
  bank pixels recover nearby mirror texels across the grazing footprint. The lake and outlet use
  live wind with a gradual ripple onset. Selecting a different island camera resets TAAU through
  the public scene control. Portable Metal and hardware Chrome item checks passed. Submitted
  target captures cover the dawn shoreline, live Calm to Breeze to Trade, the hill handoff and
  the first two frames after a cut. Paired 1440p Metal timings use eligible lake and offshore
  cameras and a reconstructed screen-space optics reference at each camera.
  [Repair proofs](../../../.orchestrate/evidence/WATERS/WP14/repaired/README.md).

- 2026-12-01 WP14 second review repair. Flat-water bank recovery now stays within one texel of the
  jittered projected ray. The Metal and hardware Chrome checks sample colour through the production
  shader, and the previous search reads the marked off-ray texel on Chrome at both heights. The
  dawn and noon retakes retain bank contact. Under the amended WP14.6, the 67% TAAU crop shows
  1.67 output pixels of residual travel at column 900, with a steady whole view and no craft ghost.
  The first submitted frame after the public camera cut clears water history.
  [Target proofs](../../../.orchestrate/evidence/WATERS/WP14/texel-repair/README.md).

- 2026-12-01 WP14 temporal repair. Still mirrors retain the main view's temporal samples when the eye and
  mirror plane agree with the accepted submission. The reflected footprints of moving hulls invalidate
  history across their current and previous poses. Rounding off subpixel motion noise keeps stationary history
  available at the viewport edge. Portable Metal at 67% kept the tracked ridge below two
  output pixels through the held view, including the review's left slope.
  [Target captures and measurements](../../../.orchestrate/evidence/WATERS/WP14/temporal-repair/README.md).

- 2026-12-01 WP14.6. The 15:12 review found the held skyline steady as a whole at normal size and
  passed the craft crossing, pan registration and first-frame cut reset. The lead removed the crop
  allowance. The existing full-frame sequences at 1x playback supply the proof. WP32 takes the
  right-slope staircase seen late in the crossing at 67% render scale. The two holds measured 3.33
  and 3.23 output pixels of travel. [Review and captures](../../../.orchestrate/evidence/WATERS/WP14-review.md).

- 2026-12-02 WP33 planned ahead of WP30. Main's `workspace-tests` fails now and then on
  `wet_provider_gpu`'s gale case, and its bisect named WP14's `3de63bb2c9d4`. That commit is not the cause:
  the same assertion, pixel and colours failed on 27, 28, 29 and 30 November, before any mirror commit, and
  the yard routes have no mirror. At a held time and camera the gale island's frames differ at random where
  two surface draws overlap, only at the gale's full horizontal displacement. Which product differs is WP33's
  to find. `water-scene::controls field_overlay_restores_the_same_submitted_water_when_disabled` also failed
  in 7 of 112 loaded main runs since 30 November and did not reproduce on a quiet Mac; it is left out of WP33.
  [Planner's probes](../../../.orchestrate/evidence/WATERS/WP33/diagnosis.md).

- 2026-12-02 WP33 after its design review: `PUDDLES` WP7 now depends on WP33, the yard holds compare two
  independently prepared fixtures, and the record locates one operation for each of three named failures.
  The hang-guard suggestion was taken.
  [What changed for each finding](../../../.orchestrate/evidence/WATERS/WP33/design-review-fixes.md) ·
  [review](../../../.orchestrate/evidence/WATERS/design-review.md).

- 2026-12-02 WP33 after its second design review, whose one Must Fix was that WP33.1's question 2 and the
  repair paragraph failed any repair that reuses a value, including a field-cache sample the effective inputs
  determine. Both now rule out only keeping, caching or voting on whichever result an operation still able to
  give two happened to give first; a value the inputs determine may be computed once and reused while they
  hold. The holds, the fixtures and the record are unchanged. Last round, so no review reads this before
  building.
  [What changed](../../../.orchestrate/evidence/WATERS/WP33/design-review-fixes.md#second-review) ·
  [review](../../../.orchestrate/evidence/WATERS/design-review.md).

- 2026-12-02 WP33. The ordinary Metal wind sheet now projects a local water footprint instead of
  taking its filter gradients from neighbouring fragment lanes. The parent reproduces all three failures
  with unchanged depth, and the repaired footprint repeats across independently prepared fixtures.
  On portable Metal the three long holds compare 2,400 exact frames, and the unchanged dry-provider
  Gale case passes. Wave profiles, the surface mesh and history reset are unchanged.
  [Parent and repair proofs](../../../.orchestrate/evidence/WATERS/WP33/README.md).

- 2026-12-02 WP33 integration. The merge gate exposed a one-level pixel change when an unrelated sampled
  river changed which footprint the ordinary chart used. The ordinary draw now uses the same footprint
  in both maps. The refined river draw keeps the raster derivative path because its hit can move off the
  original triangle. The unchanged Metal checks found zero colour differences on the ordinary chart and
  zero basin shoreline coverage changes.
  [Mixed-map proof](../../../.orchestrate/evidence/WATERS/WP33/river-compatibility-final.log).

- 2026-12-02 WP33 overlay integration. The mixed-map change left the overlay variance shader without the
  footprint selection supplied by the other fragment entries. An isolated replay identified its shader
  validation error before the timestamp refusal seen by the merge gate. The overlay now selects the
  footprint for the original raster triangle. The unchanged exact overlay test passed on portable Metal.
  [Isolation and repair proofs](../../../.orchestrate/evidence/WATERS/WP33/README.md#overlay-shader-integration).

- 2026-12-01 WP30 reached its three-look stop on portable Metal. The third scratch treatment
  narrowed the depth section through the retained 10 m noon crest by 13% within 0.25 m of its
  summit. Two fresh readers found a legible face and less patterned cover, with the nearest
  crown still dominated by a broad shoulder. The final take did not establish new foam at the
  lip. The scratch treatments stayed out of the production route.
  [Renderer research](../../../.orchestrate/evidence/WATERS/WP30/research.md) ·
  [Three looks and submitted sections](../../../.orchestrate/evidence/WATERS/WP30/looks.md) ·
  [Handoff](../../../.orchestrate/evidence/WATERS/WP30-handoff.md).

- 2026-12-01 WP30 resumed on the owner's instruction. The isolated portable Metal prototype
  used a crosswind group to release the long shoulder into distinct peaks. In the earlier
  1× take the central blue-grey lip whitened as it rose, and whitewater remained after its
  peak subsided. The resolved and shaded normals retained the same large face. The live
  turn exposed an instantaneous rotation of the aged-foam detail. The integrated correction
  carries streak direction in the stock transport, with stationary breakup detail.
  [Matched prototype and diagnostics](../../../.orchestrate/evidence/WATERS/WP30/resume/prototype-verdict.md).

- 2026-12-01 WP30 portable Metal mailbox and cost items passed on `9e9e7082c`.
  The compact mailbox test kept the four submitted ticks and matched both complete
  answers against a matching-profile replay of `c31e686e4094`. Its filtered Nextest
  run took 7.97 s. The capture-off sea and lake pairs repeat the accepted WP10.11
  route. The sea omitted pass timings, and the lake's pass sum and completion
  bracket disagreed under higher host load. Each crossed wire is recorded.
  [Mailbox proof](../../../.orchestrate/evidence/WATERS/WP30/thin-lip/body.md) ·
  [Paired cost proof](../../../.orchestrate/evidence/WATERS/WP30/thin-lip/cost.md).

- 2026-12-01 WP30 reached the three-look stop on the integrated wind turn. The fixed-camera
  portable Metal and hardware Chrome takes show visible pre-turn spray and thinning whitewater.
  The same break could not be followed from fresh spray detachment into a streak along the new
  heading. A scratch fragment diagnostic recorded strong red spray pixels in 52 of 58 frames before
  the turn and six of 58 in the final 3.1 seconds. It leaves emission and depth survival to isolate.
  WP30.3 and WP30.4 remain open.
  [Target inspection and spray diagnostic](../../../.orchestrate/evidence/WATERS/WP30/thin-lip/wind-turn.md) ·
  [Handoff](../../../.orchestrate/evidence/WATERS/WP30-handoff.md).

- 2026-12-01 WP30 compared the wind quarter-turn with a held 0° wind on portable Metal at 31
  matched presentation ticks. Spray admissions dropped in both arms. In the late window
  the turn reduced the median from 28 to 12.5 cells with visible coverage, and depth
  rejected a smaller share after the turn. The cause of the missing visible detachment
  remains unresolved. WP30.3 and WP30.4 still need the lead's decision on the spray-direction clause.
  [Same-tick diagnostic](../../../.orchestrate/evidence/WATERS/WP30/same-tick/README.md).

- 2026-12-01 WP30 carries airborne spray on its launch wind and drains the aged foam into ribbons.
  The Gale blends foam through the wind edit and refreshes water history after gaps over eight ticks.
  Portable Metal and Chrome show the late rightward spray, thinning streak and recovery from a hitch.
  Both body mailbox answers match the checkpoint. The paired sea and lake record investigates the
  changed cost tripwires.
  [Target proofs and paired measurements](../../../.orchestrate/evidence/WATERS/WP30/parcel/README.md).

- 2026-12-05 Parked WP30 for the racer after the second three-look stop. The foam-hidden crest
  still rounds over near tick 400. Compressing the forward shoulder over the existing lift made
  that dome taller. Removing only the direct Sun almost erased the turn lane near tick 620.
  WP30.3/.4 remain open. The other four items retain their passes. The later spike starts from
  `build/waters-wp33` at `2252dffbd6ff`. [Handoff and ablations](../../../.orchestrate/evidence/WATERS/WP30-handoff.md)

- 2026-12-06 WP32 kept the existing lake mirror on portable Metal at 67% TAAU. The replay of the
  WP14 dawn hold and the current renderer both show a local step on the right slope late in the
  crossing. Widening the mirror filter traded the peak step for a softer craft and bank.
  Bypassing the moving hull's history rejection reduced late edge travel but left traces of older
  hull colour. Bypassing shallow contact recovery did not change the peak step. The held ridge
  reads steady as a whole with a single craft reflection in the retained take.
  [Matched takes, native crops and edge measurements](../../../.orchestrate/evidence/WATERS/WP32/README.md).

- 2026-12-06 WP11 Apple presentation checkpoint. Water selects the native MetalFX
  provider on Apple tile and TAAU on the portable recipe. Both use the same water
  kernels. The Metal governor test stepped 19 effect budgets down and back up and
  returned identical body-query answers. The surface-mesh edit still resets view
  history and remains outside the governor's permitted invalidations.
  [Governor proof and boundary](../../../.orchestrate/evidence/WATERS/WP11/governor-scope.md).
- 2026-12-06 WP11 capture-off cost. At the 1280 × 720 Showcase extent, identical
  submerged casters recovered all timestamp batches on both recipes and both
  arms. The water surface and crest spray are the largest timed water passes.
  Water-absent runs stay inside 8.33 ms on the independent completion bracket.
  No native water-kernel variant or refresh-rate claim is made.
  [Paired measurement and tripwires](../../../.orchestrate/evidence/WATERS/WP11/cost-investigation.md).
- 2026-12-06 WP11 visual and device limits. The Apple and portable low-Sun chase
  sequences show the same angular crest failure. The connected island attempt
  still exposes a hard-edged patch at the mouth, including at the higher tide.
  The finished appearance remains open. The built-in display still needs the
  attended capture-off sitting on both recipes.
  [Finished-Gale inspection](../../../.orchestrate/evidence/WATERS/WP11/finished-gale-review.md).

- 2026-12-06 WP11 moved outer sea mesh density under the governor. A density
  transition invalidates only water motion for the first new submission.
  The scene keeps its history predecessor, then the water resumes its own
  chain. The Apple MetalFX test exercised 21 admitted budgets, including
  active rain, and preserved the complete body-point answers.
  [Governor and water history](../../../.orchestrate/evidence/WATERS/WP11/governor-surface-history.md).

- 2026-12-06 WP11 matched the visible ribbon at the island mouth to the
  uncovered terrain in reverse-Z. A drowned chart borrowed the sea's row
  while its render cache chose the chart's empty shore transform. The
  water now follows the map's join weights for shore phase and contours,
  including the receiver's prior stage. A paired Apple MetalFX depth
  check measured water above the bed at all six former gaps. The whole
  island appearance remains open.
  [Connected island proof](../../../.orchestrate/evidence/WATERS/WP11/connected-island-review.md).

- 2026-12-06 WP11.3 passed. In an Apple MetalFX stress take, all 45 loaded
  frames exceeded the configured frame budget. GPU timings led the governor
  to lower the water by two tiers and restore both after the load lifted.
  The device check verified the water-local mesh reset and complete
  body-query equality.
  [Governor proof](../../../.orchestrate/evidence/WATERS/WP11/governor-surface-history.md).

- 2026-12-06 WP11 separated another stripe from a depth fault. In the 2 m
  upstream view, reverse-Z confirms a covered slope. The gathered terrain
  was nearly level with the water but metres farther along the view ray.
  Bounding the shallow edge fade by that ray distance keeps the surface
  visible and still lets real shallow ground show through. The fixed
  MetalFX pair removes the stripe, and all 33 gather and lens tests passed.
  [Connected island proof](../../../.orchestrate/evidence/WATERS/WP11/connected-island-review.md).

- 2026-12-06 WP11 added the water route's accepted speed to the qualified Mac
  presented-time join without changing clock conversion. Eleven witness tests
  and eleven CLOUDS cadence tests passed. The stable Wasm lint replays the
  contour normalization that blocked the previous merge. The ordinary loop
  divides the same offsets in the same order.
  [WP11 evidence](../../../.orchestrate/evidence/WATERS/WP11/).

- 2026-12-06 WP11 measured the portable release Gale route with capture off on the
  built-in panel. The OS witness joined all 953 marked submissions and counted
  1,450 missing nominal refresh opportunities in 20 seconds. Frame-slot
  pressure is established in the request ledger. The split between GPU
  completion and compositor scheduling remains unmeasured.
  [Portable witness and investigation](../../../.orchestrate/evidence/WATERS/WP11/attended-127af39/portable/diagnosis.md).

- 2026-12-06 WP11 retook the connected island with the authored backshore
  ridge. The 40 m Apple MetalFX view shows the inverted ridge and the outlet.
  At the 2 m sea join, the pale slivers vanish with the water draw, but stay
  when surface foam and crest spray are suppressed. Disabling the planar
  mirror removes a separate dark band and leaves the slivers. The Gale retake
  still shows folded blades and a narrow wake. No Apple cadence was measured.
  [Island controls](../../../.orchestrate/evidence/WATERS/WP11/connected-low-sun-control/production-ridge-review.md)
  · [Gale retake](../../../.orchestrate/evidence/WATERS/WP11/closeout-current-gale.md).


- 2026-12-07 WP11 isolated the pale sea-mouth slivers to shore film on Apple
  MetalFX. Film now follows the opaque bed normal and feathers the bed match.
  The Mac film check retained unchanged ground depth and motion, dry query
  answers and stranded-foam coverage. The separate dark reflection handoff
  remains open. Neither mirror trial was retained.
  [Paired film controls and mirror trials](../../../.orchestrate/evidence/WATERS/WP11/mouth-depth-uphill/README.md).

- 2026-12-07 User: “either move the Gale items out of WP11 or release a bounded part of WP30, keeping the published body-point answers and checked contracts.” WP30 stays parked. WP35 carries the Apple finished-Gale stills and craft sequence when the racer needs them. WP11 retains Gale temporal, cost and cadence proof.
- 2026-12-07 WP34 gets one covered-planar/local reflection trial before WP11.8. The checked merge landed the shore-film checkpoint `d087c281d` as `bcfdec658`. A failed trial returns to planning with the band open. [Merge result](../../../.orchestrate/evidence/WATERS/WP11/resumed-checked-merge.log)
- 2026-12-07 User: “the panel sitting (WP11.6, run through scripts/panel_sitting.py) runs once, on the final merged revision, after the visual changes that alter the assembly.” The lead runs both recipes together after the merged visual inspections.
- 2026-12-07 Design review Must Fix 1. WP34.2 now runs its three required Metal cases with the
  `main-tier` profile’s 120-second hang guard. The shore-film case passed in 13.43 seconds on the
  shared Mac, beyond the default ten-second cutoff. [Shore-film run](../../../.orchestrate/evidence/WATERS/WP11/mouth-depth-uphill/film-contract.log)
- 2026-12-07 WP34 landed the graded-mouth reflection handoff (`4758059a6`), retaining local
  reflected colour across authored chart-to-sea joins while feathering out near zero depth so
  shore film and mouthless sea maps stay unchanged. Verified on Apple M3 Max Metal: the 2 m pan
  and matched stills remove the dark band, the 40 m hill and Trade views hold, and WP34.2 passes.
  [WP34 evidence](../../../.orchestrate/evidence/WATERS/WP34/continuation/README.md)
- 2026-12-07 WP34 review fix (`e0a20a4ea`): gated the mouth local-reflection fill by roughness
  (`1.0 - still`), kept `trace_bodies` and `scene_reflection` available across the `0.10 m`
  departure threshold whenever the fill is active, and bounded the flat sea-receiver side of
  `mouth_reflection_weight` to one join length (`12 m`). Verified on Apple M3 Max Metal across
  Calm (step and bleaching eliminated), Breeze, Strong, Trade (matched stills, 80-frame 1× pan,
  40 m hill, byte-identical WP14.4 Trade island), and WP34.2.
  [WP34 calm-fix evidence](../../../.orchestrate/evidence/WATERS/WP34/continuation/calm-fix/README.md)

- 2026-12-08 WP11 re-verified at `276718d46c7c` (post-WP34) on Apple M3 Max Metal: WP11.1 (`APPLE-PRESENTATION` WP7/WP8 Done), WP11.3 (`governor_gpu` ok in 22.75 s), WP11.4 (`AppleTile / MetalFx` and `Portable / Taau` both resolving `portable-wgsl`), WP11.5 (paired Showcase-extent 1280×720 Gale cost publishing 43/43 timing batches on both recipes), WP11.2 (48 Calm–Strong unmarked stills with 1.0 m clearances and 26 matched 1× realtime movies across WP10.7, WP10.14, WP14.6 with 0 omissions and 1-frame cut/rebuild resets), WP11.8 (whole connected island at low Sun from 40 m hill and 2 m joins, 4 stills + 4 pans with 0 omissions, no pale bank slivers or dark transverse mouth band), WP11.9 (`docs/sdk/water.md` audited and `./dev check-docs` passing), and WP11.10 (`docs/design/maturity.json` and `docs/provenance/WATERS.md` updated). WP11.6 (attended capture-off built-in-panel sitting running both recipes together via `scripts/panel_sitting.py`) remains open for the lead on this merged revision.
  [WP11 head-276718d46 evidence](../../../.orchestrate/evidence/WATERS/WP11/head-276718d46/)

- 2026-12-12 User, as the lead's task gives it: "we want GTA VI-quality water." "(1) Keep the 120 Hz target, but be realistic: full effects may not reach it on this Mac, so water gets quality settings. 30 fps is the floor, even if it may not be reachable here yet; see how far we can get. Never delete meaningful quality because it is expensive: keep it as a setting that more powerful machines can enable. (2) Spray, splashes and other particles: decide where they fit in the engine, in Waters or elsewhere. (3) Ray-traced reflections on water: yes, try them, under the same quality-settings rule."
- 2026-12-12 Plan: WP36 (quality presets) and WP37 (speed at each preset) are added before WP11, so its one
  sitting measures the final assembly. Particles go to a new engine module with water giving causes (WP38), and
  reflection by ray has `RAY-TRACING` shading the hit (WP39). Both wait for a planner of the whole project. The
  "hull spray stays parked" assumption is answered. [Design](DESIGN.md#the-bar-of-12-december-2026-grand-theft-auto-vi)
- 2026-12-12 Design review of that plan, Must Fix 1: the module list still refused reflections by ray and named no particle owner. [Review](../../../.orchestrate/evidence/WATERS/design-review.md)
- 2026-12-12 User, as the lead's task gives it: "(2) Spray, splashes and other particles: the planner decides where they fit in the engine, including a new module if that is best."
- 2026-12-12 Plan, by a planner of the whole project: particles are a new module, `PARTICLES`, and `RAY-TRACING` WP8 gives the radiance at a hit ([track 11](../ARCHITECTURE.md#track-11-water-to-the-bar-of-grand-theft-auto-vi)). WP38 is hull spray and splashes, a new WP40 is spray off breaking waves in place of the crest spray pass, and WP39 is reflection by ray; all three have items and follow WP11. Water takes the screen's colour for a hit that is on screen, and draws no mirror view where rays run. No Done work package and no item of WP36, WP37 or WP11 changed.
- 2026-12-12 Design review Must Fix 1: WP38 no longer needs the particle budget, which `PARTICLES` WP2 builds and WP38 does not wait for. WP38.2 and WP38.5 prove thrown water off against on, and WP40.1, which waits for WP2, resolves the Thrown water setting's levels to the budget for hull, impact and crest spray alike. The settings table and the thrown-water section say the same. No dependency and no line of the module list changed. [Review](../../../.orchestrate/evidence/WATERS/design-review.md)
- 2026-12-12 Design review Must Fix 2: WP38.1 names no side of a turn. The count of births on each side follows what the body reaction displaces on that side, as the design now says, so the check and WP38.3's point 4 no longer disagree.
- 2026-12-12 Suggestions taken: WP38.5 and WP39.4 gain an ask on what the public guide says; still water takes nothing from the ray gather's history; WP40.2's point 2 is judged at the budget High resolves to. WP36.6 and WP37 are left as they were.
- 2026-12-12 `RAY-TRACING` design review Must Fix 1: a scene with water in it could not be given the radiance at a hit, because the water lacks candidate preparation. `RAY-TRACING` WP9 gives it to the water and to the craft-and-floats draw, in this module's files, and `PARTICLES` WP1 to particles. WP39 now waits for `RAY-TRACING` WP9 and `PARTICLES` WP1; WP39.1 names the fourth case in which a ray level resolves lower, and WP39.2 proves the level resolves with craft, floats and thrown water in the scene. "Where it runs" says the same. No other item changed. [Review](../../../.orchestrate/evidence/RAY-TRACING/design-review.md)

## WP36 quality presets

- 2026-12-13 Verified: presets Low to Ultra, chosen at launch or from `water.quality`, with High as before.
  The 9 CPU tests pass. On Metal, an Ultra → Low → Ultra change under way kept every query answer bit-equal
  to a held High run and kept the wake and foam. All 17 Apple takes and all 6 Chrome takes passed. The cost
  record covers four presets on both recipes. [Evidence and reviews](../../../.orchestrate/evidence/WATERS/WP36/README.md).
- 2026-12-13 Proposed (engine interface, for the planner): a runtime change of preset re-prepares presentation
  in place. `SceneContribution::wants_reprepare` asks for it. `FrameHost::reprepare_scene_contribution` runs it
  only with no submitted frame pending, because it replaces the frame slots: `finish_advance` drops views until
  the GPU drains, about 0.12 s on the change take. Tick state carries across (map, wave field, interaction waves,
  the query readback ring, foam stocks). Nothing else uses this path yet; CONTRACTS.md should name it if it stays.
- 2026-12-13 Foam stocks are now re-sampled into the new window when the foam level size changes, where they
  used to be cleared. A preset change and the governor's step on `water.foam_level_size` both take this path, so
  the craft's foam trail survives either. Verified on the change take and in the Metal case; not separately
  watched under the governor.
- 2026-12-13 Known limits, probable rather than measured:
  - Thrown water (crest spray) turned on at runtime after a launch with it off does nothing until the foam is
    prepared afresh, because the spray pass is built with the foam.
  - Medium caustics at cadence 2 show a fine speckle in motion; frame differences alternate about 0.5 / 1.5
    against about 1.0 at High. For WP37.
  - The water surface pass costs about 13 ms at every preset under that run's load (load average about 70).
    Crest spray costs 7–11 ms at Medium and above and none at Low. For WP37.
- 2026-12-13 After the review (FAIL, two Must Fixes). Verified: at Low, where no mirror view is drawn, the
  screen trace now stands in for it on rippled water, its ray relaxing toward the level reflection as the
  ripple widens; the dawn lake keeps a rippled reflection of hill, trees and boat as the wind rises to Trade,
  in hardware Chrome and on the Mac. Medium caustics now evaluate every frame with every depth rung and a
  coarser cell; their frame-to-frame change over the bed is steady at 0.69 (High 0.74), where it alternated
  up to 2.6. High and Ultra are unchanged. All checks pass at the merged head `cb42b7598`; new takes at
  `84df58de5`. Probable, not verified: Low's rippled reflection is slightly stronger and streakier than
  High's at the shore and boat, the usual screen-trace look. [Takes and review](../../../.orchestrate/evidence/WATERS/WP36/takes/README.md).
- 2026-12-13 The wake height used to switch off the drawn crown lift in narrow strips, leaving triangular
  walls on near crests. The lift now tapers by distance from each hull, including in the previous view.
  Verified on Apple Metal at High ticks 71 and 86 and in the hardware Chrome chase. The 16 nearest hulls
  receive this treatment. [Retakes](../../../.orchestrate/evidence/WATERS/WP36/crest/README.md).
- 2026-12-13 The new Metal case (WP36.2) would have raised the workspace device count by one. To hold it, the
  existing display-cadence check now runs inside that case on the same device rather than as its own case.
  Under the `gpu-tests` profile the combined case takes 17 s at load average about 60, inside its 60 s limit.
  One main-tier run under heavier contention took 108 s.
- 2026-12-14 A live edit now reaches both frame paths before they ask for mirror slots. The scene holds its
  last image while replacement materials validate. Raising Low rebuilds the Sun receiver and crest spray,
  carrying the foam stock. [CPU, Metal and browser records](../../../.orchestrate/evidence/WATERS/WP36/live/README.md)
  compare launches with repeated changes and check actual views, textures and passes alongside Asked and Runs.
- 2026-12-23 Verified: the preset case runs in 11.7 s where it timed out at 120 s, because its scenes now share one
  set of shaders. Low's fine foam level is 192 cells; at 128 the coarse cells showed as a slab beside the chased
  craft on Metal and in Chrome. The cost take's 44 flags are answered. A preset change held the picture for 0.21 to
  0.97 s, and 1.43 s once at about 14 fps, by load. Probable, not measured: a first change to Low with no cached
  shaders takes longer. [Evidence](../../../.orchestrate/evidence/WATERS/WP36/README.md)
- 2026-12-13 From the lead, 13 December 2026, on the code review of 12 December: "The outcome is work packages that fix the must-fix tier, in the modules that own the code, placed ahead of those modules' unfinished feature work." Planned WP41 between WP36 and WP37 for finding SC3-1 ([track 12](../ARCHITECTURE.md#track-12-the-code-review-of-12-december)): `scripts/water_cost.py`
  leaves a tripwire that trips open until the builder has written what was found, where it wrote its own disposition.
  `check`'s command line is unchanged, so WP37.1 stands. Not planned here: this module's eight engine findings,
  grouped in the track's second round for this module's planner. One assumption added.
- 2026-12-13 The plan file was over its 1,500 words. The headings of the Done WP4, WP6 and WP10 are shortened in
  the plan only (their names in `DONE.json` are unchanged), and WP41's note is cut to what the design does not say.
- 2026-12-13 Design review Must Fix 1 (a disposition written for one run could not close the flags of the run that checks it, because every `check` measured afresh): an answer now belongs to one record, and `check` judges the newest current record on file and measures only when there is none. After the builder answers, the second `check` takes no measurement, so the verdict cannot follow the load. A record stops being current when the water's own sources or the script change, not when other modules merge. WP41.1 is rewritten with cases for the second `check` that would have tripped a different set, and for a re-measure after a source change. [Design](DESIGN.md#a-cost-tripwire-that-trips-is-answered-by-the-builder-not-by-the-script-wp41) · [Review](../../../.orchestrate/evidence/WATERS/design-review.md)
- 2026-12-13 Suggestions: WP41 gains its empty `depends_on`; partly missing pass timestamps are named as a flag that takes a disposition, and are not made an outright failure, which would tie the verdict to load again. WP36's note and the earlier Suggestions are left.
- 2026-12-13 From the lead, round two of the code review of 12 December: "Plan work packages that fix this module's must-fix findings, placed ahead of its unfinished feature work. Bring in a medium finding only where it shares the fix or the root cause with a must-fix." and "Each work package should be something a builder can finish and prove properly in one session." All eight findings were read again at `a24cb27b9` and stand. Planned WP42 to WP48 between WP41 and WP37, grouped by root cause and by what a builder can prove in one session ([design](DESIGN.md#engine-fixes-from-the-code-review-of-12-december-wp42-to-wp48)): WP42 for W1-1, WP43 for W3-1's rain and river admission, WP44 for W3-2, WP45 and WP46 for M1-1 and W3-3 with the medium W2-5, PERF2-1 and W1-2, which are the same two findings, WP47 for W2-1 and WP48 for W2-2.
  W2-6 and W3-1's wake part stay with WP37, whose items already hold an entry for whitewater and for the dry lens; its design gains the review's directions and no item of WP37 changed. Not fixed: skipping the caustic field when no receiver is in view (the second half of W3-2), because the window follows the camera and the test would rarely skip. No other medium finding shares a fix with these. No building work package or item changed. The plan file's Done headings are shortened to stay inside its word limit.
- 2026-12-13 Design review Must Fix 1 (WP48 passed a version that labels a whole set on the frame path of the tick that begins it, so W2-2's spike could remain): the design gains a third rule, that no tick carries a whole set. One set of a level is prepared at a time, and the labelling done on the thread that runs a tick, counted in cells processed by the flood, the shore absorption and the carriage weights, is at most half of one window's labelling from scratch, over all three levels together. WP48.1 is rewritten with that count as case (6), and its ask gains the same bound in Chrome and a question on whether the count covers all the labelling. The declared approximation is now "until the next set comes into use, at most twice the lead". No timing decides anything. [Design](DESIGN.md#labelling-leaves-the-tick-that-uses-it-wp48) · [Review](../../../.orchestrate/evidence/WATERS/design-review.md)
- 2026-12-13 Suggestion 5 taken: every command in the checks of WP46.2, WP47.1 and WP48.2 sets `THRUM_REQUIRE_GPU=1`, so a skipped device cannot read as a pass. Suggestions 1 to 4 and 6 are left: the wake bound stays with WP37's lens entry, and the fine level's step and lead at speed are the builder's inside case (6).

- 2026-12-13 River Bend, owner playtest “glassy” (valley handoff). “The water keeps readable dark forest reflections and warm Sun reflections.” “Roughening the water until the reflection disappears fails the case.” WP49 adds graded receivers after WP36 and WP41 using RIVERS WP16. WP17 in RIVERS judges the combined result.

- 2026-12-13 [RIVERS design review](../../../.orchestrate/evidence/RIVERS/design-review.md) Must Fix 1.
  WP49 now shares the motion review with RIVERS WP17, including the off-screen bank comparison at both winds.
  Keep player-speed videos. Before crops or diagnostics, compare the full takes and Godot opening
  at 1× or across every frame in presentation timestamp order. Record the method and its limits.

- 2026-12-14 Added WP50 for the owner’s valley performance case. WP50.1 protects the depth and query boundary. WP50.2 separates repeated column solves from band generation. WP50.3–4 protect current and contact on both targets.
- 2026-12-14 Added WP51 for the owner’s valley performance case. WP51.1 protects support beyond the initial gauge. WP51.2 isolates the rectangle cost. WP51.3–4 catch holes in motion on each renderer.
- 2026-12-14 Owner, valley case: “Keep visible currents and mist. Expensive quality becomes a setting, never a deletion.” “The target is 120 Hz with a 30 fps floor.” The lead requires matching diagnostics across arms. RIVERS WP18 supplies the first comparable measurements.
- 2026-12-14 Main `gpu-tests` diagnosis: `thrum-water::it foam_gpu::resizing_active_foam_recovers_both_endpoint_banks` has failed on main since `8a6a297e6` (WP36), whose stock resampling replaced the cold reset (`report.resets + 1` and zeroed banks) that the test still asserts, while `patch` still sums outside `0..active_side`.
  Planned WP52 ahead of running WP36, leaving WP36's items untouched, to update the test to prove resampled interior preservation, out-of-window clipping and eight-tick ageing without changing any shader or look ([design](DESIGN.md#resampled-foam-stocks-under-a-level-size-change-wp52)). Done headings in `PLAN.md` shortened to stay under 1,500 words.
- 2026-12-15 WP52: updated `crates/thrum-water/tests/foam_gpu.rs` so `patch` integrates only over the active `0..active_side` window and `resizing_active_foam_recovers_both_endpoint_banks` verifies unchanged `report.resets`, `[tick, tick]`, preservation of an interior patch's mass and world centre across `256 -> 128 -> 256`, dropping of a patch seeded outside the `128` window on shrink (and staying dropped on grow), and eight-tick ageing afterwards. No production file, shader or device-test count changed. Verified all seven `foam_gpu` cases on Metal ([evidence](../../../.orchestrate/evidence/WATERS/WP52/WP52.md)).
- 2026-12-14 WP36 review repairs. Low releases the Sun-path receiver, and surf and flow report crest spray absent.
  Preset edits reuse foam pipelines and avoid unnecessary scene preparation. All 11 CPU cases and the Metal wake guard passed.
  The first Gale downgrade took 206 ms and the repeat took 152 ms. The original stall's cause remains uncertain.
  [Metal and Chrome sequences, limits and probes](../../../.orchestrate/evidence/WATERS/WP36/receiver/README.md).
- 2026-12-15 User via the lead: “4. Water meets a rock without a moving dotted rim at Medium quality, with the current kept; high water with caustics hides it, spatial sampling alone doesn't.” “The owner wants convincing free exploration in every direction, judged against shipped high-end games, with motion quality first. Keep the existing work's priorities.” “Prove each outcome on Thrum-owned scenes on Metal and Chrome.”
  Traced the moving dotted rim at `Preset::Medium` (`water.gather_resolution_divisor = 2`, caustics off, scene mirrors off) to `optics/gather.wgsl` point-sampling one pixel `(2x + 1, 2y + 1)` per `2×2` block: when that pixel hits dry above-water rock while neighbouring water pixels pass the full-resolution depth test, `water_optical_paths` rejects the sample, zeroes `behind` and leaves `edge_depth` at chart bed depth so sheet opacity and contact whitewater snap to `1.0` on `2×2` corners and crawl as waves move. Planned WP53 ([design](DESIGN.md#rock-waterline-contact-at-reduced-gather-resolution-wp53)) immediately after round-one WP41 and ahead of WP49, leaving in-progress WP36 untouched.

## 15 December 2026 — water takeover, before implementation

Keep the connected bed and body queries, wind and current bands, transported foam and shared
optics. The current survives a moving crossing. Looking across it, though, the forest loses its
weight in the water and bright points crawl at rock contacts. Judge the return walk as carefully
as the sunlit approach. Extend reflected scene coverage across sloping reaches, test depth rejection
at the rock separately from caustics, and spend detail where the wet surface actually projects.

Keep RIVERS' steady solve for chart preparation. A sequence of steady charts alone cannot account
for stored water. Advance volumes and signed exchanges from one tick endpoint, publish the resulting
levels to queries and drawing, and use the same transferred mass for hull loading and the same
discharge for visible jets. Bound work by active openings and reaches. Presentation quality may
change sampling and spray density without changing how fast a vessel fills.

First keep WP41's command and dependency identity and make a flagged record require a real finding.
Then exercise filling, puncture, flooding and draining on a small owned scene, including downstream
response and flotation. Follow the moving camera through wakes, spray, bank reflections and contact
into a day cycle on Metal and Chrome. Compare preset costs with equal observers, separately from
unobserved cadence, against 8.33 and 33.33 ms. Leave visual and device claims open until observed.

- 15 December 2026, WP41.1. The unchanged cost CLI now saves a complete take before asking for
  findings. It reuses that take across unrelated commits, rejects copied answers and never writes
  its own dispositions. Eight script tests passed, including the four disposition cases. No timing
  or visual claim. [Proof](../../../.orchestrate/evidence/WATERS/WP41/WP41.md).

- 16 December 2026. Put WP41 ahead of WP36 for review. The cost tool landed at
  `2b00c04c0`. The post-merge check deferred to WP36 because of their order, even though
  the tool has no preset review prerequisite. This keeps the consumer dependency and
  check names, the existing verdicts and the builder holds unchanged.

- 16 December 2026. The engine dock now couples vented storage, pressure-driven ports, hull
  heave, pitch and roll, overflow and moving liquid. The walk adds contact with the same
  queried water, procedural banks, lighting through the surface and a fixed-bed breaker
  solved from the incident component. See [Water in play](DESIGN.md#water-in-play-16-december-2026).
  Reviewed fixed-time and elapsed-time motion on the M3 Max through both Metal and Chrome.
  These were development runs under load. The early elapsed river and sea captures fell
  below 30 fps. Keep the preset, cadence and visual verdicts open.
- Focused comparisons include the 192-reading Metal wake trace, a 600-tick moving window
  against fresh labels, rising and falling sill support, resize, first light after dark and
  delayed water queries. Captures and run records are local. A later scene revision needs
  new motion and device measurements against its own source.

- 16 December 2026. Separated submitted topology from drawn indices. The chart scan
  reduced dry work in both surveyed reaches. Repeat controls varied enough that this
  does not establish a frame-time win. A separate colour, depth and motion comparison
  at the bank remains part of WP51.

- 16 December 2026. Replaced the timed strip of foam after impact with a stock
  fed by mechanical losses. The visible wave and the queried section relax into
  the incident sea at both open ends. Check the sunlit edge of the lip and foam
  patches on the wall in motion. Those still fall short of the target.

- 16 December 2026. Found that the view field used for short-wave phase was
  zero. The sea's presentation time now moves those slopes. Inspected motion
  around the pier and compared the light through the sheet with the light
  reflected off it. Repeat at all presets with the final scene. The extra
  projected gather is conditional and its cost depends on the view.

- 16 December 2026. Replayed 384 tap and 576 hull frames at 24 observations per
  second in the dock scene on Metal and Chrome. Both stopped at 61.5815 L for the
  18 cm outlet. Both reached 3,066 L in the hold and first touched bottom at
  17 seconds. Small differences in inflow remain while the exterior is moving.
  Fixed the opaque nozzle showing through the falling water. Inspect visibility
  at the plates and compare the preset costs on a quiet machine before promotion.

- 20 December 2026. Owner, in chat, on the diagnosis of main's `cooked island did not draw` flakes:
  "Yes, fix the wait". Planned WP54 ahead of WP36: `Fixture::warm_cooked` waits for the island by the
  engine's 90 s content deadline in place of 120 frames, and nothing else in `examples/water` changes.
  [Design](DESIGN.md#the-scene-tests-wait-for-the-cooked-island-by-the-clock-wp54) ·
  [diagnosis](../../../.orchestrate/evidence/COOKED-DRAW/cooked-island-flake-diagnosis.md)

- 20 December 2026. Planner: moved out of PLAN.md, which holds only what is left to build.
  Waterline comparison: in a Metal development run of `crossing.pair.solar` the median height on
  the centreline 7 cm behind the lead transom was 0.77 m below lake level between 5 and 7.5 s. The
  interaction term accounts for nearly all of it, and the hull followed the incident waves.
  WP41: its review passed independently of WP36. Content Loop, Game SDK, Terrain, Vegetation and
  Platform Runtime Web use WP41 as their dependency, and WP37.1 uses the same command line.

- 20 December 2026. WP54: `Fixture::warm_cooked` now draws inside the test kit's
  `wait::until`, ending on `Drawn`, on `Failed` with the content's error, or after 90 s on the
  clock (the value of `thrum_asset_gpu::DRAWN_DEADLINE`, kept as a local constant because
  `water-scene` does not depend on that crate); frame n draws at min(n, 120)/120 s. Verified on
  Metal: the four cases main's `gpu-tests` failed on 19 December pass in the item's check and on
  twenty cold first runs (fresh binary copies), taking 1.2 to 52 s under other builders' load. Probably true, not yet seen: main's hourly check stops
  reporting `cooked island did not draw`.
  [Evidence](../../../.orchestrate/evidence/WATERS/WP54/summary.md)

- 2026-12-22 Owner on the north star draft, asked which parts to adopt: "Adopt both". The task: adopt "the north star, including the five points from my earlier message, and have a planner add these speed and lighting fixes".
  The lead's hold is lifted for WP36, WP53, WP49, WP50 and the new WP55 (the waterline), in that order. WP36's items are unchanged.
  Checked against main: WP53's per-pixel distances and WP49's graded mirrors are built, so both need captures and review. WP50's and
  WP51's mechanisms are built and share one record, so WP51's items join WP50. WP43, WP47 and WP48 are on main with their tests:
  the release has their gain, and their closing proof is later. The plan's water comparisons moved to the design.

- 2026-12-22 The visual battery and an independent reviewer saw glassy hills in the lake during the shower
  at 24–26 s on Metal and Chrome (`proof17`, `e6d6d2f7b`). [WP56](DESIGN.md#wind-on-a-lake-in-rain-wp56)
  admits rain and hollows with live wind, combines the two ambient capabilities and keeps levels, rain and
  wave powers together for drawing and queries. Added cost controls and whole-walk inspections on both targets.
  The owner's battery Codex session builds it after `PUDDLES` WP10, outside the 40 places. Neither the boat
  nor the release waits for it. No existing package or item changed.

- 2026-12-22 Moved the three-speed Metal comparison from the plan to the design. WP31's calm equilibrium
  and CPU swell checks alone missed the loss of keel contact in a 15 m/s head sea. For WP55 the battery
  session landed a narrower river lens and a bed that fades toward the horizon before the waterline retake.
