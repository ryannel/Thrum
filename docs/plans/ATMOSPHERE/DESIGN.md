# Sky, air and Sun

This module gives an outdoor scene one physical sky. A game supplies a Sun direction, its strength, how hazy the air is
and where the camera stands. It gets back a sky from noon to starlight, haze that deepens with distance, shafts and fog,
soft Sun shadows, sky light and sky reflections on every surface, and the dark contact where things meet the ground.
Water, clouds and other modules read the same light, so nothing in the picture looks lit by a different sky.

The code is in `crates/thrum-render/src/atmosphere` and `crates/thrum-render/src/synthetic`. File names below are
relative to `crates/thrum-render/src` unless they start with `crates`, `examples`, `scripts` or `docs`. Sizes that Rust
and WGSL share are in `shader_constants.rs`, and `build.rs` passes them to the shaders.

## The shape

**The input.** `AtmosphereFrame` (`atmosphere.rs`) is one checked sample: Sun direction, raw illuminance and colour,
camera altitude from 0 to 100 km, simulation time, and an optional `Aerosol`. No clock lives here. `SkyGame` in
`crates/thrum-app/src/sky.rs` builds the sample for an SDK game. The proving-ground valley builds its own in
`examples/v1-game/src/host/scene_source.rs`.

**The products.** `AtmospherePrepared` (`atmosphere/gpu.rs`) owns these and records them into the scene's frame graph:

- four **charts**, computed in eight wavelength bands: transmittance, multiple scattering, sky view (192 × 108, stored
  as Rec.709) and ground irradiance. `atmosphere/stage.rs` lists what each stage reads, and both the bind groups
  and the graph barriers are built from that list;
