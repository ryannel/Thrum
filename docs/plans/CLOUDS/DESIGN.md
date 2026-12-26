# Clouds: the weather, from the cloud tops to the mist on the ground

CLOUDS gives a game a sky that drifts, grows, thins and storms, the shade and light that sky puts on the world, and mist
and fog that lie on the ground. A game sets coverage, cloud type and wind, and may place clouds of its own. It can ask
the same weather, with no graphics device, how thick the cloud is at a point or whether one point can see another.

General terms are in [the glossary](../GLOSSARY.md). [The port decision](../../design/decisions/SEA-AND-CLOUD-PORT.md)
says what came from Broadsides, and [the provenance record](../../provenance/CLOUDS.md) what was copied. Code paths
below are inside `crates/`. `model/` stands for `thrum-cloud-model/` and `clouds/` for `thrum-clouds/`. Paths such as
`layer/` and `weather_volume/` are inside `clouds/src/`.

## The shape

**`thrum-cloud-model` is the weather.** It is CPU `f64` code with no renderer. `Field` holds the seed, the pattern
settings and the game's table of cloud types. `State` holds everything that changes: tick, weather time, travel, the
ramping `Parameters`, directed shapes, ground and stirred air. `Field::query` returns a column and `Field::density` a
density in m⁻¹. `Weather` adds the ground and answers sight lines. `Front` is a separate source for storms and layered
decks.

**`thrum-clouds` draws it.** `Shade` is one scene contribution. Alone it gives cloud shade. `with_sky` adds the visible
layer and its light on the world, `with_shapes` placed volumes, `with_ground` mist and fog, and `into_front` swaps the
whole sky for a `Front`.

**`thrum-render` applies it.** The atmosphere owns the Sun, the sky, the haze and the near view volume, and applies
cloud shade to every receiver. Clouds never darken a surface themselves.

### A tick

The game calls `State::step` with exactly the next tick, then publishes the `State` through `WeatherPublisher`. A step
ramps the parameters, adds `wind × dt × time scale` to travel, and commits all of it or none (`model/src/state.rs`).

### A frame

1. `Shade` takes the published state. If it is missing, or its tick is not the frame's, cloud shade is switched off for
   that frame and the frame is counted as dropped (`clouds/src/shade.rs`).
2. The **weather map** and the **weather volume** refresh the part that is due. The map holds columns in four windows
   around the camera. The volume holds heaped clouds in 3D.
3. The **Sun path** refreshes: optical depth toward the Sun in three windows, then the ground field that receivers read.
4. With ground, the **ground band** (the Sun through the mist) and the near medium's coefficients are written.
5. The **sky overlay**, a small cube of cloud light and transmittance, refreshes a slice. Reflections, ambient light and
   exposure read it through the atmosphere. Water reads it through `environment_products_with_cloud`.
6. After opaque drawing the layer is **traced, resolved and composed**. It writes colour, motion and a reactive value,
   and no depth.

### Who owns each kind of state

| State | Owner |
|---|---|
| Coverage, type, wind, travel, weather time, directed shapes, fog amounts, wakes | `State`, written on the tick by the game |
| Cloud types, patterns, fog rows, the ground surface and shape footprints | the game, as plain data |
| Weather map, volume, Sun path, local light cache, cloud history | `Shade`; all can be rebuilt from `State` |
| The Sun, sky, haze and view volume, and the one use of cloud shade | `thrum-render`'s atmosphere |
| Resolution and cadence | `clouds/src/shade/quality.rs`; no knob changes the CPU field |

`examples/v1-game/src/clouds.rs` and `examples/water/src/clouds.rs` are complete set-ups. `thrum-rain-model` reads rain
from the committed `FrontFrame`, and a sample from another tick is an error, not dry air.

## Decisions that bind

### One density, and the weather decides it

Every reader takes extinction in m⁻¹ from one field: the view, the Sun path, the overlay, the near medium and the game's
query. The CPU field is the authority and the GPU copies it, so Chrome and the Mac show the same sky and a headless game
agrees with both. Broadsides had two paths. Cells, a deck, placed shapes and fog are *sources* of one field, not kinds
of sky.

