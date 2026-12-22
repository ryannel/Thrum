# BENCHMARKS plan

How long a change takes to become playable and what a scene costs, measured in runs that can be compared.
[Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics) ·
[the brief](../../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md), whose label each work package below carries

Before any work package, read [Mechanisms](DESIGN.md#mechanisms) and the "Not built" list of [the scope](DESIGN.md#purpose-and-scope).

## Open for the user

- Assumption: no figure here is a target or a gate. The brief's timings (a parameter within 100 ms, a rule within a second, 1,000 times realtime) are questions a record answers.
- Assumption: runs are taken while builders work and record the load. WP10 is the one exception: it pauses the others for one short sitting, because a release's speed can't be read off a busy Mac.
- Assumption: a comparison with another engine is published only by the owner.

## WP1 The wait between an idea and a playable change is timed stage by stage, cold and warm, for a parameter, a material, a rule, a shader and an asset

Brief label B1. `tools/thrum-cli/tests/dev_cost.rs` and `change_and_see.rs` show the promotion stamps `reload` and `experiment` already report, and `GATE-TIME`'s load measure is in `tools/xtask`. Build `thrum-cli` with `THRUM_SOURCE_URL` pointing at this checkout's Git repository so `thrum new` pins scratch games to the local revision offline; drive `mac-metal` through `thrum mcp` `start` `{"target": "offscreen"}` (live `Metal` adapter with `fallback` false, taking no background display lease so fresh cold Cargo builds never run inside a lease or `lease_build` shim) and `chrome-webgpu` through `thrum mcp` `start` `{"target": "chrome-webgpu"}` so a live headless WebGPU tab always submits frames. Every completed cold, warm and loop row measures its outer elapsed wait to the verified submitted `picture` (or structured diagnostic for `diagnosis`, or verified playable export for `presentation`); intermediate sub-stages the public tool does not stamp stay `not_measured` with a reason (and the owning module named in `LOG.md`), adding no stamp to another module's code here. `scripts/iteration_bench.py` is the driver and stays as the module's tooling.

## WP9 One command says which of two versions draws faster, or that it cannot tell

First, ahead of everything else in [the north star](../NORTH-STAR.md)'s list, and kept to what the first speed fixes need. [Design](DESIGN.md#6-two-versions-in-turns-wp9). The
lab's method and tables are in `.orchestrate/evidence/CLOUDS/crossing-light/lab/pairs/README.md` with its two archives. Get two
programs taking turns on the GPU before polishing the report, because that is the part nobody has shown. If a millisecond can't be told
apart after three tries at different loads, end `BLOCKED` with the figures and don't enlarge the added work: the rules of the waiting
modules rest on it. Leave `scripts/valley_cost.py` and `scripts/water_cost.py` reading as they do, because `RIVERS` WP18 records with the first.

## WP10 What the first release costs to draw is on record from a quiet Mac, with its largest costs named

The one quiet run the design allows. [Design](DESIGN.md#7-the-release-scenes-on-a-quiet-mac-wp10). Prepare every binary, page
and script while others work, then measure in one short sitting. River Bend's program is
`factory/scripts/grove/thrum-game` under `/Users/ryannel/Workspace/valley-showcase/.grove/runtime`. Read there and write only in `tmp/`. Before
asking for the sitting, run every scene and all six switches once beside the other builders. If the copy can't be built or doesn't draw
the project's scene, end `BLOCKED` then, saying what broke. Keep the copy's patch in the evidence folder, for the valley project to take if it wants.
The lake and the boat are the pages of `SHOWCASE` WP19 if it has landed, and otherwise the walks of `examples/water` they are made from. The
record says which, and the same command can measure the pages later.

## WP2 Restore, capture and simulation speed are measured, and the largest avoidable wait is named with its owner

Brief label B2. `PLAYTEST` WP1 provides the course game in `examples/helm-course` and headless multi-worker trials in `crates/thrum-playtest`, `PLAY-REVIEW` WP1 to WP3 provide durable takes, markers and matched-still, fixed-playback and realtime views in `crates/thrum-review` and `tools/thrum-cli/src/review/`, and `T2-CAPTURE` WP0 and WP1 provide offscreen Metal and Chrome submitted frame and time records. Stage an isolated scratch copy of `examples/helm-course` pinned to this checkout so takes, restores, edits and negative equivalence controls leave the repository working tree clean. Touch only `BENCHMARKS`-owned files (`crates/thrum-bench`, `scripts/iteration_bench.py` and, if needed under `GAME-SDK` WP119's command table, `tools/thrum-cli/src/bench/`): run the live alternating baseline-versus-candidate bottleneck-removal trial and negative controls inside `BENCHMARKS`'s own driver and scratch workflow, and record the largest avoidable engine or tool wait with its stage, measured share, owning module and bounded change proposal in the evidence report and `docs/plans/BENCHMARKS/LOG.md` without editing another module's code.

## WP3 Editing is as fast with a bake queued, running, interrupted or stuck as with baking off

Brief label I9. `LIGHT-BAKING` WP1 provides the out-of-process job service and stand-in controlled worker in `crates/thrum-lightbake` (`scripts/bake_isolation.py` shows how it is started and stopped with signals), while chunk-boundary foreground-signal yielding on the lightmap worker enters in `LIGHT-BAKING` WP3.4 and public bake commands and tool signals enter in `LIGHT-BAKING` WP6 (`tools/thrum-cli/src/bake/`), which waits on WP3. Leave `crates/thrum-lightbake` untouched so concurrent `LIGHT-BAKING` work packages do not collide, and add no Cargo dependency (normal, build or dev) on `thrum-lightbake` from `thrum-bench` or any other workspace package so `.config/architecture.toml` and `LIGHT-BAKING` WP1.3's reverse-dependency guard continue to pass. Drive foreground creation, saves, active play and captures strictly through `thrum` and `thrum mcp` (`offscreen` on `mac-metal`, `chrome-webgpu` in Chrome); drive `LIGHT-BAKING` WP1's job service and stand-in worker out-of-process (via its CLI or a temporary out-of-workspace helper binary compiled in `tmp/` and cleaned up at closeout) for `queued`, `interrupted` and `stuck` (`SIGSTOP`); and use `BENCHMARKS`'s controlled-worker harness both for `active` whenever `thrum-lightbake` WP1 does not yet expose `WP3.4`'s foreground-signal hook (asserting foreground activity non-blockingly around the driver's foreground actions without waiting for the worker to pause) and for `competing` (proving contention detection and automatic suspension without modifying `crates/thrum-lightbake`). `--cold-pairs 2` runs two empty-cache cold pairs total per target (one `disabled` versus `active` and one `disabled` versus `stuck`, four cold builds before any bounded load retry) so `chrome-webgpu` stays well inside the 30-minute lock hold limit.

## WP4 One portable scene is measured in Thrum and in one peer engine

Brief label B3. After `GAME-SDK-3D` WP3, `PLAY-REVIEW` WP5.

## WP5 Fresh agents make the same change in Thrum and in a peer from public docs

Brief label B4. After `BENCHMARKS` WP4, `PLAY-REVIEW` WP4.

## WP6 One route is compared on Apple tile, portable Metal and Chrome, through heat and low memory

Brief label U6. After `GAME-SDK-3D` WP9, `APPLE-PRESENTATION` WP11.

## WP7 A real bake is chosen for one scene and rejected for another from measured gain, on the Mac and in Chrome

Brief label I13. After `BENCHMARKS` WP3, `CONTENT-LOOP` WP30, `PLAY-REVIEW` WP7.

## WP8 Physics is timed empty, asleep, in a pile and in dense joints at rising loads

Brief label H30. After `PLAYTEST` WP9, `SESSION` WP11.
