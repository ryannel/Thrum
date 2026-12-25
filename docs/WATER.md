# Put water in a 3D scene

Making your own game? Start with [Make a game with Thrum](sdk/README.md).

Water uses a world-space map and one frame contribution. Your game owns the bed, body declarations,
forcing and tick records. The engine draws the water and answers the body's queries. Camera position,
recipe and quality tier do not change who owns a column of water or what a body query returns.

This guide uses the engine crates directly, as the [water scene](../examples/water/README.md)
does. A game pours a lake with one line of the SDK.

## Prepare a map and a scene contribution

1. Build a `thrum_water_model::Bed` from height samples or triangles. Use world x/z in metres and
   y-up elevations. Prepare a `Map` over it with `Body` declarations. A sea has a level, a basin a
   seed and a level, a chart its footprint and grids of level, current and loss, and a hollows
   body its own bed, labels and levels. A chart's source and mouth join earlier bodies. Its
   transition rows mix level, current and wave gains into those bodies. Preparation refuses a
   basin that spills or a chart that escapes its banks. `Map::sample` gives the owning body, mixed
   row, bed and still depth independently of the camera.
2. Declare any `Stage` ranges when you prepare the map. Apply `Map::set_stage` at a committed tick,
   before posting the queries that use the new stage. Do not edit the live bed or draw separate
   sheets at a join. Use `Map::enable_surf` with a `SurfProfile` for breakers on supported still
   shores. Its shore transform turns, shortens and raises the long waves from the bed and stage.
   Use `BreakerSection::first()` for the supplied section, or validate an authored section with
   `BreakerSection::new`. Draw and query use the same supported sheet.
3. Build the `thrum_sea_model::Spectrum` from the scene's forcing. Make a `thrum_water::Profile`
   for the capabilities the scene needs. `Water::new` is the single-body path, `Water::mapped` is
   the mapped path, and `with_live_waves` accepts a live forcing publication for controlled
   wind changes. The example's [channel builder](../examples/water/src/channel.rs) assembles
   a sea, lake and outlet and prepares them as one contribution.
4. Where needed, enable foam with `Water::enable_foam` and lend a cooked pattern with
   `Water::lend_foam_pattern`. Keep the returned input, mailboxes and report before moving
   `Water` into the frame host. With the sky kit, attach it with `SkyGame::with_contribution`.
   Forward `Water::sun_path_provider()` through `SkyGame::with_sun_path` if caustics are enabled.

Open water always draws a surface. A profile can omit waves, or opt into the body query,
interaction waves, foam, mapped surf and optics. The profile is resolved during preparation,
not changed as a tier adjustment. Missing capabilities do not allocate their work. Water checks
transform length, workgroup memory, storage and sampled-texture limits against the prepared
device. Follow a preparation error naming the refused capability rather than assuming that a
feature available on one recipe is available on every device.

## Choose how much water to draw

A **quality setting** is one named choice for one costly part of how water is presented, with
ordered levels from least to most. A **quality preset** sets all seven settings at once. Both sit
beside the profile and apart from it: the profile says which capabilities a scene has, the
quality says how much of each a machine draws.

| Setting (`quality::Setting`) | What its levels govern | What the lowest level gives up |
|---|---|---|
| Surface detail | Mesh density, the long-wave cache's reach, the cadence of display-only cascades | A coarser outer mesh and a shorter cache; a float still sits on the surface that is drawn |
| Reflections | The screen's trace and the mirror views: none, one or two, and their extent | Mirror views; the sky and the screen's trace remain |
| See-through water | The gather's resolution and the sight depth | A half-resolution gather and less sight depth; the bed still shows in the shallows |
| Caustics | The caustic window, its rungs and its cadence | Off: no caustic pass or resource, and no Sun-path factor |
| Shafts | March steps and resolution | Off |
| Foam | Level size and cadence of the foam stocks | The fine level reaches 24 m and moves every second step; births, transport and ageing are unchanged |
| Thrown water | Crest spray | Off: no spray is emitted or drawn |

| Preset (`quality::Preset`) | What it is |
|---|---|
| Low | Every setting at its lowest level: the least water that still reads as the same water |
| Medium | Every setting one level up: reduced reflections, see-through, caustics, shafts and foam |
| High | The default. The water as it was accepted before presets existed |
| Ultra | Every setting at its highest level. Today that is High with full-quality shafts |

**No preset changes what a query returns.** The map, waves, interaction waves, surf, the bands
admitted to the body query and every answer are the same at Low as at Ultra, on every device, so
a float rides the same sea whatever the player chooses.

Name one when you build the water, or ask for another while it runs:

```text
use thrum_water::quality::{Preset, Selection, Setting};

let water = Water::mapped(map, spectrum, profile)?.with_quality(Preset::Medium);
// Or a level for each setting, over High:
let custom = Selection::from(Preset::High).with(Setting::Shafts, 0);
let control = water.quality_control(); // keep before moving the water into the host

// Later, from the game's controls; the host re-prepares the water before its next frame:
control.request(Preset::Low);
```

With none named the water is High. A level that is off declares no pass and no resource, and a
capability the profile leaves out stays out at every preset. A level the device cannot run
resolves to the highest it can; `Water::quality()` and `WaterReport::quality` name what was asked,
what runs and why each lowered setting runs lower. With the quality governor on, each knob starts
at the preset's value and is only ever lowered from it. A change while running re-prepares
presentation once the frames already submitted complete and resets reconstruction history. The previous
picture holds during preparation. First-use shader compilation can take several seconds, especially
when adding mirror views or changing the scene lighting layout. Interaction waves, the query's mailbox and ring, and the
foam stocks are kept, the stocks re-sampled where the foam level size changes, so a wake and its
foam trail already laid stay and no float moves. Register
`sun_path_provider()` whenever the profile enables caustics, even at Low. With caustics off,
registration costs no field, mapping buffer, sampler or shader binding. The host binds the full field when a later
choice enables caustics and releases it when they turn off.
`Selection::parse` reads a preset name or `setting=level` pairs, as the water scene's
`THRUM_WATER_QUALITY` launch value and `quality=` page parameter do.

## Lighting, mirrors and depth

- `Profile::optics` sets the water and enables see-through and bounded scene and body reflection.
  For scenery beyond the main camera, opt into `scene_mirror`. Water asks for secondary views
  at its eligible still levels, using the opaque scene with the same lighting and a plane clip.
  Their reflection is not another pass through water, fog or earlier view history.
- Set `underwater` with optics for the lens test, underside and transport through water. The
  lens uses the displaced sheet and changes only the pixels that switch medium, including a
  waterline that splits the camera view.
- Set `caustics` for the Sun's net on underwater receivers. The caustic provider supplies the
  Sun-path factor and the surface exit point for Sun visibility. Apply the factor once to direct
  sunlight. With caustics and the underwater view, opt into `shafts` for scattered direct light.
  If your camera meter enters water, use `thrum_water_model::meter_light_factor` to build its
  incident-light multiplier. Leave it at one in air. The [dive builder](../examples/water/src/island/dive.rs)
  shows the lens, light and camera integration together.
- Water uses the scene's **reverse-Z** convention. The displaced, depth-tested surface writes
  its actual sheet depth where it owns the visible fragment. Opaque geometry in front keeps its
  closer depth, and a dry or clipped column writes no water depth. Water reads the gathered
  opaque depth for its own optics. A later scene effect uses the **post-water scene depth**
  and stops at the closer opaque or water surface along the ray. It must not integrate through
  the sheet to the old opaque depth. The lens composite does not replace the sheet-depth rule.

## Send records and receive answers each tick

Post queries with the committed `SourceTick`. A `BodyQuery` has a stable body ID, an incarnation
and ordered `QueryPoint`s in world x/z. Each point names its radius and use tick. Post the complete
tick page with `QueryMailbox::post` after releasing the map lock. Drain at the start of the use
tick with the endpoint and fixed tick duration. Match the body ID and incarnation before using
the ordered answers. A result includes the surface, bed, source times and supported layers.
Do not block the render owner or treat an answer older than `QueryLimits::max_age` as fresh.
When an answer is unavailable, the caller owns the fallback and body motion. A live forcing
scene can count and evaluate a committed long-wave fallback with `QueryMailbox::live_fallback`.
A query point limit bounds the work independently of the number of hulls.

To generate wakes, post `interaction::BodyPressure` records to the interaction mailbox at the
committed tick, optionally naming the body the windows follow. For point disturbances, post
`Impulse` records with position, vertical impulse, radius, tick and stable ID. A duplicate
impulse ID is ignored and a retired tick ignores late posts. Limits bound body records, impulses
and regional solves. A separate `foam::Hull` input gives the foam step the hull's pose and
contact motion to seed transported foam. The
[floating scene](../examples/water/src/floating/scene.rs) uses all three inputs with the
game's own body integration.

## Inspect without changing the model

Read `Water::report()` for submitted resource bytes, vertex counts, sampled textures, selected
mirrors, active wave layers, history validity and interaction and foam work. Use mailbox stats
to count refusal, lateness, unavailable uses and blocking reads. For build-time bounds and
individual refusal behavior, read the public `Profile`, `QueryLimits` and interaction `Limits`
type documentation. Run `cargo doc -p thrum-water --no-deps` from the engine checkout to
open the API reference locally.