Extinction comes from water: `3 × liquid water / (2 × 1000 × droplet radius)`. A type gives water and droplet size, not
opacity, so its shade, brightness and phase agree.

### Everything lives in the air frame

Every cloud pattern is a function of *world point − travel* and of weather time, so drift is exact
(`model/tests/drift.rs`) and nothing slides through a mask. Travel is wind **integrated per tick**, never wind ×
absolute time, which would throw the sky across the map when the wind changes. The lattice pitch and life period never
change with coverage or type, or every cloud would jump. Fog banks may drift, but the shore mask, the ground's height
and the datum are world factors and stay put (`model/tests/ground_place.rs`).

### Coverage is not the share of the sky that is cloud

What a coverage covers depends on the type. A deck is empty below 0.55 and closed at 0.9, banks at the SDK's `cloudy` show
from 0.65 and cover six tenths at most, and heaps cover a fifth at 1. A game asks for a share, so the SDK keeps the share
and works out the coverage when it draws (`thrum/src/weather/cover.rs`). Banks that are to cover more than they can take a
type nearer to a deck. The tables were measured on the CPU field over the sky above 3°, and a test measures them again
(`hosted/outdoors/clouds/tests.rs`), so change them with the field.

### Time: drift at the display's time, evolution on the tick

Drift is evaluated at the display's phase and evolution at the committed tick. At 60× time-lapse in a 40 m/s wind, drift
taken at the tick stands still for one 120 Hz frame and jumps about 37 pixels the next. `State::display_travel`
interpolates within a tick and predicts beyond it with the step's own arithmetic, for at most 50 ms. A cut shows the
committed travel.

**`ForestDay` holds the weather and the hour as one record** (`model/src/forest.rs`). The world steps it once a tick with that
tick's edits, and the sky, the mist, the rain and the animals of the proving ground read the result. A second copy behind a
menu or an effect would drift from it. Its fast days speed up the Sun and the clouds' growth, but clouds still travel in
*world* seconds, so the sky does not blow away and plants and water feel the same wind. A jump of the hour raises
`cut_epoch`, which tells a reader to drop its history. A held hour stops the Sun and nothing else.

### Two forms of heaped cloud

A heaped cell is born, grows and thins on its own clock. Births are jittered over the whole period, because aligned
births make the sky pulse (`model/tests/births.rs`). `HeapedForm` chooses what fills a cell. One field uses one form.
Set the same one on the game's `Field` and on `Shade` (`with_heaped_form`). `Shade::agreeing_with(&field)` refuses a
shade whose seed, model, types or form is another, so call it wherever the rules ask a field about the same clouds:

- **`Plumes`** fill every sky a player sees: the SDK's, the V1 valley's and the water scene's. They are eight baked 33³
  profiles of one connected body each (`model/src/field/plume.rs`, baked by `model/tools/bake_plumes.py`). A profile is
  the depth under a hull, and three sizes of rounded billow raise the threshold that it must beat
  (`model/src/field/billow.rs`), so tops bulge and the core stays solid. All condense at one height, which makes the
  base flat, and their billows roll upward. A plume's life changes its density in place. Its half-width is at most
  1.12 pitches, and the neighbour search relies on it. Banks are the same plumes, wider and lower.
- **`Puffs`**, still the default of a bare `Shade` and of the storm front: 10 to 16 thermals, each a leaning stack of spheres, sharing a condensation base
  (`model/src/field/puff.rs`). A thermal's first sphere is at most twice the fade length. Larger ones read as a dome,
  whatever erodes them.

**A thunderhead is one more source.** A rule calls it up, and it lies in the state's parameters (`Tower`,
`model/src/field/tower.rs`): twelve tiers of plume that grow in turn, under an anvil that the wind draws out. Its height
is kept to seven tenths of the band that heaps may fill, because the band sets how large the weather volume is, and the
volume must fit the 128 MiB that a WebGPU device promises one storage binding.

