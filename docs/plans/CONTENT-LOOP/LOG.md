# CONTENT-LOOP log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/CONTENT-LOOP/LOG.md`).

- 2026-12-20 WP26 design review, Must Fix 2. WP26.1 requires a half-resolution mip on a large square chart.
  A checkerboard distinguishes filtering from point sampling. A second fill checks that neighbouring values
  stay out through every declared level. Small charts can still stop earlier.

- 2026-12-20 WP25 adds an explicit cook for named, axis-aligned solid cuboids and a neighbouring bond
  file. The caller keeps the content address and opens it through thrum-asset. WP25.1 passed on Mac CPU
  for a six-block wall and four planks on two supports, including intact mass and centre, byte stability
  and named refusals. WP25.2 matched all seven ordinary product hashes captured before the change.
  Proof is in [.orchestrate/evidence/CONTENT-LOOP/WP25](../../../.orchestrate/evidence/CONTENT-LOOP/WP25/).
  DYNAMICS-3D WP12 owns breaking at runtime.

- 2026-12-21 WP26 adds an explicit lightmap layout product (`thrum_asset::lightmap_layout::LightmapLayout`)
  and cooker entry point (`thrum_cook::lightmap::request_layout` and `mip_chain`), cached under
  `lightmap-layout/` outside the ordinary cook. Verified on Mac CPU: WP26.1 passed across all five
  fixtures (room, two transformed instances, overlapping material UVs, 40 small pieces and an oversized
  multi-atlas scene), unchanged material UV bytes, at most one chart per texel including padding,
  minimum 2×2 interiors, 25% density bound, and level-1 checkerboard averaging plus multi-level chart
  isolation. WP26.2 passed key invalidation for identity replacement and edge doubling (cached vs empty

  cache), identical ordinary cook bytes/action keys/input scans before, after and after deleting the
  layout product, and repo-wide audit confirming no ordinary cook, watcher, dev server or tool command
  calls the layout step. Proof is in
  [.orchestrate/evidence/CONTENT-LOOP/WP26](../../../.orchestrate/evidence/CONTENT-LOOP/WP26/).
  LIGHT-BAKING reads the layout; no baking or GPU work runs here.

- 2026-12-22 Owner on the north star draft, asked which parts to adopt: "Adopt both". The task: adopt "the north star, including the five points from my earlier message, and have a planner add these speed and lighting fixes".
  WP13 moves ahead of WP23, which waits for GAME-SDK WP86. The release needs WP13 in a visitor's browser. No item changed.

- 2026-12-22 WP13 sizes a live arena's two buffers from its rows: twice their bytes plus 16 MiB, or the declared
  capacity, within the binding limit. Verified on Mac Metal: the exit scene on the default profile reported
  8,589,934,572 reserved bytes before and 33,777,856 after. `CookedRows` keeps its signatures. Free space at the
  arena's end now joins the unused space after it, or a tight arena could refuse an edit that fits. Not run: Chrome.
  Probable: a browser host prepared on loading rows refuses a first fetch past about 16 MiB of vertices or indices
  unless it declares a capacity ([summary](../../../.orchestrate/evidence/CONTENT-LOOP/WP13/summary.md)).
