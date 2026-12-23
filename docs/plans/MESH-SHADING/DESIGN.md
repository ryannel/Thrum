# Mesh shading: cooked meshes culled and drawn by Metal's mesh stages

MESH-SHADING is a second way to draw a placed cooked mesh on an Apple GPU. The GPU decides which small pieces of the
mesh can be seen and draws only those, from one command. It is meant to look the same as the ordinary path. It is off
unless a launch and a scene both ask for it, because on the one Mac measured it was slower. It stays as a working path
to measure again on new hardware or a new wgpu.

General terms are in [the glossary](../GLOSSARY.md). [COOKED-DRAW](../COOKED-DRAW/DESIGN.md) owns the ordinary paths and
everything the two share. Code paths are inside `crates/thrum-asset-gpu/src/` unless they begin with a folder from the
repository root.

## The shape

A **meshlet** is a piece of a cooked mesh with at most 64 vertices and 124 triangles, and a bounding sphere and cone.
The cooker makes them for every mesh. wgpu calls Metal's object stage the task stage.

- **`mesh_stages.rs`** makes the pipelines, binds each mesh and decides whether a mesh fits the device's limits.
- **`mesh_stages.wgsl`** is the forward stage, `mesh_stage_shadow.wgsl` the Sun caster, and `mesh_stage_streams.wgsl`
  the mesh data they read.
- **`thrum-render/src/capabilities/hardware.rs`** in `crates/` asks the device for the stages.

### A frame

1. For each placement the CPU records one mesh draw.
2. Each object workgroup takes 64 meshlets and tests them with the function the compute cull uses (`meshlet_cull.wgsl`).
   It starts one mesh workgroup for each survivor.
3. The mesh stage reads the cooked streams as storage and makes the vertices with the vertex path's own function,
   `cooked_vertex_at`. The scene's fragment shader runs unchanged.
4. Each Sun map does the same with position only. It tests the map's view and not the cone, because a caster draws both
   faces.

There is no compute cull, no draw for each meshlet and no index buffer read on this path. The index buffer stays
resident for the fallback.

### Who owns each kind of state

| State | Owner |
|---|---|
| Whether the device has the stages, and why not | `DeviceCapabilities` |
| Which path was asked for | `CookedConfig::draw_path` |
| Which path drew, why it fell back, and which meshes were left out | `CookedStats` |
| The meshlets' storage | `CookedAssets`, uploaded only when this path is selected |

## Turning it on

Three things must agree, and the valley scene's launch setting arranges all of them:

```sh
cargo run --locked -p thrum-cook -- cook examples/v1-game/assets/showcase tmp/v1-valley
THRUM_ASSET_STORE=tmp/v1-valley THRUM_SCENE=valley THRUM_MESH_STAGES=on \
  cargo run --release --locked -p v1-game
```

1. **The device enables them.** A launch names `mesh-stages` in `THRUM_HARDWARE`, or passes a `HardwareRequest`. As
   written it is required, and a device without it is refused by name. `mesh-stages?` is a wish and never fails a
   launch.
2. **The recipe is Apple tile.** The host calls `with_preferred_recipe(Recipe::AppleTile)` when the stages were enabled.
   A named `THRUM_RECIPE` wins over that.
3. **The scene asks.** It sets `draw_path` to `CookedDrawPath::MeshStages` before the content is prepared.

Then read `CookedStats`. `draw_path` is `MeshStages` when it worked and `mesh_stage_draws` is above zero. Otherwise
`draw_fallback` says why. In `examples/v1-game/src/`, `apply_mesh_stages_opt_in` in `main.rs` does the first two and
`window_cooked_path` in `window.rs` the third.

## Decisions that bind

### Nothing selects it by itself
`Auto` never picks this path, and no list of machines turns it on. On an Apple M3 Max (30 GPU cores, macOS 26.6.2,
December 2026) the valley route was timed on both paths under the same shared load, both on Apple tile:

- At 1920×1080 the timed passes took about 2.0 ms longer with the stages, or 36%. Nearly all of it was in the Sun's
  shadow passes, about 20 a frame.
- At 1280×720 the runs differed among themselves by more than the paths did.
- The CPU took the same time, although 691 draws became 3.
- It cost 380 KB more memory.

So fewer draws did not buy a faster frame. To make it a default, time it on a quiet machine with the recipe held fixed,
and compare the pictures.

### A request always draws something
A missing feature, the portable recipe or a pipeline that fails to build falls back to the ordinary path and says so. A
mesh that exceeds a storage or dispatch limit falls back alone, and `mesh_stage_exclusions` names the mesh and the limit
(`exclusion` in `mesh_stages.rs`). Refusing the scene lost because nobody should lose the picture to an experiment.

### One cull rule and one vertex function
Both paths include the same shader text for them. Two copies would drift, and the drift would show as a missing piece at
the edge of the screen.

### The view is bound again beside the mesh
wgpu 30's Metal backend reads the wrong buffer when vertex, fragment, compute and mesh stages share a group. So the
stages read the view's uniform from group 4, which only they use, with no extra upload. Using the scene's own view group
was tried and failed (`Layout` in `mesh_stages.rs`).

### A material hook compiles for both paths together
One request makes the indexed and the mesh-stage pipeline from the same hooked source, and both are accepted or refused.
Otherwise a fallback mesh would wear the old material beside a new one (`material.rs`).

### Entities stay on the indexed path
Entities already get a test for each instance on the GPU. The stages would have to earn their place there, and the
measurement above gives no reason to start.

## Rules that must hold

- The stages name no material and no light of their own. A surface change belongs in the scene's fragment shader.
- A launch that does not ask gets no mesh stages, and a scene that does not ask uploads no meshlet storage.
- Culling changes no pixel. `examples/v1-game/tests/mesh_stage_gpu`, built with `draw-probe`, demands equal bytes with
  the cull on and off, in the picture and in the Sun's maps. The Sun's maps need the cooked valley, so only
  `scripts/mesh_stage_proof.py` runs that part.
- The same script compares the two paths and saves the differences to look at. The Rust tests only save those pictures,
  so they pass whatever the paths draw. No ordinary check runs the script. Triangle edges can differ, for [the reason
  COOKED-DRAW gives](../COOKED-DRAW/DESIGN.md#paths-are-compared-at-the-same-split).

## Known limits

- **macOS and Metal only.** Chrome has no mesh stages, and no iPhone has run this.
- **Rigid placements with named textures only.** Models with their own materials, plants, skins and secondary views use
  the ordinary path. Surfaces with detail levels are refused with it.
- **wgpu marks the feature experimental**, so an upgrade can break it.
