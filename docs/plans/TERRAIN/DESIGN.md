# Ground: hills to stand on, and large ground that thins with distance

TERRAIN is the ground of a 3D game. It has four parts, and the last two are not joined to the first two yet.

- **The SDK's `Terrain`** is a grid or a function of heights that a game's characters stand on, and the soils that lie on
  it. **This is what a game maker uses.**
- **Layered ground** is `thrum-land`, the ground as numbers, and `thrum-land-gpu`, its picture. The SDK draws a `Terrain`
  with soils through them.
- **Ground pages in `thrum-asset-gpu`** draw a large surface as tiles with several detail levels. A host written against
  the engine crates can use them. The SDK has no call for them.
- **The forest valley in `examples/v1-game`** is a **proving ground**: one fixed valley that tests ground, water,
  navigation and animals together. It is not a feature and nothing should import it.

General terms are in [the glossary](../GLOSSARY.md). The SDK book teaches `Terrain` in [levels](../../sdk/levels3d.md) and
[hills with soils](../../sdk/worlds.md). [Large worlds](../next/worlds.md) says what comes after one valley.
[VEGETATION](../VEGETATION/DESIGN.md) owns what grows on the ground, and [WATERS](../WATERS/DESIGN.md) what lies in it.

## The shape

### In the SDK

`Terrain::from_heights(rows, cell)` takes rows of heights in metres, `cell` metres apart and centred on the origin
(`crates/thrum/src/level3d/terrain.rs`). A row runs along +X and the rows run along +Z. It can also be a field of a
content record. `LevelMut3d::load` replaces the scene's level with it. The level is part of the world, so it is saved and
replayed with everything else.

A bad grid is refused when it is loaded, not when it is made: uneven rows, fewer than two rows of two, a height that is
not finite, or a cell size that is not a distance.

A hosted game draws a terrain of one plain material as one mesh, whole and at one level of detail, beside the models added to
the level (`Held::drawn`, read by `crates/thrum/src/game/play/hosted/level_models.rs`). A new terrain gets a mesh in the
running scene, and the last eight are kept, so a level that goes back to one it had shows it at once.

`Terrain::shaped(size, cell, function)` asks a function instead, one tile of 64 cells at a time and no earlier than
somebody needs it. A scene can stand on it (`scene.ground`), and it can be loaded as any other can.

### Layered ground

`examples/dale` is a valley a kilometre long of four soils, one of them painted, to judge all of this in. `examples/meadow`
is rolling ground for judging grass: its scene takes the wind, the clouds, the Sun and how fast one goes through it.

- **`Land`** (`crates/thrum-land/src/land.rs`) is heights by tiles and the soils that lie on them. The same heights and the
  same rules answer the game's questions (`Level3d::soil_at`), what characters stand on and the picture. Where a rule pours
  water, a `Land` with the cut heights takes its place, and the shore's soil is painted with a map of where the water is.
  A game that is being written has this crate and the next optimised and the rest of the engine not, so whatever goes
  through all of a valley's million heights is here.
- **`Ground`** (`crates/thrum-land-gpu/src/lib.rs`) draws it on the scene contribution seam. It follows a **`Feed`**, which
  holds the land to show and how each soil looks, so a reload or a new level needs no new scene.
- **A patch** is one grid of 32 by 32 cells. Patches double in size at each doubling of distance, and each slides into the
  coarser one round it before it is replaced (`select.rs`, `ground.wgsl`). They cast the Sun's shadows with the vertices
  the camera saw. Walls go down from the land's edge, because ground that is open there lets a low Sun shine in under it.
- **A page** is what 64 by 64 cells of one stride are drawn from: its heights and, near by, two soils and a share at each
  height. A coarser page has a picture, painted once from the same soils (`pages.rs`, `paint.wgsl`). Threads make pages and
  a frame uploads a few (`maker.rs`). There is room for 256 near pages and 128 painted ones, and no picture asks for more:
  a long lens brings far ground no nearer than what it then wants fits (`longest` in `pages.rs`). A page that found no room
  would be made again in every frame.
- **Soils** are two pictures each (`soils.wgsl`): Thrum makes six on the GPU (`made.wgsl`), and `thrum-cook` cooks a game's
  own from a folder under `soils/`.
