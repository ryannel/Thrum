# Waters: one water system for every body of water

Water gives a game seas, lakes, rivers, falls and puddles that share one surface, with waves, wakes, foam and spray. It
reflects and refracts the scene, the camera can go below it, and floating things can ask it where it is. A game declares its
bodies of water once. The renderer draws them, and physics reads the same water a tick or two later.

[SEA](../SEA/DESIGN.md) covers the wave field, [RIVERS](../RIVERS/DESIGN.md) how a river's flow is solved, and
[PUDDLES](../PUDDLES/DESIGN.md) rain and wet ground. Clocks, units and shared light follow [the engine
contracts](../../design/CONTRACTS.md). File paths are under `crates/` unless they start with `examples/`, `scripts/` or
`.config/`. A bare file name is in the crate being discussed, usually `thrum-water/src/`.

## The shape

### One water in four parts

1. **The map** says which body covers a place, and gives its level, current, wave gains and bed.
2. **The waves** are ambient waves, which are functions of time, plus the interaction waves that bodies and impacts make.
3. **The carried material** is foam, submerged air and slick, moved by the current, the waves and the wind.
4. **The optics** turn all of that into light, above the surface and below it.

A body of water is a row of data that all four parts read. It never has a renderer of its own. A renderer for each kind of
water lost because every boundary between two of them was a visible seam and a second answer for physics.

### The crates

- `thrum-sea-model` holds the wave spectrum and its exact CPU evaluation.
- `thrum-water-model` holds the map, depth limits, surf, falls, compartments and hull displacement. It is `f64` CPU code
  with no GPU, and the shaders are checked against it.
- `thrum-river-model` solves a river's steady flow ahead of time and writes a river file. `thrum-water-model` reads the
  file, so a game does not link the solver.
- `thrum-sea` evaluates the ambient waves on the GPU. It owns no clock, submission or history.
- `thrum-water` is the renderer contribution. It owns the GPU map, interaction waves, foam, optics, caustics and query.

`.config/architecture.toml` holds the permitted dependencies.

### The main types

- `Map` and `BodyKind` (`thrum-water-model/src/map.rs`): a body is a `Sea`, a `Basin` (a lake or pool found from a seed
  point), a `Chart` (a river reach with its own level and current) or `Hollows` (puddles).
- `Water` and `Profile` (`lib.rs`): the contribution and what it is prepared to do. `Water::mapped` takes a map of any
  bodies, and `Water::new` a single sea.
- `QueryMailbox`, `BodyQuery` and `BodyAnswers` (`query.rs`): a body's sample points in, and heights, slopes, velocities and
  depths back.
- `BodyPressure`, `Waterplane` and `Impulse` (`interaction.rs`): the forces bodies put on the water.
- `Hull`, `Propeller` and `Waterline` (`foam.rs`): the hull work that makes foam and spray.
- `LiveForcing` (`live_waves.rs`): wind and swell that change while the game runs.

### The system as it runs

**A tick.** The game moves stages and gauges, posts query points, and posts the forces its bodies felt. The body query has
its own tick stage (`encode_tick` in `lib.rs`), so it runs whether or not a view is drawn.

**A frame.** `encode_upload` samples the map and forcing at the display time. Then:

1. `encode_effect` evaluates the ambient waves, steps any new ticks of interaction and foam, and fills the surf cache, rain
   field and caustics.
2. The scene draws its opaque objects, and up to two mirror views of the scenery.
3. The graph in `prepare.rs` filters the mirrors, draws the falls, gathers the scene behind the water, builds the lens cut,
   and draws the shore film, shafts, underwater medium, surface and spray.

**Who owns each kind of state:**

- The game owns bodies, forces, stages, gauges and the clock. Buoyancy, drag and boats are game code
  (`examples/water/src/floating.rs`).
