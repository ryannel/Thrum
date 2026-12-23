# The proving ground: the valley, the exit scene and what is frozen

`examples/v1-game` is where the engine is tested on a whole picture at once: sky, Sun, clouds, cooked meshes, 10,000
entities, water and plants in one frame, on the Mac and in Chrome. **It is test content, not a game and not a library.**
A player never sees it. Its worth is that it does not change, so a difference in the picture means that the engine
changed.

| You want | Go to |
|---|---|
| To make a game | [the SDK book](../../sdk/README.md) and `examples/starter` |
| The V1 showcase game | `v1-game` in the games repository, checked with `python3 scripts/game_gate.py v1-game` |
| To prove an engine change on a real scene | here |

The game's own review, its pass marks and its comparison between Mac and Chrome live with the game. This page covers
the valley and the exit scene. The forest valley is in [TERRAIN](../TERRAIN/DESIGN.md) and the plant scenes are in
[VEGETATION](../VEGETATION/DESIGN.md). General terms are in [the glossary](../GLOSSARY.md). Paths below are inside
`examples/v1-game/` unless they start with `scripts/`, `crates/` or `.config/`.

## The shape

`THRUM_SCENE` picks what is drawn. `src/content.rs` reads it on the Mac, and the web page has matching parameters.

- **Nothing set** draws the diagnostic grid: 10,000 small entities and local lights.
- **`valley`** adds the cooked dry valley to the grid: one large terrain, a metal sphere and a rock. Its recipe is
  `assets/showcase/scene.json`, read by `src/showcase.rs`.
- **`exit`** is the populated valley. It has its own terrain with a west lookout and a cliff, 8,500 still props and
  1,500 balloons. The layout is `assets/exit/layout.json`, read by `src/exit_scene.rs`.
- **`forest`** and **`vegetation`** are the scenes covered elsewhere.
- **`field`**, **`sprites`**, **`interface`** and **`diagnostic`** need the `proving` feature. Each tests one renderer.

The valley, exit, forest, plant and diagnostic scenes need `THRUM_ASSET_STORE`, a store written by `thrum-cook`, and are
refused without it. The forest also needs `THRUM_FOREST_BINDING`, the folder that holds its `valley.json`. The two 2D
scenes refuse a store (`attach_selected` in `src/content.rs`).

**A stop** is one parameter file, `params/showcase-<name>.params.json`. It holds an hour, a yaw, a pitch and
`world.paused`. There are six: `sunrise`, `noon`, `sunset-clear-sun`, `sunset-sun`, `twilight` and `night-upslope`.

**A route** is a moving camera in `routes/*.json`: keys at ticks, cuts, checkpoints and the cooked store it was made for.

### How content becomes a picture

1. A generator writes glTF, textures and layout into `assets/`, and those files are checked in. The valley's is
   `assets/showcase/generate.py`. The exit scene's is `generate_exit.py` beside it.
2. `thrum-cook` cooks them into a store. The store's root is a hash of all its content. The exit's store is the valley's
   sources with the terrain replaced and the `exit-*` files added (`copy_source` in `scripts/run_v1_showcase.py`).
3. The host steps the world, extracts the entities and draws them with the cooked scene.
4. A capture script records stops or a route. A comparison reads the pictures.

### Who owns each kind of state

| State | Owner |
|---|---|
| Terrain heights | the generator. The Rust code has no height function |
| Where props stand and balloons fly | `assets/exit/layout.json` |
| Entity positions, peers and time | `src/simulation.rs`, on the tick |
| Hour and camera of a stop | its parameter file, and nothing else |
| Exact reference pictures | `tests/fixtures/exact-images/`, listed in `.config/exact-baselines.json` |

## What is frozen

These are read by other modules' checks. Changing one moves pictures or refuses runs elsewhere.

- **The valley's source,** `assets/showcase/`. The registered exact pictures draw it, and every valley route names its
  cooked root. A changed vertex gives a new root.
- **The grid** and the default settings. The valley scene carries both, so a change to either can reach the exact
  pictures.
- **The six stops.** The scripts for frame cost, sky and display use the same files.
- **The routes.** A route names a cooked root and generation, because a route flown over other ground proves nothing. The
  runner scripts and tests refuse another root. **The game itself checks only the generation**, and any fresh store is
  generation 1, so a hand-launched route can fly over the wrong ground unnoticed (`src/window/capture/scene/route.rs`).

If you must change the valley's terrain, these move together, in one landing:

1. `generate.py` writes the valley, its `surface-field.bin` for ground fog, and `scene.json`.
2. `assets/rain/generate.py` rebuilds the rain patch, which lies on the valley's triangles.
3. `generate_exit.py --write-terrain --write-layout` rebuilds the exit, whose terrain starts from the valley's.
4. Cook both. Each route that names an old valley or exit root takes the new one.
5. Refresh the exact pictures. `./dev slow exact-images` compares them byte for byte on Metal and in Chrome.

