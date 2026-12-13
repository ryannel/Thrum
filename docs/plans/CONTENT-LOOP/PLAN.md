# CONTENT-LOOP plan

Closes gate G5 and serves sea, clouds and 2D: edited meshes, textures and volumes appear in the running game
without a stall. [Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria · [log](LOG.md) ·
[module list](../ARCHITECTURE.md)

Work packages run in the order below.

Read [Shared files and exact baselines](DESIGN.md#shared-files-and-exact-baselines),
[Proof and builder handoff](DESIGN.md#proof-and-builder-handoff) and
[Exact baselines](../ARCHITECTURE.md#exact-baselines) before starting any work package. Follow the [builder rules](DESIGN.md#builder-rules).

## Open for the owner

- Assumption: aim for about 2 s per fast test when run alone on a quiet Mac. The owner can revise this target.
- Assumption: leases (WP1) are built now, ahead of the owner's decision on when the sea and cloud port starts; the port decision says to keep the foundation converging on readiness, and no sea or cloud pass is built here.
- Assumption: "edited meshes" includes meshes the instance field's entities draw, so an edit replaces them live (WP2) instead of asking for a restart. The narrower reading drops WP2's live replacement and keeps only cooked meshes as rows at launch.
- Assumption: "without a stall" is judged by bounds asserted in the game, the existing tripwires against their load-class history and the game's own frame records, not by a frame-time budget (brief decision 3) and not by panel cadence, which the Mac qualification owns.
- Assumption: in Chrome, "without a stall" is claimed for products of the size the valley and a twelve-volume cloud library use. The browser client verifies and stages on the page's one thread; WP3 records the size at which a frame is first lost, and a client that works off that thread is built only if the record shows a need.
- Assumption: gate G5 closes after TAAU (WP3 waits for `APPLE-PRESENTATION:WP3`), so an edit is judged once on the image the exit shows. The other choice closes G5 earlier and leaves the reconstructed look of an edit to `SHOWCASE`.
- Assumption: G5 closes with CAS garbage collection, layered EAC volumes and parameter files as a product kind still parked, and with any iPhone volume encoding owed; the ledger names each.
- Assumption: G5 closes with watcher publications as presentation-only previews, which the G5 decision put in force as the reading of C05. A save the cooker can tell is bad keeps the last good content, but an incomplete save that still validates (a changed glTF saved before its buffer) is shown until the save finishes, then replaced by the intended content. Refusing it needs source admission (T1), which also brings build provenance and is not built here.
- Assumption: when the running game cannot take one product of a save (a mesh too large for the entity arena, a volume the device cannot hold), nothing from that save or a later one appears until it is fixed, and the reason is named. The other choice shows the rest of the save and holds back only that product.
- Assumption: `thrum-cook cook` exits nonzero when any asset fails, with no flag to allow failures. A script that means to go on after a failed asset says so at its call.
- Assumption: an edit that needs more room in the entity mesh arena than the scene reserved (twice its starting geometry plus 16 MiB a buffer, or the capacity the game declared) is refused with the reason named, like any mesh too large for the arena, until the game restarts or declares more. The other choice grows the arena while the game runs, which moves every reader of it in one frame and is not planned.

## WP1 A second engine module reads cooked volumes and textures in its own passes and follows edits to them, on Mac and in Chrome: done

[review](../../../.orchestrate/evidence/CONTENT-LOOP/WP1-review.md)

## WP4 A saved source is always cooked and published, even when macOS reports the save late or never, so the full check stops failing on a busy Mac

[Review](../../../.orchestrate/evidence/CONTENT-LOOP/WP4-review.md)

## WP2 An edited mesh changes on every entity that uses it while the game runs, with no pixel different from a fresh start, on Mac and in Chrome

[Review](../../../.orchestrate/evidence/CONTENT-LOOP/WP2-review.md)

## WP3 Edits to meshes, textures and volumes appear in the running valley without a hitch, on Mac and in Chrome, and the content gate closes

[Review](../../../.orchestrate/evidence/CONTENT-LOOP/WP3-review.md)

## WP5 Small cooked publications prove supersession and safe reuse

Use the [fixture design](DESIGN.md#cooked-publication-regressions-wp5) for the cases in the
[workspace case list and baseline times](LOG.md#m5-workspace-timing-baseline).

Record each case’s disposition, any replacement coverage and its before-and-after time in the workspace
check’s default Nextest build on the Mac, excluding compilation. Measure the fast cases alone and in a
focused batch under normal builder load. The batch passes the existing ten-second limit on its first run.

## WP6 A running game can say exactly which cooked content it is drawing, so two stores at the same generation cannot be mistaken for each other

Read [the drawn publication's identity](DESIGN.md#the-drawn-publications-identity-wp6). The change is to
`thrum-asset-gpu` alone. `SHOWCASE` WP7 waits for it and connects the game's reports to it on its own branch,
`build/showcase`, so leave the game's reports and the launcher as they are.

## WP7 Discarded frames leave a partially uploaded edit unchanged

Repair the existing fast GPU guard on the mapped-store path. The [discard comparison](DESIGN.md#discarding-a-frame-during-a-cooked-upload-wp7)
describes when the two hosts can start comparing submitted frames. Use the same byte budget for both
and retain the control host that advances without rendering.

## WP8 The four cooked test roots are removed on return or panic

Read [test folders left behind](DESIGN.md#test-folders-left-behind-wp8). Convert the four creation sites in the two test files
to the existing scratch guard. This can land on its own. [TEST-SUPPORT WP8](../TEST-SUPPORT/DONE.json)
then extends those sites to cover runner termination. Its item WP8.1 checks cleanup while a second case is live.

## WP9 A cooked entity row draws its authored base colour with its geometry

Deliver the [row base-colour binding](DESIGN.md#base-colour-on-a-cooked-mesh-row-wp9) for SHOWCASE WP10.
Use the renderer and residency interfaces named in the [ruling](../ARCHITECTURE.md#row-base-colour).
Generic fixture content is sufficient to prove the binding before SHOWCASE resumes on its retained branch.

## WP11 A cooked placement can bind a shared rock detail normal map

Deliver the [placement binding](DESIGN.md#placement-detail-normals-wp11) to COOKED-DRAW WP2 before the forest walk. Racer streaming in WP10 follows the forest.

## WP12 A cook that fails says so, and a changed cooker never serves an old product

[The design](DESIGN.md#a-failed-cook-fails-and-a-cached-product-is-keyed-by-what-made-it-wp12) gives both
parts. The callers of `thrum-cook cook` are under `scripts/`; the review names `apple_presentation.py`,
`game_ui.py`, `game_sdk_proof.py`, `ray_tracing_proof.py`, `apple_governor_proof.py`, `game_ui_status.py` and
`capture_mesh_rows.py`. If a product kind does not cook to the same bytes twice on this Mac, end `BLOCKED`
naming the kind: the golden test cannot hold it, and the plan changes.

## WP13 A scene of cooked mesh rows reserves memory in proportion to its meshes, not the most the device allows

[The design](DESIGN.md#the-live-arenas-reservation-wp13) gives the rule and what it rules out. The arena and
the route are `CULLING`'s files, changed here under the same seam ruling as WP2, and the row tests' exact
comparisons are the oracle: if one fails, diagnose, and never change what it compares. Record in the evidence
the reserved bytes the exit scene reports on the Mac's default profile before and after, and replace the
reservation paragraph of `docs/COOKED-MESH-ROWS.md` with the rule. The showcase game in `thrum-games` calls the
same `CookedRows` constructors, so keep their signatures unless the design cannot be met with them; if they
must change, say so in the log for the lead.

## WP10 Two fast-moving players stream terrain and scenery within one residency budget

This racer package starts after delivery of the forest in SHOWCASE WP17.
