# Scene views: a second camera inside the frame

SCENE-VIEWS lets an effect ask for the opaque scene from another camera and use the picture in the same frame. Still
water uses it to mirror the bank, the trees and the hills, including what is off screen, which a screen-space
reflection can't show. The second picture has the right shadows, lamps, haze and exposure. It costs a second drawing of
the scene, so an effect asks only when it needs to, and a slot nobody asks for draws nothing.

[The effects guide](../../EFFECTS.md#secondary-views) shows how to declare, request and read a view, how to compose a
mirror, and what each control costs. This page says how it works and why. The rules for depth, motion and extra views
are in [C07](../../design/CONTRACTS.md#c07-render-scene-views-and-temporal-data--v2-with-p4v3v4). Terms are in [the
glossary](../GLOSSARY.md). Paths are inside `crates/thrum-render/src/` unless they start with `crates/` or `examples/`.

## The shape

- **`SecondaryViewSlot`** (`contribution/views.rs`) is declared by a contribution before the scene is prepared. It fixes
  the largest size, from a quarter to all of the main extent on each side. A scene holds at most four. Colour
  (`RGBA16Float`, with coverage in alpha) and depth (`Depth32Float`) are allocated then.
- **`SecondaryViewRequest`** is made in `encode_upload` and lasts for that one recording. It holds a camera, an extent,
  an optional clip plane, how the air is treated, up to two Sun cascades with a reach, and a least size in pixels.
- **`SecondaryViewRecord`** (`contribution/views/record.rs`) is the result as shaders see it.
- **`synthetic/secondary.rs`** declares and records the passes.

The users are the water mirrors (`crates/thrum-water/src/optics/mirror.rs`) and the test pool in `examples/mirror`.

### A frame

1. Uploads begin with every slot idle. A contribution asks for the views it wants.
2. Every contribution that opted in gets the list of asked views in `encode_secondary_upload`, with each view's planes
   and Sun layers, and prepares its own draws.
3. Each asked view runs its own culling, Sun cascades, light clusters and aerial volume, then draws the opaque scene.
4. Forward and the later passes run and sample the picture.

### What a view shares and what it owns

| Shared with the main view | Its own |
|---|---|
| Instances, meshes, materials, lamps | Camera record and clip plane |
| Sun, sky tables, cloud shade | Visible lists (`visibility/secondary.rs`) |
| Exposure and the jitter phase | Sun cascades and their caster lists |
| The caster height map and the air shadow heights | Light clusters and aerial volume |

A view has no sky, stars, after-opaque passes, motion or history. It has aerial haze but not the view volume's fog,
which the reader applies on its own stretch. Uncovered pixels have zero alpha, and the effect that reads the view
supplies the sky.

## Decisions that bind

### A view does its own culling and shadows

Reusing the main camera's visible list lost, because a mirror shows things the main camera can't see. Reusing its
cascades lost, because they are fitted to the main view. Preparing a second scene lost, because it would copy every
instance and texture. A cube probe has the wrong parallax for a flat surface. Ray queries aren't available in Chrome.
Drawing the mirror only on alternate frames was ruled out, because it would lag the world it reflects.

A view uses frustum, clip plane and least-size tests. It has no occlusion pass, because it has no history to choose
occluders from. A scene prepared as Direct draws every instance in every view.

### The camera stands on the main camera's vertical

A view's camera may be at any height, facing any way, with any field of view, but its x and z must equal the main
camera's to the bit. Copy them; don't compute them. Otherwise `request` returns `CameraOffVertical` and the slot stays
idle.

The reason is the shared caster height map, which answers hill shadows out to 16 km (`synthetic/shadow.rs`). It is
laid out around the main camera's horizontal position with 32 m texels. Letting a camera elsewhere read it gives wrong
hill shadows, because the march toward the Sun stops where the map ends. A monitor or a portal therefore needs a slot
with a height map of its own, which isn't built. The layout reads the camera's declared position. Recovering the
position from the view matrix failed: rounding could lay out the maps of a camera and its own mirror image 32 m apart.

### The clip plane is a discard in the view's own shader entry

Things below the water must not appear in the mirror. The test is in `synthetic/secondary.wgsl`, so the main pass pays
nothing. An oblique near plane lost because the scene shader decodes ordinary depth. Hardware clip distances are an
optional device feature. Putting the test in every material would charge the main pass on every frame. The discard costs
the view its hidden-surface removal on Apple GPUs.

### Mirrored air starts at the plane

A mirrored camera sits under the water. The haze along its ray is real only after the ray crosses the surface; before
that, the haze belongs to the stretch between the true camera and the water. With `ViewAir::Plane`, which needs a level
plane, the aerial volume is computed for an observer at the plane, and the shader starts each ray where it crosses
(`synthetic/secondary/aerial_ray.wgsl`). The effect that reads the view adds the stretch from the camera once.

The ray is rebuilt from the pixel and the inverse matrix. Interpolated attributes are wrong by metres near the horizon.
Two other methods failed: folding altitudes about the plane gave up to 40 times the true light, and leaving lines
that never cross the plane empty made the horizon 39% too dark.

### A view uses the frame's jitter

The view takes the main view's jitter phase, scaled to its own extent. The reflection is then refined by the same
temporal reconstruction as everything else. Without jitter, edges in a half-size view crawled by 1.95 pixels as they
moved. With it they wander 0.19.

### Sun layers at upload

A contribution must choose what to draw into a Sun cascade before the cascade's depth range is known, since the range
depends on what is drawn. So `sun_layers`, on `ContributionFrame` and `SecondaryViewFrame`, gives each layer's side
planes and texel size at upload (`contribution/sun.rs`). A producer can then skip what is outside or too small. Match a
layer to its later draw by `SunLayerKey`, not by position, because slots and layer counts change between frames.

### Contributions opt in

A contribution's meshes appear in second views only if it returns true from `secondary_views_enabled` and implements the
secondary hooks. An unknown producer would otherwise draw with the main camera's data into the wrong picture. Cooked
meshes and plants opt in (`crates/thrum-asset-gpu/src/draw/secondary.rs`).

## Rules that must hold

- **An idle slot begins no pass**, and a declared slot leaves the main picture and its shaders unchanged
  (`scene_view_absent_gpu.rs`).
- **Read a view only in a frame that asked for it.** The texture keeps old contents otherwise.
- **Asking changes no pipeline or allocation.** A larger extent or more slots needs preparation.
- **Refusals have names.** `SecondaryViewError` covers bad planes, extents, cameras, shadow profiles, too many slots and
  device limits. After a refusal use your fallback. An extent that is too large leaves an earlier request of the same
  upload in force, while a camera off the vertical clears it.
- **The same camera gives the same picture.** A view with the main camera's pose must match the main opaque picture
  (`scene_view_equal_gpu.rs`).

The checks are `crates/thrum-render/tests/scene_view_*.rs` and `synthetic/secondary/tests/`.

## Cost account

Each asked view adds culling, up to two cascades, clusters, an aerial volume and a second opaque draw, all timed under
its own name in `pass_key.rs`. A smaller extent saves fragments only. Vertex cost follows how much of the scene is in
view, so use a nearer far plane and the least size to cut it. Memory is set by the slot's largest extent, whether or
not it is used. The water's mirrors lower their count and extent as the governor steps down.

## Known limits

- The aerial product loses some haze just above the horizon near sea level, in the main view as well as in mirrors. The
  atmosphere owns it.
- Cooked meshes honour the least size only on the indirect draw path.
- A view shows opaque surfaces only. Water, glass and particles don't appear in a mirror.
