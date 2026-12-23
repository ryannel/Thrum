# CREATOR plan

Closes gate G6. [Design](DESIGN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md)

## Open for the owner

- Assumption: aim for about 2 s per fast test when run alone on a quiet Mac. The owner can revise this target.
- Assumption: the starter gets a Chrome form now. The G6 decision left it as an owner question and recommended deferring it to G7's page; website demos, and the sea and cloud demo scenes, need a creator's scene in Chrome.
- Assumption: "profiler" in the V1 exit is met by readouts in the demo UI on both targets, fed by the frame host's completed samples and the shells' callback records, not by a separate tool.
- Assumption: the profiler is built after `APPLE-TILE:WP3` and not beside it, so it waits on that module's attended items. The other order has the readouts built now on the positional GPU slots, with the switch added later.
- Assumption: the profiler shows encode and submit as one row, and the frame-callback interval in place of a display interval, because those are what the engine measures. Physical cadence stays with the Mac qualification.
- Assumption: the profiler toggle is off by default, so a kit scene and the V1 window run untimed unless the profiler is on or a frames report was asked for.
- Assumption: a fresh agent's record stays valid after the public documents are edited to remove friction it reported, so the 17 November ziggurat run on `e5de7027e70b` stands for WP3.1; a changed command, file or key on the creator path needs a new run.
- Assumption: G6 closes without the clipping overlay, the shadow-cascade overlay and parameter files as a cooked product, which the G6 decision holds or parks.
- Assumption: `SkyGame` keeps ambient occlusion off until a scene calls `with_ambient_occlusion`, preserving existing starter and kit baselines while letting SDK and showcase games opt into screen-space or ray-traced AO and inspect the resolved method and GPU pass cost in `ProfileWindow` and code.
- Assumption: a game that asks for the quality governor and runs in Chrome is told nothing, because the governor it asked for is Apple's and Chrome never offers it.

## WP1 The starter scene runs in Chrome from one command, with its controls and live asset edits: done

[review](../../../.orchestrate/evidence/CREATOR/WP1-review.md)

## WP2 The demo UI shows where a frame's time goes on Mac and in Chrome: done

[review](../../../.orchestrate/evidence/CREATOR/WP2-review.md)

## WP3 A fresh agent builds a new scene for Mac and Chrome from the public docs alone, and G6 closes

The product, the documents and evidence for all five items exist, and no review found a defect in them
([review 4](../../../.orchestrate/evidence/CREATOR/WP3-review.md)). The 17 November re-plan changed only how WP3.1 and WP3.4 are
proved. It also cleared every item's proof, so claim each item again on the current tip, and change the product
or the documents only where an item is untrue.

WP3.1's fresh agent is the lead's, never you or a subagent of yours. Cite the lead-commissioned ziggurat record in
`.orchestrate/evidence/CREATOR/m3/fresh-lead/` and leave its files as they are. `fresh-session/` and `fresh-refresh/`
beside it hold the folded-sail exercise an earlier builder arranged, which does not count for this item. If you
change a command, file or key on the creator path, end `BLOCKED needs_context` and ask the lead for a new run
from [the brief](../../../.orchestrate/evidence/CREATOR/WP3-fresh-agent-brief.md).

WP3.4 runs through the window driver in `.orchestrate/evidence/CREATOR/m3/`, on the unlocked, awake built-in display.
Batch its setup with the Mac qualification session.

**For the lead.** WP3's reviewer no longer has to be fresh, so start its review like any other. Commission a new
fresh run only when the builder or a review asks for one.

## WP4 Small hot-reload checks prove which material the device draws

