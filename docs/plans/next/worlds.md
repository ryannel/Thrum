# Large worlds
Part 1 is the book page `docs/sdk/worlds.md` as it reads when the work is done. Part 2 is for the builder.

# Part 1. Ground for kilometres, and places on it
A scene can be a whole country: hills to the horizon, roads and rivers through them, and villages that are there when a
player comes near. You say what the ground is and where the places are. Lengths are metres. The examples use the prelude
and `const GROUND: Layer = Layer::new("ground");`.

## Shape the ground
`scene.ground` takes a `Terrain` as well as `Ground::flat()`. This one is 4 km across with a height for every metre:

```rust
const LAND: Noise = Noise::new(44);

fn height(x: Num, z: Num) -> Num {
    LAND.hills(x, z, 900) * 120 + LAND.ridges(x, z, 3_000) * 300
}

fn country(scene: &mut Scene) {
    let land = Terrain::shaped(4_096, 1, height)
        .material(art::soils::GRASS)
        .soil(Soil::new(art::soils::ROCK).steep(24, 34))
        .soil(Soil::new(art::soils::SNOW).above(220, 260))
        .soil(Soil::new(art::soils::MUD).painted(art::MUD_MAP));
    scene.ground(land.on(GROUND));
}
```

- `height` is asked only for the ground somebody is near, or sees. It must give the same answer to the same question, so
  it may use its arguments and constants and nothing else.
- `hills` are round and `ridges` have crests. Both give -1 to 1, as wide as you say, with smaller shapes upon them.
- **From a picture:** put a square, grey 16-bit PNG in `assets/` as `valley.height.png`, and write
  `Terrain::image(art::VALLEY, 1).heights(-20, 600)`: a pixel a metre, black at -20 m and white at 600. Its side is a
  multiple of 64 pixels, such as 4,096, or one more, such as 4,097.
