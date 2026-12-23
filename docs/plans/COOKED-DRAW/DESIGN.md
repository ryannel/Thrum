# Cooked draw: placed models, their materials and what each view leaves out

COOKED-DRAW puts a cooked model in the scene. A game names a model, says where it stands, and gets it lit, shadowed,
reflected and moving correctly with everything else. It draws the crates, rocks, buildings and ground of an engine
scene. It also decides what each view can skip, so a large scene costs what is seen and not what exists.

[CONTENT-LOOP](../CONTENT-LOOP/DESIGN.md) makes the products and switches a new one in. [TERRAIN](../TERRAIN/DESIGN.md)
owns large ground with detail levels, [VEGETATION](../VEGETATION/DESIGN.md) plants, [ANIMATION](../ANIMATION/DESIGN.md)
skins, and [MESH-SHADING](../MESH-SHADING/DESIGN.md) the opt-in Metal path. Entities are drawn by
[CULLING](../CULLING/DESIGN.md), even when their geometry is cooked. Terms are in [the glossary](../GLOSSARY.md). Code
paths are inside `crates/thrum-asset-gpu/src/` unless they begin with a folder from the repository root.

## The shape

**`MeshPlacement`** is one model and one rigid transform (`placement.rs`). `MeshPlacement::model("meshes/crate")` wears
the materials in its own glTF file. `MeshPlacement::new(mesh, texture)` wears textures and factors the caller names.

**`CookedConfig`** holds the store, the placements and the choices for the scene. **`CookedAssets`** is made from it and
attached to the frame host as one scene contribution (`lib.rs`). A bad placement is refused there with a
`PlacementError` that names it.

**`draw.rs`** binds the resident products and records the draws. `draw/main_view.rs` and `lod.rs` decide what the camera
sees, `draw/secondary.rs` serves mirrors and other views, and `draw/model.rs` draws models with their own materials.

**The scene lights it.** Cooked meshes run the scene's own fragment shader, so sun, lamps, shadows, bounced light, haze
and wetness are the same as on every other surface. This module gives that shader factors, textures and a normal.

**`MaterialReload`** replaces the look of cooked meshes with a game's own WGSL function while the game runs
(`material.rs`).

### The draw paths

`CookedDrawPath` says how a mesh reaches the GPU. `Auto` chooses between the first two for each device generation.

| Path | What is recorded for each placement | When |
|---|---|---|
| `Indirect` | a compute pass tests each meshlet and writes one indexed draw for it | the adapter reports indirect execution |
| `Direct` | one indexed draw of the whole mesh, with no cull buffers | anything else, including an unknown adapter |
| `MeshStages` | one mesh-stage draw that culls as it goes | only on request; never chosen by `Auto` |

Meshlets are tested against the view and by a cone that says all their triangles face away (`meshlet_cull.wgsl`).

### A frame

1. Newly loaded content is copied, and a finished publication may switch in.
2. A few plane tests on the CPU decide which placements the main view draws. Ground also picks its detail levels
   (`draw/main_view.rs`, `ground.rs`).
3. On the indirect path, the visible placements' meshlets are culled in compute.
4. Casters are drawn into the Sun's shadow maps, then the forward pass draws the meshes. Mirrors and other views draw
   with their own culling.
5. When the frame is submitted, what it drew becomes the previous frame for motion. A discarded frame changes nothing.

### Who owns each kind of state

| State | Owner |
|---|---|
| Which models exist, their transforms and factors | the game, fixed when `CookedAssets` is made |
| Resident meshes, textures and bind groups | `CookedAssets`, for one device generation |
| The view, light, shadow maps and the fragment shader | `thrum-render` |
| Which hook is accepted | `MaterialReload`; a device replacement compiles it again |
| What was drawn, skipped, refused or fell back | `CookedStats`, written when a frame is submitted |

## Decisions that bind

### An unknown device gets the simple path
A host made from a device alone (`FrameHost::new`) cannot ask whether indirect drawing works. It gets `Direct`, which
every adapter supports. The iOS simulator gets it too, because its adapter lacks indirect execution. Refusing cooked
content there lost because the simple path always works. To test or time the indirect path, build the host with the
adapter's capabilities and check `CookedStats::draw_path`, or you will measure the wrong one. Under `Auto` nothing
explains the choice: `draw_fallback` is set only when a scene asked for a path by name (`resolve` in `lib.rs`).

These also lost as the fallback:

- **Culling meshlets on the CPU** spends frame time on every meshlet and needs a second cull that agrees with the first.
- **Reading GPU visibility back** shows new geometry a frame late, which is a visible hole.
- **One direct draw for each meshlet** is hundreds of draws and culls nothing.

### Paths are compared at the same split
Direct and indirect pictures are not equal byte for byte. On the Apple M3 Max in November 2026, 1,506 pixels differed at
triangle edges, by up to 18 of 255, because the triangles were split into different draws. A single indirect draw of the
whole range matched direct drawing exactly. So `scripts/cooked_draw_parity.py` compares against that full-range
reference and demands equality. A tolerance lost because it can hide a missing meshlet.

