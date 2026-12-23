# The world outside

Part 1 is the book page as it will read when this is built. It becomes `docs/sdk/outdoors.md`. Part 2 is for the builder.

# Part 1. Weather, water and trees

A 3D scene can stand outdoors: clouds that drift, wind, rain, a lake, a river and a wood. Rules set them and ask about them, so what a player sees is what the rules know. Lengths are metres and speeds are metres a second.

```rust
use thrum::prelude::*;

fn field(scene: &mut Scene) {
    scene.ground(Ground::flat().material(Color::hex(0x6f8f4a)));
    scene.camera(Camera3d::looking_at([0.0, 2.0, 8.0], [0.0, 4.0, 0.0]));
    scene.weather(Weather::fair());
}
```

Drawing weather and water takes the SDK's `outdoors` [feature](../../sdk/manifest.md). The 3D templates turn it on. In a game made another way, the `play` line of `Cargo.toml` reads `play = ["thrum/play", "thrum/ui", "thrum/sound", "thrum/outdoors"]`, and the next run builds the engine once more. Rules and tests need no feature.

## Choose the weather

| Weather | Cloud | Wind | Rain |
|---|---|---|---|
| `Weather::clear()` | none | 2 | none |
| `Weather::fair()` | scattered heaps | 4 | none |
| `Weather::cloudy()` | broken banks | 6 | none |
| `Weather::overcast()` | a closed grey deck | 5 | none |
| `Weather::rainy()` | a closed deck | 8 | 6 mm an hour |
| `Weather::storm()` | a low dark deck | 16 | 30 mm an hour |

Each is a value to start from. `.wind(vec3(8, 0, 0))` is the way the air moves and how fast. `.rain(mm_an_hour)` and `.cover(share)`, from 0 to 1, set the rest. The winds in the table blow toward `+x`.

The weather is the resource `Weather`. `turn_to` changes it over a time, and saying the same thing every tick is fine: the turn keeps the time it was first given.

```rust
use thrum::prelude::*;

#[derive(Resource)]
struct Boss { angry: bool }

fn mood(mut weather: ResMut<Weather>, boss: Res<Boss>) {
    let next = if boss.angry { Weather::storm() } else { Weather::fair() };
    weather.turn_to(next, seconds(40));
}
```

`*weather = Weather::storm()` changes it at once, so do that behind a cut. `set_wind`, `set_rain` and `set_cover` change one thing, at any tick, and leave the rest of a turn alone: `weather.set_wind(weather.wind_now() + push * tick.dt())` is a staff that raises the wind while it is held. None of these moves a cloud that is already there. Every game opens under the same clouds, and the wind takes them from there.

## Ask what the weather is doing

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

fn hud(mut ui: Ui, weather: Res<Weather>) {
    if weather.rain_now() > 0 {
        ui.top_left(|ui| { ui.text("Rain"); });
    }
}
```

| Question | Call |
|---|---|
| How hard it rains, in mm an hour | `weather.rain_now()` |
| The wind here, with its gusts | `weather.wind_at(point)`, a `Vec3` |
| The wind without gusts | `weather.wind_now()` |
| How much of the sky is cloud, 0 to 1 | `weather.cover_now()` |
| How wet open ground is, 0 to 1 | `weather.wetness_now()` |
| Whether rain can fall here | `level.open_sky(point)` |

There is one wind. It moves the clouds, bends the trees, slants the rain and raises waves on a lake. A gust that a rule reads is the gust that crosses the trees. Rain stops at a solid piece of the level, so a roof keeps a floor dry in the picture and in `open_sky`. An entity stops no rain.

Wetness rises in minutes of rain and takes longer to dry. It is a good number for how a tyre grips. The Sun, haze, dusk and stars stay with [`Sky`](../../sdk/scenes3d.md).

Weather belongs to a scene, so a cabin that is a scene of its own needs its own `scene.weather`. To carry a storm through the door, keep it in a resource of the game, `Game::resource(Outside(Weather::fair()))`. Give both scenes `scene.on_enter(resume)` and `scene.rules(remember)`, and the storm goes on while the player is indoors.

```rust
use thrum::prelude::*;

