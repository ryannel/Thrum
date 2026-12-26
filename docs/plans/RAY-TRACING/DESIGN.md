# Ray tracing: shadows, occlusion and light found by a ray

Ray queries let a scene ask the real geometry what a shadow map or the screen can only guess. A game gets a Sun shadow
that is sharp at any distance and softens with the gap to what cast it, lamps that do not shine through walls, contact
shade from things the camera cannot see, and the rays that feed
[the probe volume](../LIGHTING/DESIGN.md#the-probe-volume). Each is asked for separately, and each has a stated fallback
when the device or scene cannot trace. The probes' rays need no such hardware:
[a shader traces them](#without-the-hardware-two-trees-in-a-shader) where there is none, so light bounces in Chrome too.

[Turn ray tracing on](../../RAY-TRACING.md) holds the launch variables, the quality settings and the fallback table.
General terms are in [the glossary](../GLOSSARY.md). Paths are inside `crates/thrum-render/src/`;
`raytrace/` stands for `synthetic/raytrace/`.

## The shape

**A scene asks, preparation answers.** `SyntheticScene` carries the requests: `sun_shadow_method`, `sun_penumbra`,
`lamp_shadows`, `ambient_occlusion`, `global_illumination`, `ray_structure` and `ray_hit_radiance`. When a scene is
prepared, `capabilities.rs` gives one `RayStructureSelection` for all of them. A frame never asks the device again.

**One structure describes the scene** (`synthetic/raytrace.rs`). Each mesh has a mesh structure (wgpu's BLAS), built
from the buffers it is drawn from when it arrives or is edited. One scene structure (the TLAS) places them.
`synthetic/scene_source.rs` puts the ray code into the light step by editing its text, which
[can fail silently](../LIGHTING/DESIGN.md#rules-for-a-new-lighting-term). A device without ray queries keeps two trees
of its own instead, for the light at a hit alone.

**Five users read it.** All but the last answer in the light step, the forward pass that shades opaque surfaces.

| User | Files, in `raytrace/` unless it says | Rays |
|---|---|---|
| Hard Sun | `sun.wgsl` | one a fragment, inline |
| Soft Sun | `soft.rs`, `soft_visibility.wgsl`, `soft_forward.wgsl` | one a fragment inline, one a pixel in compute, more at edges |
| Lamps | `trace.wgsl` in `synthetic/lamp_shadows/` | one a texel of a map round each lamp, in compute |
| Ambient occlusion | `ambient.rs`, `ambient_*.wgsl` | one a pixel at half extent, in compute |
| Light at a hit | `hit_radiance.rs`, `hit_radiance.wgsl`, `batch.rs` | the probe volume's batch |

### A frame

1. The `RayStructureBuild` pass writes one instance for each entity at the pose this frame draws, asks every
   contribution for its placements through `ray_instances`, and rebuilds the scene structure whole.
2. The probe volume traces its batch, if the scene has one: the step of this picture, or all those that fill it
   where it holds no light yet.
3. Compute traces the maps round the lamps that are due one.
4. The light step shades. Hard Sun traces here, lamps read their maps, and soft Sun and occlusion read what the last frame
   published.
5. After the opaque pass, compute traces and filters this frame's Sun and occlusion for the next frame to read. When
   both run they share one trace pass, `combined_visibility.wgsl`.

### Who owns each kind of state

| State | Owner |
|---|---|
| What was asked and what it became | the prepared scene: `shadow_selection` for Sun and lamps, `resolved_look` for occlusion and bounced light |
| Mesh structures of scene meshes | `synthetic/raytrace.rs` |
| Mesh structures of cooked meshes | `thrum-asset-gpu/src/ray_mesh.rs` |
| Scene structure and motion classes | `synthetic/raytrace.rs` |
| The trees a shader traces | `raytrace/compute.rs`, with the shapes of cooked meshes from `thrum-asset-gpu/src/ray_mesh.rs` |
| Sun and occlusion history | `raytrace/soft.rs`, `raytrace/ambient.rs` |
| Colours and triangle normals at a hit | `HitTable` in `raytrace/hit_radiance.rs` |

None of it exists in a scene that asks for no ray effect. `tests/ray_structure_absent_gpu.rs` proves that such a scene
draws the same bytes.

## Decisions that bind

### Hardware features at launch

wgpu calls ray queries experimental, so a launch must name them: `ray-query` is required and refuses the launch when
missing, `ray-query?` is preferred. A preferred name the device cannot give is dropped, and the device opened once more
without it (`capabilities/hardware.rs`, `capabilities/device.rs`). The standard look prefers ray queries and never
requires them.

The hardware's rays need the Apple tile recipe. A host with ray queries therefore prefers that recipe
(`prefer_apple_tile_with`), and an explicit `THRUM_RECIPE` still wins. The portable recipe never asks the hardware, even
on a device that could, and traces its probes' rays in a shader. Choosing by adapter name was rejected: it says nothing
about whether the path wins.

### Scene preparation and fallback

A request becomes one of: enabled, not requested, missing ray query, unsupported recipe, unsupported contribution, or
preparation failed. The fallbacks are Sun rays to shadow maps, soft Sun to maps as well, traced occlusion to
screen-space occlusion of the same radius, the probes' rays to a shader's and then the probes to the screen bounce, lamp
maps to drawn ones, and light at a hit to off.

Preparation builds a complete candidate and installs it only if every part succeeded. If anything fails it tries once
more without rays, so a scene that could draw never fails for a ray effect (`runtime/preparation.rs`).

**A contribution draws with the scene it was built for**, because a half-replaced scene would draw one surface with rays
and the next with maps. One that returns `true` from `supports_candidate_preparation` builds from a shared borrow in
`prepare_candidate`, so it is ready with the candidate and nothing changes on screen if either fails. The default is
`false`: such a contribution is rebuilt in place once the traced scene is installed, and if that fails the scene is
prepared again without rays and keeps the contribution's name and its error (`FrameHost::resolved_look`). A wrapper around
a contribution must forward every hook, the defaulted ones too.

### What goes into the structure

- **Contributions offer everything that casts, off camera or not.** Culling to the view would let a shadow vanish when
  its caster leaves the screen. The offer carries an instance mask: casts a shadow, occludes ambient light, seen by hit
  rays (`contribution.rs`).
- **The scene structure is rebuilt every frame, not refitted.** Instances come, go and move, and a rebuild keeps tracing
  quality steady. It uses the fast-build setting; mesh structures use fast-trace, because they are built once.
- **Cooked meshes offer their finest level**, whatever level the camera draws (`thrum-asset-gpu/src/draw.rs`). A shadow
  then does not change when the drawn level does.
- **A scene mesh still on its way holds its place with an empty mask**, so arrival changes no identity.
- **There is one scene structure, not a second for still things**: every ray would have to walk both.
- **Motion classes use the upper five mask bits.** Class *k* means some point of the caster's box moved at least 1 cm ×
  2ᵏ since the last tick or the last drawn frame, whichever is further, turning included. The soft Sun uses them to find
  where a mover has outrun its stored shadow. Only entities carry them, so the soft edge of a moving mesh that a
  contribution offers can trail.

### Where a ray starts

A shadow ray starts **8 floating-point steps** off the surface, along the normal. The step is that of the largest of the
coordinates, the distance to the camera when the position came from depth, and 1 km (`raytrace/shadows.wgsl`). A fixed
distance is either too small far from the origin or wide enough near it to step through a thin caster. The published
offset of 256 steps (Wächter and Binder) lost because at 10 km it is 0.25 m and steps over near casters. A caster closer
than about four times the lift can still be missed: 2 mm within 1 km, 3 cm at 10 km. The shadow ray from a hit starts 64
steps off, because a point at the end of a long ray is less exact.

### The terminator on a rounded mesh

A coarse sphere's shading normal can face the Sun while its triangle faces away. A plain ray then hits the sphere's own
far side and draws the triangles as black teeth along the edge of the light. Only in that band, a fragment is granted
one passage through its own body: the ray may leave through the far face of the same instance if by then it has climbed
no more than 21 times the gap between the flat triangle and the curve its normals describe. The irregular rock needed
20. Anything it meets afterwards blocks, a second face of the same mesh included. The rule is written twice, in
`raytrace/sun.wgsl` for the hard Sun and in `soft_forward.wgsl`, which adds a limit of its own. Change both.

Do not skip near hits by their facing alone, which erased a thin sheet joined to the body. Do not shift the origin to
the smooth surface, which needs vertex normals a later pass does not have. `tests/ray_shadow_band_gpu.rs` holds the
cases.

### Soft Sun: a ray to the disc, remembered

One ray a pixel goes to a random point on the Sun's disc. The result is noisy, so history gathers it: each texel keeps
its last samples as bits, up to the settle length in frames. A value counts as settled when the rays of a 17 × 17
neighbourhood all agree. The light step reads the last frame's published answer at the place the surface was.

**A stored answer alone draws a moving shadow one frame late.** So the light step casts its own ray to the Sun's centre
and uses the stored value only inside an edge:

- with no matching history, or with a settled neighbourhood, the centre ray decides;
- in a soft edge the stored value decides, but four rays to the rim of the disc check it, and if all agree with the
  centre the edge has moved on;
- where a mover has outrun its edge, the fresh share of the rays replaces the stored one.

Two values are stored, with and without the terminator's passage, or a panel joined to a rounded body loses its soft
edge. A Sun direction more than 30° under the triangle (the dive limit) gathers no history, so its edge stays hard.

### Lamps: a small map each

The 32 lamps that matter most from the camera each have a map: 512 texels square, every direction from the lamp folded on
to it, each texel the distance to the first caster in reach (`synthetic/lamp_shadows.rs`). The light step reads it over
three texels and compares each with the plane of the surface it lights, in that texel's own direction, so an edge is soft
and no surface shades itself (`lamp_shadows/seen.wgsl`):

- **A texel that sees something nearer than what shades the point is no sign of light.** Past the edge of a wall it looks
  into the next room, and beside a book it looks at the front of the same book.
- **A texel to the side has to be nearer than a wall that light grazes would be.** Otherwise every door set back in its
  frame, and every corner, is drawn with a dark line.
- **The edge runs a third of the filter into the lit side.** At half of it, whatever lay beside a frame, a book or a strip
  of wallpaper was dark for a texel or two, and a room by one lamp looked drawn round in ink.

Compute traces the maps. Rays start where they leave the box that the lamp's own body fills (`SyntheticPointLight::body`),
so that body casts no shadow of its own light and a wall beside a long lamp still does. Rays meet no person, cloth or tree
in the wind, because their shapes change with every picture. Those are drawn as below, only round the lamps that are due
and that they are in reach of, and the nearer of the ray and the drawing is kept (`lamp_shadows/faces.rs`). A street
without people draws nothing. The other way is to skin each of them in compute and build a ray structure of it for every
picture, near a lamp or not: worth it once reflections or bounced light want people too.

**Whoever carries a lamp does not shade it.** The picture says which rows and copies are somebody who carries a lamp, or are
attached to them (`PictureRows::of_carrier`, `ModelInstance::of_carrier`), and `SyntheticPointLight::carried` names the
upright cylinder that a lamp's own carrier stands in. What is said to be carried and has its origin there, or within 30 cm
of the flame, is left out of the lamp's drawing. The trace gets those things by their numbers in the ray scene, and a ray
goes on through them, up to eight times. A wall is never said to be carried, wherever its origin is. A carried lamp is also softened: its light falls as 1/(d² + 0.7²) and the glint it makes is as wide as such a
lamp would be. What is drawn in the hand takes its light from where the flame is drawn, and reads no map.

A new lamp's map is traced before its first picture. After that the `lamp maps` setting, four by default, says how many
are traced again for each picture: the two that matter most, then lamps that moved, then those that have
waited longest for how near they are, because a shadow that waits moves in steps. A map is read from where
it was traced, so a lamp that waits its turn keeps the shadow it had. A lamp past the 32 lights the surface unshadowed.

**Without rays the same maps are drawn** (`lamp_shadows/drawn.rs`), so both devices draw one edge. The casters round a lamp
that is due are drawn on the six faces of a cube, all in one depth image, and compute folds the faces into the map.

- **The maps are in a storage buffer** with the lamps they belong to. The forward pass of a portable device already fills
  the 16 images and 12 uniform buffers that WebGPU promises when it is wet and cloudy.
- **A map whose surroundings stand still is not drawn again.** The CPU keeps a hash of the casters round each lamp. After
  a change it draws four more pictures' worth, because one of them may never be submitted.
- **A contribution that casts is drawn for every lamp that is due** through `draw_lamp_shadow`, since nothing says when what
  it draws has moved.
- **A mirror or another secondary view reads no lamp maps**, traced or drawn.

### Ambient occlusion by ray

The ray is no longer than the request's radius, so the traced and screen-space methods mean the same thing and one can
stand in for the other. Its result scales indirect light only, through
[the occlusion loss](../LIGHTING/DESIGN.md#each-direction-is-answered-once). It trades detail for reach: half extent and
filtered, but it sees blockers off the screen and behind others. Where none of the four nearest stored values lies on
the surface, a pixel takes the closest in depth around it before it assumes open sky, or contacts sparkle along
silhouettes.

### Light at a hit

`hit_radiance.wgsl` shades the point a ray meets: base colour and emission, a triangle's flat normal, the Sun with its
own shadow ray, cloud shade, indirect light, and the air along the ray once. It is made for light that gets averaged, so
it leaves out textures, normal maps and roughness. The sixteen lamps that matter most from the camera light it, each past
one ray. A cooked mesh shows one mean colour and no emission, and an instance that offers no colour shows mid-grey.

Indirect light at a hit comes from the probes when the scene has them, else from the sky. `RayBatch`
(`raytrace/batch.rs`) takes a buffer of rays and returns light and distance, whoever traces them. The probe volume is its
only user, and each ray's lamp light is spread over
[the patch it stands for](../LIGHTING/DESIGN.md#the-probe-volume). A miss returns the
sky, or the land below the horizon. A back face returns black and says so, which is how a probe learns that it is inside
a wall. Shader code that contributions write may ask for the same function by returning `true` from
`requests_ray_hit_radiance`; only tests do.

### Without the hardware: two trees in a shader

Chrome offers no ray queries, nor do older iPhones and many PCs. There the probes' rays go down **a hierarchy of boxes in
a compute shader** (`raytrace/compute/trace.wgsl`): one tree over the things in the scene, and one over the triangles of
each mesh, which is made once however many things share it. Everything after the hit is the same code as with the
hardware, so the two light a room alike: the cases in `synthetic/tests/probe_volume_gpu.rs` run on both and agree to four
decimals.

- **Most things need no triangles.** A mesh that fills a box, a ball, a tube, a cone or a dome is traced by a formula,
  whatever made it (`compute/shape.rs`), and a capsule is a tube and two domes. A level made of the SDK's shapes is
  therefore ready when its boxes are sorted, and a ray meets the true face of a wall of 15 cm.
- **What rests and what moves have a tree each** (`compute/things.rs`). A door that swings costs a new tree over what
  moves, not over the level. Things that have kept still for 60 pictures go back to those that rest, once there are 64 of
  them or an eighth of the scene.
- **Each solid is grown by a tenth of a millimetre**, and a triangle takes a ray that passes its edge by as little. Two
  walls that share an edge leave no crack for a ray to see the sky through.
- **The tracer knows nothing of light.** It answers what a ray meets first and whether anything is in its way. A
  reflection that leaves the screen, a Sun without maps or a tool's question could ask the same trees. None does yet.
- **It never holds the device.** A ray takes no more than 4,096 steps, so a fault in a tree costs a wrong ray and not a
  page that hangs.
- **Models share what one buffer of the device holds**, which in Chrome is 128 MB or 2.7 million triangles. A model past
  those stops no ray.

**Why this one won.** The choice was judged by an SDK room's own walls of 15 cm, by a door that opens, by somebody who
walks, and by what has to be ready when a level loads or a rule adds a wall.

| Way | Thin walls | A door, a walker | Ready at load | |
|---|---|---|---|---|
| Hierarchy of boxes (in part, Crytek's Neon Noir) | exact | the mover's own box | a sort | taken |
| Distance field of each mesh, merged round the camera (Unreal's software Lumen) | lost below about 10 cm, and a hollow room needs its walls apart | the field is merged again where it moved | a field for each mesh, baked in the editor | an SDK game has no editor to bake in |
| Voxels or a distance field round the camera (Godot's SDFGI, Enlisted) | a wall thinner than a voxel leaks or is fattened | movers are left out, or the voxels round them are filled again | the whole field, on the graphics chip | the leaks are what the probes were tuned to stop |
| Radiance cascades, surfels | whatever their own tracer gives | the same | the same | they replace the probes, not the tracer |

A field's rays cost the same whatever the scene holds, where a tree's grow with the logarithm of its pieces. That would
decide for the field in a forest of millions of triangles. The scenes here hold thousands of things. In Chrome on an M3
Max, a picture's 128,000 rays take 0.2 ms in a room or a yard, 0.45 ms among 5,000 pieces, 0.6 ms among 2,000 bodies
that all move and 1.8 ms over a land of 1 km. The whole of the bounced light adds 0.7 to 1.3 ms, and 2.2 ms with those
bodies (1920 by 1080, 24 and 25 December 2026). A page opens as soon as without it, in 2.0 s the first time: the tracer
takes Chrome 0.5 s to compile, beside its other pipelines.

## Rules that must hold

- **A fallback is byte-identical to the scene that never asked** (`tests/ray_shadow_selection_gpu.rs`,
  `tests/ray_request_gpu.rs`).
- **Occlusion never touches direct light** (`tests/ray_ambient_only_gpu.rs`).
- **With traced Sun, the cascades are drawn only for another reader**: the air's view volume, or a Sun path through
  water (`cascade_casters` in `synthetic.rs`). The top-down caster heights are still drawn, for the air
  (`tests/ray_shadow_passes_gpu.rs`).
- **Quality settings change no allocation** and say what history they void (`tests/ray_quality_knobs_gpu.rs`). The code
  reads each by its position in the list, so a new one goes at the end.
- **The governor turns traced occlusion off first and the penumbra last** (`tests/ray_governor_gpu.rs`): occlusion costs
  most and shows least, and hard edges change every shadow. It never steps the lamp maps, because they cost about 0.1 ms
  each and fewer let a moving shadow lag, and it never changes a method.
- **History is refused after a cut, a reset or a change of depth**, over 2.5% for the Sun and 1.8% for occlusion
  (`tests/ray_soft_history_gpu.rs`).
- **The structure holds the pose that was drawn**, interpolation included (`tests/ray_structure_movers_gpu.rs`).
- **An instance identity stays under 2²⁴**, the width of the hardware field.

To find why a shadow is wrong, look at the structure first. `DisplayOverlay::TracedGeometry` draws the scene by rays
alone and `TracedReflection` shows light at a hit. A proving build of `v1-game` takes them from `THRUM_TRACED_VIEW`, as
`on` and `reflection`.

## Why maps remain the default

The timed passes of a 1080p frame took 23.3 and 23.6 ms with soft traced shadows, against 8.3 and 6.7 ms with maps, two
runs each (M3 Max with 30 GPU cores, on a shared machine). A hard traced Sun took 8.1 ms at 720p, close to maps, so the
penumbra is the cost. The runs are in `tests/fixtures/ray-tracing/opt-in-record.json`, which
`scripts/ray_tracing_cost.py check` guards. A new path becomes the default only by a measured win, so maps stay, and
`Look::standard()` uses rays for the probe volume and the lamps alone.

## What was tried and failed

- **A screen-space mask for shadows, resolved before the light step.** It needs a depth prepass, which is a second pass
  over the geometry on a tile GPU.
- **Soft shadow from history alone.** The whole shadow trailed a moving caster by a frame.
- **A fourth colour target that keeps the Sun's light apart**, so the soft value could be this frame's. Rejected
  unbuilt: it changes every forward pipeline in the engine.
- **One ray for each lamp, from the light step.** A street of twelve lamps cost 20 ms at 1920 × 1080 on an M3 Max, and
  nearly half of that with a limit of no rays: a large fragment shader that holds a ray query is slow before it asks one.
  The maps cost the same scene about 1 ms.
- **Leaving the noise to temporal reconstruction.** It stays as grain: a mid-penumbra ray is wrong half the time.
- **Five fresh rays in place of a stored edge.** A drifting balloon's penumbra became a flickering ring of steps.

## Known limits

- **Skinned characters and plant batches are not in the structure.** `thrum-asset-gpu` offers only rigid cooked meshes,
  and nothing rebuilds a mesh structure as its mesh deforms. Under traced Sun they cast no shadow, and probes do not see
  them. Water is not in it either.
- **Mirrors and other secondary views use shadow maps** whatever the main view uses (`synthetic/secondary.rs`).
- **Coverage is ignored.** Every structure is opaque, so a cooked mesh with cut-out leaves casts the shadow of its
  cards.
- **No `SkyGame` or SDK game can ask for a traced Sun.** It is not in `Look`, and only a host that fills
  `SyntheticScene` itself can set it. In this repository that is `v1-game`.
- **Only the probes ask the shader's trees.** Without ray queries the Sun has maps, lamps have drawn ones and contact
  shade comes from the screen.
- **Preparation waits on the CPU** for the mesh structures to build.