### Leaving the view costs a placement nothing but its main-view draw
A placement behind the camera still casts its shadow, shows in mirrors, blocks rays and keeps its motion history. It
returns without a flicker. Only a change of detail level restarts history, because only that changes the shape.
`RigidCulling::Bypassed` turns the test off for a comparison.

The test uses the projection without the sub-pixel jitter and widens its sides. Testing the jittered view lost: an
object on the edge would come and go from frame to frame while the camera stood still.

### Shadow casters draw both faces
A caster draws both faces. Cooked ground is an open sheet, and at a low Sun the faces turned to it are slivers that
leave holes. One-sided casters let light through (`caster_primitive` in `draw.rs`).

### The placement keeps the lighting model
Every mesh goes through the scene's shader, and every option is off at its neutral value. A detail normal has its own
shader entry, so a mesh without one runs the ordinary one. A private shader for cooked meshes lost because each new
light would have to be written twice.

`MeshPlacement::occlusion` and `occlusion_texture` darken ambient light only. Painting the dark into the base colour
also darkens the sunlit side.

### A model wears what its file says
With `MeshPlacement::model`, each part has its own colour, normal, roughness, metalness, occlusion and emission, and may
be cut out or two-sided. The cooker reports whatever the file asks for that Thrum leaves out. Each part is a draw of its
own. Such a model never runs a material hook, takes no detail normal and does not use the mesh stages. The caller can
still tint it.

### Close rock gets its detail in world metres
A named detail normal repeats every `detail_metres_per_repeat` metres from the world's origin, projected along three
axes. It therefore runs across tile joins and stays unstretched on cliffs. It fades out before it would shimmer, and
changes light only: not depth, motion or shadow (`material/detail_normal.wgsl`). Denser texture charts lost. They added
76 MB and still looked soft at walking distance.

The map is a `.linear.png` with green up and blue out of the surface. A flat map must leave the mesh normal exactly as
it was, so the shader subtracts the 8-bit code for flat, 128, and not one half.

### A material hook is a function
A game writes `cooked_surface(surface, at)` in WGSL and returns changed factors. The scene still does the lighting. The
rustdoc of `material.rs` is the guide. The rules that shape it:

- The new pipeline compiles away from the frame. The newest request wins, and it is accepted by the first submitted
  frame that draws a mesh with it. A hook with an error changes nothing and names its own file and line.
- The hook's clock is the world's committed tick times its length, never interpolated. A replay gives the same picture.
- After a device replacement the built-in material draws until the hook has compiled again.
- It reaches rigid meshes and leaf geometry in every view. It does not reach crown impostors or `::model` placements.

A new shader interface for each effect lost: a function of the surface cannot break shadows, motion or culling.

### Cooked draw puts the scene's bindings back
Contributions share one pass, and nothing binds again between them. Cooked materials use a wider group at index 2 than
the scene does. So after its last draw, cooked draw binds a plain scene material there (`draw/scene_group.rs`). Without
that, the next contribution fails validation. It did: a floating craft drawn after a cooked scene.

## Numbers that must hold

| Rule | Where it is held |
|---|---|
| A transform is rigid with one uniform scale, 0.0001 to 10,000 | `placement.rs`, refused in `CookedAssets::new` |
| An origin lies within 1,000 km of the world's origin on each axis | the same |
| View sides are widened by half a pixel, and by at least 1/160 and 1/90 in clip space | `jitter_margin` in `lod.rs` |
| `on_ground` uses real vertices up to 65,536, then the bounding box, which can float a turned mesh | `placement.rs` |
| A detail normal fades between 0.0625 and 0.5625 squared repeats a pixel, and stops 2^24 repeats from the origin | `material/detail_normal.wgsl` |
| Detail levels never combine with `MeshStages` | `CookedAssets::new` |

`CookedStats` is how to see what happened: `draw_path`, `draw_fallback`, `submitted_rigid_meshes`, `culled_rigid_meshes`
and `errors`. With `draw-probe`, `draw_residency` gives bytes. Its `sampled_textures` counts each texture once, however
many meshes use it.

## Known limits

- **Every rigid caster is drawn into every Sun map**, whole, wherever it stands. Only plants, skins and secondary views
  are tested for each map. In a scene of many placements this is the first cost to remove. `draw_shadow` in `draw.rs`
  has each map's volume, and `draw_casters` can test against it. Keep `shadow_bounds` over every caster, because the
  maps are fitted to it: bounds taken after culling would move the shadows. A scene with one ground mesh gains nothing.
- **Nothing hides behind anything.** There is no occlusion test for cooked meshes. A crate behind a wall is drawn.
- **On Metal an indirect mesh is one draw for each meshlet.** wgpu 30 turns the batch into a loop, so hundreds of draws
  are recorded on the CPU.
- **One material hook serves the whole scene.** There are no layered materials and no parameters in a file.
- **Placements do not move.** A moving object is an entity with a cooked row, or a skin.
- **The density volume (`CookedConfig::volume`) is a test picture.** It shows that volumes load. It ignores the scene's
  depth inside its box. Use [CLOUDS](../CLOUDS/DESIGN.md) for weather.
