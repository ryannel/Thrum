# Ground: hills to stand on, and large ground that thins with distance

TERRAIN is the ground of a 3D game. It has three parts, and they are not joined up yet.

- **The SDK's `Terrain`** is a grid of heights that a game's characters stand on. **This is what a game maker uses.**
- **Ground pages in `thrum-asset-gpu`** draw a large surface as tiles with several detail levels. A host written against
  the engine crates can use them. The SDK has no call for them.
- **The forest valley in `examples/v1-game`** is a **proving ground**: one fixed valley that tests ground, water,
  navigation and animals together. It is not a feature and nothing should import it.

General terms are in [the glossary](../GLOSSARY.md). [The SDK guide](../../sdk/levels3d.md) teaches `Terrain`.
[VEGETATION](../VEGETATION/DESIGN.md) owns what grows on the ground, and [WATERS](../WATERS/DESIGN.md) what lies in it.

## The shape

### In the SDK

`Terrain::from_heights(rows, cell)` takes rows of heights in metres, `cell` metres apart and centred on the origin
(`crates/thrum/src/level3d/terrain.rs`). A row runs along +X and the rows run along +Z. It can also be a field of a
content record. `LevelMut3d::load` replaces the scene's level with it. The level is part of the world, so it is saved and
replayed with everything else.

A bad grid is refused when it is loaded, not when it is made: uneven rows, fewer than two rows of two, a height that is
not finite, or a cell size that is not a distance.

**A hosted game does not draw a level's `Terrain` today,** nor the models added to a level, although the SDK guide says
they are drawn. The level lists what to show (`Recipe::drawn` in `crates/thrum/src/level3d.rs`), but only a test reads that
list. An SDK game has no good way round it for hills: `Model` offers only boxes, balls, capsules, cylinders and cones.

### In the engine crate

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
- **There is no layered ground material.** Blending soil, moss and rock is a hand-written material hook in the forest
  valley (`assets/forest-terrain/surface.wgsl`), which knows that valley's river and tile layout. It cannot be reused.
- **There is no streaming, digging or overhang.** A `Terrain` is one grid with one height at a point, loaded whole.
