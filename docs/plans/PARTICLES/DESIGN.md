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

## Purpose and scope

| User | Needs | What that requires |
|---|---|---|
| `WATERS`, now | Spray from a hull and from breaking waves, and a splash where something drops in, born where the water says and lit like the foam beside it | Births from records on the CPU and from a field the water holds on the GPU; light from `ATMOSPHERE`'s products; a draw that sits right against the water surface |
| A game or a later module (`RIVERS`' fall foot, rain, the racer's dust and sparks) | Its own kind of particle with no particle code of its own | A kind is data; births are one record type any module or game posts |
| A person choosing quality for a machine | Less of it on a weak machine, all of it on a strong one | A budget that is a quality knob and nothing a game reads |
| A scene with no particles | The frame it has | No pass, resource or shader text without a declared kind |

**Commissioned**, on `mac-metal` and `chrome-webgpu`:

1. Particle kinds as data, and births from records posted with the tick (WP1).
2. Motion, light and the draw, and the rules for held time, captures, discarded frames and a replaced device
   (WP1).
3. Births from a field on the GPU, the budget knob under the governor, and the cost record (WP2).

**Not built**, with the reason:

- **Particles a game reads.** Nothing here answers a query, pushes a body or changes a score (cue P5). A
  splash that matters to play is the game's own event, and its particles are its picture.
- **Particles that react after they are born**: bouncing on a deck, being pushed aside by a hull, following a
  river's current. They need state stepped each tick. [The seam](#motion-a-function-of-birth-and-age) for it is
  kept and nothing uses it yet.
- **Decals, trails and ribbons**, the rest of V5. No planned cue needs one.
- **Rain in the air, a fall's foot, dust, sparks, bubbles and drops on a lens.** Each is a kind and a source of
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
| How they are lit | For each particle, where it is: the Sun through the scene's lent Sun visibility and the cloud factor, plus the sky's diffuse light, then the air to the camera | Lighting each pixel, which pays for every layer of overdraw, and an unlit sprite, which fails P2 |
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
- **It is evaluated at the display's time**, `t = C − 1 + α` in ticks (C02), in the stage that places the
  particle. So a particle moves on every presented frame, and no blend between ticks is needed.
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

Each particle is lit where it is, once, in the stage that places it:

- the Sun's raw illuminance through the Sun-path optical depth and [the scene's lent Sun visibility](../ARCHITECTURE.md#interfaces)
  at the particle, so spray in a cliff's shadow is in shadow;
- the sky's diffuse light from `ATMOSPHERE`'s incident diffuse product;
- the kind's scattering, which turns those into what the viewer sees, with its forward share toward a Sun
  behind the spray;
- the lent aerial `(T,S)` from the camera to the particle, once.

It has no sky, exposure or shadow of its own (C08). Lamps do not light particles; a kind that needs them is a
later plan. Particles cast no shadow and are in no ray structure or mirror view.

### The draw

- **Where in the frame.** One pass at the after-opaque stage, after the water's surface pass. It reads scene
  depth, which the water has written, and writes scene colour and the reactive target (C07). It writes no depth
  and no motion. In a scene's contribution list the module follows `WATERS` and precedes `CLOUDS`.
- **Beside ray effects.** The particle contribution supports
  [candidate preparation](../RAY-TRACING/DESIGN.md#scene-preparation-and-maps-fallback-wp3) from WP1, for a
  traced and for a Maps surface, so a scene with particles in it can still be given a ray effect, water's
  reflection by ray first. It prepares from a shared borrow, writes only what the candidate owns, and its
  commit cannot fail. The births it holds are not part of a candidate: an attempt, kept or dropped, moves
  none. The hook exists only off the web, as the seam declares it.
- **Against surfaces.** A particle is hidden by nearer depth and fades over a short distance as it nears a
  surface behind it, so there is no hard line where spray meets the water, a hull or the ground.
- **Order.** Premultiplied blending, with no sort of each particle. Kinds are drawn in their declared order.
- **Under water** the pass draws nothing where the lens is under the surface: the water's lens cut is the
  mask, and bubbles are not planned.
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

A scene that declares no kind has no particle pass, resource, pipeline or shader text, and draws the bytes it
draws today. Kinds are fixed when the scene is prepared, as capabilities are.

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

## The system as it runs

1. **Preparation.** The scene's contributions declare kinds. The module allocates each ring and its pass.
2. **Each tick.** Modules and the game post births. A provider's field is written by its own pass.
3. **Each frame.** New births are appended, from records and from fields. The pass places, lights and draws
   every live particle the budget keeps, at the display's time.
4. **Submit.** Only a submitted frame commits the births it added.

## What this module provides

Defined here, listed in [the module list](../ARCHITECTURE.md#interfaces-track-11):

- **Particle kinds and births**: how a module or a game declares a kind and posts births, as records or as a
  field.
- **The particle budget**: the quality knob.

It lives in a crate of its own, `thrum-particles`, which depends on `thrum-render`'s contribution seam and on
no module that uses it. A module that gives kinds depends on this crate's types.

## What it asks of other modules

Settled in [the seam rulings for track 11](../ARCHITECTURE.md#seam-rulings-for-track-11). Everything is used
as built: effect passes and state from `EFFECT-GRAPH`, the environment products and lent Sun visibility from
`ATMOSPHERE`, the temporal contribution from `APPLE-PRESENTATION`. If `EFFECT-GRAPH` as built cannot lend one
contribution's texture to another's pass, WP2 adds that under ruling 2, with `EFFECT-GRAPH`'s tests kept
passing.

## Cost account

Recorded, never a gate ([decision 3](../VISION.md#goal-and-exit-rule)). The tripwires are the brief's: a
visible hitch, a comparable figure about 25% worse than its last record, growth that is not linear in what it
should follow.

- **Each tick, CPU.** One record for each birth posted.
- **Each frame, GPU.** Appending births; one placement and one lighting evaluation for each live particle the
  budget keeps; and the blended pixels, which are the cost that matters. No pass runs for a kind with nothing
  alive.
- **Memory.** A ring for each kind.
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
5. **Other builders are in the same files.** The module adds a crate and adds to the contribution list of an
   example. It rewrites nothing another work package holds.

## Proof and builder handoff

- What a CPU can decide is tested with no device: the motion function, births and their hashes, the ring,
  capacity and the budget's subset rule.
- A GPU test covers only what a device alone shows: that held time repeats, that a discarded frame commits
  nothing, that absence is absent, and that births from a field land where the field says.
- Looks are judged by eye in the module's own small example scene, a fountain, with T2 engine capture:
  `realtime` for motion and `fixed` for stills, on `mac-metal` and `chrome-webgpu`.
- Every timing is a tripwire taken under load. No quiet machine is asked for.
- Scratch goes in `tmp/particles-<work-package>/`, selected evidence in `.orchestrate/evidence/PARTICLES/`.

## Open questions

| Question | Settled by |
|---|---|
| What does the pass cost for a pixel covered, and does a lower extent hold up at a silhouette? | WP2 |
| Does unsorted blending hold for spray over foam and over dark water? | `WATERS` WP38's inspection |
| Do rain, a fall's foot and dust fit a kind as defined here? | Their modules' planners, on WP1 |