Record each original test’s disposition and map its assertions to the retained or replacement tests by
nextest name, including any CPU cases. Use the [design’s prefixes](DESIGN.md#fast-material-hook-regressions)
to include those cases in WP4.1. Record the supplied starting times and each revised case’s solo and batch
times on the Mac, excluding compilation. For the batch, run WP4.1 alongside normal builder work and record the
overlapping build or test activity and the nextest results. Every mapped test passes on the first attempt
under the workspace’s default scheduling and ten-second limit.

These are the cases from the passing `747909d1c` workspace check, with seconds from that run.

- 9.973 s — `v1-game::it cooked_material_gpu::requests_before_the_first_frame_wait_for_the_scene_and_the_newest_draws`
- 6.403 s — `v1-game::it cooked_material_gpu::a_replaced_device_draws_the_last_accepted_hook_and_retires_the_outstanding_reload`
- 6.228 s — `v1-game::it cooked_material_gpu::a_hook_that_writes_non_finite_factors_draws_the_placement_material`

## WP5 A burst of material edits draws the newest hook regardless of compiler scheduling

Move the device proof into WP4's one-rock fixture in `cooked_view_gpu::material_reload`. Retire the
original full-scene burst when the compact case covers both draw paths. Record the selected names,
their first-attempt times and the overlapping builder activity from one focused run under normal load.

## WP6 Control forest weather, hour and time-lapse from either viewer

Keep the Mac panel and scene window visible together for WP6.1 and the DOM controls and canvas together for WP6.2. Record the displayed hour before and after the same-session parameter reload alongside the accepting tick. [Proof and starter references](DESIGN.md#forest-viewer-controls-wp6).

## WP7 SkyGame scenes request ambient occlusion, inspect its method and cost, and ground cooked surfaces with material occlusion on Mac and Chrome

Take [ambient and material occlusion on `SkyGame`](DESIGN.md#ambient-and-material-occlusion-on-skygame-wp7)
behind [round one](../ARCHITECTURE.md#river-bend-priority) and `COOKED-DRAW` WP8 so one builder
edits `crates/thrum-asset-gpu` at a time. Register WP7.1's new device-free `thrum-app` and
`thrum-asset-gpu` test cases as `cpu` rows in `.config/device-tests.tsv`, extend an existing GPU
test case without adding a new workspace device-test entry (including an ordinary greyscale cooked
`*.linear.png` occlusion map verifying direct-Sun roughness/metalness invariance across dry and wet
forward shading), and prove a Thrum-owned `SkyGame` boulder-and-root contact scene in motion and
under direct Sun and shade on Mac Metal (`ScreenSpace` and `Traced`) and hardware Chrome WebGPU
(`ScreenSpace` and `Traced -> ScreenSpace` fallback reporting), keeping `SkyGame::frame_timing_demand()`
at `None` so profiler-off browser runs submit zero timestamp queries. Keep private diagnostic inputs
out of qualification and Git.

## WP8 The iPhone build lints clean again with SkyGame's ambient occlusion in the tree

Main is broken until this merges: the `cross-target` main check fails on `b37f0fe18`. Its iPhone lint
(`cargo clippy -p thrum-app -p thrum-engine -p v1-game-ios`, warnings denied, for `aarch64-apple-ios`
and `aarch64-apple-ios-sim`) reports dead code in `crates/thrum-app/src/sky/ambient.rs`, added by WP7
in `9cefe8412`: `TRACED_HARDWARE`, `TRACED_APPLE_TILE`, `prefers_traced`, and
`AmbientOcclusionObserver::prepared` and `completed`. Their only callers in `sky.rs` are compiled for
macOS, wasm32 or tests, and the iPhone compiles the `sky` module without them. Nothing else in that
run failed. The iPhone gets no ambient-occlusion behaviour from this work package; it only compiles
clean. No merge check compiles the iPhone configuration, so run WP8.1 yourself before you merge.

## WP9 A creator can separate exclusive, shared and missing GPU time by system

After GAME-SDK WP85. Use the [completed sample](DESIGN.md#system-costs-wp9). Name the renderer CPU cases with `pass_ownership` and the shared profiler cases with `system_cost_rows`.

## WP10 A contribution with no declarations or asks leaves the compiled scene graph unchanged while keeping GPU system attribution

Main is broken until this merges: the `gpu-tests` main check fails on `thrum-render::scene_view_absent_gpu declarations_and_asks_leave_the_default_shader_and_main_frame_unchanged` (`crates/thrum-render/tests/scene_view_absent_gpu.rs:208`) from `11709ef7a` because `CompiledPass` inside `CompiledGraph` stores per-contribution `PassOwners`, marking `Opaque` and the 20 Sun shadow and horizon-height passes `unknown: true` when `Observer::new(0)` is attached. Keep `CompiledGraph` free of per-contribution timing ownership state ([design](DESIGN.md#system-costs-wp9)) and resolve participating `PassOwners` into timing-slot reservation across 3D (including `ForwardIdentity`) and 2D (`SpriteTarget`) timed passes without editing `crates/thrum-render/tests/support.rs` or hiding fields in `Debug`. Register any new CPU test case as `cpu` in `.config/device-tests.tsv`, add zero device-requiring tests, and run WP10.1 before merging because `./dev check` runs no GPU tests.

## WP11 A Mac game that asks for the quality governor gets it, or is told why not

Later than the first release. [What is wrong, the rule and the lines a game is told](DESIGN.md#asking-for-the-recipe).

WP11.3 needs a game that wraps `SkyGame`. `GameProbe` in `crates/thrum-app/tests/game_contract.rs` is one that forwards none of the three methods. A
wrapper can also return `WindowDeviceFault::HideAppleTileFacts` to stand in for a Mac that can't run the recipe. A program written only for these
launches is evidence and stays out of the tree.

`scripts/ray_tracing_proof.py` and `scripts/mesh_stage_proof.py` read the window's frames report by field, so keep the fields it has. The
water example's README says the governor needs `THRUM_RECIPE=apple-tile`, which this work package makes untrue.

No merge check compiles the iPhone configuration, and WP7 broke it from `crates/thrum-app/src/sky`, so run `bash scripts/check_cross_target.sh` before you merge.