- Ground reaches at most 8,192 m from the middle of the world on each side, on 8,192 cells: 8 km at a height a metre, 16
  km at one every 2 m. [Farther out](#how-far-a-world-may-go) numbers grow coarse: the next country is another scene.

A small `Terrain` from a rule or a content record still goes in with [`level.load`](../../sdk/levels3d.md), soils too.

## Paint it
A soil is what the ground is made of. Put a folder with its pictures under `assets/`, named as the free libraries name
them: a colour, and any of a normal, a roughness, an occlusion and a height or displacement map. `assets/soils/rock/`
becomes `art::soils::ROCK`. A `Color` is a soil too. A later soil lies over earlier ones where all this is true:

| Call | Where it lies |
|---|---|
| `.steep(24, 34)` | None on slopes under 24 degrees, more and more up to 34, and all above |
| `.above(220, 260)`, `.below(4, 2)` | By height, in the same way |
| `.painted(art::MUD_MAP)` | Where a grey picture laid over the whole ground is white |
| `.patchy(40, 0.3)` | On three tenths of the ground, in patches some 40 m wide |
| `.repeats(2.5)` | Changes no place: its picture covers 2.5 m, the size unless said |

Half-way up such a slope both soils are there and mix as they do outdoors: by their own height maps, so stones stay
clear of the mud that fills the gaps. Where more than two would meet, the two with most of it stay. `.steep(ROCK)` and
`.shore(SAND)` on the terrain itself are short for the usual cliff and waterside. A rule asks `level.soil_at(point)` for
a footstep's sound or a tyre's grip, and gets the soil there is more of. Save the function, the height picture, a soil
or a map, and the running game shows it within a second.

## Cut roads and make room

```rust
fn lay(mut level: LevelMut3d) {
    level.pour(Water::river_from((0, -300)).width(9));
    let road = level.lay(Road::through([(500, 300), (-600, -900)]).width(5));
    for bank in level.crossings(road) {
        level.add(Model::new(art::BRIDGE), bank, GROUND);
    }
    level.flatten((-600, -900), 24);
    level.dig((700, 150), 12, 4);
}
```

- **A river** runs downhill from its source to the edge of the ground, or into water poured before it. A hollow deeper
  than 6 m on its way fills as a lake, and the river goes on from the lowest lip. This one makes a lake 900 m across.
- **A road** finds its own way between its points, winding where the ground is steep. It climbs no more than 1 in 8,
  cuts and fills on either side, goes round lakes and crosses rivers poured before it: `crossings` gives where, facing
  over the water. `.soil(art::soils::GRAVEL)` is what it is made of.
- `flatten` levels a site for a house, and `dig` makes a hollow, in play too: a tick later the ground is lower for
  everybody. The ground you gave is never changed, so `level.remove` closes a hole again.
- Run `lay` with `scene.on_enter(lay)`, and see where they went on [the map](#see-it-test-it).

**Caves and overhangs** are models. `level.open(at, 6)` takes the ground away within 6 m, and the model stands in the
gap: `level.add(Model::new(art::CAVE).exact(), at, GROUND)`. `.exact()` makes it solid as it is drawn, not as a box. Let
its rim reach a metre under the ground around it, or light shows through the seam.

## Make places
A place is a part of the scene that its function builds once, the first time somebody comes near:

```rust
const MILL: Place = Place::new("mill");
const FARM: Place = Place::new("farm");
#[derive(Component)] struct Hen;
#[derive(Component)] struct Bed { ripe: Num }

fn villages(scene: &mut Scene) {
    scene.place(MILL, mill).at(-600, -900).radius(60);
    scene.place(FARM, farm).at(500, 300).radius(80).on_wake(ripen);
}

fn mill(here: Here, mut level: LevelMut3d, mut entities: Entities) {
    level.add(Model::new(art::MILL).standing(), here.at(0, 0, 0), GROUND);
    for i in 0..6 {
        let hen = Model::new(art::HEN).standing();
        entities.spawn((here.at(8 + i, 0, 5), hen, Collider3d::sphere(0.2).standing(), Hen));
    }
}

fn farm(here: Here, mut entities: Entities) {
    for i in 0..12 {
        entities.spawn((here.at(i * 2, 0, 0), Model::new(art::CABBAGE), Bed { ripe: Num::ZERO }));
    }
}

fn ripen(here: Here, mut beds: Query<(&Home, &mut Bed)>) {
    for (home, bed) in &mut beds {
        if home.place() == here.place() {
            bed.ripe = (bed.ripe + here.slept().num() / 600).min(1);
        }
    }
}
```

`here.at(x, y, z)` counts from the place's middle, with `y` from the ground at that spot.

- **It wakes** when a player's character is within 200 m of its edge, or `.wakes_at(metres)`, and is ready a moment
  later. **It sleeps** when all of them have been 50 m beyond that for five seconds.
- **Asleep, it is as you left it and nothing in it happens.** Its walls and its entities leave the world. A hen that was
  dead is dead when you come back, and a hole in the wall is still there.
- **No query finds a sleeper,** so a quest that counts hens would think them all gone when the player walks off. Keep
  the count in a resource, or keep the `Entity` and ask `entities.alive(hen)`, which stays true. `entities.asleep(hen)`
  tells a sleeper from one who is there.
- **What its function spawns has a `Home`.** If a hen follows a player away, she sleeps where she is once she is 250 m
  from every player, and wakes when one comes back to that spot. `entities.remove::<Home>(hen)` keeps her awake.
- **To make time pass there,** `on_wake` runs each time it wakes, with `here.slept()`. It does not run the first time,
  when the place's function builds it, nor for strays. To let its rules run on, write `.never_sleeps()`: it is built as
  the scene opens and costs what it costs in every tick.
- Places wake for a caravan with `Wakes` as for a player. No place owns it, so it goes on across the country.

**A hundred places from files.** `scene.place_each(|camp: &Camp| camp.at, pitch)` makes a place of every record. `at` is
a `Site`, written `(x: 640, z: -220, radius: 30)`, and `pitch` reads its record with `camps.get(here.record())`.

## Scatter woods and stones
[`level.plant`](world.md#plant-a-wood) covers the whole ground, and works for stones:

```rust
fn woods(mut level: LevelMut3d) {
    let pines = Plants::of(Model::new(art::PINE)).apart(6).solid(0.3, GROUND);
    level.plant(pines.on(art::soils::GRASS).painted(art::WOODS));
    level.plant(Plants::of(Model::new(art::BOULDER)).apart(35).solid(1.1, GROUND).on(art::soils::ROCK));
}
```

They keep off roads, water and sites cut before them. What must stand just there, add by hand in a place.

## See it, test it
`thrum map country` draws the scene from above into `country.png`, with its soils, roads, water, places, a grid of
coordinates and, for `--at -600,-900`, the height, slope and soil there. An agent can lay a country out by it. In `thrum
mcp`, `map` gives the same and `places` lists each with its state and what it holds.

```rust
#[test]
fn the_mill_remembers() -> Result {
    let mut game = game().test()?;
    game.visit(MILL)?;
    let hen = game.find::<With<Hen>>()[0];
    game.run(move |mut entities: Entities| entities.despawn(hen))?;
    game.visit(FARM)?;
    assert_eq!(game.find::<With<Hen>>().len(), 0);
    game.visit(MILL)?;
    assert_eq!(game.find::<With<Hen>>().len(), 5);
    Ok(())
}
```

`visit` moves the first player to a place, and steps until the one he left sleeps and this one is awake.

**Save it.** When hens are made from a prefab, [`keep.all(HEN)`](../../sdk/saves.md#keep-the-things-in-a-level) finds
the sleeping ones too, and `respawn` puts each back to sleep in its place. If you have changed the ground since, each
stands as high above the new ground as it stood above the old.

## What a player sees and waits for
- **Far ground** is drawn with fewer triangles, and changes shape and colour too slowly to see. There is never a hole:
  ground that has not come yet is shown coarser, and sharpens. What stands far off stands on the ground as it is drawn.
- **A far place** is shown by a small shape that the tool makes of it, from any distance. The place itself takes over
  once it is awake and its models are there. If they are late, the shape stays.
- **Rules never see any of that.** The ground they ask is always the finest. On the Mac and the iPhone it is on the
  disk. In Chrome it comes over the net a kilometre ahead of the players. If one outruns it, the world stands still
  until it is there, and nobody falls through.
- **In a match** every machine wakes the same places in the same tick, for all players together. A guest whose ground is
  late waits alone, reads "catching up", and is dropped after ten seconds. A host who waits holds up everyone, so host
  from a Mac or with `thrum serve`.

## How far a world may go
Numbers grow coarser away from the middle: the finest step is 0.25 mm at 4 km, 0.5 at 8, 1 at 16 and 2 at 32. Out to 8
km, the edge of a `Terrain`, anything works, though a creep of 0.1 m/s is an eighth off there. To 16 km drive and fly. A
move past 32 km refuses the tick.

## When something goes wrong
| Code | What happened | What to do |
|---|---|---|
| T0631 | A terrain is too large, or a height picture has 8 bits or an odd size | The message names the nearest size |
| T0632 | A height function gave two answers for one point | Take what changes out of it. The message names the point |
| T0633 | No way for a road without a cut or a bank of 12 m | Move the point it names, or give a point on the way |
| T0634 | Two places have one name, or one built outside its radius | Rename it, or take the radius in the message |
| T0635 | The models near a place need more memory than the device gives | The message lists the largest |

# Part 2. Build notes
Measured on 24 December 2026 on an M3 Max at a load of 30 to 85, as medians unless said. GPU times come from headless
Chrome's own timers, for a page that draws 4 km of ground and nothing else, at 720 lines. "Wasm" ran in Node. **Nothing
has run on an iPhone.** Part 1's river, road and sites were worked out on Part 1's own ground.

## What exists, and what becomes of it
| Part | Becomes |
|---|---|
| `Terrain` as one grid and one mesh (`level3d/terrain.rs`, `hosted/level_models.rs`) | Drawn and stood on by tiles |
| `Heightfield` (`thrum-sim3d/src/fixed/heightfield.rs`) | Reads tiles from a source, walks a ray cell by cell |
| Recipe, `Built`, pins for rewind (`thrum/src/level3d.rs`) | Split by place |
| `GroundPages`, `GroundReader`, stitches (`thrum-asset-gpu/src/ground/`), `MeshLod`, the forest's soils | Deleted |

## The shape
```text
Terrain (function or picture) and soils      declared by the scene, so every machine has it
  + cuts: roads, water, sites, holes         in the level's recipe: world state
  = Land::tile(x, z, stride)                 a pure function: 65 x 65 heights and soils
      -> the root: strides 8 and coarser     always held; courses and levels are worked out on it
      -> rules: collision, soil, plants      stride 1 only, never wrong
      -> picture: pages, by distance         strides 1 to 64, may be late
```

A new crate without a GPU, `thrum-land`, holds `Land`, its packs and `Noise`. The world owns cuts, which places are
awake and since when, their pieces and their folded entities: all of it is saved, rewound and sent to a joiner. Tiles,
collision trees, courses and ways are derived, in fixed caches. Pages, far shapes and models belong to each screen.

## Decisions: the ground
1. **One tile feeds the rules and the picture,** with 64 cells a side, `f32` heights and [the one
   diagonal](../TERRAIN/DESIGN.md#decisions-that-bind). Within 110 m the drawn triangles are those a player stands on.
2. **A scene declares its ground,** so a joiner and a restored world have it without running a rule. Today an image
   carries every height. `level.load` stays, for small ground.
3. **Its name is what it is made of.** `multiplayer/identity.rs` hashes the rules' source, which holds the height
   function, and every content record. Add size, cell, soils and the hashes of the height picture and painted maps. Then
   a guest with other ground gets T0802, a recording T0902, and tiles kept under that name go with any edit. Naming it
   by 1,024 of its heights lost: they missed a new hill of 20 m nine times in ten. A `Kept` thing saves the ground's
   height under it, so a save outlives an edit.
4. **Tiles are made when asked for.** Part 1's `height`, ten octaves, makes one in 0.4 ms, 0.3 in Wasm. Workers make the
   picture's; a rule makes its own on the spot and keeps the last 2,048, 35 MB. One in sixteen is made twice in a `dev`
   build, for T0632. `Noise` is gradient noise in five octaves, each half as wide and two fifths as high.
5. **Every machine holds the root:** for 4 km 85 tiles, made in 34 ms on one core, or 0.35 MB from a picture. **Roads,
   rivers, lakes and sites take course and height from it,** and finer ground is cut or raised to them, so laying them
   waits for no pack. Judged on every metre instead, 150 of 151 roads still passed.
6. **Pictures are cooked into packs** of 4 × 4 tiles of one stride, some 37 KB each and 13 MB for 4 km. Heights are
   predicted from three neighbours and Rice coded: 0.54 bytes each on a survey of real mountains, as small as `zstd` at
   its best and with no library to ship. A tile unpacks in 13 µs, 59 in Wasm. Any static host serves a pack, named by
   its hash. A picture of 4,096 repeats its last row and column.
7. **A rule is never answered wrongly, but may have to wait.** When Chrome lacks a pack, the call notes it and returns
   nothing, as a refused query does (`Level3d::refuse`). The tick is undone whole and tried again when the pack is
   there. Packs within 1 km of every player are fetched ahead, 20 s at 50 m/s. Coarse heights instead would differ
   between machines. `step` in `game.rs` drops scene requests and settings after a refusal; a wait must keep them. To
   [the session](../SESSION/DESIGN.md) this is a guest who cannot step, closed after 600 ticks. A joiner fetches first.
8. **Rays walk** from tile to 8 × 8 block to cell by each one's lowest and highest height; today 1.4 km takes 8.7 ms.
   **Where a function's tile is not made, a ray asks for the heights beside its line alone,** two a cell: 0.3 ms, where
   30 whole tiles would take 12. The answer is the same, so machines agree. The root holds the range of each fine tile
   of a picture, so in Chrome a ray waits only for ground it may touch.
9. **One origin, 16 km across.** `Number` is an exactly rounded `f32`, not fixed point. Walks at 1.4 and 5 m/s came
   within 0.8 % of their length out to 30 km, and a stack slept after the same 30 ticks everywhere. An origin that moves
   with the player lost: four players have four.
10. **A road is a search** over the root for the shortest way under 1 in 10, with a price for cuts, then the profile of
    1 in 8 with the least cut. Between 200 pairs of random points a straight road stood 24 times and a searched one 190,
    1.3 times as long, in some 30 ms. **A river is a flood** from its source through the lowest open cell, 1 ms. It
    meets one deep hollow as a rule, and five at most.

## Decisions: its picture
11. **A quadtree of one grid, 32 × 32 cells, whose vertices slide.** Patches double in size at each doubling of
    distance, from 128 cells out. In the last 14 % of its ring a patch slides each odd vertex onto its even neighbour,
    so it already is the coarser patch when that takes over. This is
    [CDLOD](https://aggrobird.com/files/cdlod_latest.pdf) on our diagonal. **`ring × (2 × start − 1)` must be at least
    the diagonal of a patch twice as large,** here 128 × 0.72 against 90.5, or a patch slides beside one that has not
    finished. Distance is measured through the lens, down to a quarter for a long one. The ring is a quality setting
    that the governor never moves. 0.49 M triangles take 0.10 to 0.17 ms.
12. **A late page is a pretended distance.** Selection and sliding read one number: the greater of the distance to the
    eye and, for each late page, `ring × stride` less the distance to that page. It never changes faster than a metre a
    metre, which is all the rule above rests on, so no edge can open. When the page comes, its number sinks over 0.3 s.
    A patch carries the late pages that reach it, one that lies flat over it too, eight at most; one with more counts as
    late itself. In 2,520 pictures with 2 to 50 % of the fine pages late or arriving, or all of them late ahead, there
    was no hole. Without it 96 of 180 had one.
13. **What lost.** *Nested grids* stream by the ring, not by the tile. *Triangles bisected on the GPU*
    ([CBT](https://arxiv.org/abs/2407.02215)) shine on planets; here a CPU picks 331 patches. *Mesh shading* was [36 %
    slower](../MESH-SHADING/DESIGN.md), and Chrome has none. *A simplified mesh at each node* needs a cook after each
    edit. *Virtual geometry* holds the ground twice. *Skirts* break contact shadows. *Voxels* cost far more.
14. **Things stand on the ground as drawn.** Beyond the first ring it is not the solid one: off by 0.4 of a pixel on
    rough ground, 1.3 at the 95th percentile, 3 at worst, and more on a larger screen. So a frame moves each model by
    drawn less solid height at its foot, and a place's pieces by the one number at its middle; plants read the page in
    their vertex shader. **A coarse tile widens each cut by its stride,** so a site is flat, a road whole and a river
    open at any distance. The Sun maps draw the same patches in the same shape, so ground does not shade itself.

## Decisions: the soils
15. **Near ground: two soils and a share at each height.** A pixel reads the soils of its triangle's three corners,
    merges equal ones, takes the three largest, usually one, and lets their height maps decide. So the cost is bounded
    whatever is painted, with up to 128 soils. One soil at each height is [a large shooter's
    way](https://advances.realtimerendering.com/s2023/). Its makers call hard edges the fault, had artists draw each
    meeting, and were moving to two soils and a threshold. Here that costs little: at 1280 × 720 0.29 ms against 0.26
    for one soil, 0.35 against 0.25 when all in view is a meeting, 0.41 against 0.37 at 1080 lines.
16. **Far ground is painted once into its page,** at four texels a cell: colour, normal, roughness. A patch knows its
    page, so this is a virtual texture without the page table and readback of the usual one, and costs a frame no more.
    Over the sliding band a pixel mixes in the coarser page. Seen from 160 m up, 4 % of its pixels are more than 12 of
    255 off the same ground shaded at every metre, and the worst change of level on a flight alters 20 pixels. At two
    texels it is 11 % and 15. Reading soils and normals at the page's own stride lost: 14 % and 2,255. A texel asks for
    slope at its own spacing, so rock thins, from 33 % of rough ground to 29 at 2 km. Roads and rivers are painted by
    the share of a texel they cover, so a narrow one fades and never breaks.
17. **What a page costs.** Its source, from Part 1's function, takes 6.4 ms on one core and 5.7 in Wasm, or 0.5 at one
    texel a cell. The GPU paints it in 0.1. At 50 m/s three or four a second are painted. All are painted first at one
    texel and again at four, those in view first: 0.1 s on the Mac's workers, 2 s in Chrome (calculated). An edit paints
    them again; a new height picture of 4,097 squared takes 0.3 s more.
18. **Fixed memory.** 128 painted pages are 71 MB; 4 km needs 88 and 8,192 cells 110. Heights and near soils take 7. An
    iPhone starts at two texels, 19 MB. A page without room counts as late.
19. **A material's four slots.** The clouded, wet scene uses all 16 textures of the portable limit
    (`light_group_binding.rs`). Ground binds one array with both pictures of each soil (colour and height; normal,
    roughness and occlusion), the near soils and the painted pages, and keeps the fourth for snow or wetness in play.
    Soils are 1,024 pixels, 22 MB for eight. In Chrome their smallest 128 pixels come first, 0.4 MB.

## Decisions: the places
20. **A place is a declared part of one scene.** A scene replaces the world. A grid of cells needs a tool.
21. **Waking is a rule and never a load.** The tick decides it from where characters stand, so matches, replays and
    rewinds agree, and files matter to the picture alone. Pieces stand up at 200 a tick, then the entities come.
22. **Each place has its own `Built`.** An edit goes through every piece today: one more takes 0.5 ms among 1,000 and 8
    among 16,000. Ties go by the scene's own part first, then places by name.
23. **Sleepers fold: they leave the columns.** Disabling them lost: beside 2,000 awake, 50,000 disabled raise a tick of
    three rules from 3.2 to 9.7 ms and take 1.9 s to disable. Their rows are written as a world image writes them,
    behind an `Arc`, and read back under their old `StableId`s. A fold costs a tick nothing and a rewind a pointer.
    `thrum-core` needs `fold` and `unfold`, undone like a despawn and a spawn, and the folded identities for `asleep`.
24. **A stray folds alone, where she lies,** and wakes at 200 m from that spot, whether or not her place is awake.
    Within her place's circle she folds with it. Brought home, a chasing guard would vanish; woken with her place, she
    would fold again.
25. **Saves keep today's meaning.** `keep.all` reads folds, and `Kept` remembers each `Home`. A restored place runs its
    builder, and what that spawns of a kept prefab gives way to the saved ones. Broken walls are the game's to save.

## Decisions: what arrives, and when
26. **A place's art streams as one set:** the products its pieces and entities name, known once it wakes, switched in
    whole. From 200 m there are 40 s at a run and 4 s at 50 m/s, in which 20 Mbit/s bring 10 MB. `wakes_at` buys more.
27. **A far shape stands in.** `thrum run` builds each place once without a window, joins and simplifies its models with
    the cooker's `meshopt` to 2,000 triangles and one 256-pixel picture: 10 MB for a hundred (estimate). It hands over
    by [the plants' dissolve](../VEGETATION/DESIGN.md#each-pixel-belongs-to-one-tier).
28. **Budgets,** to be checked on each device: 1,024 MB of places' art on the Mac, 384 in Chrome, 256 on an iPhone. Over
    it the farthest place gives way to its shape. At most 2 MB a frame are uploaded in play.
29. **The first picture** needs the root and some 110 pages at one texel a cell: 90 ms of one core, shared among the
    Mac's. In Chrome, from a picture, it is 1.3 MB: root, 12 packs and small soils, with none for roads and rivers, and
    then the place a player starts in. A kilometre of rules' ground follows, 2.4 MB.

## What changes in world.md
- [world.md](world.md#the-level-contract) is a design, not built yet. **T0622** now takes `scene.ground` as ground. A
  planting on it has no list and no limit of 20,000: its plants and trunks are part of each tile. A tile's key holds the
  cuts that reach it, so a road remakes only its own.
- **`Water::river_from`** joins `river`. On a scene's ground, courses, levels and brims are found on the root, and tiles
  raise any bank that finer ground leaves below the water. T0621 still refuses a river by points that cuts over 6 m.
- **Drawing goes by squares of 256 m,** one water map each, within 512 m, and the 16 bodies are for each map. At 1 m
  cells within 128 m and 2 m beyond, that is some 60 MiB (calculated), where one box round a river 3 km long can take 56
  a layer. Farther water is painted, smooth, on tiles that lie at its level. A map now refuses a river that reaches its
  edge (`thrum-water-model/src/map.rs`): it needs an end that goes on in the next map.

## Measure before building
**Before slice 1,** the patches in ten Sun maps, 2.5 M triangles, in the real renderer on the Mac and in Chrome: over 2
ms, maps beyond 256 m take coarser ones. On an iPhone the soils' cost, two texels against four, and the memory it gives
before the system ends a game. **Before 2,** a wait in Chrome at 20 Mbit/s and 100 ms, which should take 0.2 s. **Before
4,** `fold` with 500 entities. **Before 5,** a river across the edge of two water maps: no line in its waves.

## Slices
Each lands with its part of the page. Slices 1, 2, 5, 6 and 7 close with a look review in motion, by somebody who did
not build them, at noon and a low Sun, on the Mac and in Chrome. So far only stills of made-up soils were judged.
1. **The layered ground of one valley:** `Soil`, `Terrain::shaped`, `Noise`, `soil_at`, tiles, patches, painted pages,
   for 1 km held whole. *Proof:* a walk through a valley of four soils, one painted, with a page in ten late or
   arriving, has no hole; no change of level moves a pixel by 10 cm or more than 100 pixels by 12 of 255; a frame costs
   no more than with today's one mesh; a saved soil and a saved function show within a second.
2. **Kilometres:** the root, pictures, packs, rays, the wait, the ground's name, models on drawn ground, `thrum map`.
   *Proof:* 4 km from a picture and 16 from a function open within 0.2 s of slice 1's valley; a ray of 1.4 km takes
   under 0.1 ms over tiles held and under 1 ms over ground never asked for; in Chrome a car outruns a slow server, the
   world waits, and the recording gives the Mac's digest; a guest with one soil changed is refused.
3. **Roads, sites, holes and caves.** *Proof:* Part 1's road, without its river, is driven without a jolt and seen whole
   from 1 km; nobody who walks through the cave sees light in its seam; 50 holes dug in play keep every tick under 4 ms.
4. **Places** that wake, sleep and fold. *Proof:* Part 1's test; a hen led 3 km off sleeps there, is met there again and
   is `alive` throughout; among a hundred places of 300 pieces and 50 entities, a tick costs what the awake one costs
   alone, and waking takes no tick over 4 ms; rewound and replayed across a waking, one digest on the Mac and in Chrome.
5. **Rivers and lakes for kilometres,** after world.md's slices 2 and 3. *Proof:* a boat follows Part 1's river from
   source to edge through its lake, with no line where maps meet, and the road crosses it on its bridge.
6. **Woods and stones over all of it,** after world.md's slice 4. *Proof:* 200,000 pines on 4 km keep the frame of
   20,000, none stands on a road, and a trunk 3 km out stops a runner where he sees it.
7. **Far shapes and streamed art.** *Proof:* a drive at 50 m/s past ten villages, with more art than the budget, has no
   late frame and no place that pops, also behind a slow server. From 300 m and 1 km a village stands on its hill.
8. **Worlds that last:** `place_each`, saves, matches, and, after [minds.md](minds.md)'s slice 1, long ways that follow
   the `Road`s beyond the ground made for walking. *Proof:* four players in four corners and a late joiner agree for ten
   minutes; a restored world has every hen where she was, and none under ground that was raised by 5 m since.
9. **One ground.** The forest valley moves over and TERRAIN's design becomes this one. *Proof:* its captures pass a
   review beside the old ones, and `examples/v1-game` holds no ground code.

## Still open
- **For the owner: may the 3D template carry four photographed soils under CC0,** some 11 MB? Until then it has four
  that Thrum makes itself, and no slice waits.
- **Chrome paints on its one thread.** A tile is a pure function, so a web worker with its own copy of the game could
  make them, if painting costs pictures.
- **Light by ray** near the ground may leak on slice 1's stride-2 tiles. **Models have one level,** so a near village
  draws every triangle: slice 7 will show whether that holds.
