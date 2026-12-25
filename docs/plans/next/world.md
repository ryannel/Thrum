# The world outside

Weather, clouds, wind, lakes and rivers are built: [the outdoors chapter](../../sdk/outdoors.md) teaches them. Part 1 is what that chapter will gain as the rest is. Part 2 is for the builder.

# Part 1. Rain, boats and trees

An outdoor scene gains rain that falls, a lake that rises, a boat that rides its waves and a wood. Rules set them and ask about them, so what a player sees is what the rules know. Lengths are metres and speeds are metres a second. 

## Keep out of the rain

`level.open_sky(point)` says whether rain can fall at a place. Rain stops at a solid piece of the level, so a roof keeps a floor dry in the picture and in `open_sky`. An entity stops no rain.

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Fire { heat: Num }

fn burn(weather: Res<Weather>, level: Level3d, mut fires: Query<(&Transform3d, &mut Fire)>, tick: Tick) {
    for (at, fire) in &mut fires {
        // A gust fans the fire. Rain puts it out, unless there is a roof.
        fire.heat += weather.wind_at(at.position).length() / 20 * tick.dt();
        if level.open_sky(at.position) {
            fire.heat -= weather.rain_now() / 5 * tick.dt();
        }
    }
}
```

The one wind also bends the trees and slants the rain, as it raises the waves on a lake today. A gust that a rule reads is the gust that crosses the trees.

## Raise and drain a lake

`level.set_height(lake, y)` moves a lake's surface, and it is cheap enough for every tick. The shore, the swimmers and `level.water` follow. The lake stops at the brim of its hollow and at its bottom. Keep the piece that `pour` returned: `flood.lake = Some(level.pour(Water::lake((0, 60))))`.

```rust
use thrum::prelude::*;

#[derive(Resource)]
struct Flood { lake: Option<LevelPiece>, height: Num }

fn rise(mut level: LevelMut3d, mut flood: ResMut<Flood>, weather: Res<Weather>, tick: Tick) {
    flood.height += weather.rain_now() / 1000 * tick.dt();
    if let Some(lake) = flood.lake {
        level.set_height(lake, flood.height);
    }
}
```

## Ride the waves

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Boat;

fn bob(boats: Query<Entity, With<Boat>>, mut shown: Shown<Model>) {
    for boat in &boats {
        shown.of(boat).ride_waves();
    }
}
```

The surface a rule reads is still, and waves are drawn on top of it, up to 0.3 m high in a storm. `ride_waves`, in a frame function, lifts and tilts what is drawn to sit on them. Water is drawn through an open hull, so keep a deck 0.3 m above the water.

## Plant a wood

`level.plant` scatters one plant over the terrain:

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");

fn pine() -> Model {
    Model::cone(1.6, 7).standing().material(Color::hex(0x2f5d3a))
}

fn grow(mut level: LevelMut3d) {
    level.plant(Plants::of(pine()).apart(7).solid(0.3, GROUND).keep_clear((0, 30), 12));
}

#[derive(Component)]
struct Tree { wood: u8 }

