# Culling: drawing only the instances that can be seen

CULLING lets a scene hold a hundred thousand objects and pay for the ones on screen. The GPU tests every instance
against the camera's view and, if asked, against what is hidden behind nearer objects, then draws the survivors with
indirect draws. The picture is the same as if everything had been drawn. The Sun's shadow passes get the same treatment
with their own volumes, so an object behind the player still casts a shadow into view.

This page is about **instances**: the entities a scene draws from its instance page. Cooked placements are culled in
`thrum-asset-gpu`, one meshlet at a time ([COOKED-DRAW](../COOKED-DRAW/DESIGN.md),
[MESH-SHADING](../MESH-SHADING/DESIGN.md)). A model from a file casts its solid parts into a Sun layer as one draw, and
its cutout parts each with their own. Nothing is in both. Terms are in [the glossary](../GLOSSARY.md). Paths are
inside `crates/thrum-render/src/` unless they start with `crates/` or `examples/`.

## The shape

`SyntheticScene::camera_culling` asks for a `CullMode` (`visibility.rs`):

- **Direct** draws every active instance, in slot order. It is the default, and the oracle the other two are held to.
- **Frustum** drops instances outside the camera's view.
- **Occlusion** also drops those hidden behind others.

`CullingSelection::resolve` (`synthetic/camera_culling.rs`) decides once, when the scene is prepared, from the device's
capability record. With no indirect execution, no compute or no record, it falls back to Direct and says why in a
`CullingReason`. The mode is then fixed for that prepared scene.

### A frame with Frustum

`visibility.wgsl` runs three compute steps: count the visible instances per group, turn counts into offsets, and
scatter instance numbers into a list. The order of slots is kept. The forward pass issues one indexed indirect draw per
bucket.

### A frame with Occlusion

1. **Prepass list.** Slots in view that were visible last frame.
2. **Depth prepass.** That list is drawn into a private depth texture.
3. **Pyramid.** Each level keeps the farthest depth of the level below, as `r32float` (`visibility/pyramid.wgsl`).
4. **Final cull.** Every slot is tested against the frustum and the pyramid. This writes the draw list and next frame's
   last-visible bits.
5. **Forward** draws the final list, in slot order, into its own cleared depth.

The last-visible bits only choose the occluders. A wrong bit costs time and never a pixel, so a camera cut, a reused
slot or a resize needs no special care. The bits are a history pair that moves only with a submitted frame, so a capture
or a dropped frame leaves them alone.

### Buckets

A scene that selects meshes takes the bucket route (`synthetic/buckets.rs`, `mesh_route.rs`, `mesh_arena.rs`). A bucket
is one mesh with one pipeline class: ordinary, mirrored or two-sided. The CPU alone decides an instance's bucket, from
the mesh it chose and the sign of its transform. Each bucket owns a segment of the list, aligned to 256 slots so that
WebGPU can bind it at a dynamic offset and every draw starts at instance zero. Ten thousand instances of fifty meshes
are fifty draws. A scene with no meshes draws one shared cube.

### Who owns what

The scene's prepared resources own the lists, arguments, pyramid and bits. The world owns which slots are active. The
view record owns the camera. `CullingCounts` (`synthetic/camera_culling/stats.rs`) gives active, drawn and prepass
counts, and how many casters the Sun's layers were given in all. It is read back without holding up a frame, so it is
absent when it isn't ready. Direct reports none.

## Decisions that bind

### The picture equals Direct

A culled mode may only remove instances that win no pixel. That makes correctness checkable by comparing bytes, and
lets a scene change mode without an art review. `crates/thrum-render/tests/visibility.rs` and
`tests/visibility_buckets/` compare modes through cuts, slot reuse, dropped frames, resizes and device loss.
`tests/culling_temporal.rs` does so over a jitter cycle. The prepass, both culls and forward read one view record, so
all of them see the same jitter. On the bucket route the oracle is Direct in bucket order.

### Forward draws the whole final list again

The first version drew last frame's visible set in colour, then added what the second test found. It lost, because when
two surfaces have equal depth, the first one drawn wins, so the split gave those pixels to the wrong surface: 3,216 of
them in the tie test. Now the prepass writes depth only and forward keeps Direct's order. The cost is drawing the
occluders' vertices twice. A slot-ID target, a depth bias and drawing the late set first were costed and not taken.

Reprojecting last frame's depth to test against also lost. It can hide something that has just come into view.

### Depth tolerance

The vertex shader and the cull compute a box's depth by different routes, so they round differently. The test must
never hide a box because of that. `visibility/occlusion.wgsl` adds a bound on the rounding of both routes plus ten
units in the last place of the depth, and treats equal as visible. The box's footprint on screen is widened only when
its error passes a quarter of a pyramid texel. `visibility/occlusion_reference.rs` holds the same sums in Rust, and
`gpu_slack_matches_the_reference_at_its_boundary` and `gpu_footprint_widening_matches_the_reference` keep the two
together. The bound is derived, not tuned, but four of the ten units are an untested allowance for the
rasteriser's own interpolation. With no bound, a mesh face lying on its own bounds loses pixels it shares with a wall.

### Sun casters are culled against the Sun's own volumes

On the bucket route, in a culled mode, each Sun pass has its own list, tested against the volume that pass covers
(`visibility/casters.rs`). Using the camera's list would delete the shadows of everything off screen
(`offscreen_sun_casters_still_shadow_visible_receivers`). A lamp's shadow map is traced with rays, which find what is
near them by themselves, so it draws no casters.

