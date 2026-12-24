# The world outside

Weather, clouds and wind are built: [the outdoors chapter](../../sdk/outdoors.md) teaches them. Part 1 is what that chapter will gain as the rest is. Part 2 is for the builder.

# Part 1. Rain, water and trees

An outdoor scene gains rain that falls, a lake, a river and a wood. Rules set them and ask about them, so what a player sees is what the rules know. Lengths are metres and speeds are metres a second. Drawing water takes the `outdoors` [feature](../../sdk/manifest.md), as drawing weather does.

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

The one wind also bends the trees, slants the rain and raises waves on a lake. A gust that a rule reads is the gust that crosses the trees.

## Pour a lake

Water goes into a level, like a box or a model, and it needs a [`Terrain`](../../sdk/levels3d.md) to lie on. `Terrain::flat(128)` is level ground 128 m across. `Terrain::shaped(size, cell, height)` asks a function how high the ground is at each `x` and `z`.

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");

fn build(mut level: LevelMut3d) {
    let ground = Terrain::flat(128).material(Color::hex(0x6f8f4a)).shore(Color::hex(0xcbb98a));
    level.load(&ground, GROUND);
    level.pour(Water::lake((0, 0)).dug(20, 3));
}
```

A place on the ground is `(x, z)`, or any `Vec3`, whose height is ignored. `.dug(radius, depth)` digs a hollow and fills it to 0.3 m below the ground around it. On ground that has a hollow, leave `dug` out: the lake fills the hollow to 0.3 m short of running over, or to `.height(y)`.

Load the terrain first, because `load` clears the level. Use it in place of `scene.ground`, whose level ground would lie across every hollow. `.shore(..)` is the ground's material beside water and `.steep(..)` on slopes over 35 degrees.

## Run a river

A river is the line it follows, from its source to its end.

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");

fn valley(x: Num, z: Num) -> Num {
    let sides = x * x / 200;
    let fall = (z - 60).abs() / 100;
    let hollow = (Num::ONE - (x * x + (z - 60) * (z - 60)) / 2000).max(Num::ZERO) * 4;
    sides + fall - hollow
}

fn build(mut level: LevelMut3d) {
    let ground = Terrain::shaped(256, 1, valley)
        .material(Color::hex(0x5f7f42))
        .steep(Color::hex(0x7d776c))
        .shore(Color::hex(0xb9a67c));
    level.load(&ground, GROUND);
    level.pour(Water::lake((0, 60)));
    level.pour(Water::river([(6, -120), (-8, -70), (8, -20), (0, 20)]).width(6).depth(0.6));
}
```

The river cuts its own bed. You give the course, not the height: the water finds its level from the ground under the line, falls all the way and meets the lake flush. It runs fast where the ground is steep and slow where it is flat, and the outside of a bend is deeper. On level ground it cuts deeper as it goes, 1 m in 500. `width` is 6 m and `depth` 0.6 m unless you say.

A river ends in a lake, in a river poured before it, or at the terrain's edge. It may start in a lake. The ground you gave is not changed: take the river out and its bed closes.

`pour` returns a `LevelPiece` for `remove`. Water is saved, rewound and sent to a late joiner with the rest of the level. Pouring and removing rebuild the ground, so do them as a scene opens or behind a cut. A [content record](../../sdk/rules.md) can hold water beside its terrain, as `Lake(at: (0, 60))` or `River(along: [(6, -120), (0, 20)], width: 6)`.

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

## Wade, swim and float

`level.water(place)` gives `None` on dry land, or a `WaterAt`:

| Field | What it is |
|---|---|
| `height` | The height of the still surface |
| `depth` | From the surface to the bed |
| `flow` | The current as a `Vec3`. Zero in a lake |