In a closed deck the deck is its base. Its tiers stand from the upper part of the deck, so none hangs out below, and
what is seen from the ground is its shade (`TowerShade`): its anvil takes light from the top of the deck, which leaves a
third of it under the middle and half of it 6 km away. One function gives that share to the deck that is drawn, to
the light on the ground and to the haze between (`cloud_under_tower` in `layer/shared_light.wgsl`), so they stay in step.
The camera meters the light where it stands and would open for the shade until the deck beyond was white, so the SDK keeps
the picture darker by two fifths of the stops lost (`darker` in `hosted/outdoors/clouds.rs`). Before, the ground alone
went dark, and the sky over it turned white with a peach band at the horizon.

**One sky.** `OpenSky` (`clouds/src/open_sky.rs`) is what the SDK, the valley and the water scene build their field and their
`Shade` from, so an improvement there reaches all three. It holds 184 MB of graphics memory at 960 × 540, 120 of them
the cache of local light. High ice is one thin sheet at 7,800 m (`layer/ice.wgsl`), met once by a ray and shaded by
nothing.

Heaped cloud and deck are joined with `max`, never added. Strength multiplies the profile *before* erosion, so a dying
cloud frays from its edge instead of going grey. A clear column still carries the condensation height and type, with its
top equal to its base. Zero heights would make the filter hang cloud below the base between a clear and a cloudy column
(`model/tests/field.rs`).

**Erosion subtracts at the edge.** Noise raises a threshold that thin profile must beat, and the core stays solid.
Multiplying density by noise makes smoke. The CPU and GPU share one 32-bit hash, and the CPU also reproduces the
texture's 8-bit rounding, without which the two disagree at an edge (`model/src/noise.rs`).

### The volume holds profiles; the reader makes density

The volume stores uneroded profile in 8-bit voxels at two key times (`weather_volume/read.wgsl`). The order matters:
filter the profile, turn it into density **for each key**, then blend the two densities. Blending profiles first and
shaping them after makes cloud that neither key has.

With plumes the whole volume shares one published pair of keys and fills a third in the background. The third is
published only when complete, so no reader meets two weathers at a face (`weather_volume/keys.rs`). Picture and shade
therefore show the shape as it was one presentation delay ago, 30 ticks by default. With puffs, each part of the volume
has its own keys and an apron read with the same keys (`weather_volume/part_keys.rs`).

A puff cell's spheres follow from the cell and the field alone; the weather's clock moves only its age, strength and
lift. So the map and the volume keep the spheres of the cells they show (`weather_volume/cell_shapes.rs`), and work out
those of a cell that enters.

Beyond the fine levels, puffs fall back to the map's column form. Plumes read **sparse coarse levels** out to the
horizon if the profile lists any, as the valley's does; otherwise, as in the forest mist, each sample walks the
formations near it. A brick has 8 intervals and repeats its shared face, so a filtered read never leaves it. A page
entry is empty (exactly clear air), a slot, or missing. Missing falls through to the next coarser level, so slots go to
the coarsest level first (`weather_volume/sparse.rs`).

### The map holds the query's own column

A map texel is `Field::query` at the texel's centre and never an average, because an averaged column is a cloud that
exists nowhere (`clouds/src/weather.wgsl`). Rows refresh oldest first, by weather-time age. While coverage or type ramps
the allowed age shrinks, because stale strips of a deck show as straight edges (`ramp_row_age` in
`clouds/src/weather.rs`).

### One Sun path

`clouds/src/sun_path.rs` integrates density along the true Sun direction, in columns sheared to that direction, for
three windows of growing size. A stored value is depth toward the Sun from a height, with no slant correction to add.
Windows blend over their outer 15%. Below a minimum Sun elevation (2° in the proving ground) the path stops lowering, or
its columns would never leave the layer.

