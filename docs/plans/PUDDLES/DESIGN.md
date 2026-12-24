# Puddles: rain, puddles and wet ground

PUDDLES makes rain do something. Drops fall with the wind and stop at roofs. Ground darkens and shines, hollows fill, spill
into each other and join, and rings spread on every body of water. When the rain stops, the puddles stand, shrink and dry. The
same numbers drive the picture and the game, so a game can ask how deep a puddle is or whether a spot is dry.

[WATERS](../WATERS/DESIGN.md) draws a puddle like any other water, [CLOUDS](../CLOUDS/DESIGN.md) can supply the storm, and
[RIVERS](../RIVERS/DESIGN.md) solves running water. The mass of rain is accounted for as
[the engine contracts](../../design/CONTRACTS.md) say (C09).

Paths are under `crates/` unless they start with `examples/`. `rain/` stands for `thrum-rain-model/src/`, and `water/` for
`thrum-water/src/`.

## The shape

`thrum-rain-model` is the whole simulation, on the CPU in `f64` with no graphics. `thrum-water` draws it.

- **`Tree`** (`rain/tree.rs`) cuts a bed into hollows, once, ahead of time. A leaf is one hollow. A parent is two hollows that
  have joined over the pass between them.
- **`Canopy`** and **`ShelterGrid`** (`rain/canopy.rs`, `shelter_grid.rs`) hold the roofs and tree crowns a game gives, each
  with the share of rain it lets through. The first answers for rain falling straight down, the second for slanted rain.
- **`GroundClass`** says how a kind of ground takes water: how fast it soaks and drains, how much its pores and its small
  relief hold, and how it looks wet. A table has at most eight.
- **`RainBands`** (`thrum-water-model/src/rain.rs`) gives the rings on water as a function of time and the last second's rain.
- **`WetGround`** (`water/wet_ground.rs`) packs all of it into one texture for the ground material and the film.

### Two ways to rain on ground

| | Even rain | Rain in space |
|---|---|---|
| State | `RainState` with `GroundStores` | `RainTiles` |
| Rain | One rate, straight down | A rate and a wind for each cell of a `RainField` |
| Wet ground | Three stores for each ground class: under open sky, half the rain and a quarter | A store for each tile, and for each side of a roof or wall |
| Drops you can follow | Only if the game supplies `RainReceivers`, as the yard does | Built in |
| Used by | `examples/v1-game/src/rain.rs`, `examples/water/src/island/rain_yard.rs` | `examples/water/src/island/storm.rs` |

Use the first for a valley under one shower, because its cost doesn't grow with the area. Use the second where a front crosses
the view, or where walls and wind matter. Both step the same tree of hollows.

**`MovingReceiver`** (`rain/moving.rs`) is a boat or other rigid thing in the rain. Its stores and shelter stay in its own
frame, and its motion changes which way the rain comes from. `examples/water/src/floating/rain.rs` is the example.

### A tick

1. Take one tick of weather. `RainInterval` names the tick, the rate, the drying and the revisions of the ground and shelter.
   `RainField::sample` reads a storm from a committed `Front`.
2. Apply it. Rain in space uses `RainTiles::apply`. Even rain uses `RainExchange`, or `RainState::step_with` and *then*
   `GroundStores::step`.
3. Publish the levels with `Map::set_levels` and the wet ground with `WetGround::publish` or `publish_spatial`.
4. Commit the rate to the map's `RateHistory`. The interval that ends at tick `n` is entry `n − 1`. **Only then drain the query
   mailbox**, because an answer includes the rings of the tick it is used at.

### A frame

The rings are summed into layers of the wave textures (`thrum-sea/src/rain.rs`). The ground material reads the wetness texture
(`water/wet_ground.wgsl`). A separate pass draws the standing film (`water/wet_film.wgsl`), or the material does if the ground
was made with `WetGround::new_forward_at_datum`, as the valley's is. The water pass draws the puddles, and one pass after the
opaque scene draws streaks and splashes (`water/rain_streaks.wgsl`).

### Who owns each kind of state

The game owns the rain state in its world and steps it. `RainTiles` can be saved and restored whole. `RainState` can be too,
but `GroundStores`, `RainExchange` and `MovingReceiver` have no save bytes, and `step_with` refuses a restored state beside
fresh stores. So even rain can be rolled back by cloning but not loaded from a save. `Map` holds only this tick's levels.
**A view never changes the rain:** streaks, splashes and rings are worked out from the committed history and the display time.