- **Rays of light meet one coarse mesh of the whole land** (`rays.rs`), closed below so that a place under the ground
  takes no light. It has at most 512 squares a side for the hardware, and 256 where
  [a shader traces them](../RAY-TRACING/DESIGN.md#without-the-hardware-two-trees-in-a-shader), because a page of the web
  makes that tree within one frame.
- **One uniform buffer in the fragment.** A page in Chrome gives a stage twelve. The light step always leaves one for what
  a draw brings, and two where a plant can have them for nothing: it reads small records from storage when it is short
  (`LENT` in `atmosphere/overlay.rs`). A thirteenth leaves the page black, and a Mac says nothing.

### Grass

What is said of a soil's grass is in `crates/thrum/src/level3d/grass.rs`, and `thrum-land-gpu` draws it. Nothing is placed or
kept: the device picks the blades afresh for each picture, in the frame's compute step.

- **Blocks** (`grass.rs`) are 8 by 8 tiles of about a metre on the nearest pages, within 105 m and in view. The processor
  lists some hundreds of them.
- **Room** (`room.wgsl`) is settled before anything is picked. Each tile adds what it wants to a ring of distance
  (`grass_wishes`), and one group works out from the rings how much of it there is room for (`grass_fits`): of all blades, of
  all flowers, and how far off a blade may still be drawn in many stretches. It thins the whole picture alike, so what is
  drawn does not depend on which group of the device ran first. A common view has room for all of it. A long lens held along
  a meadow asks for twice as much.
- **Tiles** (`grass_tiles` in `grow.wgsl`) that no grass grows on or nobody sees go no further. Each other tile asks for
  bunches of 64 places, by its distance.
- **Blades** (`grass_blades`) stand on the ground as it is drawn, slid towards the coarser page and all. One takes its soil by
  how much there is of each, its colour and height from its tuft and from the same blotches that tint the ground, and its lean
  from the wind and from who walks by. 40 bytes each go to one of four lists by how tall it is on the screen, and flowers to
  two more, with six petals or too small for any.
- **Flowers** stand on one blade in four at the most, and the fewer a distance leaves, the larger each is. So they cover as much
  of the ground from near and from far, until they shrink over the last half of the way. Far ground has as much of their colour
  (`petals_share`).
- **Floors and walls** keep the grass out from under them. The shapes of the level are listed by the block of ground that they
  stand over, once for each change of the level (`among.rs`), and a blade ends where the first of them begins (`under.wgsl`).
- **Drawing** (`blades.wgsl`) is six indirect draws, strips of five stretches down to one and then flowers, before the ground
  that they hide.
- **Light** on a blade is its own near by and that of a whole meadow far off, and each is worked out by itself: a normal half
  way between the two may face no light and turn the blade black. The fewer blades a slower machine draws, the more of theirs
  is the meadow's, as it is on the ground between them.
- **Width** grows with distance, so that the fewer blades there cover more of the ground, and is a pixel at the least. A picture
  drawn smaller than it is shown has fewer pixels to put together again, so there a blade is as much broader, or it would break
  into beads.

The wind is the one that rules read: `Air::gust` and `grass_gust` are the same three waves, and tests hold both to
`Weather::wind_at`. Waves a few metres long and each blade's own swing ride on it, which rules do not know of.

Whoever stands in it parts it, and whoever walks leaves a trail for 1.8 seconds (`Trodden` in
`crates/thrum/src/game/play/hosted/lands/meadow.rs`). The 64 nearest to the eye are followed, whoever has walked before what
never moved, and nobody farther than 70 m or higher over the ground than the grass takes a place. Blades lean out of the last 64
stretches of all their trails.

Grass costs one to two milliseconds of an M3 Max's graphics time at 1920 by 1080. These are medians of whole pictures of
`examples/dale` before there was grass and after, taken by turns while the machine was busy (24 December 2026). The two
targets draw different pictures, so compare along a row.

| View | Mac before | Mac after | Chrome before | Chrome after |
|---|---|---|---|---|
| Walking at noon | 16.6 | 18.3 | 11.4 | 12.1 |
| Running, seen from behind, low Sun ahead | 18.3 | 20.6 | 13.4 | 13.2 at 85 hundredths of the size |
| 20 m up at noon | 14.0 | 15.9 | 9.0 | 10.5 |
| 60 m up at noon | 14.0 | 15.4 | 9.2 | 10.1 |

- **At eye height** the device picks blades in 0.3 ms and draws them in about 0.8. The rest is the ground's own look.
- **From above** there are few blades. What costs is that slopes and rock are read from the side and tint and lumps are worked
  out for every pixel.
- **The governor** takes 0.4 ms back with 60 hundredths of the blades and 0.9 ms with 35. In Chrome the running view passed what
  60 pictures a second leave, and the governor's first step is the picture's size.
- **The next millisecond** is in how a pixel of ground reads the light that surrounds it (the probe volume), 2.9 ms while walking.
  Every surface of a scene pays that and not grass alone.
- **Blades are not drawn by mesh stages, and that has not been tried.** The blades are half of what grass costs at eye height, a
  launch has to ask for those stages, and the one time they were timed here they were slower
  ([mesh shading](../MESH-SHADING/DESIGN.md)).

### Pages of cooked ground

Code here is in `crates/thrum-asset-gpu/src/`.

- **`MeshLod`** is one surface with its detail levels, finest first, and each level's error in metres (`lod.rs`).
- **`GroundLayout`** names that surface as a **page**, lists its four neighbours and holds its **stitches**: extra
  meshes whose edges match a finer neighbour (`ground.rs`).
- **`GroundSelection`** is the immutable record of which level and stitch every page used in one frame.
- **`GroundPages`** and **`GroundReader`** answer "which drawn triangle is here?" on the CPU from such a record
  (`ground/pages.rs`, `ground/reader.rs`).

Each frame, a page gets the coarsest level whose error covers no more than `pixel_error` pixels on screen. Neighbours
are then compared, and a page beside a finer one draws its stitch. Pages out of view are selected too, so the record is
complete. When the frame is submitted, the record becomes the accepted one in `CookedStats::ground_selection`. A
discarded frame leaves the old one.

### Who owns each kind of state

| State | Owner |
|---|---|
| Heights that things stand on | the game's level, or the host's `FixedLevel` |
| What a soil is and where it lies | the `Terrain` in the game's level |
| Pages and painted pictures of layered ground | `thrum_land_gpu::Ground`, for as long as the scene is drawn |
| How many blades of grass a picture draws | the `grass` quality control of `thrum_land_gpu::Ground`, which the governor steps through 100, 60 and 35 hundredths as part of `GivesWay::Outdoors` |
| Levels, errors, neighbours and stitches | cooked content and `CookedConfig` |
| The level drawn this frame | the renderer, published as `GroundSelection` |
| Material of the ground | the placement, or the host's material hook |

## Decisions that bind

**Collision is always the finest ground.** Detail levels change the picture and never the footing. If collision followed
the drawn level, the same step would land differently on a slower machine, and replays and multiplayer would break.

**One diagonal, everywhere.** A cell of four heights is two triangles, split from its lowest x and z corner to its
highest. Collision, the drawn mesh and normals must all use that split. Bilinear heights lost: in a cell with one corner
raised by 1 m, the triangles give 0.5 m at the centre and bilinear gives 0.25 m, so a foot sinks or a shore floods.

Water still reads its bed bilinearly. So sample the bed from the triangles on a **finer grid lined up with the ground's**,
never from the corner heights alone (`prepare_bed` in `examples/v1-game/src/forest_terrain.rs`).
`folded_bank_cell_preserves_dry_centre_and_cross_section` in `examples/v1-game/tests/terrain_bank.rs` shows both cases.

**A late page is a pretended distance.** Layered ground that has not arrived is drawn from the coarser page there is. The
patches round it are chosen and slid by the greater of the distance to the camera and a cone that falls away from the late
page, so the same number is found on both sides of every edge and no hole opens (`select.rs` has the test).

**What tells one place of a soil from another is laid when it is drawn, not painted.** One picture of light, warmth and
lumps lies over near and far ground alike at the same places, so nothing in it changes as ground comes near. A soil's own
picture is cut in lozenges, each from another part of it, because sixty metres up a repeat shows as a grid. A soil given
`.steep` is laid from the side on a cliff, where one laid from above is drawn out.

**Grass thins by rank, and nothing fades.** Every tile has one endless list of places, spread evenly however many are taken from
its start (a sequence of low discrepancy). A tile takes as many as its distance asks for, so the same blades stay and the last
ones come and go, and each grows from nothing. Rings with a density each were rejected, because a ring's edge travels over the
ground with the camera.

**Far grass is a colour and a normal, from one function.** `grass_canopy` says what standing grass throws back: more along the
ground than straight up, yellow light through the blades with the Sun ahead, no glare. The ground takes it over where blades
thin out, far blades take it too, and painted pages keep how much grass they have beside their colour, so the light on them is
found when they are drawn. A test holds the red and the green of a meadow from 25 m and from 70 m up to within a quarter of
what they are from 1.7 m, under five Suns, and another does so for one full of flowers. Its pictures are large enough for a pixel
to be no broader than a blade at one's feet. In smaller ones the blades close the dark gaps between them, and near grass
looks brighter than it is in a game.

**Cliffs are read from the side.** A page is painted from above, so on a steep slope its texels are long. There it is read as
coarsely across as they are long, its normals are those of a wider piece of the slope, and one more size of blocks is laid from
the side when it is drawn.

**What is seen along shows less.** A blotch that is round on a rock face is a streak to who looks along it, and no filter helps,
because that is what a flat pattern does. On real rock what stands out hides what is dark. So the less squarely ground is seen,
the nearer its lights, darks and lumps come to their mean, and rock that a page has painted takes that mean from the page.

**Cracks are closed by shared edges, not skirts.** Neighbours must have the same points along a shared edge. A stitch
does that, or every level keeps the full fine edge and needs no stitch. Skirts hide the crack and break picking and
contact shadows.

**A replayed answer names its geometry.** `GroundReader` pins the exact page generations a selection used. If one has
been replaced or evicted, the answer is *missing*. It never falls back to collision or to another generation, because a
decal or footprint placed on the wrong triangle looks right until the camera moves. The full example is
`crates/thrum-asset-gpu/tests/ground.rs`.

**A changed page loses its motion history.** When a page's level or stitch changes, reconstruction starts afresh there.
Keeping history would smear the old shape over the new.

## Rules and numbers

- The finest level has an error of exactly zero, and errors rise strictly (`MeshLod::valid`).
- Neighbours and stitch edges are listed as -x, +x, -z, +z. The module `ground::side` calls -z south, while the SDK's
  `Terrain` calls -z north. Go by the axis, not the name.
- Surfaces need the `Auto`, `Direct` or `Indirect` draw path. `MeshStages` is refused, and so is a plant mesh
  (`CookedAssets::new` in `lib.rs`).
- Only the finest level casts Sun shadows and appears in mirrors and other secondary views. That keeps shadows still,
  and it means distant ground pays full price there.
- Views are padded by at least 1/160 of the width and 1/90 of the height, so sub-pixel jitter never drops an edge tile.
- **A missing stitch is not an error.** The plain level is drawn and a crack can show. The author must supply every
  combination, or keep fine edges.

## The forest valley

`THRUM_SCENE=forest` opens it. The valley is 1,024 m by 2,304 m, in 8 by 18 tiles of 128 m, on a 2 m grid
(`examples/v1-game/assets/forest-terrain/shape.py`). `generate.py` beside it writes the heights and meshes. Each tile has
levels at 2, 4 and 16 m. Every level keeps the full fine edge and the fine river banks, so it has no stitches
(`scripts/test_forest_terrain.py`). It draws at a `pixel_error` of 3.5.

`ForestValley` in `examples/v1-game/src/forest_terrain.rs` is the one reader. It gives height, slope, ground class and
planting weight at a point, a bed for water, a surface for mist and a collision level. It refuses any file whose hash is
not the one in `valley.json`, and draws only the cooked publication it was bound to. An edit to a height, texture or
route therefore means generating and binding the whole set again.

The generated valley is not in Git. [The provenance record](../../provenance/TERRAIN.md) has the commands and the source
of the survey data. A small copy for tests is in `examples/v1-game/tests/fixtures/navigation/`.

**Its bank boulders and logs are drawn and not solid.** Collision is the height grid alone. Navigation adds the boulders
to a level of its own (`examples/v1-game/src/navigation.rs`).

## Known limits

- **Ground levels can pop.** They switch at once, with no margin and no dissolve. Error is measured in *render* pixels,
  so a step of the frame-rate governor can also change them. Plants solved both problems, and ground has not.
- **`GroundPages` and `GroundReader` have no user** outside their own tests. The renderer publishes selections that
  nothing in a game reads yet.
- **The forest valley has a ground material of its own** (`assets/forest-terrain/surface.wgsl`), which knows that valley's
  river and tile layout. Layered ground does not draw it.
- **There is no digging or overhang, and no more than 2,048 cells a side.** A `Terrain` has one height at a point, and
  every machine makes all of it. [Large worlds](../next/worlds.md) holds what comes next.
- **Grass stands on the finest pages alone**, which reach 110 cells. On cells of a quarter of a metre that is 27 m.
- **Grass throws no shadow** on anything but itself, and that one is worked out from how deep in it a point lies.
- **Grass stands under water too**, where a river or a lake covers a soil that grows it. Ground with a `.shore` has none
  there.
- **A meadow is still brighter from far off.** In a game, plain grass looked down on by 45 degrees gave back 0.11 of the light at
  1.7 m, 0.12 at 6 m, 0.14 at 25 m and 0.15 at 60 m (25 December 2026). Some of that is the haze in between.
- **Grass comes up through a model from a file** and through a floor that is an entity. Only the level's own shapes keep it out:
  a file does not say what of its box is floor and what is a tree's shade.
- **No blades stand in a view that the scene draws again**, such as a lake's mirror on a Mac. The ground there wears the
  colour and light of a whole meadow, as far ground does.
- **Light that comes back from layered ground has the first soil's colour.** So does a reflection of ground outside the
  picture, but for a view that the scene draws again: the ground is in those with all its soils.
