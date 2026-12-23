# Lighting: bounced light, glossy reflections and thin translucent surfaces

20 December 2026.
[module list](../ARCHITECTURE.md#track-14-lighting-and-the-camera-as-one-design) ·
[the decision](../../design/decisions/LIGHTING-AND-CAMERA.md), which holds the comparison with Unreal, Unity,
Godot and Bevy for every request and what was rejected.
C04, C06, C07 and C08 in [CONTRACTS](../../design/CONTRACTS.md),
[the hardware-native decision](../../design/decisions/HARDWARE-NATIVE-ENGINE.md),
[the performance policy](../../design/AI-PERFORMANCE.md#performance-investment-from-the-first-design) and
[the owner's bar](../../../ORCHESTRATE.md#what-is-proved-and-how-hard) govern.

## The request

The owner, 20 December 2026, in chat:

> I think we're post V1 already. Let's get GI in now and just start fleshing out and polishing up Thrum. Please
> look at each of these feature requests holistically. Assess what fits in a modern powerful game engine,
> compare it to how unreal and unity or other major engines implement it and build in a cohesive design.
> Rejecting a feature as something the game will need to develop is a viable answer.

Three of the five requests are this module's: local diffuse bounce or probe global illumination behind C08's
indirect-light query; a subsurface or thin-translucent material, leaves included; and glossy screen-space
reflections on wet surfaces and smooth metals. The camera's effects and the scene-luminance meter are
[POST-PROCESS](../POST-PROCESS/DESIGN.md)'s.

**Decided: one new module for the three.** All three change the light step of the forward shader and the light
group's bindings, and move the same exact baselines when selected, so they cannot be built side by side.
`ATMOSPHERE` owns the sky, the Sun and ambient occlusion and keeps them; `RAY-TRACING` owns rays; neither owns
light that arrives from other surfaces, and `ATMOSPHERE`'s remaining work is held with the weather.

## Purpose and scope

| User | Needs | What that requires |
|---|---|---|
| A scene with a doorway and a lamp | A moving door cuts the lamp’s pool and highlight at the sill | Direct lamp visibility in the main view |
| A scene with shade, a room or a forest | Shade tinted where it meets what the Sun strikes; a roof lit from the sunlit ground below; a room lit through its door and darker at the back; nothing glowing through a wall | The indirect-light query answered by a screen-space bounce and a probe volume |
| A scene with wet ground, polished floors or smooth metal | The scene mirrored in them, sharper as they get smoother | The query's glossy answer from the scene's image and local reflections |
| A scene with leaves, cloth, paper or sails | Light through them when the Sun is behind | A second closure of the light step |
| A person choosing quality for a machine | Less of it on a weak machine, all of it on a strong one | Quality settings, presets and governed runtime values |
| A scene that asks for none of it | The frame it has | No pass, texture, binding or shader text |

**Commissioned**, on `mac-metal` and `chrome-webgpu`:

1. The global illumination request and the screen-space bounce, at contact range (WP1).
2. The probe volume, lit by hardware rays on Metal (WP2) and by `RAY-TRACING`'s compute tracer in Chrome (WP5).
3. The thin translucent closure (WP3).
4. Screen-space reflection (WP4).
5. Quality settings, presets, the governor's values, the cost record and the public documentation (WP6).
6. [Direct shadows from point lamps](#lamp-shadows-without-rays-wp8) (WP8), added for the visual battery.
7. [Local reflections without rays](#local-reflections-without-rays-wp20) (WP20), added for the visual battery.

**Not built**, with the reason:

- **A bake that anything waits for.** WP1 to WP6 need no lightmap, baked probe or cooked transfer, and a
  scene lit by them never waits for one. The exclusion of baking was lifted by the owner on 20 December 2026
  ([decision 12](../VISION.md#decisions)): baked and hybrid lighting are optional products that
  [`LIGHT-BAKING`](../LIGHT-BAKING/DESIGN.md) makes apart from the game, sampled here under
  [one rule](#baked-and-hybrid-lighting-wp10-to-wp13).
- **A per-pixel traced final gather, and reflection by ray on opaque surfaces.** The tier above this one on
  Metal. It needs the guide-buffer prepass (C07) and a denoiser. WP9 is a heading for reflections by ray.
- **Thick subsurface scattering** for skin, wax and snow. WP7 is a heading, with
  [the mechanism chosen](#thick-subsurface-wp7-a-heading).
- **Bounce from more than sixteen lamps, or from any lamp off screen without rays.** Lamp clusters belong to the camera's view, so
  a ray's hit is lit by the sixteen lamps that matter most from the camera, each with its shadow ray. A device with no
  rays bounces only what is on screen, through the screen-space gather, because that reads lit colour. Neither counts a lamp's
  own glowing body, whose light the lamp already gives.
- **Bounced light on water, clouds, particles and the air.** A medium and water's own optics read the
  environment as a source (C08), and those modules change nothing here. `ATMOSPHERE` WP32 is a held heading for
  the air.
- **The iPhone simulator**, which proves function for the shells and is not a target for this look.

## Cues

- **Shade has colour.** Where a shaded surface meets a sunlit one, the sunlit one's colour bleeds onto it: shaded
  ground at the foot of a red wall is warmer than at the foot of a grey one (the screen-space bounce). The
  underside of a roof over sunlit ground is lit from below (the probe volume).
- **A room is a room.** Indoors is darker than outdoors, darkest away from the door, and lit by the door's
  light on the floor. Nothing inside is lit by a sky it cannot see, and no light comes through a wall.
- **Smooth things mirror the scene.** A wet road shows the hills above it and the post standing in it; a
  polished floor shows the wall; a rougher surface shows them softer, and a rough one not at all.
- **Thin things pass light.** A leaf between the camera and the Sun glows with its own colour, and a leaf in
  another's shadow does not.
- **Steady.** None of it swims, crawls, trails behind a mover, pops when the camera turns, or pulses as the
  probes update.

Range: the lighting example's courtyard, room and avenue; the proving ground's bare valley and exit scene with
8,500 props and 1,500 movers; every hour from noon to night; render extents from 1280 × 720 to the full screen
under the governor; both of the Mac's recipes and Chrome.

## Research and selection

[The decision](../../design/decisions/LIGHTING-AND-CAMERA.md#each-request-judged) compares the engines. What it
selects, and what was weighed against each:

| Need | Selected | Weighed and left |
|---|---|---|
| Bounce from what is on screen, near where surfaces meet | The horizon search that finds ambient occlusion also reads the lit colour of what blocks each direction (Therrien, Levesque and Gilet 2023; Unity's screen-space GI and Godot's SSIL are the same family) | A separate screen-space ray march with its own denoiser: a second pass over the same depth for the same directions |
| Bounce from what is off screen, and the sky's light indoors | A camera-centred volume of irradiance probes, each lit by a few rays a frame and each holding how far it sees, which keeps light from leaking through walls (Majercik and others 2019 and 2021). Shipped in several games on hardware rays | A surface cache with a final gather (Lumen): the tier above, and not a first step. Baked probes: see the decision. Voxel cones and propagation volumes: older, and they leak |
| Rays where the device has none | A compute tracer over a bounding-volume hierarchy of the scene's ray instances (`RAY-TRACING` WP11), as Snowdrop falls back for Avatar: Frontiers of Pandora | Distance fields cooked for each mesh (Lumen's software path, Godot's SDFGI): a second scene representation with its own cook and its own artefacts. No probes in Chrome: leaves rooms lit by the sky |
| Glossy reflection of the scene | The light step marches the reflected ray through the last submitted frame's depth and takes its colour, as id Tech 6 did in a clustered forward renderer | A pass after opaque with a spatial and temporal resolve (HDRP, Unreal's SSR): it needs normals and roughness for each pixel, which is the guide prepass this design does not build |
| Thin translucent surfaces | A diffuse transmission lobe on the far side of the surface, as glTF's `KHR_materials_diffuse_transmission` defines and Unreal's Two Sided Foliage shades | A wrap-lighting tweak inside the plant shader: it would be one module's trick, with no shadow, lamp or bounce behind it |

## Mechanisms

### The requests, and how each resolves

A scene makes independent requests when it is prepared, beside its ambient occlusion request, and each is off unless
set:

- **Global illumination**: off, `Screen`, or `Probes`.
- **Reflections**: off, or `Screen`.
- **Local reflections** (WP20) with room data and a face size, off unless set.
- The **thin translucent closure** is not a request: a scene composes its text when any material it prepares
  selects it.

Each resolves through one function before any candidate allocates, as
[ambient occlusion does](../ATMOSPHERE/DESIGN.md#ambient-occlusion). `Screen` resolves on every recipe and device.
`Probes` resolves to the probe volume where a ray provider is admitted for the scene (hardware ray queries as
[the radiance at a hit](../RAY-TRACING/DESIGN.md#radiance-at-a-hit-wp8) is admitted, or the compute tracer from
`RAY-TRACING` WP11), and otherwise to `Screen` with the admission's reason. `Probes` includes the screen-space
bounce. A candidate whose probe resources fail to prepare is dropped whole and the scene is prepared at
`Screen`, by the same transaction ambient occlusion uses. The scene reports what was asked, what it resolved to
and why.

A scene that asks for none prepares no pass, texture, binding, pipeline or shader text of this module and
draws the bytes it drew (C04). Every work package holds that with a test.

### The indirect-light query, and each direction answered once

`ambient_irradiance` and `indirect_radiance` already take the world position and the pixel
([the post-V1 decision](../../design/decisions/POST-V1-FOUNDATIONS.md)). This module gives them readers. For a
surface the forward pass shades:

```text
diffuse  = material_occlusion * (open * far_field(position, normal) + bounce(pixel))
glossy   = first available share from ray, screen, local, then environment_reflection * open_sky
```

- `open` is the scene's ambient occlusion value, which the code calls contact, and 1 where a scene selects
  none.
- `material_occlusion` is the material's own, as today. It scales the bounce too, so the bounce does not fill
  a cavity the material darkened.
- `far_field` is the probe volume's irradiance at the position where the scene resolved to `Probes`, and the
  environment's diffuse product by direction where it did not.
- `bounce` is the screen-space bounce, and zero where the scene did not select it.
- `open_sky` is the far field divided by the environment's diffuse product for the same normal, limited to
  one, and 1 without diffuse probes. It dims only the environment left after
  [the glossy weights](#local-reflections-without-rays-wp20).

The rule the split rests on: a blocked direction's light is the blocker's own lit colour, and an open
direction's light is the far field. Occlusion removes exactly the directions the bounce fills, so the bounce
never brightens open ground and never counts twice with the probes.

A ray hit takes `far_field` alone, by position: it has no pixel, no contact and no occlusion loss. `LIGHTING`
WP2 changes the hit's indirect term in `RAY-TRACING`'s function to the composed query, by
[ruling 2 of track 14](../ARCHITECTURE.md#seam-rulings-for-track-14). In a scene without probes that term is
the sky's diffuse light, and the hit returns the bytes it returned.

### Where the query sits in the light step, and the occlusion loss

Since `33d0b7320` on `main` (20 December 2026, by the Codex session working on water, air and weather) every
opaque receiver is shaded through `opaque_radiance`, the water example's hull, dock and shore among them, and
that function evaluates the environment once
([`ATMOSPHERE`'s rule](../ATMOSPHERE/DESIGN.md#ambient-occlusion)). A scene with no
ambient occlusion calls `indirect_radiance`. A scene with screen-space or traced occlusion calls
`ambient_indirect`, which returns `AmbientResponse { indirect, loss }`:

- `indirect` is the indirect light before contact, with the material's occlusion in it. The surface is stored
  with it and it passes through the air with the rest of the surface's light.
- `loss`, the occlusion loss, is the part of `indirect` that contact blocks. It is subtracted after the air,
  scaled by the air's transmission between the surface and the camera.

`ATMOSPHERE` owns both and the subtraction. So in a scene with occlusion the query's `open * far_field`, under
the material's occlusion, is the diffuse part of `indirect - loss`, and `loss` is the only light blocked at
contact that the light step counts. This module's terms compose into that one evaluation, in both functions,
and keep the split:

| Term | Its part in `indirect` | Its part in `loss` |
|---|---|---|
| `far_field` | The probe volume's irradiance where the scene resolved to `Probes`, in place of the environment's diffuse product, at the material's occlusion | The share of that same value that contact blocks |
| `bounce` | Added, at the material's occlusion | None. Contact already removed the directions the bounce fills, and the bounce can be brighter than the far field it stands in for, which a loss bounded by `indirect` cannot express |
| The environment's reflection times `open_sky` | Scaled by `open_sky` | Scaled the same |
| A reflection hit (WP4) or local capture (WP20) | The scene radiance for the share it answers | None for that share. Contact's loss on the glossy term applies to the environment's share |
| The closure's near side (WP3) | Diffuse scaled by `1 - transmission` | Scaled the same |
| The closure's far side, from the query (WP3) | `far_field` at the reversed normal, by the closure's equation | Its share at the same contact value. The gather measures the near side only, and the two sides of a thin surface stand in the same surroundings |
| The closure's far side, from the Sun and the lamps (WP3) | None: it is direct light | None. Contact darkens neither direct light nor emission, as today |

Four rules follow, and each of WP1 to WP4 holds them:

- **`loss` stays inside the far field's terms.** In every channel it is no more than the part of `indirect`
  that came from the far field and the environment's reflection, so the stored colour less the loss never
  takes away bounce or a reflection hit.
- **One evaluation.** No term adds a second copy of the environment terms to a shader. The far side's read
  is one more irradiance lookup inside the evaluation. Two copies lost the WebGPU device in Chrome on the M3
  Max while the coast was prepared, and `scene_source`'s test of `opaque_radiance` holds the rule. A work
  package that changes the environment terms also prepares the water example's `squall.at1270.walk` in
  Chrome once, the case `ATMOSPHERE`'s rule names, as a smoke run.
- **`opaque_radiance` keeps its parameters**, because the water example's shaders call it and are the
  session's files. A caller that selects nothing of this module is unchanged, and one in a scene that selects
  the bounce, the probes or reflections gets them with no edit.
- **One notion of blocked light.** The "transmission" in the comment on `AmbientResponse` is the air's. The
  closure's transmission amount is a different thing: it moves a share of the diffuse light to the far side
  and blocks none. Nothing in this module darkens for contact a second time.

### The screen-space bounce (WP1)

`ATMOSPHERE`'s screen-space occlusion pass searches the depth buffer along a few slices for the horizon in each
direction. The same search reads the frame's lit opaque colour at each sample that blocks, weights it by the
cosine at the receiver and by whether the sample's surface faces the receiver, and accumulates it as a second
output beside the occlusion value. The pass filters it over space and time with the occlusion, at the
occlusion's extent, and the next frame's light step reads it by reprojection, checked against depth, exactly
as it reads occlusion.

- **One gather.** With screen-space occlusion and the bounce both selected, one pass makes both. With the
  bounce and traced or no occlusion, the pass runs for the bounce alone. Neither output changes the other: the
  occlusion value with the bounce on is the value with it off.
- **The reach is contact range.** The gather's taps go at most 96 pixels along the screen and drop blockers
  further than the radius in 3D, so the bounce lives where contact occlusion lives: a soft fringe of colour
  near where two surfaces meet, such as the floor at a sunlit wall's foot or the ground round a prop's base.
  The radius is the occlusion radius where the scene gave one, and the request's own reach otherwise, under the
  same pixel cap. Light carried across metres, such as the underside of a roof lit by the sunlit ground three
  metres below or a room lit through its door, is [the probe volume](#the-probe-volume-wp2-and-wp5-in-chrome)'s.
  Shipped engines split it the same way: Unity's and Unreal's short-range screen-space bounce sits beside probes
  or Lumen for bounce at the scale of a room, and Godot's SSIL beside its probe GI. Longer taps or a second,
  longer search were weighed and left, because the first changes the occlusion value, which must not change with
  the bounce on, and the second searches the same depth twice for the same directions. WP1's builder measured
  the reach on 20 December 2026: about 40 pixels of tinted floor at a red wall's foot from 5 m, the same at a
  reach of 1 m and 2 m.
- **What it reads** is the frame's scene colour after opaque geometry, in the storage scale it was written
  with. A history sample rescales by the ratio of storage scales or resets ([C07](../../design/CONTRACTS.md#c07-render-scene-views-and-temporal-data--v2-with-p4v3v4)).
- **What it cannot see** it does not answer: a blocker off screen, behind another surface or beyond the reach
  contributes occlusion as today, if any, and no colour. That is the level `Screen` is, and why `Probes` exists.

`ATMOSPHERE` keeps the pass in `synthetic/screen_occlusion`, the occlusion value and its method
([ruling 1 of track 14](../ARCHITECTURE.md#seam-rulings-for-track-14)).

### The probe volume (WP2, and WP5 in Chrome)

**The volume.** A few nested grids of probes centred on the camera, each grid twice the spacing of the one
inside it, the innermost spaced at about a metre. Grids scroll in whole cells as the camera moves, so a probe
keeps its place in the world and only the cells that enter are new. Each probe holds irradiance by direction
and the mean and mean square of the distance it sees by direction. Sizes, formats and counts are the
builder's, and the cost account bounds them.

**Lighting a probe.** Each frame a share of the probes sends a fixed number of rays in directions that rotate
by the frame's index. Each ray returns [the radiance at a hit](../RAY-TRACING/DESIGN.md#radiance-at-a-hit-wp8):
the Sun and the nearest lamps under their shadows, the air along the ray, the hit's reflection colour, and the indirect query at the
hit, which is this volume from the last update. A miss returns the sky's radiance in the ray's direction, with
the scene's ground colour below the horizon. It never returns the environment's diffuse product, which is
already averaged over a hemisphere and which the probe would average again. Every ray provider returns the
same light for a miss. `raytrace/batch.wgsl` returns the diffuse product today, and [`ATMOSPHERE`
WP33](../ATMOSPHERE/DESIGN.md#the-ground-below-the-horizon) changes it. A probe blends
the new rays into what it holds, faster when what it sees has changed. So light bounces once more each update
with no second mechanism, a change in the Sun or the weather arrives over a few frames, and a probe inside a
closed room converges to dark.

**Reading it.** The light step takes the eight probes round the position, in the finest grid that contains it,
and weights each by distance, by facing, and by the visibility test: a probe whose stored distances say the
point is behind something it sees contributes little. The position is offset along the normal and toward the
camera first. Between grids the answer blends over the outer cell. A probe found inside geometry, by its rays
mostly meeting back faces, is moved off or switched off. [Majercik and others (2021)](https://jcgt.org/published/0010/02/01/)
cover relocation, probe states and scrolling grids.

**Rays, by provider.** The volume asks for a batch of rays and the radiance at each hit, and does not know who
answers. On a device generation with ray queries, on a recipe that lists ray effects, hardware answers. From
`RAY-TRACING` WP11 the compute tracer answers elsewhere, Chrome included. The capability registry selects, the
same probe tests run against both, and hardware is the path where both run
([ruling 3 of track 14](../ARCHITECTURE.md#seam-rulings-for-track-14)).

**Determinism and time.** Ray directions and the share of probes updated are functions of the frame's index and
the probe's cell, never of the clock, so a `fixed` capture repeats byte for byte. Nothing a game reads comes
from a probe.

**Lifecycle.** A camera cut, a teleport further than the innermost grid, a replaced device or a restored
timeline resets the volume, and the first frames after it answer from the environment's diffuse product blended
toward the probes as they fill, never from black. A discarded frame commits no update. A world held still
keeps updating toward the same answer. Entered cells start from the grid outside them.

**Check that it can work.** Four grids of 24 × 12 × 24 probes are 27,648 probes. An eighth of them at 64 rays
is 221,000 rays a frame, against the 921,600 that `RAY-TRACING` WP8.1 measured as a ray for every pixel at
1280 × 720. At 8 × 8 irradiance texels and 16 × 16 distance texels a probe, the volume holds about 40 MB at half
precision. Both are the starting point the builder measures and trims, and neither is a bound here.

### The thin translucent closure (WP3)

A material selects one closure. The second closure adds two values to the surface: a **transmission amount**
in [0, 1] and a **transmission colour**. The light step then adds, for the Sun, each lamp and the indirect
query, the diffuse light arriving on the far side:

```text
through = transmission * transmission_colour * base / pi * E_far
```

where `E_far` is the irradiance on the reversed normal: the Sun's by the cosine at the reversed normal under
the Sun's visibility at the surface, each lamp's likewise, and the query's `far_field` at the reversed normal.
The near side's diffuse term is scaled by `1 - transmission`, so the surface never returns more than it
receives. Specular is unchanged. The Sun's visibility for the far side is asked at the same point with the
receiver offset toward the Sun, so a leaf does not shadow its own back.
[The occlusion loss](#where-the-query-sits-in-the-light-step-and-the-occlusion-loss) says which of these terms
contact darkens.

- **Where the values come from.** For a cooked surface, a placement's transmission amount and colour and
  `CookedSurface.transmission` from a `cooked_surface` hook follow the same route as
  `MeshPlacement::occlusion` and `CookedSurface.occlusion`
  ([ruling 4 of track 14](../ARCHITECTURE.md#seam-rulings-for-track-14)). For the scene's own material
  records, two fields of the record. A value of zero is the first closure exactly.
- **What it serves.** Leaves, grass, petals, cloth, paper, sails, lampshades and thin ears: surfaces thin
  enough that light leaving the back left the front at the same place.
- **What composes it.** A scene in which no prepared material selects the closure composes no text for it and
  draws the bytes it drew.

`VEGETATION` adopts it for its plant families in a work package of its own, which a later planner writes,
because a builder is at work in that module today.

### Screen-space reflection (WP4)

In the light step, for a surface whose roughness is under the level's limit, the reflected ray is marched
through the last submitted frame's depth, in that frame's screen space, from the surface's reprojected
position. A hit takes that frame's scene colour, rescaled between storage scales, and replaces the environment's
reflection product for the glossy term, with the surface's own Fresnel and split-sum weight as today. The
answer fades to the next provider (environment alone without WP20) near the screen's edge, where the hit faces away, where the march ends
behind a surface, where the surface or the hit moved too far between the frames, and as roughness rises to the
limit. A rougher surface jitters the ray within its lobe by the frame's index and the pixel, and reconstruction
gathers it.

- **What is kept from the last frame**: its scene colour and depth at render extent, one copy a view, owned
  here and lent to any module that asks. A cut or a reset drops them and the frame answers locally where covered,
  otherwise from the environment.
- **Wet ground and puddled roads need no change.** `PUDDLES`' wetness lowers roughness in the surface step
  (C08), and the query answers by the roughness it is given. Standing water keeps its own optics.
- **Levels**: the roughness limit and the march's step count. Mirror-smooth water, a planar mirror and
  reflection by ray stay the better answers where a scene has them, and the query takes the first that
  answers.

### Local reflections without rays (WP20)

**The missing view.** In [Metal](../../../.orchestrate/evidence/CLOUDS/player-battery/store-after-wp4/metal.mp4)
and [Chrome](../../../.orchestrate/evidence/CLOUDS/player-battery/store-after-wp4/chrome.mp4) at
`73c0bf9d7`, 10–15 s into `player.store`, the shelf sphere carries a blue sky, bright Sun and a horizon
of bare ground under a solid roof. The top should turn through plaster and the bottom through floor,
shelf and crates. Daylight belongs in the door and high west opening. WP4 cannot see behind the player.
WP2 and WP5 can darken a miss but cannot put the missing shelf there. Build on WP4's glossy query,
with either or both diffuse methods absent. No dependency on WP2, WP5, WP8, WP9 or a bake.

**Choice.** Use box-projected reflection probes. [Unreal's Reflection Environment](https://dev.epicgames.com/documentation/en-us/unreal-engine/reflection-environment?application_version=4.27)
shows why small captures fit rooms and why a nearby object can fill too much of a box. Take the
separate projection and influence volumes and on-demand refresh from
[Unity HDRP](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@14.0/manual/Reflection-Probe.html).
A flat mirror needs a view per plane and cannot cover a sphere. A cube fixed at infinity makes the
door slide with the receiver. In [Remember Me, page 70, lower image](https://seblagarde.wordpress.com/wp-content/uploads/2013/08/gdce13_lagarde_harduin_light.pdf#page=70)
the tilted shiny panel picks up the opposite wall's green and gold divisions in place of the displaced
bright strip above. Match that sense of place. Small errors in furniture depth are acceptable. A second
door, sky through plaster or a room turning with the camera fails.

**Who supplies the room.** The scene author or generator places one or two probes through the sky kit
(ruling 6). Give each a stable identity, a capture point in clear air inside a room box aligned to the
walls, and an influence region for receivers in that room. Use finite, positive extents and an orthonormal
frame. Split an L at its elbow. Keep the point clear of the receiver and large props. Put the storeroom
box at the inner faces (`x = ±4`, `y = 0..3`, `z = −15..−9` approximately). Leave the west opening and
the door cut out of the **geometry**, even though the projection box has six faces.

- Supply a small set of opaque triangles or solid boxes for the capture from the same scene description
  as the visible placements. Use actual dimensions, transforms and base colours of the shell, door,
  floor, shelf, crate stacks and posts. Include the adjoining room or courtyard visible through the gaps.
  Share source values and revisions, including the presented door pose. A scene may simplify detail.
  Omit the reflecting prop itself and transient actors. An off-camera prop must survive main-view culling.
  The example builds both draws from the same placement data. No painted cube, inferred walls from bounds,
  readback, duplicate game state or dependency on a ray mesh.
- LIGHTING rasterizes those surfaces from the point, six square 90° faces with depth, no jitter,
  in the frame graph before main opaque. Use a lightweight diffuse capture with scene base colour,
  emission, environment diffuse and current local light sources in world space, independent of eye
  clusters. For these small rooms sum only lamps whose range reaches the captured geometry.
  Omit direct Sun in this approximation to avoid lighting through the roof. Fill uncovered samples from the scene's disk-free outdoor environment in that direction.
  Store linear HDR radiance at a common documented scale, undo it on read, apply view exposure and air
  once in the main view. No recursive gloss, camera effects, screen history or separate Sun disk.
  The main view retains direct Sun and lamp visibility. Check a surviving pinpoint separately with
  direct light isolated. Never mask a direct-light defect by dimming the entire reflection.
- These are private light products. C07 secondary views require a camera on the eye's vertical and
  have four slots. Use neither those slots nor a change to that contract. No changes to cooked formats,
  contribution interfaces, water optics, source environment products or the signature of `opaque_radiance`.

**Validity and work.** Prepare the pool once per device and setting. Draw and filter every requested cube
before first use, including after device replacement. Cache across frame slots and camera cuts. Keep the
per-room key over placement, capture inputs and revisions, light state, resolution and device generation.
Refresh both sides affected by a moving door before that picture samples them. Invalidate stale WP4 hits
across a changed opening (a cut of reflection history on those frames suffices). Do the same for a moved
wall or replaced capture geometry. Relight on a lamp edit, sky change or time jump. For a running clock
coalesce small changes against the last capture, refreshing at 0.5° of accumulated Sun travel or sooner
if brightness visibly steps, with a final refresh on settling. Camera motion, pre-exposure and unchanged
inputs fire no update. Publish all six faces and roughness levels together, in submission order. A skipped
or abandoned submission cannot commit a key. On removal or slot reuse discard the old identity.
Reuse scratch serially. Avoid a frame of sky at entry and a stale slit of daylight on closure.
Share the capture across views of the same scene and device. An edit arriving mid-refresh belongs to
the next submitted pose. Each picture uses one lighting and geometry snapshot.

**Projection and crossing.** Transform the shaded world point and reflected direction into each covering
box. Take the first forward exit plane (minimum positive distance to a face in the direction of travel,
ignoring parallel axes). Sample toward that exit point **from the capture point** in cube coordinates.
Use the surface's unjittered reflection for this lookup. Keep boundary points finite by clamping the
origin just inside. Filter across face edges with progressively wider GGX lobes and interpolate levels by
the existing roughness convention. Roughness that ends WP4's march still has a blurred local answer.

Inside a room give its probe full coverage up to solid walls. For adjacent rooms author a short overlap
only in the open passage. Clip it to the clear aperture at the presented pose. Across that band use
`1 − smoothstep(t)` and `smoothstep(t)` for normalized distance t from the first end to the second.
Project each independently, clamping the origin to its own box within the band. Elsewhere choose the
containing room, including either side of a closed wall. Accept two overlapping regions only with a
declared transition. At an outdoor exit taper coverage on the outdoor side only. Use surface position
per fragment, never object origin, camera membership or draw order. A floor spanning both rooms must
agree with a moving sphere. No dip to the sky at the middle.

**One answer.** Use the [query above](#the-indirect-light-query-and-each-direction-answered-once) in
both ambient variants. WP9 gets first refusal for a valid glossy ray hit when it exists. Today that
weight is zero. WP4 gets the remaining share at its existing confidence, including its edge, motion and
roughness fades. Resolve what is left locally, then from the environment. Skip a provider with no share.
For confidences r, s and total local coverage l in [0,1], the weights are

```text
ray         r
screen      (1-r) s
local       (1-r) (1-s) l                  split between the two probes above
environment (1-r) (1-s) (1-l)             multiply only this radiance by open_sky
```

A miss, cut screen history or unavailable provider has zero confidence. Black captured geometry is
a valid answer. An opening in a capture already contains its outside light. Never add sky there.
Only the residual environment takes glossy contact loss. Apply material occlusion and the existing
Fresnel and split-sum response once to the result. Leave diffuse bounce and the source sky unchanged.

**Setting and cost.** Independent of WP4’s screen setting, request local reflections Off (default),
128 or 256 texels per face at preparation. 128 favours refresh cost, 256 preserves smaller shelf details.
An empty list is Off. Report request, resolution, count and refusal. Validate descriptors before allocating.
On insufficient bindings or failed preparation discard the local candidate and keep the prior methods
with a counted reason. The store must admit both sizes with Screen and screen bounce on both targets.
With no local request or an empty list, preserve exact bytes, including Screen alone. Add no shader text,
branch, bindings, pipelines, passes, allocations, uploads or CPU tracking.

| Work | Bound for one or two rooms |
|---|---|
| Main view | Test at most two boxes per unresolved fragment, one filtered cube sample inside and two in the band. At 1280 × 720, one full layer costs at most 1,843,200 local samples. No full-screen pass or history copy. |
| Binding | One filterable RGBA16Float cube array, one read-only storage buffer for the two records, reuse the sky trilinear sampler with explicit levels 0–6. On the store path allow four material textures, two shadow inputs, five atmosphere textures, wetness, contact, bounce, WP4 and the array (16). Count actual complete groups with StageBindings, including 12 uniform buffers, 8 storage buffers and 16 samplers as stage ceilings. No raised limits, extra group or binding arrays. Keep the array out of the mapped secondary layout. |
| Resident | Seven levels per cube, 6 × 8 × sum of squared sides, just under 1 MiB at 128 or 4 MiB at 256. Two at 256 cost under 8 MiB. Reuse one depth face (64 or 256 KiB). Filter from level zero into disjoint mip views. Count extra scratch, records and proxy geometry separately. |
| Update | Reuse draws zero faces and filters zero texels. Per dirty probe draw up to six times the submitted triangle count, 98,304 or 393,216 base texels before overdraw. Filter at most a third as many output texels with at most 16 taps each using seam-aware downsampling. At most twelve faces a frame, including first use and both sides of a door. Upload static geometry once and only changed records thereafter. For each dirty room, cull lamps once by range and budget one diffuse evaluation per surviving lamp per shaded capture fragment. No CPU wait for GPU results. |

**Proof on both targets.** Use portable Metal and hardware Chrome WebGPU with ray providers disabled.
Keep the revision, replay commands, settings, submitted ticks, timing and lossless frames under
`.orchestrate/evidence/LIGHTING/WP20/`. Builder and independent reviewer each watch the complete T2
`realtime` takes at 1× first, then compare T2 `fixed` pairs and native-size details. Judge plausibility
in play against Remember Me, independent of the example's art. Run the existing Chrome squall smoke
when changing the environment composition.

- **Store.** Opt the example into 256 for the same 23 s `player.store` walk, retaining screen bounce,
  transmission, Screen reflections, wetness, light, bloom and camera. Keep the original route available
  without the request. Match 10, 12, 13.5 and 14.6 s with and without local reflections. Include a
  local-only reflection control with GI off at 13.5 s. Inspect the high opening separately from the roof.
  Keep the original 960 × 540 framing for the fixed comparisons (ticks 600, 720, 810 and 876).
- **Crossing.** In the lighting example give two roofed rooms different wall colours and distinct props,
  a shared passage, a polished strip with a rougher neighbour and a solid exterior door to daylight.
  Follow a moving polished object through the passage and back. Turn until the props leave the screen,
  hold, shut and reopen the exterior door, move from noon to dusk and hold again. Show the inside of
  the closed room with no other exterior opening. Cross a cube edge during the turn. Pair 128 and 256
  at the shelf and repeat the crossing at 128. Keep fixed views of both ends, midpoint, shut and reopened
  door and both hours.
- **Controls.** At fixed exposure with Screen and GI off, change a hidden red wall to green and remove
  a crate in separate pairs. Check corresponding changes on the smooth receiver away from boundaries, a steady control
  patch, and a bright opening replaced by door colour on closure and restored on reopening. With Screen
  on, move a distinct post visible only to the march out of view over a locally reflected wall. Show
  the post on a hit and the wall on a miss and immediately after a cut. Retain the turn as a short
  realtime take too. Compare absent and empty requests
  with the parent at 13.5 s, identical history, with Screen and without. Retain submitted bytes, creation
  counts and pass lists. No exact baseline refresh.
- **Cost.** After warm-up alternate Screen alone and Screen plus local at 1280 × 720 with capture off,
  both sizes. Measure the steady store turn, one dirty room, and two rooms changing together during
  door motion or a time sweep. Record first fill separately. Keep CPU preparation, GPU capture, filter,
  forward and frame spans (median and p95), load, faces reused and refreshed, draws, filtered texels,
  resident and uploaded bytes. Use profiler timestamps in Chrome and counts for absent passes.
  Investigate hitches, unexpected scaling or about 25% comparable regression under vision decision 3.
  Keep a record checker with the evidence that rejects missing pairs, wrong target or method, missing
  measurements and incorrect work counts. No scheduled GPU test or new test binary.

### Lamp shadows without rays (WP8)

**What must change.** In `player.door` at 14.1 s the floor reflects a point light through solid plaster.
The lamp is at (−2.8, 2.57, −3.2) m with 14 m reach. At tick 846 the segment to the highlight crosses
the 0.2 m wall at x = −1.37 to −1.42 m. The opening begins at −0.60 m. In the
[Metal record](../../../.orchestrate/evidence/CLOUDS/player-battery/usDoor9-glint.json) all 36 blocked samples
(even ticks 802–872) are at least 0.64 m inside the jamb. See the [walk detail](../../../.orchestrate/evidence/CLOUDS/player-battery/door-lamp-spot.mp4)
and [frame 423](../../../.orchestrate/evidence/CLOUDS/player-battery/usDoor9-423.jpg). Chrome needs its own before capture.
This is the lamp's direct specular term. Neither room bounce (WP2, WP5) nor a screen reflection (WP4)
decides whether the lamp can see the floor. Prove it with all three off, then in the walk as played.

**One answer per source.** Add a single lamp-shadow choice to scene preparation and the sky kit under
[track 14 ruling 6](../ARCHITECTURE.md#seam-rulings-for-track-14). Report requested and resolved method,
quality and reason through the registry. Resolve before allocating each candidate.

| Choice | Main view |
|---|---|
| Off (default), or zero places | The existing unshadowed shader and layout. No ranking, shader branch, added upload, binding, allocation, pipeline, graph work or history. Keep exact images. |
| Maps | Portable Metal and hardware Chrome WebGPU use depth maps. Also forceable on Apple tile. No ray demand from lamps. |
| PreferTraced | Use [RAY-TRACING WP3](../RAY-TRACING/DESIGN.md#scene-preparation-and-maps-fallback-wp3) where admitted. On refusal or failed candidate discard it and try Maps with the same count. Never send a fragment to the compute tracer. |

Keep the existing `SyntheticScene.lamp_shadows` boolean as legacy input when the new choice is absent.
True still requests the existing traced path with its ray limit, counter and fallback to off. Normalize at
the boundary, reject conflicting explicit requests, and keep `ShadowSelection.lamps` meaning “traces”.
The new choice drives that same provider when traced. No change to the traced interface, its old callers
or Sun selection. Check the **composed** layout against device limits including the example's sky, bounce,
wetness and transmission. If maps cannot prepare, report why, count it and use the prepared Off path.
Replace the selection atomically on rebuild and reset affected image histories. The two portable targets
must actually resolve Maps in the proofs.

In `local_radiance` use the same source index, distance, radius and facing tests for either provider.
A solid caster strictly between receiver and point cuts that lamp. A caster beyond it does nothing.
Apply visibility once to incident irradiance before diffuse, specular and WP3's transmitted diffuse,
using the side facing the lamp. Compose the thin and opaque variants explicitly. Today `translucent.rs`
recognises a geometric-normal parameter as the traced branch. A mapped variant needs its own selection.
Leave `opaque_radiance`'s signature, Sun, emission, other lamps, indirect query and occlusion loss alone.
The screen gather naturally reads the shaded result. No new lighting of ray hits, air or secondary views.

**How many.** For the new choice, two independent preparation-time quality settings select 0–4 shadowed
point lamps and 256, 512 or 1024 texels per face. Start at two and 512 when enabled. Reject other values.
Resolution sets edge sharpness on Maps only. For scenes requesting shadows, supply the count and size
for Low, Medium, High and Ultra as 1/256, 2/512, 3/512 and 4/1024 respectively when presets are used.
The preset never turns on an absent capability. No resizing by the governor or dependency on WP6.
Use the scene source's existing `sample_local_lights` results at the presented pose, including a light
that lasts one picture. Use a single selection for the view before CPU or GPU cluster packing.

- Among retained source slots skip zero intensity and influence spheres missing the unjittered view.
  The lamp itself can be behind the eye. Rank by peak candela times the projected fraction of the view
  covered by the sphere's clipped bounds, with lower source slot first on ties. Retain a selected lamp
  until a challenger beats its score by 20% or it leaves eligibility. Start fresh on a cut. This limits
  exchanges near a tie. Give the important room lamps enough places for the whole walk.
- Pass each winner's stable shadow slot with its packed light, e.g. in unused padding, with zero meaning
  unshadowed. In the new traced variant only winners reach the existing any-hit operation, with its ray
  limit sufficient for all winners. Compare methods on the same eligible solids and lights away from
  filtered edges. Report active, selected and over-budget counts separately from cluster drops.
- Overflow retains ordinary unshadowed light, as for the existing ray limit. Only selected lamps promise
  occlusion. WP14 owns how many lights enter the scene and each cluster, the crowded case, rectangles
  and signs. It must keep the source-to-shadow assignment through compaction. WP8 changes no cluster cap,
  order or light intensity and creates no parallel light list.

**Depth from the lamp.** Use [Unity's point-light cube approach](https://docs.unity3d.com/es/2021.1/Manual/shadow-mapping.html)
with [Unreal's reuse of unchanged shadow depths](https://dev.epicgames.com/documentation/unreal-engine/movable-light-mobility-in-unreal-engine).
A handful of room lights fits a fixed pool. Virtual pages would add allocation and feedback for six small
images per light. Screen depth alone loses the jamb when the camera turns.

1. After this picture's uploads and transforms, before main opaque shading, draw six world-axis 90°
   perspective views per dirty lamp into a persistent reverse-Z depth array. Clear dirty layers to zero.
   Use the lamp radius as far distance and a small positive near distance (start at the lesser of 1 cm
   and 1/1000 of the range). Use the same projection in the lookup.
   Clip geometrically, without the Sun's vertex depth clamp or minimum cast width. Keep solids on both
   sides of a face boundary. Cull conservatively by light range and face where bounds permit.
2. Use the same active opaque entities and shadow-casting rigid cooked placements as the ray cast bit,
   including mirrored instances and casters outside the camera and Sun volumes. Use the existing depth
   caster inputs and `draw_shadow` with the face matrix in group 0. Supply the compatible
   `SceneShadowSurface` even with Sun maps absent, since cooked preparation otherwise omits its pipeline
   and caster bounds. No Sun cascades need run. Use the full contribution draw where finer culling is
   unavailable. A custom solid door must submit its depth geometry at the pose it draws. The example's
   glowing lantern box surrounds the source and is a non-casting emitter. Its post remains a caster.
3. Choose the major axis from lamp to receiver. Compare the receiver's projected depth to the nearest
   depth in that face. Use a fixed, bilinearly weighted 2 × 2 percentage-closer filter. Reproject taps
   past a face edge onto the adjoining face with its own depth comparison. One depth-array binding and
   four explicit level-zero loads suffice under divergent cluster control flow. Offset along the geometric
   normal oriented to the lamp, scale by the world texel footprint, and account for receiver-plane slope
   at each tap. Bound the total lift at grazing angles to a fraction of a texel and below the wall thickness.
   Tighten the footprint at contact if taps would borrow light across the sill. No camera jitter in the
   maps, temporal shadow filter or screen-space patch. At 512 the jamb face spans about 2.34 cm per texel
   there (2 × 6 m / 512). Even at 256 the recorded obstruction spans over 13 texels to the opening.
   A surviving glint there calls for checking membership and projection before tuning bias.

**Reuse and cost.** Key a slot by device and pool generation, source slot, position, reach, projection
and the participating casters' identities, geometry revisions, cast flags and presented transforms.
Mark a vacated assignment invalid, including a dark source slot later reused for another lamp.
Invalidate on entry, exit or change within reach, including the old bounds of a departing door. Compare
actual presented transforms through interpolation. View motion and intensity alone leave the depths valid.
Use changed rows and publication revisions where available. For an immutable set one revision suffices.
For the cost take use a static set of engine instances with known mesh generations and a door whose
transform the renderer sees. A contribution without a reliable current revision redraws within reach
each frame. In particular a cooked set can switch during upload. Bounds alone and last frame's submitted
content status cannot certify this frame's geometry. Commit cache validity only on submission. A skipped
picture, recycled slot or device rebuild must never expose an old map as current. Refresh all dirty faces
before sampling.

| Work per frame | Account at 512 |
|---|---|
| Select and prepare | One bounded scan of retained sources with at most four winners, reused storage. Check affected caster bounds against at most four spheres. Upload changed face matrices (6 × 64 bytes per moved lamp) and the assignment with the existing light records. No readback or wait. |
| Store depth | Six 32-bit layers per prepared place, 6 MiB per lamp, 12 MiB at the default. At 256 and 1024 this is 1.5 and 24 MiB per lamp, at most 96 MiB for four at 1024. Allocate at most the prepared source capacity. |
| Dirty lamp | Six clears and up to six draws of each surviving caster, 1,572,864 depth texels before overdraw. A steady cached lamp draws zero faces. A changed lamp or door pays in the current picture. |
| Forward | Up to four depth reads per selected, in-range, facing fragment-light pair, including cache hits. At 1280 × 720 one full-screen lamp at one shaded layer costs at most 3,686,400 reads. Losers do no depth work or reads. |

**Proof on both targets.** Use the [Control office comparison, figure 46-14](https://developer.download.nvidia.com/ray-tracing-gems/rtg2-chapter46-preprint.pdf#page=15)
for contact at the feet and chair legs and for the light beyond. The right-hand image sets the look.
This is a point light, so judge grounding without requiring area penumbrae. Builder and independent reviewer
each watch the complete sequences at 1× before crops. Keep revision, recipe, settings, submitted ticks,
timing, lossless frames and replay instructions with each take.

- **Direct pairs.** In a small room with fixed exposure, separate warm and cool contributions with each
  lamp alone, both and neither. Use fixed submitted frames with ambient occlusion, reflections and temporal
  accumulation off. Compare lit, blocked, reopened and non-casting states against those controls
  in interior patches clear of the filter edge. Check a matte patch, a polished highlight aligned with the
  warm source and the backlit card. Move the door through the segment and back on consecutive submissions.
  Require a visible warm signal when clear, its disappearance when blocked and the isolated cool signal
  to survive. On Apple tile repeat the wall, overlap and beyond-lamp controls with both providers.
  For motion use an engine instance as a door shared by both methods. Check blocked and clear frames
  on either side of the crossing, away from the filter footprint.
  Separately compare the unchanged example at tick 846 without the request to its parent on each target,
  same fixed inputs and history. Record resource creation and the pass list against the parent as well.
  No baseline refresh.
- **Walk.** Have the battery session opt the lighting example into Maps for `player.door` on both hosts.
  Keep its 23 s path, lamp, materials, screen bounce and transmission. Record the original Off control
  and Maps, with matched fixed frames at 802, 846 and 872 and a realtime walk. Chrome's before is new.
  Look for the point highlight and direct pool. The wall can still pick up soft indirect colour.
  This replaces the brief's L1 dependency on probe spill. WP2 and WP5 retain their room judgements.
- **Motion.** At dusk with Sun shadows and bounce off, look across a polished strip and matte sill.
  Aim a warm lamp through the opening for a clear highlight. Shut a solid door, reopen it, move the lamp
  around a post so the shadow crosses a cube-face boundary, then turn until the blocker leaves view while its shadow
  remains visible. Back away and hold still. Keep a cool lamp on the near side. Take realtime motion and
  fixed open, shut and seam views. Pair 256 and 1024 at the seam to show the change in sharpness.
- **Cost.** Alternate Off and Maps after warm-up with identical lights and camera at 1280 × 720, capture off.
  Take one stable lamp, that lamp moving, a moving door under a fixed lamp, then four overlapping moving
  lamps of distinct strengths with two places, at 512. Check that the two strongest win for equal coverage.
  Repeat the moving lamp at 256 and 1024. Include the real cooked doorway at rest at 512 and identify
  any contribution forcing redraws. Record machine load, CPU preparation,
  named GPU depth and forward spans and frame times (median and p95), selected and skipped lights, reused
  and redrawn faces, submitted caster draws, resident and uploaded bytes. Use profiler timestamps on
  hardware Chrome. Record zero work by counts where no pass runs. Investigate trips under vision decision 3.
  Keep the record checker and its inputs under `.orchestrate/evidence/LIGHTING/WP8/`. Check both targets'
  identities, methods, nonempty pairs, counts and measurements. No new scheduled GPU test or binary.

### Thick subsurface (WP7, a heading)

Chosen now so the closure seam fits it, and built when a game ships a close-up that needs it: a third closure,
pre-integrated by curvature (Penner 2011), with a thickness value for light through thin parts, entirely
inside the light step. The screen-space diffusion form that Unreal and HDRP use needs a diffuse-only target
beside the forward triple, which C07 rules out for now.

### Quality settings, presets and the governor (WP6)

Two [quality settings](../GLOSSARY.md#quality-setting), each a list of levels from least to most:

| Setting | Levels |
|---|---|
| Global illumination | Off, Screen, Probes, Probes with denser grids and more rays |
| Reflections | Off, Screen with a short march and a low roughness limit, Screen with the full march and limit |

A [quality preset](../GLOSSARY.md#quality-preset), Low to Ultra, sets both. A level is fixed when the scene is
prepared. Inside a level, three runtime values are declared to the governor as the others are: the share of
probes lit each frame, the rays for each probe, and the reflection march's steps. No level and no value changes
what a query returns to a game. Ultra withholds nothing.

## The system as it runs

**State and owners.**

| State | Owner |
|---|---|
| The global illumination and reflections requests and what they resolved to | `LIGHTING` |
| The bounce output of the screen-space gather, and its history | `LIGHTING`, inside `ATMOSPHERE`'s pass |
| The occlusion value, its method and the pass | `ATMOSPHERE` |
| `opaque_radiance`, `AmbientResponse` and the occlusion loss with its subtraction after the air | `ATMOSPHERE` |
| Lamp method selection, shadow slots and cached depth faces | `LIGHTING`. `RAY-TRACING` keeps the traced operation |
| The probe grids, their scroll and their update state | `LIGHTING` |
| The scene structure, the hit table, the radiance at a hit, both ray providers | `RAY-TRACING` |
| Reflection probe placement and capture geometry | The scene supplies them. `LIGHTING` owns the cubes, refresh and glossy weights |
| The last frame's scene colour and depth | `LIGHTING` |
| The closure's text in the light step | `LIGHTING` |
| A cooked surface's transmission values | `COOKED-DRAW`'s material, by ruling 4 |

**A frame with everything selected, in order.** The structure pass and the hit table are written. A share of
the probes trace and blend. Dirty lamp maps and reflection probes draw before the main view. The forward pass shades: the light
step reads the bounce and occlusion by
reprojection, the probes by position, and marches reflections through the last frame's image. After opaque,
the screen-space gather runs on this frame's depth and colour for the next frame. After the frame's last scene
pass, its colour and depth are kept for the next frame's reflections. Reconstruction and the camera follow.

## Shared files and exact baselines

The forward shader's light step, its composed variants and the light group's bindings are shared with
`ATMOSPHERE`, `RAY-TRACING`, `COOKED-DRAW` and every forward contributor. A work package here takes the light
group's binding table as `ATMOSPHERE` WP23 left it and adds to it there. No registered exact baseline moves:
every registered scene asks for none of this, and each work package's absent test compares bytes. A work
package that finds a registered image changed has a defect, not a refresh.

`crates/thrum-app/src/sky.rs` gains a request method for each capability, by
[ruling 6 of track 14](../ARCHITECTURE.md#seam-rulings-for-track-14). The Codex session's filmic response
changed that file and is on `main` as `369c5c9c4`.

### Files shared with the Codex session, and the hold on WP1

The Codex session working on water, air and weather (branches `codex/crossing-*`) changes the forward light
step as well, and asked that file overlap be agreed with it before building. `33d0b7320` on `main`
(20 December 2026; its commits `6791fa99a` and `30e243005`) moved the opaque light step into `opaque_radiance`
and made `ambient_indirect` return `AmbientResponse`, as
[the occlusion loss](#where-the-query-sits-in-the-light-step-and-the-occlusion-loss) describes. The files it
changed that this module's work packages edit, under `crates/thrum-render/src`:

| Files | What the session has there | Edited here by |
|---|---|---|
| `shaders.rs`: the opaque forward, indirect and output compositions and the environment terms | Which indirect query a variant calls, and where the loss is subtracted | WP1 to WP4 |
| `synthetic/forward/opaque_input.wgsl`, `opaque_store.wgsl`, `material_lighting.wgsl` | `opaque_radiance`: the Sun, the lamps, the indirect term and emission added once | WP1 (the bounce's read), WP3 (the closure) |
| `synthetic/forward/ambient_output.wgsl`, `synthetic/raytrace/ambient_plain.wgsl`, `ambient_environment_entry.wgsl`, `ambient_environment_result.wgsl` | `AmbientResponse`, `ambient_indirect` and the subtraction | WP1, WP2 (the far field), WP3, WP4 (the glossy term) |
| `synthetic/forward/default_sun.wgsl`, `water_sun.wgsl`, `water_sun_unshadowed.wgsl`, `sun_path_aerial.wgsl`, `sun_path.rs` | The Sun's visibility on each Sun path and the air a submerged receiver takes | WP3 (the far side's Sun visibility) |
| `synthetic/scene_source.rs`, `synthetic/secondary.rs` | Which text a variant composes, and the test of one evaluation | WP1 to WP4 |

**WP1 waits on the lead's build hold `crossing-frame`**, set on 20 December 2026 for this overlap, which
`ready` shows and the lead lifts with `human unhold`. Work packages build in order, so WP2 to WP6 wait behind
it. The hold asks that `33d0b7320` be on `main` and that this module build on it. It is on `main`, and after
it no `codex/crossing-*` branch held a further change to these files. WP2 to WP4 edit the same files after
WP1, and the lead holds one of them the same way if the session has work pending in these files when it is
next.

Each of WP1 to WP4 builds on `main` as it stands when it starts, composes against `AmbientResponse` by the
four rules of [the occlusion loss](#where-the-query-sits-in-the-light-step-and-the-occlusion-loss), and edits
no file under `examples/water`, `crates/thrum-water` or the other folders
[ruling 7 of track 14](../ARCHITECTURE.md#seam-rulings-for-track-14) names. The water example's three shaders
that call `opaque_radiance` are among those, which is why the function keeps its parameters.

## Cost account

| Work | Where it is paid | First estimate, to be measured |
|---|---|---|
| The bounce output | Inside the occlusion pass, at its extent: one more colour read for each blocking sample, one more filtered target | Less than the occlusion pass costs today |
| Probe rays | A share of probes a frame, by compute | About a quarter of a ray-per-pixel frame at 1280 × 720, and governed |
| Reading the probes | Sixteen filtered reads for each shaded fragment in the forward pass | The largest per-pixel cost here. Tile-based shading pays it once for each visible fragment. A level may halve it by reading one grid without the blend |
| The reflection march | Only fragments under the roughness limit, a bounded number of depth reads each | Nothing on rough scenes; a wet road pays for the road |
| The closure | Only materials that select it: one more Sun visibility lookup and one more query read | Leaves are many and small, so the record measures a canopy |
| The kept frame | One copy of colour and depth a view at render extent | 25 MB at the full screen's render extent |

Each work package records its cost under load as a tripwire. No budget is invented here.

## Risks

- **Light leaking through thin walls.** The visibility test fails where a wall is thinner than the probe
  spacing resolves. The example's room has a wall 0.2 m thick for it, and WP2's list asks.
- **Probes pulsing.** Too few rays or too fast a blend shows as slow flicker. WP2's list asks at rest.
- **The bounce following the camera.** A screen-space answer changes as blockers leave the screen. `Probes`
  hides most of it; at `Screen` the list asks whether it reads as a glow that turns with the view.
- **A glint bounced as diffuse light.** The gather reads the frame's lit colour, which holds the last frame's
  mirror highlights and emission, so the Sun's glint on the metal sphere would bounce as colour and move with
  the view. A limit on what one sample may add, or a read weighted toward diffuse colour, bounds it; the
  builder chooses, and WP1's list asks about the glow.
- **The session changes the light step again.** The lead's hold covers what the session has pending when a
  work package is next. A later change to the shared files reaches a builder as a merge on `main`, and the
  four rules of
  [the occlusion loss](#where-the-query-sits-in-the-light-step-and-the-occlusion-loss) say what to keep.
- **Reflections of the last frame.** A fast mover's reflection lags it by a frame, and a reflection of a
  reflection is a frame older each time. The fade on motion bounds the first.
- **The compute tracer's cost in Chrome.** Unknown until measured. WP5 lands after it, and Chrome has `Screen`
  until then.
- **The forward pass getting slower for everyone.** Held by composing text only when selected, and by the
  absent tests.

## Proof and builder handoff

- **The lighting example** is new, small and this module's: a walled courtyard under the engine's sky with a
  red wall, a white wall and a grey one, a roofed room with a doorway and a 0.2 m wall under a roof that runs on
  over a porch, a strip of polished
  floor and a strip of wet ground, a metal sphere, a row of thin leaf cards and a cloth panel, and a mover.
  `examples/mirror` shows how an example takes the sky, the typed controls and T2 capture. WP1 creates it and
  later work packages add to it. `POST-PROCESS` uses it too.
- **The proving ground** gives the whole look and the cost: the bare valley and the exit scene, at the stops
  the routes already have.
- A visual work package takes one capture pass after its last merge, with T2 engine capture in the modes its
  items name.
- The first reviewer answer in every list is the whole look.

## Open questions

- Whether the showcase turns any of this on is the game's choice and the owner's, after WP6's record.
- Whether hardware rays or the compute tracer lights probes on a Mac recipe without ray effects is the
  registry's, by WP5's measurement.

## Fragments that face away (WP18)

Added 22 December 2026 from the [22 December review](../NORTH-STAR.md#where-the-additions-come-from), item 2. The forward step searches the Sun's shadow maps and then multiplies the
answer by the cosine, which is zero on a surface that faces away. One more lookup on backlit leaves took forward time from 4.11
to 7.23 ms. The estimate is 1 to 3 ms in the forest and 0.3 to 0.8 ms at low Sun. A skipped branch and a multiplied zero give
the same bytes, so the parent frame is the oracle.

A thin leaf reads the Sun on its far side (WP3), so each side is skipped on its own. The branch must leave derivatives and
implicit mip reads outside it, or WebGPU refuses the shader.

**One rule decides.** The eight pairs are the forest walk and the river walk, each at noon and at low Sun, on the Apple tile and
the portable recipe, timed by [`BENCHMARKS` WP9's command](../BENCHMARKS/DESIGN.md#6-two-versions-in-turns-wp9). Faster and slower mean by
more than that command can resolve.

| Step | Goes on when | Otherwise |
|---|---|---|
| Trial: the skip, only on the Sun paths the two walks draw, against its parent | At least one pair is faster and none is slower | `main` keeps its lookup |
| The skip on every Sun path | The fixed frames equal the parent's on Metal and in Chrome, and Chrome shows no collapse | `main` keeps its lookup |

If what the walks draw changes after the trial, the eight pairs are taken again and the first row decides again. Every row is a finished work package.
Where the lookup stays, `main` gains only the guard, and the log keeps the figures and the reason.

- **A run that resolves little.** If a run couldn't resolve half a millisecond, repeat it once. If it still can't, write what it
  could resolve beside the decision.
- **What the river walk can show.** Its land finds the Sun through the water example's own shader (`examples/water/src/floating/`), which
  [this track doesn't edit](../ARCHITECTURE.md#seam-rulings-for-track-14). A skip in the engine's light step doesn't reach that land, so the
  river pairs mainly show whether anything got slower.
- **A difference in the last bit.** A branch gives the compiler another shader, which may round a lit pixel differently though the skip is
  right. Find the cause and restructure the branch before giving the skip up.
- **Times, not counts.** No counter goes into a fragment shader. [One there](../../../.orchestrate/evidence/CULLING/design-review.md) switches the GPU's hidden surface
  removal off, and a plain fragment then costs many times what it did.
- **The guard.** It tests the light on both sides of the edge where a surface turns away, which holds with the lookup or the skip. It
  fails for a skip that tests the wrong normal and loses lit pixels or a leaf's far side.
- **Chrome.** It draws the same light step with its own shadow filter, which no Mac pair times, and paired timing can't run there. So its frames
  are compared, and its completed frames are read only to catch a collapse. The Mac's pairs decide the gain.

## Porous ground and leaves (WP19)

Added 22 December 2026 from the [22 December review](../NORTH-STAR.md#where-the-additions-come-from), item 5. Every dielectric reflects 4% at normal incidence and far more at a grazing
angle. On dark rough ground looking toward a low Sun that is 4 to 13 times stronger than the ground's own colour, by the
review's calculation. Real litter and grass hide most of it among their own parts.

**One rule decides.** The trial switches direct reflection off for ground and leaves and retakes the launches and the rain yard. The work goes
on if the green hills or the pines plainly keep more of their colour toward the Sun in the launches' passage. If neither does, the reflection isn't the cause: the
work package is finished, the picture on `main` stays as it was, and the log names what is left to explain. The trial's switch isn't merged. Nothing after the trial
decides this again.

**The guard** lands either way: wet ground and smooth leaves glint toward a low Sun more than dry ground and rough leaves. That is true today,
and dulling them is the likeliest way for the factor to go wrong.

If the work goes on:

- **The factor.** One number from 0 to 1 on the material says how porous it is. It lowers the specular term by a fitted
  self-shadowing curve of the Sun's and the eye's angles. Zero is today's arithmetic. Wetness (`PUDDLES`) scales it toward zero,
  because water fills the gaps. A wetness provider returns only a colour and a roughness, so the light step reads how wet a point is from
  how far its roughness fell. No provider changes, and no file in `thrum-water`.
- **What takes it.** Grass, soil, sand, litter and leaves. Bare rock, stones, snow, paving and built things keep zero, and so does any ground under
  water. Where a hillside blends grass into rock, the factor blends with it. The green hills behind the launches are drawn that way.
- **One place.** Direct light and sky reflection read the same function. A ray's hit doesn't: its shading is diffuse light alone, so it
  already returns the hill without its sheen.
- **How a surface passes it.** `direct_brdf` and `opaque_radiance` keep their parameters and mean a factor of zero, because the water
  example's hull, dock and glass call them. A surface with a factor goes in beside them, as WP3's closure does. A cooked surface can say it in
  three places: on its placement, point by point in a scene's `cooked_surface` hook, and on a `CrownImpostorBatch`, the picture that stands in for a
  distant tree. The impostor uses neither of the other two, so without its own value a tree would turn pale as it recedes.
- **Who asks for it.** The engine's ground and foliage helpers ask by default. The registered exact scenes name zero. A scene that writes its
  own ground or leaf material sets the factor there, and this work package does that for the scenes it is judged on, in the table below.
- **Turning it off.** The setting that brings the old reflection back is a launch choice in all of those scenes, because `POST-PROCESS` WP7 compares with it.
- **Compared.** Unreal's foliage and landscape materials lower the specular input by hand, and Frostbite and Unity's HDRP offer specular
  occlusion from ambient occlusion. A named porosity gives the same control with one meaning. Lowering roughness or the 4% base
  in each asset was rejected: it can't return when the surface is wet.
- **Its cost** is timed with capture off, in turns with the parent, on the forest walk and the river walk. Capture adds its own time, so no
  frame time is read from a take.

**Where the judged land gets its material.** The trial's switch goes in the same places, or it would test land the factor can't reach.

| Scene | What draws its ground and leaves | Its Sun, and what gets wet |
|---|---|---|
| The launches | The water example's own shader draws the land, hills and pines, and the lake's mirror image of them: `examples/water/src/floating/draw/landscape.wgsl`, through `receiver_direct` in `floating/draw.wgsl` | The passage's own Sun, 31° up, which the camera turns to face. Rain falls but wets no land. Only the waterline is wet, by the shader's own arithmetic, which must scale the factor too |
| The river bend | The same shader | Any Sun. Only the waterline is wet |
| The rain yard: grass, sand and upland | One mesh, `meshes/island`, placed in `examples/water/src/island.rs`. The `cooked_surface` hook in `examples/water/island.wgsl` writes its colour and roughness, so the factor is set there, point by point | Any Sun. A shower wets it, and it dries |
| The rain yard: pines | Placements in `island.rs`, which the hook returns unchanged, so they set it themselves | The same |
| The rain yard: soil track | A placement in `examples/water/src/island/rain_yard.rs`. The paving, roof, posts and wall beside it keep zero | The same |
| The forest walk: ground and far ridges | `meshes/earth`, placed in `examples/v1-game/src/vegetation/ridge.rs` with no hook, so the scene sets the factor | The Sun's hour is a launch choice of `BENCHMARKS` WP9's walk. Nothing gets wet |
| The forest walk: tufts, shrubs and trees | Foliage batches in `vegetation/walk.rs` and `ridge.rs`, and impostors for distant trees. Both take the engine's default | The same |

**The yard's grass is judged dry.** `thrum-water` treats everything outside the yard's ten metres as one open surface, so a shower gives the grass and
pines the same glossy film as a wet prop. Wetness scales the factor away there, as it should, and wet grass still shines. How grass looks
wet belongs to `PUDDLES`.

**Other scenes with the same land.** The island's hook also draws the channel, river, dive, storm and floating lake scenes, so their land takes the factor
too, and the same setting turns it off. No registered exact scene is among them. Pines that `channel.rs` and `river.rs` place for themselves
keep zero, because nothing here is judged on them.

[Ruling 8 for the first release](../ARCHITECTURE.md#rulings-for-the-first-release) lets this work package edit the files in the table.
[Ruling 7 of track 14](../ARCHITECTURE.md#seam-rulings-for-track-14) otherwise closes the water example to this track.

## Baked and hybrid lighting (WP10 to WP13)

20 December 2026. The owner, in chat: "Yes, let's get baked and hybrid lighting into the plan as well.
Dynamic by default and let the agents bake where it makes sense. I don't want baking to slow down the
development experience at all." [Decision 12](../VISION.md#decisions) supersedes the exclusion of baking
above and in [the decision record](../../design/decisions/LIGHTING-AND-CAMERA.md#what-the-engine-does-not-build-and-why),
and keeps "existing opt-outs, dynamic GI work and unrelated holds intact". WP1 to WP6 are unchanged and
none depends on a bake. The four work packages here are headings, built after WP6.

| Mode | What supplies the light | First scene |
|---|---|---|
| **Dynamic**, the default | The live direct light, shadows and the scene's chosen indirect light, as WP1 to WP6 build them. Nothing is precomputed | Every edit, a moving Sun, weather, generated and streamed scenes |
| **Baked** | Stable diffuse light on static receivers from a product. Moving receivers read baked probes. What depends on the view stays live | A gallery with fixed walls and lamps |
| **Hybrid** | Direct light and shadows stay live. Only the stable part of indirect diffuse light is read from a product | A tavern with fixed lamps and people moving |

"Dynamic by default" says how light is made. It does not turn anything on: a scene with global
illumination off stays off, and the choice between the screen-space bounce and the probe volume stands
([decision 86](../ARCHITECTURE.md#owner-decisions)).

**One answer for each contribution.** A bake product carries a
[coverage record](../LIGHT-BAKING/DESIGN.md#2-what-a-bake-may-cover-and-the-coverage-record-wp2): which
sources' direct and indirect diffuse terms it holds for which receivers. The indirect-light query extends
[each direction answered once](#the-indirect-light-query-and-each-direction-answered-once) to it. A term a
product covers is read from the product and is not gathered live, a term it does not cover is gathered
live, and the live screen-space bounce and probe updates never feed a covered term back in through a lit
pixel or a ray hit. Occlusion, visibility, emission and the material's response are each counted once.
Where a receiver's terms cannot be split that way, the receiver takes the whole dynamic answer. The same
rule holds in secondary views, in reflections and on thin surfaces. It is tested in `LIGHT-BAKING`'s
reference room with each lamp alone, both together, a moving occluder and all lights off.

**Nothing asked, nothing paid** (WP10). A scene that asks for no baked lighting keeps every request it
made, and has no lightmap binding, probe file, atlas, shader variant or pass because baking exists. That is
the same promise the fifth row of [the scope table](#purpose-and-scope) makes for every capability here.

**A product is used only while it is true** (WP11 and WP12). The dynamic fallback is prepared before a
product is admitted. A product is bound to a lighting revision: geometry, transforms, coordinates,
materials, lights, environment, settings and the solver's version. An edit that changes any of them makes
the affected receivers dynamic on the first frame of the changed publication and clears their history. The
old bake is never shown while a new one is made. A complete, matching product is switched in at a
submission boundary, when memory allows and it would not hitch. A shipped scene whose product is missing
or does not match uses its prepared dynamic lighting, and nothing bakes while a game runs.

**Scenarios** (WP13). A scene may keep products for a few fixed states, such as day, night and a power
cut, and change between compatible ones. An incompatible pair is refused and lit dynamically between
states. A moving Sun needs none.

`C05` and `C08` hold these rules for every module, from [track 15](../ARCHITECTURE.md#seam-rulings-for-track-15).
