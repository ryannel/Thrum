# Large worlds
Part 1 is the book page `docs/sdk/worlds.md` as it reads when the work is done. Part 2 is for the builder.

# Part 1. Ground for kilometres, and places on it
A scene can be a whole country: hills to the horizon, roads and rivers through them, and villages that are there when a
player comes near. You say what the ground is and where the places are. Lengths are metres. The examples start with
`use thrum::prelude::*;` and `const GROUND: Layer = Layer::new("ground");`.

## Shape the ground
`scene.ground` takes a `Terrain` as well as `Ground::flat()`. This one is 4 km across with a height for every metre:

```rust
const LAND: Noise = Noise::new(7);

fn height(x: Num, z: Num) -> Num {
    LAND.hills(x, z, 900) * 120 + LAND.ridges(x, z, 3_000) * 300
}

fn country(scene: &mut Scene) {
    let land = Terrain::shaped(4_096, 1, height)
        .material(art::soils::GRASS)
        .soil(Soil::new(art::soils::ROCK).steep(32, 45))
        .soil(Soil::new(art::soils::SNOW).above(260, 320))
        .soil(Soil::new(art::soils::MUD).painted(art::MUD_MAP));
    scene.ground(land.on(GROUND));
}
```

- `height` is asked only for the ground somebody is near, or sees. It must give the same answer to the same question, so
  it may use its arguments and constants and nothing else. `Noise` is from -1 to 1, on hills as wide as you say.
- **From a picture:** put a grey 16-bit PNG in `assets/` as `valley.height.png`, and write
  `Terrain::image(art::VALLEY, 1).heights(-20, 600)`: a pixel a metre, black at -20 m and white at 600.
