# Rivers: streams, rivers and waterfalls in the one water

14 November 2026.
[Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) · [module list](../ARCHITECTURE.md) ·
[the water system, `WATERS`](../WATERS/DESIGN.md) · [the wave field, `SEA`](../SEA/DESIGN.md). C02, C04, C07, C08,
C09 and C12 in [CONTRACTS](../../design/CONTRACTS.md) govern, as they do for all water.
[The module list's brief](../ARCHITECTURE.md#rivers-and-puddles) and
[what `WATERS` leaves to this module](../WATERS/DESIGN.md#what-the-later-modules-build-on) are where this design
started. Where it differs from either, [the rulings](../ARCHITECTURE.md#seam-rulings-for-rivers) hold.

## The routed reach

At the dock and on the banks, the [current water design](../WATERS/DESIGN.md#water-in-play-16-december-2026)
defines the shared fields and frame contract. This section supersedes the earlier assumption that
only a manually selected flow or an imposed source level can change a spring-fed reach. The
discharge samples still come from the steady solver. The game can now supply a volume every tick.

### From the bed to the flow

The Alder walk uses the same bed for ground geometry, water support and a 57 by 161 cell solve at
0.5 m spacing. Its spring feeds a rough reach flowing around rocks into an imposed receiving pool.
The existing hydrostatic finite-volume solve with Manning friction prepares samples at 4, 9, 15
and 23 m³/s. It produces surface levels, vector currents, power lost and gains for the short waves.
The zero-discharge endpoint comes from hydrostatic spill levels. It retains trapped pools and has
no current, breaking power or falling jet. Only a sampled spring may use an all-zero first sample.
The [shallow-water equations](https://www.hec.usace.army.mil/confluence/rasdocs/hecras/latest/technical-reference/hydraulic-equations/shallow-water-equations)
are the physical basis of the steady solve.

With an explicit worker budget, independent spring discharges can solve on separate workers.
Each step within a sample then runs serially. The collected results and errors remain in input
order and the file key excludes worker count. Preparation uses the existing keyed river store.
The browser reads a prepared product. There is no per-frame iteration to steady state.

The Alder scene builds the wind spectrum at its own 24 m fetch. The chart supplies
the independent current-driven bands. Turning off chart registration leaves that
local wind field in place. The [surface lighting](../WATERS/DESIGN.md#wind-and-light-on-the-walks)
carries the short slopes with the flow and filters them over the pixel footprint.

### Storage, inflow and recession

`RiverRouting::prepare` accepts an independent stage with discharges over its complete gauge
range. Downstream flow Q is linear in gauge between supplied samples. For storage V, integrate
positive water depths at bed centres within each chart's footprint, excluding visual blending
into the receiver. A column rising from dry contributes only after its prepared wetting gauge.
A receding column stops at the bed. Sort the changes in slope once and accumulate them across
each interval. Reject a discontinuous storage jump or a rating with falling discharge or
non-increasing wet storage. A perched spring may have an initial interval with zero stored
volume and zero outflow. Carry its current dry gauge while there is no supply. The first
positive supply enters the wet part of the curve. A dependent lake gauge is not an independent
routing control.

`RiverRouting::route` solves V(g₁) + Δt Q(g₁) = V(g₀) + supply for the new gauge. Two binary
searches suffice. At the top of the range leave excess upstream. At the bottom limit outflow
to the available volume above the residual pool. The returned receipt accounts for storage,
admitted volume and delivered volume in cubic metres. The game publishes the gauge once via
`Map::set_gauge`. The table contains no mutable current level. The receiver is an external
reservoir under [C4](../../design/CONTRACTS.md). The walk changes the whole reach together.
It cannot model front travel time, backwater from another changing domain or a breached dam.

For interaction, a single unjoined chart can answer the wet part of a query directly from the
bed weights and the mixed chart row. Joined water still uses the general ownership and bank
rules. When a current window needs no absorbing shore strip, the scheduler uses the spare
three sweeps to spread the cost of those queries over four steps. The ten-step delivery and
the gauge sampled at the beginning of each request stay fixed. A topology change still forces
an immediate rebuild.

The walk starts at 4 m³/s, adds a four-second pulse starting after two seconds, then shuts the
source. Manual inflow is available with the pulse off. The island example retains manual stage
selection and can instead route its spring. During recession, 64 metre-spaced readings control
a fading wet mark on the bank in both primary and reflected images. The mark is appearance
history only. It never supplies water, alters traction or decides whether a query is wet.

### Current, reflection and light

The map owns the gauge bracket, cell wetting and current. A surveyed current without flow-band
registration still flows. `WaterReport::surveyed_flow` distinguishes it from a registered reach,
a dry station, zero or depth-limited gain and a disabled evaluation. The surveyed-flow proof
submits the two configurations over the same ground and checks the physical readings separately
from execution of the bands.

A sloping chart competes for mirror slots using the wet heights actually visible in the camera.
A footprint covering mostly dry ground does not stamp a distant dry bank into the mirror.
The surface reads short waves and carried film from the local current. Loss feeds the fresh,
ageing and entrained stocks. Two staggered material readings renew the smaller pores and threads
without resetting the whole trail. Keep screen-space water depth, wet support, the chosen
reflection and the bed's own sunlight path separate. In particular submerged rock sees a
refracted incident ray and a water-to-mineral interface. Only the exposed wet rock has an
air-to-water film.

Judge flood behaviour with a fixed observer and a moving walk at equal inflow. Check the
volume sum at intermediate gauges against the bed and compare the two banks, rough chute and
still pool. Then observe the same path with wading contact enabled and disabled. A change to
an observer, grain size, quality preset or clock rate must not alter the routed volume.

## The request

The owner, 14 November 2026:

> Please make sure the sea work is actually thinking about water as a whole. So puddles, rivers, water falls,
> streams, lakes, and more. We want something that's built cohesively.

The lead's task for this plan: "streams, rivers and waterfalls as part of the one water system, at the quality of
shipped high-end games". The module list's brief says what finished means: a stream that runs from a spring down
a valley the game's ground gives it, pools behind a sill, quickens in a narrows and reaches the lake or the sea;
water that reads as running at the bar of Red Dead Redemption 2's rivers; floats carried and turned by it; foam
where it loses height and at rocks; and a waterfall, with its sheet, its plunge, its foam and its rings in the
pool below.

## Purpose and scope

| User | Needs | What that requires of the design |
|---|---|---|
| A teaching demo, often in Chrome: a stream into a lake, a fall into a pool, a river that swells when the lake is raised | Running water that is right as well as good-looking, with nothing solved in the page | Flow from the ground itself, prepared ahead and stored; every runtime part optional |
| A game | Floats and craft carried by a current that is the same on every machine and whatever the camera does | Flow as content in the water map, read through the one query |
| `WATERS` | Running water that needs no second surface, optics, foam or query | A river is charts in the map, wave layers at gains, births of foam and impulse records |
| The planner of `PUDDLES`, later | A place for water that runs off | The solve takes any declared source; rain is not one here |

**Commissioned:** the flow solver and its stored charts; a river that answers its source's level; the flow's own
roughness; foam from the flow; waterfalls. Cues R1 to R8 below, on `mac-metal` and `chrome-webgpu`, on the water
example's island behind a selection. One part of R5 has a mechanism of its own, built straight after the sheet:
[the heavy fall at the highest gauge](#the-heavy-fall-at-the-highest-gauge) (WP11). **Parked on 8 December 2026:**
within [the forest valley showcase goal](../../design/NEXT-GOAL-FOREST-SHOWCASE.md), which asks for a small river
flowing through the scene rather than a waterfall, waterfall rendering (`WP6` and `WP11`, cue R5 and the plunge-pool
ring/brink runtime items bundled with `WP6`) is parked after the post-WP13 candidate (`15ddd6fcc`) and its one
repair round (`9ec30d6ac`) stopped unmerged under WP6's bounded stop rule, to reopen with a fresh approach after
the showcase ships from `park/rivers-wp6-post-wp13` (and `build/rivers-d8`) and
[the WP6 handoff](../../../.orchestrate/evidence/RIVERS/WP6-handoff.md). `WP7` closes the delivered river work
without the waterfall.

**Not built**, with the reason:

- **Drifting mist at a fall, and spray from rapids.** Decision 24 assigns suspended mist to the weather
  through the atmosphere's view volume. The fall itself draws short-lived spray where it strikes water.
  A fall record publishes the power a later weather effect could read. [Owner decision 24](../ARCHITECTURE.md#owner-decisions)

- **Travelling flood fronts and dam breaks.** Stored water now changes over time.
  The reach still has one common gauge ([routing](#the-routed-reach)).
- **Rain as a source, and runoff.** Sources are declared springs and bodies.
- **Standing waves that overturn, wave trains that stand below a drop, eddies that shed and wander.** The flow is
  steady. What stands still on a river here is what the solve resolves in its level.
- **Grounding, audio and vertically stacked river charts.** The routed walk does not
  implement these. The dock uses a separate local liquid contribution inside its vessel.

**Current ownership.** `thrum-river-model` prepares the solve and chart files.
`thrum-water-model` owns the map, gauge and volume rating. `thrum-water` consumes that
map for the surface, contact, queries, flow detail and submerged light.

## Cues

The bar for streams and rivers is Red Dead Redemption 2's; for falls it is Horizon Forbidden West's. All in
words, at the display's full refresh.

| Cue | Range it must hold over | Plausible wrong substitute, and what rejects it |
|---|---|---|
| **R1** Water finds its own way: from a spring it runs down the valley the ground gives it, fills a hollow to its sill and spills, narrows and quickens between rocks, and reaches a lake or the sea | Discharges of 0.01 to 20 m³/s; channels 1 m to 40 m wide and at least four cells; beds from level pools to slopes of 1.5; cells of 0.25 m to 1 m | A level and a current drawn along a spline. Rejected by a pool that must stand level behind its sill, by discharge that must be the same through every section, and by a hollow beside the channel that must stay dry |
| **R2** It reads as running: the surface is rough and glittering where it runs fast and shallow, glassy where it is slow and deep, and its detail travels at the water's own speed | Currents of 0.05 to 4 m/s; a dead calm to a gale; from the bank at 2 m, along and across, and from 40 m up; noon and low Sun | Ripples that need wind, or one texture sliding at one speed. Rejected by a calm, where a riffle must still be rough and a pool still, and by tracked detail against the current at two speeds |
| **R3** It carries what floats: a float goes down with the current, slows in the pool, quickens in the narrows and turns in the shear | A float from the spring to the sea across every join; rest to 4 m/s | A float moved along a path. Rejected by the query's own current at the float, and by a float released off the centre line |
| **R4** Foam where the flow breaks: white below a ledge, behind a rock and down a steep chute, trailing downstream in streaks that thin and vanish; none on a glide or a pool but what drifts in | Head lost from none to a metre in a step; the same water type as the lake; calm to gale | Foam painted where the artist saw rapids, or foam from the surface's present shape. Rejected by a trail that outlives a source turned off, and by a rock moved in the ground, whose foam must move with it |
| **R5** Water gathers and turns over the rock, tears into accelerating masses of white water and throws spray above a churning pool. The [waterfall inspection](#waterfall-inspection) sets the island's look. | Falls of 0.75 m to 12 m, 0.005 to 1 m²/s per metre of lip, through the receiving level's range. Island views from 2 m to 200 m. | A transparent wall carrying evenly spaced bright lines, or a flat stripe where it hits the pool. Both were visible in the 28 November review. |
| **R6** A river answers its source: raise the lake and its outlet runs deeper, wider and faster, the fall thickens and the foam grows; lower it and the river thins | The source's level through its declared range; a spring's flow through the range the game declares | One prepared flow with the level added. Rejected by discharge at two lake levels against the outlet's own sill, and by a waterline that must move up the bank |
| **R7** One water: the river has the lake's light, foam, query, mirror and view from beneath, and no seam where it leaves the lake, lands below a fall or meets the sea | The joins of [WP6](../WATERS/DESIGN.md#cues), with a solved chart; a swell at the mouth; dawn to night; a gorge in shadow | A river drawn by its own shader. Rejected by the surface either side of each join, and by a fall in a gorge's shadow, which the Sun must not light |
| **R8** Rings on running water: a stone dropped in a pool sends rings that stay with the pool's water, beside a riffle that runs | A pool at 0.2 m/s beside a riffle at 1.5 m/s in one window, with rings on both at once | Rings carried at one speed for the whole window. Rejected by the centre of each set of rings after five seconds |

## Research and selection

The original river study follows. The WP6 decision after the 29 November trials draws on the waterfall-specific sources below.

- **Uncharted 4** ([Gonzalez-Ochoa, SIGGRAPH 2016 course](https://advances.realtimerendering.com/s2016/index.html),
  all 86 slides and their notes read as extracted text). A river's motion is ocean wave grids carried along a
  flow map by two samples half a period apart, cross-faded (slide 37). The low-frequency grids are slowed "to
  simulate the standing waves" and the high-frequency ones sped up (slide 30), with a painted amplitude map for
  each grid (slides 39 and 81). The flow map and the height map come from an offline FLIP simulation over the
  level's ground, corrected with curves artists draw (slides 74 to 80). Taken: prepared flow from a simulation
  of the ground, wave layers carried by it, amplitude that varies along the river. Not taken: amplitude that is
  painted, and a flow that artists correct by hand.
- **Horizon Forbidden West** ([Malan, SIGGRAPH 2022 course notes](https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-Water-Malan.pdf),
  pages 26 to 36 read as extracted text). Standing waves round rocks, eddies and waterfall impacts are baked
  Houdini simulations, stored as a deformation volume of 128 frames and placed by hand and by rule: "the core of
  the water system is baking offline sims for runtime use". Its author's own limits: the deformations on rivers
  are "so flat" for want of triangles, and foam in vertex colour pops. Taken: what stands on a river is prepared.
  Not taken: a library of baked effects placed apart from the flow, which would not know the discharge.
- **Fluid Flux** ([author's page](https://imaginaryblend.com/2021/09/26/fluid-flux/), as summarised by fetch). A
  live shallow-water solver on a height field, after Müller's, whose frames can be baked "and rendered without
  the cost of running the simulation", which its author calls especially useful for rivers. Domains are
  axis-aligned and at most a kilometre square; results differ between GPUs. Evidence for a shallow-water
  solution stored as the river.
- **Crimson Desert** (a Digital Foundry interview, as reported and summarised by search). A live particle solver
  of the shallow-water equations near the camera, the same for shores, brooks and waterfalls. It is the newest
  shipped approach and a live one; its cost and its reach beyond the camera are not published.
- **Red Dead Redemption 2.** No talk or frame study of its rivers was found. Its bar is taken from the game: flow
  that is faster where a river narrows and shallows, foam at rocks, and beds seen through clear water.
- **Shallow-water schemes**, from the abstracts of Audusse et al. 2004 (hydrostatic reconstruction), Bollermann,
  Chen, Kurganov and Noelle 2014, and Michel-Dansac et al. on Manning friction, and from memory of Chen and
  Noelle 2017 and of Delestre et al. 2012, who show Audusse's reconstruction losing the slope's pull where the
  bed falls more across a cell than the water is deep. Both reconstructions are implemented and compared in
  [part 1](../../../.orchestrate/evidence/RIVERS/design-proof/README.md). SWASHES' transcritical case is from memory of its
  parameters and is checked against its own closed form there.
- **Hydraulics, from memory and not re-read:** Manning's relation; the weir relation, a head of 1.5 critical
  depths over a broad sill; the head a hydraulic jump loses; the depth at a free overfall's lip, about 0.71 of
  the critical depth (Chanson, confirmed by search); Horeni's breakup length for a falling sheet, about
  `6 q^0.32` metres for `q` in m²/s (its form confirmed by search, its numbers not); Nezu and Nakagawa's
  turbulent energy near a channel's surface, about 0.65 of the friction velocity squared.
- **The older Thrum designs.** [The dynamics design](../../design/modules/WATER-DYNAMICS.md#finite-fall-moving-receiver-and-continuous-arrival)
  holds two results kept here: a sheet's thickness is its discharge over its speed, and a steady fall on a
  steady pool presses steadily and raises no ring each tick. Its cohorts, ancestry and work ledger are not
  selected, for [the reasons `WATERS` gives](../WATERS/DESIGN.md#judged-from-first-principles).
- **Not read:** the Far Cry 5 water talk (no slides found), any account of Red Dead Redemption 2's or
  Ghost of Tsushima's falls, Peytavie et al. 2019 beyond its abstract, and measurements of a fall's breakup.
  A search for river or waterfall talks at GDC and SIGGRAPH in 2023 to 2026 found none beyond those above.

**For the heavy fall**, read on 27 November 2026 after three attempts at it failed
([record](../../../.orchestrate/evidence/RIVERS/WP11/research.md), which sets apart for each source what it
identifies and what is inferred). That study did not examine footage. Each source is an account or a frame study, read as a
fetched summary unless it says otherwise.

- **Horizon Forbidden West** (Malan's notes again, extracted in full and searched for every mention of a fall,
  mist, spray and particles). PDF page 2 says the talk does not cover "the spectacular waterfalls". Slides 31 to 33
  say a library of baked local water effects "provide all the waterfall impacts". How its falling water and its
  mist are drawn is outside Malan's account.
- **Season: A Letter to the Future**, 2023 ([its VFX artist's account](https://realtimevfx.com/t/how-we-made-waterfall-in-season-a-letter-to-the-future/23420)).
  A fall is several meshes: a water body, a foam layer over it with displaced vertices, "to hide edges", and a
  highlight layer, all masked and none blended. Its foot is many overlapping masked particles and splashes that
  erode. A stylised game, taken for its mechanism and not for the bar.
- **Star Wars Jedi: Fallen Order**, 2019 ([Schreibt's frame study](https://simonschreibt.de/gat/jedi-fallen-order-splishy-splashy/),
  May 2023). A large fall is several textures scrolled over an opaque mesh, a translucent layer over that, and
  vapour on large planes at the foot. A middling one is crossed planes, so that it holds up from the side. Its
  update on **Death Stranding**, which runs on Horizon's engine, finds one texture masked by vertex colours.
- **Read for one fact each:** HAWKED, 2024 (falls are meshes built along a curve, with masks in vertex colours);
  Unity's Glacier sample, 2023 (scrolled foam at a fall's foot); Unreal's stateless emitters, 2024 (a shipped
  tool draws simple particles from a formula of their age, with no state stepped each frame); Ghost of Yōtei,
  2025 (GPU particles that read the water's flow, with nothing on falls).
- **Looked for and not found:** an account of the falls in God of War Ragnarök, Ghost of Tsushima, Avatar:
  Frontiers of Pandora or Tears of the Kingdom, and any shipped game that hides a fall's foot with a marched
  volume.

**WP6 reference study, 29 November 2026.** The middle-gauge recording at `ef466e` has bright threads
travelling over an almost continuous image of the bank. In the low-sun side views on Metal and Chrome,
the yellow cliff is the largest shape *inside* the fall. Changing thread speed cannot fix that ordering of
shapes. [Middle track](../../../.orchestrate/evidence/RIVERS/WP6-review/ef466e/mid-track/motion.mp4) ·
[Metal side](../../../.orchestrate/evidence/RIVERS/WP6-review/ef466e/gale-low-sun/view-1.png) ·
[Chrome side](../../../.orchestrate/evidence/RIVERS/WP6-review/ef466e/chrome/view-2.png)

- Guerrilla's **Horizon Forbidden West** shows broad light and shaded bodies of falling water against
  the dark rock (PDF p. 2, lower left). At a smaller impact (p. 38), white surface patches break up over
  a much wider patch of pale water, with clear water between the patches at its perimeter. Use those
  relationships at the island's scale. Malan describes a local surface deformation for the impact.
  The slides do not identify a shader for the falling water. [Guerrilla's water presentation](https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-Water-Malan.pdf#page=38)
- The **Season** artist separates a coarse displaced foam silhouette from the finer markings travelling
  inside it, varies instances and reduces displacement with mesh detail at distance. That separation lets
  the side silhouette and front motion survive independently. Thrum gets their speed from the prepared
  path. [Season production breakdown](https://realtimevfx.com/t/how-we-made-waterfall-in-season-a-letter-to-the-future/23420)
- The **Snoqualmie Falls** real-time study (2026) shows why a smooth column still gives itself away from
  the side. Overlapping, displaced water breaks up its outline. The artist builds the crest into the
  approach and shapes the outflow around the impact, limiting overlapping particles there. Thrum can
  use a changing cross-section and the receiver's own foam stocks for these jobs. This is a technique
  study. Horizon supplies the shipped visual bar. [Artist's breakdown](https://realtimevfx.com/t/realistic-waterfall-based-on-snoqualmie-falls/31632)

**What shipped games build, revisited after the side-view trials.** These production accounts distinguish the
falling body, the airborne water and the receiving surface.

- In *Hogwarts Legacy* (2023), Thomas Van Nuffel's flow-authoring tool produced direction, vorticity and
  placement data and generated mesh particles for waterfalls and rapids. James Watt identifies a waterfall
  mesh generator and shader in his reel breakdown. This is a precedent for deriving several pieces of a
  fall from flow data. The authors do not specify each particle's shape or its GPU time.
  [Foundational water tech](https://thomasvn.artstation.com/projects/zxEO0w) · [Watt's breakdown](https://www.gamevfxartist.com/blog/2022/11/20/hogwarts-legacy)
- For Goddess Falls in *God of War Ragnarök* (2022), Nick Vigna describes refining the waterfall meshes and
  shader alongside Nick Rudolph's effects and the environment team's work. In Guerrilla's *Horizon Forbidden
  West*, compare the rock dividing the bright descents on PDF p. 2 with the broken white surface over a
  broader pale pool on p. 38 (slide 32). Guerrilla identifies a local baked surface effect at the impact.
  Use Horizon for the whole image. Its bank view does not establish how the falling geometry was made.
  [Goddess Falls artist credit](https://nickvigna.artstation.com/projects/2qPg2y) · [Guerrilla's images and impact method](https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-Water-Malan.pdf#page=38)
- In *Enshrouded*'s shipped *Wake of the Water* update (2025), Keen scatters VFX spawn points on falls and
  at the splash below. Its foam material uses wrapped diffuse lighting, with foam amount and Fresnel
  controlling opacity. Its water surface buffer runs at half horizontal resolution at 1440p. *Season*'s
  artist puts vertices where foam deforms the silhouette, reduces displacement with mesh LOD and erodes
  overlapping masked splash particles. These are concrete controls on shading area, vertices and blended
  overlap. Neither source gives a transferable millisecond price for a middle fall.
  [Keen, Surface Shading and Water VFX](https://static.graphicsprogrammingconference.com/public/2025/talks/water-simulation-rendering-in-enshrouded/Mantler-Koenen-water-simulation-rendering-in-enshrouded.pdf) · [Season's waterfall breakdown](https://realtimevfx.com/t/how-we-made-waterfall-in-season-a-letter-to-the-future/23420)

**WP6 decision after the 29 November closed-packet trials.** The retained Metal and Chrome takes show broad
horizontal cuts in the descent. At 3.52 s on Metal and 3.53 s on Chrome, thinning spray exposes the underside
of the middle strand. Tapering opened holes, rolling broke the path-envelope test even where face depth was
correct, and moving the surveyed shoulder took the brink outside the map's accepted footprint. A longer-lived
plume only delayed the reveal. [Builder's paired trials and survey](../../../.orchestrate/evidence/RIVERS/WP6/shoulder-session.md)

| Source | Production evidence and its use here |
|---|---|
| *The Last of Us Part II* | For the museum, Kristal Nembhard describes combining a modeled water mesh and shader with placed waterfall effects. Quinn Kazamaki describes a waterfall particle shader that moves from transmitting water through opaque froth to mist. Use those three appearances across the turn, descent and impact. [Museum waterfall](https://kristalnembhard.artstation.com/projects/0nXNzy) · [Kazamaki, Water Effects interview](https://80.lv/articles/how-naughty-dog-created-the-immersive-world-of-the-last-of-us-part-ii) |
| *Uncharted 4* | Raymond Popka describes packing flow direction, intensity and wave height for rivers, correcting simulated flow by drawing curves and exporting normals and alpha. This supports authoring the flow across the approach and lip. The interview describes river surfaces. [Naughty Dog production interview](https://www.sidefx.com/community/fx-adventures-in-uncharted-4-a-thiefs-end/) |
| *Horizon Forbidden West* | On PDF p. 2 rock divides broad, shaded descents. On p. 38 broken patches of foam spread over a much wider disturbed surface. Malan attributes the impacts to localized baked water effects and explicitly leaves the descending water out of the talk. Use the two views for the whole-look bar and give Thrum's receiver its own animation. [Guerrilla, pp. 2 and 38](https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-Water-Malan.pdf#page=38) |
| *Ghost of Tsushima* | Tyler Smith's waterfall shots document shaping cliffs and arranging rocks around the water. Sucker Punch describes particles that read the flow sufficiently for leaves to travel over falls. The useful cues are a fall shaped by its banks and motion continuous across the lip. The authors give no waterfall material recipe. [Terrain artist's waterfall shots](https://tsmith3d.artstation.com/projects/48NPak) · [Sucker Punch VFX account](https://blog.playstation.com/2021/01/12/how-stunning-visual-effects-bring-ghost-of-tsushima-to-life/) |
| *Red Dead Redemption 2* | Cumberland Falls is a reference for how much of the river, rock and landing a player sees together. Rockstar documents waterfall lighting fixes. Neither the footage nor the release notes establish a mesh, particle technique or per-fall cost. [Cumberland Falls game footage](https://www.youtube.com/watch?v=1sJhuaSBfhI) · [Rockstar title update 1.14](https://support.rockstargames.com/articles/78njjHNb0mFdpy2mIJcqJU/red-dead-redemption-2-title-update-1-14-notes-ps4-xbox-one-pc-stadia) |
| Published real-time techniques | *Season*'s VFX artist describes a low-density body, masked displaced foam, a stretched vertical UV for apparent acceleration, mesh LOD and eroding splash particles. Lazzaro's 2026 Snoqualmie study exposes the side silhouette and treats outflow as part of the effect. Use these local, bounded draws with Thrum's water lighting. [Shipped Season breakdown](https://realtimevfx.com/t/how-we-made-waterfall-in-season-a-letter-to-the-future/23420) · [Snoqualmie real-time study](https://realtimevfx.com/t/realistic-waterfall-based-on-snoqualmie-falls/31632) |

**Selection after the joined-sheet takes, 30 November.** Matching the strip edges at the surveyed corner
closed the hole. From the flank, the upstream ripples still stopped at exposed ground. As spray lifted,
the face showed vertical joins and a straight underside above the boil. Replace the joined faces with
one mesh that draws the last stretch of visible river and curls over the rock. Its thin upper water
transmits the rock. Accelerating streaks broaden into torn whitewater, then disappear at different depths
in layered spray, mist and outward-moving foam. [Paired verdicts and frames](../../../.orchestrate/evidence/RIVERS/WP6/joined-sheet/EVALUATOR.md)
[Candidate](#middle-gauge-geometry) · [Cost account](#cost-account)

**Selection after WP13's diagnostic and trial, 7 December.** WP13 (`90ba26415` and single trial
`6b3937d8e` on `park/rivers-wp13-trial`) isolated why both flank views still failed on Metal and
hardware Chrome ([handoff](../../../.orchestrate/evidence/RIVERS/WP6-handoff.md)). Moving the wet-approach
marker into `surface_vertex_geometry.wgsl` restored winning approach depth across all 29 Metal and 35
Chrome shelf pixels, and immediately exposed a flat overhanging lip plate because the approach remained a
plan-view strip interpolated horizontally out to the turn while the airborne sheet emitted its own cubic
from a separate root and elbow. Moving the outer airborne vertices sideways by up to 0.24 m shifted the
flank boundary by at most two pixels because the sheet's outer raster edge still terminated in open air
in front of the slope rather than behind opaque bank or flank rock (*Ghost of Tsushima*'s rock-framed
falls; *The Last of Us Part II*'s museum water mesh framed by rock and placed effects). A horizontal foam
shelf also persisted at contact, unseparated between the airborne receiver-clearance fade and the pool's
local churn patches. Authorize one bounded post-WP13 candidate built on one shared 3D geometric
transition sampled by both the chart-material approach and the airborne sheet, outer lateral seams tucked
behind opaque bank or flank rock along the actual bank-to-flank track, and spray-lull separation of
airborne coverage from pool foam, judged at the owner's plausible shipped-game bar with a hard stop after
at most one bounded repair round.

**Park decision after the post-WP13 candidate, 8 December.** Both the post-WP13 shared-transition,
rock-occluded candidate (`15ddd6fcc`) and its one repair round (`9ec30d6ac`, retained unmerged on
`park/rivers-wp6-post-wp13` and `build/rivers-d8`) were rejected by clean-context WP6.14 evaluation on
M3 Max Metal and hardware Chrome ([handoff](../../../.orchestrate/evidence/RIVERS/WP6-handoff.md)): a
bright crest/lip crease between the post-gather approach and pre-gather airborne sheet, a pinched central
fold seam across the staggered lip corner, and a stippled/gapped lower base contact persisted. Under the
08 Dec lead decision within [the forest valley showcase goal](../../design/NEXT-GOAL-FOREST-SHOWCASE.md),
which asks for a small river flowing through the scene and not a waterfall, `WP6` and `WP11` are parked
with a reopen condition of a fresh approach after the showcase ships, resuming from
`park/rivers-wp6-post-wp13` and the WP6 handoff, while `WP7` qualifies the delivered river slice without
the waterfall.

### Judged from first principles

| Inherited choice | Verdict | Why |
|---|---|---|
| A river is a chart: a prepared level and current in the map (`WATERS`) | **Keep** | It is what Uncharted 4, Horizon and Fluid Flux's baked rivers ship, it is the same on every machine, and it exists far from the camera |
| The flow comes from a steady shallow-water solve of the game's ground (the brief) | **Keep** | A pool level behind its sill, a jump below a ledge and water that splits round a rock all follow from the ground. A painted flow knows none of them |
| A reach keeps its prepared flow whatever its source's level (`WATERS`) | **Change** | Over a lake's range of 0.6 m an outlet's discharge changes 80 times, and a flow prepared at the middle is 63% too little at one end and 30 times too much at the other (part 3). The river is solved at several levels and the map reads between them |
| The flow's roughness is a gain on the wind's shortest cascades (`WATERS`) | **Change** | A gain of at most 1 on waves the wind makes gives a stream no ripples in a calm or under shelter, which is where streams are. The flow makes its own waves: two wave layers the wind does not fill, at a gain the flow sets |
| Foam is born from the height a chart's flow loses (`WATERS`) | **Keep**, made exact | Bed friction roughens the water and whitens it only on a steep chute. What whitens it is head lost in jumps, ledges and the wakes of rocks. The chart's loss is that power |
| A fall is a sheet with the water's optics and pattern, and a plunge of impulses and births (`WATERS`) | **Keep**, with the pattern carried by the falling water itself | A fall's motion is known in closed form, so its pattern needs no cross-fade |
| One mean current for an interaction window (`WATERS`, left to this module to judge) | **Change** | Rings in a pool beside a riffle slide 4.7 m in 5 s (part 7). No one current serves a pool and a riffle that both hold waves, however it is weighted: each set is 3.25 m off after 5 s (part 9). The step carries at a few currents and each cell blends the two that bracket its own |
| Live shallow water near the camera (Crimson Desert, Fluid Flux, the water decision) | **Not selected** | It pays every tick for a flow that does not change, differs between devices, ends at its window and needs a GPU to answer a float. A live solver would write the same map, so it can come later |

### The candidates, decided against the cues

| Cue | Candidate | Verdict |
|---|---|---|
| R1 | A spline with a width, a level and a speed | Fails: no pool, no narrows that follow the ground, no dry hollow |
| R1 | Routing by steepest descent with a depth from Manning at each cell | Fails a pool, which is level whatever the bed under it does, and a jump |
| R1 | An offline particle simulation, as Uncharted 4 and Horizon use | Right, and needs a fluid pipeline and artists to clean its output. Not selected |
| R1 | **The steady state of the 2D shallow-water equations with Manning friction over the map's bed** | **Selected** |
| R2 | The wind's cascades at a gain | Fails a calm |
| R2 | Baked standing-wave volumes placed at rocks (Horizon) | Not selected: placed apart from the flow, at one discharge |
| R2 | **Relief the solve resolves, and two flow bands carried by the current at a gain from the bed's friction** | **Selected** |
| R5 | A card with a scrolling texture | Fails: one speed from lip to foot |
| R5 | Stepped particles for the whole discharge | The prepared path already gives each parcel's position at presentation time. |
| R5 | **Flow-mapped sheet with displaced foam, local GPU spray and an animated receiver** | **Selected**. [The visible sheet](#middle-gauge-geometry) joins the wet lip to the displayed pool. [The plunge](#the-plunge) supplies foam and waves. |
| R5, a heavy fall | A fourth tuning of the one sheet | Fails: three passes left the curtain and the hard ends ([the heavy fall](#the-heavy-fall-at-the-highest-gauge)) |
| R5, a heavy fall | A simulated particle system for the falling water (Jedi's small streams) | Needs state stepped each frame and an owner the engine does not have, and a pause and a capture's time would need rules of their own. Not selected |
| R5, a heavy fall | A baked simulation played back (Horizon's impacts) | Needs a fluid pipeline and an asset for each fall and each discharge, and does not answer the gauge. Not selected |
| R5, a heavy fall | Mist as a medium in the air | The weather's, and late. No account read hides a foot with one: they use planes and particles at the foot. Not selected, and still the owner's |
| R5, a heavy fall | **Layers about the sheet, white water lit as foam, no end above the pool, and spray at the foot, each a function of the fall record, the time and the plunge line (Season's layers and particles, Jedi's body, layer and vapour)** | **Selected** |
| R6 | One flow, its level raised by the chart's stage | Fails part 3 |
| R6 | A live solve of the reach | Not selected, as above |
| R6 | **Flow samples a gauge reads between** | **Selected** |

## Mechanisms

### What a river is in the one water

| Part of [the system](../WATERS/DESIGN.md#one-water-in-four-parts) | What a river adds | Its state |
|---|---|---|
| The map | Charts a solve writes, each with one or more flow samples; brink ends; fall records | Content, with one number a game moves: the gauge |
| Waves | Two flow bands, at gains the charts hold | A function of time, as the cascades are |
| Material | Births from the chart's loss and at a fall's plunge | `WATERS`' foam stocks |
| Optics | The fall's sheet, which uses the water's light and pattern | None |

A **river** is everything one solve writes: its charts, its falls and its gauge. A **reach** is one of its
charts. Nothing here draws a river's surface, answers a query on it or moves its foam: `WATERS` does, as for any
chart.

### The solve

**What is solved.** The steady state of the depth-averaged shallow-water equations, with Manning friction, over
the map's bed inside a rectangle the game declares, at the bed's cell size. The unknowns in each cell are depth
and discharge in two directions. The inputs are the bed, the sources, the bodies the water may reach, Manning's
`n` (one value, or a grid) and the river's flow samples.

- **Sources.** A **spring** is a place and a discharge. A **source body** is a basin or another river's chart: the
  solve holds that body's level along the source end and the flow that leaves is the solve's own, so an outlet's
  discharge follows from its sill.
- **Mouths.** Water that reaches a declared sea, basin or chart leaves the solve there, against that body's level
  at the low end of its stage's range, so a chart reaches down to its mouth's lowest level as
  [the map requires](../WATERS/DESIGN.md#the-water-map). A higher stage drowns the lower reach through the map's
  backwater, which is `WATERS`'.

**The scheme's properties.** These are what the items hold the solver to; how it meets them is the builder's.

1. *Finite volumes with a Riemann flux*, so discharge is conserved to rounding and a jump is captured where
   momentum puts it.
2. *Still water stays still*, over any bed and round dry ground, to rounding. A pool with no inflow is level.
3. *Depth is never negative*, and a cell may wet and dry.
4. *A thin sheet on steep ground runs at its normal depth.* Audusse's reconstruction loses half the slope's pull
   where the bed falls more across a cell than the water is deep, and stands 23% too deep; Chen and Noelle's
   stands 1% to 5% too deep (part 1d). A reconstruction with that property is required.
5. *Friction is taken at the state it balances.* Taken at the new discharge inside a pseudo-time step it shifts
   the steady state with the step; linearised about the old one it does not (part 1).
6. *Deterministic:* f64, a fixed order of sums, the same bytes for any thread count.

The order in space is the builder's. The reproduction is first order, and stands a fast reach on a slope 6% too
deep at 0.25 m cells and 3% at 0.125 m (part 1c); WP1.2 holds the solver to no worse. A second-order
reconstruction is the designed remedy if a steep reach on the island shows it.

**Reaching the steady state.** The solve marches in pseudo-time, each cell at its own step, from pools filled to
their sills, until the level's rate and the imbalance of discharge between sections fall under the profile's
tolerances. It works only on wet cells and their neighbours, so its cost follows the water and not the
rectangle. It reports its steps, cell updates, time and residual. A solve that does not converge inside its step
budget writes nothing and says so by name.

**What a solve refuses**, by name and place: water that reaches the rectangle's edge; a source on ground with no
way down to a declared body; a source body whose level, anywhere in its range, lies below the outlet's sill. It
reports each stretch narrower than four cells, where a channel is not resolved.

### Falls inside the solve

A **brink** is a run of cell faces where the bed, followed downhill, drops at least the profile's least fall
(0.75 m) at a slope steeper than the profile's steepest chart slope (1.5). It is a property of the bed alone, so
a river has the same brinks at every flow sample. A lower or gentler drop stays in the chart, as a chute with a
jump below it.

At a brink the water above leaves freely, as at a free overfall: the brink's faces pass the flow at its critical
depth where the flow above is slow, and as it arrives where it is fast, and the solve sees no water beyond them.
The last cell above then stands near the critical depth (1.06 to 1.15 of it in part 4). A lower dry cell in
place of that face draws it down to 0.22 of the critical depth, and a sheet launched from it would be thrown
3.2 times too far. The sheet's **launch** is the lip's: 0.715 of the critical depth where the flow above is
slow, the flow's own depth where it is fast, at the speed that carries the face's discharge. Each face's
discharge is carried down the **path** from its lip and enters the solve again where the path lands, with its
horizontal momentum.

The path is the free path of the water from the lip, launched at the lip's speed along the chart's current
there, wherever that clears the rock; where the rock stands in its way the path follows the rock's face. It lands on a declared body,
or on ground gentler than the steepest chart slope, where a new reach begins. So discharge is the same above and
below a fall, a river is cut into reaches at its falls, and the **face**, the rock the water falls past from the
brink down to the shore margin of the water below, is in no body.

**The water below stands to the rock.** Planner's decision, 27 November 2026, on WP6's question. A fall cuts the
flow, and not the still water under it. A plunge pool is deepest at the foot of its cliff, so the receiving
water's level stands above the bottom of the rock, and that ground is the receiving body's, as any ground under
its level is. The body's water lies there at the level it has at the foot, with its joins and backwater, and
its waterline is where that level meets the rock, as on a bank. The rock above that line is a bank too: it is
the body's [shore margin](../WATERS/DESIGN.md#the-water-map), up to the profile's margin height over the level,
with the negative depth the map gives any margin, so a wave on the pool washes the rock as it washes a shore.
The margin stops at the brink's cells, which are the upper reach's whatever stands below them. The face is the
rock above the margin: this is the ground [ruling 1](../ARCHITECTURE.md#seam-rulings-for-rivers) leaves in no
body. So down the rock the map answers the upper reach on the lip, no body on the face, the receiving body on
its margin, and the receiving body's water from the waterline to the foot, its depth the level less the bed all
the way and so without a step. It holds whichever body receives the fall:

- *A sea or a basin* takes the foot by its own fill. A brink is an end of its chart, so the fill may reach it
  from below, and preparation's refusal of a basin that reaches a chart away from an end does not apply there.
- *A reach*, whether the one the fall starts or a chart the river declares. To the reach below, the ground
  under a brink is bed like any other: its still water backs onto the foot, and those cells are in its
  footprint with the rest of its water. Its bank there is the rock above its level, with its shore margin on
  it. Where the rock is too narrow to hold that bank, as on the island, where it is one bed cell wide, the
  brink's own cells bank it: they hold the upper reach's water and none of the lower's water or margin.

The upper reach is as it was. Its footprint ends at the brink, its row there is its own with no mix, and no
water passes a brink's faces except down the path. The record's path still runs to the ground, and where it
meets the receiving level is found as the game runs ([the plunge](#the-plunge)). That meeting is now always on
the receiving body's water: out in the pool where the water is thrown clear, and on the rock's waterline where
it runs down the face.

**A drowned fall is not built.** A fall is drowned when the water at its foot can stand as high as the bed of
its lip. What decides that is the level the map itself gives at the foot, at its highest over the range of
everything that sets it: the receiving body's own stage, the gauge of the river it belongs to, and the stage of
a body it joins, whose [backwater](../WATERS/DESIGN.md#the-water-map) the map carries up a reach. The map's
preparation makes that one comparison for every fall and refuses a drowned one by name. It is the same test
for a sea, a basin and a reach, because it reads the map's level and never asks the body's kind. So a fall into
a short reach that drains to a lake is refused when the lake's highest stage backs that reach up to the lip,
though the lip stands clear at the lake's lowest.

The highest level is the highest anywhere in those ranges, and not the higher of the levels at their ends,
because the map's level at a foot need not rise with the stage that sets it. Near a mouth the map's join
gives the joined body's level more weight as it nears the reach's own, so a rising lake can first lift the
level at the foot of a short reach and then draw it down towards the lake's. A fall whose lip that level covers
only at a stage inside the lake's range, and clears at the lake's lowest and at its highest, is drowned and is
refused. How preparation finds the highest level is the builder's choice.

The rule this replaces left all the ground below a brink in no body. On the island the pool then began at the
lower reach's first row of cells, 1.6 m to 2.1 m deep, with rock under its own level drawn dry behind it: a
straight waterline a cell out from the cliff, and at the middle gauge every path passed 0.02 m to 0.56 m under
the pool's level before it met water ([WP6's handoff](../../../.orchestrate/evidence/RIVERS/WP6-handoff.md)). A dry
shelf authored under the fall was the other remedy, and is refused: it would hide the edge on the island and
leave it in every other game's plunge pool, and a fall onto a shelf has no plunge, so no boil and no rings.

### What a solve writes

For each reach, a chart as [the map defines one](../WATERS/DESIGN.md#the-water-map), holding for each flow sample:

- **Level**, over the whole footprint. In a cell the sample leaves dry it lies under the bed: it is the level of
  the nearest wet cell where that is under the cell's bed, as on a bank, so the waterline is where the surface
  meets the ground; and where that level is over the bed, as in a hollow the water has not reached, or the
  sample wets no cell of the reach, it is held a margin under the bed. A dry cell is never water, whatever
  stands beside it.
- **Current**, the discharge over the depth; none in a dry cell.
- **Wetting gauge**, where the river has a higher sample: the gauge at which the cell first holds water on
  the way to that sample ([below](#a-river-answers-its-source)). The solve finds it, reach by reach from the
  river's sources down, because it knows where each reach's water enters.
- **Loss**: the whitewater power, in watts for each square metre of surface ([below](#whitewater-from-the-flow)).
- **Flow gains**: one for each flow band ([below](#the-flows-own-waves)).

And once for the reach: its **footprint**, the cells any sample wets, grown by a margin of cells whose bed
stands above the level beside them, so a dry cell whose bed is below that level is in the footprint only if
some sample wets it, and below a brink that margin is the rock above the reach's level, and where the rock
is too narrow to hold it the footprint stops at the brink's cells, which bank it and stay the upper reach's
alone ([above](#falls-inside-the-solve)); its **ends**, each a source end, a mouth
or a **brink end**; its join lengths; and the **gauge level** of each sample.

For each fall, a **fall record**: along its lip, for each sample, the path as a line of points with the time the
water takes to reach each, the discharge for each metre of lip, and the launch depth and speed; the reach above and the
body below; and stable IDs for its segments.

The river file holds the loss in watts a square metre. It is handed to the map's chart in the units that chart
documents ([`WATERS` WP9.6](../WATERS/DONE.json)); its meaning is fixed here.

### One surveyed reach (WP16)

The valley's controlled comparison at 7f67d5af3 identified missing registration. With 0.49 m/s
prescribed current and 0.72 m/s wind, registration changed band evaluation from 0/120 to 120/120.
That shows the path runs. Direction and quality still need the WP17 videos.

Use the existing public map path for authored data. Show a game replacing the example arrays at
preparation. Supply the surveyed Bed and a zero-stage Chart with footprint and ends. At bed centres
in row order give absolute levels in metres, world X/Z velocity in m/s and loss in W/m² (zero for
the quiet control). Keep dry levels below bed and dry currents and gains zero. Install FlowBands.
For wet cells use Profile::chop_gains with water depth, speed and Manning roughness, setting band_rms
from the square roots of FlowBands::variances(). Authored gains can occupy the same two channels.
Use the identical grids for the first FlowSample in ChartSamples, empty wetting, gauges [0.0] and
Gauge::Stage fixed at zero. Call Map::add_river before Water::mapped. Keep wind through set_forcing
and advance water time. The ordinary map validates and owns the rows. No solve or file round trip.

Expose a typed, nonfatal explanation in the SDK beside the water report. Identify the affected
chart and recovery (register via Map::add_river when missing), including a map with bands and no
registered reach. Preserve plain Charts for intentional use. Separate registration, enabled bands,
local wet support and gains before and after the depth limit from clock advancement and whether
this submission ran the bands. A held clock can still evaluate. A cadence skip can reuse valid
waves. Use river_of and the map's own gain reads on request, and the existing submission's time
and evaluation state. No per-frame grid scan, GPU readback, repeated log or extra dispatch.

### A river answers its source

A river has one **gauge**: the level at its source end. For a river with a source body the gauge is that body's
level, its stage included. For a spring-fed river it is the river's own stage, which the game sets inside the
range the solve reports.

The river is solved once for each **flow sample**: for a source body, at levels across its stage's range no more
than 0.3 m apart; for springs, at the discharges the game declares. Each sample records its gauge level. At any
moment every chart row of the river (level, current, loss and gains) and every fall record is the mix, linear in
the gauge, of the two samples whose gauge levels bracket it, in every cell both samples wet.

**Where the two samples differ in what is wet**, a cell holds water only from its **wetting gauge**, and
water spreads from where it is. Preparation floods outward in order of gauge from two kinds of place:

- every cell the lower sample wets, from the lower sample's gauge;
- every **inflow place** the upper sample feeds and the lower leaves dry, from the gauge its inflow starts:
  the cell where a spring enters, from the lower sample's gauge, since its discharge rises from nothing
  there; and the cells where water arrives from the reach above, where a fall's path lands or at an end two
  reaches share, from the wetting gauge of the cell above that feeds them. A river's reaches are flooded
  from its sources down, so that gauge is known before the reach below is flooded, and every chart reads
  the one gauge.

A wet cell passes water to a neighbour that the upper sample wets at the least gauge at which its own level
stands at or over that neighbour's bed: at once to a neighbour downhill, and to a bank, a notch or a ridge
when its level has risen that far. A cell's wetting gauge is the least gauge at which any neighbour passes
it water. A cell the upper sample wets that no neighbour's level ever tops, because the water climbs to it
by its speed, takes the wetting gauge of the neighbour the upper sample's flow enters it from. Below its
wetting gauge a cell has no water, no wave support and no shore margin, and the level the map gives there
lies under its bed. From its wetting gauge to the upper sample its level runs linearly from its bed to the
upper sample's level, and its current, loss and gains from nothing to the upper sample's.

What follows from the rule:

- **A bank** beside water both samples hold wets where that water's mixed level meets its bed, and from
  there rises with it, so the waterline moves up a bank as it did.
- **A hollow behind a ridge** waits for the ridge. It is dry until the water beside the ridge tops the
  ridge's lowest point, and then fills from its bed as a level pool.
- **A reach the lower sample leaves dry** is dry until the lip above it runs, and from that gauge is wet
  from its landing down, deepening from nothing. A part of a fall that only the upper sample runs gives
  nothing below its lip cell's wetting gauge; from there its discharge and launch depth rise linearly from
  nothing, along the upper sample's path at the upper sample's launch speed. So a sheet never pours onto a
  dry reach, and no reach is wet under a dry lip.
- A cell the lower sample wets and the upper leaves dry dries where its mixed level meets its bed.

[Part 8](../../../.orchestrate/evidence/RIVERS/design-proof/README.md) runs the first design review's case, a channel beside
a hollow behind a ridge with a notch. The first design's rule, a dry cell at the nearest wet level, puts
0.80 m of water in the hollow at the low sample. With wetting gauges the hollow is dry until the notch wets
at a quarter of the way between the samples, and the wet cells are those of a quasi-static flood at every
gauge tried, each joined to the channel.

[Part 10](../../../.orchestrate/evidence/RIVERS/design-proof/README.md) runs the second review's case and the rule as it
now stands. A sloping reach between two falls, dry in the lower sample, has no wet cell to flood from, and
a flood seeded from the lower sample's water alone gives none of its 32 cells a gauge. Seeded where the
fall lands, at the gauge the lip above wets (0.30 of the way), all 32 take that gauge: the reach is dry
below it, wet and joined to its landing at every gauge above, 0.029 m deep at the half-way gauge, and the
upper sample's to rounding at the upper sample. Part 8's case gives the same gauges and wet cells as
before, and the hollow fills level. In a dry reach that ends in a pool, a hollow behind a ridge stays dry
until the pool tops the ridge's notch, at 0.65. A branch 2 m above a wet channel wets from its own landing
at its lip's gauge; by the first revision's rule, the crossing of a cell's own two stored levels, it would
have waited until 0.98, and a ridge in a dry reach would have wetted with the pool beside it 0.075 m under
its bed. A run that climbs a rise by its speed is reached through the neighbour that feeds it.

The mix is the map's, in `thrum-water-model` and in WGSL alike, so every reader has it and no reader sees a
river the query does not ([ruling 2](../ARCHITECTURE.md#seam-rulings-for-rivers)). A chart with one sample is
exactly `WATERS`' chart, and its stage adds to its level as before.

Part 3: between samples 0.3 m apart the mixed row is within 5.6 mm in depth and 19% in speed of a solve at that
level; 0.15 m apart, 2.6 mm and 10%. Declared approximations: the mix is not itself a steady flow, so between
samples discharge is not quite the same through every section; a cell that waits for its connection fills
linearly from its wetting gauge, not at the rate its inflow would give; a reach that starts to run is wet
along its whole length at once, and a pool on it fills as the gauge rises, where a steady flow would have it
full from the first trickle; a cell reached by the water's speed wets with the cell that feeds it, which may
be early; and the whole river answers at once.
A rise does not travel. A prepared travel time for each cell, read against a short record of the gauge, would make it
travel with no change to a reader, and is not built.

### The flow's own waves

**Relief.** Whatever the solve resolves is in the chart's level and stands still: the draw-down over a sill, the
chute between two rocks, the rise in front of a rock (0.12 m where the water runs at 1.1 m/s, part 6), the step of a jump. It is drawn,
lit and queried as level, by `WATERS`.

**Flow bands.** Two more wave layers in the world's one field, beside the wind's three cascades and of their
kind: periodic patches of 256², near 3 m and 13 m long, each a band of an isotropic spectrum, evolved to the
frame's time by its own dispersion on the cascades' whole-number loop, with slope and Jacobian moments in its
mips. The wind does not fill them and their power never changes. They are carried by the current as the
cascades are, by `WATERS`' two cross-faded samples, so a ripple heading upstream at the water's own speed stands
still over the bed and the rest run down.

**Their gain is the flow's.** Bed friction is what stirs a river's surface. Where the depth is `d` and the
friction slope `S = n² u² / d^(4/3)`, the chop's rms height is

`η = c · d · min(S, S_cap)`, with `c = 2` in the first profile and `S_cap = 0.6 / (4c)`.

So the roughness is the share of the depth that the friction slope is: with no speed there is none, and no gain
is tuned by hand. The cap is where the chop's significant height, four times its rms, meets
[`WATERS`' depth limit](../WATERS/DESIGN.md#waves-on-a-body-gains) of 0.6 of the depth. The height is split
between the two bands by depth: all in the short band at 0.15 m and shallower, all in the long one at 1 m and
deeper, by the logarithm of the depth between. Each band's gain is its share over the band's own rms height.
Part 2: 7.7 mm in a riffle 0.14 m deep at 1.1 m/s, 0.1 mm in a pool, 14.7 mm in a chute at its cap.

A flow band is a wave layer in every rule `WATERS` has for one: the surface's vertices and pixels, the slope
covariance that sets roughness and glitter, the depth limit and the swash at a bank, the query, the Jacobian the
foam's births read, the caustic field and the lens test. A body that is not a river has no flow gain. The
wind's layers stay on a river at the gains its fetch gives.

**What a game reads.** [`WATERS`' query](../WATERS/DESIGN.md#bodies-and-the-query) answers the flow bands as it
answers a cascade: from the frame's evaluation, at the mip the point's footprint chooses, at the chart's gains
at the point, with the current's carriage applied as the field is read, and brought from the frame's `t` to
the point's use tick by their rate of change. So a float in a windless riffle rides the chop drawn under it,
and a hull wider than a band's waves does not feel that band. WP5.10 holds the dispatch to the model's bands
(WP3.5) read the same way, at the tolerance `WATERS` WP5.1's test states for a cascade. A declared approximation,
`WATERS`' own for anything brought forward in time: the short band's strongest wave, 0.75 m long, passes a
fixed point in a 1.1 m/s current at up to 18 rad/s, so brought two ticks forward it is misstated by up to a
fifth of its height, which is millimetres. The band's shortest waves are not followed to the phase, and hold
little of its height.

**The query's demand.** That needs the bands evaluated at the `t` of the frame that answers, and the bands'
producer is one a cadence may skip. A skipped producer leaves the field it last wrote, which the display
carries forward by its rate of change with its slopes held. A game must not read that: at a crest the held
rate is nothing, so one tick on the carried wave still has its whole height, where the 18 rad/s wave above
has 95.5% of it and is falling, and brought on to the use tick the two answers part further. So the producer
runs on a frame when either reader asks:

- **the display**, at the bands' cadence, while a chart that holds a flow gain is inside a view's reach;
- **the query**, on every frame whose dispatch holds a posted point over a chart that holds a flow gain,
  whatever the cadence and wherever the camera is. The scene decides it on the CPU from the tick page's
  points, before `simulate`. Its test may ask when it need not, as a point anywhere in such a chart's
  rectangle does, and never fails to ask.

The producer writes the whole field from `t` alone and runs before the dispatch, so every dispatch that reads
a flow band reads it as evaluated at its own frame's `t`. An answer is then the same to the bit at any cadence
and with the camera anywhere, the river out of every view included, and WP5.6 holds the mailbox to that. There
is still one field: an evaluation the query asked for is the display's newest too, and the display carries on
from it. What a lower cadence saves is the frames no dispatch needs: all of those it skips while no posted
point is on a river, and the repeat frames between ticks while one is. It is `EFFECT-GRAPH`'s
[skippable pass](../EFFECT-GRAPH/DESIGN.md#cadence), which runs or not by a runtime value, so nothing is asked
of that module.

`c` is the one constant of the look. It starts at 2, between the turbulent energy at a channel's surface (0.65)
and a bed of cobbles, and is tuned once against R2's inspection, between 1 and 4.

### River Bend in motion (WP17)

Use the survey through WP16. Track the advected ripple crests relative to fixed rocks. Compare
advancing and held water time with camera, Sun, exposure and foliage held. If breakup boils in
place, isolate wind from current and check the sign and scale of the two carried samples against
local velocity. Restore downstream travel through the existing phase offsets and crossfade.
Retain resolved short slopes in the shallows and the quieter pool through the two depth-dependent
gains and footprint filtering. Keep wave energy shared with queries. Use the existing two layers
and fetches. A uniform roughness increase hides both the direction and the bank.

Use the [same replay as WATERS](../WATERS/DESIGN.md#river-bend-mirrors-wp49).
Judge the first four seconds of the Godot clip for the shifting bright centre between dark
banks, the Thrum still for the rejected smooth image and Red Dead Redemption 2 for running water.
The prototype's wind is art-directed. For WATERS WP49 and RIVERS WP17, retain player-speed
videos on Mac Metal and hardware Chrome WebGPU with presentation timestamps for every submitted
frame. Before crops or diagnostics, the independent reviewer compares each complete take with
the four-second Godot opening at game size, full frame. Either play both at 1× or review every
submitted frame and every frame of the opening in presentation timestamp order. Record the
method and its limits. Samples alone cannot show continuous travel, freezing or pulsing.
Record revision, preset, resolution, water times, shallow and pool positions, depths, currents,
gains and downstream screen direction. Compare frame and water pass times with registration
off/on under the project's tripwires. Counts and pixel changes alone cannot pass the look.

### Whitewater from the flow

The solve keeps an energy account. In each cell the head the flow loses, times its discharge, is the power it
gives up there; part 2 closes it within 0.3% against the discharge times the head between the ends. That power
has two parts: bed friction's, and the rest, which is lost in jumps, at ledges and in the wakes of rocks. The
chart's **loss** is the power that breaks the surface:

`W = ρ g · ( max(0, lost − friction's) + |q| · max(0, S − S_cap) )`

The first term is the head lost beyond friction. The second is friction's own power beyond what the chop can
hold, which is what whitens a steep chute. Part 2: 529 W/m² at a 0.4 m ledge and the jump below it, 66 W/m² down
a chute of 12%, under 7 W/m² everywhere else. Part 6: 80% of the head lost beyond friction is lost round a rock
and below a narrows, in 34% of the wet cells.

**Births.** Where a chart has loss, `WATERS`' foam is born at the bounded rate `dc/dt = r (1 − c)` with `r` in
proportion to `W`, by the constant the shallows' births use for the power the depth limit takes, so one water
type foams alike on a beach and below a ledge. The breaking transition and the cap on the rate bound the power
available to both film and submerged air. Convert 6.5% of that power to air volume at the same lifting cost as
the [bore and the hull](../WATERS/DESIGN.md#whitewater). The water below a ledge goes pale before it is white.
The stocks, their chain, their carriage by the current
and their look are `WATERS`'. A rock is ground, so its foam is the loss of the flow round it; a post or a hull
standing in the current foams by [`WATERS`' contact births](../WATERS/DESIGN.md#whitewater).

### The fall's sheet

**The crest.** Start with the last wet cross-section of the upper reach. Its depth, width and outgoing
velocity give the tongue a full shoulder where water gathers against the brink. Carry that cross-section
forward from the wet launch tangent, then turn its surface normal and taper its thickness into the shaped
descent. Join the upstream surface continuously. Across the lip, the recorded wet
width and discharge taper the shoulder to the rock on each flank. Let thin parts transmit the rock and catch
a moving glint. A round cap of constant radius across the whole bank would recreate the weir in the review.

**What the water does on the way down**, at a point the water reaches after time `τ` and a drop `z`:

| Quantity | Value | Source |
|---|---|---|
| Speed | `v = √(v₀² + 2 g z)` | Energy; on a face the rock holds it is the same speed, a declared approximation |
| Thickness | `δ = q / v` | Discharge for each metre of lip is kept |
| White share | Rises smoothly from 0 at the lip to 1 at the whitening length `L = k q^m` m of path, `6 q^0.32` in the first profile | Horeni's breakup length; `k` and `m` are profile values |
| Presence | `min(1, δ / δ_tear)`, with `δ_tear` 5 mm in the first profile | A sheet thinner than this is strands with gaps |

Part 4: a trickle of 0.005 m²/s is past its breakup length after 1.1 m and is 1 mm thick, so it is a few
strands; 1 m²/s holds a whole sheet for 6 m and is still 64 mm thick after 12 m.

**The lengths are a game's, set by eye.** Planner's decision, 27 November 2026. Horeni's length is where a
nappe's core has broken up. A sheet looks white sooner than that, from the froth on its two faces, which begins
near the lip. And because Horeni's length grows with the discharge, on a short fall the first profile draws a
flood clearer than a middling flow: on the island's 2.5 m drop the flood is 0.61 to 0.71 white where it meets
the pool and the middle gauge 0.79 to 1 (WP6's contact audit), against the cue of a heavy sheet that is white
below. So `k`, `m` and `δ_tear` are values of the game's profile. The island's are tuned by eye against WP6.4
and recorded with the reason, as `c` and the wave share are. The first profile keeps Horeni's, which WP2.4's
closed forms were tested with, and the closed forms hold for any values.

#### Parked waterfall diagnostic

Six candidates failed the whole look. Start WP13 on `park/rivers-wp6` at `90ba26415`, which retains renderer
`8962924a6` and the keyed island products used in the last takes. The olive shelf and straight sides are
observations. The earlier CPU survey found a sideways path, but could not identify which draw supplied those
pixels. [Last two takes and receipts](../../../.orchestrate/evidence/RIVERS/WP6/overlap/CAPTURE.md) · [Earlier CPU trace](../../../.orchestrate/evidence/RIVERS/WP6/overlap/TRACE.md)

1. **Capture the parked pixels first.** Replay the middle-gauge (0.5), calm daylight bank-to-flank track on
   M3 Max Metal and hardware Chrome WebGPU. Locate the submitted Metal frame at 3.726 s and Chrome frame at
   3.183 s in their receipts. Use T2 fixed replay at the recorded pose and display time for each host.
   Match ordinary colour to the retained frame before reading the diagnostic channels. Cross the wet approach,
   shelf and crest with a marked pixel transect and cross each lateral edge from water into its neighbour.
   If bank rock hides an edge, trace the hidden fragments against rock depth or expose the edge from
   a second pose on the track. Keep raw, pixel-aligned values and ordinary colour for each region. Identify
   the host, revision, product key, frame, camera, time, dimensions, pixel coordinates, units and normal space. Only the submitted raster and materials on each device
   can identify the contributing surfaces there.
2. **Read the same fragments through the draw.** Identify rock, chart/approach, sheet core and overlay.
   Save raster coverage before depth or discard, fragment and scene depth in a common space, mask/discard and
   blended alpha, the visible contributors, and geometric and final shading normals. Save the sheet's actual
   interpolated across-lip coordinate and travel time, advected UV, reach, discharge, flow vector and speed.
   Mark uncovered sheet samples explicitly. Relate the interpolants to the contributing recorded launch,
   path and landing at this gauge. An occluded fragment, a discarded fragment and thin, transmitting water
   can all leave rock visible. Show where their values diverge along each transect.
3. **Write a finding per defect before trying a correction.** For the lip and the sides separately, point
   to pixels on each host and follow the first divergence from the recorded path through geometry, coverage
   and alpha to shading and final colour. Identify which layer or combination produces the cue, and show
   the observation that rules out the closest competing cause. Where the channels cannot distinguish them,
   record the surviving explanations and the missing discriminator. For each supported cause name the
   smallest representation change, what would move in the diagnostic channels and what a player should see.
   Compare its mechanism at this four-metre scale with a documented shipped waterfall. Nembhard describes
   the modeled museum water mesh, shader and placed effects in *The Last of Us Part II*. Watt describes
   artist-controlled generated waterfall meshes in *Hogwarts Legacy*. Cite the relevant production detail
   for each proposal and label any inference about Thrum. [Museum waterfall](https://kristalnembhard.artstation.com/projects/0nXNzy) · [Waterfall mesh generation](https://www.gamevfxartist.com/blog/2022/11/20/hogwarts-legacy)
4. **Bound the trial and keep the stop.** Allow one paired diagnostic pass and at most one unmerged
   representation trial addressing the supported findings together, with zero tuning rounds. Stop before a
   trial if either cause is unresolved or its correction exceeds that scope. Otherwise replay the transects
   on the trial and compare the predicted changes. Give the lead both hosts' ordinary five-second T2 realtime
   bank-to-flank takes for the parked revision and for the exact trial revision if one ran.
   Before examining crops, the lead reviews every submitted frame of each take in order at its own
   presentation timestamp. Across the whole move, would the approach, fall and impact together pass in
   *Horizon Forbidden West* at this scale? Can the eye follow water over the rock, past sides that break up
   as the view turns, and into the boil as spray thins? Record the decision for each host with the take,
   revision, deciding view and time. Describe how the frames were reviewed and what that permits the lead
   to judge. The sequence shows shape and continuity across views. Real-time motion cadence remains unjudged.
5. Retain raw captures, annotated transects, findings, source comparison, any trial checkpoint and its
   before/after, both whole takes and the lead's verdict under `.orchestrate/evidence/RIVERS/WP13/` or by
   durable reference from there. A negative result records the failed prediction or whole-look rejection.
   An inconclusive one records where the evidence stops. Either closes WP13 with WP6 parked. Keep trial
   code on its separate checkpoint. Only a trial that confirms both corrections and receives two lead
   passes goes forward to WP6.14 on that exact revision.

WP13 closed negative at `7b80bb978` with trial `6b3937d8e` retained unmerged on `park/rivers-wp13-trial`
([handoff](../../../.orchestrate/evidence/RIVERS/WP6-handoff.md)). The post-WP13 candidate authorized
below replaces WP13's two-curve lip and open-air side inset before WP6.14 runs.

#### Middle-gauge geometry

Build one bounded post-WP13 candidate on current `main`, adapting the unmerged fall assets, shaders and
cost harness from `park/rivers-wp13-trial` (`6b3937d8e`) while keeping the existing water map, solved
hydraulic bed, river keys, tick births and impulses unchanged.

**Repair the approach marker and sample one shared 3D transition.** Apply the wet-approach marker repair
in the actual surface vertex-geometry stage (`surface_vertex_geometry.wgsl` in `prepare.rs`) as a tested
prerequisite so chart-material approach fragments inside the replacement patch are admitted in the
post-gather water surface pass rather than discarding themselves. Place the upstream boundary inside the
visibly running chart water, far enough back to follow a ripple before the rock, with complementary
coverage between the ordinary river grid and the connected approach. Instead of interpolating a flat
plan-view approach strip to the turn and emitting the airborne sheet from a separate cubic, define **one
shared 3D transition surface** parameterized across the lip and along the flow from the upstream boundary,
over the curved rock crest, and down below the displaced receiving surface. Both the post-gather
chart-material approach (from the upstream boundary to the turn handoff) and the pre-gather airborne
sheet (from the turn handoff into the plunge pool) sample this single transition curve:

- At the upstream boundary, position, wave displacement, surface normal and flow phase match the ordinary
  chart water, refracting the shallow bed from the gather and writing the displayed river surface depth.
- Approaching the turn, the chart-material vertices follow the shared curve's vertical roll-down as wave
  displacement tapers smoothly, rather than projecting horizontal chart level out over open air.
- At the turn handoff, the shared transition curve is continuous in 3D position and surface tangent. Along
  any tangent-aligned material handoff band, the last admitted chart-material approach sample and first
  admitted airborne sheet sample step smoothly in world position, camera depth and geometric tangent,
  leaving neither a dry rock strip nor an overhanging lip plate. Only airborne faces enter the pre-gather
  sheet draws.

**Hide both outer seams behind opaque rock on the bank-to-flank track.** Keep the existing valid
hydraulic bed and river keys. Extend and tuck both lateral outer seams of the shared transition mesh
behind opaque bank or flank rock geometry on the fall island (using the cliff bank and/or opaque rock
geometry placed outside the solved wet cells) across the entire five-second bank-to-flank camera track,
including the `3.1–5.0 s` flank views. Opaque rock must win the depth test in front of the water mesh
before pre-discard water raster coverage ends on both flanks, framing the moving tongues while keeping
the wet turn and central impact open. At trickle the wet width narrows into separate rivulets. Queries,
wet/dry selection, tick births and impulses continue to read the prepared map alone.

**Move water through the shape.** Use across-lip distance and downhill travel time integrated along the
shared transition curve, from launch speed and gravity drop, as the sheet coordinates. Scroll the
material in that time coordinate so features cover more metres per second toward the foot, carrying the
approach's flow direction and streak phase across the turn. Shape a few tongues of unequal width and
projection across the mesh. Thin upper water transmits glimpses of rock between moving streaks; each
tongue whitens at a different distance down the face into shaded aerated folds lit by the water's Sun and
sky. Over the lower third of the drop, erode each opaque core and its displaced foam overlay into uneven
whitewater streaks using matched colour and depth coverage so fold ends leave no rounded solid hem.

**Isolate contact contributors through a spray lull and carry the descent into the boil.** Before
finalizing the foot, capture airborne sheet coverage and receiving-pool foam separately during a spray
lull along the bank-to-flank track to identify whether any straight horizontal edge or fixed shelf comes
from the airborne receiver-clearance fade, the pool's local impact-churn patch, or both. Extend the
shared transition mesh below the locally displaced receiving surface, including passing troughs, and
stagger the depths at which individual tongues erode and submerge so no uniform horizontal clearance band
sits above the waterline. On the receiver, replace any stationary circular churn apron with multi-scale,
flow-broken impact boil and pale submerged air carried outward and downstream by the existing air and
foam stocks, while interaction waves carry the rings. In one GPU particle batch within the
[spray budget](#cost-account), throw coarse droplets and soft mist cards at staggered ages and depths
behind, between and in front of the impacts, composited after the receiving surface and softened against
scene depth.

**Prerequisite transect and contact checks (before WP6.14).** Before commissioning the clean-context
whole-look evaluation, verify three diagnostics on the candidate revision:

1. *Shelf continuity on both hosts:* at the recorded flank poses on M3 Max Metal (`3.726 s`, submission
   34, tick 389) and hardware Chrome WebGPU (`3.183 s`, submission 31, tick 1219), the approach marker
   admits chart-material approach fragments up to the turn, and along the shelf transect the last
   admitted approach sample and first admitted airborne sample step smoothly in world position, camera
   depth and geometric tangent without a dry rock gap or overhanging lip plate.
2. *Flank rock occlusion on both hosts:* along both left and right lateral transects at those flank poses
   (and across the flank turn of the five-second track), an overlap interval exists where opaque bank or
   flank rock wins the depth comparison in front of the water mesh before pre-discard water raster
   coverage ends.
3. *Contact spray-lull separation:* separate spray-lull captures of airborne sheet coverage and
   receiving-pool foam confirm that neither draw produces a straight horizontal cut or stationary
   circular shelf at contact.

**What the renderer owes its readers.** Before the gather, draw the solid and thin airborne sheet so the
pool's optics can read both colours. Opaque coverage writes the nearest visible face, a nearer rock wins,
and a genuine opening shows the scene behind it. Thin water contributes colour, material motion and
reactive coverage. After the gather, the water pass draws the wet approach and the receiving pool,
including its foam. Then blend the local spray and mist batch over that colour, depth-tested against the
finished scene and softened at intersections. A foreground mist card partially veils opaque pool foam.
The foam remains visible through the card and retains its surface depth. Reproject
the same moving foam feature or continuing particle at the previous presentation, including the previous gauge
and receiver height. Use the frame history convention for new particles, pause and capture. Drive the receiver
material from the game's display time. [WP6.1 depth proof](#proof-and-builder-handoff) · [The plunge](#the-plunge)

#### Waterfall inspection

**WP6.14 gate, bar and stop rule.** The visual target is the owner's plausible shipped-game bar
([ORCHESTRATE](../../../ORCHESTRATE.md#what-is-proved-and-how-hard)): a waterfall that reads in motion as
a plausible feature in a shipped high-end game at island-stream scale—*Horizon Forbidden West*'s broad,
shaded descents and broken foam over a wider pale plunge pool, framed by rock banks as in *Ghost of
Tsushima*—judged in words as a whole look, never as an exact pixel or geometric match to reference images
or a ballistic reference. Once a candidate passes the three prerequisite transect and spray-lull checks
above, capture uninstrumented five-second T2 `realtime` bank-to-flank takes of that exact revision on M3
Max Metal and hardware Chrome WebGPU at gauge 0.5 and noon with interaction windows on the pool, keeping
approach, drop and receiving water in normal player framing throughout. Supply only the uninstrumented
takes, their submitted frame receipts, the quality bar and WP6.14's checklist to a clean-context
evaluator. Because agent tools differ in live video playback, the evaluator and later reviewers judge
each complete `realtime` take either by playing it at `1×` or by reviewing every submitted frame in
presentation-timestamp order before inspecting crops, recording the viewing method and its limits
(ordered frame review establishes shape, motion progression and continuity across views; physical panel
cadence belongs to presentation). [Vision decision 4](../VISION.md#decisions) ·
[Visual review and human steering](../../design/AI-DEVELOPMENT.md#visual-review-and-human-steering)

**Bounded stop rule.** Allow **one candidate build** of the shared-transition, rock-occluded design and
**at most one bounded repair round** if a prerequisite transect/contact check or the first clean-context
evaluation identifies a local defect in the transition handoff, flank rock overlap or contact boil. Two
clean-context passes in WP6.14 (Metal and hardware Chrome on the same revision) immediately open the
station inspections (WP6.4, WP6.5, WP6.7), contract checks and WP6.8's cost comparison, and the lead
shares both takes and verdicts asynchronously with the owner. If a prerequisite check cannot be met
within the existing hydraulic bed and contracts, or if WP6.14 or WP6.8 still fails on either host after
that one bounded repair round, stop **unmerged**: retain the candidate and its transects, takes and
verdicts on a `park/` branch, record the deciding transect or timestamp and draw contributor in
`.orchestrate/evidence/RIVERS/WP6-handoff.md`, and end `BLOCKED` (`needs_context`) so the lead can ask
the owner whether to park waterfalls (WP6 and WP11) while the forest valley showcase ships on WP4–WP5's
delivered stream. Do not invent another mechanism or run WP6.8's unloaded sitting on a rejected look.
*(Triggered at `9ec30d6ac` on `park/rivers-wp6-post-wp13` / `build/rivers-d8`; on 8 December the lead
parked WP6 and WP11 to reopen with a fresh approach after the forest valley showcase ships.)*

1. **Whole fall.** Across the complete five-second take (at `1×` playback or across every submitted frame
   in presentation-timestamp order before crops, with the viewing method and its limits recorded), would
   this pass as a plausible waterfall in a shipped high-end game of *Horizon Forbidden West*'s and *Ghost
   of Tsushima*'s class at island-stream scale, from bank to flank? Can the eye follow a streak from the
   wet approach over the translucent lip, accelerating into a few uneven white tongues and disappearing
   into a moving pool? From the flank, does water roll continuously over the lip without a dry strip,
   overhanging lip plate or vertical seam, with opaque bank or flank rock hiding both side edges? As
   spray thins, do the lower streaks disappear at staggered depths inside the outward-spreading boil
   without a rounded hem, dark gap, straight horizontal cut or stationary circular foam shelf? Do
   airborne spray and mist occupy distinct depths around the impact, with a foreground wisp partially
   veiling a visible foam patch from the bank? Record the clean-context evaluator's yes or no for each
   take and revision in WP6.14. Two passes open the remaining inspections, contract checks and cost proof
   immediately; a no on either host after the single bounded repair round stops WP6 unmerged under the
   stop rule above. Reviewers inspect the accepted whole takes first, then use the station views below.

2. **Turn at the brink.** At 2 m and 5 m in front and from beside, follow the approach over the lip at
   the low (0.25) and middle gauges. Check the high (1) lip as well. Can you see water gather, roll
   out and narrow into the drop, with glimpses of rock through the thin tongue and an irregular wet edge
   against each bank? A flat strip or glass tube capped at the bank fails.
3. **Body and motion.** Hold the middle front view, then move beside and behind it. Follow the uneven
   tongues wherever the water is visible. Do they stretch and whiten as they descend, with near and far
   tongues distinct as the view moves and bank rock concealing the sheet's sides? Past the crest,
   the aerated cores hide the cliff until they break up in the lower third. A full-width tinted image
   of the grass, a comb of parallel threads, stationary scallops or uniformly sliding streaks fail.
   At low flow a few separate streams carry the same sense of weight. At 60 m and 200 m the core and
   broken outline read together without crawling pinstripes.
4. **Light.** Repeat the middle side track with a low Sun in a gale. Does the crest pick up the sky
   and the sunward spray catch light while shaded folds keep their shape? Whitewater can warm with the
   light. A yellow image of the bank inside it, broad plastic gloss or a featureless glowing white
   silhouette fails.
5. **Impact.** At the middle gauge, look along the cliff from the 2 m bank, then from 15 m above.
   Does the water disappear into a moving boil, with spray rising in front of and behind the contact
   and falling back? Can you see air between outer droplets and the pool and a soft, shifting depth to
   the dense spray when the camera moves? A row of identical puffs, a flat band or exposed ribbon ends fail.
6. **Receiving pool.** From those bank and overhead views at middle and high flow, can you follow
   pale submerged air into darker water and torn patches of foam into thinning downstream streaks,
   with rings crossing the pool and weakening at the banks? The calmer patches reflect the fall. A
   stamped white blob pattern, a shared straight edge or a sudden change of foam scale across open water
   fails. Close the lip. The airborne spray ceases, old foam moves on, the rings subside and the
   waterline stays against the cliff and both flanks.

WP6 judges the whole middle fall on each host, the low fall, and the high lip and receiving pool as
specified above. WP11 judges the flood body below the high lip and its airborne contact at that gauge.
The high-gauge pool in point 6 remains WP6's.

### The plunge

Each tick, for each segment of a fall whose path meets water, at the place it meets the level the water map
has at that committed tick:

- **Births.** Foam and submerged air, at the rate the fall's power gives: `ρ g q z` for each metre of lip, over a
  footprint as wide as the sheet is thick there and never under the foam's cell. The air's share is the
  profile's. It surfaces downstream as `WATERS`' chain says.
- **Impulses.** One [impulse record](../WATERS/DESIGN.md#interaction-waves) with the segment's stable ID. A steady
  fall presses steadily, and pressed whole on the surface its momentum would dent it half a metre (part 4): the
  water goes under. What makes rings is the unsteady part. The impulse is
  `α · ρ q v_n · w · Δt · ζ`, where `v_n` is the speed into the surface, `w` the segment's width, `ζ` the
  sheet's own pattern arriving at that segment at that tick, with its mean over the pattern's loop taken out
  and its variance 1, and
  `α` the profile's wave share, 0.1 at first. So rings come from the strands a viewer sees land, stop when the
  fall is dry, and are the same causes on every machine. `α` is a declared closure, tuned by eye against
  WP6.5's rings and recorded. Its ceiling is physical, the waves' power never exceeding the fall's, and it is a
  diagnostic for a plunge that looks wrong: `thrum-water-model` gives the fall's power and each impulse
  (WP2.5), and no item asserts the ceiling.

Rings exist where the interaction windows are, which is round the body the game names
([`WATERS`' reach](../WATERS/DESIGN.md#interaction-waves)). A path that lands on bare ground gives neither.

**What the impact looks like.** The displayed plunge line locates the splash. Use the power along it
to vary the width, loft and density of short-lived spray around individual contacts. Place clumps at
different depths on both sides, with a dense, churning centre and finer droplets at the perimeter.
Launch them out and up, then let gravity return them within half the fall's height. Stagger births by
segment and departure phase. Evaluate current and previous positions from their ages and the line at
each presentation. A sparse, softly eroded edge over an opaque, foam-lit centre gives a mist-like
softness in motion. Daylight and sky colour come from the water's light. A dry lip emits nothing.
This is local impact spray under decision 24.

On the receiver, submerged air supplies the broad pale colour under the boil. Surface foam cover comes
from the existing stock. Break its boundary up with the flow-carried pattern at two scales, preserving
dark water between thinning streaks. Evaluate it continuously through the receiving reach's join and
blend sampling footprints as detail recedes. A mask ending at a row of cells or a camera window produces
the straight cut seen from above. The existing stock transport carries foam away from the source and
decays it. Reflection and rings can then show through the calmer water. Spray adds no births or impulses.

**One calculation, made at each reader's time.** Where a segment's path meets the receiving water is one
calculation: the fall record mixed at a gauge, and the level the water map has under the path (WP6 built it in
`thrum-water`'s `Segment::new`). The map is content. Its stages and gauges are set with the tick and
interpolated to the display's time ([`WATERS`' time](../WATERS/DESIGN.md#time-content-functions-and-state)),
so in a frame between two ticks the map has two readings and the path meets each at a different place. Every
reader uses the one calculation, on the reading its own time is:

| Reader | The map it reads | Why |
|---|---|---|
| The births and impulses | As the tick committed it | Foam and interaction waves are state and advance on the tick. Sources placed from the map at the display's time would move with the fraction of the tick a frame happened to present, and differ with the display's cadence |
| What a frame draws of the fall: [the sheet](#the-falls-sheet) and its cut, and the foot of [the heavy fall](#the-heavy-fall-at-the-highest-gauge) | At the display's time `t` | The pool's surface is drawn at that level. A foot placed from the tick's level stands off the pool the frame shows while the pool moves |
| Where drawn water was at the last presentation, for the motion a frame writes | At that presentation's display time, which is the history sample of [C07](../../design/CONTRACTS.md#c07-render-scene-views-and-temporal-data--v2-with-p4v3v4) | Motion is the shift between two frames as they were drawn |

Where two of these are the same reading, as over settled water, the result is the same and may be used for
both. WP6 built the first two so: its sheet takes the map at the display's time and its plunge sources the
committed map.

### The heavy fall at the highest gauge

**Built next, as a layered fall with spray at its foot.** At the island's highest gauge the sheet reads from
beside it and from the bank as a curtain, and its strands end hard at the pool. Three bounded attempts left both
as they were: the sheet's optics and light; the island profile's lengths and tear thickness, which draw the
flood 0.97 to 0.99 white at its foot; and strands parted by the time they left the lip, each with its own
contact and spray at the pool, which opened a gap at one of the five path samples in the former depth
criterion. That trial was taken out
([handoff](../../../.orchestrate/evidence/RIVERS/WP6-handoff.md),
[the trial](../../../.orchestrate/evidence/RIVERS/WP6/strand-pass/README.md)). All three tuned one mechanism, a
single surface along the water's path with a pattern thresholded on it and a cut at the pool's level, so a
fourth pass of that kind is not the remedy. The lead parked the look on 27 November 2026. The owner, asked
whether to leave it parked, said: "keep trying, pass it to a planner and see if they can help." So the research
and the selection are made here ([research and selection](#research-and-selection)), and WP11 builds what is
selected, straight after WP6. The [waterfall inspection](#waterfall-inspection) assigns the gauges and views.

**What makes the curtain.** Three things, read from the builder's captures
([record](../../../.orchestrate/evidence/RIVERS/WP11/research.md)). No attempt changed any of them.

1. *One surface.* All the water lies on one surface. From beside, nothing passes in front of anything else, and
   the strands hang from it in a row. Parting the strands made the row a comb.
2. *Cloth's light.* The sheet's folds are broad and smooth and are lit as a smooth surface, with a sheen down
   each. White falling water is air and drops: it has grain and no sheen.
3. *A hem.* The strands end in rounded or pointed tips above the pool, or are cut at its level, with clear air
   or dark water under them, and nothing stands in front of the ends.

**What draws a heavy fall.** Four flood refinements, each the answer to one of those three, and each a function of
three things: [the fall record](#what-a-solve-writes), the display's time and the plunge line. The **plunge
line** is where the paths of a fall's segments meet the receiving water. [The plunge](#the-plunge)'s
calculation finds it as the game runs, from the level the water map has there, with the drop to it and the
water's speed into the surface. The fall record cannot give it: the record's path runs to the ground, and the
receiving water rises and falls with its own stage and gauge. A frame draws from the plunge line at the
display's time, where the pool's surface is drawn. The births and impulses keep the committed tick's
([one calculation, made at each reader's time](#the-plunge)).

- **Layers.** The sheet stays, as the fall's core. About it stand outer layers: on both faces where the water
  falls free, and on the outer face alone where the rock holds it. Each outer layer follows the displayed core,
  including its shaped flanks. Measure stand-off from that surface along its local normal. It is zero at the lip and
  grows with the length of path fallen. So the lip stays one smooth tongue, and the fall deepens as it drops.
  Each layer reads [the pattern](#the-falls-sheet) as the sheet does, by the time its water left the lip, at
  its own place along the lip, its own scale and a launch speed a little off the core's. Every layer's streaks
  still fall with the water and stretch as it gathers speed, and no two layers line up. An outer layer is all
  white, has more gaps than the core, and is pushed in and out along its normal by the pattern's coarsest
  band. From beside, nearer layers pass over farther ones, the outline is the union of several uneven edges,
  and a gap in one layer has water behind it. That is the depth one surface could not have.
- **White water's light.** Use [the sheet's lighting](#the-falls-sheet) throughout the dense flood core
  and its outer foam layers. Fine streaks break up the broad diffuse masses. The thin tongue retains
  its wet highlights.
- **No end above the pool.** Neither the core nor an outer layer is cut at the receiving level, and none is
  thinned to tips above it. Each runs on below that level, where the pool's surface covers it, with the cover
  it has just above. Over a short height at the receiving level, no more than the pool's own waves stand
  there, its cover thins into the boil's foam. The two are lit by the same functions, so white meets white
  with no line. The receiving level is the plunge line's at the display's time, the level the frame shows
  the pool at.
- **Spray at the foot.** Scale up [the plunge's local spray](#the-plunge) with the flood's power.
  It reaches above the fade at the receiving level and spans the feet of the added outer layers.
  From beside, the bank and above, the spray buries the ends even where a gap opens in the core.

**Whose technique it is.** Layers with a displaced outer foam layer that hides the body's edges, and many
overlapping particles at the foot, are what Season: A Letter to the Future (2023) ships. An opaque body under a
translucent layer, with vapour on planes at the foot, is what a frame study finds in Star Wars Jedi: Fallen
Order (2019). Both are identified, not inferred. Drawing them from a formula, and not from authored meshes and
a simulated particle system, is this design's own step, taken so that a fall stays a function of time; Unreal's
stateless emitters are the nearest shipped tool. Horizon Forbidden West sets the bar and publishes no technique
for its falls.

**How it grows.** Above the heavy-fall threshold, increase the stand-off and cover of the outer layers,
their extension below the receiving level, and the amount of impact spray continuously with discharge per
metre of lip. The change starts at zero on top of WP6's finished sheet and local spray. The threshold,
stand-off growth, spray reach and amount are profile values set by eye at the island's flood and recorded.
A profile without the threshold keeps the WP6 draws, shader text and storage. WP6's tests use that profile.

**In the frame.** The added flood layers and masked spray clumps are drawn by the pass that draws the sheet
([ruling 7](../ARCHITECTURE.md#seam-rulings-for-rivers)), before the water's gather. White water is masked, as
Season's is, and not blended: the pattern at a layer or a clump says whether a pixel of it is covered, and a
covered pixel writes what the sheet writes, which is colour, depth, motion from where that part of the pattern
or that clump was at the last presentation, and reactive coverage. Softness comes from the pattern's fine grain
along every edge and from many layers and clumps overlapping. A recipe may also vary the threshold from pixel
to pixel where its reconstructor resolves that with no sparkle. So the depth at a pixel is that of the nearest
water drawn there, the layers order by the depth test with no sorting, and no stack of thin covers is seen
without a depth. The clear slab at the lip blends before the gather, as [the sheet](#the-falls-sheet) has it. The
pool mirrors the layers and masked clumps and shows them through its surface as it does the sheet. WP6's
soft spray and mist still blend over the finished receiver. The flood additions need no
new ruling and ask nothing of another module. They use nothing that only Metal has, so one portable recipe
draws the heavy fall on the Mac and in Chrome.

**What holds, however it is tuned.**

- *One source, read at each reader's time.* [The fall record](#what-a-solve-writes) still says where the
  water goes, how fast, how thick and how much, and [the plunge](#the-plunge)'s calculation says where it
  meets the receiving water. That calculation is one, and the drawing and the plunge's sources share it (WP6
  built it in `thrum-water`'s `Segment::new`). The drawing has no second way of finding where the water lands
  and fixes no place or level on the stored path, which would leave the spray under a pool that has risen or
  in the air over one that has dropped. Each reader makes the calculation on the reading of the water map its
  own time is ([the plunge](#the-plunge)'s table):
  - The foot of the drawn fall, which is the fade at the receiving level and the spray's origin, drop and
    amount, takes the plunge line at the display's time, from the stage and the gauge the frame shows.
  - The births and impulses keep the plunge line of the committed tick.
  - The motion written on a clump takes the clump's place at the last presentation, from the plunge line as
    that presentation had it (the frame contract, below).

  They differ whenever a game moves the receiving level. On WP6's small fall at its highest gauge, a pool
  raised from 0 m to 0.33 m in one tick is shown at 0.165 m halfway through it. The path meets the pool shown
  about 1.519 m out from the lip, and the committed pool, at 0.33 m, about 1.474 m out. One plunge line for
  both readers is wrong either way: the tick's would start the spray 0.165 m above the pool the frame shows,
  and the displayed one would move the foam's and the rings' sources with the fraction of the tick that was
  presented. Where two readings are the same the result is used for both. What is drawn is made from the fall
  record, the display's time and the plunge line. It may also read the height of the receiving surface as the
  water draws it, as WP6's sheet does where it meets the pool. It steps no state of its own from one frame to
  the next. What it may keep from the last presentation is what motion needs and no more, its time and the
  plunge line found at it, as the sheet keeps that time today. Nothing drawn is a body or answers a query.
- *What a game reads does not move.* The plunge's births and impulses stay the fall record's, at the same places
  and amounts whatever the camera sees, whichever recipe draws the fall and wherever within its tick a frame
  is presented, on every machine ([the plunge](#the-plunge)).
  They are the ones the engine gave before the drawing changed. The spray is drawn and gives no birth, no
  impulse and no ring.
- *The frame contract.* Whatever is drawn writes depth, motion from unjittered positions and reactive coverage,
  holds on a pause and shows a capture's time ([ruling 7](../ARCHITECTURE.md#seam-rulings-for-rivers)). Depth
  follows what is drawn and not [the sheet](#the-falls-sheet)'s path: it is written where the drawn water hides
  the scene, and an opening in the fall keeps the scene's depth. What is drawn stays within a distance of the
  fall record's paths that its recipe declares, which is at least the outer layers' greatest stand-off and the
  spray reach. That distance bounds where water may be drawn and is no
  allowance on the depth: the depth written at a place is that of the water drawn there, so the scene orders
  against the fall as it is seen. An outer layer is depth-tested and written where it stands, off the core,
  and never at the core's depth. A ledge nearer than the written depth shows in front of the water, and water
  seen in front of a ledge has written a depth in front of it, because
  [the water's gather](../WATERS/DESIGN.md#optics) and the reconstructor read that depth. The spray's motion
  is each clump's own, from where that clump was at the last presentation. It is neither nothing nor the
  motion of the falling water behind the clump. Where the clump was is its function at that presentation's
  display time, on the plunge line as that presentation had it, which the fall keeps from then or finds again
  from the map as it was shown then
  ([C07](../../design/CONTRACTS.md#c07-render-scene-views-and-temporal-data--v2-with-p4v3v4)). So while the
  pool rises the motion written carries the rise. A frame with no such presentation behind it, the first, one
  after a reset, or a capture, writes the fall's motion as the sheet does on that frame.
- *Light.* Whatever is drawn is lit by the water's own functions and has no light of its own: the direct Sun
  on it takes the scene's Sun visibility ([ruling 7](../ARCHITECTURE.md#seam-rulings-for-rivers)) once WP7 has
  proved that for the river surface and for foam, and its white follows the sky to dusk and night. Ruling 7
  takes only the direct Sun. In shade the fall keeps the environment's reflection and foam's diffuse light from
  the sky, so a glassy tongue that mirrors bright sky can be brighter than the shaded foam beside it and is
  right. When WP6 and WP11 reopen after the forest valley showcase ships, the reopened waterfall packages prove
  that light in shade, at sunset and at night on the fall's sheet, layers and spray.
- *The lip.* At the highest gauge the lip is still a smooth tongue that shows the rock behind it, as WP6.4
  passes it on the sheet.
- *The lower gauges.* The lowest and middle gauges keep the look WP6 passed, and the fall thickens from the
  middle gauge to the highest with no jump (R6).
- *Both targets.* By [the hardware-native decision](../../design/decisions/HARDWARE-NATIVE-ENGINE.md) the
  heavy fall is a recipe the registry selects, and a faster path for one device comes only by a measured win.
  Chrome draws the fall at the highest gauge by the same recipe or by a lighter portable fallback that recipe
  names, with fewer layers or less spray. Whichever it is clears the curtain and the hard strand ends as the
  Mac's does, because Chrome is where a visitor to a teaching demo sees the fall. WP6's sheet alone is
  therefore no fallback at the highest gauge.
- *Cost.* Recorded as a tripwire beside WP6's ([cost account](#cost-account)); no figure decides it.

**When to stop.** WP11 builds this once and tunes it a little. The foot comes first, the end above the pool and
the spray, judged in takes from the bank and from beside at the highest gauge against WP11.3's list. Then the
layers and white water's light, judged against WP11.2's. With all four changes in, each of the two cues, the
curtain and the hard ends, has two rounds of tuning. A round is one change to the profile's values or to the
pattern, then the takes from beside and from the bank at the highest gauge, judged against the lists. If either
cue still fails after its second round the builder stops. Main keeps WP6's drawing at the highest gauge: the
island's profile is given no threshold there, the attempt's values stay as a commit on the builder's branch,
and the log says which point failed in which take. The builder ends `BLOCKED` for the lead, who asks the owner
whether to park the look. It does not try another mechanism.

**What it may not build.** A medium in the air, which is [the weather's](#purpose-and-scope). State stepped
from frame to frame, which the engine has no owner for. A baked simulation. A change to the fall record or to
the plunge's sources. A change no [ruling](../ARCHITECTURE.md#seam-rulings-for-rivers) gives. If the builder
judges that the fall cannot meet its lists without one of these, it says which and why in the log and stops for
the lead, as above.

WP11 is parked alongside WP6 until after the forest valley showcase ships; WP7 closes the delivered river work without waiting on either, and nothing outside this module waits for WP6 or WP11.

### Rings on running water

`WATERS` carries a window's interaction waves by the mean current of its wet cells. A pool joined to a riffle
is one region, and no one current carries both: with rings on each, any single current leaves each set
3.25 m from its own water after 5 s, and a stronger source on the riffle drags the pool's rings.

So the step has a **current ladder**, as it has a depth ladder
([ruling 5](../ARCHITECTURE.md#seam-rulings-for-rivers)). When a window's regions are labelled, each region
takes a few **carriage currents**, four at most in the first profile. A current is a vector. The carriage
currents are chosen, in the plane of current vectors, so that their span holds the currents of the region's
wet cells: the line between them where a reach runs straight, and the triangle or quadrilateral between
them where it turns. A carriage current need not be any cell's own. The step transforms the state once,
transforms back once for each carriage current in use at each ladder depth, and each cell takes the blend
of the outputs carried at the two or three carriage currents whose span holds its own, weighted by where
its current lies between them. Those weights are never negative, sum to one and give back the cell's own
current. A current the span does not hold takes the nearest point of it, and is carried at a current that
differs from its own by that distance; the step reports each region's largest such difference. On still
water and on a uniform current the ladder has one current, and the step is what `WATERS` built, to the bit.

A **solve** is now one region at one ladder depth and one carriage current, inside the profile's same count
of 16. Where a level would pass it, regions give up carriage currents first, down to the one mean, before a
region is left at rest, and the step reports what it dropped.

[Part 9](../../../.orchestrate/evidence/RIVERS/design-proof/README.md), a section with a pool at 0.2 m/s and a riffle at
1.5 m/s in one region and a ring set raised on each at once: with the ladder each set's centre is within
0.10 m of where its own water carries it after 5 s, in steps of 1 and of 8 ticks, and the pool's is
unmoved when the riffle's source is five times stronger. Declared approximations: a wave on water whose
current lies between two carriage currents is a blend of two carried copies and loses energy, 0.2% a
second midway between four currents and 1.3% between two, and never gains; rings that cross from a pool
into a riffle pass through that blend.

Part 11 is arithmetic on the span alone, for a pool at 0.2 m/s and a bend that turns a 1.5 m/s current.
Carriage currents taken from the cells' own, the pool's and three on the bend, leave the bend's cells up to
0.11 m/s outside their span through a turn of 90°, which is 0.57 m after 5 s, and 0.03 m/s through 45°. Rest
and three currents on the bend's tangents hold every cell.

**A ring survives the blend.** The blend is a blur: a cell that mixes copies carried at different currents
spreads its waves by the distance those copies part in one step. Part 12 takes it from the step's own
multiplier, in plan, for a ring 0.5 m wide. Each run gives every cell the one current and the one set of
weights, and the figure is the share of the ring's height energy left after 5 s, against the same ring
carried at one current. In steps of 1 tick the ring keeps 93.6% midway between 0.2 and 1.5 m/s on a straight
reach. For a 90° bend carried by rest and three tangent currents, the runs sampled are five speeds from the
pool's to the riffle's at headings every 5° round the turn, and the least kept among them is 88.7%. So a ring
on blended water softens and is still a ring, and WP6.10 fails a step that leaves less than half. Steps of 8
ticks blur more: 5 s of nothing but such steps would keep 50% to 72% in the same runs. A hitch gives one such
step, and no item asserts its energy. A ring that travels through weights that change from cell to cell, as
on a real bend, is a different calculation, which part 12 does not make: WP6.10's ring on the bend is its
first run here.

The ladder is built in `thrum-water`'s interaction step. An f64 reference of it in `thrum-water-model` is a
diagnostic a builder may add, as [`WATERS` says of its own step](../WATERS/DESIGN.md#the-system-as-it-runs),
and is not required.

### The chart store

A solve's output is content: charts, fall records and the gauge's levels, as one **river file**. Its **key** is a
hash of the bed inside the rectangle, the declaration, the solve's profile and the solver's version. The solver
and the file's writer are `thrum-river-model`; the reader is in `thrum-water-model`, so a game that ships solved
rivers does not link the solver.

A game loads a river file by its key at preparation. If none matches, a native game may solve and write one, and
says that it did. A page never solves: its package holds the files, and a missing or stale one is refused by
name. Changing the ground changes the key, so the next preparation solves again; nothing is solved while the
game runs. River files are generated, like cooked content, and are not committed. They are not a `CONTENT-LOOP`
product: the map needs them on the CPU, and a lease lends views on the GPU.

### Capabilities, recipes, limits and knobs

- **Capabilities**, added to [`WATERS`' list](../WATERS/DESIGN.md#capabilities-recipes-limits-and-knobs). A scene
  that leaves one out declares none of its passes or resources, and the surface's shader is prepared without
  its reads.

  | Capability | What it adds | Needs |
  |---|---|---|
  | Flow bands | The two bands and their gains on charts | Waves |
  | Falls | Sheets with local impact spray, a heavy fall's outer layers, and plunges where the scene has whitewater or interaction waves | A river with a fall record; a foam pattern |

  A solved river needs neither: it is then drawn as `WATERS` WP9 draws a chart.
  With falls omitted, the baseline is the same map and profile before WP6, with two independent changes
  wherever they apply. At a brink that needs ruling 1's bank calculation, the GPU map keeps the upper
  reach on the lip and gives the receiving body its water and shore margin against the rock, even with
  interaction off. With interaction on and currents varying within one wet region, ruling 5's
  [current ladder](#rings-on-running-water) adds its weighted interaction shader, carriage solves and
  per-cell storage. Where neither applies, shader text, pass lists and storage match pre-WP6 exactly.
  In each case the sheet and plunge contribute zero shader text, passes or storage.
- **The physical profile**, never a quality setting (C04): the flow samples and the gauge's mix, the brink rule,
  the chop's law and bands, the loss, the sheet's laws, a heavy fall's threshold, stand-off, spray reach and
  amount of spray, the wave share and the segments of a plunge.
- **Limits are inputs.** The flow bands are layers of the cascades' arrays and the samples layers of a chart's,
  counted against the capability record at preparation.
- **Knobs**, in `EFFECT-GRAPH`'s list with a declared invalidation: the flow bands' cadence, and the sheet's
  spacing along its path. Neither changes what a query returns: the cadence is the display's, and
  [a query's demand](#the-flows-own-waves) runs the bands whatever it is set to.

### Check that it can work

- **R1.** Parts 1, 2 and 6 run the scheme: at rest, a jump within a cell of its closed form, friction against a
  made bed, a steep thin sheet, a pool level to 15 mm behind its sill, a narrows where the water quickens 2.5
  times as its width falls to 40%, and discharge the same through every section within 0.2%. The reproduction
  is first order in space and 64 by 16 cells in plan. The solver in Rust, its second order and a whole valley
  are unrun; WP1 is the first.
- **R2.** Part 2 gives the chop's size along a section from the law. That two bands at those sizes, carried by
  the current, read as a riffle and not as a small sea is unrun; WP5 is the first look ([risk 2](#risks)). Carriage
  by two cross-faded samples is Uncharted 4's, and `WATERS` WP9 measures it.
- **R3.** The current is the map's and the query is `WATERS`'. Unrun here. That a float's answer over a riffle
  does not change with the bands' cadence or the camera follows from the schedule alone: the bands are a
  function of `t`, and [a query's demand](#the-flows-own-waves) evaluates them on the frame that answers. WP5.6
  is the first run.
- **R4.** Parts 2 and 6 put the loss at the ledge, the chute and the rock. How much foam that power makes with
  the shallows' constant is unrun; WP5 records it.
- **R5.** Part 4 is arithmetic, and a section for the depth at a lip. The rejected WP6 takes establish the starting look. The revised drawing still needs the
  [waterfall inspection](#waterfall-inspection).
- **R5, the heavy fall.** Arithmetic only. On the island's drop of about 2.5 m the water lands at about 7 m/s.
  Spray launched at a quarter to four tenths of that rises 0.16 m to 0.4 m: above the pool's waves at the
  foot, and well inside a reach of half the fall's height. Outer layers 0.3 m apart at the foot stand 0.06 rad
  apart from beside at 5 m, about 70 pixels of a frame 1280 wide at a 60° view, so layers passing over one
  another can be seen. The look is unrun. WP11 provides the first takes of the additional flood layers, and [a stop rule](#the-heavy-fall-at-the-highest-gauge) bounds it.
- **R6.** Part 3, in section, for cells both samples wet; parts 8 and 10, in plan, for what is wet between
  two samples: a hollow behind a ridge, and a reach that goes from dry to running. Both work on levels
  written by hand. The solver's own samples of a valley, and its own lip that starts to run, are unrun; WP3
  tests them.
- **R8.** Part 7 is arithmetic on part 2's flow. Part 9 steps two ring sets at once on a pool and a riffle in
  one region, in section. Part 11 is the span of the carriage currents round a bend, and part 12 what the
  blend costs a ring's height energy, in plan, from the step's multiplier, with one set of weights in every
  cell. The ladder stepped in plan and on the GPU, and a ring crossing weights that change along a bend, are
  unrun; WP6.10 is the first.
- **What the looks cover.** The island's fall is about 4 m. WP6 judges it from 2 m to 200 m at its lowest and
  middle gauges, and WP11 at its highest ([the heavy fall](#the-heavy-fall-at-the-highest-gauge)). Falls of
  other heights in R5's range, 0.75 m to 12 m, are held to the sheet's closed forms (WP2.4) and are not judged
  by eye, as sheets or as layered falls: the ledger says so until a game shows one.
- **Cost.** Unrun. WP1 records the solve and WP4 the first frame.

## The system as it runs

| State | Owner |
|---|---|
| The solver, the brink rule, the energy account, the wetting gauges, the river file's writer | `thrum-river-model` (this module), on `thrum-water-model`, no GPU dependency |
| A river's samples and gauge in the map's function; brink ends; fall records and the sheet's f64 reference; the plunge's births and impulses as a function of the tick; the flow bands' spectrum, evaluator and gains; the river file's reader | Files this module adds to `thrum-water-model`, and its changes to the map's function there under [rulings 1 to 3](../ARCHITECTURE.md#seam-rulings-for-rivers) |
| Samples and wetting gauges in the map on the GPU; the flow bands' passes; births from loss; sheets; plunges; the current ladder | Files this module adds to `thrum-water` and `thrum-sea`, and its changes there under rulings 2 to 7 |
| The map, the surface, optics, the query, interaction waves, foam, carriage | `WATERS` |
| The rivers' declarations, the island's valley, spring, sill, rocks and cliff, Manning's `n`, the river selection, the river controls | `examples/water` |
| Sky, Sun, air, the lent Sun visibility | `ATMOSPHERE` |

**A frame, in order**, for what a river adds to [`WATERS`' frame](../WATERS/DESIGN.md#the-system-as-it-runs).
`upload` takes the gauges with the page's stages. `simulate`, with the cascades and before the query's
dispatch: the flow bands at `t`, on a frame the display's cadence or
[a query's demand](#the-flows-own-waves) asks for them. `simulate`, on a frame that advances the tick: births from loss with the foam's births; the plunges'
births and impulses; the interaction step with each region's current ladder. In `after-opaque`, draw the
airborne sheets (and a heavy fall's extra masked layers and clumps), then gather. Draw the chart, wet
approach and receiving pool in the water surface pass, then composite the local soft spray and mist.

**Creator journey.** A game declares a river: a rectangle, its sources, the bodies it may reach, Manning's `n`
and its flow samples. It adds the capabilities it wants to its water profile. A build step, or a native game's
first preparation, solves the river and stores it. The game sets a spring-fed river's stage with the tick, as it
sets a lake's. Moving a rock, a sill or the valley changes the key, so the river is solved again and its foam,
its relief and its falls move with the ground. Changing a river's declaration rebuilds the water, as changing
any body does.

**The example scene.** `examples/water` gains a **river selection**, off by default
([ruling 6](../ARCHITECTURE.md#seam-rulings-for-rivers)). With it on, the island has a valley in the hills above
the lake with a spring, a riffle, a pool behind a sill, a narrows with rocks and a fall of about 4 m into a
plunge pool that runs on to the lake; and the river from the lake to the sea is solved, in the channel's cut,
in place of the hand-made chart. The plunge pool is a reach and not an arm of the lake's basin, so it has a
current, which draws the fall's foam off toward the lake. With it off the island is what `WATERS` built, to the
byte.

## What RIVERS asks of other modules

Settled in [the module list](../ARCHITECTURE.md#seam-rulings-for-rivers), each built by this module's builder in
`WATERS`' crates, with no item, test, bound or reference of `WATERS` or `SEA` changed and all kept passing. A
scene with no river and neither capability compiles to the shader text, passes and storage it has today.

1. A chart's end may be a brink (WP2), and the water below a fall stands to the rock under it (WP6).
2. A chart may hold several flow samples that a gauge reads between, with a wetting gauge for each cell (WP3 on
   the CPU, WP4 on the GPU).
3. Flow bands: wave layers the wind does not fill, at gains a chart holds (WP3 on the CPU, WP5 on the GPU).
4. Births from a chart's loss and at a plunge (WP5 and WP6), which `WATERS`' design already books.
5. A current ladder in the interaction step (WP6).
6. A river selection in `examples/water` (WP4).
7. The water contribution draws the airborne sheet before its gather, the wet approach with the ordinary
   surface and soft spray after the receiver (WP6, parked). The heavy fall adds masked layers and clumps to
   the sheet pass (WP11, parked). Water's direct Sun on the river surface and foam takes the lent Sun
   visibility (WP7, after `WATERS:WP16` lends it; waterfall shade follows when WP6 and WP11 reopen).

Used as built: the chart and its joins, carriage, the foam stocks, impulse records, the query, the foam
pattern's lease, the typed controls. Nothing is asked of `EFFECT-GRAPH`, `ATMOSPHERE`, `CONTENT-LOOP` or
`SCENE-VIEWS`.

## Cost account

Estimates, unmeasured.

| Work | Rate | Size | Estimate |
|---|---|---|---|
| The solve | Prepared, once for each flow sample | Wet cells times steps. A 350 m stream 4 m wide at 0.25 m cells is 22,400 wet cells and about 24,000 steps: 540 million cell updates a sample (part 5) | Tens of seconds a sample on one core; WP1 records it. Each cell's own time step saves a third; a filled start and a coarser grid first save little in a section |
| A river file | Loaded at preparation | For each reach: its rectangle's cells × samples × 7 values at 16 bits. A 300 m by 30 m reach at 0.25 m cells with 6 samples is about 12 MiB | Cutting a winding river into more reaches is the remedy where a rectangle is mostly ground |
| Samples in the map | Every read of a chart with more than one sample | Two layers in place of one, and the wetting gauge | Three reads on river pixels; none elsewhere |
| Flow bands | Frame, at their cadence while a chart with a flow gain is inside a view's reach; and every frame that answers a query point over such a chart, wherever the camera is | Two transforms of 256² and their mips | About half the cascades' cost again; two more layer reads in the surface where a gain is not zero. With a float on a river the cadence saves only repeat frames, half the frames at a 60 Hz tick and 120 Hz |
| Births from loss | Tick | One read of the chart's loss in the foam's births | Inside the foam's pass |
| Shaped sheet, whitewater and impact spray | Per visible fall per presentation | One core, one masked foam overlay and one local particle batch. The pool shades its existing surface. Fragment cost follows projected coverage and overlap. | Depth-test the core first, mip the tile and reduce silhouette detail and spray at distance. See the WP6 cost record below. |
| A heavy fall's layers and spray | Frame, while a fall above the profile's threshold is in view | The sheet's pixels once more for each outer layer, and the spray's cards along the plunge line, masked and depth-tested | Unmeasured. Several times the sheet's cost on the fall's own pixels and nothing elsewhere; WP11.6 records it |
| Plunges | Tick | A record and a birth for each segment | Negligible |
| The current ladder | Tick, for each region whose currents differ | One more transform back for each carriage current beyond the first at each ladder depth, inside the profile's 16 solves a level; choosing the currents is CPU work when regions are labelled | Up to four times a still region's step where a pool and a riffle share a window; nothing on still water or a uniform current. WP6.8 records it |

Records and tripwires are [`WATERS`'](../WATERS/DESIGN.md#cost-account): `scripts/water_cost.py`, with scenes this
module adds, and `scripts/river_cost.py` for the solve. Shared-load timings are tripwires. The owner
requires a clean matched comparison for WP6.8 against the whole-frame interval below.

**WP6 cost record.** The M3 Max interval at 120 Hz is 8.33 ms for the entire frame. The existing
2560×1440 water-on/off pair includes the whole water system. Its shared-load timings and overlapping
late pass timestamps leave the waterfall's incremental cost unresolved. Retain that series beside WP5.
[Prior WP6 record](../../../.orchestrate/evidence/RIVERS/WP6/fall-cost.json)

**Measure the drawing change on the same scene.** A uses the restored renderer at `3831eb794`.
B uses the renderer that passed the whole-fall inspection. Give both the **same revised island**,
cooked bed and river, surrounding engine revision and measurement code. A separate comparison worktree
can pair the control drawing with those common inputs. Record source, product and loaded binary/Wasm
identities for each arm. Use gauge 0.5, identical camera, ticks, light and warmed interaction state,
with the fall filling a third of the view. Keep recipe, quality tier and actual drawn extent matched
within each host. Use the 67% panel output (2316×1497) on the M3 Max with 120 Hz requested and a
2316×1497 backing store on hardware Chrome. Record actual output and internal resolution for each
arm. At a drawn extent of 1158×749 one full extra layer over a third of the view covers about
0.29 million additional pixel samples. [Project workload](../V1-FRAME-COST/DESIGN.md#the-comparison)

**WP6.8 unloaded measurement sitting.** Build both release arms first. The lead schedules an unloaded
window for these measurements. Run one host at a time with capture off, in A/B then B/A order after
the same warm-up. Record power mode, thermal state, CPU/GPU activity and concurrent build, test and
capture processes before and during each arm. Repeat a contaminated pair. A free GPU lock or a load
average taken at launch cannot establish an unloaded run. Keep the shared-load figures as history.

For tick and intervening frames separately, report sample counts, p50/p95 CPU preparation, whole-frame
GPU span, observed intervals and count over 8.33 ms. Show paired changes and repeat spread. Use GPU
timestamps bracketing the actual fall draws on Metal. For draws separated by other work, report each
disjoint interval, excluding the intervening work and nested or overlapping pass times. Whole-frame
completion and Chrome callbacks have their own clock labels. Record Chrome GPU times where supported,
and the queried capability and paired submission/completion or callback measurements otherwise. Show
the headroom or overrun for frame work and intervals against 8.33 ms beside each paired change. Report
submission-to-completion latency separately because it includes time in flight. Identify any overrun
present in both arms separately. Certification of panel cadence belongs to presentation.

**Measure projected spray overlap.** Replay the exact submitted spray primitives, instance count,
deformation, view and viewport of the timed samples in a separate untimed diagnostic on each host and
arm. Rasterize clipped spray triangles at the drawn pixel centres, counting each covering primitive
before depth rejection or alpha discard. Report summed coverage (with multiplicity), distinct covered
pixels and their ratio in layers per covered pixel, plus peak layer count. An arm with no spray has
zero covered pixels and an inapplicable ratio. Keep the draw/vertex counts and uploaded bytes beside
the measurements. This shows the raster footprint even for a large card with a nearly empty mask.
WP6.8's checker validates the measured counts and ratios, scene and renderer identities, host activity
records, matched pairs and tripwire dispositions. An estimate from the number of cards cannot pass.

**Candidate budget.** At middle gauge allow one core with thin edges, one displaced foam overlay and up to
128 visible spray and mist quads combined per fall. The core includes the approach and its translucent
upper sheet. Count the mist cards in the projected-overlap replay alongside the ballistic spray. Cull
the batch with the fall, share immutable geometry and textures, and put the boil in the receiver's existing shading. Zero new full-screen passes. The quad
cap bounds airborne geometry to 256 triangles. Large quads can still cover many pixels, hence the measured
overlap on each host. Report observed instance counts and passes beside that replay.

The runtime allowance is the control's measured headroom in the 8.33 ms whole-frame budget at the matched
67% workload. If the control already overruns, the allowance for additional sustained frame time is zero
within the paired repeat spread. Include the pool material, texture assets and spray in the identity of B and restore A's
corresponding shading in the control. Replace packet-specific file and buffer names in the cost inventory with
the resources actually drawn.

For tick and intervening frames separately on each host, compare p50 CPU preparation in both pair orders.
On Metal also compare the interval between successive frame completions and the whole-frame GPU span.
On Chrome compare the callback interval, CPU frame-call time and whole-frame GPU span where available.
Any of these measures fails the budget if B exceeds 8.33 ms in both pairs and both B−A increases exceed
that measure's repeat spread (the larger of the two within-arm differences, in absolute ms).

Chrome can have two frames in flight. Use submission-to-completion latency to explain where time went.
To establish a miss from latency, match each completion to that frame's target deadline. Compare p50
lateness (completion time minus deadline) across the same pairs and frame classes. A positive p50 in B
in both pairs, with both B−A increases beyond its repeat spread, establishes a candidate-caused miss.
Without matched deadlines, latency alone leaves the budget unresolved.

With zero repeat spread and other costs held steady, the checker gives these verdicts in both frame classes.

| Paired observation (A to B) | Budget verdict |
|---|---|
| Chrome GPU span rises from 7 to 11 ms at a steady 16.67 ms callback. | Fail |
| Metal completions move from 8 to 12 ms apart at a steady 7 ms GPU span. | Fail |
| Across 120 Chrome frames, GPU span rises from 6.5 to 7.5 ms and submission-to-completion latency from 8.5 to 9.5 ms. Completions stay one refresh apart and every frame meets its second-refresh deadline. | Pass |
| Paced Chrome callbacks hide execution cost and the other measurements cannot settle headroom or added overrun. | Inconclusive |

The checker requires a conclusive pass for both frame classes on both hosts. Retain the measurements
with their verdicts. A failed budget or geometry limit ends the candidate unmerged.

## Risks

1. **The solve is slow, or will not settle**: a pool that sloshes, a wet and dry edge that flickers. Early sign:
   WP1's report. The designed remedies are each cell's own step, a start from filled pools, a stopping rule on
   discharge between sections, and a coarser grid first. The wrong fix is stopping on a step count.
2. **Flow bands read as a small sea, or pulse.** Early sign: WP5's first captures. The designed remedies are the
   bands' sizes and spectrum, a period that varies from place to place (`WATERS`' risk 13) and `c`. The wrong
   fixes are a painted amplitude and a scrolled normal map.
3. **Too much foam, or none.** One constant serves a beach and a ledge. Early sign: WP5's record of cover at the
   test valley's stations. The designed remedy is a constant of the water type for flow, recorded with its
   reason. The wrong fix is foam where the surface is steep.
4. **A curtain seen from the bank.** The 28 November takes show the cliff through the middle body,
   thin regularly spaced strands and a hard foam band. Check the [waterfall inspection](#waterfall-inspection)
   in motion. If the bank dominates, inspect the body coverage before tuning its colour. If the front reads
   well and the flank fails, record the view of the crest, sheet silhouette and spray at which the illusion breaks.
   The [flood refinements](#the-heavy-fall-at-the-highest-gauge) have a separate stop rule.

5. **A seam where a river meets a lake, a fall's foot or the sea.** Early sign: WP4's joins. The map's joins are
   `WATERS`'; the solve gives a level at each end that already matches the body there. WP6 found one at the
   fall's foot, where the pool began a cell out from the cliff, and
   [the water below now stands to the rock](#falls-inside-the-solve).
6. **`WATERS` moves under this module's changes**, since both builders edit its crates. Early sign: a rebase
   that fails `WATERS`' tests. Each ruling keeps its change behind a declaration that existing scenes do not
   make, and each work package here runs `WATERS`' tests.
7. **A reach's rectangle is mostly ground.** Early sign: WP4's bytes. Remedy: more reaches.
8. **Samples in the map cost the surface too much.** Early sign: WP4's record. Remedy: mix the two samples into one
   set of layers when the gauge moves, a few times a second, and read one.
9. **A steady flow looks frozen**: nothing surges. Early sign: WP5's sequences. The flow bands, the carried
   cascades and the foam are what moves; a slow wander of the gauge is the game's. The wrong fix is noise in the
   level.
10. **The current ladder multiplies a window's solves** where a pool and a riffle share it. Early sign: WP6.8's
    record, and carriage currents dropped in WP6.10's report. Remedy: fewer carriage currents, which part 9
    prices at 1.3% of a midway wave's energy a second for two. The wrong fix is one current again.

## Proof and builder handoff

[`WATERS`' handoff](../WATERS/DESIGN.md#proof-and-builder-handoff) holds here word for word: targets, capture,
cost records, looks, the `gpu` lock, exact baselines, tests that hold no game content, Broadsides and
dependencies. In addition:

- **Scratch and evidence.** `tmp/rivers-<work-package>/` and `.orchestrate/evidence/RIVERS/`. Copies are listed in
  `.orchestrate/evidence/RIVERS/PROVENANCE.md`; none is expected.
- **`WATERS`' crates.** A change inside a file `WATERS` wrote is one a ruling names, behind a declaration no
  existing scene makes. Anything else it needs is a proposal in this module's log.
- **The bar.** `WATERS`' handoff carries [the owner's bar](../../../ORCHESTRATE.md#what-is-proved-and-how-hard) of 17 November 2026,
  and it holds here: WP4 to WP7 pass on their look and their speed, and what a game reads is tested against
  `thrum-water-model`: the river in the map and the query at the tolerance `WATERS` WP4.1's test states, and
  the flow bands in the query's answers (WP5.10) at the one `WATERS` WP5.1's test states, the same to the bit
  at any cadence and camera (WP5.6). The look of the sheet,
  the flow bands and the river's caustics is not held to an f64 reference or to a bound measured first, and
  nor are the rings: WP6.10 compares the step with itself. Parts 1 to 10 are the source of the bounds WP1 to WP3
  were proved with and of WP6.10's carriage figures, and part 12 of its half.
- **The depth a river writes (WP4.3).** Lead's decisions, 26 November 2026. Five reviews failed WP4.3 on one
  clause, the depth the water writes inside a river, each at a place, a time or a camera the one before had
  not tried:

  | Review | Reading against the allowance | What it was |
  |---|---|---|
  | 1 and 2 | 1.4 mm and 5.2 mm against 0.040 mm | The wrong size of bound for a pixel. Set to 0.010 m (below) |
  | 3 | 147 mm against 0.010 m, with the swell's choppiness on | A fault, fixed: the draw reads the column where the ray meets the water, and undoes the swell's sideways displacement there as the query does |
  | 4 | 423 mm against 0.010 m at the tidal mouth in a trade wind | A fault, fixed (below) |
  | 5 | 19.13 mm against 0.010 m from a bank camera; 0.0056 mm at the same place from above | No fault that shows. The clause was open, and is closed (below) |

  - *The fault at the mouth, and the rule it leaves.* Near a mouth the draw mixed the river's wind-wave motion
    into the receiving body's, while the body query moved the wind's waves with the river's own current and
    track. The two surfaces stood up to 0.42 m apart in a trade wind, so a float rode a surface that was not
    drawn. Through a receiving transition the draw and the query now take one wind-wave phase, the receiving
    body's, which the prepared join selects; the bulk current is still the map's. After the fix the two agree
    within 0.077 mm over 180 frames at the review's place, and within 0.231 mm at 143 places for each of four
    gauge settings. One phase for both readers is the rule: a change to how waves cross a mouth changes the draw
    and the query together.
  - *What the fifth review found is not the depth buffer's precision.* The scene's depth is reverse-Z in
    32-bit float: one step at 7 m is 0.4 µm, and a world coordinate at the island's rivers steps by 0.031 mm.
    The reading was the same at 1281×721 and at 321×181 (19.13 and 19.14 mm), and from above the same place
    read 0.0056 mm. It is the residue of the fragment's own search for where an oblique ray meets the waves,
    which ends after eight steps with its best candidate, on a ray that runs nearly along a wave's face. Two
    frames of 394 read over 0.010 m. Closing it costs steps in every river pixel, and it does not show: the
    waves there stand 0.16 m, the float is 0.40 m across and draws 0.33 m, and 19 mm at that camera is 3.5
    pixels of a 2560×1440 frame. By [the bar](../../../ORCHESTRATE.md#what-is-proved-and-how-hard) the draw
    passes on its look, and a guard that costs more than its fault is not written.
  - *Why the clause is closed.* A bound on any pixel from any camera has no end: each review can find one more
    pose. The clause now names its two cameras, its places and its 7 s, and no other camera, place or time
    decides it. The look from both cameras is judged by eye, which is the proof that a float sits on the
    water; the numbers are a guard against a fault of the kinds in the table.

  Each of WP4.3's bounds is set at the size at which its fault shows:
  - *The map's rows, at the tolerance `WATERS` WP4.1's test states.* The map is what the query, the floats and
    the surface all read ([ruling 2](../ARCHITECTURE.md#seam-rulings-for-rivers)). A wrong sample mix or wetting
    gauge there is silent in a frame and costly to a game, and a compute pass reads the rows exactly.
  - *Along a river from 2 m straight above, within 0.010 m.* 0.040 mm is no bound for a pixel. It is about one
    single-precision step of a world coordinate at the island's rivers, so a place rebuilt from a frame's depth
    barely resolves it. The drawn surface is a mesh that carries its wave displacement between vertices,
    where the model evaluates each place; the two part by millimetres where the level curves and where the
    swell enters, smoothly, with nothing drawn beside the water to show it. 0.010 m is the size this design
    already works at: between samples the mix is itself up to 5.6 mm from a solve at that level
    ([part 3](#a-river-answers-its-source)), and WP9's off-sample comparison allows 1 cm. At 0.010 m a
    waterline moves at most 0.1 m on a bank of 1 in 10, and a float, which rides at the query's level, sits
    at most 1 cm off the drawn surface, inside its own bob. This camera holds every fault that does not depend
    on the view: water drawn from the wrong sample or off its chart, and the two fixed faults in the table,
    each wrong by centimetres or more from any camera. It is read along each river's whole wet length and off
    the mesh's vertices, because the first two reviews found their misses between the stations the test had
    chosen; against `thrum-water-model` with the swell alone, and against the body query with the wind's waves
    running, since the query is what a float rides and the f64 comparison is run with the wind's cascades cleared.
  - *Along a river from the bank, within the greater of 0.010 m and 4 pixels.* The camera is the fifth
    review's: 2 m above the water and 6 m from the place it is aimed at, across and downstream, with a 55°
    field of view. What a wrong depth can show is the water cutting a float or a bank at the wrong height, and
    on screen that is the miss in height as the camera sees it. So the allowance is a count of pixels: with
    `d` the distance from the camera to the place read, `θ` the ray's angle below the horizontal and `ω` the
    angle one pixel of a 2560×1440 frame takes at that field of view (`2·tan(27.5°)/1440`), it is
    `max(0.010 m, 4·d·ω / cos θ)`. That is 18.7 mm where the camera is aimed (6.1 m, 19°) and about 21.5 mm at the
    fifth review's reading (7.1 m away), and it grows with distance and as the view flattens. The count of 4
    is not derived from precision. The lead ruled the fifth review's reading, 3.5 pixels, no fault, and 4 is
    that rounded up: about a twentieth of the float's width at that camera, where a search that failed outright
    would leave the mesh's own depth, off by a share of a 0.16 m wave, or 30 pixels. If the count proves wrong
    the owner changes it in [the plan](PLAN.md#open-for-the-human); no review widens the cameras.
  - *Either side of each wetting, drawn wet or dry as the map has it.* Design review, 26 November 2026. The
    map's rows can be right and the draw wrong: water drawn in the hollow from the upper sample while the
    ridge is dry is a pool cut off from its source, with every wet place at its height and every join whole.
    So the scene that proves [the wetting gauges](#a-river-answers-its-source) in the map is drawn too, and
    read from above at the hollow and along the dry reach at gauges either side of each wetting: where the map
    has the place dry the water writes nothing above the ground, and where the map has it wet the written
    depth is within the same 0.010 m. That allowance holds wherever water is drawn, and excuses none drawn
    where the map has none.
  - *Across each end's edge, at that tolerance.* A step there is a crack along a line, seen from the bank
    however small, and [risk 5](#risks) is this. The step is what the two sides differ by beyond what the
    model's surface differs by between the same two places, so a wave both sides share cancels and the
    tight bound is one a frame can meet: WP4 measured 4.8 µm at the worst.
- **The foot of a fall (WP6.12).** [The water below a fall stands to the rock](#falls-inside-the-solve) is a
  rule of the map, so it is proved where the map is read: `thrum-water-model`'s answers down the rock, and the
  GPU map's against them at the tolerance `WATERS` WP4.1's test states. A patch drawn over the gap by the sheet
  or the surface would pass the look and leave a float, a ring and the foam with no water there. The look is
  WP6.5's. The answers are sorted by the bed's height against the receiving level, so the item holds the
  shore margin `WATERS` WP1.13 already gives a bank, and a map that cut the receiving body off at its still
  level would fail it. The drowned fall's refusal is proved by four falls, each with a twin that prepares.
  Three are drowned only at the top of a range and prepare when that range stops short of the lip, so neither
  refusing every fall nor testing the lowest level passes; the third is backed up by a lake the reach joins.
  The fourth is drowned only at a lake stage inside the range and clear at both its ends, and its twin, with
  the same lake and a lip above the map's highest level at the foot, prepares, so comparing the ends of each
  range does not pass, and neither does refusing every fall a lake backs up. A reviewer's question holds that
  the refusal is one comparison for every kind of receiver, over the whole of each range, which is why a sea
  has no case of its own. `brink_end` and `falls` were written to the rule this replaces: a case of theirs that pins ground under
  the receiving level, or on the receiving body's shore margin, as no body changes to this rule, and nothing
  else in them does. The island's plunge pool stays a reach, because a basin has no current to carry the foam
  off, which WP6.3 and WP6.5 need.
- **The parked waterfall and heavy fall (WP6 and WP11), and river shade in WP7.** With WP6 and WP11 parked
  until after the forest valley showcase ships, WP7 qualifies only the delivered river slice (the spring
  stream, its flow bands and foam, and the lake-outlet river). The [waterfall inspection](#waterfall-inspection)
  owns the parked WP6 look and its handoff to WP11. When reopened, WP11 judges the flood in the side and bank
  views, and WP11.1 checks the flood layers against [the heavy fall design](#the-heavy-fall-at-the-highest-gauge)
  and each reader against [the plunge calculation](#the-plunge). The following cases govern the parked
  waterfall items and WP7's river-shade proof.
  - *In Chrome (WP11.5).* The curtain from beside and the strand ends from the bank are judged in Chrome's own
    `realtime` takes. The script's case alone would pass WP6's sheet, which reaches the pool, speeds up and
    makes foam.
  - *The sheet on Metal (WP6.1).* In `falls_gpu`, replace the five fixed path-depth assertions. On the
    small fall, use the trickle and flood at both receiving stages. In the region between crest and
    pool, select opaque sheet interiors from their drawn coverage. Compare the submitted depth there
    with the projected depth of the nearest drawn opaque face covering the pixel centre. The test can obtain
    that reference by rasterizing the displaced faces with their opaque mask and ordinary hardware depth.
    At the trickle, also select a visible opening between strands by coverage. Its depth must match
    the same frame with falls off. Put opaque rock in front of a selected face and read the rock's
    colour and depth there. Require each selection to contain a pixel. For motion near the lip and foot,
    track features selected from submitted coverage there. Remove the checkpoint's 0.55 m path-envelope
    assertion, packet-ID reference draw and fixed ballistic pixel probes. Use the submitted sheet and foam
    triangles for the independent depth reference. A legitimate open sheet and authored optical contact
    can pass. Far depth written over nearer rock, missing motion, and a dry lip drawing water still fail.
  - *The heavy fall on Metal (WP11.4).* Keep WP6.1's coverage and rock case on its profile without a
    heavy threshold. The flood case runs on each recipe that draws the highest gauge and samples its
    own submitted coverage and openings. Depth within the recipe's declared distance of the
    path is not enough at a covered place: a layer drawn 4.75 m from the camera could write the path's 5 m, pass
    in front of a ledge at 4.9 m and leave a depth behind it. So the case also stands an opaque test surface
    0.05 m nearer the camera than the depth it read at each covered place, and the frame drawn must show the
    surface there. Water drawn nearer than the depth it wrote covers the surface and fails. The 0.05 m is a
    stand-off for the test, small beside the distance a recipe declares and far above the depth's precision
    at these cameras. The surface stands in front and not behind, so a recipe that thins its water against
    the scene behind it passes.

    For the second surface, use the test profile where the outer stand-off is at least 0.2 m. At a
    covered pixel above the spray, take the nearest opaque core and outer faces along the same camera ray
    from their displaced geometry. Place a ledge halfway between those faces in camera depth, with
    the outer face nearer. Draw the same camera, time, core and ledge twice, suppressing only the outer
    layers in the control. Require a ray whose pixel shows the ledge's colour and depth in the control
    and outer water with depth in front of the ledge in the full draw.
    A core clump already in front of the ledge disqualifies that pixel in the control. Testing the layer
    at the occluded core would leave the ledge visible, and writing the core depth would fail the depth read.
  - *The spray's motion (WP11.4).* A clump with missing motion can rise and
    fall back in WP11.3's takes and still tell the reconstructor it stood still. The case finds the spray by
    drawing the same frame with the profile's amount of spray set to nothing: the spray's places are those
    the frame covers nearer with spray than without. It takes a clump that stands apart from the others in
    two successive frames and has risen at least 2 pixels between them, and compares the motion written on it
    with the shift of its coverage, which the test measures itself, within 1 pixel. No motion fails, and so
    does the downward motion of the water behind a rising clump.
  - *The spray and the receiving water (WP11.4).* The island's plunge pool stands at one level at every gauge
    ([WP6's audit](../../../.orchestrate/evidence/RIVERS/WP6/revised-flanks-audit.log)), so no take on the
    island moves the receiver. WP6's small fall has a pool with a stage range of 0.33 m. Raised through it at
    a fixed gauge, the free path meets the water about 0.33 m higher and 0.09 m nearer the cliff, and the
    stored path is the same. A spray fixed on the stored path does not rise at all. One born on the plunge
    line rises with the pool, less the loft its drop, now a ninth shorter, costs it, and the test's own
    profile keeps its spray low enough that this loss is small beside the rise. So the highest place spray is
    drawn, over one run of ticks as long as a clump's flight, must rise by at least 0.11 m, a third of the
    pool's rise.
  - *Between two ticks (WP11.4).* The two settled levels cannot tell which reading of the map the foot was
    drawn from, since over settled water the readings are the same. So the pool is also raised from 0 m to
    0.33 m in one tick, and a frame is presented halfway through it, which shows the pool at 0.165 m. A second
    scene holds its pool at 0.165 m and presents a frame of the same tick and time. The spray is a function of
    the display's time and the plunge line at it, so the two frames draw the same spray, and the highest place
    spray is drawn must agree within 0.03 m. A foot drawn from the tick's plunge line stands that place about
    0.165 m higher, less the little loft the shorter drop costs, and fails. The other mistake is caught in
    the pool's case: the frame of the rising tick is presented a quarter of the way through it in one run and
    three quarters in another, and the plunge sources and impulse records submitted must be the same to the
    bit. Sources placed from the displayed pool differ between the runs, by 0.165 m of level. The motion
    through a rise is not measured: WP11.1's question holds it, and the settled case above measures that a
    clump writes its own motion.
  - *The pool (WP11.4).* One camera and least amounts of foam and rings cannot tell the fall record's sources
    from sources that follow the camera, or from sources the spray has added to. The sources the engine
    submits are compared to the bit across two cameras that both hold the foot in view and one turned away,
    across the recipes, and with those recorded before the drawing changed.
  - *The spray (WP11.3).* Spray painted in place would pass a still. One take lowers the gauge from its highest
    to a dry lip, and the spray must thin and go with the fall, and none may drift off or hang.
  - *Light (WP7.3, and waterfall shade on reopen).* WP7 proves ruling 7 on the delivered river surface and its
    foam: with half a reach and its foam in a wall's shadow, the shadowed half's direct Sun is under 2% of the
    lit half's while its sky light is unchanged, and a scene without shadows draws as before. The stills in
    WP7.4 and WP7.6 show the look on the stream and the river from dawn to night and across the valley wall's
    low-Sun shadow, while `river_shade_gpu` in `water-scene`'s one test binary `it` runs with a GPU required so
    a Mac without Metal fails rather than skipping. Waterfall shade and dusk/night inspection on the sheet,
    outer layers and spray return with the reopened waterfall packages after the showcase ships; meanwhile
    `E1.rivers` records waterfall rendering (`WP6` and `WP11`) as parked and unqualified.
- **Maturity.** A ledger row for `E1.rivers` is added in WP4 and kept current.

### WP6 contract checks

After WP6.14 passes on both hosts, use the submitted-coverage proof above for `falls_gpu`. Keep
`water-scene::falls_gpu` within its four existing device-requiring test cases in `.config/device-tests.tsv`
under [the GPU test count ratchet](../../../ORCHESTRATE.md#what-keeps-the-merge-tier-fast), placing pure
transition-curve geometry checks in CPU unit tests.
For the wet approach, view the small Metal fall's clear, shallow chart obliquely at middle gauge.
Use a marked bed that distinguishes a refracted sample from the bed seen straight through. Take one
interior pixel on the river grid and one on the connected approach, straddling the upstream mesh
boundary while both still cover chart water. At each pixel resolve the same refracted bed marking
as ordinary chart water drawn over the same bed at the same time and read back the projected depth
of the displayed river surface. A change to straight-through bed colour or to bed depth fails independently.
For WP6.1 compare prepared shader text, passes and allocations on the 0 and 0.65 m/s charts,
WP6.10's pool and riffle, and WP6.12's one-cell cliff (`receiver_bank(1, false)` with interaction off).
Reuse the cliff's Metal map readings at both receiver stages. Exercise the
[moving-foot reproduction](../../../.orchestrate/evidence/RIVERS/WP6-review.md) and its undrowned twin.

For WP6.10, name the body the interaction windows follow and attach both five-second Metal tests with
falls off. Run them with `THRUM_REQUIRE_GPU=1 cargo test --release --locked --offline -p water-scene --test current_ladder_gpu -- --ignored --nocapture --test-threads=1`.

## Open questions

| Question | Settled by |
|---|---|
| What does a solve cost in Rust, for the test valley and the island? | WP1 and WP4 record it |
| Does `c = 2` read right, and do two bands suffice? | WP5; [risk 2](#risks) |
| Does the shallows' birth constant serve a river? | WP5 records the cover; [risk 3](#risks) |
| What wave share makes rings that read? | WP6.5's look, tuned by eye from 0.1 and recorded. The fall's power is a diagnostic ([the plunge](#the-plunge)), and no item asserts it |
| How many reaches does a winding river need? | WP4's bytes; [risk 7](#risks) |
| What whitening length and tear thickness read right on the island's fall? | WP6.4's look at the lowest and middle gauges, tuned by eye from the first profile's and recorded ([the fall's sheet](#the-falls-sheet)) |
| Does the layered fall clear the curtain and the hard ends? | WP11's first takes, under [its stop rule](#the-heavy-fall-at-the-highest-gauge) |
| What threshold, stand-off, spray reach and amount of spray read right on the island's fall? | WP11.2's and WP11.3's looks, tuned by eye and recorded |

## Compact river solver fixtures (WP8)

Use small CPU fixtures for the listed cases. For closed-form, stopping and serialization checks, use a
short reach with enough steps to exercise the solver and its report. Keep the terrain features the other
assertions distinguish: riffle and pool, sill and narrows, ledge and rock, and the lake joins. A cost
comparison must still double dry padding around the same wet reach. Where a test reads a gauge, flow band,
or fall record, use only the samples and geometry needed to exercise the interpolation, wetting and
dry-reach cases. Use already-made charts for checks whose subject is sampling, with the solver-to-chart
and river-file round trips still exercised by the tests that own those boundaries.

## Compact chart gauge and determinism fixtures (WP9)

The chained-gauge test builds two 136 × 64 lake valleys at 0.25 m spacing, solves both across their
gauge samples and solves the lower valley again at an interior gauge. Most of that work sets up a
map test. Use compact charts for the lake → upper chart → lower river chain, with a gauge point
between four cell centres and sample endpoints and intermediate levels that change the lower
charts and falls. Keep refusals for a chart source without a place, a non-chart or out-of-footprint
source, a self-source, insufficient gauge range, reusing a chart already in a river, and a
manual gauge write to the dependent river. Compare the lower charts with the independent sample
mix at wet points beyond join blends and check that fall discharge rises with the lake. Keep an
independent fresh solve on a compact lower reach for the off-sample comparison, with the existing
1 cm depth and 25% speed tolerances.

The determinism test runs the 10,752-cell valley to convergence three times. Use the smallest
quickly converging reach that still crosses the stepper's parallel threshold of 1,024 active span
cells with work in multiple row chunks. Verify that the eight-thread solve actually exercises that
branch. Keep two one-thread solves and one eight-thread solve and compare the same serialized river
file and the raw depth, both discharge components and loss bytes. This guards the real serial and
parallel solver paths, including their stable result ordering.

## Compact river-file gains fixture (WP10)

`chop::each_sample_of_a_river_file_carries_its_own_gains` was outside WP8's nineteen cases and WP9's two. It
still solves the 10,752-cell valley at 0.25 m twice, on the stepper's worker threads. Alone on 26 November
2026 it took between 4.6 s and 33 s and used between 5 s and 14 s of CPU. Its steps wait on those threads,
so on a busy Mac it waits far longer than it works: 33 s for 5.5 s of CPU. The workspace check stopped it
at ten seconds beside other tests and again at 30 seconds alone ([measurements](../../../.orchestrate/evidence/RIVERS/WP10/workspace-timing.md)).

The test's subject is the river file: each sample's two chop gains are stored with that sample, the first in
the reach and the later ones in the reach's upper samples, and two discharges give different gains. Neither
needs the valley's pool, sill, ledge or rock. Use the smallest spring-fed reach on which both discharges
leave wet footprint cells with gains above zero that differ between the samples. WP8's short spring reach
solves in about 0.01 s and the valley at 0.5 m in about 0.2 s. Keep the two solves and the file made from
them, because the boundary from solve to file is what this test owns: a prepared chart would not cross it.
Keep the exact equality at every wet cell of each reach's footprint in both samples, the count above zero,
and the greater gain at the whole discharge at a cell on the slope.

Keep each solve on the calling thread: a reach under the stepper's 1,024 active cells, or one worker
thread. A one-thread solve slows only in proportion to the Mac's load. The eight-thread path keeps its own
guard in WP9's determinism test, and the riffle against the pool keeps its guard in
`chop::the_chop_follows_the_friction_slope_and_is_far_rougher_in_the_riffle_than_the_pool` on the 0.5 m
valley. The test stays in the fast tier and asks for no device.

The measure of the repair is the test process's CPU time alone, user and system together, because a busy
Mac moves it far less than the clock: 2 s or less, from [the plan's target](PLAN.md#open-for-the-human)
for a fast test.

## The unseen bed under a shallow reflection (WP14)

WP7 filled the dark surround of the underside in a shallow pool with a constant stony colour, weighted by
how near the map's bed lies along the reflected ray. That made the map's bed height a source of scenery
colour, which [`WATERS`' rule for the surface from beneath](../WATERS/DESIGN.md#under-water) does not allow:
outside Snell's window the reflected ray reads a registered body or the copied scene, "and where it finds
neither it takes the water's own light along the reflected path down to the map's bed". The hourly
`gpu-tests` check has failed since `63045e19b` on
`lens_review::optical_sources::a_raised_bed_without_opaque_geometry_cannot_colour_the_sky_window`: with no
opaque geometry, a raised bed changes the centre pixel by 24 and 40 units in green and blue against a
tolerance of 1.0. With the constant term zeroed at `91835fc77` the test passes, flat and raised beds equal.

The rule stands, and WP14 restores it. The underside's reflected light outside the window has three sources
and no other: a registered body, gathered opaque geometry, and the water's own light along the reflected
path. The map's bed sets that path's length and never its colour. A scene with no opaque geometry
therefore shows only water and sky from beneath, whatever its bed.

WP7.7's look must hold with it. Review 1 of WP7 failed the shallow pools on two faults: a bright rectangle
where the reflected ray's hits ended at the viewport's border, and a dark void around it where a short path
to an unseen bed gathers little of the water's own light. Both come from the bed being real geometry that
the screen does not hold. So the unseen bed's light is taken from the gather: from bed and bank that are
gathered in this frame, carried to the reflected ray that leaves the screen and weighted by the gather's
own coverage, so that an empty gather contributes nothing. Hits fade toward the viewport's border, as WP7
made them, so nothing switches at the screen's edge. Which gathered texels stand in for the unseen bed, and
how the weight falls off, are the builder's, judged by WP14.2's dives. No new pass, target or view is added:
the gather is already whole-screen while the lens is admitted, and the cost stays within
[`WATERS`' under-water row](../WATERS/DESIGN.md#cost-account).

The [lens cut](../../../crates/thrum-water/src/underwater/bed.wgsl) pools 128 points in each
third of the lower view. A single blade of grass crossing the old six samples could turn the
entire reflection green for a frame. The cut reads the gathered distance and radiance once per
point, excludes registered sources and stores light and coverage at 64 heights in the existing
face buffer (3 KiB). The underside interpolates those values at the surface and gives nearby
columns more weight. A quarter of the sample area gives full coverage. The
[panel test](../../../examples/water/tests/lens_review/optical_sources.rs) moves a small source
past the old centre sample and checks that broad scenery still lights the underside.

Heights run from 1 m below the eye to just under 3 m above it, in 6.25 cm steps. A source must
be submerged at both ends of a step to contribute. Below the table the estimate fades away.
Above it the last row attenuates through the additional depth and admits no further sources.

## The river controls check on a small world (WP15)

`river_controls_preserve_pipelines_resources_and_foam` in `examples/water/tests/river_controls_gpu.rs` is
WP7.1's guard. It gives no wrong answer, but the hourly `gpu-tests` check stops it at the profile's 60 s
guard: seven of the twenty runs between 16:00 on 9 December 2026 and `e359ed41a`. Alone it takes about
5 s. In the check's logs it either passes in 4 s to 11 s or is still running at 60 s, with little between,
while `river_gpu`'s cases on the same island finish in 10 s to 15 s in the same runs. So some of the time
may be a wait that does not shrink with the work, and the first step is an account of where the time goes,
by phase, alone and beside other work.

What the test builds is far larger than its subject. It cooks every asset of the example into a fresh
store, starts itself again as a child process, builds the whole river island (a 1056 × 768 terrain with
both solved river files), warms the whole scene's pipelines and draws 12 frames before its first assertion.
Its subject is the typed controls: that an edit reaches the map and the GPU body queries, and that it
rebuilds no pipeline, replaces no water resource and resets no foam. That needs one solved reach with a
riffle whose flow gains are above zero and a foam source, one lake, one sea, the control path the example
itself runs, the query mailbox, the pipeline creation count and the resource report. It needs no cooked
terrain, no second river, no fall and no particular camera.

So the test moves to [the smallest world that shows its behaviour](../../../ORCHESTRATE.md#what-keeps-the-merge-tier-fast):
the smallest solved reach, lake and sea, at the smallest extent and the fewest frames at which the eight
groups of assertions in WP15.1 still hold, with setup made once. The controls stay the example's own:
the same keys of `river.params.json`, applied by the code the example runs, because a test-only copy of
the control path would prove nothing about the example. Assertions that need no device, such as the map's
answers after an edit, may also be made on the CPU, but each of the eight stays on the device where it is
now, since the fault it guards is an edit the GPU does not follow.

It stays one device case in the same binary, since
[the GPU test count only falls](../../../ORCHESTRATE.md#what-keeps-the-merge-tier-fast), and it stays in
the `gpu-tests` tier. The 60 s guard and the zero retries of `.config/nextest.toml`'s `gpu-tests` profile
are not changed, and the case is not marked long or ignored. If the account finds a wait outside this
test, such as a lock or a device wait that other `water-scene` cases share, the test is still made small
here, and the wait is written in [the log](LOG.md) for a planner.

The measure is the time Nextest reports: 2.0 s or less alone, from
[the plan's target](PLAN.md#open-for-the-human), and 20 s or less in a whole `./dev gpu-tests --workspace`
run beside another builder's work, a third of the guard.

## Surveyed valley cost (WP18 and WP19)

The owner wants River Bend and Cinder Reach playable with current and mist. Treat the private
comparison only as a lead. The large changes when water or weather was removed
suggest testing registered surface coverage and sky work first. Neither difference isolates a pass.
Weather can change lighting on water, and air can remain without cloud or mist. The earlier
planner's isolated probes lack verified diagnostic parity. Do not use them as baselines.
Keep every external input, receipt, clip, reproduction and derived fixture out of Git and qualification.

### WP18 — one replay for the three owners

#### Implemented survey and controls

The water scene builds River Bend and Cinder Reach from the same
[station functions](../../../examples/water/src/shore/valley/channel.rs) for the bed,
the walking line and the shoreline. Only the bed and the registered chart supply the
water. Relative strip conveyance is wet depth to the power 5/3. At each station the
integral of longitudinal velocity times depth equals the reach discharge, with an
inlet and outlet taper beyond the walk. The lateral component follows equal fractions
of accumulated discharge between adjacent stations. This gives a repeatable, steady
survey. The changing reservoir and rating solve remain on the Alder walk.

The lower sample and a second stage 16 cm higher exercise wetting. The map stores the
first wet height for newly submerged nodes. Both bands use local velocity and depth.
At the displayed lower gauge the plain chart, zero-gain registration and live registration
agree on the wet columns and the current. A wider footprint changes the dry fringe.
Bank wetness reads the same longitudinal grade. Pine stands share one mesh per growth
habit and detail level. Yaw, position, scale and tint are instance data. Groups of at
most eight have a conservative rotated crown envelope. The main view, mirror, Sun
and reflected Sun passes share transforms. The secondary land draw also receives
Sun and cloud shadows. Empty depth-only secondary passes previously lost timing
receipts on Metal.

The [recorder](../../../scripts/valley_cost.py) checks submission and simulation
identity separately, preserves absent, untimed and measured-zero passes, and joins
the delayed report before pairing poses. A run with a missing receipt is incomplete.
Compare signed differences at identical poses. Report how many exceed the absolute
difference of the two full controls. An interval between the first and last timed GPU
passes can contain overlap and idle time. Never sum pass durations or call that span
the player's completed frame time.

With Ground present the current cloud receiver requests a per-pixel trace, even when
the requested refresh stride changes. Store both requested and submitted stride.
Repeat the stride pair without Ground to observe the sparse path. A trace rectangle
alone gives no count of off-phase surface rays. Water can omit the Ground band at
the fragment binding limit even when mist contributes to the image. Keep the receiver
flag distinct from the weather producer. Leave the expensive per-fragment counts and
pixel comparisons out of the timing runs.

Run `python3 scripts/valley_cost.py record` for the timings, then `record-work`
for depth counts. The verifier binds the two takes by input and executable digests.
Each counted submission must match the ordinary camera, render extent, jitter,
weather, gauge, water work and reflection selection. For a graded reflection,
count visible receivers to rank the plane but use all receivers on its unjittered
geometric footprint to calculate height. A delayed depth image can hide a receiver
without moving the remaining plane up or down.

Report trials per invoked owned fragment and the union of their pixel addresses.
Multiple triangles can cover a pixel before the depth test, so final visible colour
is a separate observation. Compare those masks at every pose for the two draw
domains, for each rectangle and its compact draw, and for Full against Play.
Require positive use of Play's early bracket exit and a lower total trial count.
The device checks repeat on both recipes. None of these counts establish an
elapsed-time improvement.

#### Measurement contract

Extend WP16's example with two original procedural reaches on approximately 130 × 230 m beds
at half-metre spacing. One bends behind a tree-lined bank with shallow riffles and a pool.
The other winds between steep rock walls with a narrow sky opening and a low Sun behind the rim.
Use engine terrain, opaque cover and instanced trees, the public registered chart with varying
current and two active chop bands, graded reflection, production Shade with broken cloud and
drifting Ground over water and land, and shipping reconstruction. Generate independently from
primitives. Keep the existing qualification scenes frozen. No solve in the frame loop.

Use 191 deterministic submitted poses per reach at 1280 × 720, including a stationary hold,
a bank walk, a turn from mostly water to mostly sky and return. Replay identical eye, projection,
tick, water time and weather time for every matched arm. Warm pipelines, residency and histories
before collection. Fix internal extent and quality for diagnosis. On Portable Metal use two
submissions in flight with delayed timing, no images or blocking readback. Enable the same
pipelined diagnostics in **every** timing arm, including empty and repeated controls. Record
effective observer flags, timestamp coverage, readback policy and queue depth for each arm.
Reject comparisons that switch observers, counter instrumentation, capture or pacing. Drain
delayed results after the walk and join by run, device generation and submission before pairing
by pose. Require zero omissions. Distinguish an intentionally absent pass from a lost result.

Cross registered water present/absent with weather present/absent, keeping physical sky, Sun, terrain and shadows
fixed. Repeat the full control at both ends. Report paired frame deltas by view, including the
interaction (change in water delta with weather). Use these additional matched pairs.

- Plain chart with matching levels and current, registered with zero chop gains, then live gains.
  Count flow updates and mips apart from surface indices, covered samples, refinement iterations
  and mirror views. Compare flow-band cadence 1 and 2 at live gains with the same water clock.
  Track submitted field age, chart sampling and uploads to separate CPU map work from drawing.
  Registration changes several paths together. Within the registered arm hold the resources
  fixed and bypass only the iterative solve, then separately disable the secondary view.
  Compare equal wet area in tight and wide bounds. Use raster depth only for diagnosis.
  Collect expensive counters on separate instrumented replays outside the timing runs.
- Keep upper weather fixed while removing Ground, then hold Ground and vary sky trace stride.
  Record coefficient cells, view volume dimensions, cloud rays, Sun-path slices refreshed,
  chart refreshes by level, and the actual overlay, trace, resolve and compose passes. Compare
  held and moving camera with fixed Sun. With water on, cross Ground and upper weather
  independently, then compare fixed and advancing Sun with the same cloud motion. Time sky
  product refreshes separately from application of aerial perspective.
  Separate invalidations from ordinary steady cost.

Use the same generator and submission keys for later comparisons. Store compact deterministic
inputs and guard cases as test data, runs and one-off measurement tools in the working folder.
The reusable replay and its small CPU validation belong with the engine example. Share the
versioned record format, keyed by submission, with WATERS and ATMOSPHERE. Reject duplicate,
omitted, shifted or reordered samples and changed controls. Use the existing timing feed.
Where it only gives durations, leave exclusive time unknown. Rank the paired changes against
control variation and route them to WATERS for surface and field work, ATMOSPHERE for air and
sky products and CLOUDS for Shade scheduling. If the measured leader falls outside the fixes
below, send the lead the comparison for a scoped repair before claiming the case closed.

The replay can run before general profiling ships.
GAME-SDK WP85, “A maker sees which systems took time, held memory and culled work in one frame”,
would answer system attribution directly where intervals exist, retaining shared work separately.
It cannot split one shader or establish the causal saving from an overlapping pass.

### Measurement and promotion

For each change take before and after in both orders with identical diagnostics. Repeat the
control under the same device lock. Record revision, build, load, adapter, recipe, warm-up, quality, actual internal and
output sizes, time series, CPU prepare/submit, GPU interval span and named overlapping intervals
where available, memory, upload bytes and waits. Never sum pass times. Distinguish completion,
browser callbacks, submissions, GPU time and OS presentation. Mark missing counters unavailable.
Use repeated work counts and matched whole-frame results outside repeat variation for promotion.
If noisy, retain the prior default and identify the unresolved comparison. No silent quality cut.

WP19 repeats both routes at elapsed play speed over at least an 80 m walk per route with the
governor active and its existing resolution limits. Run Portable and Apple on Metal and hardware
Chrome WebGPU. Keep timing capture-free and pair it with separate T2 motion at the same settings.
Record completed frames per elapsed second, p50/p95/p99 and worst intervals, counts beyond
8.33 and 33.33 ms, longest consecutive misses and scale history. Aim for 120 Hz, floor 30 fps.
Report each reach and target separately. For a missed floor, identify the limiting stage with
a paired arm, try the next supported visible setting and record the remaining gap and owner.
Shared-load figures are tripwires under ORCHESTRATE, never a quiet or panel claim. Leave a
miss unqualified. Report the 30 fps floor separately for each target and route using
the fewest completions in any full rolling second of the walk, alongside overall cadence. If a repeatable
miss remains at the lowest visually accepted setting, return the limiting stage to its owner
for another fix and replay. A shared-load record alone cannot certify the floor.
Keep expensive settings reachable through the same public controls in both shells.
Exclude results with absent current, frozen water, missing mist or missing draws.

## Hull clearance in the flow opt-out receipt (WP20)

`water-scene::flow_bands_gpu map_without_flow_keeps_the_pre_wp5_graph_and_storage` is WP5.1's guard that a
map without `flow_bands` declares no river flow pass or storage beyond the pre-WP5 receipt
`examples/water/tests/fixtures/flow-opt-out-pre-wp5.json`. It has failed the hourly `gpu-tests` check since
`0fa2a6818ebb` (`WATERS` WP36, 13 December 2026), which added `hulls: [[f32; 4]; 16]` (`256` bytes per
`Crests`, `512` bytes across `crest_now` and `crest_before`) to `thrum-water`'s shared `Parameters` uniform
(`"water parameters"`) and wave history's `"accepted water parameters"` (`1248` bytes observed against `736`
expected).

Both parameter buffers use one layout across every water profile whether `flow_bands` is `Some` or `None`,
just like the crest and Gale wave-group fields already subtracted in `opt_out`. WP20 updates `opt_out` in
`examples/water/tests/flow_bands_gpu.rs` to account for the two 16-entry hull-clearance arrays (`2 * 16 * 16`
= `512` bytes) in `"water parameters"` and `"accepted water parameters"`, and asserts that `map(false)` with
`flow_bands` present and the same map with `flow_bands` cleared report identical byte sizes for both buffers
so no flow-only uniform growth can hide inside the constant. The frozen receipt
`examples/water/tests/fixtures/flow-opt-out-pre-wp5.json`, every pass and resource comparison, and every
shader and look stay unchanged.