## Decisions that bind

### One body for all the hollows, and a tree inside it

Two puddles that touch become one, and later part again. A body for each puddle lost, because bodies can't overlap and a merge
would change identity and reset the rings. A mask under one flood level can't hold two levels. A live shallow-water solver
costs every tick and depends on the device. So a stretch of ground is one `Hollows` body with a level for each hollow. Volumes
sit in tree nodes that between them cover every hollow exactly once. A full node spills to its neighbour. Two nodes full to
the same sill become their parent, and a parent that falls below its sill splits again (`rain/fill.rs`).

### Every drop is counted once

Each kilogram goes to the first thing it hits, then to a named sink: the crown, the ground, a puddle, drying, or over the edge
(`Account`, `SpatialReceipt`, `MovingReceipt`). A tile or boat step that doesn't balance is refused. `RainExchange`,
`RainTiles` and `MovingReceiver` ignore a repeated interval. A skipped or conflicting one is an error and changes nothing, so
a world can retry a tick. `RainState` stepped by hand has no such guard. Weather that is missing, stale or outside its area is
an error too, never dry air (`rain/source.rs`).

### A puddle fills the pores under it slowly, and never owes water

Filling the pores as soon as a puddle covered them stopped puddles forming at all. On ground that soaks 1 mm/h, 2.7 ml of a
208 ml shower was left. So the bed takes water at the class's soak rate, then at its percolation rate once it is full.

With even rain, ground also changes owner as a puddle moves over it. Each hollow keeps a **mark**, the height below which the
ground is on the puddle's account. When the level falls, the puddle must hand that ground back as wet as the open ground is.
If it hasn't the water, nothing moves and the ground is **held** until it has. Lending the difference is not allowed, because
that is water that doesn't exist. Rain on held ground belongs to the ground, not to the puddle. `RainTiles` needs none of
this, because each tile keeps its own pores.

### Shelter is content, not a picture from above

Shelter decides how fast a puddle fills, so it can't depend on a camera. A depth map drawn from the sky each frame lost. A
column holds at most two shelters, and preparation refuses a third by name and place. Under wind, rays are followed through
the same grid, so rain drives in under an open eave. Exposure passes from one share to the next over `edge_width`, or the dry
edge under a roof is a ruled line.

### Wet ground is a function, not a painted map

The material asks for wetness at a point, and the same function exists in Rust (`rain/ground.rs`) and WGSL. Two stores matter.
**Pores** darken the ground. **Surface water** makes it shine, and lies in the low parts of the relief. A drying film goes
first, then the pores, more slowly. A shrinking puddle leaves a damp margin. Darkening follows the light trapped under the
film: albedo `a` becomes `(1 − R)(1 − p)a / (1 − pa)`, where `R` is the film's reflectance and `p` the share it returns to the
ground (`rain/look.rs`). Where the film pass draws the shine, the material must not add it again. The shader and `look.rs`
disagree on two things: the porosity of a ground class that gives none, and how gloss from pores and film combine. No test
compares them, so give each class a porosity.

### Rings come from a schedule of drops

A square metre takes thousands of drops a second, so drops can't be records, and impulses into a stepped solver can't show
waves this quick. A tiled texture of ring normals has no calm centre and no crests.

`RainBands` picks drops from a hash of place and time. Each adds a ring from a table made from water's own dispersion
(`rain/rings.rs`). A drop falls if the rate **at the tick it lands** allows it, so rings finish after the rain stops, and none
appear that should have fallen in the dry. Smaller drops only roughen the reflection. The two patches are 6.4 m and about
7.16 m wide, in an irrational ratio. Patches of 1.28 m and 2.1 m visibly repeated.

**A query works out its rings on the CPU.** The textures hold the display's time, not the tick's. Drawing the schedule again
for every sample took 30 to 57 ms for 54 points (planning run on the shared Mac, one thread). Now a batch shares one list of
live drops and a prepared table of ring averages over a disc (`thrum-water-model/src/rain/footprint.rs`).

### Near the viewer, one drop makes the streak, the splash and the ring