- **Beyond the far window** receivers use the window's mean *transmittance*, `−ln(mean exp(−τ))`. A mean of optical
  depths would make a half-clear sky nearly black.
- **A local segment replaces, never adds.** Where the trace takes finer samples toward the Sun it reads the cached path
  from the segment's *end*, so each metre is counted once.
- **A ground receiver reads one product.** The ground band already contains the cloud above it, and reading both counts
  that cloud twice.
- **A changed set of placed shapes ages the rows and does not refill them.** Refilling rebuilt all three windows
  whenever a cloud moved. A reset, a moved window, a jump of the Sun, a new asset lease or a capture does refill
  (`sun_path/schedule.rs`).
- **The ground's light goes evenly from step to step of a turning sky.** A game moves coverage and type in steps of
  1/512, because each one makes every row again. A closing gap took a fifteenth of a wall's light at each, four times a
  second. The ground field now keeps the light it let through and goes to each step in the time the last one took.

### Light: a beam and a solved diffuse field

A thick cloud is bright because droplets scatter without absorbing: what does not pass through comes back out. The
reference light is `Light::coefficients` in `model/src/medium.rs`:

- **The beam** keeps the Sun's direction. Its phase is the droplet's own (Jendersie and d'Eon 2023, 5 to 50 µm),
  averaged over the Sun's disc and tabulated with 1,025 entries spaced toward the forward peak (`model/src/optics.rs`).
- **The diffuse field** is a two-stream solution between the cloud's Sun side and its far side. It returns the energy
  the beam lost.
- **Ambient** is one value for the sky hemisphere and one for the ground, each dimmed by `1 / (1 + 0.75 (1 − g) τ)`. It
  comes from the *cloud-free* sky, so cloud light never feeds back into itself. It is worked out again for each fiftieth
  of a degree that the Sun moves, because at dusk half a degree takes a fifth of the light away and a deck flickered.

The lit plane that orients the diffuse field is one direction for the whole cloud, set by type. A segment is integrated
with the energy-conserving step in `layer/transport.wgsl`, with a series for tiny depths so thin edges hold.

**Plume skies use other lights.** Without ground, and with `light_samples` 0, an open sky uses `cloud_heap_light`
(`layer/trace_library.wgsl`) at every height of the Sun: the beam, plus exponentials tuned by eye, plus sky probes. It does
not conserve energy. With ground, the forest mist keeps the reference light and adjusts it
(`ground_plume_path` in `layer/trace.wgsl`). The shared shader also narrows the middle lobe, turns the lit plane less
and opens the back boundary at low Sun, and dims the sparse sky's ambient at high Sun (`layer/scattering.wgsl`,
`layer/source_light.wgsl`). None of that is in the CPU reference, so look at the picture after a change there.
They return about a third of the sunlight that a real cloud does, so with the Sun behind the viewer a heap is a middle
grey. `Shade::with_sunlight` raises it by day; the SDK's sky uses 250%.

**A deck lights the ground with the light it is drawn with.** `Shade::with_shared_light` (`layer/shared_light.wgsl`; the
SDK's sky and V1's `OpenSky` have it) gives a deck one light, and the trace and the sky overlay call the same function for it. It
is diffusion between two open faces with nothing lost: Sun on the top, sky above and ground below. So the light that
leaves the base is the light that reaches the ground, and a white card that lies under a deck is about as bright as the
deck. Before, each reader had its own light, and a card got a fifth of what the deck showed. What makes it hold:

- The view's march counts the depth it has passed, and not the column's own. The column leaves out what erosion cuts
  away, so a view saw through the lower billows into the bright middle.
- The sky above and the ground below are read at their true brightness, never at the brightness the sky is drawn with
  (`environment_clear_sky_light`). The ground gives back only the share of daylight that this sky lets through.
- The relief is thickness: billows make the deck thicker and thinner, so a deck has shape without a second light. A
  storm's varies most, and a bank in a broken deck is brighter at its rim.