- `Map` owns levels, currents and which water is connected.
- `Water` owns the interaction waves and foam, each as two committed endpoints on the GPU.
- Ambient waves, flow bands and falls are worked out from the time and the map. They keep no simulation state.

## The decisions that bind

### The water map

**Flow is solved once, ahead of time, and the map is prepared on the CPU.** The draw, query, foam, interaction waves and
model all use the same tables. A live shallow-water solver on the GPU lost. It is hard to keep stable, a stream may not
reach its end, it costs every tick, and the CPU cannot read it without a wait. So there are no flood fronts.

**Every place has one body.** Hollows are looked up first, but may not lie in another body's water. Then a chart wins over a
basin, and a basin over the sea.

**Joins belong to the map, not the draw.** A river's row blends into the row of the body it meets, so level, current and
gains agree for every reader, and a rising lake backs up into the river's mouth. A blend in the draw would not reach physics
or foam.

**Bad maps are refused, not repaired.** `Map` refuses overlapping bodies of one kind, a bank that does not hold its water,
and joins that are missing or conflict. It checks both ends of each stage's range. At runtime a stage outside its range is
clamped and counted in `clamped_stages`.

**A sill is a prepared level, so connection is one comparison.** For each bed cell of a moving basin, `map/sills.rs` stores
the lowest level that joins it to the seed, and any tick or drawn level is compared with that. The GPU compares ranks
(`map_gpu/sills.rs`), because a level and a sill can round to the same `f32`. A chart is the exception. Its banks keep the
tick's connection while the drawn level blends, so use `display_stages` for the picture and `sample_stages` for simulation.

**Dry, washed and wet are different answers.** The film on washed sand writes no depth, and the query calls that sand dry.

### Waves on a body: gains

Every body uses the same wave field, scaled by four gains: one for the long waves and one for each shorter band.

- **Shelter.** `shelter` in `waves.rs` compares the energy a lake's own fetch can raise with the energy of the exposed sea.
  Swell counts only in the denominator, so sheltering never creates swell.
- **Depth.** `limit` holds each band's significant height, taken alone, to 0.6 of the depth plus swash. Energy it removes
  feeds foam.
- **Swash depth is worked out at each place, never kept per body.** A value per body left steps at shallow river mouths.
- **Live wind blends power, not amplitude.** Wave vectors and phases never change, so a change of wind is not a jump
  (`Transition` in `thrum-sea-model`).

### Carriage by the current

A river has to carry ripples without stretching them for ever. The ripples are read at two carried places whose ages restart
at different times, and the weights cross-fade so a restart is not seen (`carriage.wgsl`, `flow/renewal.wgsl`). Flow bands
stagger their restarts across the river, because restarting everywhere at once dims a whole reach. Where the current runs
straight along a channel, a travel-time coordinate carries the phase instead (`map_gpu/current_track.rs`).

Cross-fading two samples of one wave lowers it, so fade no more than the restart needs. The query must use the draw's
carriage.

Two flow bands add the chop a rough bed makes, from 0.125 m to 3.25 m long (`thrum-water-model/src/flow.rs`). Their gains
come from the river file. If a surveyed river looks glassy, `surveyed_flow.rs` reports why.

### Surf: the shore transform and the breaker

Surf is an option on the map (`SurfProfile`), for seas and basins only.

- **Waves turn towards the shore because each long wave's delay is solved over the bed.** `ShoreTransform` prepares it for 8
  directions, 6 wavelengths and stages every 0.5 m. A single wave train that follows distance from the shore cannot carry a
  real sea. Working out the wavelength point by point tears the crests.
- **The breaker is a profile bent onto the wave.** Wave height against depth chooses it, with a ratio of 0.78, so the wave
  steepens, throws forward and becomes a bore (`section.rs`).
- **One steady swell on one beach can have a real solution.** `BreakerSection::from_swell` solves a plunging wave and
  `from_beach` adds the run-up. They are prepared once and played by phase, so the draw and query see the same curling
  sheet. A baked simulation drawn on wave fronts lost, and so did a live wave solver round the camera.