The host lists prepared controls and their invalidations through `FrameHost::quality_knobs`.
A staged control commits at the next frame boundary. The governor can reduce cache reach or
cadence, foam extent or cadence, reflection and gather work, mirror count and extent, and
caustic and shaft budgets. It can also reduce the outer sea mesh density, increase the
rendered waterfall's tessellation spacing and lower rain or flow display cadence when
those capabilities are prepared. A change to outer mesh density invalidates the first
water motion submission at the new density. Opaque scene history keeps its predecessor.
A cascade is eligible for display-only cadence only when its longest wavelength is
strictly below the prepared force cutoff. These steps preserve the body's admitted wave
field and queries.

For **CLOUDS**, lend cloud transmittance through the scene's direct-Sun light path and composite
later volumes against post-water depth. Rain comes through the shared rain record rather than a
per-water rain force. For **PUDDLES**, supply the hollows body and wet-ground provider.
The [runnable water examples](../examples/water/README.md) demonstrate these handoffs and
the streams' and hollows' preparation rules.

## Add a river or stream

A river is solved once ahead of time on the CPU with `thrum-river-model` (no graphics device
required), stored as a keyed `.river` file, and loaded into `thrum-water-model::Map` as charts
and a `River` record. **A browser page never solves**: `thrum-river-model` is a native-only
build or preparation dependency, and a WebAssembly page only decodes packaged `.river` bytes
through `thrum_water_model::RiverFile::read`.

1. **Declare the river** with `thrum_river_model::Declaration { name, springs, sources, receivers, manning }`:
   - **Rectangle (`Grid`)**: slice the `Map`'s bed onto the solve's rectangle with
     `Grid::new(origin, spacing, size, heights)` on the same lattice as `thrum_water_model::Bed`.
   - **Springs (`Spring`) and source bodies (`Source`)**: populate `declaration.springs` with
     `Spring { name, point, discharge, radius }` for spring-fed streams, or `declaration.sources`
     with `Source { name, seed, extent, level, range }` for a river fed by a lake or upper body.
   - **Bodies water may reach (`Receiver`)**: populate `declaration.receivers` with
     `Receiver { name, seed, extent, level }` for every sea, basin or downstream chart the river
     can enter, where `level` is the receiver's level at the low end of its stage range.
   - **Roughness (`Manning`)**: set Manning's `n` (`Manning::Uniform(n)` or `Manning::Grid(values)`)
     and a solver `Profile` (stopping tolerances, step budget, brink thresholds and `sample_spacing`).
   - **Flow samples**: for a spring-fed stream, pass `springs: &[Vec<f64>]` with one discharge list
     per sample in ascending order; for a source-body river, pass `&[]` so `solve_samples` solves
     across `source.range` at `profile.sample_spacing` (default `0.3 m`, via `sample_levels`).
2. **Solve and store (native only)**:
   - Compute the content key from the grid, declaration, profile, spring samples and
     `SOLVER_VERSION` with `thrum_river_model::key_for_samples(&grid, &declaration, &profile, &springs)`.
   - If `<key>.river` already exists on disk, load it with `thrum_water_model::RiverFile::read(&bytes, &key)`.
     Otherwise run `let samples = thrum_river_model::solve_samples(&grid, &declaration, &profile, &springs)?;`
     (which returns `thrum_river_model::Samples`), build the file with `let file = samples.file(key)?;`,
     serialize with `thrum_river_model::write(&file)`, and save `<key>.river` so later runs and
     browser packages reuse it without solving.
3. **Attach the solved river to the `Map`**:
   - Convert each reach in `RiverFile::reaches` to a `Chart` via
     `reach.chart(&bed, |name| body_index_by_name(name))` (passing a resolver from body name to
     its index in `bodies`) and append a `Body { kind: BodyKind::Chart(chart), .. }` to the map's
     body list before calling `Map::prepare(bed, bodies, map_profile)`.
   - Build the `River` record with `file.river(&bed, name, &reach_body_ids, gauge)` and attach it
     with `map.add_river(river)`. Use `Gauge::Stage(Stage { min, max, value })` over
     `file.gauge_range()` for a spring-fed stream, or `Gauge::Body(source_body_id)` for a river
     fed by a lake or upper chart.
