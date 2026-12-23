# TERRAIN log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/TERRAIN/LOG.md`).

- 2026-12-14 User via the lead, “The goal: a developer authoring a valley gets ground that holds up both at 50 cm and across the whole valley, within the same residency budget.” “Put it ahead of other unstarted feature work, behind round one.”
  [Shared order](../ARCHITECTURE.md#walking-scale-terrain-materials). WP4 Walk over a tile corner from fine gravel to a distant hillside.

- 2026-12-14 User via the lead, “Small repeated objects must stay on the ground across banks and page seams.” “The game and its art keep their owners.”
  WP5 supplies the selected faces and coverage to VEGETATION before the material walk. [Order and owners](../ARCHITECTURE.md#ground-contact-for-shared-instances).

- 2026-12-18 WP5 builder. `thrum_asset_gpu::ground` exposes the cooked draw's terrain choice: the draw now selects each tile's level and neighbour stitch through one immutable `GroundSelection` per recorded frame, accepts it only on submission and publishes it in `CookedStats`. `GroundPages` index admitted page generations by cell over the shared cooked index lists, and `GroundReader` pins a selection to locate the covering face or enumerate footprint faces, reporting required and resident generations instead of mixing them. Page identity, neighbours and stitches live in the new `CookedConfig::ground_layout`, so `MeshLod` and its callers are unchanged; WP1 tiles get pages and grid neighbours and need no stitches. Verified on CPU: on a cooked four-tile fold both callers match an independent scan of decoded selected triangles at the six locations through refine, coarsen, edge-only restitching and reordered tiles, and the page lifecycle cases hold (WP5.1, WP5.2). Not verified: any device submission (VEGETATION WP18). Probably next, from VEGETATION WP16's trials: let `CookedAssets` admit its resident set as pages, since clients admit pages themselves today. [Evidence](../../../.orchestrate/evidence/TERRAIN/WP5/README.md)

- 2026-12-20 Owner, via the lead, “Ok fold this all into the orchestrator plan” (track 15, decisions 10–13). D3 → WP6. Headings only.

- 2026-12-22 Owner on the north star draft, asked which parts to adopt: "Adopt both". The task: adopt "the north star, including the five points from my earlier message, and have a planner add these speed and lighting fixes".
  WP3 is dropped by the owner, not started. WP4 is unchanged and later than the release.