- **The surf cache reads the shore tables once for the nodes in view** (`surf/cache.rs`). Reading them again in each draw
  was far too slow to ship.

### Time: content, functions and state

- **Content** is prepared: the bed, river files, shore transforms and the breaker section.
- **Functions of time** are evaluated for the time on display: ambient waves, flow bands and carriage. That time is `(tick −
  1 + α)` ticks (`display_seconds` in `thrum-sea`).
- **State** is stepped by whole ticks and blended between two endpoints: interaction waves and foam.

State advances only with a submitted frame. A capture, a repeated or a discarded frame advances nothing. After a hitch,
interaction and foam catch up by at most 8 ticks, and the fine interaction level by 2. Any more are dropped and counted. A
new timeline or a clock that goes backwards starts history again.

### The surface and the frame contract

**The sheet is drawn forward from its rest places.** Each vertex starts at rest and is moved by the waves. Storing waves on
a world grid and inverting them rounded the crests heavily and cost more. To save work, skip triangles and never move
vertices, because physics, the lens and history rely on the rest lattice (`prepare/support.rs`).

**Waves too small for a pixel become roughness.** Their slope variance goes into the reflection, so distant water keeps its
glitter without shimmer. Fading a slope without adding its variance makes the far sea too smooth. Filter by both axes of the
pixel's footprint, because fading by its long side leaves a smooth belt across the view.

**Water writes depth, motion and reactive coverage.** Crossing the lens rejects history only for the pixels that changed.

**Waves must not fold.** Total horizontal squeeze stays below 0.9 (`LONG_WAVE_CONTRACTION_LIMIT` in `thrum-sea`), and
preparation refuses more. Overturning is the breaker section's job.

**River depth is refined in the pixel** (`map_gpu/river_depth_refine.wgsl`), because a coarse triangle cuts through a steep
reach. The lens cut calls the same height function, so the views from above and below agree. It
stops a tenth of a pixel from the place, whatever the lens, because nobody sees less and each step reads every wave again.
A pass that writes its own depth is tested against the scene only after it is shaded, so the shader leaves out water behind
the ground itself.

**The wet film looks for the shore first.** It is a pass over the whole picture for a band a few steps wide. `film_reaches`
in `foam/film.wgsl` answers most pixels from the texels of the bed, with the same level and swash as the lookup it saves. A
new rule for how far the film goes has to widen that test too.

**Water that nobody sees is not worked out.** The Sun's net is drawn only where the view has water over the ground around the
eye (`sight.rs`), and a band of waves only when some body has a gain for it (`Raised` in `wave_quality.rs`).

**A quality change keeps the simulation.** The map, surf, ambient waves, interaction waves, foam, query ring and body
records move into the replacement (`prepare/carried.rs`). New state that is not added there is lost at each change.

**A new wave or height layer has many readers:** the surface vertex and pixel, the lens cut and its bound, the query, the
caustic rays and the foam births. Search for `wake_at(` in the shaders to find them. The surface pass is also close to
WebGPU's limits on textures and uniform buffers, so check a new binding in Chrome (`prepare/portable.rs`).

### Bodies and the query

Floating things ask the GPU, because only the GPU holds the whole surface. The game never waits for an answer.

- **The query runs in its own tick submission.** Running it in the frame made too many answers late.
- **An answer names its tick.** `drain` gives each live body one new answer per tick. With none ready it returns the held
  answer, carried forward by its height rate, until the profile's age limit.
- **The short bands and the wake come from the last submitted view.** They are carried forward at most 5 ticks
  (`CARRY_TICKS` in `query/gpu.rs`), and then the answer marks them unsupported.
- **A new world or timeline clears every answer.** None comes until its first view is submitted, so the game needs a CPU
  fallback (`live_fallback`, or the model and `report_unavailable`).
