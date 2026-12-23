# Rivers: flow solved from the bed, and the falls in it

RIVERS turns a bed and a source of water into a river a game can use. It works out how deep the water stands and how fast it
runs, where it breaks white, and how it leaves a ledge and lands. The game then moves one number, the gauge, and the whole
river rises or falls with it, for the picture and for physics alike.

A solved river is data in the water map. [WATERS](../WATERS/DESIGN.md) draws it, answers queries on it, carries its foam and
solves the waves on it. This page covers only what makes a river: the solve, its file, the gauge, the flow's own waves and
falls. Rain isn't a source for a river; [PUDDLES](../PUDDLES/DESIGN.md) owns it.

Paths are under `crates/` unless they start with `examples/` or `scripts/`. `solver/` stands for `thrum-river-model/src/`,
`model/` for `thrum-water-model/src/` and `water/` for `thrum-water/src/`.

## The shape

| Part | What it does | When it runs |
|---|---|---|
| `solver/` | Solves the steady flow over a bed and builds the river file. CPU, `f64`, no graphics | Ahead of time |
| `model/river.rs` | Reads the file and refuses a damaged or stale one | At load |
| `model/samples.rs` | Holds a river's flow samples and mixes them at the gauge | Tick and frame |
| `model/routing.rs` | Moves the gauge from a volume of water, if the game wants that | Tick |
| `model/flow.rs`, `water/flow.rs` | The short waves a current makes | Frame, and per tick for the query |
| `model/fall.rs`, `water/falls.rs` | A fall's path, its plunge and its sheet | Tick and frame |

A **river** is one solve: its reaches, its falls and one gauge. A **reach** is one `Chart` body in the map, with a level, a
current, two wave gains and a power loss in every cell. A **brink** is where the bed drops away. A **fall** joins the reach
above a brink to the water or ground below.

### From a bed to a river

1. The game gives `solve` or `solve_samples` a `Declaration` (`solver/declare.rs`): the bed grid, the springs or the source
   body, the bodies the water may reach, and Manning roughness as one value or a grid.
2. The solver floods the bed to find spill levels, fills pools to their sills, then marches in pseudo-time until the flow is
   steady (`solver/solve.rs`). It refuses by name what it cannot solve.
3. It works out loss and wave gains, splits the wet cells into reaches at each fall that carries water (`solver/solve.rs`) and
   traces the falls (`solver/fall.rs`). `solver/samples.rs` puts several flows on one footprint and finds the wetting gauges.
   `solver/chart.rs` and `solver/store.rs` write the `RiverFile`.
4. The game adds the reaches to its map as bodies and calls `Map::add_river`, which accepts the whole river or none of it.
   `Water::enable_falls` takes the falls.

`examples/water/src/river.rs` with `river/store.rs` is the complete set-up. A native run solves when the keyed file is
missing. The browser only reads the files `scripts/scene_web.py` packages, and refuses a missing one. **After a change to the
solver, a bed or a profile**, both solve again. The valley in `examples/v1-game` doesn't notice: it takes the key pinned in
its `valley.json`, so run its `solve_forest_river` example and pin the new file and key.

### A tick

The game sets the gauge with `Map::set_gauge`, or leaves it to a body or another river. If it routes, it calls
`RiverRouting::route` with the volume that arrived and publishes the gauge it gets back (`examples/water/src/shore.rs`).
`Water` then posts each fall's births and impulses against that tick's map.

### A frame

The map mixes levels, currents, gains and loss at the displayed gauge. The two flow bands are evaluated for the display time.
The fall meshes are rebuilt when a level or gauge has moved. Everything else is WATERS' frame.

### Who owns each kind of state

- **The game** owns the gauge, or the inflow that moves it, and roughness.
- **`Map`** holds the current gauge and the mixed rows. The file and its samples never change while the game runs.
- **Flow bands and falls keep no state.** Each is a function of the time and the map.

## The decisions that bind

### Solve the steady flow, ahead of time