- Ground reaches at most 8,192 m from the middle of the world on each side, on 8,192 cells: 8 km at a height a metre, 16
  km at one every 2 m. [Farther out](#how-far-a-world-may-go) numbers grow coarse. A flight to the next country is
  another scene.

A small `Terrain` that a rule makes or a content record holds still goes into the level with
[`level.load`](../../sdk/levels3d.md). It takes the same soils.

## Paint it
A soil is what the ground is made of. Put a folder with its pictures under `assets/`, named as the free libraries name
them: a colour, and any of a normal, a roughness, an occlusion and a height or displacement map. `assets/soils/rock/`
becomes `art::soils::ROCK`. A plain `Color` is a soil too.

Later soils lie over earlier ones. A soil goes where all that you say of it is true:

| Call | Where it lies |
|---|---|
| `.steep(32, 45)` | None on slopes under 32 degrees, more and more up to 45, and all above |
| `.above(260, 320)`, `.below(4, 2)` | By height, in the same way |
| `.painted(art::MUD_MAP)` | Where a grey picture laid over the whole ground is white |
| `.patchy(40, 0.3)` | On three tenths of the ground, in patches some 40 m wide |
| `.repeats(2.5)` | Changes no place: its picture covers 2.5 m, the size unless said |

Two soils meet as they do outdoors: where their own height maps say, stones stay clear of the mud that fills the gaps.
`.steep(ROCK)` and `.shore(SAND)` on the terrain itself are short for the usual cliff and waterside. A rule asks
`level.soil_at(point)` for a footstep's sound or a tyre's grip, and it is the soil the player sees there.

Save the function, the height picture, a soil or a map, and the running game shows it within a second.

## Cut roads and make room
```rust
fn lay(mut level: LevelMut3d) {
    level.pour(Water::river([(-1_400, -900), (-600, -300), (200, -250), (1_300, 400)]).width(9));
    let road = level.lay(Road::through([(-900, 420), (-300, 260), (120, -600), (420, -1_300)]).width(5));
    for bank in level.crossings(road) {
        level.add(Model::new(art::BRIDGE), bank, GROUND);
    }
    level.flatten((420, -1_300), 24);
    level.dig((310, 40), 12, 4);
}
```

A road finds its own height: it follows the ground, no steeper than 1 in 8, and cuts or fills on either side.
`.soil(art::soils::GRAVEL)` is what it is made of. It stops at a river that was poured before it, and `crossings` gives
where, facing over the water. `flatten` levels a site for a house, and `dig` makes a hollow, in play too: a tick later
the ground is lower for everybody. Run `lay` with `scene.on_enter(lay)`. The ground you gave is never changed, so
`level.remove` closes a hole again.

**Caves and overhangs** are models. `level.open(at, 6)` takes the ground away within 6 m, and the model stands in the
gap: `level.add(Model::new(art::CAVE).exact(), at, GROUND)`. `.exact()` makes it solid as it is drawn, where other
models from files are solid as a box. Let its rim reach a metre under the ground around it, or light shows through the
seam.

## Make places
A place is a part of the scene that is built when somebody comes near. Its function builds it once, the first time:

```rust
const MILL: Place = Place::new("mill");
const FARM: Place = Place::new("farm");
#[derive(Component)] struct Hen;
#[derive(Component)] struct Bed { ripe: Num }

fn country(scene: &mut Scene) {
    scene.place(MILL, mill).at(420, -1_300).radius(60);
    scene.place(FARM, farm).at(-300, 260).radius(80).on_wake(grow);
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

fn grow(here: Here, mut beds: Query<(&Home, &mut Bed)>) {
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
- **Asleep, it is as you left it and nothing in it happens.** Its walls and its entities leave the world, and no query
  finds them. A hen that was dead is dead when you come back, and a hole in the wall is still there.
- **What its function spawns has a `Home`.** If a hen follows a player away, she sleeps once she is far from every
  player, and wakes with her mill. `entities.remove::<Home>(hen)` keeps her awake for good.
- **To make time pass there,** `on_wake` runs as it wakes, with `here.slept()`. To let its rules run on, write
  `.never_sleeps()`: it is built as the scene opens and costs what it costs in every tick.
- A caravan that no place owns goes on across the country. Give it `Wakes` and places wake for it as for a player.

A place is not a scene. Walk from place to place; cut from scene to scene.

**A hundred places from files.** `scene.place_each(|camp: &Camp| camp.at, pitch)` makes a place of every record of a
content type. `at` is a `Site`, written `(x: 640, z: -220, radius: 30)`, and `pitch` reads its own record with
`camps.get(here.record())`.

## Scatter woods and stones
[`level.plant`](world.md#plant-a-wood) covers the whole ground, and works for stones:

```rust
fn grow(mut level: LevelMut3d) {
    let pines = Plants::of(Model::new(art::PINE)).apart(6).solid(0.3, GROUND);
    level.plant(pines.on(art::soils::GRASS).painted(art::WOODS));
    level.plant(Plants::of(Model::new(art::BOULDER)).apart(35).solid(1.1, GROUND).on(art::soils::ROCK));
}
```

They keep off roads, water and sites that were cut before. What must stand just there, add by hand in a place.

## See it, test it
`thrum map country` draws the scene from above into `country.png`, with its soils, roads, water, places, a grid of
coordinates and, for `--at 420,-1300`, the height, slope and soil there. An agent can lay a country out by it without
opening the game. `thrum mcp` has the same as `map`, and `places` lists each with its state and what it holds.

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
the sleeping ones too, and `respawn` puts each back to sleep in its place.

## What a player sees and waits for
- **Far ground** is drawn with fewer triangles, and changes shape too slowly to see. There is never a hole: ground that
  has not come yet is shown coarser, and sharpens.
- **A far place** is shown by a small shape that the tool makes of it, from any distance. The place itself takes over
  once it is awake and its models are there. If they are late, the shape stays.
- **Rules never see any of that.** The ground they ask is always the finest. On the Mac and the iPhone it is on the
  disk. In Chrome it comes over the net a kilometre ahead of the players; if one outruns it, the world stands still
  until it is there, and nobody falls through.
- In a match every machine wakes the same places in the same tick, for all players together.

## How far a world may go
| From the middle | A step is as fine as | Good for |
|---|---|---|
| 4 km | 0.25 mm | Anything |
| 8 km | 0.5 mm | Anything, though a creep of 0.1 m/s is an eighth off. The edge of a `Terrain` |
| 16 km | 1 mm | Driving and flying |
| 32 km | 2 mm | The end of the world. A move past it refuses the tick |

## When something goes wrong
| Code | What happened | What to do |
|---|---|---|
| T0631 | A terrain is too large, or a height picture has 8 bits and would make steps | Fewer cells, or 16 bits |
| T0632 | A height function gave two answers for one point | Take what changes out of it. The message names the point |
| T0633 | A road needs a cut or a bank of more than 12 m | Move the point it names, or let it wind |
| T0634 | Two places have one name, or one built outside its radius | Rename it, or take the radius in the message |
| T0635 | The models near a place need more memory than the device gives | The message lists the largest |

# Part 2. Build notes
Measured on 24 December 2026 on an M3 Max at a load of 30 to 85, as medians unless said. GPU times come from headless
Chrome's own timers, for a page that draws 4 km of ground and nothing else. "Wasm" ran in Node. **Nothing has run on an
iPhone.** Part 1's code compiles against stubs without bodies.

## What exists, and what becomes of it
| Part | Becomes |
|---|---|
| `Terrain` as one grid and one mesh (`level3d/terrain.rs`, `hosted/level_models.rs`) | Drawn and stood on by tiles |
| `Heightfield` (`thrum-sim3d/src/fixed/heightfield.rs`) | Reads tiles from a source, walks a ray cell by cell |
| Recipe, `Built`, pins for rewind (`thrum/src/level3d.rs`) | Split by place |
| `GroundPages`, `GroundReader`, stitches (`thrum-asset-gpu/src/ground/`) | Deleted: only their tests use them |
| `MeshLod` and the forest's own soils | Deleted when the forest moves over |
| Water and planting ([world.md](world.md#the-level-contract)) | Kept, with [three changes](#what-changes-in-worldmd) |
| Ways ([minds.md](minds.md)) | Kept |

**Today at this size,** 4,097 × 4,097 heights take 0.66 s to work out and 67 MB to hold, and one mesh of them would be
800 MB (calculated). A ray of 1.4 km takes 8.7 ms, because it looks at every cell in its box.

## The shape
```text
Terrain (function or picture) and soils      declared by the scene, so every machine has it
  + cuts: roads, water, sites, holes         in the level's recipe: world state
  = Land::tile(x, z, stride)                 a pure function: 65 x 65 heights, normals, soils
      -> rules: collision, soil, plants      stride 1 only, never wrong
      -> picture: pages, by distance         strides 1 to 64, may be late
```

A new crate without a GPU, `thrum-land`, holds `Land`, its packs and `Noise`, for `thrum`, `thrum-cook` and
`thrum-asset-gpu`. The world owns cuts, which places are awake and since when, their pieces and their folded entities:
all of it is saved, rewound and sent to a joiner. Tiles, collision trees and ways are derived, in caches of a fixed
size. Pages, far shapes and models belong to each screen.

## Decisions: the ground
1. **One tile feeds the rules and the picture.** It has 64 cells a side, `f32` heights and [the one
   diagonal](../TERRAIN/DESIGN.md#decisions-that-bind). Under a player's feet the drawn triangles are those he stands
   on, bit for bit. A second, cooked collision would have to be kept in step, as the forest valley's is.
2. **A scene declares its ground.** Loaded by a rule, a joiner and a restored world would need a function they never
   ran, which is why an image carries every height today. A declared ground needs a name alone: a hash of its size, its
   cell and 1,024 heights at fixed scattered points. `level.load` stays as it is, for small ground.
3. **Tiles are made when asked for.** A function of eight octaves makes one in 0.16 ms, on the Mac and in Wasm. Workers
   make the picture's; a rule makes its own on the spot and keeps the last 2,048, 35 MB. A `dev` build makes one in
   sixteen twice, for T0632.
4. **Pictures are cooked into packs** of 512 m, with strides 1, 2 and 4, and one root pack with all coarser. Heights are
   predicted from three neighbours and Rice coded: 0.55 bytes a height on a survey of real mountains, as small as `zstd`
   at its best and with no library to ship. A tile is 2.4 KB and unpacks in 13 µs, 59 in Wasm. So 4 km is 9 MB, or 15
   when every metre is rough. A pack is an ordinary product named by its hash: any static host serves it and Chrome
   checks it, which it could not do with a range of one large file.
5. **A rule is never answered wrongly, but may have to wait.** When Chrome lacks a pack, the call notes it and returns
   nothing, as a refused query does (`Level3d::refuse`). The tick is undone whole and tried again with the same inputs
   when the pack is there. Packs within 1 km of players are fetched ahead, 20 s at 50 m/s. Coarse heights instead would
   differ between machines. `step` in `game.rs` drops scene requests and settings after a refusal; a wait must keep
   them.
6. **Rays walk** from tile to 8 × 8 block to cell by each one's lowest and highest height. Answers and their order do
   not change, which `tests/oracle.rs` holds.
7. **One origin, 16 km across.** `Number` is an exactly rounded `f32`, not fixed point. Walks at 1.4 and 5 m/s came
   within 0.8 % of their length out to 30 km, and ten stacked crates slept after the same 30 ticks everywhere. A creep
   of 0.1 m/s was 3 % off at 4 km, 12 at 8 and 17 at 16. An origin that moves with the player lost: four players have
   four.

## Decisions: its picture
8. **A quadtree of one grid, 32 × 32 cells, whose vertices slide.** Patches double in size at each doubling of distance,
   from 128 cells out. In the last 14 % of its ring a patch slides each odd vertex onto its even neighbour, so it
   already is the coarser patch when that takes over. This is [CDLOD](https://aggrobird.com/files/cdlod_latest.pdf) on
   our diagonal. **`ring × (2 × start − 1)` must be at least the diagonal of a patch twice as large,** here 128 × 0.72
   against 90.5, or a patch slides beside one that has not finished. A test holds it, and this is what breaking it
   costs:

   | 240 pictures of a flight, 960 × 540 | Holes, in pixels | Worst swap: pixels moved over 10 cm |
   |---|---|---|
   | 32 cells, sliding from 0.86 of the ring | 0 | 0 |
   | The same without sliding | 7,396 | 777 |
   | 64 cells, heights alone sliding, from 0.7 | 3,223 | 300 |

9. **What lost.** *Nested grids* draw as much, and their unit is a ring where ours is the tile that streams. *Triangles
   bisected on the GPU* ([CBT](https://arxiv.org/abs/2407.02215)) shine on planets; here a CPU picks 331 patches. *Mesh
   shading* was [36 % slower on this Mac](../MESH-SHADING/DESIGN.md), and Chrome has none. *A simplified mesh at each
   node*, as in [a large shooter](https://advances.realtimerendering.com/s2023/), saves triangles we are not short of
   and needs a cook after each edit. *Virtual geometry* holds the ground twice.
10. **What it costs** at 1280 × 720: of 331 patches 240 are seen, 0.49 M triangles in 0.10 ms. A first ring of 192 cells
    draws 0.80 M in 0.16 ms. The ring is a quality setting that the governor never moves. The Sun maps draw the same
    patches in the same shape, so ground does not shade itself: 2.5 M triangles in ten maps, not timed.
11. **Pages are fixed memory:** 512 in an atlas of 2,144 × 1,072, 67 samples a side. The vertex shader reads a height in
    `r32float`; normal, soil and shade are `rgba8unorm`. That is 18 MB on every device. At 50 m/s ten a second are
    written, 36 KB each. While one is late its parent is drawn; then its patches start slid shut and open over 0.3 s.
    Light reads the page's normal, so it does not change with distance. Last frame's place is slid for last frame's eye.

## Decisions: the soils
12. **One soil at each height.** A pixel reads the soils of its triangle's three corners, usually one and the same, and
    their height maps decide which shows. So the cost is bounded whatever is painted, with up to 256 soils. The same
    shooter came to this from 32 masks. Half-way in `.steep(32, 45)` is a choice for each height by fixed noise.

    | GPU of the ground from eye height | 720p, median | 1080p, fastest tenth |
    |---|---|---|
    | One soil | 0.27 ms | 0.35 ms |
    | **Three corners, equal ones read once** | 0.29 | 0.38 |
    | Each corner's picture turned at random, to hide repeats | 0.40 | 0.63 |
    | Two soils and a share at four heights | 0.79 | 1.44 |
    | Eight soils by weight | 1.17 | 2.66 |

    Plain corners show a metre's saw teeth where rock meets grass. Moving the point by noise breaks them up, for 0.2 ms.
    Over 45 degrees a soil is read from the side too, which added nothing measurable.
13. **Four textures, in a material's four slots.** The clouded, wet scene uses all 16 of the portable limit
    (`light_group_binding.rs`). Ground binds colour with occlusion; normal, roughness and height; the page; and keeps
    the fourth for snow or wetness in play. Soils are layers of the first two, all 1,024 pixels: 22 MB for eight. In
    Chrome their smallest 128 pixels come first, 0.4 MB.
14. **No virtual texture yet.** The largest games paint soils, roads and decals once into cached pages. That pays when
    many meet in a pixel, and costs a page table, a readback and a cache. Corners are near the price of one soil. Take
    it up when roads and decals pass 1 ms.

## Decisions: the places
15. **A place is a declared part of one scene's level and entities.** A scene replaces the world. A grid of cells needs
    a tool to say what is in which, and players meet villages, not squares.
16. **Waking is a rule and never a load.** The tick decides it from where characters stand, so matches, replays and
    rewinds agree, and files matter to the picture alone. Pieces stand up at 200 a tick, nearest first, then the
    entities come.
17. **Each place has its own `Built`.** An edit goes through every piece today: with 16,000 standing one more takes 8 ms
    and 300 more 21; with 1,000, 0.5 and 1.4. Ties go by the scene's own part first, then places by name.
18. **Sleepers fold: they leave the columns.** `Entities::disable` seems made for this. But beside 2,000 awake, 50,000
    disabled raise a tick of three rules from 3.2 to 9.7 ms, and take 1.9 s to disable. So their rows are written as a
    world image writes them, behind an `Arc`, and removed. Waking reads them back under their old `StableId`s: an
    `Entity` kept elsewhere is dead meanwhile and alive again after. A fold costs a tick nothing and a rewind a pointer.
    `thrum-core` needs `fold(handles)` and `unfold(bytes)`, undone like a despawn and a spawn. A stray with a `Home`
    folds by itself, 250 m from every player; folding it with its place would take a chasing guard from before a
    player's eyes.
19. **Saves keep today's meaning.** `keep.all` reads folds, and `Kept` remembers each `Home`. A restored place runs its
    builder, and what that spawns of a kept prefab gives way to the saved ones. Walls broken in play are the game's to
    save.
20. **A joiner's image** holds cuts, awake pieces and folds. At an estimated 150 bytes an entity, 4 MiB hold 25,000.
21. **Long ways follow roads.** Beyond the ground made for walking, a walker heads for his goal along the graph of
    `Road`s, or straight. An asleep place has no walls, so give a traveller `Wakes`.

## Decisions: what arrives, and when
22. **A place's art streams as one set:** the products its pieces and entities name, known once it wakes, switched in
    whole. From 200 m there are 40 s at a run and 4 s at 50 m/s, in which 20 Mbit/s bring 10 MB. `wakes_at` buys more.
23. **A far shape stands in.** `thrum run` builds each place once without a window, joins and simplifies its models with
    the cooker's `meshopt` to 2,000 triangles and one 256-pixel picture, and packs a scene's into one product: 10 MB for
    a hundred (estimate). It hands over by [the plants'
    dissolve](../VEGETATION/DESIGN.md#each-pixel-belongs-to-one-tier).
24. **Budgets,** to be checked on each device: 1,024 MB of places' art on the Mac, 384 in Chrome, 256 on an iPhone.
    Pages, soils and far shapes, about 50 MB, are apart and never leave. Over budget the farthest place gives way to its
    shape. In play 2 MB a frame are uploaded at most.
25. **The first picture** needs the root pack, or 85 tiles in 14 ms, then about 120 tiles, 20 ms on one core, then the
    place a player starts in. In Chrome that is 1.6 MB with the small soils.
26. **An edit.** A height picture of 4,097 squared is read in 0.13 s and packed in 0.16, on one core. After a saved
    function the pages held are made again in 0.02 s.

## What changes in world.md
A cut has a box, and a tile's key is the ground, its place and the cuts that reach it, so a road remakes only what lies
under it. Water is surveyed over the tiles it reaches, and a lake's search stops, with T0620, at 1,024 m. A planting on
a scene's ground has no list and no limit of 20,000: its plants and trunks are part of each tile.

## Measure before building
1. **The patches in ten Sun maps,** in the real renderer on the Mac and in Chrome. Over 2 ms, maps beyond 256 m take
   coarser patches.
2. **One soil a height, in motion,** with real pictures, reconstruction and a low Sun, judged by somebody else. If edges
   crawl or look cut out, store two soils and a share.
3. **An iPhone:** the soils' cost, and the memory it gives before the system ends a game.
4. **A wait** in Chrome at 20 Mbit/s and 100 ms, which should take 0.2 s, and `fold` with 500 entities.

## Slices
Each lands with its part of the page. Slices 1, 2, 5 and 6 close with a look review in motion, by somebody who did not
build them, at noon and a low Sun, on the Mac and in Chrome.

1. **The layered ground of one valley:** `Soil`, `Terrain::shaped`, `Noise`, `soil_at`, tiles, pages and patches, for 1
   km held whole. *Proof:* a walk through a valley of four soils, one painted, has no hole and no swap that moves a
   pixel by 10 cm; a frame costs no more than with today's one mesh; a saved soil and a saved function show within a
   second.
2. **Kilometres:** pictures, packs, tiles on demand, rays, the wait, `thrum map`. *Proof:* 4 km from a picture and 16
   from a function open within 0.2 s of slice 1's valley; a ray of 1.4 km takes under 0.1 ms; in Chrome a car outruns a
   slow server, the world waits, and the recording gives the Mac's digest.
3. **Roads, sites, holes and caves.** *Proof:* Part 1's road is driven end to end over its bridge without a jolt;
   somebody walks into the cave and out and sees no light in the seam; 50 holes dug in play take no tick over 4 ms.
4. **Places** that wake, sleep and fold. *Proof:* Part 1's test; among a hundred places of 300 pieces and 50 entities, a
   tick costs what the awake one costs alone, and waking takes no tick over 4 ms; rewound and replayed across a waking,
   one digest on the Mac and in Chrome.
5. **Woods and stones over all of it,** after world.md's trees. *Proof:* 200,000 pines on 4 km keep the frame of 20,000,
   none stands on a road, and a trunk 3 km out stops a runner where he sees it.
6. **Far shapes and streamed art.** *Proof:* a drive at 50 m/s past ten villages, with more art than the budget, has no
   late frame and no place that pops. Behind a slow server it shows shapes and never a gap.
7. **Worlds that last:** `place_each`, saves, matches, long ways. *Proof:* four players in four corners and a late
   joiner agree for ten minutes, and a restored world has every hen where she was.
8. **One ground.** The forest valley moves over and TERRAIN's design becomes this one. *Proof:* its captures pass a
   review beside the old ones, and `examples/v1-game` holds no ground code.

## Still open
- **For the owner: may the 3D template carry four photographed soils under CC0,** some 11 MB? Until then it has four
  that Thrum makes itself, and no slice waits.
- **Light by ray.** Probes and lamps trace ground within 80 m. Slice 1 gives them stride-2 tiles; that may leak.
- **A cave's mouth** wears its own picture. A material that takes the soils around it would hide the seam.
- **Ruts and kerbs** finer than a cell are soils' pictures alone, until a road needs a finer grid of its own.
- **Models have one level,** so a near village draws every triangle. Slice 6 will show whether that holds.
- **Voxel ground** was turned down: volumes cost a hundred times what heights do, and models cover caves.