fn fellable(level: Level3d, mut entities: Entities) {
    for place in level.scatter(Plants::of(pine()).apart(12)) {
        entities.spawn((place, pine(), Tree { wood: 3 }));
    }
}
```

| Setting | Unless said | What it does |
|---|---|---|
| `.apart(metres)` | 6 | The least distance between two of them |
| `.keep_clear(place, radius)` | nowhere | Not here. Say it again for each clearing |
| `.solid(radius, layer)` | not solid | An upright trunk that stops moves and rays |
| `.seed(number)` | 0 | Another scatter of the same wood |

`Plants::of` takes any `Model`, a model file included. Plants vary in size and turn, sway from the root in the wind, and stay out of water and off slopes over 30 degrees. They also keep off every solid piece that stands when you plant, so plant after the cabin. The same call gives the same wood on every machine, and nothing you add or remove later moves a tree, except water poured over it.

A planting is one `LevelPiece`. For trees that can be felled, `level.scatter` gives the places and you spawn the trees, as `fellable` does. Run it after the rule that builds the level: `scene.on_enter((build, fellable))`.

## When something goes wrong

The level in `thrum tools` and `thrum mcp` lists how many plants each planting dropped, and why.

| Code | What happened | What to do |
|---|---|---|
| T0620 | `set_height` was given a piece that is not a lake | Keep the piece that `pour` returned for the lake |
| T0622 | Plants with no `Terrain`; a `load` after a `plant` in one rule; more than 20,000 plants in a planting | The message says which, with the `Terrain` line to write or the least `.apart` that fits |

Not here yet: a sea, waterfalls, a pool in a floor, water of another colour, ground mist, puddles, thunder and snow.

# Part 2. Build notes

Paths and line numbers are those of commit `777a587cc`, with `crates/` left out. "Estimate" is mine and unmeasured. Nothing was run for this design. The kit3d, models3d and light3d branches were being built: what is said of them is how they stood on 23 December 2026.

An outside valley (the owner's `valley-showcase`) wrote 1,730 lines to reach the engine's outdoors: `weather.rs` 320, `river.rs` 212, `scatter.rs` 647, `scatter_gpu.rs` 551. This replaces all but its ground mist, which waits for the roadmap's cloud stride item, and its grass and ferns.

## What exists

| Part | Where | Use |
|---|---|---|
| Level recipe: pieces, image, undo, reuse of collision | kit3d `thrum/src/level3d.rs:87-360`, `level3d/image.rs` | Change what is reused and drawn: [the level contract](#the-level-contract) |
| Terrain drawn as the triangles it is stood on, a mesh for each grid id | kit3d `game/play/hosted/level_models.rs` | Same |
| A setting that is a scene line and a resource | `Scene::physics2d`, `thrum/src/scene.rs:510` | Copy the shape |
| Weather, its step and its air | `thrum/src/weather.rs` | Read `wind_at` for waves and plants |
| The clouds the host draws | `thrum/src/game/play/hosted/outdoors.rs`, `outdoors/clouds.rs` | Water joins the same list of contributions |
| Water in a level: the survey, the cut ground and what is drawn | `thrum/src/level3d/{water,survey,flooded}.rs`, `outdoors/water.rs` | `set_height` and `ride_waves` start here |
| Lake and river map with joins | `thrum-water-model/src/map.rs`: `Chart` `:86`, `End` `:57`, `set_stage` `:352`, `row` `:703` | Drawing only |
| The wave surface at a point, two or three ticks late | `thrum-water/src/query.rs:355` `QueryMailbox` | For `ride_waves` only |
| Streaks and splashes | `thrum-water/src/rain_streaks.wgsl`, inside the water's own pass | Lift out |

## The level contract

What slices 2 and 3 built, and what the next need:

- **The recipe** is the only state: the grid as given, then `Solid::Water` (code 5). `Solid::Plants` takes the next code. A lake's present height goes beside `pieces`, as marks do, because `Cache::build` compares pieces only: then `set_height` every tick builds nothing.
- **`Built.flooded`** holds the cut terrain, with its own id, and the water survey. It is kept while the raw terrain and every `Water` stay the same, so opening a gate surveys nothing. A planting keeps its places in the same way, keyed by the flooded land's id and the planting.
- **What is solid and what is drawn** both read the cut terrain, the scene's own ground too. The ground a rule gave is never changed, so a removed river leaves no trench.
- **The shore** is a map of one pixel a cell that the survey paints, and `.shore` is a soil painted with it. It replaced two weights in the mesh's texture coordinate: soils, drawn by the ground's own shader, came first.

**Size.** Water is laid over all of a terrain at once, so one of more than 1,025 × 1,025 heights is refused (T0622). A match sends the raw heights to each joiner inside a 4 MiB image (`thrum-network/src/session.rs:85`), so a multiplayer game refuses a terrain of more than 1,000 × 1,000 heights at `load`, with T0609.

## Weather

Built in `thrum/src/weather.rs`. What the later slices need to know, and where the code proved this design wrong:

- **The air** is one engine value in the world state. It starts with the first scene that has weather, outlives scenes, and only the step moves it on. A `Weather` carries a copy, so a save that holds one holds the air, and a scene restored from a save starts with new air and takes that copy. Its travel is counted in 1/65,536 m: at 1/1024 a light wind lost a fifth of its speed to rounding.
- **`turn_to`** compares with the weather last *asked* for, not with where the turn ends. A setter moves the end, and a rule that says `turn_to` every tick would otherwise start the turn again.
- **Gusts** are three sines with fixed wave vectors in `weather.rs`, at `point - travel`, and repeat every 1,024 m. Plants need the same function in WGSL: slice 4 writes it, with a test that compares the two at 1,000 points to 1 %.
- **The turn is not even.** From fair to storm in 40 s, most of the sky closes between 20 and 23 s: the sky goes white with small clouds, and then dark. In a turn of 5 or 10 s the far ones sparkle. An easing of cover and kind in `outdoors/clouds.rs` is the place to spread it.
- **Presets.** `fair` and `cloudy` are heaps 0.7 to 1.9 km deep. V1's reach 3.8 km, and one of those overhead hid most of a small view.
- **`open_sky`** casts from 0.1 m above the point to above `bounds().max`, on all layers. From the point itself it would fail for anything standing on the ground, because a ray that starts on a triangle's plane or a box's face hits at once (`thrum-sim3d/src/ray.rs:88`, `:444`). Test it on a box, a terrain and the scene's floor.

**Which cloud renderer.** `HeapedForm::Plumes`, because it takes any cover and kind at any tick. `Front` draws the better storm for about a quarter of the price, but is fixed to one sounding and cannot come out of fair weather. Ground mist is left out: it turns off the sparse refresh. Nothing public names the renderer.

**What they cost.** Timed on 24 December 2026 at 1280 × 720, from 2 m up looking 30° above the horizon, in two paired rounds beside about ten other builders (load 36 to 96). Figures are the median GPU time that the clouds add to a picture, in headless Chrome:

| Sky | Added | Of it, the trace |
|---|---|---|
| Fair, at V1's settings | 14 to 16 ms | 16 ms |
| Fair, as the SDK draws it | 8.2 and 9.3 ms | 7.8 and 11.2 ms |
| Cloudy | 5 to 7 ms | 4.6 ms |
| A closed deck | 4 to 6 ms | 5.3 ms |
| While the weather turns | 7 to 9 ms | 8.5 ms |
| Fair, one texel in 16 a picture | 3.4 to 6 ms | 5.9 ms |

- That is inside the 10 ms this page allowed, and there is little room beside it for water and woods in Chrome. A few rays that pass many distant clouds set the trace's time: a picture with a quarter of the pixels took 60 % of it, and tracing a quarter as many of those saved nothing more. So the settings lengthen a long ray's step, and the first thing to give way is the refresh, from one texel in 4 to one in 16. It is the one cloud control the governor may move (`Shade::with_governed_refresh`).
- While the weather turns, one picture in 20 takes 20 ms, and Chrome shows about 48 a second instead of 60.
- Timed again on the settings that landed, in three rounds beside others drawing on the same GPU (load 37 to 48): the trace took 7.0 ms under fair weather, 4.8 under cloudy and 5.6 under a storm. The time added to a picture, against `Weather::clear()`, was 6 to 13 ms and fell from round to round as the others stopped, so the quiet rounds are inside the 10 ms and a busy GPU is not.
- Processor time in Chrome is 2.4 ms a picture under heaps and 1.0 under a deck. Much of it is walking the table of cloud bricks several times a picture, whether or not it changed.
- **The first start in Chrome took 60 s**, twice, while the browser compiled the cloud shaders. Later starts took a second. A new program on the Mac waits as long: 50 to 60 s beside other builds, then 5 s. No page in the book should ask a player for that: find which shader it is before a game with weather is put on the web.
- A trace in `Front`'s style (filtered 3D reads, one light model) stays the way to make room for a river. `Front`'s own storm added 2 to 6 ms in the same view.

## Water

`level3d/survey.rs` uses `Num`, and `f64` with only `+ - * / sqrt`, which give the same bits on every target. Order: load, dig, lakes, rivers in recipe order, heightfield, the other pieces, and trunks when there are any.

**Lake.** Search outward from the point, always through the lowest open cell, until the terrain's edge. The highest cell on that way is the brim. The level is the brim less 0.3 m, or `.height`; at or over the brim, or two lakes overlapping, is T0620. The brim is found before rivers cut the ground, so an outlet does not drain the lake. The level is fixed when it is poured. For `set_height`, keep on the cut ground, for each cell of the hollow, the lowest level at which it joins the lake (its sill). Rivers that end in the lake are open to this search and rivers that leave it are closed. A cell is wet when the present height is above its sill, so a moving lake is not surveyed again.

**River.**
1. A Catmull-Rom curve through the points, a sample every half cell. It ends at the first water it meets. A course that goes on past that, or off the terrain and back, is T0621, because the rest would be lost.
2. The surface is the lowest ground so far less a quarter of `depth`, falling at least 1 in 500, never below the lake it ends in, smoothed over two widths and kept falling. From a lake it starts at the lake's poured level.
3. The bed is a parabola of `depth`. In a bend the deepest line moves outward by up to a quarter of the width. Banks rise 1 in 2 to the old ground, cut or built up, and nothing else changes.
4. Speed is `25 × depth^(2/3) × √slope`, Manning's formula at roughness 0.04, held to 4 m/s, and falls to none at the bank as the depth does. The cube root is one call of eight Newton steps for a river.
5. Near an edge the current turns inward, by up to 12 cm a second, so that what drifts never stops on a bank.
6. In a lake the current runs on for up to eight widths, or 0.6 of the way to the far shore. It fades and widens on the way, so what it brings spreads out. In another river it runs on for two and a half.

`level.water` reads the survey by the same two triangles as the ground, so depth is zero where the drawn shoreline is. The lake wins wherever it stands higher than the river, so a rising lake drowns the river's end.

**Drawing.** All the water of a level is one `Chart` over the terrain's own lattice, with one `River` whose current is none in a lake. A basin for each lake and a chart for each river, joined at a source and a mouth, was the first design. One chart has no join at which the picture and the rule could differ, takes one short path of the surface shader and knows no limit of 16 bodies. A river that leaves the terrain ends there in a wall two cells thick that nothing draws. Foam loss is four tenths of `9,810 × depth × speed × slope` where the slope passes 1 in 25.

`ScenePlace` in `thrum-render` is a named place in the list of contributions. The host puts the water there, takes it out or swaps it while the scene runs, and the clouds beside it are not made again.

For slice 6:

- **A moving lake.** `Map::set_stage` moves a whole body, and one chart is one body. Either the lakes that `set_height` was once called on become bodies of their own, or the host writes the levels of one lake into the chart's texture every tick it moves. Try the second first: it has no joins either.
- **Waves follow the wind.** The spectrum is made for 16 m/s, and `set_wave_gains` lowers it in steps of 1/64 for the wind there is. Waves keep the bearing the scene started with.

**Agreement.** `outdoors/water.rs` tests that the map that is drawn and the water that rules read are within 5 cm of one another at nine points in each cell, and that one is dry where the other is wet only in the last 10 cm of depth.

**`ride_waves`** marks the entity. The host posts four points under the model's bounds to the `QueryMailbox`, aimed at the tick that will be shown, and applies the newest answer as a lift and a tilt. Until there is one, and in a test, it changes nothing. Sixty-four riders; the nearest win.

## Plants

- **Places.** One candidate in each cell of side `apart`, moved inside its cell by a hash of the cell, `.seed` and the planting's own settings, never its index. It is dropped if a neighbour with a lower hash is nearer than `apart`, or by slope, water, a metre of bank or `keep_clear`.
- **Solid pieces** are kept off by copying their turned footprints, 0.5 m wider, into the planting at the rule barrier. So a gate that goes later grows no tree in its place.
- **`level.scatter`** gives the same places as `Transform3d`, with turn and size. Nothing is stored.
- **Trunks** of a planting are one `MeshSource` of eight-sided prisms without caps.
- **Drawing.** One instance buffer a planting, written once and sorted into 32 m cells that are culled, with the draw of models3d's `ModelInstances` (`thrum-asset-gpu/src/instances.rs`). New: a mesh from a built-in shape, and the sway, `(height above root / plant height)²`, so the root is still. Shadows past 60 m only in the two far cascades. A plant under 3 pixels is dropped. No distant shapes yet: `models.md` should say that a wood of detailed trees is slow. Plants need no feature. Link it as `ModelInstances` does: only `Plants::of` names the code.

## Host and engine

- **One member at a time.** A `ScenePlace` swaps one contribution while the scene runs and prepares it alone. Submitted frames finish first, so the last picture stays up while the world runs on. `Draw3d` in [the feel design](feel.md) can use the same. A saved rule keeps the host, the sky and the water. When code that builds the scene changes, the host is made again with both.
- `prepare3d` in `picture.rs` fixes what the scene's shaders read once for the game. If any scene has weather it sets `sky_overlay` and `sun_optical_depth`, and a scene without weather posts none and stays clear. Slice 5 adds `wetness` in the same place, with a provider that answers "dry" elsewhere. Wetness is one value for the scene.
- **Rain** becomes a pass of its own, with a 256² height map of the solids within 64 m of the camera so that roofs stop it. Rings on the water stay with the water. A part that fails is detached and reported through the notice the host already has.
- **The feature** `outdoors` holds the clouds and the water, eight crates in all. It is a feature and not a function that the linker drops, because every 2D game would compile them, and because a joiner receives water it never poured. The cloud volumes copied from Broadsides carry an owner-only licence and must not enter it.
- The rules half is always compiled. A 2D game's page grew by 24 KB as it is sent, and by 49 KB unpacked, which is little enough to leave it so.

## What it must not break

- **Replay, rewind, saves, digests.** Weather, air and recipe are world state. Old recordings keep their digests, because the air and the new codes are written only when used.
- **Late joiners** get the recipe and compile the land. Cut ground is never sent.
- **Prediction.** A test: a control rule reads `wind_at` while the host calls `turn_to`, and no correction follows once both have seen it.
- **Live reload.** A saved rule keeps the weather, the sky and the water on screen. The first two hold.

## What it costs

An M3 Max, and none of it quiet. [The clouds' cost](#weather) is above.

| Part | Record |
|---|---|
| The clouds' memory at V1's settings | About 77 MiB of coarse volume and 102 MiB of light cache (CLOUDS log before `c719b002b`) |
| Water, river walk, Mac, 1280 × 720 | 12 to 14 ms less than before 25 December for the same picture: 47 to 34 ms standing, 52 to 38 walking, 115 to 104 looking up (382 paired pictures, load 34 to 41) |
| Water map | 16 bytes a cell a layer: about 8 MiB for a lake and a river at 257², 128 MiB at 1,025² (calculated) |
| The valley's lake and river, Mac, 1920 × 1080 | They add 9.6 ms to a picture's GPU time low over the lake and 9.4 down the river, where they added 29 and 26. Surface 6.4 and 5.3 (13.6 and 11.0), waves 0.9 (1.6), the Sun's net 1.2 and 0.8 (1.4), shore film 0.4 (3.2 and 4.4) (no other timing or drawing, load 33 to 62) |
| The same, Mac, 1280 × 720 | They add 6.8 ms low over the lake and 6.4 down the river. The surface is 4.1 and 3.0 of it. The waves and the Sun's net cost the same at every size (the same way, load 28 to 32) |
| A pond that fills a tenth of the picture, Mac, 960 × 540 | It adds 3.7 ms where it added 7.2 (the quietest of nine pictures, others drawing, load 16 to 30) |
| The valley's lake and river, Chrome, 960 × 553 | They add 9.9 ms low over the lake, 11.9 down the river and 4.6 for a pond, about what they did (11.5, 11.1, 3.9), because the default water now draws the Sun's net there too. `WaterDetail::Simple`, the water Chrome had before, adds 7.8, 9.7 and 3.3 (one look with no bounce or reflections in both, each beside its own dry scene, medians of 6, quiet, load 18 to 33) |
| Trees, forest walk, Mac, 720p | Plant shadows 12.5 ms of a 28 to 30 ms frame, all surfaces 10.8 (same audit) |
| Pouring a lake and a river into 256 m of ground | 6 to 10 ms at 257², 37 to 147 ms at 513², 0.5 to 0.7 s at 1,025². Taking the river out again is a tenth of that (Mac, load 39) |

**Target.** The page's valley at 1280 × 720: 60 frames a second on this Mac and never under 30, in Chrome too, as the roadmap asks of River Bend. The parts above do not add up to that yet. Keeping cloud shapes between frames and a cheaper cloud trace come before the trees. The water is still to come under 5 ms at 1920 × 1080: two of the surface's six go to finding where each pixel's ray meets the waves, and most of the rest to the light under and over it. A game says how much of the water is drawn (`Look::water`), the same on every device, and the governor lowers what each device can't hold: resolution first, never below 67 %, then the clouds and the water ([the order](../../sdk/light3d.md#when-a-device-cannot-keep-up)). Plant shadows past 60 m and the distance plants are drawn to join that order with the trees. A water box over 64 MiB is drawn at twice the cell, and the host says so. Time each slice in three views: along the shore, into the wood, and up at the sky.

## Slices

Slice 1, weather, clouds and wind, slice 2, a lake, and slice 3, a river, are built. Each of the rest lands alone, with its part of the page. A look review by somebody who did not build it closes slices 1, 3 and 4, in motion, at noon and low Sun. Slices 1 and 3 still wait for theirs: `examples/valley` has six views to judge the water in.

4. **Trees.** *Proof:* a gust crosses the wood as a kite that a rule drives lifts; none stands in the river or the cabin, and removing a crate moves none.
5. **Rain.** Streaks, wet ground, rings, `open_sky`. Say in the outdoors chapter that the picture shows rain. *Proof:* a shed in a storm: dry floor, wet yard, a fire outside that dies and one inside that does not.
6. **A moving lake and a boat.** `set_height`, `ride_waves`. *Proof:* a boat rides a storm while the lake climbs 2 m, and its deck stays dry.
7. **Ports.** `examples/starter` moves to the SDK with `scene.weather`; its models and lamp come from the other branches. `examples/valley` replaces `examples/water/examples/surveyed_river.rs`, whose lines build a bed, levels and currents by hand. The rest of `examples/water` stays: it tests what the SDK does not offer. Move what is still true in `docs/sdk/water.md` and `rain.md` to `docs/ENGINE-SCENES.md`, delete both and `ENGINE_PAGES` in `scripts/sdk_book.py`. *Proof:* neither example names `thrum-app`.

## Left for later

- **Grass** stands on layered ground ([its chapter](../../sdk/worlds.md#let-grass-stand-on-it)). It does not know yet which cells are wet or planted.
- **Streamed ground**, soils and places are designed in [Large worlds](worlds.md).
- **Water of another colour** needs a record for each body, where optics are one set today (`thrum-water/src/optics.rs:134`). **A sea** needs waves that rules can read, and the long ones use `sin` in `f64`.

## Considered and dropped

| Idea | Why not |
|---|---|
| Water and weather as entities | A river changes the ground everyone stands on. It belongs where the ground is |
| `weather::step` as a named rule | Nothing useful comes before or after it, and forgetting it would freeze the sky |
| Heights for a river's points, or the river solver | Two truths about the ground. The solver took 0.9 to 1.3 s for 2,088 wet cells (`RIVERS/river-cost.json`) and native only |
| Rules reading `Map` or the wave queries | Tied to drawing, or late and different on each machine |
| A pointer that `pour` leaves for the host | A joiner runs no `pour` |

**Not checked:** that no water pipeline depends on the map's size (I read `shader_settings` and `sampling_source`, not every pass), and how a `Model` from a file will be spelt.