Three effects that only match in rate look wrong up close, because a ring appears where no drop fell. Within about 2 m of a
point just ahead of the viewer, `ImpactSchedule` follows single drops down the wind they really met and through the shelter,
and each draws all its phases (`rain/schedule.rs`, `impact.rs`). By 3.1 m this has faded into the hashed bands and streaks,
and the two rates always add up to the weather's. `water.rain_impacts` sets how many are followed, from none to 128 a square
metre a second, and `water.rain_cadence` how often the bands are redrawn. Neither changes a store or an answer.

### Small water needs a small wave level and more than one mirror

The usual 0.25 m interaction cell is a quarter of a puddle. Set `Profile::fine_interaction` for rings round a foot or a stone:
2 cm cells in a 5 m window. It then holds every wave under 1 m and the coarser level gives them up, or each would be drawn
twice. The game posts each footfall as an impulse.

One mirror plane for a whole yard was wrong both ways: a low puddle lost the feet of things standing in it, or a high one read
beside its own reflection. Puddle levels are grouped into bands 5 cm tall, ranked by the screen area of their water
(`water/optics/mirror/bands.rs`). Bands without a view use the screen's reflection.

## Single-texture GPU packing and Chrome WebGPU binding fit

Chrome gives a shader stage 16 sampled textures, 12 uniform buffers and 8 storage buffers. A clouded, wet scene uses all 16
textures in the forward pass. These rules keep it inside:

- **All ground wetness is one texture, `wetness_field`** (`thrum-render/src/wetness.rs`). Classes, hollow levels, tiles, shelter
  columns, relief patterns and shores are addressed rows in it. New wetness data gets rows, never a binding.
  `water/wet_ground.wgsl` writes row numbers as literals, so change them with the constants in `water/wet_ground.rs`.
- **Rain adds no buffer to the water draw.** Its settings are the last row of the canopy texture, and the local rings are two
  more layers of the wave array (`water/rain.rs`).
- **The film has its own bind group**, so it doesn't carry the water surface's textures.
- **When uniforms run out**, `water/prepare/portable.rs` turns some records into read-only storage and changes the shader text to
  match. When textures run out, the forward pass drops the mist's ground band (`CloudVariant::without_ground`), and then the
  look's bounce and its reflections.
- **Count bindings across every group of a pipeline**, including those the shader doesn't read.

## Numbers that must hold

| Number | Why | Where |
|---|---|---|
| Hollows under 3 mm deep are filled in | They are relief, and would make thousands of puddles | `Profile::least_depth` |
| 2²⁰ cells and 4,096 hollows a body | Refused above | `HollowsProfile` |
| One level across wet cells that touch | A table that breaks this is held at the last one and counted; `set_levels` returns false | `Map::set_levels` |
| A ring lives 1 s and reaches 0.32 m | The rate history must hold a second and a tick | `RainBands::set_history` |
| Drop history 2 s and one tick | A drop's fall and its 1 s ring must both fit. Nothing checks this, so keep the entry plane low | `DropHistory` |
| Below 10 mm of water, rings shrink | Shallow water can't carry them | `RingProfile::deep` |

Tests are in `thrum-rain-model/tests/`, `thrum-water/tests/wetness_gpu.rs`, and `examples/water/tests/` (`rain_*`,
`puddles_gpu`, `wet_*`). `scripts/rain_cost.py` records cost.

## Known limits

- **Runoff has no travel time and isn't drawn.** Water that ground can't hold is in its hollow in the same tick.
- **Crowns don't drip.** What they catch is gone from the world.
- **Feet leave no wet prints.** The glossary defines canopy drip, overland runoff and wet footfall, but no code has them.
- Rain never raises a river or a lake; it is counted as leaving (`Drain::Reservoir`). Drying ignores shade and wind.
- With even rain, the ground a puddle leaves takes its class's state at once, and held ground can look matt beside a shiny film.
- Drops share one wind across the whole rain region, though its cells may have different rates.
- Even rain without `RainReceivers` draws its streaks in one fixed wind (`water/rain.rs`), whatever the weather's wind.
- Under part shelter, even rain scales ring height by the share of rain let through, and rain in space by its square root.
- `WetGround::new_mapped_shore` refuses maps with charts or flow bands, so rivers wet their banks in game code
  (`examples/water/src/shore/film.rs`).