- A low Sun shines under a broken deck and in at its gaps, so there its banks take part of a heap's light
  (`cloud_deck_share`). The same share gives the heaps of a closing sky the deck's light little by little. When they
  changed over a short stretch of the type, they stood before a white deck as dark rags and then turned grey in steps.
- The deck comes down to the horizon, and under a closed one the haze has the deck's colour. The clear sky once showed
  below the last clouds as a bright band.
- Past 10 km a broken deck closes, because one bank stands behind the gap in another (`cloud_far_banks`), and past 5 km
  at sunset. The coarse levels leave those gaps open, and a low Sun showed them as rows of bright dashes. The rays there are the longest of a
  picture, and they now end at the banks that close them.
- Land below the horizon is drawn in clear daylight, and the view gives it the share that this sky lets through.
- An open sky has no land, and its weather goes on below (`cloud_below`). A view just under the horizon marches where one
  at the horizon does, so nothing marks the line. Within twelve degrees that gives way to the air that hangs under the
  clouds: the chart's own under scattered heaps, and under banks and decks a grey of 0.54 of the light that comes
  through. The overlay has the same, so reflections and the light from below agree with the picture. Rejected: the deck
  mirrored all the way down, which reads as a lake.

### Local light is cached where it lies

A valley sample needs depth toward the Sun and the sky through the cloud close by. `layer/light_cache.rs` holds that at
nodes that share the volume's levels and pages. It stores depths and probe results, never the Sun's colour, the phase or
anything that depends on the view, so turning the camera costs nothing. A brick's light is read only once it is filled
for that brick. Until then a sample uses the next coarser level or the Sun path, **never** taps, because a frame that
falls back to taps is slow exactly when the camera moves fast. Taps remain as a diagnostic knob, and as the slow way of
a sky with no cache: `LightRecord::without` says why, either that the cache is larger than the device's storage binding
or that ground condensate has its binding, and the SDK tells a game's maker of the first. A deck's density is in no
level, so clear air in the coarse levels covers nothing of it: its light fades out with the fine levels, and past them
its sky access comes from the condensate above the sample.

The steady refresh takes 512 columns and bricks a frame, whatever the picture's size.
`Shade::with_local_light_refresh` takes fewer over a longer age, and then spreads what a turning sky refreshes for the
view over as many more frames.

### The trace

`layer/trace.wgsl` marches front to back below the render extent. The engine's one reconstructor finishes the picture.

- **Steps.** In sparse skies a step inside cloud is about `max(42 m, 0.0018 × distance)`, split in three on entry or
  where optical depth changes quickly, with at most 72 extra samples. `Shade::with_lengthening_steps(n)` lengthens a
  ray's step with the samples it has spent, doubled after `n`. A dispatch waits for its longest rays, those that pass
  many distant clouds, and they cost the same at 320×180 as at 1280×720. The SDK's sky uses 12.
  So tracing a quarter of the rays behind ground condensate took two thirds of the time. No sparse level says there where
  the air is clear, so one sample of a triple step asks (`cloud_leaves_clear`), and only cloud is stepped through. A step
  is 4 times as long where less than a tenth of the light is left, and up to 2.5 times in thin puffs
  (`cloud_step_share`). Plumes drew contour lines with that, and lost their edges where the search read them eroded.
  A puff's own way to the Sun answers for two samples, and all rays ask at the same steps, because rays run in groups
  that wait for each other: when each ray took its own turn, it saved nothing.
- **Programs.** Each pass has a program of its own with one call of the march, because a compiler copies the whole march
  out at each call. One program with every mode took a minute to compile. Constants that a sky never changes are fixed
  when the program is made (`layer/programs.rs`), and the diagnostic knobs that need the rest ask for the larger program.
