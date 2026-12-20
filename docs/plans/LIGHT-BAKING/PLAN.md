# LIGHT-BAKING plan

Optional baked lighting, made by a worker apart from the game, that no edit, run, cook or capture ever waits
for.
[Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics) ·
[the brief](../../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md), whose label each work package below carries

Before any work package, read [Mechanisms](DESIGN.md#mechanisms), the "Not built" list of [the scope](DESIGN.md#purpose-and-scope)
and [the seam rulings for track 15](../ARCHITECTURE.md#seam-rulings-for-track-15).

## Open for the user

- Only the owner can enable local automatic baking for a device after [both benchmark comparisons](DESIGN.md#open-questions). It stays off by default.
- Assumption: the baker is a separate program that nothing links, and its products live in a store of their own beside the cook store.
- Assumption: baked lighting holds diffuse light only. Highlights and reflections stay live.

## WP1 A bake runs as a job apart from the game: it can stall, crash or fill its scratch space while a person edits, plays, cooks, captures and quits, and none of them waits

Brief label I2. `CONTENT-LOOP` WP12's cache keys in `crates/thrum-cook` show a product keyed by everything that made it, and its store lock is the lock the worker must never take. The worker of this work package is a stand-in that sleeps, exits or writes on request. `scripts/bake_isolation.py` is tracked because the check is a guard: it starts the stand-in, stops it with a signal and runs the four foreground actions.

## WP2 A scene says which lamps and surfaces a bake may cover, and each lamp has a reference share of the light in a small room

Brief label I1. [LIGHTING WP10](../LIGHTING/PLAN.md#wp10-a-scene-that-asks-for-no-bake-keeps-every-request-and-buffer-it-had-and-a-covered-light-is-answered-once) owns runtime composition and the proof that a dynamic scene keeps its requests and allocations. It needs the room, sample points and lamp shares as shared test data. A small CPU room suffices here, before WP3's tracer exists.

## WP3 A coloured corner and a glowing panel are baked into directional lightmaps without seams or leaks

Brief label I4. The [worker](DESIGN.md#3-lightmaps-and-probes-wp3-and-wp4) traces the snapshot independently of `RAY-TRACING` WP11. For the offline comparison, shade the same surfaces from the decoded product and from the worker's unbaked light samples. Keep the preview and its replay command with the evidence. The first in-game comparison belongs to `LIGHTING` WP11.

## WP4 Baked probes light a moving sphere through a doorway and do not leak through the wall

Brief label I5. After `LIGHT-BAKING` WP2, `LIGHT-BAKING` WP1.

## WP5 Only the charts and probes an edit can reach are rebuilt, and the result matches a cold bake

Brief label I6. After `LIGHT-BAKING` WP3, `LIGHT-BAKING` WP4.

## WP6 An agent asks what can be baked and why, then starts, watches, cancels and rolls back a bake through the tool

Brief label I10. After `LIGHT-BAKING` WP2, `LIGHT-BAKING` WP1, `BENCHMARKS` WP3, `GAME-SDK` WP119.