- **Everything shares one GPU queue, so a long pass anywhere delays answers.** Reordering passes or allowing older answers
  did not help. Shorten the pass.
- **The query differs from the drawn sheet on purpose.** It adds the short bands and wake at the world point, on top of the
  long waves. The draw and lens move every layer from its rest place. They sit a few centimetres apart in open sea.
- **A body is admitted whole or refused.** Over capacity, bodies are refused in ID order and counted.
- **It finds the highest sheet over a point.** In surf there can be several. The query cuts the sheet from coarse cells to
  fine ones (`thrum-water-model/src/cut.rs`). Following the crest direction, or iterating to a fixed point, picked the wrong
  sheet. The search margin grows with how much the sheet bends, because a fixed 0.5 m missed overhanging lips.
- **Forces may ignore short waves.** `smallest_force_wavelength_m` leaves whole short bands for display only.
- **A body does not sink into its own dent.** The query adds back the dent of the body that asks, and only for it
  (`interaction/static_dent.rs`).

#### Displacement from the loaded shell

`DisplacementCurve` (`thrum-water-model/src/displacement.rs`) turns a closed hull mesh into 256 bands of volume against
water level. Buoyancy and stored energy come from the same curve, so a body does not gain energy by bobbing. The example's
launch uses one shell for drawing and displacement (`examples/water/src/floating/section/shell.rs`), so its draught follows
from its shape and load.

`Compartment` and the slosh types hold water inside a vessel and pass it through openings. `liquid.rs` draws the skin the
game gives it for jets, drops and tanks, and keeps no water of its own.

### Interaction waves

Wakes and splashes run on a dispersive wave solver, stepped in frequency space. Long waves outrun short ones, which gives a
wake its V and its cross waves. The constant-speed wave equation gives the wrong angle and no cross waves. A fixed wake
pattern forgets what the boat did, and a decal lifts nothing.

- **Two windows of 256² cells follow the body the game names** in `post_bodies`, or else the latest impulse. They are near
  at 0.25 m and far at 2 m. `Profile::fine_interaction` adds a third at 2 cm. Each window owns its own wavelengths, split at
  12 m and 1 m. Windows that shared wavelengths were badly wrong.
- **Each stretch of connected water is solved apart** (`interaction/regions.rs`). One transform over the whole window sent
  waves through a sand bar.
- **Depth is a ladder of solves blended cell by cell**: 0.25–8 m near, 1–128 m far, 5–320 mm fine. The deepest rung stands
  for deep water. The finite-depth term belongs in both halves of the step. Using it in one alone makes waves grow.
- **Current is up to four carriage currents per region.** The report gives the largest error left.
- **Regions are labelled ahead, in small slices** (`regions/schedule.rs`). A changed hollow or a jump relabels at once.
  After any other change of level, newly wetted cells hold no waves until the next set of labels.
- **The source is the force the water put on the body.** The game posts it after its own force step, so a wake cannot
  disagree with the boat.

An impulse has a stable ID and acts once, at its named tick. Sources over the limits are refused and counted.

### Whitewater

Foam is four stocks in a camera-following field: submerged air, fresh foam, aged foam and slick (`foam.rs`,
`foam/step.wgsl`). There are two levels of up to 256² cells, at 0.25 m and 2 m.

**Foam is born where something loses power, and only there:** breaking and depth-limited waves, hull drag, propellers,
falls, impacts and a river's own losses. Then it ages and travels. Foam drawn from the shape of the wave on display lost,
because it blinks with the crest and leaves nothing behind.

- A river's loss is a power per square metre. It feeds foam at `CHART_LOSS_BIRTH_RATE`.
- Beyond the coarse level, an estimate continues from what the field last held, so there is no edge.
- **A tick with no hull posted gives no hull foam.** The game posts its contacts every tick.

**Spray** is parcels the foam step emits and the vertex shader flies, with nothing read back: gale crests (only above 8 m/s
of wind), bow sheets, impact crowns and shore spray (`foam/contact_spray.wgsl`, `crest_spray.wgsl`). Water draws them itself
and does not use the particle system.