```rust
use thrum::prelude::*;

/// What water makes of a walker's pace: it slows a wader, and the current pushes.
fn wade(pace: Vec3, at: Vec3, level: Level3d) -> Vec3 {
    let Some(water) = level.water(at) else { return pace };
    let drag = ((water.height - at.y) / 2).max(Num::ZERO).min(num(0.7));
    pace * (Num::ONE - drag) + water.flow * drag
}

#[derive(Component)]
struct Boat;

fn drift(mut boats: Query<&mut Transform3d, With<Boat>>, level: Level3d, tick: Tick) {
    for at in &mut boats {
        if let Some(water) = level.water(at.position) {
            at.position += water.flow * tick.dt();
            at.position.y = water.height;
        }
    }
}

fn bob(boats: Query<Entity, With<Boat>>, mut shown: Shown<Model>) {
    for boat in &boats {
        shown.of(boat).ride_waves();
    }
}
```

Use `wade` on the pace of [the walker](../../sdk/levels3d.md#move-a-character). Water stops nothing by itself: a character walks along the bed until a rule lifts them, so once `water.height - at.y` passes 1.2 m, set their fall to a small rise and they swim. The surface a rule reads is still. Waves are drawn on top of it, up to 0.3 m high in a storm, and `ride_waves`, in a frame function, lifts and tilts what is drawn to sit on them. Water is drawn through an open hull, so keep a deck 0.3 m above the water.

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

## Test it

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");

#[derive(Resource, Default)]
pub struct Probe { pub depth: Num, pub rain: Num }

fn build(mut level: LevelMut3d) {
    level.load(&Terrain::shaped(40, 1, |x, z| (x * x + z * z) / 100), GROUND);
    level.pour(Water::lake((0, 0)).height(2));
}

fn look(level: Level3d, weather: Res<Weather>, mut probe: ResMut<Probe>) {
    probe.depth = level.water((0, 0)).map_or(Num::ZERO, |water| water.depth);
    probe.rain = weather.rain_now();
}

#[test]
fn the_pond_is_two_metres_deep() -> Result {
    let mut game = Game::new("Pond").resource(Probe::default()).scene(|scene: &mut Scene| {
        scene.weather(Weather::storm());
        scene.on_enter(build);
        scene.rules(look);
    }).test()?;
    game.step_ticks(2)?;
    let probe = game.resource::<Probe>()?;
    assert_eq!((probe.depth, probe.rain), (num(2.0), num(30.0)));
    Ok(())
}
```

## When something goes wrong

The level in `thrum tools` and `thrum mcp` lists each lake with its brim, each river's level, slope and speed at the points you gave, and how many plants each planting dropped, and why.

| Code | What happened | What to do |
|---|---|---|
| T0620 | A lake has no hollow to fill, or would run over; or `set_height` was given a piece that is not a lake | The message gives the highest `.height` that holds. Use it, or `.dug` |
| T0621 | A river is less than four terrain cells wide, falls more than 1 m in 8, or must cut more than 6 m through a hill | The message names the place. Move that point, widen the river or use a finer terrain |
| T0622 | Water or plants with no `Terrain`, or in a scene that has `scene.ground`; a `load` after a `pour` or `plant` in one rule; more than 20,000 plants in a planting | The message says which, with the `Terrain` line to write or the least `.apart` that fits |

Not here yet: grass, a sea, waterfalls, a pool in a floor, water of another colour, ground mist, puddles, thunder and snow.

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
| Lake and river map with joins | `thrum-water-model/src/map.rs`: `Chart` `:86`, `End` `:57`, `set_stage` `:352`, `row` `:703` | Drawing only |
| A river from given levels and currents | `examples/water/examples/surveyed_river.rs` | The recipe for the host, then delete it |
| The wave surface at a point, two or three ticks late | `thrum-water/src/query.rs:355` `QueryMailbox` | For `ride_waves` only |
| Streaks and splashes | `thrum-water/src/rain_streaks.wgsl`, inside the water's own pass | Lift out |

## The level contract

Agree this with kit3d before slice 2. Today collision reuse compares the raw grid (`Solid::same_shape`) and drawing reads the raw grid from `Recipe` (`Recipe::drawn`, `LevelModels::follow`). With water, both would show ground that is no longer there.

- **The recipe** stays the only state: the grid as given, then `Solid::Water` (code 3) and `Solid::Plants` (code 4). A lake's present height is written after its piece.
- **`Built` gains `land: Option<Arc<Land>>`**: the cut terrain as a `Terrain` with its own id, the water survey, the `.steep` and `.shore` weights, and a key hashed from the raw grid and every `Water` value, present heights left out. `compile` takes `earlier.land` when the key matches. Each planting keeps its places in the same way, keyed by the land's key and the planting. So opening a gate surveys and scatters nothing.
- **`Source.solid` for the terrain holds the cut terrain.** `kept` then compares cut grids, and a removed river leaves no trench.
- **`drawn` moves from `Recipe` to `Held`** and gives the cut terrain. `LevelModels::follow` takes `&Held`, still skipping when the recipe is the same `Arc`, and `Ground` keys meshes by the land's key.
- **`Cache::build` compares pieces only**, so present heights live beside `pieces`, as marks do. Then `set_height` every tick builds nothing.
- `load` is refused (T0622) when the same rule has already poured or planted: look for such a piece above `prior.next`.

**Ground materials.** Plain materials leave the terrain vertex's texture coordinate unused (`level_models.rs`, `surface`). It carries the two weights, and the terrain's material record names two more records to mix. light3d is changing that record, so land after it.

**Size.** One mesh for a terrain. The outside valley's 513 × 769 heights are 394,000 vertices and about 28 MiB (calculated, 48-byte vertices). A match sends the raw heights to each joiner inside a 4 MiB image (`thrum-network/src/session.rs:85`), and a larger image closes the joiner's link (`session/host.rs:970`). So a multiplayer game refuses a terrain of more than 1,000 × 1,000 heights at `load`, with T0609.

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

A new `thrum/src/level3d/water.rs` holds `Water`, `WaterAt` and the survey, with no engine crate. It uses `Num`, and `f64` with only `+ - * / sqrt`, which give the same bits on both targets. Order: load, dig, lakes, rivers in recipe order, heightfield, the other pieces, trunks.

**Lake.** Search outward from the point, always through the lowest open cell, until the terrain's edge. The highest cell on that way is the brim. The level is the brim less 0.3 m, or `.height`; at or over the brim, or two lakes overlapping, is T0620. The brim is found before rivers cut the ground, so an outlet does not drain the lake. Then, on the cut ground, keep for each cell of the hollow the lowest level at which it joins the lake (its sill). Rivers that end in the lake are open to this search and rivers that leave it are closed. A cell is wet when the present height is above its sill, so `set_height` costs nothing here.

**River.**
1. A Catmull-Rom curve through the points, a sample every half cell.
2. The surface is the lowest ground so far less a quarter of `depth`, falling at least 1 in 500, never below the lake it ends in, smoothed over two widths and kept falling. From a lake it starts at the lake's poured level.
3. The bed is a parabola of `depth`. In a bend the deepest line moves outward by up to a quarter of the width. Banks rise 1 in 2 to the old ground, cut or built up, and nothing else changes.
4. Speed is `25 × depth^(2/3) × √slope`, Manning's formula at roughness 0.04, held to 4 m/s, and falls to none at the bank as the depth does. The cube root is one call of eight Newton steps for a river.

`level.water` reads the survey by the same two triangles as the ground, so depth is zero where the drawn shoreline is. The lake wins wherever it stands higher than the river, so a rising lake drowns the river's end. Below a source, the lake's rise fades out over 12 m.

**Drawing.** `thrum/src/game/play/hosted/outdoors.rs` makes a `Bed`, a basin for each lake and a `Chart` with a source and a mouth for each river, as `surveyed_river.rs` does. Move `chop_gains` out of the solver crate into `thrum-water-model`. Foam loss is a tenth of `9,810 × depth × speed × slope` where the slope passes 1 in 25; tune it by eye against `foam.rs:58`. The lattice is the box around the water with four cells to spare, because the map refuses a chart on its edge. A river that leaves the terrain ends there in a `BRINK`. The map holds 16 bodies, and one more is T0620.

Engine changes, all in `thrum-water` and `thrum-water-model`:

- **`Water::replace_map`**: a new map brings new textures and bind groups and keeps the pipelines, which depend on the profile and not on the size. The first water of a session is prepared with rivers and rain on, so later ones compile nothing.
- **A moving lake.** Between maps, `Map::set_stage` moves it smoothly. Every 0.25 m the host prepares a map with the river's footprint cut back to where it still stands above the lake, and swaps it in.
- **Waves follow the wind.** Prepare the spectrum for 16 m/s and set each lake's gains with `set_wave_gains`. Today any changed gain rewrites two whole layers of every river (`map_gpu.rs:1188-1232`), about 2 MiB a river at 257². Make `gains_changed` belong to a body and the bodies its ends name, and write the gains layer alone. The host rounds gains to 1/32, so a turn makes at most 32 uploads. Waves keep the bearing the scene started with, because `with_live_waves` refuses rivers and rain.

**Agreement.** 10,000 points, at three heights of the lake, against `Map::wet_sample`: within 1 cm, or 5 cm within 12 m of a join, and wet or dry the same beyond one cell from the shore.

**`ride_waves`** marks the entity. The host posts four points under the model's bounds to the `QueryMailbox`, aimed at the tick that will be shown, and applies the newest answer as a lift and a tilt. Until there is one, and in a test, it changes nothing. Sixty-four riders; the nearest win.

## Plants

- **Places.** One candidate in each cell of side `apart`, moved inside its cell by a hash of the cell, `.seed` and the planting's own settings, never its index. It is dropped if a neighbour with a lower hash is nearer than `apart`, or by slope, water, a metre of bank or `keep_clear`.
- **Solid pieces** are kept off by copying their turned footprints, 0.5 m wider, into the planting at the rule barrier. So a gate that goes later grows no tree in its place.
- **`level.scatter`** gives the same places as `Transform3d`, with turn and size. Nothing is stored.
- **Trunks** of a planting are one `MeshSource` of eight-sided prisms without caps.
- **Drawing.** One instance buffer a planting, written once and sorted into 32 m cells that are culled, with the draw of models3d's `ModelInstances` (`thrum-asset-gpu/src/instances.rs`). New: a mesh from a built-in shape, and the sway, `(height above root / plant height)²`, so the root is still. Shadows past 60 m only in the two far cascades. A plant under 3 pixels is dropped. No distant shapes yet: `models.md` should say that a wood of detailed trees is slow. Plants need no feature. Link it as `ModelInstances` does: only `Plants::of` names the code.

## Host and engine

- **One member at a time.** The host has one contribution slot. Attaching rebuilds everything in it, and `replace_scene` drops it (`thrum-render/src/runtime/scene_replace.rs:70`), so a live reload would lose the sky. A saved rule does not reach it: the host stays, and the sky with it. When code that builds the scene changes, the host is made again and its clouds with it. Slice 2, where a rule can pour a lake at any tick, changes `thrum-render`: `SceneContributions` members get names, `FrameHost::replace_member(name, Option<Box<..>>)` swaps one and rebuilds that one, as `rebuild_members` already does for staged members, and `replace_scene` keeps the contribution and rebuilds it. When frames are in flight (`pending_frames`, `runtime.rs:1863`) the swap waits: the last picture stays up for at most two frames while the world runs on. That is the only way in Chrome, where the host cannot block. `Draw3d` in [the feel design](feel.md) uses the same list.
- `prepare3d` in `picture.rs` fixes what the scene's shaders read once for the game. If any scene has weather it sets `sky_overlay` and `sun_optical_depth`, and a scene without weather posts none and stays clear. Slice 5 adds `wetness` in the same place, with a provider that answers "dry" elsewhere. Wetness is one value for the scene.
- **Rain** becomes a pass of its own, with a 256² height map of the solids within 64 m of the camera so that roofs stop it. Rings on the water stay with the water. A part that fails is detached and reported through the notice the host already has.
- **The feature** `outdoors` gains `dep:thrum-water` and `dep:thrum-water-model`. With `thrum-sea`, `thrum-sea-model` and `thrum-rain-model`, which the water needs, five more crates want registry versions and entries in `.config/architecture.toml`. It is a feature and not a function that the linker drops, because every 2D game would compile the seven, and because a joiner receives water it never poured. The shared engine build is keyed by features (`tools/thrum-cli/src/engine.rs:271`), so all 3D template games still share one. The cloud volumes copied from Broadsides carry an owner-only licence and must not enter it.
- The rules half is always compiled: about 1,200 lines (estimate). Compare a 2D export's size before and after slice 3. Over 40 KB, put the survey behind the feature and refuse `pour` without it.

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
| Water, river walk, Mac, 720p | Surface 5.7 ms and shore film 5.3 of a 50 to 60 ms frame (same) |
| Water map | 16 bytes a cell a layer: about 8 MiB for a lake and a river at 257², 128 MiB at 1,025² (calculated) |
| Trees, forest walk, Mac, 720p | Plant shadows 12.5 ms of a 28 to 30 ms frame, all surfaces 10.8 (same audit) |
| Compiling the land, 257² | Tens of milliseconds, once for each change (estimate) |

**Target.** The page's valley at 1280 × 720: 60 frames a second on this Mac and never under 30, in Chrome too, as the roadmap asks of River Bend. The parts above do not add up to that yet. Keeping cloud shapes between frames, a cheaper cloud trace and shrinking the shore film land before slice 3. Each device starts at fixed settings, and this is the order in which they go down: cloud refresh, the water preset (`Medium` on the Mac, `Low` in Chrome), plant shadows past 60 m, the distance plants are drawn to. The governor then lowers resolution, never below 67 %. A water box over 64 MiB is drawn at twice the cell, and the host says so. Time each slice in three views: along the shore, into the wood, and up at the sky.

## Slices

Slice 1, weather, clouds and wind, is built. Each of the rest lands alone, with its part of the page. A look review by somebody who did not build it closes slices 1, 3 and 4, in motion, at noon and low Sun. Slice 1 still waits for its own.

2. **A lake.** The level contract, `replace_member`, `Terrain::flat` and `shaped`, `.shore`, `.steep`, `pour`, `level.water`, waves by wind. *Proof:* a walker wades in to the neck, and the waterline on the model is where the rule says; remove the lake and the ground closes.
3. **A river.** *Proof:* the page's valley, with 50 leaves that ride from the source to the lake and never stop on a bank; one digest on the Mac and in Chrome; a late joiner sees the same.
4. **Trees.** *Proof:* a gust crosses the wood as a kite that a rule drives lifts; none stands in the river or the cabin, and removing a crate moves none.
5. **Rain.** Streaks, wet ground, rings, `open_sky`. Say in the outdoors chapter that the picture shows rain. *Proof:* a shed in a storm: dry floor, wet yard, a fire outside that dies and one inside that does not.
6. **A moving lake and a boat.** `set_height`, `ride_waves`. *Proof:* a boat rides a storm while the lake climbs 2 m, and its deck stays dry.
7. **Ports.** `examples/starter` moves to the SDK with `scene.weather`; its models and lamp come from the other branches. The page's valley becomes `examples/valley` and replaces `examples/water/examples/surveyed_river.rs`, whose 246 lines build a bed, levels and currents by hand. The rest of `examples/water` stays: it tests what the SDK does not offer. Move what is still true in `docs/sdk/water.md` and `rain.md` to `docs/ENGINE-SCENES.md`, delete both and `ENGINE_PAGES` in `scripts/sdk_book.py`. *Proof:* neither example names `thrum-app`.

## Left for later

- **Grass**, the next slice after these: a compute pass picks roots near the camera from the height texture and a mask of wet, steep and planted cells, and draws curved strips.
- **Streamed ground**, with the roadmap's layered terrain: tiles of 64 cells at strides 1, 2, 4 and 8, each keeping its outer edge at stride 1 so that neighbours meet. Heights, water and trunks stay whole, so a slow machine lets nobody fall through. Change the roadmap's World row to say so.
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