- **Stop.** A ray ends at transmittance 0.001. Over the Sun's disc it goes on to 1e-8, because the disc shines through.
- **Air.** Haze is composed in parts of at most 0.25 air optical depth. One part a ray tints far mist wrongly.
- **Sparse refresh.** Stride 2 or 4 traces one texel a block and reprojects the rest along the cloud's motion.
- **Land.** `Stops` (`layer/prepare.rs`) is fixed by what the scene declares, never by the amount of fog, or clouds
  would change as mist forms. *With ground*, each render pixel keeps a stop at its own depth, because blending a near
  and a far stop cannot give the mist in front of a middle hill. The layer scale is then fixed at 100%. *Plumes without
  placed shapes* have the same stops. Both refresh sparsely: a pass before the trace gives each block that is not due its
  own stops again, and a stop that matches no surface within 4% has the block traced after all
  (`layer/land_history.wgsl`). That pass has bindings of its own, because the trace behind ground condensate uses every
  texture that WebGPU promises. *Any other sky* keeps one stop a texel. **Adding ground to a plume sky still changes the
  sky**: it loses the light cache and the valley light.

**Weather change under history** is judged over the whole refresh cycle, not against the last frame
(`layer/refresh.rs`). Small changes keep history, moderate ones bound it to fresh neighbours, and a jump traces
everything once. Tracing everything on any change cost a time-lapse a full trace each frame.

### Condensate that meets the ground: mist, fog and low cloud

Fog is cloud at the ground, so it is more of the same field. A `Fog` row gives water, droplet size, depth, softness and
three choices: how far it pools, whether its bank drifts, and whether it belongs to water or land
(`model/src/ground.rs`). Pooling fills toward a **datum**, a wide average of the surface, so hollows fill first and
ridges stand out. Radiative rows form on calm clear nights and burn off after sunrise.

With ground, a view ray is split by **distance**, not height. Up to 300 m the atmosphere's view volume integrates
condensate with the haze, and from 500 m the cloud trace does. Between them the two weights add to one. A grid aligned
to the view handles mist among props and water; the trace draws far mist more finely. Both use one density, one Sun path
and one light function. The light's view-boundary term is zero up to 500 m and full from 1,000 m, because only the trace
knows the depth it needs and a bank would brighten by up to 19% as it crossed. If the seam shows, find the input that
differs. Never put a gain on one side. To move the split, change `layer/scattering.wgsl`, and `NEAR_DISTANCE` in
`thrum-render/src/atmosphere/gpu/view_volume.rs`, which sizes the volume's near cells to the same 500 m.

The ground band (`clouds/src/ground/band.wgsl`) stores total Sun depth, terrain height, whether terrain blocks the Sun,
and the fog's own depth. Terrain visibility is filtered over the Sun's disc, or one grazing ray switches a whole cell.

A game may also ask for **rolling mist**, driven by surface heat and wind (`model/src/ground/rolling.rs`), and send
moving bodies to `State::stir_air`. Wakes belong to the weather, so every reader sees the same hole. Sight lines are
answered on the CPU by `Weather` (`model/src/visibility.rs`). An answer says whether it is exact or came from a shape's
footprint, which knows how much cloud is in a column but not where.

### Placed volumes

A placed shape is a cell of the field whose form came from a cooked density volume. The game keeps its **footprint**
(column sum, lowest and highest height), which is enough for a query with no graphics. The GPU draws the voxels within
range and the column form beyond, with weights that add to one. A pending asset or a full budget also gets the column
form, never a hole (`clouds/src/shapes.rs`). Shapes share one stacked texture, so no read goes past the mip with one
texel a shape, where neighbours would bleed in (`placed_volume.wgsl`). The game places shapes itself, or the field's
hash does. `State` refuses overlaps and counts the refusals.

The Sun path reads a placed volume at its finest level in steps of at most 7.5 m (`sun_path/placed.wgsl`). A footprint
gives the right shade straight down and the wrong shade at every slant (`model/tests/placed_sun_path.rs`).

### A storm moving across the valley

`Front` replaces the cell field for a sky with a direction: a squall line, a lone shower, a warm front, a marine deck or
a cloud on a ridge. It is separate because lattice cells cannot share an updraft, lean with the wind or rain. The game
gives a sounding and usually a cold pool, and buoyant ascent is solved once per cell. Each tick then evaluates where the
parcels are, so any weather time can be reached directly (`model/src/front.rs`).