- A bow sheet's launch adds hull speed and wave rise as signed squares. Adding the speeds threw absurdly high sheets when a
  crest met the stem.
- Keep posting the propeller and the measured `Waterline` while the hub is briefly dry. The bow is usually still in the
  water, and clearing its samples for one tick makes the whole sheet blink.

**A fall** follows the path the river file stores from each piece of the lip (`thrum-water-model/src/fall.rs`). Thickness is
discharge over speed. The sheet breaks into strands as it thins to about 9 mm. It lands on the pool's current level, so a
rising pool shortens it. Only the unsteady part of a plunge's push makes waves, because a steady fall on a still pool rings
nothing.

### Optics

One equation covers water of any depth. Its settings are coefficients per metre (`Optics` in `optics.rs`), not colours.

- **The air, the water and the exposure are each applied once.** The gather takes the air back out of the stored colour
  before water uses it (`optics/gather.wgsl`).
- **Reflections are layers with weights, never switches.** Bodies, scene trace, mirror view and sky fade into each other at
  their limits (`optics/surface_paths.wgsl`). Special cases there have each made a new seam.
- **Where scenery shows through, water thickness comes from the drawn depth**, not the map's bed, so a hull or rock is as
  wet as it looks.
- **The gather may be half size, but its distances may not.** Colour comes from the furthest of the four pixels, and all
  four distances are kept. Taking one sample made a crawling dotted rim round rocks.
- **The gather runs only over screen cells that need it**: shallow water, bodies, scene reflections and the lens.

### Mirror views: scenery the camera cannot see

A lake reflects hills that are off the screen. Up to two extra views draw the scenery mirrored in the water plane, at up to
half size (`optics/mirror.rs`). The ripple's tilt bends the lookup and roughness widens it. The screen trace alone loses
reflections at the screen's edge. A cube probe at the camera puts nearby banks in the wrong place.

- Planes go to the water that covers most of the screen and is not hidden (`optics/mirror/bands.rs`).
- A sheet up to 1 m from a plane can share it, and the share fades with distance.
- The camera and the water set a plane's height. A delayed read of the scene must not, or the reflection swims.

### Under water

Each pixel asks whether its own point on the lens is in water, against a cut of the displaced sheet built round the near
plane (`underwater/cut_gpu.rs`). The waterline across the lens is then the surface itself. Tinting the whole screen when the
camera's centre is under lost. So did a simpler height function for the lens, which left a wedge where the two differed.
**Never give the lens its own idea of the surface.**

**Skipping the pass has to be proved.** `underwater.rs` works out a ceiling for all the water that could reach the near
plane, and skips only if the lens is above it. A doubtful case then costs time and never a hole. A new source of height
needs a term in that bound. The wake has none, so a live wake near the lens always runs the pass.

Automatic exposure reads light at the lens through `meter_light_factor` (`thrum-water-model/src/meter.rs`), which spreads
the crossing over 10 cm so exposure does not jump.

### Light under water: caustics, shafts and the meter

Refracted Sun rays are carried down from the real surface onto 13 depths and add up where they meet (`caustics.rs`), so
bright lines and dark gaps share the same light. A looping texture ignores the waves above. A single plane cannot sharpen
and blur with depth. Searching back from the bed misses folded light.

- **Scene materials read this field through the Sun-path provider**, so the bed and a hull share one net. It also moves the
  shadow lookup to where the ray left the water.
- **At night the field sleeps with a gain of one, but receivers stay submerged.** Switching them to a path through air made
  the bed flash.
- **Shafts march the difference from even light and keep its sign.** The even part is already in the water's colour, so
  clamping at zero would add light that is not there.

## Rules and numbers

### Capabilities, recipes, limits and knobs

