# Put water in a 3D scene

Water uses a world-space map and one frame contribution. Your game owns the bed, body declarations,
forcing and tick records. The engine draws the water and answers the body's queries. Camera position,
recipe and quality tier do not change who owns a column of water or what a body query returns.

This guide uses the engine crates directly, as the [water scene](../../examples/water/README.md)
does. It is not a command for the standalone 2D project templates.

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
   wind changes. The example's [channel builder](../../examples/water/src/channel.rs) assembles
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
  incident-light multiplier. Leave it at one in air. The [dive builder](../../examples/water/src/island/dive.rs)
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
[floating scene](../../examples/water/src/floating/scene.rs) uses all three inputs with the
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
per-water rain force. For **RIVERS**, the steady solve publishes the charts and fall records
instead of another draw surface. For **PUDDLES**, supply the hollows body and wet-ground provider.
The [runnable water examples](../../examples/water/README.md) demonstrate these handoffs and
the streams' and hollows' preparation rules.