- **diffuse sky light**: nine spherical-harmonic coefficients and a horizontal irradiance, which also feeds the meter;
- the **reflection cube**: 64 texels a side, seven roughness levels, and a split-sum table (`atmosphere/reflection.rs`);
- the **aerial product**: transmittance and in-scatter from the camera to any distance. It is a 32 × 32 volume of 33
  layers to 32 km, or the [view volume](#the-view-volume-haze-fog-and-light-near-the-camera) where a scene asks for one,
  and a layer for [the air past them](#haze-out-to-the-horizon).

**One frame.** The charts and light products that are due are rebuilt first. The Sun cascades and the caster height map
are drawn. The view volume then samples those shadows, if the scene has one. Exposure is metered. The forward pass
shades each surface and adds the air in front of it. Stars are added against the opaque depth. Screen-space occlusion
runs after the opaque pass and is read by the next frame. Cursors, histories and validity bits advance only on commit,
so an abandoned frame leaves the same work due.

| State | Owner |
|---|---|
| Time of day and authored weather | The world. [CLOUDS](../CLOUDS/DESIGN.md#time-drift-at-the-displays-time-evolution-on-the-tick) describes the proving ground's record |
| Charts, light products, aerial transport, the environment identity | This module |
| Sun cascades, the caster height map and the choice between them | This module (`synthetic/shadow.rs`) |
| The scene's ambient occlusion value and the screen-space method | This module; rays belong to [RAY-TRACING](../RAY-TRACING/DESIGN.md) |
| What is in the air: cloud, fog and mist, and their optical depth to the Sun | [CLOUDS](../CLOUDS/DESIGN.md) |
| Light bounced from surfaces | [LIGHTING](../LIGHTING/DESIGN.md) |
| Exposure and the storage scale | The per-view meter (`synthetic/exposure.wgsl`), lent beside the products |

## Environment identity and products

`EnvironmentFrame` (`atmosphere/environment.rs`) carries an epoch, the time, the **true Sun** (direction, raw lux,
colour and angular radius, with nothing taken off) and the **surface Sun** after the air at the camera. They stay apart
because the surface Sun changes fast at sunset, and a medium lit from it flickers. The epoch changes when the profile or
the resources behind it are replaced, or when night is switched on or off. A Sun, haze or time change never moves it.

A contribution calls `SceneSurface::environment_products` and gets a layout, a bind group and WGSL functions
(`atmosphere/products.rs`, `products*.wgsl`). They return physical, scene-linear values. The rules:

- Multiply the finished colour by `environment_storage_scale()` once, when writing the scene target.
- Every product belongs to the active camera. Sky, diffuse and reflection do not vary with world position. A distance
  past 32 km has the air of all the way to it. With a cloud provider, a sky ray continues to the top of the air.
- For a point known to be ground or water, call `environment_aerial_volume`. A flat sea mesh can rise above the curved
  horizon, and the general call would then add bright sky behind it and draw a line.
- Reflection takes a roughness and blends two levels. Never name a level.
- Upward reflections must not filter across the horizon, where the lower half of a cloud cube can be empty and once let
  clear sunset in under a solid deck. `sky_cube_direction` (`atmosphere/chart_lighting.wgsl`) holds them above it.
- Clouds lit at twilight use `environment_cloud_sun`, which fades the Sun as the planet covers its disc.
  `sun_irradiance` treats the Sun as a point and is exactly zero behind the planet.

`atmosphere/products/tests` holds the lent functions to the stored products, with wrong lookups that must fail.
`scripts/check_environment_browser.mjs` covers Chrome. No test holds the daytime sky to an independent reference.

### Cloud on the Sun's path

A provider registers one optical depth toward the Sun, `SunOpticalDepth` (`atmosphere/cloud.rs`). One function,
`cloud_factor(point)`, turns it into `exp(-tau)`. Terrain, instances, cooked meshes, cooked volumes and the meter all
call it, and it multiplies direct sunlight only.

- `GpuSunMapping` documents the encodings. The writer and every reader share `cloud_section.wgsl`.
- A **ground band** (`atmosphere/ground_band.rs`) holds the *whole* path for receivers near the ground. A receiver reads
  the band or the field, blended at the borders. Adding the two would count the upper cloud twice.
- With no provider the lookup is left out of the shader, because a placeholder texture would charge every scene.
- Cloud is not drawn into the cascades, because a depth map cannot hold partial shade. It is not folded into the Sun's
  strength either, because one number cannot vary across the land.

## The sky at day and night

The sky-view chart has two halves that meet at the horizon, and filtering never crosses the join. The Sun's disc is
drawn with the sky and is never stored in the chart, the diffuse light or the cube.

**The profile's own air is very clear.** `Aerosol::default()` is 4.4e-6 per metre at 550 nm, a visual range of 218 km
with the profile's molecules, and an Ångström exponent of 0 (grey haze). A ridge 5 km off keeps 91% of its light in it,
against 57 to 72% in ordinary air. `Aerosol::CLEAR`, `ORDINARY` and `HAZY` are 100, 60 and 30 km at an exponent of 1.3.
The three are clean continental haze: they scatter 0.97 of the light they intercept, with a mean cosine of 0.65. With the
profile's 0.91 and 0.8, which `Aerosol::default()` and `Aerosol::new` keep, a 60 km horizon away from the Sun went dull
and purple instead of pale.
A game can also give an amount and an exponent from 0 to 2 with `Aerosol::new` and `SkyGame::with_endpoint_aerosol`; a
higher exponent reddens a low Sun through haze. A scene prepared without an aerosol refuses one later
(`AtmospherePrepared::accepts`).

**`Aerosol::default()` keeps its numbers.** It means the built-in profile, `EARTH` in `atmosphere/spectrum.rs`, whose
numbers are written into the shaders used for a frame with no aerosol or the default one. The night table comes from the
same numbers (`scripts/generate_earth_night.c`).

### The ground below the horizon

`AtmosphereFrame::with_ground_colour` names the land the sky sees below the horizon. It scales the light the planet
reflects into the sky's lower half (`lut_sky_transport.wgsl`), and through it the ambient light, the sky reflection and
the air beneath cloud. Without it, shade over grass or sand takes blue-grey light from below. A change of colour redraws
the sky view, the diffuse light and the reflection cube, and none of the profile's charts. A frame that names no ground
keeps a grey that reflects 10%, which both multiple-scattering shaders (`lut_multiple.wgsl` and `aerosol_multiple.wgsl`)
and the night table still hold as a constant. Rejected: taking the colour from the terrain under the camera, because the
light would change as the player walks.

A scene that hangs in the air has no land. `with_open_sky` marches each direction below as the mirror image of the one
above (`lut_open_sky.wgsl`), up to three times as thick toward the nadir so that it pales with depth, and with the glow
round the Sun only where the Sun is. While the Sun is low the depth darkens instead. The two halves are the same at the
horizon, and everything that reads the sky view follows. The observer record says it with a luminance below zero.
What the weather adds there is [the clouds' own](../CLOUDS/DESIGN.md#light-a-beam-and-a-solved-diffuse-field).
Rejected: a land of sky colour, which kept a hard line at the horizon and turned dark at dusk before the sky did.

A game's sea of cloud is not this module's. The SDK draws it over the finished scene, and names an open sky with a ground of
the cloud's colour here. That ground shows more with each degree below the horizon, up to five, so haze hides its edge.

### The sky as it is seen

`AtmosphereFrame::with_sky_brightness` draws the daylit sky brighter than it is, together with the haze before distant things
and the mirror image of both. The standard look asks for 2. A maker names a colour as it looks, and so named, grass and brick
are about twice as bright as the real ones. Under a true sky such a yard looked grey and near evening. The light the sky gives
stays true: twice the light would fill every shadow. Four things hold it back:

- It fades to 1 as the Sun sinks from 20 degrees, because at dusk the sky already outshines the ground.
- It is 1 under a Moon.
- A part of the sky that outshines sunlit ground is raised less. When all of it was raised alike, the glow round the Sun
  filled the picture.
- The haze in the view volume is raised less as cloud covers the sky (`volume_aerial_decode.wgsl`), because the deck
  behind it is drawn as bright as it is. Raised, it drew a bright line where the land meets the deck.

Shaders ask `seen_brightness` (`records/observer.wgsl`). A ray that gathers light for the probes takes
`EnvironmentReflection.light`, which is the true sky.

Two things are left as they are. The reflection cube of a sky with cloud is stored already lit, so it stays at its true
brightness, and a cloud provider that reads `environment_sky_radiance` as light is given the brighter sky. One that lights
its clouds asks `environment_clear_sky_light`, which is the true one.

### Night

Night light is off until a scene asks for it (`SkyGame::with_nightglow`). It is a clear, moonless rural sky: airglow
plus unresolved starlight, scattered once. Shaders read it from `atmosphere/night/earth.rg16f`, which
`scripts/generate_earth_night.c` made offline, and haze reweights it (`night_aerosol.wgsl`). Night luminance is absolute
and travels in the alpha channel, beside sunlight stored per unit Sun. The profile covers 0 to 15 km of altitude; above
that the sky is Sun-only. `with_night_aerial_gain` (1 to 4) lifts night haze over land and leaves the sky and meter alone.

Stars are the 1908 Harvard catalogue, drawn as small Gaussians of fixed total light (`synthetic/stars.wgsl`), dimmed by
the air once and hidden by opaque depth. Bright daylight skips them (`synthetic/stars/daylight.rs`).

### Exposure

A `SkyGame` view meters the light on a level surface, sky plus Sun, not the picture. The meter also picks the storage
scale for the half-float scene. A valid reading may go down to 1/32768, because the old floor of 1/1024 clipped the low
Sun to a flat disc. Fixed exposure and failed readings keep 1/1024 (`synthetic/exposure.rs`).

With a sky overlay, the meter compares against the open sky, so a cloud crossing the Sun does not pump the exposure. A
view-volume frame built by hand must declare `with_overlay_exposure_adaptation` to get this. `with_overcast_adaptation`
follows broad cloud instead, in display gain only: it exposes for the light under the whole sky and leaves the picture
darker by half the loss of daylight, in stops, and by 1.6 at most (`atmosphere/overlay_exposure.wgsl`). In the open
the bright west holds a picture of dusk down, and a deck hides it, so a dusk under cloud is darkened by up to 0.8 of a
stop more. Without that a closed sky grew brighter as the Sun set. As night falls the low-light key takes over from both,
because with their sum the dusk was black.
The camera's eye is held against that same light. A deck outshines the ground it lights by 2.5 stops in any view, as it
does in a photograph of such a day. The eye goes a tenth of the way to it, which keeps the deck's shape and leaves the
ground softly lit. What outshines the deck itself is a lamp, and the eye follows that whole (`seen_light` in
`synthetic/exposure_light.wgsl`). By night it stops 1.5 stops short of a lamp, which the low-light key makes half a stop
in the picture: followed whole, a room lit by one lantern was too dark to read on a laptop by day.

## The air at the ground

A read of the aerial volume blends neighbouring lines of sight, and some of them pass under the ground. The air
therefore carries on below ground in `atmosphere/aerial.wgsl`: density follows its own law, and sunlight dims by the
depth of air above. Stopping each line at the ground lost up to 92% of the haze just above a sea horizon, and holding
the surface values left a kink in low sunsets. `atmosphere/gpu/tests/aerial_ground.rs` guards the rule.

### Haze out to the horizon

Land goes on past the 32 km of a volume. From 11 km up the air there is thin at the volume's end and thick below it, so
land that got only the volume's air was bluest at 25 to 32 km and green again out to the horizon. One more layer of each
volume holds the light of all the air past its end along each line of sight (`aerial_light_beyond` in
`atmosphere/aerial.wgsl`, eight steps). Every reader adds the part of it that lies before the land it draws, as large as
the part of that air's opacity (`atmosphere/aerial_beyond.wgsl`), so haze only grows with distance.

- **The air on the way comes from the transmittance chart**: between two heights along a straight, level world it is the
  air of a vertical column, to the power of how much longer the way is.
- **Level ground goes on past the round Earth's horizon**, where the line of sight leaves the air again. All of that
  air's light then lies before the ground, so the ground ends in the colour of the sky behind it.
- **The layer holds light, not light for each part of the opacity.** That share is many times as large for a line of
  sight just above the horizon as for one just below, and blending the two drew a warm band along a low Sun's horizon.
- **Shadows reach no further than the volume.** Cloud shades the light past it as it does the light at the end.

### Shade in the air

Without a view volume, terrain shades the air through `synthetic/air_shadow.wgsl`: for each 64 m column, the height
below which the Sun is hidden. Only light scattered once is shadowed.

## The view volume: haze, fog and light near the camera

A scene that declares it swaps the clear aerial product for a grid of 160 × 90 columns and 80 intervals: 40 within 500 m,
the rest to 32 km (`atmosphere/gpu/view_volume.rs`, `atmosphere/view_volume.wgsl`). The grid integrates air, haze and a
provider's fog **together**, lit through the cascades and the cloud path. Every reader of the lent aerial product gets
fog with no change of its own. Rejected: a separate height fog, because it cannot make shafts, and fog marched per pixel
after the opaque pass, because water could not read it at its own depth.

A game gets the volume from `SkyGame::with_shadowed_sky_overlay` (air and cloud shafts, no fog) or
`with_sky_overlay(Some(aerosol))` (a fog provider too). `with_sky_overlay(None)` keeps the clear product.

- **A provider's fog ends at 500 m.** Only the 40 near intervals read its coefficients (`volume_medium.wgsl`). Fog and
  cloud beyond that are [CLOUDS](../CLOUDS/DESIGN.md)' own trace.
- **Fog is counted once.** A provider writes extinction, a solar kernel and an ambient source at the points that
  `medium_sample_point` names. Its kernel already holds its own path to the Sun, so the volume applies only geometric
  shadow.
- **The sky takes a terminal pair once.** The layer past the grid holds the medium's transmittance `R` and a scatter
  difference `ΔS`, beside the light past 32 km. The background becomes `R·L + ΔS`. Stars take `R` only. `ΔS` is negative
  where the near air is shaded, which is how a shaft shows against the sky.
- **History is short.** It keeps 40% of the old value, and only for the air's shadow, clamped to the sunlight the cell has
  now, and the fog's extinction. Fog's light is always this frame's, or a falling Sun leaves bright mist in a shaded
  hollow. Cuts, new epochs, new providers and, with fog, a 2° Sun step near twilight reset it (`ViewVolume::update`).
- **The grid is chosen at preparation.** Clear air uses quadratic spacing near the camera. Ground mist uses
  `with_logarithmic_view_volume_medium` for finer cells there.
- **Diffuse light falls under a cloud deck.** The clear chart left a bright blue band there, so `volume_sky_light.wgsl`
  uses the measured cover instead.

A coarse cell can see past a thin trunk toward the Sun, so the solar glow once shone through solid trees. The volume
therefore also stores two banks: direct Sun without shadow, and everything else. The forward pass adds the first back
along the exact pixel ray, up to the surface it hit, with a shadow test at 8 distances, or 16 in mist
(`volume_forward_resolve.wgsl`). Those tests can miss a tree's shadow when looking across the light, so in mist it then
leans on the volume's finer sum. Do not cap the brightness instead, or use the surface's own shadow for the air in front
of it. The banks sit in layers of textures already bound, because the forward pass is at WebGPU's limit of 16 sampled
textures. Tests: `crates/thrum-render/tests/haze_scale_gpu.rs` and `examples/v1-game/tests/view_volume`.

## The chart cadence

The sky view, the diffuse light and the seven reflection levels follow the Sun and the camera's altitude. The other
charts rebuild only when the air changes. With the governor off, due stages run at once, so captures repeat exactly.
Under it a refresh may spread over up to 4, 6 or 8 submissions by tier (`atmosphere.chart cadence`).

The aerial product, the view volume included, also follows the camera. `atmosphere.aerial cadence` renews it every 1, 2
or 4 submissions by tier, and at once on a cut or a 0.1° Sun step near twilight (`aerial_sun_stale`).

**The spread follows the motion** (`atmosphere/gpu/chart_schedule.rs`). One tolerance is 0.2° of Sun, 10 m of altitude
or 1% of light. A refresh takes the longest spread that keeps the change it covers inside one tolerance, and is cut
short if the inputs move further. The Sun tolerance narrows to 0.009° between −10° and +6° of elevation, where the sky
changes fastest, so a five-minute day rebuilds every frame through twilight. A Sun jump over 2°, a camera cut, an air
change or a filter change rebuilds everything at once.

A chart is never more than three of the widest tolerances behind, and direct sunlight is never behind. Each refresh
works from one snapshot of its inputs. Reflection levels carry an encoding tag each, because a half-refreshed cube can
hold cloudy and clear levels. Tried and dropped: a fixed spread per tier, which made the sky jump in a fast time scrub in
Chrome, and fading from old charts to new, which left the sky further from the right one.

**Two reflection filters exist.** `atmosphere.reflection filter` picks the original 512 to 1,024 full-resolution taps a
texel, which is the default, or fewer taps from a mip chain of the sky. The chain took 0.16 ms a full refresh against
0.70 ms, with less error (M3 Max, December 2026). Cutting the original's taps brings back bright spots at twilight.

## The Sun's cascades round the camera

`synthetic/shadow.rs` lays out ten square maps of 2304² round the camera, with radii from 4 m doubling to 2,048 m. Every
picture in flight draws into the one set, at 16 bits a texel, and a map is kept until something it shows has changed. The
rules:

1. **Layout ignores where the camera looks.** Each map has a 16-texel guard band and stands on a lattice 256 texels
   apart, so a walk leaves it where it is for many pictures. Each map's lattice is shifted from its neighbours', so that
   they do not all step in one picture. Where a map stands follows from the camera's place alone, never from how it got
   there, so a jump, a rewind or a capture draws the same shadows.
2. **Distance alone picks the cascade.** The choice blends over the outer quarter of each radius (`sun_cascade_choice`
   in `records/shadow_cascades.wgsl`). Choosing by which square holds a point fails at a low Sun, when fine squares
   cover far ground.
3. **Near and far blockers are searched apart.** Contact shadows come from the receiver's own map. A blocker whose
   penumbra is wider than eight texels is searched for in a coarser map. The darker answer wins; they are never summed.
   In the last cascade the penumbra may span 64 texels (`synthetic/forward/wide_mapped_sun.wgsl`).
4. **The filter is at least 2.5 texels wide**, and every depth offset scales with the texel. What rises near a place is
   excused as a bend of its own surface, by more the lower the Sun stands over it. It is not where the place itself has
   something well above it, in all four texels round it. That is a solid of its own, such as the roof over a wall that the
   Sun grazes, and excused it let daylight stand along the joints of closed rooms (`under_a_roof` in `synthetic.wgsl`).
   How far a caster rises is measured from the place and not from its plane: a wall's plane climbs by metres in a texel
   there, past any roof, and the daylight came in teeth, one to a texel.
5. **A caster must be 1.5 texels thick to enter a map**, by its [cast width](../GLOSSARY.md#cast-width) and not its
   bounds. Bounds made a cactus's shadow blink, because its arms are wide and its trunk thin. A thing that goes round a
   space, as a cup or a hut does, is as wide as that space and not as its wall.
6. **The maps of radius 16 m and less are drawn four times**, shifted by parts of a texel. A turning Sun slides the grid
   under each edge, and one drawing makes the edge creep and then jump a whole texel.
7. **A map is drawn again only where a caster changed** (`synthetic/shadow/kept.rs`). It empties that patch and draws the
   casters that reach it. Past half the map it draws the whole, because emptying a map costs less than loading it. A
   caster that moved by less than a fifth of the map's texel waits, and what it owes adds up. So a drifting balloon's
   shadow follows it to within a fifth of a texel at every distance, and a far map is drawn a few times a second.
8. **The Sun turns by steps** of a twentieth of its own disc's radius, at another moment for each map. The softening of the
   edge hides a step that small, on the shortest day a scene can set.
9. **Depth is measured near the receivers.** A map spans from one radius below the camera to three above it. A caster
   higher up is held at the near end, where it still casts, and a blocker that far away is measured in a coarser map
   anyway. A device that cannot hold a caster there (`DEPTH_CLIP_CONTROL`) uses 32 bits and spans every caster.

What a contribution draws is its own to report. `SceneContribution::caster_changes` says which of its casters came, went or
moved, and by how much. One that doesn't say has every map drawn whole in every picture. Plants in wind report how far
their leaves can have moved, a skinned figure the farthest any of its limbs or cloths did, and layered ground the patches
that slide at the end of a ring. A plant that changes its level of detail is taken up within half a second. A capture is
no frame: it draws every map whole, and so does the picture after it.

**Wind over a forest makes a fine map last a picture or two**, and then keeping it costs more than it saves: a map that is
kept holds the plants on every side of the camera. So such a map is drawn for one picture. It is emptied, and holds only
the part that picture reads and only the plants whose shadow the camera can see. Coarser maps outlast the wind and are
kept as usual.

`with_sun_shadow_profile(count, reach)` gives a view fewer cascades. The browser reads depth with single loads and
native Metal with gathers. Gathers moved exact Chrome pixels, so keep both (`MappedSunFilter`). Rejected: cascades
fitted to the view (they move as the camera turns), stepping the Sun by as much as an edge can show (every shadow jumps),
redrawing far maps every few pictures whatever moved (a drifting balloon's shadow falls behind), smoothing Sun visibility
over frames (the same shadow leaves a trail), and variance or moment maps (they leak light). A scene may ask for one hard
traced ray instead of the maps (`SunShadowMethod::Traced`); the maps are the default.

### What the caster height map holds

One extra layer looks straight down: a 1024² map of 32 m texels holding the ground and what stands on it. Past the
cascades' reach, and blended in over the last two fifths of it, a receiver marches this map toward the Sun
(`horizon_visibility`). Below about 6° of Sun it can also darken near terrain, because a depth map cannot hold a ray
that clips a distant crest. The height below which air stands in shadow is read out of this map toward the Sun
(`synthetic/air_shadow.wgsl`), and only when the map, its place or the Sun has changed.

A height map treats everything as solid to the ground, so a balloon became a 200 m tower with a blinking stripe of
shadow. List such mesh rows in `SyntheticScene::aloft_mesh_rows`; they cast in the cascades and stay out of this map.

## Ambient occlusion

A scene asks for occlusion as a radius in metres and a preferred method; the default is off. The request resolves once,
at preparation, to one method (`capabilities.rs`). Rays that cannot run fall back to screen space at the same radius,
with the reason reported. A radius never resolves to nothing, and the two methods never multiply.

The screen-space pass (`synthetic/screen_occlusion.wgsl`) runs at half extent, and every second place of it looks round in
one picture and the others in the next, like the squares of a board. It marks covered directions in a bitmask, with a
thickness of at most 0.2 m, so a thin post does not darken everything behind it. On exact depths it comes within a few
hundredths of a path tracer's open sky by a standing figure, a box and a wall. Three things make that so:

- **The samples take every distance in turn**, from one frame to the next. At fixed distances the ground a few
  centimetres from a round foot was as light as a hand's breadth away, and people in the shade seemed to hover.
- **A slice counts for as much of the normal as lies in it**, and what a sample covers is weighed at its middle.
- **Only what rises less than 1.5% of the radius is ignored**, 3 cm, as unevenness of the surface itself.

What else it keeps to:

- **A sample costs one read.** What the gather needs of a place, its depth and the way its surface faces, is packed in
  eight bytes for each half pixel and each level above, with the pixel that the values belong to. Most of the pass is
  waiting for memory, so this was worth more than fewer samples.
- **One pass settles the occlusion and the bounce,** because they lie on the same surfaces and move with them.
- **It is one frame late.** The forward pass reads the last result at the surface's previous position, checked by depth.
  A depth prepass would draw every mesh twice.
- **Convert between extents.** The history record holds the extent it was written at. When the render scale steps,
  convert the position first, or contacts jump to open ground for a frame.
- **It dims indirect light only**, never the Sun, a lamp or emission.
- **A pixel with no tap on its own surface takes the nearest that has one**, among sixteen. Just under a foot there is
  often none among the four, and a light spot stood there.
- **It sees only the screen**, and a mirror view reads no occlusion.
- **[LIGHTING's bounce](../LIGHTING/DESIGN.md) shares this gather** and must leave the occlusion value alone.
- **The environment is evaluated once per surface.** `ambient_indirect` returns the open light and the part lost to
  contact. The loss is taken off after the air is added (`synthetic/forward/ambient_output.wgsl`), so haze is not
  darkened. Evaluating it twice lost the WebGPU device in Chrome on an M3 Max.
- **Material occlusion** from a cooked texture multiplies indirect light too. An occlusion-only texture must not change
  roughness or metalness, which `synthetic/forward/material_lighting.wgsl` guards with a material flag.

## Other rules a change must keep

- **One table of light bindings.** Every slot in forward group 1 is a row of `light_group.rs`. Two features once chose
  the same number and only failed when a scene used both. `synthetic/preparation/light_group_binding.rs` checks the
  table against the layout and the shaders.
- **A scene over the device's texture limit is refused** at preparation, never drawn with one missing.
- **Default pictures are kept.** A change to the default sky, air or shadows moves the
  [reference pictures](../ARCHITECTURE.md#reference-pictures).

## Known limits

- Night has one scattering order, no city glow and no Moon. Far terrain shadows can show the height map's 32 m steps.
- Sky light is the same across the land, so a deep valley is lit as if it saw the whole sky. Estimating the visible sky
  from the caster height map was tried, and moved shaded valley ground by only 1 to 4 display codes.
- Walls and roofs of less than 15 cm can let daylight through where they meet, in rooms of more than 10 m. In a hall of
  20 m by 16 with 5 cm walls it was 5 to 12 pixels of a picture of 128² (December 2026).
- The air knows nothing of rooms, so mist indoors is lit by the outdoor sky. In a room that is all but dark, someone who
  looks towards a low Sun sees its haze as a soft glow on the wall in front of it. Lamps do not light the air.
- A mirror or second camera gets the clear 32³ volume, without fog. Water adds the fog's reflected sunlight to its own
  mirror through `SceneSurface::reflected_medium_sun`.
