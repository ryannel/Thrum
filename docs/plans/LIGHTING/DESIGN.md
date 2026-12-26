# Lighting: the look of a scene, bounced light, reflections, lamps and leaves

LIGHTING gives a 3D scene the light that does not come straight from the Sun. A sunlit red wall tints the shade at its
foot, a room is lit through its door and dark in its corners, a wet floor mirrors what stands on it, a lamp lights what
is near it, and a leaf glows with the Sun behind it. A game gets all of this from one value, the **look**, without
choosing any technique.

[ATMOSPHERE](../ATMOSPHERE/DESIGN.md) owns the sky, the Sun's shadow maps and
[screen-space occlusion](../ATMOSPHERE/DESIGN.md#ambient-occlusion). [RAY-TRACING](../RAY-TRACING/DESIGN.md) owns
everything a ray does. [POST-PROCESS](../POST-PROCESS/DESIGN.md) owns bloom and the display curve.
[The lighting decision](../../design/decisions/LIGHTING-AND-CAMERA.md) says which step each effect belongs to. General
terms are in [the glossary](../GLOSSARY.md). Paths are inside `crates/thrum-render/src/` unless they start with another crate, and
`probe_volume/` and `screen_reflection/` are inside `synthetic/`.

## The shape

**`Look` is the choice** (`look.rs`). It holds reconstruction, occlusion, bounced light, reflections, camera effects,
the display curve, the air and the colour of the land. It is plain data with no GPU state.

**A selection is the answer** (`capabilities.rs`). Preparing a scene turns each request into what the device and scene
can give, with the reason for each fallback. `FrameHost::resolved_look` returns them all, and a `SkyGame` prints them in
one line at launch.

**The light step uses it** (`synthetic.wgsl`, `synthetic/forward/`). This is the forward pass that shades opaque
surfaces. `synthetic/scene_source.rs` composes its shader from text, and a feature the scene did not select adds none.

| Part | Files | Gives |
|---|---|---|
| Screen-space bounce | `synthetic/screen_bounce.wgsl`, `synthetic/screen_occlusion.rs` | colour from near surfaces |
| Probe volume | `synthetic/probe_volume.rs`, `probe_volume/` | diffuse light, 80 m to each side of the camera and 40 m up and down |
| Screen-space reflection | `synthetic/screen_reflection.rs`, `screen_reflection/` | reflections of what is on screen |
| Lamps | `synthetic/cluster.rs`, `cluster.wgsl` | point lights |
| Thin translucent closure | `synthetic/translucent.rs` | light through leaves and cloth |

### A frame

1. The host passes the view through `Look::dress` and the atmosphere through `Look::light`.
2. Lamps are sorted into clusters.
3. With probes, what their rays can meet is brought up to date, an eighth of the probes trace, and their new light is
   blended in.
4. The light step shades each surface: Sun, lamps, then one read of the indirect light. Bounce and reflections come from
   the last frame, found by reprojection.
5. After the opaque pass, the occlusion gather makes the bounce for the next frame. After the last scene pass, water
   included, the picture and its depth are copied for the next frame's reflections.

### Who owns each kind of state

| State | Owner |
|---|---|
| What the scene wants | `Look`, held by the host |
| What it became | the prepared scene |
| Probe light, distance and position | the probe volume, one per scene, on the GPU |
| Which probes update next | `VolumeSchedule`, moved on only when a frame is submitted |
| The last frame's picture for reflections | `synthetic/screen_reflection.rs` |
| Bounce history | the occlusion gather, beside occlusion's own |
| Lamps | the game; `sample_local_lights` reads the drawn pose each frame |

Nothing a game's rules read comes from any of these.

## Decisions that bind

### One value for the look

`Look::standard()` is what a new `SkyGame` scene gets: reconstruction, screen-space occlusion within 2 m, probes, screen
reflections, gentle bloom, the standard display curve, ordinary haze and earth below the horizon. Each request by itself
defaults to off, so without a look a maker would have to find every one before a scene stopped looking flat.

`Look::reference()` is the Sun, its shadows and the sky's light, with nothing added. Use it for exact comparisons,
registered reference scenes and cost harnesses, because those must not move when the standard improves. A game that
wants most of the standard writes `Look { reflections: ReflectionsRequest::Off, ..Look::standard() }`.

A host uses a look at four points: it opens the device with `hardware_requests`, fills the scene with `request`, and
each frame calls `dress` and `light`. A new host must use all four, or part of the look is missing with no error.
`light` keeps any air or land the frame already names.

### Screen or Probes, and Probes includes Screen

`GlobalIlluminationRequest` has two levels, and both run on every device. `Probes` adds the volume, whose rays the
device's hardware traces or [a shader](../RAY-TRACING/DESIGN.md#without-the-hardware-two-trees-in-a-shader), and needs the
atmosphere. When it cannot run, the scene keeps the screen bounce and reports why.

They work at different scales. The bounce sees detail within a couple of metres and nothing off screen. The volume sees
the whole surroundings and nothing finer than its spacing. Voxel cone tracing and light propagation volumes lost to
probes because they leak through walls. Light baked ahead lost as the default because an edit would wait for it.

### Each direction is answered once

The indirect light of a surface is one evaluation. A term that knows some directions better **replaces** the coarser
answer for them, and never adds to it.

- The probes replace the sky's diffuse light.
- A reflection hit replaces the sky's reflection by the share it covers. Where nothing is hit, the sky's reflection is
  dimmed by `probe_open_sky`, or a room's floor would mirror a bright sky. That is the brightness of the probes' light
  over the sky's for the same normal, one at most, so bounced light counts as open sky.
- Occlusion removes light arriving from directions that near surfaces block. The bounce then gives those directions
  their colour.

`ambient_indirect` returns two numbers: the light, and the **occlusion loss**, the part of it that contact blocks. The
loss is stored apart and subtracted after the air ([why](../ATMOSPHERE/DESIGN.md#ambient-occlusion)). It may contain
only sky or probe light. The bounce and a reflection hit are never in it, because contact already took those directions
away.

**The environment terms appear once in the shader.** Two copies made the shader so large that Chrome lost the WebGPU
device on an M3 Max. A test in `synthetic/scene_source.rs` counts them. `opaque_radiance`, `indirect_radiance` and
`direct_brdf` also keep their parameters, because the water example's shaders call them. A new term goes inside the
evaluation, not beside it.

### The screen-space bounce

The occlusion gather already finds which surfaces block each direction. The bounce reads the lit colour at the same
samples, so it costs no second search. It runs alone when occlusion is off or traced.

- **It must not change the occlusion value.** `synthetic/tests/screen_bounce_gpu.rs` compares the two. Longer steps for
  a wider bounce were rejected for this reason, and a second gather because it searches the same depth twice.
- **Its reach is contact range**: the occlusion radius, or the request's own reach when there is none, and never more
  than 96 pixels.
- **A surface seen from behind adds darkness**, not the colour of the side we can see.
- **Very bright samples are held to the exposure's white**, or one glint would tint a whole wall.

### The probe volume

Four nested grids of 20 × 10 × 20 probes follow the camera, spaced 1, 2, 4 and 8 m. Each probe holds the light arriving
from every direction and how far it sees. One probe in eight updates each frame with 64 rays, and up to 128 more where
something moves or the light changes: 128,000 to 136,000 rays, whatever the resolution, and about 24 MB. The sizes are
in `probe_volume/math.rs`, and its shaders get them from there. The method is Majercik and others' dynamic diffuse
probes, with the 2021 paper's probe relocation and scrolling grids.

- **A picture's own step comes before its surfaces are lit.** Behind them it runs beside the passes that finish the
  picture and costs less, but then all bounced light comes a picture late: in a film of a door that opens, every wall
  followed 1.0 pictures after the door.
- **The four pixels of a quad read two of the eight probes each** and add up what they found by the slopes between them
  (`forward/quad.wgsl`, `probe_volume/in_quad.wgsl`). They share where they lie within 10 cm of their middle and face
  one way, and otherwise each reads all eight. A wider limit let daylight into a closed room: at the end of a wall the
  middle of a quad lies past it. The Sun's shadow is filtered by the same four. A call that shares may stand behind no
  branch that a single pixel decides, so such a branch asks `quad_any` first. A browser can't prove that and is told not
  to try (`for_browser` in `shaders.rs`).
- **Every pixel follows its own ray to what it mirrors**, also where the surface blurs it. One ray for a quad took up to
  0.4 ms more at 2304 × 1490, not less. It met what lies close by from one of the four pixels and missed it from the next,
  so brushed metal pulsed as the ray went from pixel to pixel, and what a floor reflects ended in steps.
- **One storage buffer and one image hold all that is read**, because a browser's pass may read no more than sixteen
  images and twelve uniform buffers. A probe's place takes four bytes there. What only its own updates need, 48 bytes, is in a
  buffer that no drawing pass binds. The distances of four probes share a tile, one to a channel
  (`probe_volume/records.wgsl`). A step updates the four together, so none is written without the others.
- **Grids move by whole cells**, so a probe stays where it is in the world. Light that slid with the camera would swim.
  Probes that enter are skipped until their first update. Readers use their neighbours, or the next grid out.
- **One rule weighs the eight probes round a place** (`probe_gather` in `probe_volume/read.wgsl`), and each part of it
  is smooth, because wherever one probe hands over to the next at once, the wall shows an edge:
  - by how near it is;
  - by whether it stands in front of the surface, in full from 15% of the spacing outwards;
  - by whether the place lies within the distance it sees in that direction, or it would shine through a wall. The place
    is looked for half a metre nearer to the eye, because the eye is on the lit side of whatever it sees;
  - by how much open space it has on the side it speaks for. A probe close to a red box holds the light of the box, and
    painted a stain of it on the wall behind.
- **What is behind or out of sight keeps a share of a thousandth**, so a tight corner that no probe sees takes the light
  of the one that comes nearest to seeing it.
- **A place that is all but out of the sight of its eight is looked for once more, up to one spacing nearer to the eye.**
  In the corner of a room that stands at 45 degrees to the grid all eight may be outside, in the daylight. Nothing
  stands between a place and the eye, so that step stays in the room. One straight out from the surface did not: it
  found daylight past the next wall.
- **Beyond the finest grid a place is looked for twice**, the second time three quarters of the spacing nearer to the
  eye. A probe 2 or 4 m outside the corner of a hall sees metres past the edge of the building, and shone into the
  corner. It does not see the further place. But that place alone will not do either: whatever stands beside the way to
  the eye then draws a hard edge on the wall behind. So the further place decides only where the first one's light is
  several times as bright, as daylight is in a room (`PROBE_LEAKS`).
- **Neighbours share what each has more or less than the other** (`share_with` in `probe_volume/blend.wgsl`). 64 rays
  seldom meet a small patch of Sun by a door, so every probe had an error of its own, and the ceiling showed each. A new
  sample takes in the difference between the probe and up to six beside it that it sees and that see it. All probes of a
  sweep send their rays the same ways, or that difference is mostly noise. Rejected: taking a part of the neighbours'
  light itself, because light then crept through a room at a fraction of its pace, and each bounce came half as strong.
- **How far a probe sees is a mean of its samples, and at first the near ones count for most.** A new probe has met
  few walls, and a plain mean of those would let daylight past the corner of a room for the first pictures. After eight
  samples the mean is plain, or a probe would go on seeing a door for long after it opened.
- **Light is stored as its square root.** The fifth root of the paper makes a mean of noisy samples darker than the
  light is.
- **A probe beside a wall stands straight out from it**, at 15% of the spacing, or in the middle of a tighter gap. In the
  paper it moves the way a ray happens to point, and the probes along a wall end up at places of their own. Those inside
  one wall all come out on the side of the camera.
- **A probe inside a wall moves or switches off.** It knows because over a quarter of its rays meet the back of a closed
  mesh. The back of a mesh that closes no volume, a wall or ceiling of one plane, counts only when a quarter of the rays
  leave the scene too, as they do under the ground. So a room of single planes keeps its light.
- **Bounces after the first cost nothing extra.** A ray's hit is lit from the volume as it was, so light travels one
  bounce further each update. Probe rays get no sky fallback, so a closed room converges to dark and never lights itself
  from a sky it cannot see.
- **In a new volume a hit is dark until a probe beside it has light.** Later it would take the next grid's, but the
  first of those to fill stand out of doors, several metres apart. Their daylight got into a closed white room with the
  first rays, and the walls passed it on for a thousand pictures.
- **Rest is steady, and a change hurries it.** A probe averages its first 32 updates and then keeps 97% of the old
  value. Each probe also keeps the mean and the spread of the light its rays see. When it and the four beside it have
  together stayed far enough to one side of their means, it follows the change for 96 pictures. One stray sample is
  never enough: a ray that chances on a small bright spot looks like a change to its own probe. Those of the six beside
  a probe that see it follow the change too, for eight pictures less each, or patches of the old light stay behind when
  a door shuts. When the Sun's direction or strength changes enough, or the cloud in the sky
  (`AtmosphereFrame::with_overlay_state`), every probe keeps less for some frames.
- **A probe that follows a change is hurried**, and so is one that sees something move, before the door it sees lets any
  light in. It updates in every picture and not in one of eight (`choose` in `probe_volume/generate.wgsl`), a
  twentieth to a tenth of the way to each sample, and evens out half the difference with its neighbours each time. So a
  room brightens with its door in one soft fall. When it took most of a sample every eighth picture, the few rays that
  met the patch of Sun by the door showed one by one as bright and green blobs on the ceiling. A picture serves 128, one
  for each place in a box of 8 by 6 probes two high, the finest grid first and there those that follow a change. The
  others wait for their own turn and take up to three tenths of it.
- **A probe that follows a change aims at small bright places.** Through a door that stands open a hand's width come a
  strip of Sun on the floor and a strip of lawn, and one ray in some hundreds finds them. A probe keeps the brightest
  place it found, where that is eight times as bright as what it sees on the whole, and at its next update sends twelve
  of its 64 rays there, and twelve to the place that a probe beside it found (`aims` in `probe_volume/generate.wgsl`).
  Each ray counts for less the more there are in its direction, so the light is the same, only far more even. The rays
  of each hurried probe are also turned a way of their own, so that the errors of neighbours differ and even out.
- **What passes by leaves nothing behind.** A thing that crosses three quarters of a cell between two turns of a probe,
  5.6 metres a second for the finest grid, has gone when the light its rays found is read, and a red car drew a warm
  streak on the road behind it. Rays that meet such a thing bring no light, a probe close beside it keeps the light it
  holds, and one inside it gives none until the thing is gone. The colour that a car throws on the road beside it is the
  screen-space bounce's. A probe that has more of such things round it than of all else rides in a train with the
  camera, and takes its light like any other. Each thing in the rays' scene tells how it moves (`RayMotion` in
  `raytrace/motion.rs`).
- **A mean goes with the sky.** At dusk the light halves in the time a mean takes to turn over, and probes that each
  found it out by themselves left a lawn in bright and dark patches. So what a probe holds is scaled by what the sky
  gives now over what it gave at the last update, but for the part that lamps and glowing things give, which each probe
  measures (`ProbeState::lamplit`).
- **A probe's ray stands for the patch its share of the sphere covers.** A lamp 10 cm from a wall lights a spot on it
  that one ray in hundreds meets, so the light in a still room jumped whenever one did. The lamp's light on a hit is
  spread over the patch, as if the lamp were further from the wall, and all the rays together bring nearly what they
  did.
- **A new place is lit in its first picture, and settles in the next few.** A new volume, a cut, a live mesh or shader
  edit and a jump start a fill (`FILL` in `probe_volume/math.rs`): six sweeps of the probes, each carrying light one
  bounce further. The first picture takes four of them, three that only pass light on with half the rays and one that
  starts the means, and comes within a quarter of the light that follows in a room as white as they get. Six more
  pictures take the rest. In Chrome on an M3 Max the first picture's four take 7 ms and all six took 12, where a step
  takes 0.4. A resize keeps the light it has.
- **A probe in the open air takes one turn in four.** A place on a surface reads the eight probes round it, so one with
  nothing near it is read by nobody, and out of doors most are such (`PROBE_OPEN_AIR`). It still finds what comes near it
  within half a second.
- **A slower device updates fewer probes for each picture**, a half or a quarter, and spreads a fill over more pictures
  (the `light probe updates` setting, which [the governor](../APPLE-PRESENTATION/DESIGN.md#the-governor) steps). A
  still place looks the same, because each probe's mean holds as many rays. A door's light arrives later.
- **A jump is a break in how the camera moves**: five of the finest cells in a picture, and over four times what it
  crossed in those just before. A camera that drives or flies that fast in every picture pays for no more than one fill.
  The cells it enters have no light for up to eight pictures, and take it from the next grid out until then. The SDK
  tells a replaced camera's cut from its travel by the same rule (`Camera3d::settle`).
- **It repeats exactly.** Ray directions and the choice of probes follow the frame count, never the clock, and a
  discarded frame changes nothing.

Only the main view reads probes. Mirrors and other secondary views use the sky's diffuse light.

### Screen-space reflection

Surfaces with roughness below 0.5 march a ray through the last frame's picture (`screen_reflection/march.wgsl`). A hit
gives that frame's colour, blurred by roughness, and passes to the sky's reflection near the screen's edge, at the
roughness limit and where things moved.

- **It marches in the light step and reads the last frame.** Resolving after the opaque pass would use this frame's
  picture, but it needs normals and roughness stored for every pixel, and there is no such target.
- **The kept picture carries depth and motion with it**, in eight bytes a pixel (`screen_reflection/kept.wgsl`): a
  32-bit depth, and a colour with a shared exponent beside how far the surface moved. A ray waits for memory more than it
  works, so half the bytes are worth more than fewer steps. The motion rejects a mover's old image, which otherwise
  trails it.
- **Nearest and furthest depths let the march skip empty space**, for each tile of 8 × 8 pixels and each block of 8 × 8
  tiles, in rows below the picture. It looks into a block only where the ray could meet it, and into a tile the same.
  Every pixel along the rest is read, so nothing falls between two steps.
- **A thin thing is assumed 0.45 m deep.** A ray that passes further behind it is a miss, so a post does not smear.
- **A ray starts off its surface** by at least 3 cm or a pixel and a half, or open ground reflects itself.

The same march exists in Rust, and its tests run it against known scenes. Change both together.

### Lamps

A lamp has a position, a radius, an intensity in candela, and may have a cone and the radius of the bulb it is drawn with
(`SyntheticPointLight`). Its light falls with the square of the distance and fades smoothly to nothing at the radius, so a
lamp costs nothing beyond it. There are no area lamps.

The view is cut into 32 × 18 × 16 cells, and a fragment reads only the lamps of its own cell, 32 at most. When more
reach a cell the strongest stay and the rest are counted as dropped. Up to 4 lamps are sorted on the GPU, more on the
CPU, with a limit of 4,096 (`synthetic/cluster.rs`). `local_radiance` in `synthetic.wgsl` shades them, and the traced
and translucent variants edit its text. The 32 that matter most cast shadows from
[a small map each](../RAY-TRACING/DESIGN.md#lamps-a-small-map-each), which the standard look asks for. What a probe's ray
meets is lit by sixteen lamps at most. Neither such a ray nor the screen bounce takes light from a lamp's own glowing body,
because the lamp already gives it. A material that is one with its lamp says so (`MaterialRecord::LAMP`).

### The thin translucent closure

A closure is how a material answers light. The second one adds a **transmission** amount and colour for surfaces so thin
that light leaves the back where it entered the front: leaves, petals, cloth, paper, sails.

```text
through = transmission × transmission colour × base colour / π × light on the far side
```

The near side's diffuse light is scaled by `1 − transmission`, so the surface never returns more than it receives. Gloss
is unchanged, and an amount of 0 is exactly the ordinary closure. The far side's Sun shadow is looked up 2 cm toward the
Sun, or every leaf would shadow its own back.

A cooked mesh takes the values from `MeshPlacement::transmission` or its `cooked_surface` hook, and a scene material
from its record. The code is composed only when a prepared material transmits, so a live edit cannot turn transmission
on in a scene prepared without it (`synthetic/live_materials.rs`). Subsurface scattering for thick things was left out:
the screen-space method needs another colour target.

### Baked light

`thrum-lightbake` can make a lightmap outside the game, and [LIGHT-BAKING](../LIGHT-BAKING/DESIGN.md) describes it. **No
renderer code reads one today.** When it does, the rule above applies: a term the bake's coverage record claims is read
from the bake and not gathered live, a surface whose terms cannot be split stays wholly live, and a stale bake is never
shown. [C08](../../design/CONTRACTS.md#c08-light-materials-and-transport--v3-with-e1-and-v4) holds the shared rule.

## Rules for a new lighting term

- **Mind the shader's exact text.** Features are added by finding and replacing lines of the composed shader
  (`synthetic/scene_source.rs`, `screen_reflection.rs`, `translucent.rs`), and each looks for what the one before it
  wrote. Most panic at preparation when the line is missing. The traced Sun (`traced`) uses a plain replace for some of its
  lines, which vanish with no error. Change a line and its searches together.
- **Take a slot in `light_group.rs`.** One table lists every binding of the light group with its owner.
- **Count sampled textures.** WebGPU promises 16, and the standard look takes 15. Clouds and wet ground take one each and
  water's Sun path two, so a lake under clouds asks for too many. A page asks for as many as its browser offers
  (`DeviceProfile::Page`), 48 in Chrome on a Mac, and has room for them all. Where there are only 16 the mist's ground band gives way first, then the bounce,
  then the reflections (`fit_lights` in `synthetic/preparation.rs`), and the probes only where that is not enough. The
  look says so.
- **Off means absent.** An unselected feature adds no text, pass or resource, and draws the same bytes.
- **Refuse history honestly.** A cut, a reset or a depth mismatch falls back to this frame's answer.
- **Report it.** Add the request, the selection and its reason to `ResolvedLook`.

`examples/lighting` is the scene to judge by: a courtyard with a red wall, a roofed room, leaves, a wet strip and a
moving block. It names each feature itself on top of the reference look.

## What was tried and failed

- **Returning the sky's diffuse light when a probe ray misses.** It is already averaged over a hemisphere, and the probe
  averages it again. A miss now returns the sky, or the land, in the ray's own direction.
- **Dulling dry ground by lowering the reflectivity of each asset.** The gloss cannot come back when the ground gets
  wet. Wetness works by lowering roughness, so it needs the ordinary reflectivity to be there.

## Known limits

- **Skinned characters, plants and water stop no probe's ray**, on any device. Characters and plants receive probe light
  but do not change it. Water receives only the sky's and the Sun's.
- **Some contributions turn probes off for the whole scene**, the navigation overlay among them
  ([why](../RAY-TRACING/DESIGN.md#scene-preparation-and-fallback)). Read the resolved look when a scene suddenly looks
  flat.
- **The first picture after a cut into a shut hall of 20 m can hold a few pixels of daylight** in a corner far from the
  camera, where probes stand 4 m apart: at most 11 of a picture of 128², at 45 degrees to the grid, and none by the
  ninth picture (December 2026). Rooms of 10 m have none.
- **Indoors, with probes on and reflections off, contact occlusion is too weak.** The loss compares a dimmed sky
  reflection with one that was not dimmed (`raytrace/ambient_environment_result.wgsl`).
- **A reflection shows only what is on screen**, and falls back to the sky. Rays give no surface its reflections.
