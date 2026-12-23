# Particles: short-lived things thrown into the air

12 December 2026. [Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-11-water-to-the-bar-of-grand-theft-auto-vi) ·
[its first user, thrown water](../WATERS/DESIGN.md#thrown-water-spray-and-splashes-wp38).
C02, C04, C06, C07 and C08 in [CONTRACTS](../../design/CONTRACTS.md),
[the performance policy](../../design/AI-PERFORMANCE.md#performance-investment-from-the-first-design) and
[the owner's bar](../../../ORCHESTRATE.md#what-is-proved-and-how-hard) govern.

## The request

The owner, 12 December 2026, as the lead's task gives it:

> we want GTA VI-quality water. [...] (2) Spray, splashes and other particles: the planner decides where they
> fit in the engine, including a new module if that is best.

And of every costly part of the water, which this module's budget follows: "Never delete meaningful quality
because it is expensive: keep it as a setting more powerful machines can enable."

**Decided: a new module.** [The engine requirements](../../design/ARCHITECTURE-BRIEF.md) name the
responsibility, V5 Effects, which "Consumes typed causes from gameplay/environment; does not invent a competing
source of physical truth", and no module built it. Water is its first user and not its only one: `RIVERS`
draws its own batch at a heavy fall's foot, `PUDDLES` left rain in the air unplanned for want of an owner, and
the racer will want dust and sparks. What is hard about particles is the same for all of them and none of it is
water: how they are born without a readback, how they blend against the scene and the water surface, how they
are lit by the one sky, how they are thinned for a weaker machine, and what they do when time is held.

The owner on 22 December 2026 assigned missing battery features to the visual battery Codex session
([decision 104](../ARCHITECTURE.md#owner-decisions)). Its [loading ledge and delivery request](../../../.orchestrate/evidence/CLOUDS/player-battery/battery-design.md)
add a second use of the same kinds, records and draw. The later instruction “Lift it, for Codex” supersedes
the hold in that request. WP1 keeps its reviewed fountain scope.

## Purpose and scope

| User | Needs | What that requires |
|---|---|---|
| `WATERS`, now | Spray from a hull and from breaking waves, and a splash where something drops in, born where the water says and lit like the foam beside it | Births from records on the CPU and from a field the water holds on the GPU; light from `ATMOSPHERE`'s products; a draw that sits right against the water surface |
| The loading ledge | A blow that lights the scene, throws sparks and leaves smoke in depth | A committed cause, authored kinds and a flash sampled through the scene source |
| A game or a later module (`RIVERS`' fall foot, rain, the racer's dust and sparks) | Its own kind of particle with no particle code of its own | A kind is data; births are one record type any module or game posts |
| A person choosing quality for a machine | Less of it on a weak machine, all of it on a strong one | A budget that is a quality knob and nothing a game reads |
| A scene with no particles | The frame it has | No pass, resource or shader text without a declared kind |

**Commissioned**, on `mac-metal` and `chrome-webgpu`:

1. Particle kinds as data, and births from records posted with the tick (WP1).
2. Motion, light and the draw, and the rules for held time, captures, discarded frames and a replaced device
   (WP1).
3. A crate hit lights nearby surfaces and throws directional sparks (WP3), then a blast leaves lit smoke
   the eye can enter and see past cover (WP4). Both use records alone.
4. Births from a field on the GPU, the budget knob under the governor, and the cost record (WP2).
5. The same responses from the solved stack contact in the complete ledge journey, across budgets (WP5).

**Not built**, with the reason:

- **Particles a game reads.** Nothing here answers a query, pushes a body or changes a score (cue P5). A
  splash that matters to play is the game's own event, and its particles are its picture.
- **Particles that react after they are born**: bouncing on a deck, being pushed aside by a hull, following a
  river's current. They need state stepped each tick. [The seam](#motion-a-function-of-birth-and-age) for it is
  kept and nothing uses it yet.
- **Decals, trails and ribbons**, the rest of V5. No planned cue needs one.
- **Rain in the air, a fall's foot, racing dust and sparks, bubbles and drops on a lens.** Each is a kind and a source of
  births for its own module to plan on this one ([the module list](../ARCHITECTURE.md#later-track-11) says
  who). `RIVERS`' fall-foot batch stays where it is until `RIVERS` is next planned.
- **Sound.** `AUDIO` hears a cause, never a particle count.
- **The iPhone simulator**, which is not a target for water either.

## Cues

The bar is thrown water as shipped high-end games show it: the spray of Grand Theft Auto VI's speedboats and
airboats in its trailers, and Sea of Thieves' bow spray from the deck. Water's own cue, W13, is judged in
`WATERS`. These are what any user of the module needs.

| Cue | Range it must hold over | Plausible wrong substitute, and what rejects it |
|---|---|---|
| **P1** Thrown things fly: each particle leaves with the velocity its birth gave, arcs under gravity, slows in the air, is carried by the wind and ends | Launch speeds from rest to 30 m/s; lifetimes from 0.1 s to 6 s; wind from calm to gale; kinds from heavy drops that fall to mist that hangs and drifts | A looping flipbook at the source. Rejected by a fountain whose arc lengthens with launch speed, and by drops and mist from one source parting in a wind |
| **P2** Lit by the same light as what is beside them: brighter in Sun than in shade, tinted by the sky at dusk, dimmed under a cloud, hazed with distance | Dawn to night; in a wall's shadow and out of it; under `CLOUDS`' shade; 2 m to 2 km from the camera | A fixed white sprite. Rejected at low Sun and at dusk beside the foam or ground it rose from, and by a source half in shadow |
| **P3** They sit in the scene: hidden by what stands in front, soft where they meet a surface, steady under reconstruction | Against terrain, hulls and the water surface, from 2 m and from 40 m; TAAU on portable and in Chrome, MetalFX on Apple tile | Cards with a hard line where they cut the ground or the water, or a smear that follows a moving source. Rejected by native-size frames at the contact and by a moving source in motion |
| **P4** Time is the frame's: at the display's refresh a particle moves every frame, a held frame shows the same picture, and a capture shows the committed births at its own time | Repeat frames between ticks; a pause; a hitch of several ticks; a capture at another tick; a discarded frame; a replaced device | Motion stepped at the tick and drawn unblended, which judders at 120 Hz, or motion stepped by the frame, which moves while time is held. Rejected by submitted frames at one time and camera, which must be equal |
| **P5** Presentation only, and optional: no particle changes what a game reads, a scene without a kind pays nothing, and a budget thins them without changing where or when they are born | Every scene on main; the budget from none to full, changed while the scene runs, by a person or the governor | A budget that moves the births a cause gives, so two machines see different events. Rejected by the particles drawn at a lower budget, each of which is one of those drawn at full |

## Research and selection

Read for this design, 12 December 2026:

- **Stateless emitters are a current engine feature, made for exactly this case.** Unreal Engine 5.4 added
  [Niagara Lightweight Emitters](https://dev.epicgames.com/documentation/unreal-engine/niagara-lightweight-emitters-overview),
  which Epic's overview calls stateless: fixed-function emitters with no per-frame tick, made "to reduce
  Niagara's memory and CPU cost". Their modules are an initial state, added velocity, gravity, drag, an
  acceleration and curl noise, which is a fountain, a spray and a splash. Epic's quick start for them is a
  fountain.
- **Thrum's own precedent.** `RIVERS` weighed stepped particles for a fall's foot and selected spray that is "a
  function of the fall record, the time and the plunge line", because stepped state needed "an owner the engine
  does not have, and a pause and a capture's time would need rules of their own"
  ([its design](../RIVERS/DESIGN.md#research-and-selection)). `WATERS` keeps state only where it must, and pays
  for it with two banks and a blend ([its time model](../WATERS/DESIGN.md#time-content-functions-and-state)).
- **What shipped spray is.** `WATERS`' judgement of [the research on Grand Theft Auto VI](../WATERS/DESIGN.md#the-bar-of-12-december-2026-grand-theft-auto-vi)
  stands: nothing is published about how that game throws water. What is seen is short-lived, lit, wind-carried
  spray from contact and from breaking. No behaviour seen needs a particle to react after its birth.
- **Where the time goes.** A particle effect's GPU cost is mostly blended pixels, not particle count. The
  water's present crest spray pass costs 5.6 ms of a 21.8 ms frame
  ([8 December's record](../WATERS/DESIGN.md#speed-at-each-preset-wp37)), so what this module draws has to be
  cheaper for a pixel covered than what it replaces.

| Decision | Selected | Weighed and not selected |
|---|---|---|
| How a particle moves | **A function of its birth record and its age**, evaluated at the display's time where it is drawn. Only births are state | A pool stepped on the GPU each tick, as Niagara's ordinary emitters and Unity's VFX Graph do. It can react after birth, which no planned cue needs. It needs two banks and a blend to be smooth at 120 Hz from a 60 Hz tick, a catch-up rule after a hitch, and a pass every tick whether or not anything is seen. It is what a later cue that needs reaction would add, behind the same draw |
| Where births come from | Records posted with the tick, and a field a provider holds on the GPU, sampled on the GPU | Reading a GPU field back to make records: the engine allows no blocking read, and a late one would put spray a tick behind its crest |
| Who owns a kind's look | The module whose look it is gives the kind as data. Water's spray is tuned and judged in `WATERS` | Kinds built into this module: every new look would be a change here |
| How particles blend | Premultiplied, in an order that does not need each particle sorted | A sort of every particle each frame: thrown water is near-white scattering whose order barely shows. A kind whose order shows is what would add it |
| Where WP1 lights the spray | One compute invocation places and lights a drop, then the draw reuses the result across its quad | Fragment lighting pays for every layer of overdraw. Vertex lighting saves the intermediate buffer but repeats the work at each corner (four vertices even with an indexed quad) and would need vertex access to both shadows and environment products. Flat interpolation alone saves no vertex work. Unlit spray fails P2 |
| What a budget lowers | Which births are drawn, by a fixed order among them, and the extent the draw is made at | Fewer births: the events would differ between machines (P5) |

## Mechanisms

### Kinds and births

- **A particle kind** is data a module or a game declares when the scene is prepared: how a particle of this
  kind moves (its drag, how far gravity and the wind act on it, its lifetime and their spreads), how it looks
  (its size over its life, its shape and softness, its opacity over its life) and how it takes light (how much
  it scatters toward the viewer from behind, as fine spray does against a low Sun). A kind has a capacity: the
  most particles of it alive at once.
- **A particle birth** is one record: a kind, a stable cause ID, the tick it is born on, a place, a velocity,
  a spread of each, and a count. It says that this many particles of this kind leave here on this tick. A
  module or a game posts births with the tick, as it posts any tick value (C02). Births are plain data with no
  handle to the GPU and no dependence on the camera.
- **A birth field** is the same thing held on the GPU: a texture a provider writes, with the mapping from its
  texels to the world, whose channels give a rate and a velocity for a kind. This module samples it on the GPU
  and makes births from it there. Nothing is read back. A provider lends its field as products are lent today.
- **Every particle is decided by its birth.** A particle's own draw from its birth's spreads comes from a hash
  of the cause ID, the tick and its index in the birth. So the same births give the same particles on every
  device, frame rate and run.
- **Over capacity.** Births that would exceed a kind's capacity are refused, oldest kept, and counted in the
  scene's status. Nothing waits and nothing grows.

### Motion: a function of birth and age

A particle has no state after its birth. Its place at age `a` is closed form: it starts at its birth place
with its birth velocity, a linear drag pulls its velocity toward the wind's, and gravity acts throughout, each
by the kind's amount. A kind may add a small turbulent offset that is itself a function of age and the
particle's hash. It ends at its lifetime, or earlier at a level its birth names (the water it will fall back
into), and it is not drawn after.

- **The wind** is one vector a scene gives each tick, the same value the scene gives its water. Within a
  particle's few seconds it is taken as the value at birth.
- **It is evaluated at the display's time**, `t = C − 1 + display_phase` in ticks (C02). The phase
  can exceed one. Use the signed tick difference before adding the fraction so a long run keeps
  sub-tick motion. A held clock or a detached endpoint capture uses phase one.
- **What this cannot do** is react: a particle does not bounce, is not pushed and follows no field after
  birth. The draw reads a particle's place through one function, so a later kind whose place comes from
  stepped state enters there, and that is its own plan.

### Time and state

Births are the module's only state: a ring for each kind, holding the births whose particles may still be
alive.

| Frame | The rings | What is drawn |
|---|---|---|
| A repeat frame, a pause, time held | Unchanged | The same particles at the frame's display time. With time held, the same picture |
| *n* ticks ahead | The births of those ticks are added, through `EFFECT-GRAPH`'s state rules, and births too old to be alive leave | Every live particle at its age. After a hitch nothing catches up, because nothing was stepped |
| The first frame of an epoch, a backward tick, a new timeline, a replaced device | Emptied | Nothing, until births arrive |
| Discarded | Unchanged: nothing commits, under the seam's tentative rule | Nothing |
| A capture | Unchanged | The committed births at the capture's own time |

### Light

WP1 lights each drop where it is, once, in the stage that places it:

- the Sun's light that reaches the drop: the lent `sun_irradiance(world_point)` at the particle, times the
  scene's visibility and, where present, its `cloud_factor` there, each once. The lent value has already
  crossed the air between the Sun and the drop, so spray reddens with a low Sun and gets none once the
  planet hides it, as the ground beside it does. The scene's raw Sun illuminance is never the input;
- the sky's diffuse light from `ATMOSPHERE`'s incident diffuse product;
- the kind's scattering, which turns those into what the viewer sees, with its forward share toward a Sun
  behind the spray;
- the lent aerial `(T,S)` from the camera to the particle, once, after shading. This is a different path from
  the Sun's.

It has no sky, exposure or shadow of its own (C08). Spray takes no lamps. WP4 smoke also takes the
admitted flash from the scene's light list. Particles cast no shadow and are in no ray structure or
mirror view.

### Sun visibility in compute

The fountain and the ledge need the wall's shadow without installing a water Sun-path provider.
WP1 extends [track 11 ruling 4](../ARCHITECTURE.md#seam-rulings-for-track-11) in the same landing
as its first caller. The dispatch and draw already have ordered callbacks and effect-local storage
accesses. Only the read of the prepared view needs extending.

- **Ask at preparation.** A contribution opts in on the particular after-opaque compute declaration
  and uses the matching read-only view layout, entries and point operation lent by `SceneSurface`
  when building that pipeline. Ordinary compute is the default. Keep the request on the pass through
  list composition and candidate preparation. Include the shadow reads via `EffectGraph::late_sun_visibility`,
  which the list combines today. That flag alone also covers fragment readers and arrives after
  `synthetic/preparation.rs` builds the forward layout. It cannot select compute bindings.
- **Bind at execution.** Keep group 0 and the executor's current view offsets. If a provider already
  exposes the shadows to compute, reuse that group. Otherwise prepare a compute-visible variant
  for requesting passes only, binding the same target's cascade uniform (2), depth array including
  the height layer (3) and filter sampler (8). Reuse it across frames and replace it with its target.
  No new shadow rendering, texture copy, dummy provider or widening of the scene's shared layout.
  With shadows disabled lend the constant one and use the ordinary view.
- **One filter.** `ATMOSPHERE` supplies `point_sun_visibility(world_point)` for this read. In this
  checkout `synthetic/forward/point_sun.wgsl` alone supplies a short water-plane comparison.
  Sharing its texture alone would miss the [Sun repair](../ARCHITECTURE.md#ruling-on-the-filtered-sun-shadow).
  Compose the point entry in `thrum-render` from the same selected main-view `mapped_sun_visibility`
  code as forward shading, including cascade transitions, horizon and the repaired near and far
  filter on both gather and scalar paths. Keep the point convention in the renderer (horizontal
  receiver through the point, X and Z tangents and up normal, as in the nested shadow observer).
  Supply the same eye and directional light from the view and lent environment. This needs no
  fragment derivatives. Keep existing water reads and traced surface selection intact. Particles
  request no rays. The repair precedes `APPLE-TILE` WP21's reference work. WP1 shares the repair
  without copying it or changing references.

### Portable binding limits

Count visibility across **all** groups of each pipeline, including entries unused by the shader.
The [PUDDLES WP10 layouts](../PUDDLES/DESIGN.md#single-texture-gpu-packing-and-chrome-webgpu-binding-fit)
can already reach 16 sampled textures or 12 uniform and 8 storage buffers. Their forward, water,
film, rain and cloud layouts gain zero entries and zero stage visibility, even beside particles.
Widening group 0 for the whole scene would charge unrelated compute layouts for the shadow read.

One fit for WP1 uses group 0 for the view, 1 for late inputs (empty in compute), 2 for lent
`environment_products_with_cloud` and 3 for particles. The following counts include the sampler
even on the scalar path. The particle allowance covers one parameter uniform, packed birth and
kind data in two storage buffers and one output buffer.

| Shadowed dispatch, compute stage | Sampled textures | Samplers | Uniform buffers | Storage buffers |
|---|---:|---:|---:|---:|
| View and auxiliary record with Sun | 1 | 1 | 3 | 0 |
| Environment in clear air | 6 | 2 | 4 | 0 |
| Additional cloud field and two uniform charts, without Ground | 1 | 0 | 3 | 0 |
| Additional cloud field, Ground and two storage charts, instead | 2 | 0 | 2 | 2 |
| Particles | 0 | 0 | 1 | 3 |
| Total with front, without Ground | 8 | 3 | 11 | 3 |
| Total with front and Ground | 9 | 3 | 10 | 5 |
| Portable limit | 16 | 16 | 12 | 8 |

Neither pipeline needs a storage texture. The draw needs only the ordinary view, sampled scene
depth and the lit records. Even counting the view's fragment-only air shadow, that is at most
three sampled textures. Check actual entries with `StageBindings::fit_every_stage` and the four
group limit at preparation. Keep the receiver's cloud and Ground reads where present.

### The draw

- **Where in the frame.** WP1 declares two consecutive after-opaque passes between `WATERS` and
  `CLOUDS` where present. One dispatch across kinds writes this frame's placed, lit records in
  declared kind order. One instanced blended draw reads them, expands the quads and uses scene depth
  for the soft intersection. It writes scene colour and reactive coverage (C07), leaving depth and
  motion untouched. Declare the storage write and read in the graph. Use one run decision for both
  passes and exclude dead slots so a skipped dispatch cannot expose an earlier frame. References
  to the particle pass below cover this pair, including when it is skipped.
- **Beside ray effects.** The particle contribution supports
  [candidate preparation](../RAY-TRACING/DESIGN.md#scene-preparation-and-maps-fallback-wp3) from WP1, for a
  traced and for a Maps surface, so a scene with particles in it can still be given a ray effect, water's
  reflection by ray first. It prepares from a shared borrow, writes only what the candidate owns, and its
  commit cannot fail. The births it holds are not part of a candidate: an attempt, kept or dropped, moves
  none. The hook exists only off the web, as the seam declares it.
- **Against surfaces.** A particle is hidden by nearer depth and fades over a short distance as it nears a
  surface behind it, so there is no hard line where spray meets the water, a hull or the ground.
- **Order.** Premultiplied blending, with no sort of each particle. For spray, kinds are drawn in their declared order. WP4 orders overlapping blast layers within this pass.
- **Under water** the draw omits spray where the lens is submerged. The `WATERS` builder lends the
  lens cut on first adoption in a water scene. WP1 needs no mask or placeholder.
- **Cost follows covered pixels.** The pass may be made at a lower extent than the scene and joined to it
  with a depth-aware upsample. Whether it is, and at which budgets, is the builder's by measurement and by eye.

### The budget

One quality knob for a scene, the **particle budget**, declared through the contribution seam's quality knobs
with what it invalidates, from none to full:

- It sets the share of each birth's particles that is drawn, by a fixed order among them, so what is drawn at
  a lower budget is a subset of what is drawn at full, born at the same places and ticks.
- At none the module records no pass.
- It may also set the extent of the draw.
- Changing it creates no pipeline and no resource. The governor steps it down from the value a scene or a
  [quality preset](../WATERS/DESIGN.md#quality-settings-and-presets-wp36) gave and never above it.
- Full is the kinds as authored, whatever it costs (the owner's rule above).

### Absent means absent

A scene that declares no kind makes no particle request. With no compute Sun request, existing scenes
keep their bindings, shader text, passes, pipelines, resources and exact image bytes, including scenes
with a provider or a fragment-only Sun read. Kinds are fixed when the scene is prepared.

### Check that it can work

- **Closed form across the range.** Linear drag toward a wind with constant gravity has an exact solution for
  any age, so a particle is as right at 6 s as at 0.1 s, and a long hitch costs nothing. A heavy drop is low
  drag and full gravity; mist is high drag and little gravity, so it takes the wind's velocity within a
  fraction of a second and hangs. One function covers both ends of P1.
- **Births on the GPU.** WebGPU's compute stage and atomics in a storage buffer are enough to turn a field
  into appended births without a readback, and Chrome has both. `WATERS` already writes its foam births as a
  field each tick.
- **A crest's spray is born on time.** A birth's tick is the tick the cause states, and its particles are
  drawn from the first frame that commits it, so spray is at most the frame's own latency behind its crest.
- **The ring's size** is a kind's birth rate times its longest lifetime, fixed at preparation. It is refused
  by name where it exceeds the capability record's limits.
- **Cost is not yet measured.** WP2 records it, and nothing here sets a bound before then.

## The loading ledge

**What the player must see.** From a few metres away at player height, strafe past a bright ledge and a
shaded stack. A blow on one corner catches that face and the floor for an instant. Hot flecks leave that
corner along the blow as the box turns away. The bigger hit lights a wider patch, sends out fast streaks
and an expanding hot core, then leaves slower, rolling smoke. Walk through its ragged edge, turn inside,
duck behind a post and look back past it. Near smoke veils the post, distant smoke stops at its outline.
The sunward edge stays bright as the body of the cloud drifts into shade. A still of an explosion cannot
settle any of this.

**Bar and comparisons.** Use [Erik Öhman's Battlefield V gameplay breakdown](https://www.erikohman.com/BattlefieldV.html).
In [Sector Artillery](https://www.erikohman.com/videos/BFV/Reel_SectorArtillery.webm) look for the
brief bright points visible through moving earth and the separation in time between each strike and the
hanging dust. In [Tiger Smoke](https://www.erikohman.com/videos/BFV/Reel_Tiger_Smoke.webm) the orange
light catches the vehicle, spreads through smoke and gives way to a dark, broken silhouette. Judge those
relationships at crate scale. The fixture supplies the direction and occlusion tests. No matching crop,
asset, explosion yield or fluid accuracy.

- [Unreal's Niagara Data Channels](https://dev.epicgames.com/documentation/unreal-engine/niagara-data-channels-overview)
  batch impact payloads for a shared system. Its [light renderer](https://dev.epicgames.com/documentation/unreal-engine/how-to-create-particle-effects-that-emit-light-in-niagara-for-unreal-engine)
  lets particles illuminate surroundings. Here the batch is WP1 records. Derive a single finite light
  per admitted flash from the cause so thinning sparks cannot flicker the light or multiply lamp work.
- [Unity VFX Graph events](https://docs.unity3d.com/ScriptReference/VFX.VisualEffect.SendEvent.html)
  carry attributes into authored responses. [Six Way shading](https://docs.unity3d.com/jp/current/Manual/urp/prebuilt-shader-graphs-urp-sixway.html)
  gives smoke directional relief cheaply on a sheet. Keep the data-driven layers and directional light.
  A lone sheet loses thickness when the camera crosses it. Here the near puff has a world-space extent
  and the eye sees the part of it in front of the nearest opaque surface, even inside it.
- A separate explosion simulation would need a tick history, its own rewind and device recovery, and
  volume work even for the common single strike. No requested cue needs reactive motion. Reuse WP1's
  age functions, seeded variation and particle pass. The general rates and fire plume in brief E1,
  mesh debris and collision-born children in E3, and trails in E4 remain later work.

### Who supplies the hit

The fixture rule, later a game rule, determines hit or miss, applies damage and impulse once and publishes
its committed result. For WP3 use the real intersection on a turned crate and the same world point and
impulse passed to `Body::apply_impulse_at` (DYNAMICS-3D WP3). Keep the hit pose at the event tick. The
example owns the link to body state and reuses existing meshes, lighting and poses. It can exercise the
larger response with a stronger rule strike before stacking exists. No scripted rebound or guessed second
contact. The eight-second journey's later version waits for DYNAMICS-3D WP4 contact reports and WP5 stacks.

The rule selects the response and supplies stable event identity, tick, world point in metres, outward
unit normal on the struck face, direction of the delivered blow and strength. One scene declaration in
`thrum-particles` binds a response to a bounded list of WP1 kinds, their counts, spreads, speeds, age
curves and an optional flash envelope (linear RGB candela and radius). This is author data. Try it from
two callers early, a grazing corner hit and a heavier strike on a differently oriented face, without
crate logic in the renderer. Keep the same call for the solved contact. Validate finite
data and declared limits before use. Reject and count an invalid visual input without affecting the rule.

WP5's fixture rule selects the first qualifying non-sensor strike of the falling body on the stack,
using the reported point, speed and impulse. Choose one event identity even when Begin and Pressed
coincide. Orient the reported a-to-b normal out of the receiver and use the incoming relative motion
at contact for the blow. Ignore support, continued pressure, End and sensors. The solver already applied
this impulse. Keep the fixture's choice of damage and which impacts merit a blast out of the engine.
`GAME-SDK-3D` WP18 later maps committed events, animation marks and corrections to these visuals and
`AUDIO` once. The battery needs neither SDK delivery nor sound. `RENDER-2D` WP17 and `draw.light` are
the screen equivalents. Nothing in that renderer or the SDK is imported by the particle crate.

### One cause through submission

1. In stable tick and cause order expand each committed event once into WP1 records. Derive distinct
   stable child cause IDs from event and authored layer, then use WP1's tick and index seed. A repeated
   publication of the same event in the same epoch and timeline is idempotent. Separate same-tick
   hits survive. Preserve WP1's refusal counts and previously accepted births. No resampling on overflow.
2. Feed every intervening tick from a bounded committed publication window covering the longest live
   response, including when a picture is skipped. Keep the accepted event key and the light description
   with the record source. Stage one selection for light sampling and the particle pass before
   opaque drawing. Commit births and admissions only on submission. A discard and retry cannot use
   up a light or double a burst.
3. For each admitted cause at tick `B`, the lamp, core, sparks and smoke share age in seconds
   `((C − B) − 1 + display_phase) × tick_duration`. Hide negative ages. Lead advances only the
   presentation of committed causes. A skipped picture resumes at the right age, even past flash
   expiry. Holding time, changing camera or drawing twice creates nothing. On epoch change, backward
   tick, changed timeline or device replacement clear both light and births as in WP1. Replay starts
   before the cause and republishes in order. Compare logical events and seeds across hosts, then
   visible timing and direction. Pixel identity between reconstruction methods is immaterial.

On Metal and Chrome the ledge's `FrameWorld` adapter forwards `display_phase_at(lead)` to the world
clock. When the host samples it for a draw, share that exact return value, source identity and tick
duration with the ledge scene source for this draw, including repeats of one tick. The ordinary
`SceneSource::frame` arms this sample for the following `sample_local_lights` call. Its alpha argument
stops at one and cannot supply the phase. The particle pass gets the same clock values through
`EffectTime`. Use the same age calculation for the flash envelope and particle placement and give
smoke the sampled lamp values. No additional clock or change to the host interfaces.

Use the temporary sample once for lighting and clear it on a failed or abandoned draw. A detached
endpoint samples lights before `frame`, with no ordinary draw armed. It reads committed data at phase
one, even just after a frame with lead at the same tick. Exercise that path on Portable and Chrome.
MetalFX uses the T2 tap of the submitted frame, which retains that frame's phase.

For the WP3 timing check drive three ordinary draws with controlled targets in one running span,
60 Hz ticks and half a tick of lead. For a hit at tick 99, the pairs `(C, display_phase)` of
`(100, 0.92)`, `(100, 1.42)`, `(101, 0.92)` give ages of 0.92, 1.42 and 1.92 ticks. A spark with
20 m/s horizontal velocity and zero drag travels 1/6 m horizontally each step. Use a decaying part
of the envelope so the middle lamp and core values distinguish 1.42 from 1. A held or detached
sample at tick 100 has age one tick. Compare the values used for lighting and drawing against
these targets independently of the replay digest.

### The short flash and sparks (WP3)

Use the blow's component along the struck face to bias a fan into open air, with a small outward lift and
seeded angular spread. For a square strike with no useful tangent, spread round the outward normal.
For example a blow proportional to (3, −4, 0) on a top face sends the fan toward +X, reversing only the
first component reverses the fan. Changing the camera does neither. Emit at the world contact, independent
of the spinning body thereafter. Stretch hot flecks along their projected velocity with a bounded tail
that cannot predate birth. Let gravity bend them and emission cool and die at varied ages. Use WP1's
surface fade, depth test and reactive output. This needs no trail history.

Give the flash a small emissive core and one short, fast-decaying scene light, offset just out of the
surface along the normal so the struck face receives light. Author enough duration to read across
several 30 Hz movie samples. The core and the lamp share start and decay. The scene source owns the
authored lamp slots under C08. Reserve a bounded suffix of `SyntheticScene.local_lights` at preparation.
Fill it through `SceneSource::sample_local_lights` on both hosts, preserving the other lights. Zero
unused intensities with valid radii on every sample. Capacity is fixed at preparation in
`synthetic/cluster.rs`. Keep earlier live flashes, break ties by cause ID, count excess and never promote
a refused light late. Use ordinary clustered direct lighting before the particle pass. A scene using
the sky kit can forward the existing callback from its scene source. No second registry or exposure.
The light must reach a nearby opaque receiver even when the core is hidden. No reliance on bloom.
Lamp shadows follow the selected scene recipe. Portable wall shadows for local lamps remain LIGHTING
WP8. Depth hiding the blast and smoke on both recipes is required here.

### The blast and smoke (WP4)

Use the same call with wider and stronger light, a short expanding luminous kind, outward sparks and
softer slow puffs. Vary radius, density, rise, initial velocity and breakup by the birth seed and age.
Carry smoke downwind as WP1 mist, with stronger drag than the sparks. Leave a cooler dense middle and
thin trailing edges after the light dies. Retain the kinds' birth records alone.

Bound each puff in world space. Draw its projected bounds conservatively through near-plane crossings.
Intersect the eye ray with the puff, clip entry to the eye and exit to reconstructed opaque depth and
discard an empty interval. For a puff spanning 2–6 m, a post at 1 m hides it, one at 3 m leaves 1 m of
smoke, and one at 7 m leaves all 4 m. From the centre there is still half a chord. Weight optical
thickness by the visible chord and a soft, evolving world-space density. Use premultiplied coverage
`1 − exp(−thickness)`. Order the unlike layers back to front in stable depth bands within the particle
pass, including hot streaks seen through smoke. Check crossings for swaps. Keep WP1's depth and motion
untouched and mark changing coverage reactive.

At the visible region take the Sun's light as [WP1 does](#light), with diffuse sky and the
same admitted flash values used by opaque shading. Take the flash's attenuated contribution once. Light
across a large puff so shade can travel across it. Apply camera air once under C08. This is grouped
alpha, an approximation for short overlapping puffs in outdoor air. Measure the overlap case against
the isolated layers (coverage, render cost and visible ordering on entry and exit). No claim of joint
fog simulation, general lamp scattering, smoke casting shadows or gameplay concealment.

### Quality and cost on the ledge

At preparation bound simultaneous causes, layers per cause, births per kind, light slots and smoke
samples. Account for the retained window in bytes (tick capacity × records per tick × record size)
and prepared GPU storage by kind. Per tick expand only new records. Per frame reuse storage for the
live list and light slice, upload changed records, and shade only covered pixels. A near puff may
cover the entire screen several times. Cull empty intervals before density work. No new history volume,
GPU readback for progress, per-hit allocation or pipeline construction. An undeclared response reserves
nothing. Use portable paths on both hosts and registry selection for any measured acceleration.

WP3 proves enabled and disabled presentation. WP4 makes extra density and lighting samples selectable
at full quality, with cheaper chord shading at reduced quality and no response work when disabled.
This changes shading work only. WP2 alone provides particle count thinning and governor control.
It needs no special hit emitter. WP5 proves that every nonzero budget retains the first cue of each
active layer and thins by stable index, with the same trajectories.

Light sampling precedes `commit_quality_knobs`. Share WP2's pending particle budget from
`set_quality_knob` with the scene source. For an ordinary draw use the last accepted manual or
governor setting due at this boundary, otherwise the current budget. The pass commits that same
setting. A detached endpoint uses the committed budget. At none suppress the flash and pass together
on the first affected frame. Re-enabling samples current age without replaying the onset.

Never remove full quality on cost grounds. Compare off, isolated and combined work with capture off
under load, including the worst overlap. Record the setup, caps, bytes, coverage, CPU and GPU
timings and tails. Investigate the
[tripwires](#cost-account) without setting a speed gate.

## The system as it runs

1. **Preparation.** The scene's contributions declare kinds. Prepare their rings, the dispatch and the draw.
2. **Each tick.** Modules and the game post births. A provider's field is written by its own pass.
3. **Each frame.** New births are appended, from records and from fields. The scene source samples
   admitted flashes before opaque drawing. At the display's time the dispatch places and lights the
   retained spray and the draw blends it.
4. **Submit.** Only a submitted frame commits the births it added.

## What this module provides

Defined here, listed in [the module list](../ARCHITECTURE.md#interfaces-track-11):

- **Particle kinds and births**: how a module or a game declares a kind and posts births, as records or as a
  field.
- **Hits and blasts** use the same kinds and births with a bounded scene flash.
- **The particle budget**: the quality knob.

It lives in a crate of its own, `thrum-particles`, which depends on `thrum-render`'s contribution seam and on
no module that uses it. A module that gives kinds depends on this crate's types.

## What it asks of other modules

Under [the seam rulings for track 11](../ARCHITECTURE.md#seam-rulings-for-track-11), WP1 adds
[compute access to Sun visibility](#sun-visibility-in-compute) in `thrum-render`. It reuses effect
passes and state from `EFFECT-GRAPH`, the environment products from `ATMOSPHERE` and the temporal
contribution from `APPLE-PRESENTATION`. If `EFFECT-GRAPH` as built cannot lend one
contribution's texture to another's pass, WP2 adds that under ruling 2, with `EFFECT-GRAPH`'s tests kept
passing.

The ledge fixture alone uses DYNAMICS-3D WP3, then WP4 and WP5 for the stack. Its scene source uses
the existing renderer callback for local lights. The particle crate has no dependency on the solver,
the scene or the SDK.

## Cost account

Recorded, never a gate ([decision 3](../VISION.md#goal-and-exit-rule)). The tripwires are the brief's: a
visible hitch, a comparable figure about 25% worse than its last record, growth that is not linear in what it
should follow.

- **Each tick, CPU.** One record for each birth posted.
- **Each frame, GPU.** After birth upload, WP1 pays one dispatch, one placement and lighting
  evaluation per live particle, a storage dependency and one draw. Only coverage, depth fade and
  blending scale with overdraw. Skip both passes on an empty source.
- **Memory.** A ring per kind and reusable storage bounded by total capacity times the lit record
  stride. At 32 bytes per record, 10,000 drops mean 320 kB written and the same logical payload
  consumed by the draw, before repeated vertex fetches. No readback or history of these results.
  Use retained storage for a skippable writer under the graph's cadence rule.
- WP2's record gives the pass by name at each budget, at the showcase's extent on both Mac recipes, beside
  the frame with no particles, taken under the `gpu` lock while others build.

## Risks

1. **A cue needs reaction.** If a later kind must bounce or follow a current, closed-form motion cannot give
   it. The seam is kept; the cost is a stepped pool beside this one, and its own plan.
2. **Blending without a sort shows.** If two kinds of unlike colour overlap, order may show. The remedy is a
   sort by kind and distance band, added where an inspection finds it.
3. **Overdraw.** Dense spray near the camera covers the screen many times. The lower extent is the named
   remedy, and the budget the fallback.
4. **Lighting each particle once is flat on a large particle.** A big soft particle half in shadow is all one
   brightness. Small particles hide it; a kind of large particles would light its corners.
5. **Filter drift.** The battery session owns both the Sun repair and WP1. Build on the repaired
   renderer and leave the exact-image work with `APPLE-TILE` WP21.

## Proof and builder handoff

- What a CPU can decide is tested with no device: the motion function, births and their hashes, the ring,
  capacity and the budget's subset rule.
- WP1.6 checks the mixed list and unchanged ordinary view, including a fragment-only reader.
  Validate the composed compute entry and its reachable bindings with naga on both filter paths.
  Check the layouts above against Portable limits. Keep the existing connected-front and wet
  surface and film guards. The WP1.3 and WP1.4 wall crossings use no Sun-path provider.
- A GPU test covers only what a device alone shows: that held time repeats, that a discarded frame commits
  nothing, that absence is absent, and that births from a field land where the field says.
- Looks are judged by eye in the module's own small example scene, a fountain or the loading ledge, with T2 engine capture:
  `realtime` for motion and `fixed` for stills, on `mac-metal` and `chrome-webgpu`.
- Every timing is a tripwire taken under load. No quiet machine is asked for.
- Scratch goes in `tmp/particles-<work-package>/`, selected evidence in `.orchestrate/evidence/PARTICLES/`.

For WP3–WP5 the battery session uses the same engine fixture in CPU, Metal and browser runs.
Keep the small headless replay tests in `./dev check` and their selector `scripts/particle_hits.py`
in the tree after WP5. Keep the one-time device driver `particle_hit_records.py`, traces, movies
and cost records in `.orchestrate/evidence/PARTICLES/` from the start. Only device runs show the
submitted lighting and draw together and their cost. Commands check their own stage and reject empty cases,
missing hardware and missing records. The browser run compares against a CPU replay of the same inputs
without a second device lock. Tie each T2 pair to one revision, declared effects, route, tick rate,
controls, seeds and actual submitted times. Keep per-tick rule digests, event keys, point, normal,
blow, layer IDs, counts, seeds, accepted lights, drops and resolved quality with the movies.
Compare matching ticks on fixed runs and watch complete realtime paths at 1× first, independently,
before reading findings or looking at stills. Retain the unlabelled pair for the battery's second
review. A missing host is a coverage gap. No external game, new art, desktop capture or panel sitting.

## Open questions

| Question | Settled by |
|---|---|
| What does the pass cost for a pixel covered, and does a lower extent hold up at a silhouette? | WP2 |
| Does unsorted blending hold for spray over foam and over dark water? | `WATERS` WP38's inspection |
| Do rain, a fall's foot and dust fit a kind as defined here? | Their modules' planners, on WP1 |