4. **Name the flow bands in the map's profile**:
   - Call `map.set_flow_bands(Some(FlowBands::new(FlowBandsProfile::default())?))` before
     constructing `Water::mapped`. This enables the two current-carried flow wave layers on the
     surface, body queries and caustics without affecting non-river bodies.
   - Enable `Water::enable_foam` so the solve's chart loss feeds whitewater, and set
     `Profile::caustics = true` when riffle caustics are desired.
   - At runtime, toggle flow bands or rivers without rebuilding pipelines via
     `map.set_flow_bands_enabled(bool)` and `map.set_rivers_enabled(bool)`.
5. **Set stage and flow at runtime**:
   - For a spring-fed stream, call `map.set_gauge(river_id, value)` inside `file.gauge_range()`.
   - For a source-body river, move the source body with `map.set_stage(body_id, level)`; every
     reach of that river follows the source body's level automatically.
   - Neither call rebuilds GPU pipelines or resets active wakes or foam.

### Use a river you surveyed

A river needs no solver when you already know its bed, levels and currents. The
[surveyed river example](../examples/water/examples/surveyed_river.rs) puts such arrays on the
map and prints what the engine did with them, on a Mac with no window:

```text
cargo run --release -p water-scene --example surveyed_river
cargo run --release -p water-scene --example surveyed_river -- --unregistered
```

Replace its `survey` function with your own data. Every array holds one entry per bed sample, with
x changing fastest.

| Array | Unit | Where it is dry |
|---|---|---|
| Bed elevation | metres, world y | the ground |
| Water level | metres, world y | below the bed |
| Current | metres a second along world x and z | zero |
| Flow-band gains | multiples of each band's own height | zero |
| Loss | watts a square metre, which feeds foam | zero |

1. Prepare the `Map` with a `Chart` that covers the wet samples and a dry ring around them.
2. Call `Map::set_flow_bands`, then `Map::add_river` with a `River` whose first `FlowSample` holds
   the same levels and currents as the chart. Use one gauge at `0.0` and a fixed `Gauge::Stage`.
   A sample that differs from the chart is refused and the map stays as it was.
3. Take the gains from `thrum_water_model::Chop::gains`, which reads depth, speed and
   Manning's roughness, or supply your own.
4. Call `Map::set_forcing`, then `Water::mapped`.

**If the water has a current but no ripples**, ask the report about a wet point:

```text
let probe = report.surveyed_flow(&map, body, [x, z], wind_variances);
if let Some(fix) = probe.and_then(|p| p.support.correction()) { println!("{fix}"); }
```

The second command above leaves out `Map::add_river`, so both of its probes name that call.
A `Chart` with no river is allowed, which is why this is a report and not an error.
`SurveyedFlow` keeps these facts apart:

- `registration` is this chart's own river. Another reach's river never counts for it.
- `support` says what stops chop at this point: a dry bed, a missing river, a switch, missing bands,
  zero gains or water too shallow for the waves. `BandSupport::correction` gives the call to make.
- `input_gains` are what the survey asked for, and `gains` are what is left after the depth limit.
- `seconds` and `elapsed` are the water clock. An `elapsed` of zero means the clock is held.
- `evaluated` says whether the last view computed the flow bands. With a slower cadence some views
  reuse them, so `false` on its own is not a fault.

The read costs nothing until you ask, and it never waits for the GPU.

### What is refused and why

- **`RiverError::Invalid`**: non-finite origin/heights, non-positive spacing, grid smaller than
  `3 × 3`, or out-of-range declaration/profile fields.
- **`RiverError::ReachesEdge`**: wet water reaches the edge of the solve's rectangle — widen the
  rectangle or add a declared receiver where the water leaves.
- **`RiverError::NoWayDown`**: a source has no downhill path to any declared receiver body.
- **`RiverError::BelowSill`**: a source body's stage range dips at or below its outlet sill
  (the refusal names the body, sill height, place and lowest stage).
- **`RiverError::NotConverged`**: the solve did not meet its level-rate and discharge-imbalance
  tolerances within the profile's step budget; nothing is written.
- **`RiverError::EndNotStraight`**: a mouth or source join does not lie along a single grid row
  or column.
- **File and map refusals**: `RiverFile::read` refuses a file whose stored key does not match
  the expected key (any change to bed, declaration, `n`, samples or `SOLVER_VERSION` invalidates
  the key). `Map::add_river` refuses mismatched gauges, out-of-range gauge values, or a river
  that violates bank containment, leaving the `Map` unchanged on error.

See [`examples/water/src/river.rs`](../examples/water/src/river.rs) and
[`examples/water/river.params.json`](../examples/water/river.params.json) for a complete
spring-fed stream and lake-outlet river wired into `Water::mapped` on both Mac and Chrome.