The renderer (`layer/front.rs`) fills a 224 × 80 × 96 volume, with a separate one for the shallow layer around it,
lights it and marches up to 252 steps. `cloud front quality` moves resolution, spacing and light together, and is the
one cloud control the governor may use. Its diffuse solve runs only at the finest level. A front needs a sky, refuses
placed shapes, and takes ground mist lit in a 128 m window that follows the viewer.

Two sets of numbers look odd and matter. The view ray runs to transmittance **1e-6**, because at 0.001 stars show
through solid cloud. Water, ice and rain keep their own extinction (0.030, 0.00405 and 0.00067 m⁻¹ at full strength),
because an anvil as thick as water is a wall.

#### Circulation within a rising head

A thermal's three lobes circle as it rises, so a tower boils instead of sliding upward. They follow [Hill's spherical
vortex](https://eprints.nottingham.ac.uk/56753/1/HelenTerryThesis.pdf#page=25). At radius `r` and height `h` from the
head's centre, in head radii, the velocity is `(rh, 1 − 2r² − h²)`, and a streamline keeps `r²(1 − r² − h²)`. Time runs
in units of 3/2 × rise ÷ core radius. The constants in `model/src/front/parcels/thermal/vortex.rs` are the widest orbit
that stays under the ceiling. The orbit is a two-term Jacobi theta series whose next term is below 1e-11.

### Shadows above the datum

A receiver on a hill is not at the height where the ground field is stored. For a front, one texture serves in one of
two forms (`thrum-render/src/atmosphere/cloud_gpu.wgsl`). A storm stores cumulative depth at four heights. A deck or
shallow layer stores a section *across* the Sun's rays with moments of depth along them, because at low Sun a ray
crosses several rolls between two heights. A section stops at an optical depth of 12.

## Numbers that must hold

Pattern and type values are the game's. Those in `examples/v1-game/src/clouds.rs` were tuned as a set, so change them
together.

| Rule | Where it is held |
|---|---|
| Coverage and type 0–1; time scale 1–60; at most 16 directed shapes; a full-range ramp takes one response time, in weather seconds | `model/src/state.rs`, `model/tests/state.rs` |
| Handover 300–500 m; with ground, full cloud detail from 1,000 m | `layer/scattering.wgsl`, `clouds/tests/medium_coefficients_gpu.rs` |
| The Sun path refills whole when a component of its direction jumps by 0.0005, or 0.008 for plumes with the Sun above 33° | `sun_path/schedule.rs` |
| Presentation delay is even and at least 2 ticks with plumes, and at least one tick a part with puffs; coarse levels need plumes | `clouds/src/weather_volume.rs` |
| Local light refreshes when the volume's key turns, the path turns past cos 0.99985, or 4 weather seconds pass (16 in the SDK's sky) | `layer/light_cache.rs` |
| History is bounded past a coverage or type change of 0.015, or a Sun turn of 0.008 rad (below 12.7°, 0.0015 in the sine of its elevation); full trace at 0.25, or 0.08 rad; dropped past 0.75 weather seconds a cycle | `layer/refresh.rs`, `layer/tests.rs` |
| The overlay redraws whole when the Sun moves over 0.1° in an update, otherwise in 8 slices: every 120 ticks, and at once when coverage or type has changed by 0.003 | `layer/overlay.rs` |
| Map and Sun path work with WebGPU's default limits | `clouds/tests/portable_limits_gpu.rs` |

The `*_gpu.rs` files in `clouds/tests/` compare the GPU with the CPU model. Change a density function in Rust and WGSL
together: erosion is in `model/src/field/billow.rs` and `puff.rs`, and in `weather_volume/billow.wgsl`, `threshold.wgsl`
and `material.wgsl`.
Rust's erosion constants reach WGSL through `clouds/src/noise.rs`, and every reader uses those: the view, the light cache,
the Sun path, the overlay and the view volume. The view had numbers of its own until 25 December 2026. The shade was then
up to six times as dense at a cloud's edge as the cloud that cast it. `form_digest` (`clouds/src/lib.rs`) hashes the
form's sources, so a picture can be tied to the form that drew it.