#[derive(Resource)]
struct Outside(Weather);

fn remember(weather: Res<Weather>, mut outside: ResMut<Outside>) {
    outside.0 = *weather;
}

fn resume(mut weather: ResMut<Weather>, outside: Res<Outside>) {
    *weather = outside.0;
}
```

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
| T0201 | A rule reads `Weather` in a scene that has none | Give that scene `scene.weather(..)` |
| T0620 | A lake has no hollow to fill, or would run over; or `set_height` was given a piece that is not a lake | The message gives the highest `.height` that holds. Use it, or `.dug` |
| T0621 | A river is less than four terrain cells wide, falls more than 1 m in 8, or must cut more than 6 m through a hill | The message names the place. Move that point, widen the river or use a finer terrain |
| T0622 | Water or plants with no `Terrain`, or in a scene that has `scene.ground`; a `load` after a `pour` or `plant` in one rule; more than 20,000 plants in a planting | The message says which, with the `Terrain` line to write or the least `.apart` that fits |
| T0623 | The game draws weather or water without the `outdoors` feature | Add `"thrum/outdoors"` to the `play` line in `Cargo.toml` |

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
| Clouds from a tick state | `thrum-cloud-model/src/state.rs:58`, `thrum-clouds/src/shade.rs:57-92` | Needs `State::at` |
| Cloud settings and preset values | `examples/v1-game/src/clouds.rs`: `WeatherPreset`, `shade_config`, `CloudSelection::profile` | Move into the host |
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

`Weather` is `Data` and `Copy`: `from` and `to` (cover, kind, wind, rain as `Num`), `total` and `left` in ticks, and a copy of the air for reading. Its present value is worked out from those, so nothing drifts and a turn lands exactly.

- **The air** is one engine value in the world state: `travel` and `before` as `[i64; 2]` in 1/1024 m, `age` in ticks, and `wetness`. It starts with the first scene that has weather and outlives scenes, and only the step writes it. The step copies it into `Weather`, and so does `ResMut<Weather>`'s write (`thrum/src/rule/params.rs:574`), so a fresh `Weather::storm()` moves no cloud and dries nothing.
- **Step.** At the start of a tick, beside `phase_clock.advance()` (`scene/program.rs:1887`), and in predicted ticks (`scene/program/prediction.rs`). Only `+ - * /`.
- **`turn_to`** with the `to` it already has returns at once. Setters write the field in both `from` and `to`.
- **How a turn runs.** Moving cover and kind together grows new heaps in the last patches of a dissolving deck (the comments in `WeatherSequence::target` say so). With smoothstep: toward a deck, cover arrives at 0.8 of the time and kind at the end. From a deck to heaps, cover falls to nothing by 0.6, kind changes by 0.7, and the new cover grows to the end. To a clear sky, use V1's three-part curve. Rain starts in the second half of a turn and stops in the first third. Wind is straight.
- **Presets.** Add a rain deck as a first row of V1's type table: base 900 m, 2.5 to 3 km deep. Three rows become four, so an old kind `k` is `(1 + 2k) / 3`: clear (0, 1), fair (0.50, 1), cloudy (0.726, 0.61), overcast (1, 0.33), rainy (1, 0.17), storm (1, 0).
- **Gusts** are three sines with fixed wave vectors, at `point - travel`, the phase reduced in integers before `Angle::sin` (`transform.rs:373`, portable), from 0.6 to 1.4 of the mean. They ride with the air, so a change of wind does not make them jump. One WGSL function repeats them for plants. A test compares the two at 1,000 points to 1 %. Clouds take twice the ground's wind and travel.
- **`State::at(tick, parameters, travel, previous, age)`** in `thrum-cloud-model`: `State::new` starts at tick 0 and `step` takes only the next tick, so today a rewind, a load or a late joiner has no clouds. Leave the air history empty: only rolling mist reads it (`ground/rolling.rs`). A test steps 10,000 ticks and compares positions with `at`.
- **Wetness** gains `rain / 6` of what is still dry each minute, and loses a tenth each minute without rain. Chosen by eye.
- **`open_sky`** casts from 0.1 m above the point to above `bounds().max`, on all layers. From the point itself it would fail for anything standing on the ground, because a ray that starts on a triangle's plane or a box's face hits at once (`thrum-sim3d/src/ray.rs:88`, `:444`). Test it on a box, a terrain and the scene's floor.

**Which cloud renderer.** The engine has two. `HeapedForm::Plumes` takes any cover and kind at any tick, which the page needs. `Front` draws the better storm for about a quarter of the price, but is fixed to one sounding and cannot come out of fair weather. Use Plumes and accept a flat dark deck as the storm. Leave ground mist out: it turns off the sparse refresh, which cost 73 of 138 ms in a view up from the river (the audit). Nothing public names the renderer.

It is also the dearest part of the picture, and nobody has timed it in Chrome. So slice 1 starts with a day of timing: V1's local volumes against the outside valley's `lean` settings at half resolution, on both targets, at 1280 × 720, from 2 m up looking 30° above the horizon. Take the cheaper one that looks right. If it adds more than 10 ms in Chrome, a small trace in `Front`'s style (filtered 3D reads, one light model) becomes the next slice, ahead of the river. The review of 22 December estimates 1 to 2 ms for it. The calls and the rules do not wait for it.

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

- **One member at a time.** The host has one contribution slot. Attaching rebuilds everything in it, and `replace_scene` drops it (`thrum-render/src/runtime/scene_replace.rs:70`), so a live reload would lose the sky. Slice 1 changes `thrum-render`: `SceneContributions` members get names, `FrameHost::replace_member(name, Option<Box<..>>)` swaps one and rebuilds that one, as `rebuild_members` already does for staged members, and `replace_scene` keeps the contribution and rebuilds it. When frames are in flight (`pending_frames`, `runtime.rs:1863`) the swap waits: the last picture stays up for at most two frames while the world runs on. That is the only way in Chrome, where the host cannot block. `Draw3d` in [the feel design](feel.md) uses the same list.
- `picture.rs:48 prepare3d` fixes `sky_overlay`, `sun_optical_depth`, `sun_path` and `wetness` once for the game. If any scene has weather, set all four, with providers that answer "clear" and "dry" elsewhere. Wetness is one value for the scene.
- **Rain** becomes a pass of its own, with a 256² height map of the solids within 64 m of the camera so that roofs stop it. Rings on the water stay with the water. A part that fails is detached and reported through the notice the host already has.
- **The feature** is `outdoors = ["play", "dep:thrum-clouds", "dep:thrum-cloud-model", "dep:thrum-water", "dep:thrum-water-model"]`. With `thrum-sea`, `thrum-sea-model` and `thrum-rain-model`, which the water needs, seven crates want registry versions and entries in `.config/architecture.toml`. It is a feature and not a function that the linker drops, because every 2D game would compile the seven, and because a joiner receives water it never poured. The shared engine build is keyed by features (`tools/thrum-cli/src/engine.rs:271`), so all 3D template games still share one. The cloud volumes copied from Broadsides carry an owner-only licence and must not enter it.
- The rules half is always compiled: about 1,200 lines (estimate). Compare a 2D export's size before and after slice 3. Over 40 KB, put the survey behind the feature and refuse `pour` without it.

## What it must not break

- **Replay, rewind, saves, digests.** Weather, air and recipe are world state. Old recordings keep their digests, because the air and the new codes are written only when used.
- **Late joiners** get the recipe and compile the land. Cut ground is never sent.
- **Prediction.** A test: a control rule reads `wind_at` while the host calls `turn_to`, and no correction follows once both have seen it.
- **Live reload.** A saved rule keeps the weather, the sky and the water on screen.

## What it costs

An M3 Max, and none of it quiet.

| Part | Record |
|---|---|
| Plume clouds, Mac, 1080p, 643 × 362 layer | Trace 10.8 to 13.4 ms, 13 to 16 ms in all, load 18 to 55 (`.orchestrate/evidence/CLOUDS/WP29-handoff.md`). Refreshing one texel in 16 more than halved the trace, and cloud edges stepped in a fast pan (`docs/plans/CLOUDS/DESIGN.md`) |
| The same, Chrome | No GPU time exists. In early December the V1 valley at 1080p presented 477 of 514 browser frames at noon and 88 of 529 at sunset (`CLOUDS/WP29/occupancy/lean/chrome-*/runtime.json`) |
| Their memory | About 77 MiB of coarse volume and 102 MiB of light cache (CLOUDS log before `c719b002b`) |
| Their processor time | About half of 12 to 13 ms a frame on the river (measured 23 December 2026) |
| Water, river walk, Mac, 720p | Surface 5.7 ms and shore film 5.3 of a 50 to 60 ms frame (same) |
| Water map | 16 bytes a cell a layer: about 8 MiB for a lake and a river at 257², 128 MiB at 1,025² (calculated) |
| Trees, forest walk, Mac, 720p | Plant shadows 12.5 ms of a 28 to 30 ms frame, all surfaces 10.8 (same audit) |
| Compiling the land, 257² | Tens of milliseconds, once for each change (estimate) |

**Target.** The page's valley at 1280 × 720: 60 frames a second on this Mac and never under 30, in Chrome too, as the roadmap asks of River Bend. The parts above do not add up to that yet. Keeping cloud shapes between frames and shrinking the shore film, both in the roadmap's section 6, land before slice 3. Each device starts at fixed settings, and this is the order in which they go down: cloud refresh, the water preset (`Medium` on the Mac, `Low` in Chrome), plant shadows past 60 m, the distance plants are drawn to. The governor then lowers resolution, never below 67 %. A water box over 64 MiB is drawn at twice the cell, and the host says so. Time each slice in three views: along the shore, into the wood, and up at the sky.

## Slices

Each lands alone, with its part of the page. A look review by somebody who did not build it closes slices 1, 3 and 4, in motion, at noon and low Sun.

1. **Weather, clouds and wind.** The timing day, `State::at`, `replace_member`, `Weather`, the feature in the 3D templates. Judge a still of the storm deck before building the rest: if it does not read as a storm, the page says "a closed deck". *Proof:* 60 seconds on both targets, fair to storm, with a flag that a rule drives; rewind from 40 s to 20 s and the same clouds are there; save a rule and the sky stays.
2. **A lake.** The level contract, `Terrain::flat` and `shaped`, `.shore`, `.steep`, `pour`, `level.water`, waves by wind. *Proof:* a walker wades in to the neck, and the waterline on the model is where the rule says; remove the lake and the ground closes.
3. **A river.** *Proof:* the page's valley, with 50 leaves that ride from the source to the lake and never stop on a bank; one digest on the Mac and in Chrome; a late joiner sees the same.
4. **Trees.** *Proof:* a gust crosses the wood as a kite that a rule drives lifts; none stands in the river or the cabin, and removing a crate moves none.
5. **Rain.** Streaks, wet ground, rings, `open_sky`. *Proof:* a shed in a storm: dry floor, wet yard, a fire outside that dies and one inside that does not.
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

**Not checked:** what an idle sky overlay costs a menu scene (slice 1 measures it), that no water pipeline depends on the map's size (I read `shader_settings` and `sampling_source`, not every pass), and how a `Model` from a file will be spelt.
