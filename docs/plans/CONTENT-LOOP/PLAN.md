# CONTENT-LOOP plan

Closes gate G5 and serves sea, clouds and 2D: edited meshes, textures and volumes appear in the running game
without a stall. [Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria · [log](LOG.md) ·
[module list](../ARCHITECTURE.md)

Work packages run in the order below.

After WP12 and the remaining round-one gates, start WP24 alongside River Bend, ahead of other unstarted features. WP23 follows WP24 and GAME-SDK WP86 before WP13 and WP20. WP21 and WP22 follow the V07 trial before streaming. Give the valley's first external ground and capture
delivery (V01–V03) priority in scheduling. Streaming itself needs no SDK build. Use the
[streaming design](DESIGN.md#terrain-and-scenery-along-a-fast-route-wp10) and engine fixtures throughout.
WP10 stays last because NAVIGATION WP5 and SPLIT-SCREEN need the complete fast route.

Read [Shared files and exact baselines](DESIGN.md#shared-files-and-exact-baselines),
[Proof and builder handoff](DESIGN.md#proof-and-builder-handoff) and
[Exact baselines](../ARCHITECTURE.md#exact-baselines) before starting any work package. Follow the [builder rules](DESIGN.md#builder-rules).

## Open for the owner

- Assumption: Aim for about two seconds per fast test run alone on a quiet Mac.
- Assumption: Judge stalls by in-game bounds, historical tripwires and frame records. Chrome coverage extends to valley assets and a twelve-volume cloud library.
- Assumption: Watcher publications remain presentation-only previews. A valid intermediate save may appear before the full edit arrives.
- Assumption: If one product exceeds runtime capacity, hold the entire publication and subsequent saves until the fault is fixed.
- Assumption: `thrum-cook cook` exits nonzero on any failed asset. Callers decide whether to continue.
- Assumption: An oversized mesh edit requires a restart or a larger declared reservation.

## WP1 A second engine module reads cooked volumes and textures in its own passes and follows edits to them, on Mac and in Chrome

[Review](../../../.orchestrate/evidence/CONTENT-LOOP/WP1-review.md)

## WP4 A saved source is always cooked and published, even when macOS reports the save late or never, so the full check stops failing on a busy Mac

[Review](../../../.orchestrate/evidence/CONTENT-LOOP/WP4-review.md)

## WP2 An edited mesh changes on every entity that uses it while the game runs, with no pixel different from a fresh start, on Mac and in Chrome

[Review](../../../.orchestrate/evidence/CONTENT-LOOP/WP2-review.md)

## WP3 Edits to meshes, textures and volumes appear in the running valley without a hitch, on Mac and in Chrome, and the content gate closes

[Review](../../../.orchestrate/evidence/CONTENT-LOOP/WP3-review.md)

## WP5 Small cooked publications prove supersession and safe reuse

[Review](../../../.orchestrate/evidence/CONTENT-LOOP/WP5-review.md)

## WP6 A running game can say exactly which cooked content it is drawing, so two stores at the same generation cannot be mistaken for each other

[Review](../../../.orchestrate/evidence/CONTENT-LOOP/WP6-review.md)

## WP7 Discarded frames leave a partially uploaded edit unchanged

[Review](../../../.orchestrate/evidence/CONTENT-LOOP/WP7-review.md)

## WP8 The four cooked test roots are removed on return or panic

[Review](../../../.orchestrate/evidence/CONTENT-LOOP/WP8-review.md)

## WP9 A cooked entity row draws its authored base colour with its geometry

[Review](../../../.orchestrate/evidence/CONTENT-LOOP/WP9-review.md)

## WP11 A cooked placement can bind a shared rock detail normal map

[Review](../../../.orchestrate/evidence/CONTENT-LOOP/WP11-review.md)

## WP12 A cook that fails says so, and a changed cooker never serves an old product

[The design](DESIGN.md#a-failed-cook-fails-and-a-cached-product-is-keyed-by-what-made-it-wp12) covers the exit, JSON result and cache identity.
Document the JSON contract with example success and partial results. The callers of `thrum-cook cook` are under `scripts/`; the review names `apple_presentation.py`,
`game_ui.py`, `game_sdk_proof.py`, `ray_tracing_proof.py`, `apple_governor_proof.py`, `game_ui_status.py` and
`capture_mesh_rows.py`. If a product kind does not cook to the same bytes twice on this Mac, end `BLOCKED`
naming the kind: the golden test cannot hold it, and the plan changes.

## WP24 Browser games can choose textures for the opened device

[Browser texture selection](DESIGN.md#browser-texture-selection-wp24). Prove the internal opt-in,
selection, replacement and errors with small engine fixtures. Hand the result to GAME-SDK and
PLATFORM-RUNTIME-WEB for the public launch and recovery paths.

## WP25 A breakable wall and a bridge are cooked into pieces with stable identities, shapes, mass and bonds, and their mass adds up to the whole

Brief label H23. [Breakable models](DESIGN.md#breakable-models-wp25). It stands ahead of WP23, which waits for
`GAME-SDK` WP86, so the physics work starts now. The two fixtures are generated in the repository already
fractured: no fracturing tool is built or used. Shapes are `SIM-3D`'s kinds, read from `thrum-sim3d`'s public
types. Nothing breaks here: [`DYNAMICS-3D` WP12](../DYNAMICS-3D/DESIGN.md#7-destruction-wp12) reads the
product.

## WP26 A model gains lightmap coordinates, texel densities and padded atlases in a step outside the ordinary cook, and a game with none cooks exactly what it did

Brief label I3. [Lightmap layout](DESIGN.md#lightmap-layout-wp26). The step is asked for by name and by
nothing else: WP12's cache identity and the cook's record of scanned inputs are how WP26.2 shows the
ordinary cook is untouched. xatlas (MIT) is the field's reference for chart packing and may be read.

## WP13 A scene of cooked mesh rows reserves memory in proportion to its meshes, not the most the device allows

[The design](DESIGN.md#the-live-arenas-reservation-wp13) gives the rule and what it rules out. The arena and
the route are `CULLING`'s files, changed here under the same seam ruling as WP2, and the row tests' exact
comparisons are the oracle: if one fails, diagnose, and never change what it compares. Record in the evidence
the reserved bytes the exit scene reports on the Mac's default profile before and after, and replace the
reservation paragraph of `docs/COOKED-MESH-ROWS.md` with the rule. The showcase game in `thrum-games` calls the
same `CookedRows` constructors, so keep their signatures unless the design cannot be met with them; if they
must change, say so in the log for the lead.

## WP23 Tiles share filtered maps and repeating layers within one texture budget

[Design](DESIGN.md#resident-surface-layers). Use the WP11 placement path and WP12 cache identity. Replay simulated events through production admission and retirement on CPU before streaming. Use a small model only for expected totals.

## WP20 Cook custom glTF attributes and paired cutout and linear textures

Use small generated fixtures. The private river-bend source and v07 folders are optional local smoke inputs only. Never commit their art or products or use them for qualification.

## WP21 Read authored wind weights from cooked meshes

Read the VEGETATION WP6 trial before fixing the representation. Return any conflict to planning. Give the lead the validated wind example for VEGETATION WP7.

## WP22 Read signed tangents and linear normal maps from cooked content

Give the lead the combined example for VEGETATION WP8 and COOKED-DRAW. Keep lighting, pose transport and SDK syntax with their consumers.

## WP14 A cooked world can be loaded in parts across authoring boundaries

Cook a small world twice. Include an obstacle spanning an edge and a shared product. Prove lookup from both sides.

## WP15 Views and movers share bounded requests across turns and cuts

Drive the real scheduler with controlled completions and simulated time. Keep a request and byte ledger for WP18.

## WP16 A walker crosses only on admitted ground and replay keeps the crossing tick

Use the fixed level and character move in the proving ground. Record both admission and closure for NAVIGATION WP5.

## WP17 An edited instance returns with its changed collision after eviction

Use opaque fixture IDs and sparse edits at the engine boundary. Keep public syntax and game save policy with GAME-SDK.

## WP18 Streamed detail switches on submission within the upload budget

Connect mapped and fetched products to scene residency. Exercise a small submitted switch on Metal before the route runs.

## WP19 A walk, reversal and distant view leave the same world on return

Run V09 and V10 on the engine walk. Keep the camera cut separate from the walk away that forces eviction.

## WP10 Two fast-moving players stream terrain and scenery within one residency budget

Reuse the walk harness with the track 9 speed fixture and two demands. No split-screen compositor, guided move or showcase delivery is required.

## WP27 Two editions of a local pack are staged, a broken third is refused, and a switch and a rollback keep local edits

Brief label C4. After `GAME-SDK` WP120, `CONTENT-LOOP` WP12.

## WP28 An optional content pack updates by what changed, survives an interrupted transfer and rolls back

Brief label U4. After `CONTENT-LOOP` WP12, `CONTENT-LOOP` WP27.

## WP29 A long walk out and back changes biomes, passes far from the origin and returns after eviction

Brief label W5. After `GAME-SDK-3D` WP10, `CONTENT-LOOP` WP19, `CONTENT-LOOP` WP10, `NAVIGATION` WP5, `GAME-SDK` WP89.

## WP30 Baked maps and probes stream by region, and a missing one falls back on the first frame

Brief label I11. After `LIGHT-BAKING` WP5, `LIGHTING` WP11.

## WP31 A falling character and broken pieces cross a region boundary and are there on return

Brief label H28. After `GAME-SDK-3D` WP19, `DYNAMICS-3D` WP12, `CONTENT-LOOP` WP17.

## WP32 A game reports each live allocation once, by product and owner, through staging and eviction

Brief label D11. After `CONTENT-LOOP` WP13.