`./dev check` refuses an edit to a reference picture or a comparison script until its entry in
`.config/exact-baselines.json` has a new `pin` and a new `refresh` reason. Commit the edit first, because the pin is
taken from the commit (`guard` in `scripts/exact_baselines.py`). Never widen a comparison to make a change pass.

New work goes in a new scene or behind a launch setting that is off by default.

## Decisions that bind

**The exit scene is new content beside the valley.** Populating the valley itself would have moved every exact picture.
So the exit has its own terrain and store, and shares the camera, the hours and the code. Its generator checks that the
ground seen from the shared camera, and along the route, matches the valley to within 1 mm.

**Only the generator knows the ground's height.** Props are placed from the shipped triangles, and the result is data. A
height function in Rust would be a second copy that slowly disagrees. `generate_exit.py` refuses props that float,
props on the camera's path, balloons that come within 12 m of the ground or the cliff on their loop, new land that covers
the setting Sun, and any file that does not regenerate byte for byte.

**Balloons follow closed loops as a function of the tick** (`Drift::at`). With a constant velocity they leave the
valley. A loop looks the same after an hour as after a minute, and a replay needs no extra state. Balloons were chosen
because the published tick carries position and not rotation, so a mover that turns would look wrong.
`tests/exit_scene.rs` checks a corrected replay against a straight run, bit for bit.

**Props are entity rows, not placed meshes.** Each prop picks one of five rows in `assets/exit/entity-rows.json`, so one
instanced route draws all 10,000. Entities have no detail levels, so the triangle count of a prop is the way to control
cost, and the generator enforces a budget.

**Culling must not change the picture.** `python3 scripts/run_v1_showcase.py culling` flies a route in each culling mode
and compares it with drawing everything. On the Mac it compares every frame on both recipes, and in Chrome the
checkpoints. The valley uses `Frustum`. It moves to `Occlusion` only if two paired runs win both behind cover and in the
open (`valley_default_culling` in `src/host.rs`).

**Mac and Chrome must see the same moment.** The `moving` command compares camera, hour and phase bit for bit at every
tick, then the checkpoint pictures on a coarse 32 by 18 grid. Pixels cannot match across targets, but state can. It also
runs bad inputs that must fail, because a check that never fails proves nothing.

## Commands

`scripts/run_v1_showcase.py` serves both the proving ground and the game, which is easy to miss.

- **Run here:** `culling`, `moving`, `reconstruction`, and `frames --check-cost`.
- **Forwarded to the game:** `mac`, `chrome`, `layout`, `check`, `exit`, `motion`, `culling --exit` and other `frames`.

So a pass from `check` or `exit` says nothing about the content in this folder. The exit scene here is held by
`tests/exit_scene.rs` and `tests/exit_scene_gpu.rs`. To check its generator, run
`python3 examples/v1-game/assets/showcase/generate_exit.py` from the repository root. With no arguments it changes no
asset. It builds a small Rust example to learn where the Sun is.

## Tried and failed

- **A bright band along the lookout's edge at sunset.** One 20 m strip of triangles covered the edge, and its far
  normals belonged to the drop beyond. Shading smeared sunlight across flat ground. Lowering the shelf moved the band,
  and flat normals in the shader added a second one. The fix is in the mesh: extra rows at the edge and split normals, one
  for each side (`terrain_axes` and `terrain` in `generate.py`). Expect the same wherever a mesh turns sharply between
  distant rows.
- **Area-weighted normals on the uneven grid.** They gave ribs under a low Sun. The generator takes slopes from the
  height samples instead (`heightfield_normal`).
- **A sunrise stop with the Sun behind the ridge.** Nothing could cast a shadow, so the stop tested nothing. It sits at
  6.32 h, when the props are in sunlight.
- **Rock shaped by hand-written formulas.** Each repair held in the view it was tuned for and gave itself away in the
  next, as straight ramps, pointed mounds or thin plates. The cliff now uses a scanned boulder's geometry
  (`assets/exit/rock_sections.py`), and the standing rocks have a texture. The banks of the wash are still formula.

## Known limits

- **There are two copies of the exit scene,** here and in the games repository. Nothing compares them.
- **No check in this repository runs `generate_exit.py`,** so a hand edit to the layout is not caught.
- **The package is named `v1-game`** and so is the real game. Its scripts and types say "game" throughout.
- **It draws through the engine's internal host,** not the SDK. It shows that the renderer works, and nothing about
  whether a game maker can get the same picture.
