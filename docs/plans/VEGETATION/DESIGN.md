# Plants: rooted stands, from the tuft at your feet to the far ridge

VEGETATION draws forests, bushes and grass that stand on the ground, bend in one wind, cast Sun shadows and thin out
with distance without popping. A near plant is a mesh. A far tree is a flat picture of itself, a **crown impostor**, lit
by the current scene.

**What you can use.** A game plants [a wood](../../sdk/worlds.md#plant-a-wood) of its own models with one call, and
[another renderer](#a-wood-of-any-model) draws it. What the rest of this page describes is for a host that builds a
`CookedConfig` and brings tiers and impostors that somebody made. The forests in `examples/v1-game` are its **proving
ground**: fixed stands for tests and captures, not something to import.

General terms are in [the glossary](../GLOSSARY.md). Paths are inside `crates/thrum-asset-gpu/src/` unless they start
with a folder from the repository root. [COOKED-DRAW](../COOKED-DRAW/DESIGN.md) owns the cooked meshes, textures and
material hooks that plants share.

## The shape

**`FoliageInstance`** is one plant: a stable `id`, a `root` in world metres, one uniform `scale` and a yaw. The ID sets
its wind phase, its colour and the distance at which it disappears. There is no tilt.

**`FoliageBatch`** is one mesh drawn at many roots. It names a **wind mask** texture and says whether the mesh is a
cutout. `MeshPlacement::foliage` attaches it (`placement.rs`). Batches are usually one species in one patch of ground.

**`FoliageDetailBand`** says at which projected sizes a batch is drawn. Several batches with the same IDs and different
bands form one plant's ladder of **tiers**: full mesh, reduced mesh, then a `CrownImpostorBatch`.

**`CrownImpostorBatch`** draws far trees from two atlases, one of unlit colour and coverage and one of normal and
depth. Its `CrownViewTable` holds up to 18 views of the crown (`foliage/atlas.rs`).

**`FoliageWind`** is a shared handle to one horizontal wind in metres per second. The host puts it in
`CookedConfig::foliage_wind`, and every batch reads it. Without it, each batch keeps the fixed `wind` it was made with.

**`derive_placements`** turns a seed, a ground function and exclusion bands into a stand (`foliage/placement.rs`). It is
optional. A game may list its own roots.

### A frame

1. The draw reads the wind and the frame's effect clock (`draw/foliage.rs`).
2. For each view, a flat tree of boxes for each batch rejects groups of 32 plants outside the view
   (`draw/foliage/spatial.rs`).
3. Each remaining plant's projected size gives its tiers, how much of each to draw, and how far it has sunk
   (`foliage/tiers.rs`).
4. In a batch with bands, camera-visible plants are written first into the instance buffer, and plants seen only by the
   Sun after them. A batch without bands draws all its plants if any is in view. The buffer is uploaded only when its contents change (`draw/foliage/stage_state.rs`).
5. The Sun's layers, the main view and any secondary view, such as a mirror, draw from these selections.
6. If the frame is submitted, its tiers and wind become history for the next. A discarded frame changes nothing.

### Who owns each kind of state

| State | Owner |
|---|---|
| Roots, IDs, bands, masks | the host, fixed when `CookedConfig` is prepared |
| Wind | the host, through `FoliageWind` |
| Plant colours | the host, through `CookedConfig::set_foliage_colours`, fixed at the same time |
| Detail range | the host at setup (`set_foliage_detail_scale`), then the quality knob `foliage-detail-percent` |
| Tier, sink and wind history, for each view | the renderer, committed on submission |
| Unlit crown atlases and wind masks | cooked content |

## Decisions that bind

### Size is measured from the eye, not along the view

A plant's projected size uses its true distance from the eye (`foliage/lod.rs`). Turning the head changes no plant's
tier. Depth along the view was tried first. It made canopy shadows jump over a 6 cm step, because a tree beside the
camera has almost no depth and so counted as huge. `draw/foliage/radial_canopy_tests.rs` walks through that plane.

Within 0.05 m of the eye the size counts as infinite, so only a band with no upper limit draws the plant.

### Tiers ignore render resolution

Size is measured against a view 720 pixels high, whatever the real render extent (`FOLIAGE_REFERENCE_HEIGHT_PX`).
Measured against the real extent, every step of the frame-rate governor moved every detail ring across the ground.
`foliage-detail-percent` therefore has no governor steps. Only a preset or the player moves it.

Culling uses one unjittered volume, slightly widened, for the same reason. With the jittered volume, plants at the edge
of the picture flickered. `draw/foliage/scale_stability_tests.rs` checks extents, scales and jitter phases.

### One plant, one crown size

A plant's size is worked out once for each ID and view, and all its tiers use it (`TierIndex` in `foliage/tiers.rs`).
Otherwise two tiers of one tree would disagree about when to hand over, and leave a gap or draw it twice. Two mesh bands
that give one ID different crown heights or pivots are refused at setup. **Nothing else is checked.** If an impostor's
crown, or a batch's root or scale for that ID, differs, the tree changes size or place at the handover.

### Each pixel belongs to one tier

At a crossover, both tiers are drawn and a fixed screen noise gives each pixel to exactly one of them
(`crates/thrum-render/src/synthetic/plant_dissolve.wgsl`). A hard switch pops. Drawing both over an overlap thickens the
tree. Blending needs sorting and has no single depth. The noise does not move from frame to frame.

### The last plants sink into the ground

A plant whose coarsest tier is a mesh ends by shrinking into its own root. It is whole at its cutoff size and gone at 70%
of it (`TERMINAL_FADE`). Each ID moves its own cutoff by up to 15% (`DEFAULT_DISPERSION`). With one cutoff for all, grass
ended in a visible front that walked ahead of the player. A batch may override the 15%, and not the 30%.

### A far crown is relit, not replayed

An impostor blends the three captured views nearest the eye, uses recorded depth to line them up, and lights the result
with today's Sun, shadow and ambient light (`draw/foliage/impostor.wgsl`). Baked light would be wrong as soon as the Sun
moved. It writes the depth of its flat card, so it can cut wrongly into something that stands inside the crown.

Whatever makes the two atlases must match how `impostor.wgsl` reads them. Both use the same tile rectangles, and all
directions and lengths are in the mesh's own space. The colour atlas holds unlit colour, with coverage in alpha. The second
one holds the normal as `0.5 + 0.5 × n`, with depth in alpha: 0 at the view's near plane and 1 at its far plane, measured from
the crown's pivot away from the eye.

### Wind is a shared function of root, clock and mask

The mask's red channel is stem bend and its green channel leaf flutter. Both must be zero at the root, and a plant is
exactly still in still air. For meshes, the picture, the Sun's depth and mirrors all call the same function
(`draw/foliage/wind.wgsl`), so a shadow never leaves its leaf. A simulation of each plant was not worth its cost.

`impostor.wgsl` and `impostor_shadow.wgsl` each hold **their own copy of the sway formula**. Change the bend in all three
files, and `MAX_DISPLACEMENT_PER_MPS` with them, or far trees fall out of step and swaying plants vanish at the edge.

The clock wraps after 200π seconds, a whole number of turns for all three waves, so long sessions lose no precision and
the wrap cannot be seen.

### Near crowns cast with geometry, far ones with impostors

The Sun's shadow layers nest around the camera, so a near tree falls inside all of them. In a layer where the crown
covers less than an eighth of the width, the impostor casts instead of the mesh (`GEOMETRY_CASTER_MIN_FRACTION`). It
carries the same detail there for far fewer triangles.

This works only when the mesh batch and the impostor batch list **the same IDs in the same order**
(`pair_coarse_casters`). If they do not, the mesh casts into every layer. That looks right and is slow, and nothing says
so.

### Leaves are lit on both sides without a jump

The renderer turns the normal to face the viewer once, by the triangle's winding, then holds the view angle just above
zero (`crates/thrum-render/src/synthetic/forward/material_lighting.wgsl`). Flipping on the sign of normal against view
was tried. It reverses the slope on curved leaves seen edge-on and draws a dark line along them.

### Identity survives editing

`derive_placements` takes identity, position, scale, yaw and species only from the seed and the grid slot. Clearing a
path removes the plants on it and changes no other. A generator that draws random numbers in sequence would reshuffle
the whole forest for one cleared strip. The unit test in `foliage/placement.rs` holds this.

### Colour multiplies last and costs nothing

`set_foliage_colours` gives an ID a linear colour from 0 to 1. It multiplies the finished base colour once, after any
material hook, in every tier and view. It uses spare bits, so instances do not grow (`draw/foliage/colour_tests.rs`).
A list with a repeated ID or a value out of range is refused whole.

## Rules and numbers

| Rule | Where it is held |
|---|---|
| 1 to 65,536 plants in a batch, a named wind mask, a batch wind up to 12 m/s | `CookedAssets::new` in `lib.rs` |
| `FoliageWind` is cut to 12 m/s, and a wind that is not finite is still air | `clamp_wind` in `foliage/lod.rs` |
| Leaves move at most 0.07 m for each m/s, and boxes grow by that plus 5 mm | `wind_displacement_bound` in `foliage/placement.rs` |
| Default bands: full mesh from 135 px, impostor crossover from 64 to 44 px, 5 px of hysteresis | `DetailThresholds` in `foliage/lod.rs` |
| Mesh crossover width is 15% of the boundary size | `DEFAULT_CROSSOVER_FRACTION` in `foliage/tiers.rs` |
| Detail range from 25% to 400% | `foliage_quality` in `lib.rs` |
| No detail normal on a plant, even at zero strength | `MeshPlacement` checks in `placement.rs` |
| Distant cells add no work for each plant | `draw/foliage/staging_tests.rs` |

A material hook replaces the shading of plant meshes along with ordinary meshes, as one set (`material.rs`). It never
applies to impostors, which have no mesh coordinates. A hook that changes leaf colour must be matched in the atlas or by
`colour_factor`, or the forest changes colour with distance.

`foliage_culling: Bypassed` and `observe_foliage_coverage` are diagnostics. Do not ship with them on.

## The proving ground

`THRUM_SCENE=vegetation` opens the plant scenes of `examples/v1-game`, and `THRUM_VEGETATION_PATH` picks one. They are a
walking stand (`src/vegetation.rs`), a forest from bank to ridge with a mirror pool (`ridge.rs`), a foreground walk
(`walk.rs`), a trail under canopy (`canopy.rs`) and a staging forest of 126,620 sites (`staging_forest.rs`).
`THRUM_VEGETATION_WIND` is `still` or `crosswind`. Smaller scenes cover colour, hooks and two-sided cards.

[The asset notes](../../../examples/v1-game/assets/vegetation/README.md) say how to restore their cooked store, and
[the provenance record](../../provenance/VEGETATION.md) where the art came from. Plant selection is tested on the CPU in
the crate, and pictures on the GPU in `crates/thrum-asset-gpu/tests/cooked_view_gpu/` (`foliage_casters`, `tier_dissolve`,
`foliage_material`, `two_sided` and `translucent_closure`).

## A wood of any model

`wood.rs` and the files beside it draw what `level.plant` stood on the ground. Nobody makes a tier or an atlas for it: it
takes the model as it is, or a few shapes, and a list of places. That is why it is a renderer of its own: the batches above
are fixed when a scene is prepared, from tiers, wind masks and atlases that somebody made, and a rule has only a model's
file and plants it while the scene runs.

- **A card is made on the device.** When a sort of plant is first held, `Resident` draws it from 36 directions of the upper
  half of the sky into one atlas: colour and cover, then normal, leaf, and depth. A direction is a cell of a square folded
  into a half octahedron, so three neighbours always surround the eye's own. A card mixes those three, and each looks up its
  own texel by where the ray meets the depth it stored, so the pictures agree on where a branch is. Smaller sizes keep their
  cover: a far tree does not thin out as its leaves fall under a texel.
- **A card stands in relief.** Its corners, five across and thirteen up and fewer far off, move along the eye's ray to the depth that the
  pictures hold there, so somebody before a trunk and under the crown stays before it. The depth is the corners' and not each
  pixel's: a shader that writes its own depth turns off the test that spares a card's hidden leaves their light.
- **A plant changes hands pixel by pixel**, by the same noise that dissolves tiers above, over a band of distance. Here the noise
  moves with the pictures that are laid over one another, so a tree halfway is soft and not a grid of dots. Where the band
  lies follows from the model: at the height on the screen where its triangles are about as large as pixels, between 20 and
  150 of them (`Kind::takes_over`). A model of 200 triangles is therefore itself for much farther than one of 20,000.
- **What is near is chosen for each picture** on the processor: squares of 32 m, and in the near ones each plant. A far square
  is a run of cards in a buffer that never changes, so 10,000 plants cost the processor what the hundred near ones do.
- **The lean** is worked out for each near plant from the wind that rules read at its foot, and grows with the square of the
  height, so a root is still and a tall tree sways slower than a small one. It is held for the last picture too, for motion.
  Far away it is less than a pixel and is let go of little by little.
- **What has holes is drawn twice**: its depth, then its light where the depth is equal. A canopy is ten leaves deep, and
  only the nearest is worth lighting.
- **Shadows** come from the model in the maps that lie near the eye and from its card in the wider ones, turned to the Sun.
  What leaned is told to the kept maps as `swayed`, so only their near squares are drawn again.
- **It gives way** by one control, `wood-detail-percent`: how large a plant is on the screen when the card takes over.

What it does not do: a card in the reflection of a lake is a card for a near tree too, a lamp's shadow leaves out models of
more than 24,000 triangles, and rays do not meet a plant, so bounced light goes through a tree. A traced lamp's map has the plants drawn over it.

## Known limits

- **Plants cannot lean with the ground.** An instance has yaw and uniform scale only. Wide plants on a slope float on
  one side.
- **Far trees lose their glow.** `MeshPlacement::transmission` lets light through leaves, at one strength and colour for
  the whole batch. Impostors have none, so a backlit tree dulls as it crosses over. Light let through is taken from the
  lit side, so a mesh leaf in full Sun also gets darker as transmission rises.
- **Far trees slide a little in wind.** The whole card moves by half the crown's sway, trunk foot included.
- **Wind ignores size.** The bend is in metres and is not multiplied by the plant's scale, so a small plant bends
  proportionally further than a large one of the same mesh.
- **Impostors ignore material hooks,** and take their colour from the atlas.
- **Plants have no collision,** and nothing in the engine reads a stand for footing, navigation or picking.
- **A stand is fixed once prepared.** Wind and detail range change live. Roots, bands and colours need a new
  `CookedConfig`.