## What was tried and failed

**Form**
- *One height per column over a level base* (domes, then domes with turrets). A column cannot overhang, so every cloud
  was a shelf, a lens or a skirt. Changing erosion, pitch, depth, taper or noise length kept the cap.
- *Rounding the union of spheres, a fade for each sphere, a shorter base fade.* Each looked worse than plain spheres.
- *Moving a plume up and down through the base with its life.* The cloud bobs. (Puffs still do this.)
- *A plume that thins by its age alone.* A third of its profile was left at its last moment, so whole clouds went out
  within half a second. Its strength now falls to nothing over the last eighth of its life.
- *Profiles of 17³.* A cell was about 300 m across, so erosion broke a bank into floating lumps. A finer weather volume
  cannot restore it.

**Volume and map**
- *Staggered keys across parts of a plume volume.* A fast weather change showed a flat cut at a part's face.
- *Dense coarse levels.* A 200 × 80 m voxel averages a thin bank below its erosion threshold and the bank vanishes, so
  keep a voxel near the larger of a profile cell and the pixel's footprint. Dense voxels that fine exceed WebGPU's 128
  MiB binding.
- *Spreading a map column over height for far clouds.* It drew square faces and filled the gaps under overhangs.
- *Walking the list of formations at each sample, in the valley.* About 78 candidates a ray, and again for each light
  tap. It is kept there as a knob. A mask of candidates for each ray saved nothing.

**Light**
- *Wider samples in the Sun path at low Sun.* Under banks with the Sun at 6°, in a view that turns, the middle and far
  levels take 1.2 and 1.3 ms more than those of the sky before. Samples of up to 720 m, also shared across slices, saved at
  most half a millisecond of it. What makes them dearer isn't known.
- *Fixed extra scattering orders with set weights.* They return 4 to 22% of the Sun's light where a real layer returns
  58 to 92%, so thick cloud goes grey.
- *One wide forward lobe (g = 0.86).* Three to four times too bright 5° to 10° from the Sun and too dark elsewhere: a
  glow where a silver rim belongs. Widening the droplet's lobe to cover the Sun's disc loses up to 23% of its light.
- *Working out the lit plane from each sample's depths.* A bright lip over a dark stripe.
- *Cone taps and ambient rays at every sample.* 86% of the work in a 289 ms Broadsides frame.

**Trace**
- *Stride 4 in the valley.* It more than halved the march, and cloud edges stair-stepped in a 30°/s pan at 40 m.
- *Removing a few taps, trimming steps or leaving early by small amounts.* The gain was within the measurement's noise.

## Known limits

- **The valley sky is too expensive.** On 16 December 2026, on the owner's Mac under load at 1920×1080, the trace took
  11 ms of a 22 ms frame: 57% stepping through space, 19% light, 12% density reads and 8% erosion. The next gain is in
  visiting less empty and faint cloud.
- **A high Sun flattens broad lobes of placed clouds** into one even tone. The voxels hold the relief, since the same
  lobe reads well at a 10° Sun. The cause is the diffuse term. A finer Sun march, a one-sided density probe and a
  stronger response to local depth did not help. Try the lit plane's turn, then the boundary depth, then the type's
  water, and never a second light.
- **A shaft under broken cloud spreads into a pool where it meets mist.** Mist depth, local banks, the opening's width,
  the ground band's spacing and the diffuse term were ruled out. Nobody has tried a view from inside thin mist.
- **Only the Sun and the sky light a cloud.** Nothing in `thrum-clouds` takes light from the Moon or a lamp.
- **Weather has no save format.** A game that keeps the air's travel and age makes a tick's state with `State::at`, as the
  SDK does. Another replays ticks, or starts from `with_initial_time` or `with_steady_history`.