### The mode is chosen per scene by measurement

Occlusion costs a second vertex pass and a pyramid. It pays when meshes are heavy and much is hidden. On a mixed-mesh
field at 1080p, paired runs on the Mac (13 November 2026, the machine busy) gave a median GPU frame of 60.5 ms for
Frustum and 52.2 ms for Occlusion behind cover, and nearly the same time for both in the open. On 12-triangle cubes
Occlusion is about 0.3 ms dearer. So the proving ground uses Occlusion for its mixed-mesh field and Frustum for the cube
field and the valley (`examples/v1-game/src/host.rs`). `THRUM_CULLING` overrides it at launch.

A 3D scene of the SDK uses Frustum (`crates/thrum/src/game/play/hosted/solids.rs`), so that its cost follows what the
player sees: `solids_out_of_sight_are_not_drawn` holds the camera to what it sees and the Sun's layers to a fraction of
what the scene holds. It has a price where everything is in view: the Sun's lists are three small dispatches for each of
its layers, one after another, about 0.15 ms of an M3 Max. One dispatch for all the layers would take most of that back.
Occlusion needs a second pass over what is near, and was no faster in the SDK's own scenes (24 December 2026).

wgpu checks every indirect record on the graphics chip, in a compute pass of its own before each render pass that draws
from one. That kept the Sun's layers and the forward pass from overlapping, and cost a small yard 0.4 ms and a street of
12 lamps 0.8 ms, with 0.4 ms of the processor. `capabilities::metal_instance` leaves the checks out of a build without
debug assertions, because every record is in range before it reaches the chip: the engine writes them all, from its own
mesh table or from the ranges `MeshUpload::new` lays over a cooked mesh, which refuses a file that doesn't add up. A new
source of records needs the same check on the processor. Tests keep wgpu's own.

### Opaque surfaces keep their own edges

Metal can merge neighbouring triangles, and a pixel on the shared edge then takes its derivatives from the
neighbour. Whether that happens depends on what else is drawn, so texture filtering on an edge changed between modes and
between runs. Every opaque entry therefore writes `sample_mask` with all bits set
(`synthetic/forward/opaque_output.wgsl`, `synthetic/secondary.wgsl`, `synthetic/raytrace/ambient_receiver.wgsl`). It has
to be a written output.

Written as it stands, the mask would turn off hidden-surface removal on Apple GPUs, and every layer behind a surface would
be shaded. In a bare test on an M3 Max (22 December 2026), 16 opaque layers cost 0.45 ms plain and 6.81 ms with the mask.
A fragment entry that reads barycentric coordinates and feeds them to its output kept the edges for 0.44 ms. So where the
device offers barycentric coordinates, `DeviceSite::create_module` takes the mask out of the parsed shader and puts that
read in (`shaders/covered_edges.rs`). It happens there because WGSL would need the extra input in every opaque entry and
in every shader a game writes. Other backends keep the mask, and so does a cooked Metal library, which was compiled from
the WGSL as it stands.

The fault shows only when other work loads the GPU, and not on every run, so a clean run proves nothing. A sure test
draws one quad as one draw and again as two: without a correction the pixels on the diagonal differ
(`a_quad_in_one_draw_equals_it_in_two_at_every_pixel`). The quad has to be a strip or indexed, because Metal merges only
triangles that share a vertex. Metal's shader validation hides the fault, and a counter in the fragment shader switches
hidden-surface removal off by itself. An opaque shader that can discard, as every plant's does, loses hidden-surface
removal with or without the mask.

What failed: passing explicit gradients (it changed thousands of reference pixels and the edge still varied),
interpolating per sample (still wrong by a pixel), and writing depth (stable, but it makes the depth test late).

## Rules that must hold

- **A list index is not an identity.** Last-visible bits are keyed by logical slot. Keying them by position in the list
  broke when buckets moved.
- **The prepass uses the forward pass's winding and positions**, class by class
  (`the_depth_prepass_writes_the_forward_depth_of_the_same_list`). The position output in `synthetic.wgsl` is
  `@invariant`; without it the two pipelines may round differently.
- **The cull trusts the mesh's bounds.** `world_bounds` in `visibility.wgsl` moves the mesh's box by the
  instance's transform, as the vertex shader does. A vertex shader that bends or displaces a mesh past its box makes
  visible objects vanish, so widen the bounds in the same change. The Sun's cull shares the box.
- **At most 3,072 buckets** (`MAX_BUCKETS`, `shader_constants.rs`). A scene is admitted by what it could need: three
  for each mesh it can draw, or one for each slot if that is fewer. More is refused when the scene is prepared.
- **Eight storage buffers per shader stage** is WebGPU's portable limit, and the bucket kernels are at the edge of it.
  Check the count before adding a binding.
- **A test asserts the mode that was prepared**, as well as the image. A silent fallback to Direct always matches
  Direct.

## Known limits

- A scene without selected meshes draws every caster in every Sun pass, whatever its mode.
- Culling doesn't pick a level of detail or cull parts of an instanced mesh. Cooked placements and instances don't hide
  each other.
- The iOS simulator has no indirect execution, so it runs Direct. Judge culling cost on a device.
- Second cameras use frustum, clip plane and size tests, never occlusion ([SCENE-VIEWS](../SCENE-VIEWS/DESIGN.md)).