A capability is chosen in `Profile` at preparation. `configure` in `lib.rs` refuses a set that cannot work: an underwater
view needs see-through optics, mirrors need scene reflection, and caustics need waves. Shafts are not refused. Without
caustics or the Sun-path provider they are silently left out (`prepare.rs`).

**Physical settings are never quality settings.** The map, waves, interaction, surf and what a query returns are the same at
every quality level.

- 16 bodies in a map (`map_gpu.rs`), 16 hulls and 16 impacts for foam (`foam/gpu.rs`), 16 opaque bodies in the optics.
- 192 long wave components of at least 20 m, and three shorter 256² bands, repeating every 1,024 seconds
  (`thrum-sea-model`).
- A query names a tick from 3 before to 2 after the one it is posted on (`query.rs`).
- Interaction defaults to 16 bodies, 32 impulses and 16 solves a level. The most is 64, 64 and 16.
- A river solve must reach level changes under 10⁻⁵ m/s and discharge balanced to 0.2 per cent, or it writes nothing
  (`thrum-river-model/src/declare.rs`). Raise `SOLVER_VERSION` in `store.rs` with any change that can move its output, or
  old river files pass as current.

### Quality settings and presets

`quality.rs` holds seven settings and four presets: Low, Medium, High (the default) and Ultra. An expensive look becomes a
level instead of being deleted. The governor starts at the preset's value and never goes above it.

- Ultra differs from High only in shaft steps, 32 against 16.
- No preset draws caustics less than every frame, because a net that updates every other frame twinkles.
- No preset's foam field is under 192 cells. At 128 it ended 16 m from the camera and showed as a slab.
- **The governor takes only what a player does not see go.** Each module's `quality()` lists its steps and `shape` caps
  them. The net of light gets coarser cells and a smaller window, and never fewer pictures or depths. How far a shore is
  reflected and how far down the water is clear are not governed, because both change while somebody looks at them. The
  mirror views go with the scene's other reflections, last of all (`GivesWay` in `thrum-render/src/governor.rs`).

### Checks

`thrum-water/tests/` compares GPU results with the CPU model, one file for each area. When they disagree, find out which is
wrong before changing a tolerance. Whole-scene checks are in `examples/water/tests/`. `scripts/water_cost.py` records paired
frame costs. Its timings are warnings, not pass marks. `scripts/check_water_browser.mjs` reads the last 32 bytes of the foam
`Settings`, so `window` and `hold` stay last in `foam/gpu.rs`.

## Tried and failed

- **Finer caustic grids.** Grids two and four times finer did not join the net on a hull, a sunk float or the deeper beds.
- **More shaft steps at a quarter size.** 64 steps showed separate beams in still frames and lost them in motion.
- **Changing foam width to fix beach surf.** Each change moved the wave's abrupt end or thinned the wave.
- **Hiding a dark band at a river's mouth** by moving the reflected ray's start, which left the band, or by fading on wave
  height, which erased the bank's reflection.
- **Hiding unused spray vertices at a blank point.** It stretched triangles across the lens. Let the hardware clip them.
- **A swash sill at the higher of two cell centres.** It stopped thin backwash from draining.

## Known limits

- One body covers each place, so there is no water above other water, such as a flooded cave under a lake.
- Interaction windows follow one body. A second boat outside them makes no wake. Waves shorter than 12 m live only in the
  near window, about 30 m each way. Land too thin for the cells leaks a little.
- The solved run-up is for one steady swell on a fixed beach.
- `with_live_waves` refuses surf, hollows, flow bands, rain and interaction waves.
- The mapped surface reflects opaque scenery and sky, not other water. There is no ray-traced reflection.
- Seen from below, the surface shows only scenery the camera's own view holds.
- Only the Sun makes caustics and shafts.
- Gravity is 9.80665 in the sea model and 9.81 in the interaction and river code. Water density is 1,025 kg/m³ for
  interaction waves and 1,000 for falls and rivers. An exact comparison across them has to allow for that.