The solver finds the steady state of the shallow-water equations with friction. The alternatives failed on ordinary beds. A
spline with a painted level has no idea what discharge its shape can carry. Following the steepest descent fails at the first
pool and cannot make a jump. An offline particle simulation gives no level to query. A live solver is
[WATERS' decision](../WATERS/DESIGN.md#the-water-map).

The scheme in `solver/scheme.rs` rests on five choices. Keep them all.

- **HLL flux in finite volumes**, so discharge is conserved and a jump lands where momentum puts it.
- **Chen and Noelle's reconstruction of the bed step.** Audusse's more common one loses part of the slope's pull when the bed
  falls further across a cell than the water is deep. In the design's trial it stood 23% too deep on a steep thin sheet,
  against 1% to 5%.
- **Friction linearised about the old discharge.** Taken about the new one, the answer changes with the step size.
- **A brink passes the flow at its critical depth**, or as it arrives if that is faster, and the cell below looks like a wall.
  Water leaves the lip at 0.715 of the critical depth. A lower dry cell in place of that face drew the lip down so far that
  the fall was thrown 3.2 times too far.
- **The same bytes for any thread count.** Rows are summed in a fixed order, and thread count is left out of the file's key.

### Refuse, and say where

The solver writes nothing if water reaches the edge of the rectangle, a source has no way down, a source body's range drops to
its sill or below, the river meets a body along cells that aren't one row or column, or the flow has not settled within the
step budget. Each error names the river or body, and the place where it has one (`solver/error.rs`). Stretches under four
cells wide are only reported.

### Several flows and one gauge

A river stores samples at rising gauges and mixes between the two either side. One flow with a stage added to it lost: a lake
outlet's discharge changes about 80 times over 0.6 m of lake level, so a single middle flow is far wrong at both ends.

- **Where the gauge comes from** (`Gauge` in `model/samples.rs`): a source body's level, a place on another river's reach, or
  a stage the game sets. A spring river's gauge is the level at its first spring. One solve samples either one source body or
  one set of springs, never both.
- **Spacing.** A source body's range is sampled at most 0.3 m apart (`sample_spacing`). A mix isn't itself a steady flow.
- **Drying and wetting.** A cell that is wet only in the upper sample stays dry until its own **wetting gauge**, then rises
  from its bed. Mixing alone would lift a film of water off dry ground all along the bank.
- **Wetting gauges flood outwards** from the water in the lower sample, the springs and the places falls land. Starting from
  the lower water alone left a reach between two falls dry for ever.
- **All samples share one footprint and the same ends.** `add_river` refuses a river whose samples disagree.
- A stage outside the range is clamped and counted in `Map`'s `clamped_stages`.

**A closed source** is an all-zero first spring sample. It is solved as still water: pools keep their level, with no march and
no current.

### Dry cells next to water have a level too

The surface is drawn past the waterline, so dry cells need a level. A dry cell takes its nearest wet neighbour's level if that
is under its own bed, and otherwise 5 cm under its bed (`dry_margin`, `solver/chart.rs`). Copying the nearest level everywhere
stood 0.8 m of water in a hollow behind a ridge. No reach's footprint crosses a brink, and the reach below takes the rock
under the brink as its bank. Leaving that rock out drew a straight waterline one cell off the cliff.

### Routing moves the whole river together

`RiverRouting` turns inflow into a gauge, so a flood pulse rises and drains with the right volume. It knows how much water
the river holds at each gauge and how much leaves, and solves one implicit step by binary search. The receipt says what was
admitted and delivered, and water over the top of the range stays upstream. It needs an independent stage that spans every
sample, one discharge per sample, discharge that never falls as the gauge rises, and storage that rises without a jump.
This is a bucket, not a wave: the whole reach rises in the same tick, and the sea or lake below isn't filled.

### The flow makes its own waves

A river has ripples on a windless day, so chop comes from the current and not from the wind's waves. Reusing the wind's
cascades at a gain gave none in a calm. Prepared standing waves do not know the discharge.
The solver sets a height from the energy the bed takes: rms height is `2 × depth × min(S, S_cap)`. `S` is the friction slope
`n² × speed² ÷ depth^(4/3)`. `S_cap` is 0.075, where the chop reaches the 0.6-of-depth limit. The height is shared between two
bands by depth, over 0.15 m to 1 m. The bands are loops on patches 3 m and 13 m wide (`model/flow.rs`). They move only up and
down, because the current already carries them.

The query must not depend on the camera or on quality, so `encode_tick_upload` in `water/lib.rs` evaluates the bands again at
the source frame's time when a query needs them.

### Whitewater from the flow

The solver keeps an energy account, and a cell's **loss** is the power that breaks its surface, in W/m²:

`ρ g × (max(0, head lost − friction's share) + |q| × max(0, S − S_cap))`

The first term is jumps, ledges and the wakes of rocks. The second is friction beyond what chop can hold, which whitens a
steep chute. A chute of 12% carrying 0.15 m²/s loses about 66 W/m². Below 24 W/m² the surface stays dark, and from 40 W/m² it
breaks fully (`CHART_LOSS_BREAKING`, `water/foam.rs`). To whiten a reach, reshape its bed. Raising the roughness everywhere
hides the flow's direction and the banks. A hand-made chart must supply loss in the same units, `ρ g` included. Falls don't
use the threshold, and `water/falls/plunge.rs` has its own copy of the birth rate, so tune both.

### Rings on running water

One mean current for a whole window left rings from a pool and a riffle 3.25 m out of place after five seconds. So each
connected region is solved with up to four **carriage currents** and blended by weight
(`water/interaction/regions/currents.rs`). Extra currents are admitted last, within the limit on solves, and the report counts
those dropped.

### Falls

**A brink belongs to the bed.** It is a drop of at least 0.75 m on ground steeper than 1.5, and it is in the same place at
every flow (`solver/brink.rs`). A lower drop stays in the chart as a chute. Water over a brink leaves as a free overfall. If
the body below stands over the lip even at its lowest level, the solver treats that edge as ordinary channel.

**A path is traced from each piece of lip.** It falls freely, follows the face where rock is in the way, and leaves when it is
clear (`solver/fall.rs`). It ends in a body, or on ground gentler than 1.5, where a new reach starts with the water's
horizontal momentum. A path that has not landed in 30 s is refused.

**One calculation says where a path meets the water:** `Segment::new` in `water/falls.rs`. The plunge calls it with the
committed map and the sheet with the displayed one. Two versions would part the splash from the sheet as the pool rises.

**A fall that the pool can drown is refused**, anywhere in both ranges (`validate_falls`, `model/fall_bank.rs`). It searches
inside each interval, because a joined level doesn't have to rise steadily with the stage.

**Births and rings differ.** Foam and air come from the whole power of the fall, `ρ g q z`. An impulse comes only from the
unsteady part, with its mean removed (`PlungeProfile`). Pressing the full weight on a pool would hold a permanent dent in it.

**The sheet is ribbons and strands, not a surface with a pattern.** `water/falls/sheet.rs` draws a film over the crest, joined
ribbons while the water is thick, and round strands once it thins, with splash sprites at the foot. The first pass writes only
depth and coverage, for the solid cores. The second blends in all the colour. Both run before the water gathers the scene, so
the pool sees the fall. The pattern is fixed to the time a piece of water left the lip, so it stretches as the water speeds
up. The breakup length, `6 × q^0.32` by default, makes a flood look clearer than a middling flow, so tune `SheetProfile` by eye.

## Numbers that must hold

Solver defaults are in `Profile` (`solver/declare.rs`) and are part of the file's key.

| Number | Why | Where |
|---|---|---|
| Level rate 1e-5 m/s, imbalance 0.2% | What "steady" means. Shipped rivers are looser, up to 2.5% | `Profile` |
| 400,000 steps | Past this a flow is refused, not written | `Profile::step_budget` |
| 2 margin cells, joins blended over 2 m | The drawn edge and the river's mouth have rows to read | `solver/chart.rs` |
| Depth limit 0.6, chop 2 | Must match the map's limit, or chop and foam overlap. Nothing checks | `Profile`, `limit` in `model/waves.rs` |
| Band rms 0.01 m and 0.03 m | File gains are divided by it, so it must be the installed bands' height. Nothing checks | `Profile::band_rms`, `FlowBandsProfile` |
| `SOLVER_VERSION` 4 | Raise it when results change, so that keys do | `solver/store.rs` |
| 16 bodies drawn in a map | Each reach takes one | `BODY_LIMIT`, `water/map_gpu.rs` |
| 4 carriage currents a region, 16 solves | Solves are the cost | `currents.rs`, `interaction::Limits` |

The knobs `river.flow_band_cadence`, `river.depth_refinement` and `river.fall_path_spacing` never change an answer.

`scripts/river_cost.py` and `scripts/valley_cost.py` record cost. The solver's tests are in `thrum-river-model/tests/`. The
drawn river's are in `examples/water/tests/` (`river_*`, `flow_bands_gpu`, `current_ladder_gpu`, `falls_gpu`).

## What was tried and failed

The fall's sheet took the most attempts. Don't go back to these:

- **One sheet surface with a thresholded pattern.** It read as a cloth curtain with a hard hem, and tuning never fixed it.
- **A flat approach strip joined to an airborne sheet with its own curve.** The two disagreed at the lip and left an
  overhanging plate and a crease. The film has to follow one curve over the crest.
- **Ending the sheet at the pool's level**, by a cut or by thinning it above. Either leaves a straight line or hanging tips.
- **Side edges in open air.** The sheet looks cut out. Set the lip between rocks that hide its edges.

## Known limits

- **Steady flows only.** There is no flood front, no travel time and no backwater from one routed river into another. When a
  closed river opens, it is wet along its whole length at once. No river takes rain or puddle overflow.
- The solver is first order. A steep fast reach stands a few per cent too deep at 0.25 m cells.
- **Falls are drawn only in `examples/water`.** They have no sound and no mist in the air.
- `examples/water/src/shore/valley.rs` (River Bend and Cinder Reach) isn't solved. It writes levels and currents from a survey
  function, and its loss leaves out `ρ g`, so it never foams from the flow. The one in `shore/bed.rs` is the same.
- The island's fall adds a closed sample by hand (`add_closed_spring_sample` in `examples/water/src/river/store.rs`). It isn't
  in the key, so delete the stored files after editing it.
- `examples/v1-game` loads a solved river, but nothing there moves its gauge.
