# BENCHMARKS plan

How long a change takes to become playable and what a scene costs, measured in runs that can be compared.
[Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics) ·
[the brief](../../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md), whose label each work package below carries

Before any work package, read [Mechanisms](DESIGN.md#mechanisms) and the "Not built" list of [the scope](DESIGN.md#purpose-and-scope).

## Open for the user

- Assumption: no figure here is a target or a gate. The brief's timings (a parameter within 100 ms, a rule within a second, 1,000 times realtime) are questions a record answers.
- Assumption: runs are taken while builders work and record the load. Nobody is paused for one.
- Assumption: a comparison with another engine is published only by the owner.

## WP1 The wait between an idea and a playable change is timed stage by stage, cold and warm, for a parameter, a material, a rule, a shader and an asset

Brief label B1. `tools/thrum-cli/tests/dev_cost.rs` and `change_and_see.rs` show the promotion stamps `reload` and `experiment` already report, and `GATE-TIME`'s load measure is in `tools/xtask`. Build `thrum-cli` with `THRUM_SOURCE_URL` pointing at this checkout's Git repository so `thrum new` pins scratch games to the local revision offline; drive `mac-metal` through `thrum mcp` `start` `{"target": "offscreen"}` (live `Metal` adapter with `fallback` false, taking no background display lease so fresh cold Cargo builds never run inside a lease or `lease_build` shim) and `chrome-webgpu` through `thrum mcp` `start` `{"target": "chrome-webgpu"}` so a live headless WebGPU tab always submits frames. Every completed cold, warm and loop row measures its outer elapsed wait to the verified submitted `picture` (or structured diagnostic for `diagnosis`, or verified playable export for `presentation`); intermediate sub-stages the public tool does not stamp stay `not_measured` with a reason (and the owning module named in `LOG.md`), adding no stamp to another module's code here. `scripts/iteration_bench.py` is the driver and stays as the module's tooling.

## WP2 Restore, capture and simulation speed are measured, and the largest avoidable wait is named with its owner

Brief label B2. After `BENCHMARKS` WP1, `PLAY-REVIEW` WP3, `PLAYTEST` WP1.

## WP3 Editing is as fast with a bake queued, running, interrupted or stuck as with baking off

Brief label I9. After `LIGHT-BAKING` WP1, `BENCHMARKS` WP1.

## WP4 One portable scene is measured in Thrum and in one peer engine

Brief label B3. After `GAME-SDK` WP122, `PLAY-REVIEW` WP5.

## WP5 Fresh agents make the same change in Thrum and in a peer from public docs

Brief label B4. After `BENCHMARKS` WP4, `PLAY-REVIEW` WP4.

## WP6 One route is compared on Apple tile, portable Metal and Chrome, through heat and low memory

Brief label U6. After `GAME-SDK` WP123, `APPLE-PRESENTATION` WP11.

## WP7 A real bake is chosen for one scene and rejected for another from measured gain, on the Mac and in Chrome

Brief label I13. After `BENCHMARKS` WP3, `CONTENT-LOOP` WP30, `PLAY-REVIEW` WP7.

## WP8 Physics is timed empty, asleep, in a pile and in dense joints at rising loads

Brief label H30. After `PLAYTEST` WP9, `SESSION` WP11.
