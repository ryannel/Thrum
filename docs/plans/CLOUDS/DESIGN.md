# Clouds: the weather, from the cloud tops to the mist on the ground, that shades and lights the world

The [5 December running-scene diagnosis and forest valley design](#the-forest-valley-cloudscape) governs the next CLOUDS milestones.

13 November 2026, revised 14 November, judged again from first principles the same day, and revised after
[its second review](../../../.orchestrate/evidence/CLOUDS/design-review.md). [Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) · [brief](BRIEF.md) ·
[module list](../ARCHITECTURE.md). C02, C04, C06, C07, C08, C09 and C12 in [CONTRACTS](../../design/CONTRACTS.md),
[ENVIRONMENT](../../design/modules/ENVIRONMENT.md) and
[the hardware-native decision](../../design/decisions/HARDWARE-NATIVE-ENGINE.md) govern.
[The port decision](../../design/decisions/SEA-AND-CLOUD-PORT.md) records what this design selects and how
Broadsides may be reused. This design replaces the implementation target in
[CLOUDS.md](../../design/modules/CLOUDS.md); that page's ownership and transport rules stay in force and are
restated where they bind. Revised again on 14 November for the atmosphere as a whole:
[mist, fog and low cloud](#condensate-that-meets-the-ground-mist-fog-and-low-cloud) are this module's, and
[what that replaces](#judged-again-for-the-whole-atmosphere) is listed. Revised once more that day after the
review of that revision: [a stop at every pixel's depth and the air in parts](#the-visible-layer), the frames
of a ground row and the headless query, and
the yardstick its proofs quote. Revised 16 November 2026:
[drift is taken at the display phase](#time-drift-at-the-displays-time-evolution-on-the-tick), which
`EFFECT-GRAPH` WP4 provides. Revised again that day after that revision's review (finding MF1;
`git show f1076615a:docs/evidence/CLOUDS/design-review.md`): past the committed tick the travel is carried a
tick at a time by the step's own arithmetic, and the phase describes the target the clock consumes.
Revised 17 November 2026 after [WP3's handoff](../../../.orchestrate/evidence/CLOUDS/WP3-handoff.md): the Sun term of
[cloud light](#cloud-light) is a beam and a diffuse solution, in place of four fixed orders. Revised that day
for [the owner's bar](#how-the-module-is-proved): the look and the speed decide, references are diagnostics, and
near and far fog [share one Sun term](#condensate-that-meets-the-ground-mist-fog-and-low-cloud). Revised
18 November 2026 after [the review of 17 November](../../../.orchestrate/evidence/CLOUDS/design-review.md) (finding MF1):
[one boundary rule for every consumer](#cloud-light), what each integrator reads, and part XVII. Revised
that day again after WP3 stopped on repeated domes and shelves: a cell's column is
[a cluster of turrets](#one-weather-field-in-the-air-frame) and the shape noise is
[a billow field](#one-density-in-m¹), in place of one dome with a fretted skin (part XVIII). Revised that
day once more after [that revision's review](../../../.orchestrate/evidence/CLOUDS/design-review.md) (two findings): every
level of [the weather map](#the-weather-map) holds the query's own column at its texel's centre, and one
clearing factor takes a cell's coverage to zero with its thickness. Revised 18 November 2026 on the lead's
decision to park the form of a single cloud: WP3 closes on the sky at a glance and WP17 judges each cloud, from
the diagnosis in [risk 2](#risks). No mechanism and no interface changed. Revised that day after the review
of that parking (two findings; `git show 061432e11:docs/evidence/CLOUDS/design-review.md`): WP17 judges the
form in [a sky of weather alone](#risks), with no library shape in it, on both targets from both heights, and
the flaws are excused only until WP17 starts. Revised 25 November 2026 after
[WP7's diagnosis](LOG.md#wp7-diagnosis):
[holding the display's refresh](#holding-the-displays-refresh-while-clouds-drift-wp19-and-wp20) has its own
account, protocol and work packages. No mechanism of the sky and no interface changed. Revised that day
after [the review of that revision](../../../.orchestrate/evidence/CLOUDS/design-review.md) (five findings):
a lost refresh is counted from the OS-reported presented times and the window's account only places it; a
loss is attributed by the whole frame against the clouds-absent runs beside it; what those runs lose stops
nothing; the account's memory is bounded; and a frame's step is judged by its display time. Revised again
that day after [the second review](../../../.orchestrate/evidence/CLOUDS/design-review.md) (one finding): a
cloud run holds by how many refreshes it loses and by how long it stalls at once, so equal totals cannot pass
a freeze at the wind turn or give it to the window. Revised 26 November 2026 on the lead's decision to park
the weak noon relief on the broad lobes of placed clouds: WP10 closes on the light it retained, and the relief
is taken up later from the diagnosis in [risk 14](#risks). Revised twice more that day after
[the reviews of that parking](../../../.orchestrate/evidence/CLOUDS/design-review.md) (four findings, then
three). The relief work is no work package of this module, which is finished when WP12 is Done:
[the noon-relief follow-up](#the-noon-relief-follow-up) holds its investigation and what it must show, for the
lead to schedule. At that revision only the congestus core and the mediocris twin turrets were excused, at
noon. The follow-up
is judged by the cues of the bar, with no starting still to beat, and in motion under MetalFX; and its cost is
recorded under the noon Sun and the 10° Sun, before and after, each Sun answering for the work that runs at
it. Revised once more that day on the lead's decision after WP10 found the same cue on congestus-forked and
fair-head-tail: the four shapes share one cause, so [risk 14](#risks) excuses a flat noon lobe by the cue and
not by the shape's name, on any shape whose 10° view tells that lobe apart, and the follow-up answers for
every shape that shows it. No mechanism and no interface changed. Revised 26 November 2026 on the lead's
decision to park one cue of WP14: under broken cloud a shaft of sunlight spreads where it meets the mist and
is not followed inside it. [Risk 15](#risks) records it as a known limitation, WP14 closes without it, and
[WP22](#the-broken-cloud-shaft-follow-up-wp22), the last work package, after WP12, takes it up. The finished
sky still closes at WP12, and the module's work packages now end with WP22. No mechanism and no interface
changed. Revised that day after [the review of that parking](../../../.orchestrate/evidence/CLOUDS/design-review.md)
(four findings): the views WP14 kept under the broken preset are judged by every line but the shaft's; WP22's
two controls are judged by what each takes away; the shaft is followed in motion under TAAU in Chrome; and a
changed broken preset is judged again as a broken sky (WP22.8). Revised once more that day after the review
of those fixes (three findings, the last round): WP22.8 judges every preset whose cloud WP22 changes, overcast
and fair as well as broken, and judges broken's banks whole; and a moving shaft may fade or end while its
opening stays open, where the scene accounts for it (WP22.2). No mechanism and no interface changed.
Revised 28 November 2026 after [WP17's handoff](../../../.orchestrate/evidence/CLOUDS/WP17-handoff.md): three
more looks on turrets failed on form, on the Mac and in Chrome. A heaped cell's form is now
[a cluster of puffs](#one-weather-field-in-the-air-frame) whose interior gradient is measured in metres, held
near the camera in [the weather volume](#the-weather-volume), in place of turret caps on a level base
([part XX](#check-that-it-can-work)). What a query answers changes in one place: over a heaped cell the top
may step at a heap's edge, as it does at a placed shape's silhouette. WP23 and WP24 build the form and WP17
judges it. No interface with another module changed. Revised that day after the review of that revision
(seven findings). A heaped column's optical depth is
[taken over the whole line](#one-weather-field-in-the-air-frame), so a puff grazed between two samples is
never answered as clear. A heaped cell's [column form](#the-weather-volume) keeps the column's optical depth.
[The weather map](#the-weather-map) holds the deck's own column apart, and a ray skips only what the texels it
would have read call empty. The weather volume is [filled a part a tick and read between two keys](#the-weather-volume),
because a whole fill on each tick of a time-lapse cannot fit a frame. WP36 records and WP25 scores
[the wind series](#holding-the-displays-refresh-while-clouds-drift-wp19-and-wp20) again on the accepted renderer with requalified fair weather.
Revised once more that day after the review of those fixes (five findings, the last round). The volume shows
[one shown tick](#the-weather-volume), by a weight made from the ticks its keys hold, after a reset and after
ticks that arrive together. The drawn sky is held to
[the states its products hold](#the-weather-volume), which through a preset change are not the committed
state, and the design says what a game may rely on. The map's heaped part is taken from
[the procedural column](#the-weather-map), so a placed shape is drawn once. The governor leaves the volume schedule fixed.
No interface with another module changed.
Revised once more that day after [WP23's handoff](../../../.orchestrate/evidence/CLOUDS/WP23-handoff.md): the
puff form's first stills from the model kept shelves, lenses and a cap. Drawn again on the builder's own
model, one rule at a time, they come from the size of the puffs and from nothing else in the form
([part XXIII](#check-that-it-can-work)). [A puff is now bounded](#one-weather-field-in-the-air-frame) by the
fade length and by its thermal's height, and [a heaped cell's erosion](#one-density-in-m¹) carries finer
lobes and a firm edge. The form, its union, its rise through the base and what a query answers stand. No
item and no interface changed.
Revised once more that day after [the review of that unblock](../../../.orchestrate/evidence/CLOUDS/design-review.md)
(three findings), each about one number that the query, the drawn cloud and its shade must share.
[A cluster's interior depth](#one-weather-field-in-the-air-frame) is the deepest of its puffs' own depths,
and not the distance to their union's exposed surface. A cell's strength scales its profile before anything
erodes it, so [the heaped profile](#one-weather-field-in-the-air-frame) is all a heaped cell's
[density](#one-density-in-m¹) takes from the field, and it is what a voxel of the weather volume holds.
And [a reader](#the-weather-volume) filters that profile, makes a density from each key and blends the two
densities ([part XXIV](#check-that-it-can-work)). WP23.1, WP24.1, WP24.3 and WP24.6 are written again. No
interface with another module changed.
Revised once more that day after the review of that revision (one finding, the last round): a filter that
crossed the face between two parts of the volume read two parts' keys under one part's weight, so a
neighbour's write showed a key interval early in a strip beside the face.
[Each part now keeps an apron](#the-weather-volume), its neighbours' nearest voxels at its own key ticks, and
no filter reaches into another part ([part XXV](#check-that-it-can-work)). WP24.1 and WP24.6 are written
again. No interface with another module changed.
Revised once more that day after [WP23's review](../../../.orchestrate/evidence/CLOUDS/WP23-review.md) passed
the form's stills and failed its build on two rules no item held, and
[the design's review](../../../.orchestrate/evidence/CLOUDS/design-review-36.md) asked for four changes. The
form stands as it passed. [The deck's erosion is the deck's own](#one-density-in-m¹) under either heaped
form (new WP23.3). [A cluster stands inside its cell](#one-weather-field-in-the-air-frame), its radius and
its depth (new WP23.4). A change from fair to clear at 60× is inspected across a visible heap spanning two parts of the volume under the then-staggered schedule
(original WP17.6, [risk 2](#risks)). And [what a game may rely on](#the-weather-volume) says what is drawn at a
centre and between centres: a point is drawn clear where the query is clear across the reach of the filters
that draw it, and the reported map state identifies the map contribution at a texel centre (new WP24.7; WP12.8 written again).
No interface with another module changed.

## The request

The lead's planning task of 13 November 2026:

> Plan the CLOUDS module (docs/plans/CLOUDS/BRIEF.md). The owner, asked whether SEA and CLOUDS planning could start
> now rather than waiting on their port timing, said (13 Nov 2026): "On 2 use the fable planner like normal but you
> can bring that across when it makes sense." Lead's reading, to record as an assumption: planning starts now, and
> the owner leaves to this plan when the Broadsides Rust work is brought across, within
> docs/design/decisions/SEA-AND-CLOUD-PORT.md (module by module, no wholesale import, Broadsides untouched).
> Work packages that depend on unfinished modules wait on them as usual.

The owner, 14 November 2026, through the lead:

> You can fully use everything in broadsides. But we should make sure that it aligns with the approach we want.
> But yes, you can copy that code out and reuse as is if it's useful.

> We can fully reuse anything from broadsides, but it's there as a resource where it's useful, it shouldn't dictate
> design.

> So in broadsides you will find both a procedural cloud setup as well as pre-baked clouds. The idea being that we
> could support both those two sky types as well as a hybrid as needed by the game being built.

> That's the approach we were going with in broadsides that might not be the right approach here. The agent should
> look at that work from first principles and figure out how to design the best possible atmospheric system for the
> thrum game engine. Maybe that's a flexible set of cloud capabilities built from what we did in broadsides, maybe
> it isn't, but it should start from first principles.

The owner, 14 November 2026, later the same day:

> Oh and for clouds we also need to be taking into account mist / fog. We want a plan that's able to deliver on
> top quality atmosphere.

The lead's task with it: "Revise the plans so Thrum's atmosphere reaches the quality of shipped high-end games as
a whole: sky, clouds, haze, and mist and fog (ground fog, valley mist, fog banks over water, low cloud the camera
can enter), lit consistently and changing with the weather and time of day. Settle from first principles which
module owns what across CLOUDS, ATMOSPHERE and any other affected module, keep one authority for each kind of
state".

The lead's planning task of 16 November 2026, after WP2's builder ended `BLOCKED needs_dependency`:

> CLOUDS WP2 needs something no plan provides yet. The builder wrote: The planner must settle and assign the shared
> display-time interface change before WP2.7's uneven 60× shade motion can be completed.

The owner, 17 November 2026, through the lead:

> Ok let's lower the bar.

The lead's task with it: Thrum is a game engine; the aim is the most plausible result as fast as possible, not
physical accuracy. Rendering passes when it looks as good as shipped high-end games against an agent-written
inspection list and runs fast. Physical or f64 references stop being pass/fail gates and stay as diagnostic tools.
[How the module is proved](#how-the-module-is-proved) applies it.

The lead's reading, recorded as [assumptions](PLAN.md#open-for-the-human): the owner's last words govern; the
design of 13 November, [the brief](BRIEF.md) of 10 November and the port decision describe the Broadsides
approach and are inputs to judge, not constraints; Broadsides code, shaders and assets may be copied and reused
as is wherever this design finds them useful; Broadsides itself stays unmodified.

So this design starts from who uses a sky in Thrum and what each needs, chooses its mechanisms against that, and
only then says what Broadsides has that serves them. [Judged from first principles](#judged-from-first-principles)
gives the verdict on every choice the design of 13 November inherited: six changed, and the rest are kept for
reasons that do not rest on Broadsides having built them. [What Broadsides offers](#what-broadsides-offers) says
what may be copied.

It is not a blind study. Read for it: the design of 13 November and [its review](../../../.orchestrate/evidence/CLOUDS/design-review-1.md);
the Broadsides procedural notes at `b4d8250e6` (`THRUM-PORT`, `RUNTIME-DESIGN`, `COST-2026-11-06`, `COST-MODEL`,
`ASSET-CONTRACT`, `PROCEDURAL-COMPLETION`, `bw_core/src/weather.rs` with its data file, and for this revision
`bw_core/src/medium/scatter.rs`, `bw_render_clouds/src/phase.rs`, `cloud_lighting.ron` and the list of its cloud
shaders); the baked path at `79637f789` (the library's README, licence record and `B3-HANDOFF`, the growth proof
and its motion review, the first sections of `PIPELINE-DESIGN`); and in this repository the designs of
`EFFECT-GRAPH`, `ATMOSPHERE` (environment products), `CONTENT-LOOP` (leases) and `WATERS`, with
`atmosphere/cloud.rs`, `cloud.wgsl` and the diagnostic provider in `examples/v1-game`.

## A storm moving across the valley

On 16 December the owner extended the scope to approaching fronts, towering storms, rolling clouds and
skies that break up as the weather changes. The test is an uncut view from the ground. A distant ridge
loses its sunlight, then disappears behind a rain shaft while the near ground is still dry. Towers feed a
spreading anvil. The lower bank advances overhead. As the updraft dies, the rain weakens, the bank opens
and sunlight reaches the ground through the gaps. A turn and a walk must reveal the same event in the same
place. Inspect real-time Metal and Chrome submissions at ordinary speed and as a labelled time lapse.
Judge scale and relief against Horizon Forbidden West: Burning Shores and the changing light against
Red Dead Redemption 2. A stable fair-weather pan alone cannot answer this test.

Keep the committed weather tick, wind integral, public queries, Sun-path optical depth, sky light and
reflection products, scene effects, exposure, reconstruction and capture. Keep fair and placed clouds
available. The current valley cycle eases one coverage and type target for the entire view. No amount of
detail added to that transition can put clear air, a moving rain shaft and the trailing edge in different
places. For a frontal system replace that global transition with a spatial field. One simulation owns
the weather. Rendering can refine a silhouette but cannot move the storm or decide where rain falls.

First prove that changing moisture, stability and wind changes formation, height, movement and decay in
the headless model. Then make the resulting volumes visible and light the terrain from that same field.
Inspect growth, rolling motion, rain, shadow, clearance and the light after passage before adjusting
fine detail. Finish with cross-device motion and capture-off cost at each retained quality setting.
The forest's authored shower and its interval receipts remain separate, pre-existing profile choices.
The front supplies no new mass to a physical receiver until an exposure provider accepts C09 intervals.

### Committed weather query

A game constructs a `Front` with a seed, a `Sounding` and a `ColdPool`. The current moves with
the world's wind integral plus its reduced-gravity speed along the supplied horizontal normal.

The default line has distributed initiation. For a single outbreak use
`Front::with_local_trigger(t)`. In the valley and at sea the lifting disturbance starts
at the middle of the boundary 300 weather seconds before the epoch. A feeder at
distance *s* along it starts to rise after *s/c* plus a seeded fraction of its local
turnover time, where *c* is the same reduced-gravity speed as the advancing cold air.
Lowering the temperature contrast slows both motions. Zero contrast gives no lift.
The surface wind still translates the whole line. A new trigger replaces the previous
one during construction. Ambient convection and high ice keep their own histories.
This is a finite game approximation to [initiation near spreading cold pools](https://agupubs.onlinelibrary.wiley.com/doi/full/10.1029/2023JD038635).
It does not resolve gravity waves or secondary cold pools.

Height is above the supplied datum. The solver integrates vertical kinetic energy in steps of at
most 100 m, switching from dry to moist cooling at the lifting condensation level. A parcel
stalled below that height contributes nothing. A narrow core mixes with its surroundings more
rapidly. Use fractional mixing of 0.25 divided by the seeded core radius in metres. Integrate
the temperature difference from the surrounding air analytically within each step. After
saturation, approximate evaporative cooling of the entrained air using 0.22 times the surface
dew-point depression. Drag includes a contribution proportional to mixing. The closures are
game approximations. The [entraining plume literature](https://journals.ametsoc.org/view/journals/atsc/74/11/jas-d-16-0169.1.xml)
motivates the radius dependence, without validating those coefficients.

Tabulate ascent time, squared speed and the wind integral. At cloud base
the updraft shares the ambient wind. Above it, the air mixes towards the
local wind and a pressure gradient contributes to horizontal acceleration.
Use the [momentum term in Bretherton et al.](https://www.gfdl.noaa.gov/wp-content/uploads/files/user_files/miz/papers/bretherton04new.pdf#page=4)
as a closure. Its pressure response of 0.7 is an assumption when applied
to a deep tower. For wind varying linearly with height *z* up to *H*,
the fraction of shear acquired after rising *s* from cloud base is

```text
L(s) = (1 − 0.7) (1 − exp(−εs)) / ε
u(z) = (z − L(s)) / H
```

Here *ε* is the same mixing rate as for buoyancy. Within each flight step
use the time mean height at constant acceleration. Subtract the integrals
at cloud base to find the displacement relative to the feeder. The inflow
relative to the moving boundary is half its reduced-gravity speed.
Ice already discharged at the cap travels in the ambient upper wind.

The interval between heads scales with feeder radius divided by lift speed.
Treat each cell as a [sequence of updrafts](https://www.pnnl.gov/publications/thermal-chains-and-entrainment-cumulus-updrafts-part-1-theoretical-description).
Two pulses rise on opposite flanks after the main head. Give each its own narrower core
and weaker initial lift. Each solves the same equations, so one can stall below the cap
while the other reaches it. All three share an end to organised ascent.
Only the main core supplies the anvil and rain. These choices approximate a feeder and
its margins independently of the observer.

A slender updraft can drift more than its width between two heights. Approximate
the wind path with two overlapping straight segments, each joining two points on
the integrated path. The centre of a horizontal section of the ellipsoid moves along
the segment. The CPU query and GPU deposit evaluate the same incline. Include both
ends when binning, bounding the view and testing the domain.

The column carries a succession of rising heads. Each follows the same flight
table at its own age. The release interval is the time to refill a diameter of
the core at the feeder speed. For a deep, slow plume, group pulses down to four
in flight by setting a lower bound of a quarter of the transit time from saturation
to the cap or stall. Keep a head for two more intervals as it turns outward,
sinks and thins. Fresh cloud can overtake it. Reconstruct the six possible release
times directly from the weather clock, including after a seek.

Resolve the end of the updraft with the same ascent table. The seeded
active interval ends 260 s after the nominal supply duration. Count back
one flight to find the last launch on each path. Limit this flight to
the supply duration left after the flank delay. A slow flank can still
be rising at cutoff. As the last air ascends, fit the two stem sections
between it and the leading head. At each section's midpoint, invert the
ascent table to find the launch time of the air now passing through it.

Take the time for the inflow to cross one core diameter, bounded by the
available launch interval. Reduce the incoming fraction over that time
using smoothstep. Each grouped head carries the mean fraction over its own
release interval. For remaining time in units of one crossing the primitive
is zero below zero, *x³(1 − x/2)* up to one and *x − 1/2* thereafter.
Also mix remaining liquid out over the final crossing of the active interval.
This is a closure for a prescribed cell. The shower and ice retain their
own residence times. Air already aloft can outlive the lower column.

Apply the same wind secant to the lower and upper ends of each rising and
returning lobe. Each active train needs at most two inverse lookups for the
stems and two endpoint drifts per lobe. The pulse integral uses no
time steps.

For a rising column of radius *R* and speed *w*, approximate
[volume flux](https://gmd.copernicus.org/articles/15/3447/2022/index.html)
by π*R*²*w* at constant air density. At the base speed *w₀*, mixing
adds 0.5 times core radius times *ε* per metre of rise, or 0.125.
The moist envelope includes an additional 18% of the feeder radius
at the base. Where *w* exceeds *w₀* multiply the mixed radius by
√(*w₀/w*) to carry the same flux. Keep the uncontracted envelope as
a bound during deceleration and limit both radii to the feeder radius.
Near a stall some air leaves the rising core. This avoids a singular
radius as *w* approaches zero. The stems thin as a larger fraction of
their core mixes out. Acceleration costs one squared speed per
flight level. Interpolate it in height when sampling a stem or head.
The [radar observations of rising turrets](https://journals.ametsoc.org/view/journals/atsc/63/5/jas3701.1.xml)
inform the succession and return flow.

#### Circulation within a rising head

In a uniform column the broad stem can hide almost every passing head.
Separate the part still rising continuously from the circulating air.
At rise *z* reserve a fraction *P* = exp(−*εz*) of the moist area for
the stem. Use two equal supports, each two thirds of the occupied
height. For unit radius their stronger parabola integrates to 51/80
of a cylinder with the same radial profile. The factor follows from
integrating (1 − *u*²)² over −1 to ½ for each half of the stem, in
vertical semi-axes. Scale each radius by √(80*P*/51), limited by the
reach of moist inflow.

A pulse represents a length Δ*z* of air between two successive launches.
Stop measuring the length when the first reaches its ceiling. Using
the mixed radius *R* and *P* at the midpoint, set the equivalent head
radius cubed to ¾ *R*² (1 − *P*) Δ*z*. Bound it by the feeder radius
and by half the rise. Give half this volume to a leading sphere and
the other half to three lobes 120° apart on a circulating ring.
Release phase sets their orientation. Their volumes sum before
overlap. The optical field still takes the maximum of overlapping
parabolas and makes no claim to conserve water for surface wetting.

Use the interior of [Hill’s spherical vortex](https://eprints.nottingham.ac.uk/56753/1/HelenTerryThesis.pdf#page=25)
(equation 2.22) as an approximation for the [circulation of a convective
thermal](https://weather.ou.edu/~hblue/metr6223/MorrisonPeters18.pdf).
For dimensionless horizontal radius *r* and vertical offset *h*, the
velocity in the moving frame is (*rh*, 1 − 2*r*² − *h*²). Measure
time in units of 3/2 times travel divided by the mixed core radius.
With initial core radius *a*, this clock advances by
3 log(1 + *εz*/2) / (*εa*) during ascent. After arrival integrate
the terminal speed tapered by one minus smoothstep across the
two remaining intervals, using the final mixed radius. Lower the
head by one radius on a half cosine as its supply expires.

Retain the normal strain of this velocity field. Both horizontal
axes expand in proportion to *r* and the vertical axis contracts
as 1/*r*². Set *s* = (1/6)^(1/3), *c* the squared radius at maximum
height and *v* = *r*²/*c*. Each lobe has width *s*√*v* and half-height
*s*/*v*. On a streamline *r*²(1 − *r*² − *h*²) = *c*². Choose the widest
excursion with |*h*| + *s*/*v* ≤ 1 so the lobe reaches the ceiling
without clipping. This gives *c* = max *s*(2 − *s*/*v*)/(1 + *v*²),
at the positive root of 4*v*³ = *s*(3*v*² + 1).

Let *A* and *B* be the larger and smaller radial turning points.
The solution for *r* is *A* dn(*Aτ* | *m*) with *m* = 1 − (*B/A*)².
With *K* the complete elliptic integral of the first kind in parameter
notation, use frequency π*A*/*K*(*m*) and nome
*q* = exp(−π*K*(1 − *m*)/*K*(*m*)). Stagger the three phases by their
azimuths. Keep harmonics 1 and 2 in the ratio of Jacobi theta functions
and take the logarithmic derivative to find *h*. The next coefficient
before doubling is *q*⁹ < 9 × 10⁻¹². The CPU test differentiates the
orbit and checks both velocity components. The same geometry drives
the point query, the light field and the view on every recipe.

#### Cloud carried out of the column

Air that mixes out of an updraft can stay cloudy after it stops rising.
Carry a bulk total water mixing ratio up the same flight table. Integrate
hydrostatic pressure from 101,325 Pa at the datum, using dry air at the
midpoint of each step. At cloud base initialise the parcel at saturation.
Above it exchange a fraction 1 − exp(−*ε* Δ*z*) of the parcel water with
the environment. Assume the surface relative humidity throughout the
free air. Use the [Murphy and Koop saturation pressures](https://www.eol.ucar.edu/data-software/conventions-and-standards/water-vapor-pressure-formulations)
over liquid and ice, with the same transition range as the phase of
the rising cloud. At pressure *p* and vapour pressure *e*, use 0.622*e*/(*p* − *e*)
kg per kg of dry air. Multiply excess over saturation by the parcel air
density to get suspended water *q*. Relax the part above 1 g/m³ with a
1000 s time constant, following the [Kessler warm rain closure](https://journals.ametsoc.org/view/journals/clim/27/4/jcli-d-13-00171.1.xml).
Using this loss through the mixed phase is an approximation. The margin
uses the water still suspended. The same rate estimates the loading
of drops forming inside the cloud. The shaft to the datum has a
separate onset and remains the only source of rain at ground level.

Estimate the mass *d* that one cubic metre of ambient air can evaporate
before becoming saturated. Cooling by evaporation reduces the humidity
deficit, so divide the deficit by 1 + (*Lᵥ*/*cₚ*) ∂*rₛ*/∂*T*, with *rₛ*
the saturated mixing ratio at ambient pressure. Store *q* and *d* at
each height. At the centres of four layers between the base and the
height reachable during supply, take the lateral release rate per unit
volume as *ε w q*. Using the entrainment rate also for lateral release is
a [bulk exchange approximation](https://gmd.copernicus.org/articles/15/3447/2022/).
The updraft speed comes from the original buoyancy model.

For a release of age *t*, expand its cross section by *A* = (1 + *k t*)²
with *k* half the exchange rate per metre times the speed relative to
the environment, including vertical speed. Evaporation leaves
max(0, *q* − (*A* − 1)*d*) per original volume. Follow a coherent eddy
until dry or until ambient air makes up half of the mixture. The
horizontal velocity relative to the air decays as 1/*A*. The exact
displacement in the moving frame is the ambient velocity times *t*
plus the initial excess velocity times *t*/(1 + *k t*).
Carry both tips along this path at their respective heights.

Keep one smooth support per layer and updraft. Integrate the release ages
still present, with the same final inflow taper as the rising heads. Four
Gauss points on each side of the taper integrate mass, age and expanded
area exactly for this model and approximate the momentum terms. The
variance of a parabolic ellipsoid on an axis is its squared radius divided
by seven. The fraction of a core volume exchanged over a residence time
*T* is approximated by *ε w T*. Multiply that fraction by core area
and the water-weighted mean expansion. Add seven times the variance
of the transported centres to each squared radius. Use this width
even during startup and cutoff, and apply the finite release through
the water integral. A thinning release can then lose density without
collapsing onto a saturated point. Dilute the water by the resulting
area and cap the concentration at the reference 0.20 g/m³.
The active margin fades with the shower. It contributes to the same
convective material sampled by observers, lighting and the visible layer.

At the advancing edge the [lift over the cool outflow](https://www.hko.gov.hk/en/education/weather/meteorology-basics/00464-arcus-cloud.html)
produces a [shelf cloud](https://www.weather.gov/ddc/glossary). In the moving frame each feeder
samples two staggered streams. New condensate rises at the nose and returns over the top
while the inflow carries it back into the feeder. Approximate the radius by the smaller of
the cold depth and half the feeder radius, and the angular speed by local lift divided by
that radius. A shallow top compresses the vertical part of the stream. The layer
feeding it from behind rises through at most one cold depth and inclines with
the incoming air. At setup only, average the neighbouring displacements with
Gaussian weights whose standard deviation is the distance the current travels
in one local turnover. This represents sideways pressure communication at
the reduced-gravity speed. It shifts the low shelf and its fragments together.
The ascending stems, shower and ice retain their original positions.

Six samples per stream, separated by 45°, fade in at entry and out by 270°.
In orbit units let *t* be the local tangent times 1.5 chord lengths, including
the throughflow. Let *r* be the core radius. Start with two intervals of
mixing and grow the core by one eighth of each metre travelled around the
roll, with ±15% variation at birth. Take the support in the cross section
from *r*² **I** + *t t*ᵀ. A triangular factor gives the vertical radius, lean
and remaining horizontal radius in the same representation as an inclined
updraft. The long axis follows the air over the top and down the back.
Along the line, combine the core in quadrature with 1.5 lane spacings.
Each time query reconstructs the active samples directly from their birth
times. There are still two lanes, the same sample limit and no extra
per-parcel GPU data or shader samples.
Hold the dew point fixed and relax each core toward the temperature of the cold pool.
The exchanged fraction after distance *s* is 1 − exp(−0.25 *s* / *r*), using the same
fractional mixing law as the plume, here with the local core radius *r*. Apply the dry
cooling rate to the resulting temperature difference to find the parcel's condensation
floor. For the main stream use distance along the circular orbit. Up to three small
[scud fragments](https://www.weather.gov/spotterguide/glossary_s) per lane move into the
inflow beneath it. Each mixes over the head radius, then over its own arc and travel in
the inflow. They rise at the angular speed times their smaller radius. Sample their
amplitudes and widths at birth. Discard a fragment entirely below saturation. Both
populations share the feeder's growth and decay, and the ascent limits their height.
Small lobes move in the returning parcel frame and broader variation moves with the sheared air.
These are reduced kinematics. There is no stored vortex field or measured mixing rate.

The sounding sets the frozen fraction throughout the rising cloud. Its ambient
temperature decreases from the ground datum to the cap, then holds. Use the same
smoothstep from 0 to −38 °C at each height and at the cap. This approximates
[mixed-phase conditions](https://ntrs.nasa.gov/api/citations/20200005088/downloads/20200005088.pdf#page=4).
[Satellite tracking](https://doi.org/10.1029/2019JD032146) shows why a single
glaciation temperature would be inadequate. The estimate omits differences in
nucleation, parcel temperature and supersaturation. The upper outflow spreads
with shear only if ascent reaches the cap. A warm cap produces no outflow ice.

Use the final speed *w* and the mixed core radius *a* at the cap, excluding
the moist fringe. Start the ice 0.32 feeder radii outside this core.
Approximate the air turning
outward beneath the inversion as a cylindrical core feeding a layer
of depth *h*. Equate π*a*²*w* d*t* to *h* d(π*R*²). At age *t* this gives
*R*² = *R*₀² + *a*²*w t/h*. Use 46% of feeder radius for *h* and stop widening
at 2.45 feeder radii. These are closure choices for the support, with dilution
and a thinning ice fraction modelled separately.

At any tick the ice aloft was released between arrival at the cap and cutoff of
the warm supply, less the ice older than 720 seconds. An age moves with the cap
wind, subtracting the full speed of the line in its local frame. After cutoff the
last ice separates from the advancing weather. The upper surface stays at the
inversion. A row of sampled ages broke into repeated dots as the ice drifted away.
Use one continuous plume per feeder. Interpolate the area linearly between the
clipped endpoint areas. In units of the widest radii let *D* be the offset from
the youngest centre, *V* the travel and *s* the youngest to oldest area ratio.
Minimise |*D* − *tV*|² / (*s* + (1 − *s*)*t*) over ages *t* in [0,1] with the
positive root of the derivative's quadratic numerator. CPU and shader use the same
rationalised root. Weight the resulting profile by dilution with age, suppressing the
gradient when travel is small compared with the width.

Translation moves all ice, including the broad tufts. Stretch finer structure by
the wind difference across the mean initial thickness acting for half the residence
time. Using the full drift for this stretch produced straight streaks even without
shear. The target is the fibrous structure in the [WMO description of
Cumulonimbus capillatus](https://cloudatlas.wmo.int/en/species-cumulonimbus-capillatus-cb-cap.html).
The deposit and both ray paths share that wind and the sloping rain trajectories.
The ray follows each source separately. A rising head can already be frozen
when it protrudes through the streaked anvil. Only the spread outflow inherits
the anvil texture and motion. The frozen part of a head travels with the head.
Precipitation requires
a deep column, a formation delay and time to fall below the base.
Drops fall at 7 m/s relative to the air. The shaft tilts from the release point to the landing
point using the layer mean of a linear wind profile, less the advance of the boundary. The
committed wind integral already includes the translation of the air. Both the CPU query and
the volume deposit use this displacement. The sea starts with a steady trade wind, including
the travel before the chosen inspection time, and uses the ordinary sea reflection path.

Resolve precipitation above cloud base separately. In a deep cell the
source grows as a smoothstep over 2,700 to 5,500 m of effective rise.
Truncate that interval at the reachable height. The normalised
smoothstep derivative 6*x*(1 − *x*) has mean ½ and variance 1/20.
Sample the interval at ½ ± ½/√5 to match its first three moments.
Each height supplies a continuous range of falling drops. Estimate
the loading there by applying the warm rain closure to the available
water over the 200 s formation time. A full veil has 0.447 g/m³,
equivalent to 0.00067 per metre of extinction for water spheres of
1 mm effective radius in the geometric optics limit.

Start the first drops at ascent arrival plus formation time. They
inherit the updraft's displacement at release. Approximate a local
downdraft by the inflow speed and carry the drops horizontally in
the same relative inflow plus the wind integrated over the descent.
Their width includes the rising core and the same lateral mixing
over a fall from the source. Stop releases early enough for the
last drops to leave before shower cutoff. One inclined support per
level spans the surviving interval, limited to cloud base. Scale by
the occupied fraction of the transit. Where supports overlap take
the maximum, as for the other parcels. Only the shaft below supplies
the drift for fine streaks. These are optical estimates. They do
not track individual water through the cloud or transfer mass to
a receiver.

The visible rain needs a cloud above it as the strongest updrafts die.
[Observed sloping front-to-rear ascent](https://www.atmos.washington.edu/MG/PDFs/AMS-Monographs18_Houze_100Years-MCS-Research.pdf#page=14)
guides a single extra support per precipitating cell. Follow saturated air
from cloud base over the shaft. Estimate its speed from the time the
updraft takes to rise 2,700 m from saturation. Allow at most 2,700 m
of rise during a transit, the minimum depth that can feed the shower. The
horizontal integral uses the mean wind over that rise, less the full speed
of the advancing line. Its quadratic path supplies the grid bounds. One
inclined support spans the chord from the youngest release to the oldest.

Take one transit as the time for drops to fall through 2,700 m at 7 m/s.
Use the shorter potential duration of precipitation if it is less than a
transit. Stop releasing air one such interval before the shower ends.
Integrate the depth-dependent source over surviving ages by two-point
Gauss quadrature and divide by a full transit. The layer builds and thins
without a replay buffer. These kinematics approximate a local saturated
layer. They do not predict condensation rates or alter the shaft's
ground arrival, terminal speed or rain concentration.

Behind each shower, up to five releases of moist air separate from the moving line.
The available depth at release limits their strength. The assumed lifetime is a few
overturning times, bounded by the shower tail and twelve minutes. A fragment settles
linearly in height. Integrating a linear wind profile gives a quadratic horizontal path.
Its two end tangents come from the winds at release and evaporation, after subtracting
the speed of the boundary. The control hull plus maximum radii bounds every intermediate
position, even if the wind reverses. Each sample evaluates the path directly. The
[NWS squall-line cross section](https://www.weather.gov/media/ohx/PDF/Weather101QLCS.pdf#page=17)
guides the separation of new and decaying cloud. The low fragments approximate breakup
behind the shower. The extensive trailing stratiform rain region remains outside this model.

This is a finite convective line, with prescribed environmental gradients, eleven seeded
updrafts, their supply durations and a bounded set of lobes. It has no pressure solve or
feedback from terrain. The existing controls scale available condensate (coverage) and the
convective share (kind). In this profile both translation and ascent use the existing weather
time scale. A `FrontFrame` can be reused without allocation. Its point queries return the peak
coarse concentration of each phase in overlapping supports at that instant. Empty space is
clear. A value is dimensionless and independent of a viewer. The visible fine structure and
precipitation extinction require separate qualification.

### The air surrounding the storm

An isolated storm should be possible. It should also be possible to have ordinary
convective cloud on either side of the line, including after the last shower.
The missing inputs are mixed-layer depth and surface buoyancy flux. These are
prescribed alongside the sounding. The condensation level comes from the same
humidity deficit as the deep towers. The undisturbed inversion limits shallow
ascent. Forced ascent at the gust front can reach the upper cap. A dry layer or
one without a surface heat source contributes nothing.

Use the [convective velocity scale](https://journals.ametsoc.org/view/journals/atsc/80/3/JAS-D-22-0079.1.xml)
`w* = (B₀ h)^(1/3)` and the turnover time `h / w*`. Advection uses the integrated
lower wind and the shear at the middle of the saturated layer. Thermal lifetimes,
organisation and widths are a seeded approximation to patchy convection. A broad
shoulder and two staggered rising heads share a base. The clouds expire smoothly
between pulses. This is a periodic 36.864 km air mass, independent of the
camera, with up to 121 active sites. The horizon can expose repetition. It is
a way to test an approaching front over land and sea with changing surroundings.
The prescribed heat flux does not yet respond to the ground's temperature or
to cloud shadow.

The valley profile uses 1950 m with a buoyancy flux of 0.004 m²/s³. The sea
profile uses 1700 m and 0.0028 m²/s³. These are authored boundary conditions.
Trace the periodic layer out to the weather range just as the point query
does. A shadow ray climbing at 32° travels almost 8 km before reaching a
4.2 km layer. Half the layer's horizontal period can be only 6.144 km.
Using that distance to stop the trace lost clouds above the mountains and
let sunlight reach the pass. On view rays taper the last 30% of the range
as for high ice. The light cache still represents the nearest period. A
distant repeated parcel can inherit shadow from a nearer storm. Check that
approximation near the horizon. Allocate the shallow density and light
volumes at setup from the potential head count. The ordinary
128 × 16 × 128 pair costs 2 MiB at four bytes per texel. Above
1,024 possible heads this would supply fewer than 16 horizontal
texels per head. Use a 192 × 16 × 192 pair there, 4.5 MiB. Keep
the vertical spacing through a thin layer and the same 16 × 2 × 16
overlap bins at either pitch. This changes neither the index capacity
nor the number of passes. Without a thermal source each binding needs
only one texel. The
deep storm can retain its original sampling density. Deposit and light both
fields together, including their mutual shading. Merge their contributions
in one traversal of occupied height intervals before aerial perspective and
composition. Test for double lighting, seams, disconnected low cloud and false
shadows. Check cost by repeating the isolated bank camera path.

### High cloud before and after the crossing

`Front::with_cirrus` adds an upper source of ice. It can occupy otherwise clear
air after the line has passed. The inputs are a layer depth *D* below the cap
and the peak vertical optical depth of a continuously full column. Use the same
temperature response as the anvil and the committed coverage. A warm cap, zero
coverage or zero optical depth supplies no ice. The valley uses 1600 m and
0.38, the sea 1850 m and 0.42. These are prescribed atmospheric conditions.

The [WMO account of wind shear](https://cloudatlas.wmo.int/en/identifying-clouds.html)
describes trails that lag their heads as the wind decreases with height.
For cap height *H*, change in horizontal velocity *U* between surface and cap,
and constant settling speed *v*, a crystal at fraction *f* of the descent was
released *fD/v* seconds earlier. The velocity deficit grows linearly from zero.
Its integral is *U(fD)²/(2Hv)* metres. Subtract the accumulated surface wind
and the cap flow, then add this lag to find the point of release. Reversing
the shear reverses the trail. The model uses a representative 0.4 m/s. Real
[terminal speeds vary with the ice](https://journals.ametsoc.org/view/journals/atsc/57/7/1520-0469_2000_057_0916_cctv_2.0.co_2.xml).

A seeded field with four spatial scales describes regions of ascent. Each
scale has its own cycle in units of fall time. Precompute the two coefficients
of each cycle at the 32 × 32 sites of a periodic 131.072 km region. This uses
64 KiB shared across copies of a front. Each sample evaluates four ages,
the midpoints of equal intervals across the fall. The CPU query and GPU use
the same 4096 bytes of source strengths. Interpolate in age and across
neighbouring sites. The query returns the coarse ice fraction with vertical
profile 4 × *f* × (1 − *f*). Multiplying by 1.5 normalises the profile's integral
for optical depth. These sources approximate ice generation and sublimation.
There is no water delivery to the ground.

A separate height interval avoids extending the bank march through the gap
between low and high clouds. Each lit volume cell uses three samples of
the upper Sun path for incident light. The direct shadow map needs more
precision when a single path crosses many sheared release cells. Use
six, eight or twelve samples per active texel with increasing quality.
At 512² the twelve-sample case adds up to 2,359,296 filtered release reads
per refresh over the original three, with no new storage or receiver
lookup. Keep the count fixed as the Sun moves. Average the normalised
vertical parabola analytically in each step of width *w* in fall fraction.
Use `6 (f (1 − f) − w²/12)` at its midpoint *f*. A uniform source then
integrates to the specified column depth. The sky cube takes four samples.
For the player, estimate the distance across the ice by combining a low
slant of four layer depths with the end-to-end wind lag in quadrature.
Request two samples per broad filament cell (4450/8 m). Bound the count
between one and three times the quality minimum of four, five or seven.
Thin layers keep the minimum and deep sheared layers gain resolution
without changing the sample grid when the camera turns. At fine quality
this costs at most fourteen more release reads per active view ray, each
with up to three noise reads if ice is present. The view and cube stretch small
eddies along the shear. Bend the
trails across the shear with the 8-cell octave of the 35 km tile and along it
with the 20-cell octave. In each direction scale the displacement by the cell
width and the 0.68-cell ramp, then by 0.52 and 0.24 respectively. Before
texture quantisation the bound on the norm of the horizontal displacement
gradient is √(2 × (0.52² + 0.24²)), about 0.81. A fixed metre displacement
applied to fine noise instead folded the trails into rings. The Sun path
uses the shared coarse field. Fade the last 30 percent of the 90 km range.
Integrate the high cloud and the lower volumes separately and composite them
by splitting the upper optical depth at the opacity-weighted distance of the
other volumes. This approximates a ray where the anvil overlaps cirrus. Only the player view applies aerial perspective.
Retain transmission and the opacity-weighted depth and contributions of the
mixed layer and upper ice. One motion vector blends the travel of all three
air masses according to the removed light. Use the same cap origin for
detached anvil ice and the background cirrus. Keep that origin current
even with no cirrus, so a detached plume cannot inherit the cold pool's
velocity. When high ice obscures part of the anvil, its transmission
attenuates the anvil's motion weight along with its radiance.
The four-byte texture upload per
site also applies to the lowest quality setting. This adds one filtered
texture and uses the existing dispatches and transport attachments.

Convert the liquid fraction into visible extinction with
[the droplet cross section](https://repository.library.noaa.gov/view/noaa/51447/noaa_51447_DS2.pdf#page=2)
3 L / (2 ρ rₑ). Use 1000 kg/m³ for water density, 0.20 g/m³ for liquid
water content at the dense end of the filtered volume and 10 µm for
effective radius. The resulting coefficient is 0.030 per metre. These
are representative values for the reduced model. [Measurements in
trade-wind cumulus](https://doi.org/10.1029/2009GL038257) show how radius
and dilution vary within real clouds. The parcel model does not resolve
the droplet spectrum. Keep the assumed water content out of the rain budget.

For convective water, apply the occupancy curve to the whole condensate
before dividing its extinction between droplets and ice. For frozen fraction
*f*, the dense limit is 0.030 × (1 − *f*) + 0.00405 × *f* per metre.
Thresholding both shares independently would clear holes in a mixed cloud.
Weight scattering by each share of the extinction. The ice fraction by
volume and its contribution to optical depth differ even at equal volumes.
The CPU sight line, the shadow, the Sun and sky paths, the reflection and
the main ray all use one profile. Its three values fit in one additional
uniform vector. This needs no extra texture reads or density channel.

In the separate anvil volume use an extinction coefficient of
0.00405 × *q* × (0.12 + 0.88 × *q*) per metre for ice fraction *q*. Take
the greater of tower and anvil extinction where they overlap. Count
the greater of the two ice contributions once. This reduced
model leaves a thin tail as the anvil spreads. In the previous version, using
the liquid threshold for sparse ice and adding noise to its concentration
left a bright, regularly interrupted fringe on decaying lobes. Multiply
the ice concentration by the filtered variation. Filter at the grid spacing
during deposition and along the wind-stretched ray in the view.
The 20-cell octave of a 3.9 km tile gives a transverse scale of
195 m. Stretch that scale by the relative displacement across the
sheet. A vertical correlation length of about three such widths
keeps the strands visible through its thinning depth. The deposit
and both rays still use the same three-dimensional tile. This changes
the coordinates and weights of existing reads.

Use a mean cosine of 0.75 for the anvil. The diffuse source depends on
the actual optical thickness so a drying cell can lose its light. The
lighting volume traces the full direct beam. The separate thin ice
path can split out the narrow forward peak analytically.

### Cost and ownership

Use a bounded parcel model and a fixed working set in the moving air frame. Evaluate the inexpensive
macrostructure once for a committed state. The view and light paths must share those data, including
when the camera turns. Full fluid grids covering tens of kilometres at metre resolution would spend the
budget on empty air. Instead bin the parcels spatially, amortise their density and lighting over rays,
and reserve small-scale, filtered erosion for occupied samples.

`Shade::into_front` consumes the dedicated sky and retains its weather publisher, light targets
and extent. The [valley front](../../CAPTURE.md) uses it from the first scene through the cooked
replacement. Both front scenes can sample the Sun depth through the
[atmosphere's view volume](../ATMOSPHERE/DESIGN.md) at the same exposure
as the average air response. This quality choice leaves the cloud field,
the sky for reflections and the weather clock alone.

The field has 224 × 80 × 96 texels in a box fixed to the line's swept supports,
including shear and the full fall to the datum. The 33 updrafts have at most
162 flight levels each, including the ground and a split at cloud base.
Each stores six doubles including 16 bytes for water and evaporation
capacity, up to 85,536 added bytes excluding spare vector capacity.
With up to 1,705 supports in a line with surface heating, incline costs 27,280 bytes and
optional plume shape costs 68,200 on this Mac (152 bytes for a whole support).
The 64-byte GPU record reuses the drift lanes and a spare scalar for a linear
weight over altitude. Rain and rising air are separate constituents.
Ice stores travel, area ratio and dilution in the same record. Each
updraft can supply two stem sections, 24 pulse supports and four
cloudy margins. The CPU bins up to 1,342 storm supports and
363 surface-layer supports into 8³ tiles in two linear passes. An elevated
layer replaces the surface layer and can carry up to 2,523 supports. Reserve
the source's actual maximum at setup. A source without a line reserves
no storm records or index masks. In each storm tile one word
represents up to 26 consecutive parcel numbers. Six high bits give the group and the
low bits identify the parcels present. Count each group once, then emit nonempty groups
in ascending order. The GPU visits the set bits from low to high. Even if every support
spans the entire bank, a tile needs only 52 words. The small periodic layer keeps direct
indices because each support intersects at most 32 tiles. All offsets and the sentinel
share one upload with the indices. Packing saves 16.53 MiB per index buffer
against one word per possible parcel in every tile. Resolving the
circulation and a fourth rising head adds up to 462 supports,
29,568 bytes of GPU records and 241,920 bytes of mask capacity
over the 880-support version. At most 1,056 margin quadrature samples
per frame cover the entire line on the CPU. These changes share the
existing volume and passes. Only populated records and masks are uploaded.
The [first paired run](../../../.orchestrate/evidence/CLOUDS/sky-16/timing-11.md)
compares the deposit pass with and without packing at the earlier 440-support limit.

The portable compute path deposits into RGBA8 and builds another RGBA8
light volume, each 6.56 MiB. The broad wind-carried billows enter before the Sun integration,
so direct light reaching the ground and the light seen in a billow encounter the same bank.
Weight the light paths by local condensate to avoid bright seams against clear air.
The usual encoding exp(−0.15 τ) falls below half a code at optical depth 42.
Fine deep convection uses the reciprocal encoding below.
The diffuse solution still depends on thickness there. Keep the existing Sun
segments until an optical depth of 320 or the end of the trace.
Estimate how much diffuse light reaches a billow by Gauss–Radau quadrature in zenith
cosine with the zenith fixed. Economy and balanced use one ring of four samples at
1/3 and the zenith. Fine uses two rings at (4 ± √6)/10 with the second ring rotated
by 45°. This includes openings near the horizon under the storm. Cache both paths with
the local mass. Rain occupies the remaining fraction in a mixed cell. On a view ray
use the sky lookup on two rings about the zenith, each with six azimuths relative
to the Sun. Mirrored samples share a lookup. The two Gauss nodes in
zenith cosine μ give both the mean radiance and the irradiance on a
horizontal plane divided by π. Use the first for thin ice and rain.
Weight each ring by 2μ for the diffuse boundary condition on cloud.
This gives a bright horizon its projected area and costs no further
texture samples. Interpolate the atmosphere's Sun irradiance between
three heights.

For the primary lobe use a 0.955 share at *g* = 0.9 and 0.045 at −0.2.
This gives a mean cosine of 0.8505, near a [shortwave cloud-droplet
approximation](https://gmd.copernicus.org/preprints/3/99/2010/gmdd-3-99-2010.pdf#page=30).
Use a [two-stream solution](https://ntrs.nasa.gov/api/citations/19840021208/downloads/19840021208.pdf#page=3)
with [delta scaling](https://proteus-framework.org/SOCRATES/Explanations/two_stream.html)
and unit single-scattering albedo. For optical depths *d* towards the Sun
and *b* away from it, set *s* = *d* + *b* and B(*d*) = exp(−(1 − *g*²)*d*).
The primary lobe receives exp(−*d*). Give B(*d*) − exp(−*d*) to a
broader lobe with mean cosine *g*², the first moment after two deflections.
Evaluate both lobes once per ray for each phase.

For incidence cosine *m*, let *k* = ¾(1 − *g*)*m* and β = ½ − ¾*m*.
The diffuse fluxes U and D in units of incident power obey U − D = B(*d*) − T.
With no incoming diffuse light at either face, the conservative solution gives

- T = (1 − β (1 − B(*s*))) / (1 + *k s*),
- U = T *k b* + β (B(*d*) − B(*s*)),
- D = U + T − B(*d*).

Approximate the outgoing source by its linear angular expansion in the
brighter hemisphere at mean cosine ⅔. This gives
*m* (U + D + *g* |U − D|) / (2π) per unit solar irradiance.
The source is a scalar so all views can use the same filtered value.
For a plane layer use the Sun elevation sine *h* for *m*. For a heap
estimate the illuminated normal halfway between the Sun and the zenith.
At transport depth (1 − *g*)*d* blend back towards the level layer and
reduce *b*, both with exponential distance. This estimates side escape.
A gap above the sample also allows light to escape before reaching it.
If the vertical depth *u* is less than *h d*, multiply by
(⅔ + (1 − *g*)*u*) / (⅔ + (1 − *g*)*h d*), a linear diffusion profile
extrapolated by ⅔ of a transport mean free path. These last two estimates
approximate three-dimensional transport. They leave the level layer
unchanged.

The Metal slab test integrates transmitted and reflected flux from the
production source over both hemispheres. Compare with 16,384 deterministic
photon histories per case. Test water and ice at three Sun angles and four
depths, recording partition error and the residual in the energy sum.
This checks the closure before volume sampling, local variation and
exposure. It cannot certify the shape or lighting of an individual storm.

On Fine, solve also for light crossing a finite storm from the side.
Use the [diffusion approximation for cloud interiors](https://esdpubs.nasa.gov/sgpubs/content/Multiple_Scattering_in_Clouds_Insights_from_Three-Dimensional_Diffusion_P1_Theory).
Keep direct light, forward lobes, diffuse sky, ground return and the
shadow at the ground separate. For diffuse sunlight use the angular
integral Φ and flux **F**. Write **s** for the direction to the Sun,
σ for the local cloud extinction and κ = σ(1 − *g*). With B above,
the two moment equations in each cell are

- ∇ · **F** = κ (1 + *g*) B,
- **F** = −∇Φ / (3κ) − *g* B **s**.

Integrate across each half cell of length Δ/2 along the face normal.
Use resistance *r* = √(¼ + (1.5 κ Δ)²) to limit transfer across
thin cells. From cell *i* to *j*, take the difference Φᵢ − Φⱼ,
subtract (**s** · **n**) (*rᵢ gᵢ Bᵢ* + *rⱼ gⱼ Bⱼ*) and divide by
*rᵢ* + *rⱼ*. Both sides exchange equal and opposite fluxes. At a
cloud boundary use *rⱼ* = 2 and zero incoming light. Clear gaps stop
this approximation, which can miss illumination from detached clouds.

Start from the slab fluxes using the bisector normal and the reduced
distance *b* above. Initialise Φ to 2*m*(U + D) times the vertical
escape factor. Use three red and black Gauss–Seidel sweeps with
relaxation 1.5. Each dispatch updates one colour from its six face
neighbours. In one final read estimate Φ from the flux balance and
recover **F** from opposite face differences. This is a fixed budget.
Long paths still depend on the initial slab estimate.

Limit |**F**| to Φ. The diffuse phase has mean cosine *g′* = *g* / (1 + *g*).
Separate a forward flux *f* = max(0, −**s** · **F**) √B. Put *f g′* / *g*²
units of the angular integral into the lobe with mean cosine *g*². Give
the remaining integral and the remaining first moment to a linear
distribution, limiting its slope for non-negative radiance. Evaluate it
towards the common eye of the view and reflection cube. Write one
mass-weighted source into the existing volume. The Metal transport
test checks the flux at free and interior faces with unequal cell sizes
and integrates the directional source over both hemispheres.

Reserve eight bytes per storm cell (13.125 MiB) at preparation to
support quality changes. One word keeps the other lighting channels
and the ice fraction. The other holds κ and *g* B as bytes and Φ
with 12 fractional bits. Rebuild the entire initial field on each solve.
The six half-grid dispatches and final evaluation visit four full grids
in total, with six neighbouring word reads per active cell per visit.
Skip them below Fine, in an empty bank, at night and when the buffer
exceeds the device limits. Those paths and periodic layers use the
slab directly. Sources without a storm reserve no diffusion storage.

The volume and the view use the same smooth liquid extinction curve. A perturbation
by broad billows opens pockets before computing light. Warp the small-scale texture
on all three axes and reduce the variation inside dense cores. These choices cost
no additional texture lookups and preserve clear air. Compare the [Chrome
views](../../../.orchestrate/evidence/CLOUDS/sky-16/relief-20a.png) at the same
weather times before and after this change in density, before narrowing the primary
lobe. A bright strip in backlight and rounded tops still need attention.

For a rising parcel, transport an unresolved fold with the mean of
the parcel displacement and that of the surrounding air. Reflect
the resulting coordinate in the plane normal to (1,1,1) before
sampling the 8.4 km periodic field. This separates these folds from
the ones on the view ray without changing lengths. Set the filter
footprint to a third of the cell diagonal. Convert the combined
octaves into an approximate uniform rank *u* with a smoothstep
from 0.10 to 0.82. This fit to the noise distribution is approximate
and filtering narrows that distribution.

Let *p* = 1 − |**v**|² inside the parcel in its own coordinates.
Model variable dilution by blending the probabilities of all three,
at least two, or at least one of three independent volumes being
wet. Each volume has probability *p*. Their respective probabilities
are *p*³, 3*p*² − 2*p*³ and 1 − (1 − *p*)³. Use weights (1 − *u*)²,
2*u*(1 − *u*) and *u*². Each has uniform mean ⅓, so the mixture
returns *p* on average under uniform ranks. For any rank it increases
from zero at the boundary to one at the centre, with no change to the
peak or the fade at the base. This bounds the variation in a dying
parcel by the remaining supply. Overlap, spatial filtering and the
nonlinear extinction curve still change the integrated optical depth.

The GPU evaluates the polynomial with the existing texture read on
each occupied support. Take the strongest local contribution once,
before light transport. This removes a second perturbation and a
texture read per occupied voxel from isolated storms. Continuous decks
retain their wind-driven variation between the extinction thresholds.
The point query reports the smooth profile before unresolved mixing.

For deep convection on Fine, start the cached beam at 245 m. The
first 55 m were already local. Remove the first 190 m step from the
cached beam alone. Keep it in the diffuse solution. Store 1 / (1 + τ)
in the same mass-weighted channel. This keeps unit slope at zero
and retains differences deep in the shadow of a shower. Undo the
reciprocal after filtering and removing the mass weight. Integrate the
245 m once at view resolution. At the start use the local extinction.
At ⅔ of the distance sample the deposited water, rain and ice again.
Recompute the wind displacement and the two scales of liquid erosion
there for a detailed liquid sample. The weights ¼ and ¾ integrate
constant, linear and quadratic extinction exactly. This costs a bank
lookup and, where the path enters the mixed layer, a shallow lookup.
The two billow samples replace the previous pair for liquid. Rain
alone, the reflection cube and resolved drops use the deposited
neighbour without that extra detail. No pass, upload or stored volume
is added. Both deposits use the same encoding throughout the storm.

For other sources and lower settings, fill the 55 m before the first
cached solar step with local extinction. Adjust that step for the
difference between fine extinction towards the Sun and the mean of
the filtered and fine extinction here. Apply the same comparison up
and down for skylight and ground return at every setting.
For skylight and light returning from the ground, use the same
[conservative two-stream approximation](https://amt.copernicus.org/articles/13/3909/2020/amt-13-3909-2020.html)
with diffuse incident light. Start with a unit sky and a black ground.
For vertical optical depths *u* upwards and *d* downwards, set
R(τ) = 1 + 1.5 (1 − *g*) τ, X = R(*u*) and Y = R(*d*).
The constant net downward flux in units of incident irradiance
is 2 / (X + Y). The mean intensity is Y / (X + Y).
The first angular moment then gives a source in direction
cosine μ of (Y + 1.5 *g* μ) / (X + Y), clamped to [0, 1].
Positive μ looks towards the sky. The complementary fraction
sees the ground. With equal light at both boundaries this gives
unit radiance at every depth and angle.

Integrate each of the five or nine upper rays in seven segments.
Project its optical thickness onto the vertical. Average log R
with projected solid angle weights and exponentiate. This geometric
mean reproduces a uniform slab and gives an opening more influence
than averaging the column depths. Treat the one, two or four lower
paths the same way, tracing at most five segments each. These
angular and finite-range approximations matter in a broken layer.
Rain alone retains the attenuated sky estimate 1 / X.

A finite bank has one direction from the common centre of the view
and sky cube to each cell. Store the directional response there.
Periodic or extensive layers, including fog around the eye, store
the mean instead. Reconstruct the moment on each ray. Estimate the
shorter vertical depth by |μ|, one mean free path along the ray.
Dividing the smaller of the two complementary means by R(|μ|)
then estimates 1 / (X + Y). Neither path needs another light texture.
The Metal slab test also reverses each ray to test these estimates
against the escape fractions of the same photon histories.

In the view, multiply each share by R(τ_reference) / R(τ_resolved)
for the first interval along its path, then renormalize the pair.
A homogeneous layer has ratio one. The local adjustment lets a fine
opening affect light from above while preserving the total.
Rain shares the cached access and takes a directional blend of the
upper sky and ground radiance.

The weighted averages cost one logarithm per path and up to two
exponentials per lit cell. Lower probes can now continue to optical
depth 160 instead of 8 within the same five-step limit. Earlier
[paired Metal timings](../../../.orchestrate/evidence/CLOUDS/sky-16/optics-31.md)
include a run in which the full timed span still exceeded 33.3 ms.
Compare [the turn towards the shelf in Chrome](../../../.orchestrate/evidence/CLOUDS/sky-16/chrome-sunset-31h.mp4)
with [the descending Sun on Metal](../../../.orchestrate/evidence/CLOUDS/sky-16/metal-dusk-31i.mp4).
The two takes use different weather speeds and camera paths.

After separating rain, bound the largest positive perturbation possible in
the filtered liquid. For a liquid fraction at most 0.06 the detail ramp
is at most 3 × (0.05 / 0.33)². Even with maximum noise the perturbed
amount remains below the extinction threshold of 0.112. Assert this
inequality at shader compilation. Skip both billow reads and the liquid
lighting there unless ice can contribute. Keep the step length, the
interpolated light paths for rain and the thin tail of ice. Compare the
[open sea](../../../.orchestrate/evidence/CLOUDS/sky-16/rainlight-30.md)
and [valley](../../../.orchestrate/evidence/CLOUDS/sky-16/shaft-30d.md)
measurements with capture off. The trace saved time in rain. The dry
results overlap.

During the fall, mix smaller variations moving with the drops into the release pattern
and reduce contrast with distance fallen. Long bright gaps traced back to the same
opening at the top otherwise look like rays of sunlight.

The [light returning from below](https://dev.epicgames.com/documentation/en-us/unreal-engine/volumetric-cloud-component-in-unreal-engine)
uses the lower hemisphere of ATMOSPHERE's clear-sky chart. Estimate the
colour of its beam and sky contributions per channel using the direct
horizontal irradiance and the projected skylight. The latter is stored
as irradiance divided by π. Apply the softened shared Sun shadow at
the ground footprint only to the beam part. At the edge of the Sun map,
blend into the diffuse access estimate for that cell. With the Sun below
the horizon the beam contribution vanishes.

Estimate the sky transmission to the ground from the directional sky
response S above. One mean free path from the near boundary, take
*d* ≈ μ for an upward ray. Then S ≈ (1 + 1.5 μ) / (X + Y), so the
transmission 2 / (X + Y) is approximately 2 S / (1 + 1.5 μ).
For a downward ray exchange S and 1 − S and reverse μ. Fold both
estimates about one for a continuous transition at the horizon, giving
1 − |2 S − 1 − 1.5 μ| / (1 + 1.5 |μ|). Weight the returning ground
light by 1 − S for the trip back through the cloud. The Metal slab
test estimates both trips with independent flux and directional
integrals and checks the first ground return against the shader.

This estimate adds arithmetic per ray and lit step and one air
transmittance lookup per lit ray at the storm datum. It reuses the
existing light field. It assumes the
same layer on both paths and uses the atmosphere model's ground
reflectance. It omits further bounces between ground and cloud,
local surface colour and a reflected image of the terrain.

Build the Sun map before lighting the volumes. The RGBA8 lighting
cell carries diffuse solar radiance, beam, sky response and illumination
of the ground footprint. Weight diffuse sunlight and the ground term
by water, the beam and sky response by water plus exposed rain. Read the mass from the original deposit. Its last
channel carries exposed rain or the flow coordinate along a ridge.
The existing zenith trace supplies *u*. Up to eight more density probes
per sunlit cloud cell measure *b*. The ground return takes up to twenty
probes. One more sampled texture binding exposes mixed-layer density to
the view and the sky cube. This adds at most one filtered read per
occupied step in each volume and no new volume or pass.

#### Scattered sunlight at dusk

A level deck intercepts a fraction *h* of the normal solar irradiance,
where *h* is the positive part of the Sun's elevation sine. Factor
*h* out of the stored source. One code in the red channel then covers
*h / 510* units of radiance per unit normal irradiance. A convective
column can still receive light on its side and keeps the full 1/510
increment. For a deck at or below sunset the source is zero. Keep the
sky and ground terms independent so that twilight can still reach it.

Weight the source by water before filtering. Offset the rounding
threshold by a fixed fraction of one code at each cell. The three
strides follow successive inverse powers of the positive root of
*r⁴ = r + 1*, rounded to a 16-bit phase. A uniform bank no longer
crosses one rounding boundary all at once. The phase follows the
volume coordinates and never the display frame. The view and sky
cube decode the same linear scale. This costs a dot product and
scalar arithmetic at deposit, with no change to the volume size,
filtered sample count or history.

#### Rain in the open air

At an outdoor eye, query the committed airborne rain fraction. Assume a
uniform local rate within 8 m. A 16 m periodic box follows the observer.
Hash each sample's world position, integrate the committed surface wind
and four equal optical shares falling at 5.5, 6.5, 7.5 and 8.5 m/s. Their
mean is the 7 m/s used to carry the shaft. Wrap the difference between
travel and eye position in double precision. An eye turn, a change in
wind or a held view preserves the positions. Interpolate the latest
interval or predict with its last velocity for the display phase. Even
in a time lapse these streaks cross the view in world seconds. Acceleration
moves the weather envelope and changes the number visible.

Budget 4096, 8192 or 16384 representative samples at full concentration
depending on quality. Multiply this count by the rain fraction and fade
the last sample. At zero, skip the draw. Each gets the same share of the
volume times the extinction at full concentration (0.00067 per metre).
Project this area and spread it along the projected displacement during
a 1/80 s shutter and across a pixel filter. This approximates the
[exposure of moving rain](https://www1.cs.columbia.edu/CAVE/publications/pdfs/Garg_IJCV07.pdf#page=4).
Resolve the streaks between a 0.6–1.8 m fade in and a 6–8 m fade out. Subtract
the integral of that window from the continuous rain in the first view
segment. Other lighting paths retain continuous extinction.

One trace invocation writes sky irradiance divided by π and the attenuated
solar beam at the eye into 32 bytes. Use a forward lobe for sunlight. Approximate
the glints of refracted skylight by varying its share among the four drops in
each group. The shares average one and rotate through the four fall speeds
between groups. A drop retains its share as it falls.

A second draw in the composition pass tests each streak against opaque depth
and water. Accumulate radiance and transmission in the same scene units.
The background motion cannot track a falling drop. Ease out its history
weight over the first 1/16 of opacity while preserving the motion beneath.
The upload uses existing view words. The tick tracks 16 additional
bytes for the real-time wind integral. The extra CPU work per view is bounded
by one model query. There is no particle storage or readback.

This near-field approximation neglects changes in illumination across the box
and air haze over the first metres. A very close streak can saturate its
opacity and a sloping shaft can be sparse at its edge. Restrict it to open
air. The point concentration is dimensionless. This profile has no shelter
map, interval mass, surface wetting or rain rings. The separate authored
vertical rain profile owns its own exposure and streaks. Keep them mutually
exclusive until one interval source can supply both under
[C09](../../design/CONTRACTS.md#c09-environmental-fields-and-physical-exchange--e1-with-p3).

The solar disc is much brighter than the sky. A residual transmission of 0.001 can
leave a conspicuous pinpoint after tone mapping. Integrate to 1e−8 near the disc,
including neighbouring filter taps. Keep the actual transmission wherever the ray
leaves the cloud before this limit.
The two front scenes request [overcast adaptation](../ATMOSPHERE/DESIGN.md#adapting-to-an-overcast-sky)
from the renderer. The same sky overlay used by ambient lighting and reflections tells the
display how much of the upper hemisphere remains open.
A separate [height profile](#shadows-above-the-datum) writes the existing Sun optical-depth product. The sky-light cube
and the depth-limited player view read the same filtered field. Only the player view takes the
camera's aerial perspective and storage exposure. Both use the atmosphere's current irradiance.
The camera trace also records distance and the shares of extinction due to
shallow convection and upper ice. Accumulate opacity-weighted moments so filtering with
an empty ray preserves the correct depth and drift. The compositor uses hardware
two linear samples one ray apart for continuous sky. Adjacent rays alternate
between the quarter and three-quarter points of nearby intervals. Return
smoothly to the midpoint from 1.5 to 4.2 km. The paired filter cancels the
alternating pattern in the interior at fractional scales. Apply the same
weights to colour, transmittance and the motion inputs. This costs one
extra filtered read for each of the two targets on open sky. The sky cube
keeps midpoint sampling. A stopped neighbour switches the view to a
four-tap gather that excludes foreground stops. Over geometry use the nearest
trace and test its depth against the full-resolution surface. The three travel
vectors come from the last submitted origins of the mixed layer, upper wind and the line.
A front can sweep across slower-moving air. A single vector per pixel still
approximates vertical motion, shear and overlapping layers.

The three `cloud front quality` settings take 30%, 40% or 50% of each internal render dimension
and minimum occupied steps of 187, 113 or 67 m. The water scene stages this control
at launch from Low, Medium or High and above. An individual list of water settings
keeps the High default. The runtime governor can change cloud quality independently.
Reserve enough steps to reach the
end of the ray while retaining the fine spacing close to the eye. For length *L*,
budget *N* and growth *k*, the lower bound on step length at distance *d* from entry
is `kL / ((1 + k)^N − 1) + kd`. The geometric sum reaches *L* after *N* steps.
The view uses 252 steps and 0.009 growth. The sky cube uses 88 and 0.022.
Build a conservative bound from the active storm parcels on each update. Include
both ends of the slanting rain, each condensation floor and 1.25 cells of
filter margin. Outside it, skip bank texture reads. After both it and the
shallow layer have ended, return the accumulated light. Keep the original
sampling origin and spacing when the active bound moves, so an emerging
tower does not change the sampling phase of its neighbours. The extra bounds
cost 32 bytes per update. They help most when the bank is distant or sparse.

For a lifted field scan the existing columns once for the lowest
condensation level and highest top, across both layers when present.
Keep the entire lower path if any column can rain. Expand the two
heights by one cell of the actual filtered texture. Intersect ascending
rays with the curved height surfaces on a broad field. Keep a descending
curved ray intact because it can rise into the layer again.

A clear point gave too little information to lengthen a step. Thin
bases showed concentric arcs around the viewer. Keep the agreed stride
in both the view and the sky cube. In a clear prefix skip only whole
steps of the uniform part of that stride, before either distance rule
starts to increase it. End each segment where the next one starts.
An empty region inside the occupied bounds can now take more samples.
Time the trace separately at the ridge, under clouds and inside fog.
The scan reuses the bounding box, with one visit per column and no
extra texture or upload.

Estimate the filter footprint from the stride and the transverse width of a pixel.
Share the resulting mip levels across the density and directional lighting samples.
The texture warp scales with the wavelength of each octave. These filters limit
aliasing when the observer passes under finely broken cloud.

Ground return uses one, two or four lobes. The lower two settings share the broad shape across the shortest
lighting segment. All retain directional fine samples, lighting, shadows and rain. The shared compute path runs on the registry-selected Metal or portable recipe.
A promoted specialisation needs its own measured win. Measure fill, lighting, trace, compose,
memory and whole-frame tails, including a fast-moving front, camera cuts and closed sky. Aim for
8.33 ms total and investigate any row over 33.3 ms. No front allocations or passes on existing scenes.
Quality changes may adjust spatial and angular sampling independently of weather time.

The first-principles references are the [NWS cell life cycle](https://www.weather.gov/spotterguide/life),
[parcel simulation with procedural detail](https://diglib.eg.org/items/20f37d97-4db9-42a3-857a-99e5ea02de1e)
and [Guerrilla's volumetric cloud work](https://blog.playstation.com/?p=377555).
These guide the game approximation and inspection. No reference content ships.

Compare the [Chrome passage](../../../.orchestrate/evidence/CLOUDS/sky-16/chrome-clearing-32.mp4)
and [Metal clearing](../../../.orchestrate/evidence/CLOUDS/sky-16/metal-clearing-32.mp4).
Both accelerate the weather 34 times at 1280 × 720. The Metal take has
a hitch during clearing. [Matched capture-off runs](../../../.orchestrate/evidence/CLOUDS/sky-16/shade-32.md)
show a large change between the two controls. The incremental cost remains
uncertain. [Separate timer trials](../../../.orchestrate/evidence/CLOUDS/sky-16/timers-32.md)
on the preceding version show why pass timings and ordinary cadence
need independent measurements.

## Cloud and weather transition tests

**Could a player tell what weather is coming, see it reach
them and recognise what it leaves behind?** Watch each passage once without
labels. Name what changed, where it came from and what is likely to arrive
next. Then compare with the weather record. A beautiful frame with an
unconvincing approach or departure fails the scene.

The first set covers the [ten WMO cloud genera](https://cloudatlas.wmo.int/en/principles-of-cloud-classification-genera.html).
Use the [Cloud Atlas definitions](https://cloudatlas.wmo.int/en/clouds-definitions.html)
to judge shape, texture and opacity. Thin ice fibres, an ice veil and a
detached storm anvil need different histories even where their silhouettes
overlap. The genera label what an observer sees. The model takes wind,
water, temperature, stability and lift as inputs. Several layers can coexist.
A sequence can show different air masses arriving over the same place.

### How the first comparisons run

The [passage selector](../../CAPTURE.md#weather-passages) uses the water
scene's real shore, shadow and reflected views. The fixed camera and the
walking camera follow the same surveyed bed. The sky kit samples the
presentation camera and Sun together. Authoritative world lighting, where
present, keeps precedence. Every weather step follows the committed
world tick. Seeking through a period of steady wind includes the wind
integral from time zero. Seed and forcing determine the scene.

On the marine and lake trails even the highest horizon vertex is below
the freezing level in the supplied sounding. Use soil and exposed rock
on these spurs. Reserve the pair of negative red and green material
signs for them so both the mesh and the shader agree. Resolve bedding
and joints with the shore's three existing noise samples at the scale
of the outcrops. Filter the relief by pixel footprint. Shadows, the
reflection and the surveyed summits still use the same positions.
The high pass has its own terrain. This is a fixed ground cover for
the warm sites. The scene does not simulate snow deposition or melting.

For a local pocket of inflow the solver prepares just the central column
of the line, including its two flanks, without neighbouring cold heads.
Only a line starts with saturated lanes across its leading edge. Without
those lanes each stem can fill out by at most the inflow speed times
its own time above saturation. The extra support above the rain spans
at most the length of the surviving inflow stream. Both limits use half
the speed of the cold current. They change the cloud while preserving
the trajectory of the falling drops. The pocket omits the roll and
feeding layer and retains the moist fragments released by the rain.
The lake station looks through the saddle so that the base of the
shower and the spreading ice remain in view. The inversion height is
the single change in the comparison. For the
coastal line the control observes the same front from a station 2.25 km
alongshore. Both stations use the same local coastal survey. A shaft can
remain in view while the air around the camera is dry.

A stratified column can carry both a finite source of upper ice and an
elevated mixed layer. No gust front is required. Shear across the ice
puts the crystal heads half a wind difference ahead of the mean and
the oldest crystals behind them. Integrate the linear wind profile
during the fall. For fall fraction *f*, fall time *T* and wind
difference *s*, the release lies *sTf²/2* upwind in the moving frame.
At release the moist supply was closer to the heads by *sTf/2*. Both
the point query and shader evaluate that moving boundary. Removing the
shear preserves the mean wind, water supply and release history. A
finite patch arriving and leaving supplies the rise and fall in ice water
path at the observer. The 40 µm equivalent radius and 0.4 m/s settling
speed are bulk approximations. Fine structure remains a visual estimate.

A finite feed also carries a moisture anomaly with the crystal heads.
[Aircraft sampling](https://acp.copernicus.org/articles/14/2639/2014/)
finds pronounced horizontal moisture variations within and around
supersaturated air. Use a seeded, uniform anomaly of ±0.5 in the same
dimensionless units as the lifting modes at each release site. The wave
motion changes under the same moisture pattern. This amplitude is a model
choice. The four release strengths still fit a single filtered read.
One extra scalar per site costs 8 KiB per prepared source on the CPU.

Use projected ice area to estimate extinction. For a sphere under fixed
thermal and diffusion coefficients, neglecting curvature, the
[diffusion equation, A1](https://acp.copernicus.org/articles/22/8819/2022/)
gives mass loss proportional to radius times undersaturation. Since mass
scales with the cube of radius, area loss is linear in accumulated deficit.

Let `p` be the displacement at release from the centre of the moist supply,
in radii. Use `|p|²` as a proxy for the local deficit. Subtract it from
the release strength to get the initial available area. At age `u` the
crystal is at `p + k u (1 − u)`, with `k = sT / (2R)` for supply radius
`R`. Subtract the integral of the squared displacement from zero to age
`f`, clamping the remainder at zero. The CPU and GPU evaluate it once
as `f` times the sum of squared mean and variance. This makes the loss
sensitive to the direction of travel across the moist air without tracing
extra steps. With no shear it reduces to `f |p|²`. A full column still
peaks at one with a vertical envelope of `4 f (1 − f)`. The optical
integrals multiply by 1.5 to recover the specified path.

The sensor for direct sunlight still sees the full unscattered depth.
For views and reflections assume large ice crystals and a narrow
[diffraction peak](https://atmos.uw.edu/~sgw/PAPERS/1999_Bacon.pdf#page=2).
Carry half the energy along the incoming ray. For rough ice represent
the rest with a Henyey–Greenstein phase of mean cosine 0.5. Together they
give 0.75, within the [range measured in cirrus](https://acp.copernicus.org/articles/26/2465/2026/).

An upper layer can specify the fraction of extinction from smooth
hexagonal columns. This changes angular scattering at fixed water path.
The default is zero. The veil trial uses 30 percent, within the spread
retrieved for halo displays by [Forster and Mayer](https://acp.copernicus.org/articles/22/15179/2022/).
This choice tests a mixture. We do not infer crystal habit from temperature.
The paired rough case changes only that fraction. The ice and direct
sunlight sensors should agree to the last bit.

For a smooth column, reserve the rays that cross two side faces with
one intervening face. They turn by at least `2 asin(n/2) − π/3`. At
680, 550 and 440 nm the [refractive indices](https://atmos.uw.edu/ice_optical_constants/IOP_2008_ASCIItable.dat)
are 1.3073, 1.3110 and 1.3163. The near edge of the
[22° halo](https://cloudatlas.wmo.int/22-halo.html) runs from red at
21.63° to blue at 22.32°. No ray needs an image-space position for the Sun.

Assume random orientations and length four times the corner radius.
Integrate directions uniformly over the unit disk projected onto a side
face. For each direction use Snell refraction and Fresnel transmission
at both faces. Weight by the illuminated area whose rays reach that
second face without crossing an end cap. The six sides together account
for `4 / (4 + √3/2)` of the total surface area. This gives side-path
fractions (0.28859, 0.28668, 0.28391) of the non-diffracted energy and
mean scattering cosines (0.89778, 0.89545, 0.89206). All other paths keep
the rough phase. The transport test integrates independent rays through
the prism and checks power, mean cosine and peak direction in each band.

Let `x` be the cosine of the minimum turn minus the view–Sun cosine.
Equal intervals in `x` cover equal solid angles. Approximate the
side-path distribution by an exponential of scale `h`, the difference
between the limiting and mean cosines. Round the inner edge over
`[−s, s]` with a cubic smoothstep. Use
`exp(−max(x,−s)/h) smoothstep(−s,s,x) / (2π h Z)`, where
`Z = 3 (k cosh k − sinh k) / k³` and `k = s/h`. The tail past
backscatter is negligible. Mix this unit-power phase with the rough
one in proportion to the side-path share of the whole population.

For effective radius `3V/S = 40 µm` the width across corners is 74.92 µm.
Approximate the diffraction width in radians by
[3.2 λ/D for a transverse ray, equation 12](https://arxiv.org/pdf/1409.0161#page=11).
The smoothstep derivative has full width at half maximum `√2 s` and
variance `s²/5`. Combine the angular half-width parameter in quadrature
with `√5` times the projected solar disc's standard deviation (one quarter
of its diameter). Multiply by the sine of the minimum turn to obtain
`s` in cosine space. This omits aligned crystals, birefringence, other
arcs and the solar corona. Evaluate the fit once per ice-bearing view or
cube ray. One spare scalar in the existing uniform carries the fraction.
The relative optical depth of the anvil and scattered light in low clouds
remain independent of this upper layer.

For a viewer beneath the ice, integrate the attenuation on both legs
of a path through a locally uniform slab. With slant depths `v` and
`s` the mean beam factor in the integral is
`∫ exp(−v x − s (1 − x)) dx` for `0 ≤ x ≤ 1`. When the two
rays enter the same face use `s x` for the second leg. A short series
keeps the result continuous for equal depths. This replaces a single
midpoint shadow estimate with a fixed amount of arithmetic per
ice-bearing ray. No extra texture, path march or CPU upload is needed.

For a shallow deck, evaluate the lowest solar irradiance sample at
half the deck scale up to 550 m. Dawn twilight above a fog bank can
differ substantially from the light at the lake. The comparisons use
zero camera compensation. Each image retains the viewport's measured
illuminance and adapted EV separately from the CPU path estimate.

In the middle layer the temperature to dew point spread sets the lift
needed for condensation. Layer depth and buoyancy flux set the overturn
speed and renewal time. The same thermal supports and tiled volume as
the surface layer use the new base, horizontal period and steering wind.
The pass trail and mesh share one height function. Camera altitude
feeds the same atmosphere as the coast and lake.

Judge [cirrocumulus](https://cloudatlas.wmo.int/en/cirrocumulus-cc.html)
against [altocumulus](https://cloudatlas.wmo.int/en/altocumulus-ac.html)
above 30° elevation. Look for pale grains mostly narrower than 1° above
shaded groups with individual elements roughly 1–5° across. This is
a way to check the result. The source takes no angles from the camera.

In the cold layer compare the overturning speed `w = (B D)^(1/3)`
with the fall speed `v`, using buoyancy flux `B` and depth `D`.
As `w / (v + w)` increases, narrow the moist part of each lift cycle
toward that of a release in rising air. Keep the four ages, maximum
water path and shear lag. Spread the 32 × 32 releases over the supply
diameter up to 131,072 m. Use the same spacing for the CPU, optical
probes and image. The view and reflection use the overturning fraction
to resolve short billows. The original short tile repeated along both
axes every 12.8 layer depths. Take an oblique section of the same volume
normal to (1, √2, √3), with the fall along this normal. This preserves
the scale, avoids a repeating lattice within the sheet and needs no
extra texture reads. Bend it with the existing fall streaks.

Keep the elevated thermal spacing close to 2.1 depths even when
the period reaches its minimum of 12,288 m. Fit 11 to 29 sites across
a side. With three heads per site, moving from 11 to 29 adds up to
138,240 bytes of GPU records and 276,480 bytes of index capacity at
32 indices per support. This leaves the volume size and pass count
unchanged. For a thin elevated layer by itself, base the optical step
on the condensation interval, down to 15% of the deep step. A deep
line in the same source keeps the original step, even between cells.

### A warm front

For the coastal overrun the leading line advances with the cold wedge.
Its slope times the relative normal speed gives sustained ascent. At a
point ahead of the line add the height of the wedge to the warm air's
condensation height. This experiment uses [a 1 in 100 slope](https://www.weather.gov/media/zhu/ZHU_Training_Page/Met_Tutorials/AF-Trainee.pdf#page=96).
The incoming air moves at 29 m/s across a boundary advancing at 20 m/s,
giving 0.09 m/s of lift. Start the centre of the upper supply one
hour upwind at the mean velocity of the ice layer. The coast already
has thin ice overhead as the sequence opens. Below
the ceiling, the depth of the saturated layer, the ascent and the
advected moisture anomaly set the liquid content and the excess available
for precipitation. Air moving along or behind the front supplies no lift.

The [evaporation of falling drops](https://doi.org/10.1029/2020JE006653)
depends on the air below cloud. Here the squared radius of a representative
drop falls linearly with distance times relative humidity deficit. The
remaining volume scales with the three-halves power of that area. The
290 m dry limit and bulk condensation and coalescence curves are model
assumptions. This is a prescribed, locally steady column. It does not
track size distributions, a melting level, depleted humidity, wind changes
during the fall or surface accumulation. The control alters only humidity
below cloud. The upper releases and each column above base must match.

A 96 × 96 grid covers the observation site. The CPU prepares four
32-bit values per column at presentation time from the committed state.
A point query samples the four surrounding vertical profiles. The
renderer uploads 144 KiB and expands those profiles through 40 levels
in the existing deposition pass. The filtered lighting field, Sun map,
sky light and main view all read from it. Keep the 1 km spacing around
the observer. The outer columns cover a much larger region.
A column without a deep source keeps a small clear binding. A frame
without a mixed layer omits the shallow workgroups.

### Low cloud and heat

One column profile can also describe the top and base of the damp
boundary layer. The surface heat budget belongs to the weather recipe.
The controlled lamp stays fixed even during a warming run. The solar
replay places the Sun on the equinox orbit at the same time of day as
the heating. Withhold the heat flux for the control and let the Sun rise
on both. This prescribed experiment has no feedback from cloud shade to
ground temperature.

In the valley [surface warming lifts fog into stratus](https://www.weather.gov/media/zhu/ZHU_Training_Page/Met_Tutorials/Meteorological_Techniques.pdf#page=20).
The integrated sensible heat since sunrise warms the mixed air below
the inversion. Its depth and volumetric heat capacity set the temperature
rise. The condensation level starts below ground and lifts through the
trail. The last fragments disappear where that level reaches the top
of the mixed layer. This column replaces the deep line, with no second
mist volume. The ordinary ground profile remains available separately.

At the coast use the wind integral and a smoothed shore to estimate the
fraction of a parcel's steady journey over land. The mean flux warms that
column. Convection and shear organise the [rolls along the flow](https://journals.ametsoc.org/view/journals/atsc/69/1/jas-d-11-070.1.xml).
Treat the long rolls and short cells as two populations in the same air.
A stronger wind difference favours the rolls. Stronger heating shifts
the balance towards individual thermals. The
[observed range of spacings and transition to cellular convection](https://agupubs.onlinelibrary.wiley.com/doi/full/10.1029/2003GL018530)
guide this approximation. This is a reduced model with prescribed heat
and shear. It does not solve the coupled air and surface energy budget.

Each site has a seeded position and a renewal phase. Advect its centre
with the committed wind integral. A turn changes the direction of the
long axis about that centre. For a squared elliptical radius *q* below
one, the negative horizontal Laplacian of *(1 − q)⁴* gives lift in the
middle and compensating subsidence on the sides. Normalise the central
lift to one. The integral is zero because the gradient vanishes at the
edge. Heating and the cap can then limit that displacement locally.

Use the convective velocity scale *w* from the layer depth *D* and the
mean sensible heat flux seen along the journey. One turnover takes
*D/w* seconds. The long cells renew in five turnovers and the short ones
in one and a half. Their radii across the flow are 2.7 and 1.6 depths.
Their aspect ratios are 4.5 and 1. These scales, the smooth limit of
0.59 depths on displacement and the shore mixing distance are assumptions.
At zero heat the overcast reference has no thermal variation.

Deposit the two contributions in the column storage before condensation.
Visit the resolved columns under each footprint once per generation.
Only the resulting profile travels to the GPU. Use the sounding and the
limits on moisture and lift to fix the sampled height range at setup.
This puts more of the existing 40 rows through thin rolls. Extensive
decks retain their physical profile through coarse lighting. Smaller
billows still modulate the visible surface.

The deposit uses the same column count. The local spacing shrinks with
the layer. At a 44 m inversion the high-quality near step is about 3 m in
place of 67 m. Scale the lighting probes, erosion lengths and reflected
view steps with it. These shallow frames can spend much longer inside
cloud. Measure them separately.

### The marine horizon

The marine layer and the warm front can reach beyond the local site.
Keep the central half of each axis at the original spacing.
Beyond it use *d/(1 − k d)* for excess distance *d* on the uniform
grid. This joins with unit slope. Choose *k* so the penultimate sample
reaches 300 km, the longest ray. Use the last pitch for a clear apron
ending at 340 km. A wider apron can let sunset through a solid overcast.
Invert the same map for point queries and filtered reads. Move material by
distance and filter out rolls and eddies as the local spacing grows to
four times its original value. The two local fields, valley fog and ridge wave, keep their
linear spacing.

On broad fields add the surface drop *s²/(2R)* to the altitude of
samples along the view and Sun rays. Here *s* measures horizontal
distance and *R* is the atmosphere's planet radius. Limit travel to
300 km. Intersect the ray with both height boundaries using this
same quadratic within the horizontal extent.
A level ray 4 m above the datum enters a deck starting at 245 m
after about 55 km. A flat box test would discard that ray.

For a descending ray the height can reach a minimum and then
increase. Keep both crossings if the far part lies within range.
When it lies beyond a side or the travel limit, stop at the first
exit to retain the spacing through nearby cloud. Use the same
geometry to bound the occupied part of the layer. The extra square
roots go outside the integration loop. A level ray that reaches
the deck now pays for cloud samples. The step budgets stay fixed
and a long slant path can still miss a thin layer. For a distant
bank use the
[measured air source](../ATMOSPHERE/DESIGN.md#environment-identity-and-products)
under the deck. Mixing in the complete clear sky beyond the last
slice leaves a bright stripe even after sunset.

### Narrow gaps and bright point sources

The front integrates one ray per trace texel. At a tree or ridge
silhouette all four rays around a visible sky pixel could stop on
foreground geometry. The missing result let through the entire clear
sky. Each trace texel now owns the full-resolution pixel centres
nearest to it. If the centre is blocked, look for a piece of open sky
in that block. Aim through the mean of the exposed pixel centres
when lifting the depth stop. At half resolution take all four depths.
At 40% and 30% stop at the centre if it is clear. Otherwise visit a
rectangle of at most 3 × 3 or 4 × 4 pixels respectively.

Keep the smooth two-tap filter across open sky. At a silhouette take
the owning ray instead of borrowing another opening. Two adjacent
openings across a waterline can see different sides of the horizon.
This costs two unfiltered reads there and removes the search among
four neighbours. Geometry still uses the full-resolution depth test
against the representative cloud distance. A single representative
distance can miss foreground mist in a mixed block. This path does
not supply four independent integration stops.

A night probe changes only a grid of bright stars behind the same
trees and bank. A residual transmission of 0.001 can leave them
visible through dense cloud. Integrate the visible ray to 0.000001,
retaining 0.00000001 near the solar disc. The coarser lighting cube
sees no stars and keeps its earlier limit. Dense views can take
more steps within the same ceiling of 252. No new pass or texture.

### A held skyline

With spatial air and portable TAAU at display resolution, a stationary
view repeats the raster footprint every 32 submitted frames. At a sky
edge the renderer keeps one bit per depth test in the existing history.
The bits estimate the visible fraction of the foreground even when
the cloud, Sun or stars move through that pixel. When a silhouette
first enters a pixel, the previous depth tag supplies one test for a
footprint that was all sky or all surface. Reconstruct both colours
from this frame. Only the visible fraction has a history.

The motion of the frontmost surfaces limits that history to half a
pixel of travel. When motion leaves fewer than eight tests, blend
their fraction with spatial coverage from up to three frames within
that same limit. The short mask leaves room for those estimates in
the existing record. A fully reactive foreground starts again.

Use the central 3 × 3 with a positive cubic filter. When a thin
silhouette briefly leaves that footprint, a 5 × 5 neighbourhood can
supply the missing colour while both outcomes remain in the history.
If either side is missing, use the regular resolve. The mask and count
fit in four half floats. A distinct negative tag excludes those bits
from both surface and depth-pair reconstruction. A cut, a changed
projection or a change of extent rules out a held view.

Prepare the full-scale variant alongside the general volume pipeline.
Both use the same pass, inputs and history. Select the variant from the
actual submitted extent. That lets the compiler remove resampling
branches from the most expensive grid without preparing resources
during play. Reduced grids, reference accumulation and the MetalFX
recipe keep their existing paths.

### Ridge and standing wave

The high pass and weather share the position, relief and half width of
the main ridge. The atmosphere sees the smooth barrier. The terrain adds
the pinnacles and smaller spurs. Stable air crosses the ridge at speed
*U* normal to the crest. Its buoyancy frequency *N* follows the difference
between dry adiabatic and environmental lapse rates. Use the
[stationary gravity wave relation](https://www.weather.gov.hk/en/aviat/articles/files/r290.pdf#page=2)
*k² + m² = N²/U²*, retaining one vertical mode *m = π/(2H)* with maximum
displacement at the moist level *H*. A non-positive *k²* gives no lee
wave. So does flow along the ridge.

Use a bell profile with half width *a* for the low cap. The upper response
is weighted by *ka exp(1−ka)*. Reduce displacement when the flow is too
weak to cross the barrier and damp the response downstream. The single
mode, damping, partial blocking and parabolic moisture profiles are model
choices. This is a reduced model of [standing waves](https://weather.metoffice.gov.uk/learn-about/weather/types-of-weather/wind/lee-waves).
It does not resolve rotors or compute trapping from an evolving vertical
sounding. Changes in wind are instantaneous in the wave solution.

For a moist band at height *h* above the foot, let *A* be the signed
displacement at *H*. Lift the centre by *A sin(mh)*. Stretch its depth
by the derivative of the height map, *1 + mA cos(mh)*. An optional
second moisture maximum above *H* and below the next node *2H* is
displaced and compressed by the same wave. Its own dew point depression
sets how much lift it needs. Compute the profiles separately before
taking their union. An unsaturated interval stays clear.

The [through-flow](https://www.metoffice.gov.uk/blog/2026/deep-dive-from-mountain-waves-to-mammatus)
carries moisture variations and the trailing edge of the supply across
both levels. The lens can stand still while the air moves through it.
Mixing in the view follows the product of the modal strain scale *mR*
and the ratio of buoyancy speed *NR* to crossing speed, clamped to
one. *R* is the reduced relief. Zero crossing speed gives zero mixing.
This is a measure of disturbance for detail below the grid scale.

A ridge deck carries no rain. In that case the fourth channel of the
phase volume holds a height relative to the strongest profile's centre,
weighted by liquid. Each band has its own range. One filtered read at
an occupied liquid sample lets the fine structure move with the air
along that curved surface in both the view and the reflection. The
coarse lighting pass follows the column directly.

One 96 × 96 grid of four floats per layer gives 288 KiB for the cap
and one lens or 432 KiB with two elevated bands. Both use 64 vertical
samples in the existing volume. The extra layer costs another profile
evaluation per column on the CPU and per voxel at deposit. It adds no
lighting field, pass or ray steps.

### Shadows above the datum

The coast, high pass and lake climb exposed a horizontal seam where
receivers rose above the old shadow plane. A mountain inside a rain
deck got full sunlight while its foot was dark. The front supplies
[ATMOSPHERE](../ATMOSPHERE/DESIGN.md#environment-identity-and-products)
with a sunlight field. Both forms use the same RGBA16F texture and
one filtered lookup. Neither changes the committed weather.

**A height profile.** Use four cumulative depths along one true Sun ray
for a storm without surrounding thermals, an ice veil alone or a lifted
sheet under separate ice. Trace downward
through the same cloud grids as the view. Count the part of a step
above each height. Stop early only after the deepest path reaches
optical depth 12. Ice from the independent upper supply adds its
depth once, in proportion to the remaining layer thickness. This
approximates the vertical distribution within one ice column.

A Metal receiver test draws through the scenery bindings and reads
the submitted linear light factor at the near and far landmarks.
Compare with a 15 m midpoint integral of the CPU weather, both under
the travelling veil and on the pass under two independently moving layers.
Also check the ridge, marine rolls, sunset through a long bank, a
shallow thermal 38 km offshore and the last stem in a passing storm.
The volume deposit, detail and filtering still limit agreement with the
continuous parcel shapes. Sharp edges need separate motion checks.

Keep the reference plane at the weather datum. Centre the usual 32 km
window at the eye projected along the Sun line. For broad fields
cover the 32 km air volume on both sides, a border, and the distance
to project the highest deck sample to the datum. Centre that window
halfway along the projection. Snap by whole texels. At a low Sun
the same number of texels then covers a much wider area. For a dipping
ray start on the rising branch at its sunward crossing of the datum.
This approximates the slant shadow on high receivers. It keeps shade
through sunset until the planet already intercepts the direct light.
Fix the sample heights from the source bounds and characteristic
depths, independently of camera motion and the passing cloud shapes.
Place samples close together in the lower kilometres of a deep storm.
Light above the top is unobstructed. A thin gap between the sample
heights can still disappear. At each of up to 40 steps count four
depths. The base channel supplies the ground return.

**A deck without independent upper ice or a mixed layer.** A height
interpolation can shade a summit with its own lower cap. At sunset a
single altitude interval can stretch for kilometres along a roll.
Project the bank onto a section perpendicular to the Sun instead.
Use a 32 km window around the eye, or 72 km for an extensive deck.
Measure *r* horizontally towards the Sun from the window centre.
For the local height *h* above the datum take *y = h − b r²* where
*b* is zero locally and 1/(2R) on extensive decks. With *s* and *c*
the signed sine and cosine of Sun elevation, *c y − s r* is constant
along each ray. The distance coordinate is *t = c r + s y*. This
projection works even when a ray misses the datum. The observer's
tangent approximates the local tangent across the window. The
centre samples four times as densely along either transverse axis.

Trace from the sunward edge, limiting the integral to optical depth 12.
Keep depth and its first two unnormalised moments in *t*. Integrate
over each occupied step including its actual width after truncation.
Filter the integrals before taking their ratios. For a local deck
such as valley fog, match a uniform interval to the mean and variance.

On a curved path through an extensive deck, an intervening summit
can receive full sunlight in that estimate even with a thin bank
between it and the Sun. Keep a measure of asymmetry in the fourth
channel. Accumulate around the first occupied step to avoid losing
a distant narrow bank to cancellation. Each step of width *w* and
centre *z* contributes its depth times *z(z² + w²/4)* to the third
moment. Divide the central third moment by the variance to get a
signed distance *K*. Filter *K* weighted by optical depth. This
ratio fits in half precision over the full range of the path.

Approximate the distribution by two uniform intervals of equal
width. For variance *v*, give each interval a fraction
*f = v / (4(v + K²))* of that variance. This choice makes them two
touching halves when *K* is zero and narrows them as the asymmetry
grows. The remaining variance is *u = (1 − f)v*. Place their centres
at the mean plus *d ± g*, where *d = K / (2(1 − f))* and
*g = √(u + d²)*. Put fraction *(1 − d/g)/2* in the sunward interval.
These weights recover the first three moments within a texel.
Clip both intervals at the receiver and apply the same estimate
to ground return. A pair of symmetric banks can still merge and
sharp edges can spread across adjacent rays. In the deck deposit, limit
turbulence to the distance from the nearest clear or saturated
threshold. This keeps both limits set by the weather.

Allow 40 taps at Low and 64 at Medium. The higher settings take
64 locally and 96 across extensive decks, with spacing increasing
along the curved path as the weather grid becomes coarser. There is
no second texture or pass. The extra cost is in these taps and the
projection and interval arithmetic at the receivers. A bound on both
intervals avoids solving for their centres away from the deck.

**Mixed layer and passing storms.** Use the same section for the
mixed layer and any finite storm crossing it. The inputs decide the
projection before the first active thermal. Focus its vertical sampling
at one tenth of the column height. Project the border with the signed
Sun direction so a tall column cannot make the coverage fade at the
eye. Trace over the union of the two occupied ranges including the
part behind the section. Skip any gap in that union. Keep the depth
of independent high ice in the fourth channel, counting the fraction
above the receiver separately. This avoids stretching the lower
profile through the clear air above the thermals. Clumps inside
the lower profile still share the single interval approximation.

The mixed-layer source already resolves the large thermal heads.
Keep the local gust on each deep parcel and the fine billows in the
view. A second broad deformation of the combined bank could erase
a shallow shadow or a dissolving stem. Store the coefficients of
the strongest thermal's parabola in the three unused channels of
the density texture. In each axis, linear interpolation of
*a − b x²* at fraction *f* loses *b f (1−f)* for a unit voxel.
Sum the estimated losses as *c*. Across clipped supports, the
interpolated curvatures can fill clear air at the margin. For a
filtered amount *a₀* let *s* be *a₀ / (2c)* clamped to [0,1].
Add back *cs(2−s)*, or zero when *c* is zero. This returns the
full correction inside a well resolved head. Near a boundary
the correction is *a₀ − a₀²/(4c)*, bounded by the resolved mass
with a continuous first derivative at the join. Small heads can
still occupy only part of one voxel.

The nominal count is 40, 64 or 96 from Low through High and above.
A long path can take up to twice as many steps to approach one
per horizontal voxel. Without a deep bank the shadow march
needs at most two samples per voxel along the faster of the
vertical and horizontal crossings. Direct, sky and reflected
lighting rays stop once they leave that layer. The separately
advected ice keeps its own integral. An opaque path stops early.
The receiver still reads the same texture once. Compare the
time saved in the shadow pass with the cost of the extra lighting
voxels in thin layers on the same device, with capture off.

At sunset a long ray through a gap under a cloud can meet the same
deck again beyond the tangent. The cloud lighting cache follows the
curved path for extensive decks. Use the tangent as the lowest possible
slope for sunlight still reaching that point. Limit vertical travel
to 8% of the field height per step so a large distant step does not
jump the full bank. Allow 40 taps instead of 13 for these paths,
stopping at depth 42, the field top or the 300 km limit. Local
fields keep their 13 taps. No extra light volume is needed.
The view and sky use the [visible part of the solar disc](../ATMOSPHERE/DESIGN.md#environment-identity-and-products)
at their three lighting heights and at the separate ice sample.
The air lookup stays at one per height. A partially exposed disc
adds a circular segment calculation. The shadow march still
represents a single direction within the disc.

### Measuring the passage

The [runner](../../CAPTURE.md#weather-comparison-runner) takes its schedule
from the selectors. Each submitted frame has a tick and a submission
number. The independent CPU survey repeats every simulation step, with
no device or pixel readback, and records the air at the selected ticks.
Four stations follow each event. One walks with the camera. The others
are a near landmark, a shoulder and a far landmark on the actual terrain.
On the coast the last two are at 536 and 783 m. The two sides of a
projected shadow can have different arrival times.

The vertical probe records separate connected ranges of liquid, ice and
precipitation, together with the local and peak concentrations. In a storm
the ice range includes both the frozen part of the updraft and the anvil.
The survey reports counts of convective, spreading and raining supports
separately. A first ice reading can precede the first spreading support.
The vertical probe's 30 m
sample spacing shrinks with a shallow deck. The two light paths integrate
coarse extinction to the eye and to the Sun by midpoint quadrature.
The Sun ray stops at 90 km, or 300 km for extensive fields. In those
fields follow the spherical horizon separately at each station. Elsewhere
stop at the local tangent. Optical depths saturate at 40. The reported
fraction of direct sunlight above the horizon only includes cloud and
suspended rain.
Thin ice uses the release field and its vertical optical depth. Outflow
ice uses its own concentration curve. The lighting grid and reference
share their coefficients. The reference omits terrain blocking, clear
air, multiple scattering, erosion and display adaptation. Pixel and
observer comparisons still need the renderer.

The two light references keep the same coast as the squall. Replay at
fixed and moving Sun. Include both dawn replays of the lake, with and
without heating. The fixed 60× recording and the 1× walk have different
water histories. Compare weather at the same age and water across the
two targets on the same route.

The coastal deck and both lighting references share a 150-minute
equinox sunset. The sky kit takes a fixed [equatorial catalogue](../../../crates/thrum-render/src/atmosphere/harvard-1908.provenance.json)
and a rotation for the current atmospheric view. Use the actual light
direction as zero right ascension. The noon bearing and elevation give
a fixed pole normal to the solar orbit. A cross product gives the other
equatorial axis. Turning the camera or seeking does not move that pole.
The stellar directions and illuminances occupy 6,632 × 16 bytes before
renderer preparation. The scene decodes them at compile time. The
existing star pass places the points behind clouds and solid objects.
Keep their response to twilight and obscuration in the lighting,
atmosphere and exposure paths. There is no lunar source in this test.

The Metal comparison keeps the real coastal terrain, trees, sky and
camera for the four starlight readings. `Passage::skyline` leaves out
the water draw below the horizon. Check the reflected sky separately
with water drawing. The launch comparison still uses the full scene.
All of these use one device. Each reading starts a fresh scene after
readback of the previous one.

The [capture-off comparison](../../CAPTURE.md#weather-in-play) runs at
play speed. On Metal the elapsed clock requests up to 120 views each
second. Separate a missed clock slot from a call that found no free
drawable. Chrome keeps the actual callback timestamps. Compare successful
submissions, wall time and gaps on each target, including the first
and last interval. Match each submission to its completed frame by
serial. The second pass requests GPU timings on the same scenes. The
ordinary run does no timestamp resolve. Neither run reads the image.
The observer keeps bounded samples and formats them after the interval.

Hold the outer extent fixed. Record actual draw extent, reconstruction,
water settings where present, front quality, trace size and uploads.
For memory count the frame graph's nominal texture bytes per slot
and the cloud provider's resource list separately. They do not measure
resident memory and can include shared storage. Off controls retain the
same observer, Sun, water, terrain and atmosphere. Removing the provider
also removes its shadow path, overlay, adaptation and local precipitation.
A change between arms measures this whole contribution. Inspect both
controls for drift before attributing a difference. The high pass has
no water, so it also separates a layered sky from the coastal surface.

### Three places to return to

Use Thrum-owned proving scenes. Keep the same horizon, lens and landmarks
across runs so a change of scale or lighting is easy to spot.

- **Coast.** A long view over open sea from a headland with a near rock, a
  distant promontory and a walk down to the water. Read the height of the
  cloud base, the advancing rain edge, the Sun path and the reflection together.
- **Valley.** A low trail with trees, a lake and two ridges at different
  distances. Look across the water, cross the moving shadow and turn to
  look back. Mist can hide the lower ridge while clear air remains above.
- **High pass.** Look along a ridge with a distinct summit. Follow a trail
  from below the cloud base through its edge to a view over the top. Also
  hold a fixed camera to distinguish growth from travel.

### Eight passages

Durations below are starting weather windows for the fixtures. Arrange the
initial positions and forcing to include the event. Record the observed
arrival time. Never schedule a cloud's appearance from the camera track.

| Scene and window | Weather and view | What must be visible | Change one input and replay |
|---|---|---|---|
| 1. Afternoon tower · valley · 50 min | Feed a local updraft with humid air under a weak cap. Use a crosswind at the cap to separate the ice from the rising heads. Keep the base and top in view with a ridge for scale. | Small cumulus grows through successive cauliflower heads into towering cumulus and cumulonimbus. A fibrous top spreads downwind. The shower develops after growth, fades and leaves an anvil moving on its own. | Strengthen the cap. The rooted cloud can spread, but the deep tower and downpour should fail to develop. |
| 2. Squall crossing · coast · 30 min | Approach from clear air as a cold pool advances through sheared inflow. Watch along the line, walk to the shore and look back. | Different cells mature in sequence. A rolling shelf and ragged lower fragments lead a tilted rain shaft. The headland falls into shade before the eye enters rain. Clear patches return through the wake. | Move the observer alongshore outside the rain core. Keep the storm fixed in world space. The player can see rain without getting wet. |
| 3. Ice veil · coast · 90 min | Feed moisture into a cold upper layer with vertical shear, then taper the supply. Hold the low Sun beside the leading edge, then look overhead. | Separate cirrus fibres trail and overlap into a cirrostratus veil. The disc stays readable through thin ice. The light softens without a low grey ceiling. Drying opens wispy holes. | Remove vertical shear at fixed mean wind. The sheet still travels while the fall streaks lose their sideways stretch. In a separate control, keep the shear and roughen the crystals. The halo should vanish without changing direct shadow. |
| 4. Two winds · high pass · 40 min | Send small patches of cirrocumulus above a separate band of altocumulus with a crossing wind. Pan from the summit to the zenith. | Fine, lightly shaded high ripples and broader, shaded middle clumps cross, occlude and separate. A gap in one reveals motion in the other. No locked texture or shared drift. | Reverse only the middle wind. Track the same upper features across the summit. |
| 5. A day closing in · coast · 6 h | Drive sustained gentle ascent as moist air overruns cooler air. Face the incoming warm front and keep the far promontory in shot. | Cirrus and cirrostratus precede a thickening altostratus layer. The veiled Sun disappears into nimbostratus, contrast falls and widespread rain reaches the coast. No sudden switch to convective towers. | Dry the lowest layer. Falling precipitation can evaporate aloft, delaying or preventing rain at the eye. |
| 6. Valley lifting · valley · 2 h | Start in damp, still air before dawn. Let surface heating and mixing grow after sunrise. Climb through the bank and return to the same lake view. | Fog first hides the shore. A lifted stratus base exposes the shore while the ridge stays hidden. Holes widen and low fragments evaporate. The lake and distant air clear in step. | Withhold morning surface heating while keeping solar illumination. The inversion and low cloud should persist longer. |
| 7. Broken streets · coast · 90 min | Let a moist, capped marine layer cross a warmer shore. Walk across the wind beneath a rolling stratocumulus deck. | Connected rolls open into streets of shallow cumulus. Clear lanes pass across sea and land. New puffs rise from below as older ones fray. Long shadows travel with their casters. | Remove the land heating contrast. Follow the deck farther inland and compare the clearing rate. |
| 8. Ridge wave · high pass · 45 min | Carry stable, moist air across the ridge, then reduce upstream humidity. Hold the summit as air rises on one side and descends on the other. | A lens of altocumulus forms downwind. Air streams through a nearly stationary crest. A low cap obscures the ridge locally. The lens thins from its edges as the supply dries. | Turn the wind along the ridge at the same speed. The sustained cross-ridge lens should weaken. |

Also replay `ridge.layers` with the original wind. Add one moist band
900 m above the first elevated layer. At the far landmark check that
two levels condense with a dry gap and that neither lower profile
moves when the extra moisture is supplied.

The [UCAR frontal sequences](https://scied.ucar.edu/learning-zone/clouds/cloud-form-weather-fronts)
and [NWS cell life cycle](https://www.weather.gov/spotterguide/life) guide
the first comparisons. These cases describe particular weather conditions.
Other sequences are possible. Keep a dry clear-sky run and a uniformly overcast
run as lighting controls. Replay the squall at sunset and the broken deck
through twilight into moonless night. Hold the solar angle in the first
comparison to isolate weather, then let both clocks run. Look for an
illuminated crown above dark ground, the loss of direct light, a silhouette
against the last bright horizon and stars appearing only through openings.

### What counts as a pass

1. **Motion.** Record a fixed wide shot for each event at up to 60× weather
   speed. A 50-minute cell then takes 50 seconds. Retain the whole progression
   for long fronts in consecutive, time-stamped segments. An edit between two
   states cannot prove their transition. At each critical crossing, take a
   continuous 20-second walk at 1× with a turn away and back. Keep the player
   and camera at normal speed. Inspect for repeating shapes, marching bands,
   boiling noise, popping layers, halos, exposure steps and delayed reflections.
2. **Cause.** Save the seed, initial profiles, forcing, weather ticks, Sun,
   camera and quality. At the near and far landmarks record layer bounds,
   phase, wind, sunlight and precipitation alongside the images. Check that
   motion, shadow, aerial perspective and reflections agree at the same
   instant. Replay the control column and a second seed. Mark an unavailable
   input or observation as missing capability. Never fake it with a sky
   crossfade or a screen-space rain cue.
3. **Repeatability.** Compare a continuous run with pause, seek and replay at
   the same ticks. Under fixed forcing, moving the camera or changing quality
   must leave the committed weather unchanged. Use the same scene record on
   Metal and hardware Chrome WebGPU. Compare event order, positions and
   lighting in motion, allowing for reconstruction and exposure history.
4. **Cost.** Measure with capture off on the same Mac. Start at 2560 × 1440.
   Record actual internal resolution, reconstruction and quality. Bracket
   each setting with cloud-off controls in clear, layered and rainy views.
   Report frame gaps, missed views, CPU, GPU and memory. Separate ordinary
   cadence from instrumented pass timings. Aim for 8.33 ms. Investigate
   misses of 33.3 ms and retain expensive quality as a setting.

Build the paired tower and squall first to establish a baseline with the
existing front. Then take the two ice cases and the warm front to expose
missing layer and precipitation behaviour. Finish with the low decks and
ridge flow. Record the first pass through every case before tuning individual
scenes. Rerun the affected controls after each change. The [contracts](../../design/CONTRACTS.md) govern shared state.
Point rain at the eye can qualify visible drops only. Surface water and
wetting need the C09 interval exchange. Keep visual judgements, simulation
checks and device measurements separate in the [maturity ledger](../../design/maturity.json).

## Purpose and scope

A reusable engine sky. Thrum's first outlet is teaching demos on the owner's website, then games
([the brief](../VISION.md#purpose)), so the sky has four kinds of user, and each sets a requirement:

| User | Needs | What that requires of the design |
|---|---|---|
| A teaching demo, often in Chrome: a sunset, how weather changes a landscape's light, later how a cloud forms | A sky that looks right, composed for the shot, under a visitor's sliders, with only the parts the demo shows | Mechanisms that follow their real inputs; light from the droplets' own optics; a cloud the demo can place; every part beyond the weather optional, at no cost when left out |
| The showcase on this Mac | Skies at the bar of shipped games, smooth at the display's refresh | The work a ray does bounded by design; drift shown at the display's time |
| A game | Weather it can read with no graphics device, the same on every device, and shade on a world that may show no sky at all | One deterministic field with a CPU query; one weather profile on every recipe; shade as a capability by itself |
| `WATERS` and `ATMOSPHERE` | Sunlight dimmed once, and clouds in ambient light and reflections | No private sky, exposure or reconstruction; one optical depth |

A game adds the cloud contribution to a scene with the [capabilities](#capabilities-shadow-only-and-headless) it
wants, keeps a weather state in its world, and gets clouds, their shade on everything the Sun lights, and their
light in the world's ambient and reflections. Consumers built now are the V1 valley and the sea scene (both behind
a selection) and `WATERS`.

**Commissioned:** cues K1 to K11 on `mac-metal` and `chrome-webgpu`, lit only by `ATMOSPHERE`'s products. K8 to
K11, added on 14 November, are mist, fog and low cloud.

**Outside the original fair-weather delivery**, from the brief: the ten cloud genera, cumulonimbus with anvil and rain shafts, the warm-front
sequence and high ice layers; two-layer maritime decks from large-eddy simulation; rain, lightning, moonlit cloud
and flying through cloud; a cloud-formation teaching demo. Also not built: a camera that flies (it stays 2 to
40 m above the ground, which may itself stand in cloud or above it), lamps and other local lights glowing in fog,
fog indoors or in a volume a game places by hand, precipitation fields, saving the weather state to disk, a cloud
whose density a simulation writes each tick, and a cloud held over a place against the wind. The cloud-formation demo would be the first of those two: a [directed shape](#placed-volumes) whose slab an
effect writes. The slab, its footprint and its place in the march are designed for it; the writer is not built.

**What exists.** Thrum has no cloud renderer and no fog, and its haze is a constant of `ATMOSPHERE`'s air. `ATMOSPHERE` WP5 applies one Sun-path optical depth on every
direct-Sun receiver, fed today by a CPU-made diagnostic field in `examples/v1-game`. Broadsides has both paths:
the procedural one at a median 289 ms a frame for its fair preset, and the baked one paused on its atlas reader
([brief](BRIEF.md#where-it-is-finished)). Their maths, kernels and content are a resource; the way their frame is
assembled is not.

### Gameplay and inspection scope

The following assumptions define the module’s working scope. The V1 game and water example opt into clouds independently. The agreed V1 exit scene stays available.
The model covers a horizon of about 200 km and weather time from 1× to 60×. A camera 2–40 m above
terrain can enter low cloud or stand above a layered deck on a summit. The example scope excludes
Broadsides’ ten genera, squalls, warm fronts, rain, simulation-written or wind-locked clouds, and lamps glowing in fog.

Cloud, mist and fog share a droplet field. Mist develops after dusk, burns off after sunrise and takes the
day’s light. Droplets set first-order scattering. The multiple-scattering flux solution admits visual tuning.
Scenes select shade, visible sky, world light, shapes and ground condensate independently and pay for the
features they select. Up to 16 shapes can be placed. Shade from cooked shapes needs the loaded volumes
(27 MiB for the R8 library). Headless visibility through a placed cloud is a marked estimate unless the game
supplies its voxels. Gameplay queries use committed weather, and the governor preserves the weather-volume fill cadence.

With Ground selected, its full-refresh trace is charged even at zero fog, where the view must match Ground off.
The far-mist toggle is the inspection from inside upper cloud. WP22 covers shafts in mist below broken cloud.
Fair weather carries the display-refresh requirement: an 8.33 ms GPU frame with clouds on, between fitting
clouds-absent brackets. Its 1.00 ms cloud allocation is a design target recorded as a tripwire. WP12 investigates broken and overcast cost and finished-sky cadence after
the governor and MetalFX packages. Further tuning belongs to the performance phase. Baseline refresh losses
belong to PLATFORM-RUNTIME-MAC and that phase. WP25 scores WP36’s quiet wind series in the release game’s
1920×1080 Apple TAAU window. [Cadence rule](#holding-the-displays-refresh-while-clouds-drift-wp19-and-wp20)

## Cues

The cues and ranges are the brief's. Judged again, each is something one of the users above needs, so none is
dropped: K1, K2, K4 and K7 are the demo's sky, K3 is what a game and the sea need of it, and K6 is the showcase's.
K5 is restated as what the engine does (a cloud made as content stands in the sky, where the weather or the game
puts it) with the accepted library as the content that proves it; the brief had it as the port of that library.
K4's range gains the display's refresh. The bar for every inspected cue is the skies of Red Dead Redemption 2 and
Horizon Forbidden West, in words, at the display's full refresh.

| Cue | Range it must hold over | Plausible wrong substitute, and what rejects it |
|---|---|---|
| **K1** A weather-driven sky: scattered fair cumulus with shared bases and varied sizes, a broken deck, and overcast, each recognisable and continuous to the horizon | Clear, fair, broken and overcast presets and the transitions between them; ground and deck cameras 2–40 m up; the full look arc | A tiled cloud texture or a sky dome. Rejected by parallax between near and far clouds as the camera moves 40 m, and by a point query that agrees with what is drawn overhead |
| **K2** Light that reads as cloud: bright sunlit sides grading into shadowed bases, a silver lining toward the Sun, and sunset and twilight colour taken from the sky | Noon, low Sun, backlit, sunset through twilight to night, on the one G3s Sun and sky | A lit albedo with a gradient. Rejected by one cloud seen from its Sun side and its far side, and by a tall cloud whose top is lit after its base has gone dark |
| **K3** Shade that belongs to the clouds: patches of sunlight and shade cross terrain, objects and water in step with the clouds above | One optical depth applied once per receiver; also with visible clouds off (shadow-only) | A scrolling shadow texture. Rejected by a shade edge that lies under its cloud's edge along the Sun's ray at two Sun elevations, and by identical shade with visible clouds off |
| **K4** Clouds that move and change: they drift with the wind in world space and form, grow and thin over time | 0–40 m/s wind; real time and a time-lapse control, both smooth at the display's refresh; no popping, sliding texture or periodic slots | Noise scrolled through a fixed mask. Rejected by tracking one cloud for its whole life in a time-lapse: it is born, rises, and thins away, and nothing reappears where it stood on a beat |
| **K5** Shapes made as content: a cloud cooked from a density volume stands in the same sky under the same light, where the weather or the game puts it, and one grows through staged keys | A sky of weather alone, of shapes alone and of both; the example's library, which is the twelve accepted volumes and the congestus growth track, cooked as content products; placement by the weather field and by the game | A separate pass composited over the sky. Rejected by a placed cloud partly behind a procedural one with correct occlusion both ways, and by ground shade that has the placed cloud's outline |
| **K6** Stable in motion: no shimmer, crawl or ghosting under reconstruction as the camera turns and time runs | TAAU on portable and Chrome, MetalFX on Apple tile; motion, reactive and reset written per the frame contract | Heavy history that hides noise while the camera is still. Rejected by a fast pan, a cut and a 60× time-lapse judged frame by frame |
| **K7** Controls a visitor can use: coverage, cloud type, wind, time of day and an internal-field overlay, on Mac and in Chrome | The typed controls of `CREATOR` | A control that rebuilds the sky. Rejected by a coverage sweep in motion with no pop |
| **K8** Mist and fog on the ground: mist lies in the hollows under a soft, nearly level top that ridges and props stand out of; a bank of fog stands on water and drifts ashore; from inside, the world fades with distance | Visual range 30 m to 10 km; depth 2 to 150 m; seen from inside, across its top and from 40 m above; the valley and the water scene | A fog that thickens with height below a plane, or with distance alone. Rejected by a hollow that fills while the slope beside it at the same height stays clear, by a bank's edge that moves against the land behind it as the camera moves, and by a point query that agrees with what is drawn |
| **K9** Low cloud the camera can enter: a deck hides the hilltops, and a camera climbing a hill passes its base, stands inside it and comes out above it | A layered type's base from above the highest ground down to the ground; the camera below, inside and above, always 2 to 40 m over the ground | A fade to white by the camera's height. Rejected by a ridge that enters the deck along the deck's own base, and by shade and query that agree with it. Heaped cloud and placed shapes that meet the ground run the same code and are not inspected |
| **K10** One light: mist glows toward a low Sun and greys away from it; land inside fog loses its sunlight and its shadows by the fog that stands between it and the Sun; shafts of sunlight stand in haze and mist below ridges and broken cloud; the shadows of ridges and clouds lie across far mist; ambient light and reflections follow; at night it is dark | Noon, low Sun toward and away, dawn, twilight and night, on the one G3s Sun and sky | A fog colour. Rejected by one bank seen toward the Sun and away from it, and by an object's shadow that weakens with the depth of fog over it |
| **K11** Mist that follows the weather and the day: it forms after dusk on a clear, calm night, lies deepest at dawn, thins from its shallow edges after sunrise and is gone; cloud cover or wind prevents it; haze runs from crisp air to murk | A day at 1× to 60×; clear-air visual range 3 to 300 km; the transitions between | A whole layer faded in and out. Rejected by tracking one hollow from dusk to mid-morning: its edges go first, and under an overcast night none forms |

Finished also means, from the brief: the weather field is a deterministic function of seed, preset, integrated
wind travel and simulation time, with a CPU evaluator that answers point queries headless and a test that the GPU
map matches it; all consumers share extinction in m⁻¹; aerial perspective is applied once; cloud and fog segments
are ordered and disjoint; visible clouds off releases presentation resources and keeps shade; every cadence is a
governor knob with a declared history invalidation; a capability a scene leaves out costs it nothing; and the cost account holds at full refresh on this Mac at the
showcase extent, with texture memory recorded, by paired records and tripwires rather than a budget gate.

K6 and K7 hold over K8 to K11 as well: fog is stable as the camera moves through it, and a visitor sets mist,
moisture and haze. For K8 to K11 the bar is the valley mists and fog banks of Red Dead Redemption 2 and the low
cloud of Horizon Forbidden West.

Two ranges the brief leaves unnumbered are fixed here. **Time-lapse** runs from 1× to 60×, the rates the
Broadsides motion work judged at: an hour of weather in a minute. **"Continuous to the horizon"** means to the
geometric horizon of the cloud tops, about 200 km for a 3 km top seen from the ground.

### Cloudscape inspection

**Would this cloudscape pass in a shipped high-end game, seen in motion from the valley floor?**
Begin with the unmarked gameplay view. At normal speed, pan from a nearby cloud to the horizon in
fair weather for WP17. For WP27, watch the cloudy sunset with the camera held and use the
[sunset inspection](#sunset-inspection-wp27). Give a yes or no and name what the
eye reads first. Apply the [whole-look review rule](../../../ORCHESTRATE.md#what-is-proved-and-how-hard)
on each round. Use the following questions to locate a failure in that sky.

The beach and island gameplay views in *Horizon Forbidden West: Burning Shores* set the bar for
massing, depth and relief. Their coastal sunset and the low Sun over the riders in *Red Dead
Redemption 2* show how much of a cloud's shape is still legible against a coloured sky. Judge in
words in the running game. [Guerrilla's four gameplay views, slide 188](https://d3d3g8mu99pzk9.cloudfront.net/AndrewSchneider/Nubis%20Cubed.pdf#page=193)
· [Rockstar's low-Sun landscape](https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1174180/ss_d1a8f5a69155c3186c65d1da90491fcfd43663d9.1920x1080.jpg).

| Look at | What must read in the player view |
|---|---|
| Near cumulus | Can you follow a cauliflower crown down through overlapping lobes to a shaded, ragged underside? The condensation base can be level. Repeated flat tops, upright box sides, skirts and seams across the body break the silhouette. |
| Middle distance | Do distinct heaps rise to different heights, with sky showing through gaps and rounded shoulders overlapping in depth? A nearer dark base can cross a farther lit crown without the two reading as stacked slabs. A row of identical towers, caps or soft rectangles fails. |
| Far horizon | Can you follow banks of different heights and widths through the haze? Detail and contrast diminish with distance while gaps and broad profiles remain visible. Look across the handovers for a straight edge, repeated square face or continuous stripe in the fair sky. Broken weather has banks and openings. Overcast has a continuous ceiling with relief. |
| Noon | Do sunward billows have crisp, irregular lit edges, shadows between lobes and a darker base with light still in it? Thin wisps can soften into clear air. Uniform blur over both the crowns and their shadows loses the form. |
| Low Sun | Facing the Sun, does thin cloud carry a narrow silver lining around a visibly darker core? Across the Sun, does warm light catch one flank while the other falls into shade? Looking away, do the lit faces turn toward the viewer? Procedural and placed clouds must agree on the light direction. |
| Sunset to twilight | In the ordinary cloudy sunset view, can you point to cloud bodies against the horizon at player size? In fair weather warm crowns stand above cooler shaded bases with sky visible between clouds. In overcast the underside of the deck has visible structure in the grazing light. As the Sun sets, an exposed high crown holds colour after its base darkens, then remains legible in silhouette. A featureless sky gradient fails even when the overall hue is right. |
| Motion | In a 1× pan and drift, do nearby clouds move against distant banks, with the texture attached to each billow and a single stable edge? In accelerated weather do tufts build into heaps, fray and clear? Look for a pop, a cutting plane, a rhythmic sweep, shimmer or a trailing copy of an edge. |

## Research and selection

What each source was read for, and how far.

- **Nubis Evolved** ([SIGGRAPH 2022 slides](https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-NubisEvolved-NoVideos.pdf),
  slide text read whole; the deck has no speaker notes). The sky is 2D fields (coverage, type, minimum and maximum
  height) turned into 3D by a vertical profile and eroded by noise: a "dimensional profile" that costs three
  texture reads and exits early in empty air. The "Scaling PS4 & PS5" slide gives the shipped settings: cloud
  target at most 960×540 and 1920×1080, 60–90 and 96–180 view samples, 6 and 10 light samples, in at most 4 ms
  and 2–3 ms. Cone-step and sphere tracing took one scene from 4.2 to 1.3 ms.
- **Nubis³** ([SIGGRAPH 2023 slides](https://advances.realtimerendering.com/s2023/Nubis%20Cubed%20(Advances%202023).pdf),
  slide text read whole). Voxel clouds store the dimensional profile, a detail type and a density scale in a
  512×512×64 grid and add detail from a 128³ noise at render time, because dense sampling cost over 30 ms.
  **Light comes from a 256×256×32 grid of density summed toward the Sun**, refreshed over 8 frames for 0.1–0.2
  ms, which cut render time by 40% and gave "long distance shadows". With a distance field and steps that grow
  with distance, cloud cost fell from 10 ms to 2.2–4 ms at 960×540.
- **How shipped clouds get their form, read on 18 November** after three looks in WP3 all read as domes.
  Nubis ([2017 slides](https://www.slideshare.net/guerrillagames/nubis-realtime-volumetric-cloudscapes-in-a-nutshell),
  slide text and notes as the page gives them) builds a cloud as
  `remap(noise · height gradient, coverage, 1, 0, 1)`. Its noise is a low-frequency "Perlin-Worley": Perlin
  noise given the round cells of inverted Worley noise, with finer Worley noise eroding the edge. Nubis
  Evolved's "Modeling Density" slides, read again for this, give
  `dimensional_profile = vertical_profile * cloud_coverage` and
  `cloud_density = saturate(cloud_noise_composite - (1.0 - dimensional_profile))`, the composite a four-channel
  128³ volume, billowy where a cloud rises and wispy where it thins. In both, the 2D fields say where cloud may
  stand and how high, with soft edges and irregular outlines, painted or generated. The lobes a viewer reads as
  the cloud are the noise's, a few to a cloud. This design kept that operator and lost what it works on: its
  column was one smooth dome a cell, and its noise a skin 200 m long on a cloud several kilometres wide.
  [Part XVIII](#check-that-it-can-work) measures the difference.
- **How shipped clouds get the form of one cloud, read on 28 November** after WP17's three looks on turrets
  failed. Nubis Evolved (the 2022 slides' modelling sections, read again as text) has two models, and both
  are 2D fields: the "Vertical Profile" model for the sky, which is this design's column, and the "Envelope"
  model for clouds near the player, two height fields (`min_height`, `max_height`) authored in Houdini, with
  `dimensional_profile = bottom_gradient * top_gradient * edge_gradient`. Nubis³ (the 2023 slides, read again)
  lists both with "Freeform Modeling: No", and replaces them for any cloud seen closely. Its clouds are grown
  by fluid simulation or voxelised from meshes, kept as a **dimensional profile made from a signed distance**
  in a 512×512×64 grid of 8 m voxels, and given their detail at render time:
  `uprezzed_density = ValueErosion(dimensional_profile, noise_composite)`, with billows where the profile is
  high and wisps where it is low. Seen from the ground those clouds are its sky. Houdini's cloud tools
  ([SideFX's cloud modelling page](https://www.sidefx.com/docs/houdini/model/cloud.html), read for Houdini 22;
  the nodes arrived in Houdini 20) are how such a shape is made without a simulation: Cloud Shape Generate
  places spheres in a cumulus-like heap, Cloud Shape Replicate adds smaller spheres around them, the spheres
  become a fog volume, Billowy Noise and Wispy Noise displace it, and a clip flattens the bottom. Guerrilla's
  2015 notes say what noise alone lacks: "There are no larger governing shapes". Looked for and not found: a
  talk from 2024 to 2026 on a shipped game's cloud shapes. SIGGRAPH's Advances course of 2025 has none, and a
  GDC 2025 talk on REDengine's clouds that one secondary page names was not found to open. Not opened this
  time: Red Dead Redemption 2's deck, Unreal's cloud material and Unity's. Nothing below rests on them.
- **Frostbite** ([Hillaire 2016 course notes](https://media.contentapi.ea.com/content/dam/eacom/frostbite/files/s2016_pbs_frostbite_sky_clouds.pdf),
  sections 5.6 to 5.10 read). Equation 17 integrates a step's scattering against its own extinction, which
  conserves energy at any step length. Equations 19–20 approximate multiple scattering as octaves with scaled
  extinction and phase. Section 5.9.1 applies aerial perspective once, at a depth averaged by transmittance
  (equation 21). Section 5.9.2 dims the air's in-scatter by the cloud layer's mean transmittance (equation 22).
  Its clouds cost 1.6 ms at 1080p on an Xbox One.
- **Unreal** ([volumetric cloud documentation](https://dev.epicgames.com/documentation/en-us/unreal-engine/volumetric-cloud-component-in-unreal-engine),
  read whole). Traces at quarter resolution, reconstructs at half and upsamples to full; offers cascaded "Beer
  shadow maps" in place of marched shadows, advised for consoles; captures clouds into the sky light over nine
  time-sliced frames.
- **The retained references** in [`scripts/reference/cloud/`](../../../scripts/reference/cloud/optical_reference.py):
  Beer segments and their composition, and a four-order liquid phase model (`WEIGHTS`, `BRANCH_B`, `LIQUID_G`).
  They are the octave model above with fixed numbers. They are this design's optical oracle for Beer segments
  and their composition, and no longer for light: the four orders' weights sum to one, so they return less than
  single scattering alone, and WP3's photon transport measured what that costs (below).
- **Multiple scattering, looked at again on 17 November** after WP3 found no bright side at any density, Sun
  grid or shadow setting. WP3's builder traced photons through a level layer that scatters without absorbing
  ([its record](../../../.orchestrate/evidence/CLOUDS/WP3-handoff.md)): at an optical depth of 64 under a 45° Sun the layer
  reflects 84% of the Sun's flux and the four orders 5%. Shipped practice is Wrenninge's octaves (Frostbite's
  equations 19–20; Unreal's
  [volumetric cloud material](https://dev.epicgames.com/documentation/en-us/unreal-engine/volumetric-cloud-component-in-unreal-engine),
  whose page says the octaves "can result in some energy being lost" and leaves the brightness to the artist).
  At Unreal's defaults they reflect 15% in the same layer and do not change with its depth (part XII). Decima's
  clouds (Nubis) add terms an artist tunes by depth and height. Searches for a published real-time method from
  2023 to 2026 that conserves energy in cloud found none: the newer work is path tracing and learned encodings,
  which do not run in a browser's limits. What does conserve it is the atmospheric sciences' own method for
  exactly this medium: the two-stream solution with delta scaling (Joseph, Wiscombe and Weinman 1976; Meador and
  Weaver 1980), radiance taken from its source function (Toon and others 1989), the escape function of a thick
  layer, `(3/7)·(1 + 2μ)` (Chandrasekhar's H-function to first order, as cloud retrievals use it), and the
  tilted column for a Sun off the vertical (Várnai and Davies 1999). None of those papers was opened for this
  revision. The closed forms were derived again, and they rest on the photon transport of parts XII to XV, not
  on the papers.
- **Broadsides**, as what was tried. Its cost model counts 141.7 density evaluations a ray: 19.7 on the view ray,
  39.8 in a six-tap Sun cone and 82.2 in direct ambient. Lighting was 86% of the work, and removing both lighting
  terms still left 21 ms. Its accepted results are the twelve volumes, the growth track's blind motion review,
  and the rule that the true Sun, not the apparent surface light, lights a medium. Its fair preset's "flat, soft
  shelves" and four-band base look were not accepted.
- **Jendersie and d'Eon 2023** ("An Approximate Mie Scattering Function for Fog and Cloud Rendering", SIGGRAPH
  Talks). A water droplet's phase function as a Henyey–Greenstein lobe plus a Draine lobe, four parameters fitted
  to droplet diameters of 5 to 50 µm. Read through Broadsides' `bw_core/src/medium/scatter.rs` at `b4d8250e6`,
  which carries the fits and a test that reproduces the paper's parameters at 20 µm, and in the paper's
  [supplemental](https://research.nvidia.com/labs/rtr/approximate-mie/publications/approximate-mie-supplemental.pdf),
  sections 2 and 3.1: both lobes are normalised phase functions and the fit is its equations 7 to 10. The paper
  treats a point source; averaging over the Sun's disc is this design's. Parts E and G of the proofs below
  evaluate it.
- **Frostbite's volumes** ([Hillaire 2015](https://www.slideshare.net/DICEStudio/physically-based-and-unified-volumetric-rendering-in-frostbite),
  slide text read). Fog near the camera is a grid aligned to the view frustum, 8×8-pixel tiles by 64 slices:
  media are written into it as scattering, extinction and phase; one pass lights each cell from the Sun through
  the shadow cascades, the sky and local lights; samples are jittered and blended 5% new to 95% history; a last
  pass integrates along each ray with the energy-conserving step. Opaque and transparent surfaces read it at
  their depth. 2.95 ms on a PlayStation 4 at 900p. It is the method of Wronski 2014, of Unreal's volumetric fog
  and of The Last of Us Part II (abstract read: "a view space frustum voxel grid ... to properly composite with
  the rest of the world").
- **Unreal's volumetric fog** ([documentation](https://dev.epicgames.com/documentation/en-us/unreal-engine/volumetric-fog-in-unreal-engine),
  read whole). The same grid; 1 ms on a PlayStation 4. Its stated limits are what this design avoids: beyond the
  grid's view distance an analytic height fog takes over and "the two can't be blended to match precisely"; fog
  casts no shadow on itself or the land; and clouds are a third system.
- **Red Dead Redemption 2** (Bauer 2019, [course abstract](https://advances.realtimerendering.com/s2019/index.htm)
  only; the 232 MB deck was not fetched). "Cloud and fog rendering" are one system: "a voxelization and
  raymarching approach for scattering and transmittance, used in the main viewport, reflection maps and a sky
  irradiance probe grid". A grid near the camera and a march beyond it, sharing data, is the shape selected here.
- **Nubis³** again: its voxel clouds "allowed for some low altitude fog-like clouds that the player could fly
  through", marched from the camera with the sky's own method.
- **Koschmieder's relation**: visual range is 3.912 over extinction. Fog is condensate with a visual range under
  1 km (extinction over 0.004 m⁻¹, about 0.02 g/m³ of 8 µm droplets), mist the same condensate thinner, and haze
  is dry aerosol (part VI of the last proof).
- **Looked for, 14 November:** a successor to these methods published from 2024 to 2026. Found: a 2026 method that
  relights clouds as meshes with a learned encoding (Olajos, Doggett and Goswami), and a hybrid of sparse voxels
  and noise. Titles and abstracts only. Neither is shipped practice or runs in a browser's limits, and neither
  changes a selection below.
- **Not read:** the Red Dead Redemption 2 course notes (Bauer 2019; not found to fetch), the 2015 Nubis
  talk, and the Broadsides cloud shaders beyond their names and sizes. Nothing below rests on them.

The later [WP17 form selection](#form-selected-from-shipped-skies) revisits this research after the branched clusters and connected plume failed.

Five reproductions were run for this design, the second for its revision, the third for the first-principles
judgement, the fourth after its second review and the fifth for mist, fog and low cloud; a sixth followed that
addition's review and a seventh, of cloud light against photon transport, WP3's handoff. They are kept with their output in
[the evidence folder](../../../.orchestrate/evidence/CLOUDS/design-proof/). [Check that it can work](#check-that-it-can-work)
reports them.

**How a march reaches the look at this frame rate, decided against the cost.**

| Candidate | Verdict |
|---|---|
| March at render extent, lighting each sample with its own Sun cone and ambient rays (Broadsides) | Heavy by design: 33 million density evaluations a frame |
| Dense voxel grid of the whole sky | Nubis³ measured over 30 ms; memory grows with the horizon |
| Cloud cards or a panorama | Fails K1's parallax and K3's shade |
| A per-cloud cached volume (the earlier cohort lab) | 13 ms for one cloud on this Mac |
| **2D weather fields with a vertical profile, noise for detail, light from one summed Sun-path product, traced at part of the render extent and reconstructed over frames** | **Selected.** Every part is shipped practice; the work a ray does is bounded by a few texture reads a sample |

**What gives one cloud its form, decided on 28 November against [part XX](#check-that-it-can-work).** Every
candidate keeps one density that the query, the view and the Sun's path read at a point.

| Candidate | Verdict |
|---|---|
| More looks on turret caps | Eight rounds of looks across WP3 and WP17 left the same kinds of flaw. The form is a height a column with a level base, and its gradient is stretched to that height |
| A layer carved from 3D noise by a soft 2D coverage (Nubis 2015 and 2017) | The lobes a viewer reads are the tiling noise's, so they repeat at its period and nothing larger governs them. Its authors left it for clouds seen closely |
| Two heights a column from a cluster of spheres (Nubis Evolved's envelope) | Fits the weather map as it is. Part XX: its outline is right and its faces are curtains, because a column cannot hold an overhang |
| Every heaped cell a [placed cell](#placed-volumes) on a slab from a set the engine generates | The placed path is built and passed WP6 and WP10. It needs cells that never overlap, since a map texel names one slab, about ten times the instances it admits, and a set repeats. |
| **A cluster of puffs a cell as a signed distance, its interior gradient held near the camera in a 3D weather volume and eroded by noise** | **Selected.** It is Nubis³'s representation with Houdini's modelling rule in place of a simulation. The form is a pure function of the point, so the query, the view and the Sun's path read one field; cells overlap freely; every cloud is its own |

### Judged from first principles

Every choice the design of 13 November took from the brief, the port decision or the Broadsides notes, judged
against the users and cues above. "Keep" means it would be chosen again with Broadsides out of the room.

| Inherited choice | Verdict | Why |
|---|---|---|
| The product is a consolidation of two paths, procedural layers and a baked library, as a hybrid | **Change** | That is the history of two Broadsides agents, not a requirement. What a sky needs is one medium: one density in m⁻¹ that every consumer reads, and one light. Where the density comes from is data. Cells, the deck and shapes are sources of the one field, and which a sky has is the game's type table and library, so a sky of weather alone, of shapes alone or of both is the same code. The engine has no sky types and no mode. See [capabilities](#capabilities-shadow-only-and-headless) |
| A deterministic weather field with a CPU f64 query is the authority | **Keep** | It is the oracle the GPU is held to, the reason Chrome and the Mac show the same sky, and what a game reads with no graphics device. A sky that exists only in GPU textures gives none of the three |
| Wind as travel integrated per tick, and every pattern in the air frame | **Keep** | Drift is then exact and costs nothing, and no texture can slide through a mask |
| 2D fields with a vertical profile and noise, not a voxel sky | **Keep** | Every commissioned camera is below the cloud base, which is where the method shipped. Nubis³ measured a dense voxel sky at over 30 ms and built voxels for flying through cloud. A shape gives a true volume where one is wanted |
| Light from one summed Sun-path product and a few local samples | **Keep** | Already a departure from Broadsides, whose cone taps and ambient rays were 86% of its work. One product also gives ground shade and long-distance shadow |
| The first scattering order's phase is the retained reference's Henyey–Greenstein lobe, g = 0.86 | **Change** | The design already takes extinction from droplet radius; the phase now comes from the same droplet. Against the droplet's own phase the lobe is three to four times too bright from 5° to 10° off the Sun, 60 times too dim inside the aureole, and two to three times too dim looking away from the Sun (parts E and G). The first is a wide glow where a silver lining should be a rim; the last is the brightness of a cloud with the Sun behind the viewer. The angle is one value a ray, so the better phase costs the march nothing. See [cloud light](#cloud-light) |
| Light scattered more than once is three more orders with fixed weights, extinction scales and lobes (the retained reference) | **Change** | A cloud is bright because it scatters without absorbing: what does not pass through a thick cloud comes back out, 58% to 92% of the Sun's flux for the layers of part XII. Fixed orders whose weights sum to one can return only what single scattering does, 4% to 22%, at any depth. The Sun's light is instead a beam, which keeps the Sun's direction, and diffuse light, which is solved as a flux that leaves nothing out. See [cloud light](#cloud-light) |
| Drift taken at the committed tick | **Change** | A 60 Hz tick is shown twice on a 120 Hz display. At a 60× time-lapse in a 40 m/s wind a near cloud would stand still for one frame and jump 37 pixels the next (part F). Travel is a function of time, so each frame takes it at the display's time. See [time](#time-drift-at-the-displays-time-evolution-on-the-tick) |
| A placed volume stands for one cell of the field | **Keep** | It is why the query, the picture and the shade agree on a shape's outline at any distance, and why a shape forms, drifts and thins like any cloud. It does not rest on the library existing |
| Shapes are placed only by the field's hash | **Change** | A demo composes its sky: a tower beside the Sun at sunset. A profile places shapes by the hash or by the game's own list of [directed shapes](#placed-volumes), which are cells whose place, shape and life the game sets |
| Shadow-only as the one reduced profile | **Change** | Shade, the visible sky, the world's light and shapes are each a capability, and a scene declares only those it uses. A sunset demo needs no library; a top-down game needs only shade, and holds a library only if it wants the shade of shapes |
| Clouds shade and light the world through `ATMOSPHERE`, never by themselves | **Keep** | One owner applies each factor once. A private sky or a second shadow term is what made Broadsides' verdicts unusable here |
| The layer ends at render extent and the engine reconstructs | **Keep** | One reconstructor sees every drawer's motion. Unreal, Frostbite and Decima all trace clouds below the render extent and hand a full-extent layer on |
| Nothing copied from Broadsides until a licence is named; stand-in shapes first | **Change** | The owner's words of 14 November. The library is the example's content from WP6. See below |

### Judged again for the whole atmosphere

The owner's words of 14 November add mist and fog and ask for one atmosphere. Judged from the same users: a
demo of dawn in a valley, a game that asks whether one point can see another, and a sea scene that meets a fog
bank all need the droplets near the ground to be the same droplets as the clouds'. Each row is an assumption
this revision replaces.

| Assumption until now | Replaced by | Why |
|---|---|---|
| Fog is a separate provider, added later, that lies below the cloud base and composes with cloud by height (this design; ENVIRONMENT's "fog is separate") | Mist, fog and low cloud are condensate of the one weather field, with sources anchored to the ground | Fog is cloud at the ground. One density gives one shade, one light, one query, and a deck that can come down onto the hills |
| The camera and all solid geometry stay below the lowest cloud base; partial immersion is not modelled ([plan](PLAN.md#open-for-the-human), until now) | The ground and the camera may stand in condensate or above it | "Low cloud the camera can enter" |
| A view ray's media are split by height: air below, cloud above | They are split by distance, at a handover: `ATMOSPHERE`'s view volume integrates air, haze and condensate jointly near the camera, and this module's trace carries condensate beyond | Near the camera fog meets geometry, water and moving props, where a grid aligned to the view is the shipped answer; far off it is a soft shape on the land, which the trace already draws at a finer grain |
| Haze under cloud is one number a frame, with no shafts | Inside the view volume the air is lit sample by sample through the cloud factor and the scene's shadows, so shafts stand in haze. The one number remains for a scene without the view volume | Shafts are what broken cloud over haze looks like |
| The trace ignores depth except to skip covered rays | A ray stops at the scene's depth and keeps a stop at each pixel's depth | Far mist lies against hillsides and water |
| "Atmospheric system" means clouds and weather; `ATMOSPHERE` is not reopened ([plan](PLAN.md#open-for-the-human), until now) | `ATMOSPHERE` gains the view volume and a haze it takes from the weather, as work packages after G3s closes | The owner's words. The V1 exit scene does not change |
| The Sun's path ends at the cloud layer's base, and a receiver below it reads one plane | It continues to the ground in a ground band, read at the receiver's own position | Land inside fog must lose its Sun, and a bank must shade the water beside it |

Kept, and now carrying more: the weather field as the one authority, the air frame, one density in m⁻¹, the
Sun's path as the one optical depth, cloud light with the droplets' phase, the layer ending at render extent,
capabilities a scene leaves out at no cost, and light and shade applied by `ATMOSPHERE` alone.

### What Broadsides offers

Broadsides code, shaders and assets may be copied into this repository and used as they are, wherever they
implement a mechanism of this design as this design states it. Where they implement something else they are
reading matter. The builder of each work package judges fit file by file; this table says where to look. Paths are in
the Broadsides repository at `b4d8250e6` unless a commit is given, and nothing there is ever changed. Of these,
the planner opened `scatter.rs`, `phase.rs`, the library's licence record and handoff, and the notes named in
[the request](#the-request); the shaders' fit is expected from their names and the notes, not read.

| Mechanism here | Where Broadsides has it | Expected fit |
|---|---|---|
| The droplet phase for a point Sun: the published fit, both lobes written to stay exact near the forward peak, the mean cosine, and the energy-conserving step | `crates/core/bw_core/src/medium/scatter.rs`, with its tests; the GPU twin `crates/gpu/bw_gpu/shaders/lib/medium.wesl` | Close, but for the Sun's disc. Its `spread` widens the lobe's squared angle and leaves the numerator alone, which removes 0.3% to 23% of the first order's energy across the droplet range (part G). That rule is not copied; [cloud light](#cloud-light) averages over the disc |
| A phase table by angle, read once a ray | `crates/render/bw_render_clouds/src/phase.rs`, `shaders/cloud_phase_table.wesl` | The form fits: a table spaced toward the forward peak, held as read-only storage with no sampler. Its contents are the widened lobe and are made again from the model's disc average |
| Integer hashes and noise | `bw_core::noise`; `shaders/cloud_noise.wesl` | May fit. The noise here must come from the same integer hash on every target |
| The twelve accepted volumes, their records and the growth track's keys | At `79637f789`: `assets/clouds/heaped-fair/` (Git LFS; density is the PNG's red channel, 128³), `factory/clouds/heaped-fair/B3-HANDOFF.md` for axes, extents, placement and hashes, and `factory/clouds/heaped-fair/review/m2-authored-growth-v2/` for the track's manifest of eleven keys. The key volumes themselves are outside Git, in the Broadsides folder under `tmp/evidence-store/cloud-route-2026-11-08/m2-authored-growth-v2/`, and `factory/clouds/heaped-fair/coherent_growth.py` makes them again | The example's library, unchanged. Its licence record comes with it |
| The shape record and its parser | `crates/core/bw_data/src/cloud_shape.rs` | Game-side, for reading the library's sidecars into the example's placement data |
| Octave light, the density operators, the resolve's reprojection and clamp | `shaders/cloud_lighting.wesl`, `cloud_density.wesl`, `cloud_resolve.wesl`, `cloud_reconstruction.wesl`; CPU twins in `src/twin/` | Take functions where they state what this design states. The octave light does not: [cloud light](#cloud-light)'s Sun term replaces it. The cone taps and ambient rays in the lighting are where the 289 ms went and are not copied |
| The weather operator and presets | `crates/core/bw_core/src/weather.rs`, `crates/sim/bw_world/src/weather.rs`, `cloud_weather.ron` | Reading matter. The field here is the cell process and the deck of this design |
| The packed Beer shadow, the atlas and pager, parcel and ambient caches, sky capture, the Bevy host, `module.rs` | | Not used. The Sun's path is a different product, slabs replace the atlas, and Thrum has one owner for the rest |

Broadsides shaders are WESL and Thrum's are WGSL, so a copied shader has its imports resolved into Thrum's
modules; its algorithm is left as it is. [The handoff](#proof-and-builder-handoff) says how a copy is recorded.

**What would change these selections.** WP3's record shows what the trace costs. If the frame is over the refresh
interval there, WP3 tries the remedies in [risk 1](#risks) that its record points at and records what each did,
and building goes on; whether the layer's extent or the light model should then change is a planner's decision
from that record, never a stop for a builder. If WP5 shows the summed Sun-path product cannot carry low-Sun
relief, its near level is refined or the local samples grow, here first. WP3's stills showed the diffuse light
wrong in a cloud of heaps in a way the box of part XV did not, and [the lit plane](#cloud-light) was corrected
for it from [the controls](../../../.orchestrate/evidence/CLOUDS/WP3-plane/README.md) (part XIX). If stills show it wrong again,
the plane's turn and the view boundary are where a planner corrects it, from the record; a gain, a second
light, fixed orders and a plane read from a sample's depths are never the correction. If a game needs hashed shapes and
directed ones in one sky, the map's texel gains a second slot; nothing else moves. If a game wants the shade of
shapes with no volume in memory, a profile that shades every placed cell through its column form is the path
already built for a lease that is not resident: a different, approximate shade (part H), and a choice a game
would declare. It is not built.

## Mechanisms

### One weather field, in the air frame

The **weather field** is the single authority. It is a pure function in `thrum-cloud-model`, evaluated in f64
with no GPU:

`field(seed, parameters, directed shapes, travel, weather time, world point) → coverage, type, base, top, age, column optical depth`

- **The weather state** is a small record the game keeps in its world and steps once a tick: the seed; the
  current parameters (coverage 0–1, a type axis 0–1 from layered to heaped, wind as a velocity at cloud height,
  a time scale for time-lapse); their targets and a response time; the **travel**, wind integrated per tick in
  f64 metres; and the **weather time**, the tick duration times the time scale, integrated the same way. Wind is
  never multiplied by absolute time. A parameter moves toward its target over the response time, so a preset
  change is a ramp. The state also holds the travel of its last tick, for [time](#time-drift-at-the-displays-time-evolution-on-the-tick),
  and, in a profile that places shapes itself, its list of [directed shapes](#placed-volumes). The state travels
  in the tick page (C02).
- **The air frame.** Every pattern is a function of `world point − travel` and weather time. So the whole field
  drifts with the wind in world space, exactly, and what changes in time is the weather and never a texture
  sliding through a mask. Noise that gives detail lives in the same frame.
- **Cells.** Heaped cloud is a set of convective cells on a lattice in the air frame. Each lattice site hosts
  one cell per generation period. A hash of the site and the generation gives the cell its birth time anywhere
  in the period, its lifetime (12 to 30 minutes in the first profile), its centre anywhere in the site, its
  size, its depth and a shape seed. A cell's **envelope** rises smoothly from zero at birth and returns to zero
  at death: the cell forms, grows and thins. Coverage sets
  how many cells exist, through a smooth threshold on a per-cell hash, so raising coverage swells cells in and
  never switches one on. A cell's cloud is a cluster of puffs over a flat base at the type's condensation
  level, or an authored shape where the cell is a [placed](#placed-volumes) one; bases are
  shared, sizes vary.
- **Puffs.** A heaped cloud is several rising heaps of different heights on one base, each a pile of rounded
  masses, and its outline is theirs from every side. A cell's **cluster** is a set of spheres, its **puffs**,
  which the cell's hash places inside the cell's radius and depth: a few thermals, each a short stack of
  shrinking spheres that leans as it climbs, with smaller spheres on its upper surface.
  WP23 and WP24 use this source. [WP17 cloud form](#wp17-cloud-form) governs its diagnosis and replacement. It is the rule clouds are modelled by for film and games
  ([research](#research-and-selection)). A cluster is a function of its cell's identity and the profile's
  constants alone and is fixed in the air frame for the cell's life, so every reader gets the same puffs.
  The fade length is one of those constants, because it bounds a puff's radius, so whatever keeps
  clusters from one evaluation to the next keeps them by every constant their geometry reads, and one
  field's clusters never answer for another's. A cluster's **surface** is the union of its spheres, cut off
  level at the condensation level, which is the cloud's flat base. The union is exact, so the heights at
  which a column enters and leaves the surface are each sphere's closed form
  ([what a query promises](#one-weather-field-in-the-air-frame)); rounding it removed
  no flaw and smoothed the cloud's body ([part XXIII](#check-that-it-can-work)). A puff whose underside
  stands above the base keeps it, so
  a cloud's rim is a rounded underside and never a wedge thinning onto the base.
- **Interior depth: the deepest of the puffs' own.** A cluster's **interior depth** at a point is one
  field, which the CPU's column, the GPU's fill and the view all read. It is the greatest, over the
  cluster's puffs, of the point's depth inside that puff, which is the puff's radius less the point's
  distance from its centre, and it is no more than the point's height over the base. It is zero on the
  surface and outside it, so the outline is the union's. Inside one puff it is the distance to that puff's
  surface. Where puffs overlap it is the deeper of their own depths. It is not the distance to the union's
  exposed surface, which is further there: midway between two puffs of 300 m radius whose centres are 360 m
  apart, well over the base, a point is 120 m inside each and 240 m from the circle where they meet, and
  its interior depth is 120 m ([part XXIV](#check-that-it-can-work)). So the depth falls toward every join
  between two puffs, and the noise cuts a crease there, which keeps the puffs' relief on a cloud's body.
  It is the depth part XXIII's stills were drawn from, and a column integrates it a sphere's chord at a
  time. The cell's **profile** at a point is its interior depth as a share of the **fade length** (300 m
  in parts XX and XXIII), and no more than 1: 0 at the surface and outside it, 1 in the core. It is
  measured in metres along each puff's own radius, so [the noise that erodes it](#one-density-in-m¹)
  moves a crown, a flank and a rim in by the same distance. One fade length serves every puff and the
  base: a fade of a puff's own made
  small puffs solid balls, and a shorter one at the base drew level plates under the large clouds. The rule
  this replaces stretched a profile to each column's height, which moved a tall column's
  top by hundreds of metres and a rim by none: caps, lenses and skirts with a smooth skin
  ([part XX](#check-that-it-can-work)).
- **A puff is no larger than the noise can break.** The noise moves a puff's surface in by most of a fade
  length at most, so a sphere several fade lengths across keeps its own outline whatever erodes it: cut by
  the base it is a dome with an upright flank and a level plate under it, and part risen it is a lens.
  Those were the shelves, the squared break, the repeated lenses and the dying cell's cap of the form's
  first stills ([part XXIII](#check-that-it-can-work)). Three bounds follow, and they are the mechanism,
  not tuning. No puff's radius is more than twice the fade length. A thermal is a stack and never one
  dome: its first puff's radius is no more than about half the thermal's **reach**, the height its stack
  climbs to over the base, so a low thermal at a cloud's edge is small puffs piled up. And a cloud's width
  and depth come from how many thermals and levels it has, never from the size of a sphere. Inside those
  bounds the puff counts, their sizes, the lean and the fade length are profile constants, as the lattice
  is. Part XXIII's are where a builder starts.
- **A cluster stands inside its cell.** With the cluster standing whole, no point of any puff's surface is
  farther from the cell's centre, measured level, than the cell's radius, and none is higher over the base
  than the cell's depth, which lies in its type's depth range. Every puff is held to both: the last of a
  stack, and the smaller ones on a sphere's surface. They are the two numbers a reader has before it makes
  a cluster. No cluster stands above the base plus its type's greatest depth, so a heaped cell never
  lifts a query's top above it, and [the weather volume](#the-weather-volume) is as tall as that depth and
  no taller. And a cell's radius says which columns its cluster can reach. So the cluster is fitted to the
  cell, and never the cell to the cluster: a stack ends at its reach, and its last puff does not carry it
  past. The fit keeps the bounded, leaning stacks and the two-scale erosion with a firm edge from the
  [WP23 unblock](../../../.orchestrate/evidence/CLOUDS/WP23-unblock/README.md). The same curve shapes
  the uneroded density the query integrates. How a cluster is fitted is the builder's. A cluster shrunk whole
  keeps every proportion its stills were judged on. The form's first build fitted neither
  ([WP23's review](../../../.orchestrate/evidence/CLOUDS/WP23-review.md)): under a type 1,600 m deep a
  column's top stood 1,702.75 m over its base, and a cell of 1,380.62 m radius had cloud 1,669.86 m from
  its centre. WP23.4 holds both.
- **A cell develops at its condensation height.** WP37 replaces whole-profile life translation in the valley with local growth and erosion within anchored support. The [forest valley design](#the-forest-valley-cloudscape) gives the density and key rules. Earlier puff and plume receipts describe the previous model.
- **A cell's strength and profile evolve together.** Strength is continuous in the controls and weather
  time and reaches zero at the end of the generation. Local crown and margin weights shape the profile
  before the committed key is published. Combine overlapping profiles by maximum. Sample bounded edge
  erosion from that common profile. The uneroded profile encloses the displaced detail and supplies the
  committed column integral. Preserve the query's units, clear limit and declared fidelity.
- **The deck.** Layered cloud is a sheet whose thickness follows a smooth evolving noise against a threshold set
  by coverage and type: gaps at a broken deck, none at overcast.
- **Types** are game data: a table along the type axis giving base height, depth range, liquid water content,
  droplet radius, the shares of cells and deck, and a vertical profile. The engine interpolates it. Extinction
  is physical: `σ = 3·LWC / (2·ρ_water·r_droplet)` in m⁻¹, about 0.06 m⁻¹ for 0.4 g/m³ and 10 µm.
- **Continuity.** Under cells and the deck the field is continuous in space, in weather time and in every
  parameter: its density at every point, and its column's optical depth and coverage. Where cells overlap
  a point takes the heaped profile, the greatest of theirs with each cell's strength in it, and where a
  cell stands in the deck it takes the greater of the two densities, never a switch: two cells'
  clusters join as one cell's puffs do. At a fixed point of the air frame the top and the thickness are
  continuous in weather time too. From one point to the next the top steps at a heap's edge, where a puff
  overhangs the column beside it.
  [Outputs](#one-weather-field-in-the-air-frame) says what a placed shape's column does.
- **Lattice and period are profile constants.** A preset never changes them, because scaling a lattice would move
  every cloud at once.
- **Precision.** Site indices and generations are integers. Weather time reaches the GPU as an integer generation
  count and a fraction, and positions as integer texel coordinates plus a snapped anchor, so the GPU names the
  same cells as the CPU after any travel.

**Outputs.** A query outside nothing is invalid. Every valid answer is the weather's column at that point.

- **Type** is the weather's, the same at every point: the type axis as the state holds it.
- **Base and top** are heights in the world, and between them lies all of the column's condensate, with
  nothing eroded. Under cells and the deck the base is the type's condensation level, which every column
  shares, and the top is the base plus the column's **thickness**, its depth of cloud: over a heaped cell,
  the highest point of its cluster's surface in the column, and where a cell stands in the deck, the higher
  of the two tops. Over a
  [placed shape](#placed-volumes) they are the lowest and the highest height of the shape's own column, and
  where a shape and weather share a column, the lower base and the higher top.
- **Coverage** is the column's profile, and **age** the dominant cell's life phase. Over a heaped cell the
  coverage is the greatest heaped profile anywhere on the column's line, found from the puffs the line
  crosses and never from samples of it, so it is above zero wherever the line passes inside a puff. Where a cell stands
  in the deck it is the greater of the two.
- **A clear column** has no thickness: its top is exactly its base, at the type's condensation level, and its
  coverage, age and column optical depth are exactly zero. A consumer asks whether a column is clear by its
  coverage or its optical depth, never by a height.

No height is ever zero to mean that there is no cloud, for three reasons. Zero is a height like any other: a
layered type's base may lie [at the ground](#condensate-that-meets-the-ground-mist-fog-and-low-cloud), and
the ground may lie below zero. The [weather map](#the-weather-map) holds base and top and is read through a
filter, so a clear texel that held zero beside a cloudy one would hang cloud below the shared base along
every cloud's edge, where a clear texel that holds its base draws a thinner cloud on the same base. And a top
that fell to zero as a cell cleared would step by the height of the base, where the cell's thickness goes to
nothing smoothly.

**What steps and what does not.** Under the deck thickness follows the sheet to zero. Under a heaped cell a
column's top follows the upper extent of the locally developing crowns and returns to the condensation
height as they dissipate. So at a fixed point of the air frame the top, the thickness, the coverage and the optical depth
never step in time, and the base moves only as the type does. In space the coverage and the optical depth
never step either, because a profile is zero at its surface. The top and the thickness do, at a heap's edge:
a puff that overhangs has a height where it ends. A placed
shape's extents are its geometry, and its envelope does not scale them: its base and top stand whole at its
silhouette and from the tick its envelope leaves zero, while its optical depth and its density rise from
zero. Age changes hands when another cell becomes the dominant one.

**What a query promises.** Column optical depth is the vertical integral of the density below with nothing
eroded: every noise term at its uneroded value. In the model that is exact at every point for the deck and
[placed shapes](#placed-volumes).

Over a heaped cell the integral is **taken over the whole line and never from point samples alone**. Puffs
enter and leave a column at any height, and a sum at a fixed spacing answers zero for a column that grazes a
puff between two samples: through a 200 m puff, a chord from 501 to 549 m has an optical depth of 0.006 at
0.04 m⁻¹ and sums to nothing at 500 and 550 m, and every spacing has a shorter chord
([part XXI](#check-that-it-can-work)). So the model first finds the heights at which the column enters and
leaves the cluster's surface above the base, which for a sphere are a closed form, and integrates between
them. Its answer is **conservative**: never less than the integral of the uneroded point density up that
column, more than it by no more than a share its test states, and above zero wherever the column passes
inside a puff. How it integrates between those heights is the builder's. Where a cell stands in the deck the
integral is of the greater of the two uneroded densities at each height, taken the same way. The GPU's map evaluates
the same rule at its texel centres.

The query's column bounds the eroded **model** density integrated at that location and state, because
erosion only removes extinction. A zero column means the model has clear air at every height there.
The query answers at a point. Each GPU product samples the field on its own grid and at the states it
retains. Even in still weather a clear map texel can sit beside a cloudy one, or four clear map texels
can surround a heap sampled by the volume. [What a game may rely on](#the-weather-volume) gives the
bounds for the drawn column. Past the weather volume a heap also loses its vertical detail, and inside
the volume the two keys show it at the delayed shown tick. The [coarse density](#one-density-in-m¹) takes the
detail noise at its mean, and the Sun path's [far value](#the-suns-path-one-optical-depth-product) is
a mean transmittance.

### Time: drift at the display's time, evolution on the tick

The weather state steps on the committed tick, and the display shows each 60 Hz tick twice or more. Travel is a
function of time, so every presented frame takes it **at the display's time** `t = C − 1 + p` in ticks, where `C`
is the frame's committed tick and `p` its [display phase](../EFFECT-GRAPH/DESIGN.md#the-display-phase-wp4), which
`EFFECT-GRAPH` WP4 gives every effect. That time is the frame's **consumed target**, on the world's time, less
one tick. The consumed target is the time the frame's host observed, plus its lead of at most 50 ms toward the
moment the platform expects to show the frame, and it is a time on the host's clock. Display time is the
world's: by [the timing model](../EFFECT-GRAPH/DESIGN.md#the-timing-model) it holds none of the time the world's
clock was paused or overloaded, and it is the consumed target less one tick as plain numbers only on a world
that started at host time zero on tick 0 and has not stopped, as the V1 game's does. This module reads the tick
and the phase and no host time. Formed on the CPU in f64 from the state:

- at `p ≤ 1`, between the two committed ticks: `travel(t) = travel(C) − (1 − p) · (travel(C) − travel(C − 1))`;
- at `p > 1`, past the committed tick, `thrum-cloud-model` carries the travel forward a tick at a time. From the
  committed state it makes the **predicted ticks** `C + 1`, `C + 2` and on, each from the one before by the
  arithmetic of its own step: the wind and the time scale move toward the targets the committed state holds,
  over its response time, and the tick's travel is added. With `n` whole ticks and a part `f` in `p − 1`,
  `travel(t) = travel(C + n) + f · (travel(C + n + 1) − travel(C + n))`. It commits nothing. The phase is at
  most 50 ms of ticks past 1, so a frame makes at most 3 predicted ticks at 60 Hz, a few scalar operations
  each.

The next tick's travel carried across the whole of `p − 1` is not this rule. It is right in a steady wind and
wrong while a wind or a time scale is ramping, because each tick of a ramp travels a different distance. With
the wind at 10 m/s on its way to 40, a 10 s response and 60×, one display time two and a half ticks past the
committed tick is 35 m from tick `C` and 41 m from tick `C + 1`: a 6 m step with nothing changed. By predicted
ticks it is 43 m from both ([the check](../../../.orchestrate/evidence/CLOUDS/WP2-plan/display-travel.txt), part 1).

The interpolation alpha is not that time. It stops at the committed tick, and a consumed target usually lies
past it for part of every tick: at 60× in a 40 m/s wind WP2's first capture drifted 3.2 m and 36.8 m on alternate
frames where 20 m was due ([the reading](../../../.orchestrate/evidence/EFFECT-GRAPH/WP4-plan/README.md)). With the phase, in a
steady wind and time scale, while the world's clock runs and the phase is inside its bound, equal intervals
between consumed targets are equal steps of travel, across a tick's commit as within a tick; through a ramp
the steps follow the ramp, as **What the prediction guarantees** says below. A frame whose platform target
had expired consumes the time it was observed at, and
takes its travel there. While the clock is stopped, and until the first tick after a resume, the phase is 1 and
the travel is the committed tick's.

**What the prediction guarantees.** Past the committed tick the travel is a prediction of at most 50 ms of the
world's time, which at 60× in a 40 m/s wind is 120 m.

- **While the targets stand, it is exact.** A predicted tick is made by the step's arithmetic from the state
  the step will start from, so while the control targets and the response time the committed state holds stay
  what they were, it is the tick the step then commits, bit for bit. Two frames that show one display time
  from two committed ticks therefore take the same travel, to the f64 rounding of the last interpolation: in a
  steady wind, through a wind or a time-scale ramp, and when a ramp reaches its target inside the prediction
  (the check's part 2: 33,355 pairs at 30, 60 and 240 Hz, every one exactly equal in rational arithmetic).
- **When a target changes, the correction is the change.** A game sets a target between two commits. Frames
  before the commit predicted with the old target and frames after it hold the new one. At one display time
  the travel then moves by the travel the old targets would have made less the travel the new ones make, over
  the part of the prediction past tick `C`, and by nothing else. For a wind target, with `w` the weather
  seconds in a tick and `a = 40 · w / response` the most a tick changes the wind, that is at most
  `2 · a · w · (1 + 2 + … + n + f · (n + 1))`. At 60× with a 10 s response it is 4 m half a tick past the
  committed tick, which is as far as a 120 Hz display's lead reaches, 8 m one tick past and 48 m at the bound;
  at 1× it is 13 mm at the bound. A time scale sent from 60 to 1 in a steady 40 m/s wind moves it 2 m half a
  tick past and 22 m at the bound (the check's part 4). The game's response time sets these, and a shorter one
  makes them larger.
- **Nothing else is predicted.** No state is stepped and no product is written for it.

Travel enters a frame only through the anchors that place the air frame in the world: the trace's, the mapping of
the ground field and of the ground band that `ATMOSPHERE` reads, the overlay's, and the motion a cloud writes. What
belongs to the ground takes no travel: the [surface field](#condensate-that-meets-the-ground-mist-fog-and-low-cloud)'s
texture is anchored to the world. So a frame that shows the
same tick again moves every cloud and its shade by the wind's travel since the last frame, and rewrites no texel:
the weather map, the Sun's path and everything that evolves stay at the committed tick, as `EFFECT-GRAPH`'s state
rule requires. Evolution can stay there because it is slow: at 60× a cell changes its envelope by at most
0.44% of its range in a tick, the steepest of a 12-minute life. On a cut, a seek or a new timeline the
frame takes `travel(C)`, as it does when the phase is exactly 1 because the clock is not interpolating: a
pause, an overload or a capture frame.

### One density, in m⁻¹

Every consumer (the view, the Sun's path, the sky overlay, the CPU reference) evaluates one density function:

`σ(point) = σ_type · erode(profile(point), noise(point))`

The **profile** is the field's interior gradient at the point, from 0 at a cloud's surface to 1 in its core.
For heaped cells it is the [heaped profile](#one-weather-field-in-the-air-frame), each cluster's interior
depth in metres on every side with its cell's strength in it, and takes no vertical profile: its surface is
the cluster's above, beside and below. For the deck it is the
deck's own coverage times the type's vertical profile over the deck's own thickness, and never over the
height of a puff that stands in it. Each condensate's density is made from its own profile, and where a
cell stands in the deck a point takes the greater of the two densities. A heaped cell
too far for its cluster to be held is read in a **column form**, which
[the weather volume](#the-weather-volume) defines: it keeps the column's optical depth.

The profile is held against the **shape noise**, a billow field in the air frame: a few octaves of
round lobes with sharp creases between them, as inverted cellular noise gives them and the Perlin-Worley
noise of shipped clouds has them. Its coarsest lobe is about as wide as a small puff
and each octave is two to three times finer. The threshold it sets spans the profile's whole range short
of the core, so a puff's interior stays solid and its surface moves in by up to most of the fade length:
lobes on a puff, and smaller lobes on those. A finer detail noise erodes only the edge. Noise can remove
extinction and never add it beyond the column's bound: any shaping of the eroded value is one rising function
applied to the uneroded profile alike. As a cluster rises through fixed noise, and as a dying cell's
strength falls under it, billows appear and dissolve as structure and nothing slides.

**Heaped density is one function of one number.** With `H` the heaped profile at a point and `t` the
threshold the noise sets there:

`σ_heaped(point) = σ_type · firm((H − t) / (1 − t))`, its argument held between 0 and 1

`firm` is the firm edge's curve below: it rises, it is concave, and it takes 0 to 0 and 1 to 1. The
threshold comes from the noise at the point alone, and never from a cell: not its age, its strength or its
identity. With nothing eroded `t` is 0 and the density is `σ_type · firm(H)`, which is what a query
integrates up a column. The full and the coarse density differ only in `t`. Because the function rises with
`H`, it passes through the greatest: the greatest of the cells' densities at a point is the density of
their greatest profile. So two points with the same heaped profile and the same noise have the same density
at every threshold, whatever cells gave it, and a reader that holds `H` holds all the field has there.
[The weather volume](#the-weather-volume) rests on that. The order matters. In units of the type's
extinction, with `firm` a 0.6 power, a rule that eroded a cell's own profile and then scaled it by the
strength would give a half-strength core and a full-strength rim of profile 0.315 the same uneroded 0.5,
and at a threshold of 0.4 leave the first at 0.5 and clear the second: one number could not tell them
apart. Under this rule the first has a heaped profile of 0.5 and the second of 0.315, their uneroded
densities are 0.66 and 0.5, and at that threshold they are 0.34 and nothing
([part XXIV](#check-that-it-can-work)).

Two things hold of a heaped cell's erosion, from the form's first stills
([part XXIII](#check-that-it-can-work)), where an erosion without them drew every puff as a smooth ball.
**The threshold has lobes at two scales:** the shape noise's, about as wide as a small puff, and a
**finer term** about a quarter of that size and smaller, which carries about a quarter of the threshold.
**And the eroded surface is firm:** past the threshold the density rises to the type's steeply, as a
concave function of the depth past it, and never in proportion to the profile, which lays a soft skin a
fade length deep over every puff. That function is `firm`, the one rising function of the rule above: it
shapes the uneroded profile too, so the column's optical depth is the integral of the shaped profile and
still bounds every eroded density. A density in m⁻¹ is what a column integrates, so it is also what
[two keys are blended in](#the-weather-volume), and never the profile under the curve. The coarse density takes the finer term at its mean, as it takes the
detail noise. Where the finer term comes from is the builder's: the stills read the shape volume a second
time, 4.3 times finer, and a detail volume made of billows is the other way. It costs the full density no
more than one read a sample beyond today's, WP24.5's and WP17.5's records carry what it does cost, and it
changes no erosion but a heaped cell's: the deck's and a placed shape's are as they passed.

**The deck's erosion is the deck's own.** The deck's full and coarse density at a point are made from the
deck's own column and the noise at the point, and from nothing a heaped cell gives. They are what WP7
passed: the sheet's erosion and, under a broken type, the cut that parts the sheet into banks at their own
heights and opens clear gaps between them. That cut reads a point's height as a share of the deck's own
thickness, as the deck's vertical profile does, and never of a column that a puff has raised. So in a
column with no heaped cloud in it the full and the coarse density are the same at every height whichever
heaped form a profile names, zero in a gap included, and a deck under a puff is the deck it would be with
no cell over it. A puff form whose deck left the cut out filled the gaps of the valley's broken sky
([WP23's review](../../../.orchestrate/evidence/CLOUDS/WP23-review.md)): at X/Z (−6400, −5600), 332.8 m
over the base at tick zero, the uneroded density is 0.0252 m⁻¹ and the full and the coarse density are
zero, and that build gave 0.0252 m⁻¹ for both. WP23.3 holds it.

Each noise is one tiling volume, generated on the GPU at preparation from the same integer hash on every
target, and costs a sample one read, where octaves of lobes computed at the sample would each cost a
neighbourhood of lattice sites. The volume's texels are the noise's definition: the model computes the same
texels from the hash and interpolates them as the sampler does, so the GPU and the model read one function. A
volume is read at a mip chosen from the sample's footprint, so a far ray reads an average, not aliased detail,
and keeps every lobe wider than its footprint. A volume repeats, at a period longer than a puff. The
cluster is what makes each cloud its own, so it is made from the hash and never repeats.

**Full and coarse.** The function is evaluated two ways, which differ only in the detail term. The **full
density** reads the detail noise; the view march and its local light samples use it. The **coarse density**
takes the detail noise at its mean, a constant of the profile, so it erodes an edge by the average amount and
reads no detail texture; the Sun's path and the sky overlay use it. It is what the full density tends to as a
sample's footprint grows past the detail noise, and the Sun path's columns are wider than that. Nothing else
differs: over a [placed cell](#placed-volumes) both read the same forms with the same weights, the lent slab
included. The model evaluates both in f64, and each consumer is held to the reference for the density it uses.

Coefficients from different condensate add before attenuation. Two forms of the same condensate (the volume form
and the column form of one [placed cell](#placed-volumes)) are blended with weights that sum to one. Nothing is
darkened twice and no density is divided by a count.

### The weather map

The GPU reads the field through a **weather map**: a few world-anchored wrapping levels in the air frame, whose
texel doubles or quadruples outward to the horizon. A texel holds the field's column (base, top, coverage,
column optical depth, type), a clear one with its top at its base, and, apart from it, two presentation
values: the slot of at most one placed shape and the weight of its volume form. Compute passes in `simulate`
evaluate the same cell, puff and deck rules as the CPU. Because the map lives in
the air frame, wind costs nothing: only evolution and the camera's movement through the air need new texels, so
the map is refreshed in parts.

**The procedural column is held apart, by condensate.** A column can hold two condensates of the weather's
own, the deck and a heaped cell, and its top and its coverage may be the cell's while the cloud low in it is
the deck's: under a broken sky a tall puff stands over a shallow deck. One column for both cannot draw that.
The deck's vertical profile over the combined height fills the air above the deck, and the puff alone leaves
the deck out. So beside the field's column a texel holds four values of the **procedural column**, which is
the column of cells and the deck with no placed shape in it: the deck's own thickness and coverage, the
heaped cells' own top, and the **heaped part** of its optical depth, which is the procedural column's
optical depth less the deck's own and is never below zero. The model gives the map's passes and its check
the same four values; a game's query is unchanged. Every reader draws the deck from the deck's own column at
every distance and takes the greater of its density and the heaped one at each point, as the model does:
near the camera the heaped density is made from [the weather volume](#the-weather-volume)'s heaped profile,
and past it WP24 uses the column form. The [WP17 candidate](#form-selected-from-shipped-skies) samples the heaped formations in their own coordinates.

**A placed shape is in neither.** The field's column, which a game reads, adds a
[placed shape's](#placed-volumes) footprint to the weather's, and its base and top may be the shape's. The
shape's own reader draws that footprint, in its volume form or its column form. So the heaped part is never
made from the field's column, and the column form is never spread to the field's base and top, or a shape
would be drawn twice. With coverage at zero and one directed shape whose footprint has an optical depth of 1
at a point, the field's column there is 1 and the procedural column is clear. The heaped part is zero, the
column form draws nothing on either side of the volume's edge, and the shape's reader draws its 1. A heaped
part made from the field's column would be 1 too, and past the volume the sky would draw 2
([part XXII](#check-that-it-can-work)). In a column that holds a shape, a heaped cell and the deck, each
is drawn once: the deck from its own column, the cell from the volume or from the heaped part, joined with
the deck by the greater, and the shape's coefficient [added](#one-density-in-m¹) to theirs.

**Stepping across empty air.** A ray skips only air that the texels it would have read there call empty, so
every skip is bounded by the product the march draws from. For the deck, a heaped cell's column form and a
placed column that is the map: a coarse level holds the tallest top among a region's texels and the texels
its filter reaches from them, and the region is empty of those where that top is no higher than the base.
For heaped cloud inside the weather volume it is the volume: a coarse level of the volume holds the greatest
profile among a block's voxels, the voxels the filter reaches from them, as each part's
[apron](#the-weather-volume) holds them, and both keys, and the block is empty where that is zero. Inside the volume's reach a ray skips a region only where both call it empty, and
no reader asks the map's column whether to read the volume. The map cannot answer that. At 15 km the first
profile has 320 m map texels and 100 m voxels, and a heap of 150 m radius centred between four map centres
is 226 m from each: every one of them is clear, which is the query's right answer there, and the heap holds
a voxel's centre ([part XXI](#check-that-it-can-work)). A march that reads the volume at every step inside
its reach, and skips by the map only past it, meets the rule too. Which of the two a march does is the
builder's.

**Every level holds the query's column.** On each level a texel holds the field's column at its own centre:
the point query's answer there, puffs and their rise included. It is never an average over the texel, and
never a column made by a rule the query does not have. So a centre the query calls clear is stored clear, a
centre it calls cloudy is stored with its thickness and its optical depth, and the map's check compares the
two at the centre on every level, the deck's own column with them. What is drawn between centres is the filter's, as
[what a query promises](#one-weather-field-in-the-air-frame) says.

A level whose texel is wider than a puff, as the first profile's 1,600 m level is, samples heaps it cannot
resolve. It holds the columns its centres land on and misses the rest, and the filter joins what it holds
into broader heaps than the near levels draw, carved by the same shape noise. Three things make that sound.
[Part XVIII](#check-that-it-can-work) measured them for turrets, and WP24's map test holds the first two for
puffs:

- **It keeps the sky's amount.** Over 96 km of the fair sky under turrets the far centres were cloudy at
  0.131 of points where the field was at 0.128, and the mean thickness was 99 m in both.
- **It does not flicker.** A level moves by whole texels, so a centre is a fixed point of the air frame, and
  there the field is continuous in weather time: a far texel's column rises and falls smoothly.
- **One rule serves every texel.** A share standing in for the heaps a level cannot resolve does not: of
  the review's two far texels, one needs a share of at most 0.42 to stay clear and the other more than 0.75
  to keep any cloud.

What the sample changes is a far cloud's heaps: the far level draws fewer and broader heaps, and they change
where a cloud drifts from one level into the next. WP17.3 judges both again at the horizon, and
[the second risk](#risks) gives the fixes.

**The map holds nothing of the ground.** With ground condensate a texel also holds each ground row's **air
factors**, and only those: its extent and the cut of its noise. A row's
[world factors](#condensate-that-meets-the-ground-mist-fog-and-low-cloud), its height over the surface, its datum
and its shore, are read from the surface texture at the sample's own world point, and the density multiplies the
two there. So wind still costs nothing, and no texel that drifts holds a shoreline or a height.

**Age.** Each part of the map holds the field at the tick it was last written, and the map keeps that tick for
each part. The cadence is a bound on a part's age in **weather time** and in the camera's travel through the
air, never in frames: half a second of weather in the first profile, which is 2 Hz at 1× and the whole map
every frame at 60×. The Sun's path is bounded the same way, level by level. So a time-lapse refreshes more each
frame and replaces no texel with one further on in the weather than real time would.
[The weather volume](#the-weather-volume) is too large for that bound and keeps its own.

The GPU column matches the CPU evaluator at texel centres, on every level, at the tick each part was written, within a tolerance
that WP2 measured and its test states; that no part is older than its bound is asserted apart from it.

### The weather volume

A column says how much cloud stands over a point and between which heights. It cannot say where in the column
the cloud lies, and a cluster of puffs overhangs. So near the camera the GPU reads a heaped cell's profile
from a **weather volume**: a few world-anchored wrapping levels of voxels in the air frame, beside the map's
and built like them, whose voxel doubles outward. A voxel holds the
[heaped profile](#one-weather-field-in-the-air-frame) at its own centre: the model's one number there, with
puffs, rise, each cell's strength and overlapping cells in it, before any erosion and before the firm
edge's curve, and never an average over the voxel. That number is all
[a heaped cell's density](#one-density-in-m¹) takes from the field. So a reader that has it, and the noise
at its own sample, has the model's full and coarse density there, eroded or not, in a part-strength cell
and where cells overlap as in a lone cell's core.
It holds nothing of the deck, the ground or a placed shape, which keep their own forms. Like the map it lives
in the air frame, so wind costs nothing.

- **One published pair for the whole volume (WP17).** Every part on both levels reads the same two
  committed weather snapshots, `A` and `B`, with one weight. An interval's writes use a third,
  unpublished key. Freeze its tick, weather time and parameters when taking the snapshot. Fill it in
  parts from that snapshot, including the aprons. Publish the new pair `B, next` together on submission
  only after the whole key is complete and the previous blend has reached `B`. The shared endpoint
  makes the handover continuous. Filling a neighbour early or abandoning a recording changes nothing
  a reader sees. The public point query continues to answer at the committed state.
- **One shown tick.** The presentation delay `K` is 30 committed ticks in the first profile. At committed
  tick `C`, after the last reset at `R`, the shown tick is `S = max(C − K, R)`. Regular key spacing
  is `H = K/2`, or 15 committed ticks between snapshots. Spread each fill over those 15 ticks.
  After a reset at 0, freeze tick 15, finish filling it by 30, then show 0 through 15 while filling
  tick 30. At 45 rotate to 15 and 30. The weight toward `B` is `(S − A)/(B − A)` clamped to [0,1],
  or zero for identical keys. At `C = 52` the shown tick is 22, the weight toward 30 is 7/15, and
  the two retained states are 37 and 22 committed ticks old. At 60× those ages are 37 and 22
  weather seconds.
- **A reader filters the profile, makes a density from each key, and blends the two densities.** In that
  order. At its sample it takes each key's heaped profile through the volume's filter in space. From each
  it makes that key's density by [the one function](#one-density-in-m¹), with the threshold of the noise
  at the sample, which is read once. Then it blends the two densities by the common weight. The filter
  works on the profile because a profile is close to linear in distance, which a linear filter keeps,
  where the curve's steep rise from a surface is what it would flatten: midway between a voxel's centre on
  a surface and the next, 50 m inside it, the model's uneroded density is 0.225 of the type's, which the
  filtered profile gives and a filter of the two centres' densities makes 0.171. The blend works on the density because a
  density is what a column integrates. At every point the reader's density, eroded or not, is then a
  straight line between the two keys' densities there, which at a voxel's centre are the model's. So its
  integral up a column is the same line between two columns, and [the bound](#the-weather-volume) below
  follows. Blending the two profiles and
  shaping the blend is not this rule, because the curve is concave and gives more. A layer that holds a
  full core at one key and clear air at the other has 0.5 of the core's density halfway between them, and
  a 0.6 power of the blended profile makes it 0.66: 32% over the blend of the two keys' optical depths, at
  voxel centres, with nothing eroded and no deck ([part XXIV](#check-that-it-can-work)). The order costs
  the function's arithmetic twice a sample and no read more.
- **Filtering at a face.** Keep each part's one-voxel apron for spatial filtering. At a common key an
  apron and the neighbour it copies evaluate the same air-frame centre at the same snapshot. Both
  sides therefore reconstruct the same limiting density at their face. In a level handover band,
  blend the two reconstructed densities with a weight constant up the column.
- **Reset, travel and missed ticks.** On the first frame, cut, seek, backward tick, new timeline or
  replaced device, discard pending work and seed the published pair together at the reset tick.
  As the window wraps, fill entering voxels and aprons at the two published states and at the pending
  state wherever that key was already filled. A key must cover the current window before publication.
  When ticks arrive together, use the actual received snapshots and their ticks. Catch up due parts
  from the retained snapshot. If a hitch carries the shown tick beyond it, complete the bracketing
  pair using the last retained and newly received states before drawing. This may cost a whole fill
  on recovery. Never stamp a missed tick onto the current weather. A retry sees only submitted keys.
- **Regression coverage.** In the existing small volume and Chrome state tests, replace WP24's
  stagger-specific expectations with a partially filled key kept out of both readers, then a complete
  rotation at a shared endpoint. Compare both sides of a face with the model at the reported keys
  and weight through a ramp, an entering strip, batched ticks and device recovery. Retain the
  spatial filter, density-after-filter, column-bound and shade-only controls.
- **How far a cloud moves between keys.** At 60× the old 30-tick spacing could separate the two
  surfaces of a rising cloud by 465 m against a 300 m fade length. The shared pair halves the regular
  spacing. WP17.8 inspects the rendered edges as crowns develop and the margins dissipate.
- **Who reads it.** The one density function, and so every consumer: the view march and its local light
  samples, the Sun's path, the sky overlay and the medium coefficients. Inside the volume a heaped cell's
  profile is the volume's, read through its filter at every point of its reach, whatever the map's column
  says there ([stepping across empty air](#the-weather-map)).
- **The far column form.** WP24 spreads the heaped optical depth from the condensation level to the
  highest puff with the type's vertical profile. Its integral is right, but under an elevated puff it
  fills clear air down to the base. The first WP17 trials carried the puff chords into the [distant heaped density](#distant-heaped-density).
  Both reconstructions supply the same quantities to the band and its consumers.
  The column bounds and map-state examples below describe those column recipes. For the WP17 candidate, the far heaped field uses local texture samples at the same keys as the near volume, as specified in [Form selected from shipped skies](#form-selected-from-shipped-skies).
- **The band between them.** The density a reader makes from the volume's profile and the column form's
  density are two forms of one condensate, blended across a band inside the volume's edge with weights that
  sum to one. The blend is of the two densities, as the two keys' is, and never of the profile with
  anything under the curve, so [the bound](#the-weather-volume) below holds in the band too. The weight is
  a function of the column alone, the same at every height.
- **The states the drawn sky holds.** A query answers for the committed state. No GPU product holds
  that state for long. A part of the map holds the state it was last written from, `M`, which
  [its age](#the-weather-map) bounds. The whole volume shows states `A` and `B` with common weight `w`.
  Each contributing map texel supplies the deck at its own `M`. The column recipes also take their
  far heaped part from that map state. The local-volume candidate takes it from `A` and `B` at all
  distances. A placed shape is drawn by [its own reader](#placed-volumes). Inside the volume the heaped
  profile comes from the published pair, including at a face. The map has no apron: where
  the texels its filter reads lie in two parts of the map, each is drawn at its own part's state, and the
  two states are within the map's age bound of each other. They are joined as the model
  joins them: the deck's density and the heaped one by the greater at each point, whichever form or blend
  gives the heaped one, and a shape's coefficient added. Every reader draws from those products alone. None
  scales or gates what it reads by the committed state or by the map's column, so the view, the Sun's
  path, the overlay and the medium coefficients show one sky and its own shade, and a heap that
  [every map centre misses](#the-weather-map) still draws where the volume samples it.
- **What bounds the drawn column.** Erosion can only reduce the density reconstructed from each product.
  For the deck the reader uses the filtered deck column. A placed shape contributes once, through its
  own volume or footprint and the weights of its [two forms](#placed-volumes). For a heap the source
  depends on where the column lies.
  - Past the weather volume, the uneroded column form integrates to the map's heaped part. At a texel
    centre that is the model's heaped part at that texel's state. Between centres it is the bilinear
    blend of those parts, each at its own state. On a 1,600 m grid put a lone 300 m radius puff at one
    centre and clear air at the next. At 400 m toward the clear centre the query is clear, but the
    column form draws three quarters of the first centre's heaped part (WP24.7).
  - Inside the volume, each key holds the model's heaped profile at its voxel centres, including the
    apron at the same published tick. At each height the reader filters those profiles in space,
    makes an uneroded density for each key, then blends the densities by the common weight. Integrating
    that density gives the heaped bound there. At 15 km a 150 m radius heap midway between four map
    centres spaced 320 m apart lies 226 m from each centre. All four columns are clear, yet a voxel
    on the 100 m grid samples the heap. The view and the Sun path both draw from that voxel (WP24.6 case 3).
  - Across a transition band the heaped contribution is the band's blend of the two reconstructions.
    At the outer edge these are the volume and the map. Between volume levels each level supplies
    its own voxels at the common keys and weight. The band weight is constant up the column.

  For the whole column take the greater of the reconstructed deck and heaped densities at each height,
  integrate, and add the placed contribution. Inside the volume, form that uneroded sum separately for
  keys `A` and `B`, using the same reconstructed deck and placed contribution for both. Their weighted
  sum bounds the drawn column because taking the greater with the deck after blending the two heaped
  densities gives at most the blend of their separate greaters. At a map centre the deck has one state
  `M`. Writing `τ(M, X)` for the sum with that deck and the heap reconstructed from volume key `X`,
  the **column of two states** bound there is `(1 − w) · τ(M, A) + w · τ(M, B)`. In a band the
  same argument applies to its two bounds. For the far column form, the sum is at most the deck's column
  plus the filtered heaped part and the placed column. With no deck and nothing eroded, the heaped
  part and the placed column add exactly. The WP24.6 probes allow for finite sampling where they
  compare to the model. A map filter gives no bound on a heap supplied by the volume.
- **Through a preset change.** In still weather the keys agree in time and each spatial filter still
  applies. After a ramp ends, every map texel samples the new weather within the map's age bound. On
  regular ticks both published keys sample the settled weather within `K + H` committed ticks (45 in
  the first profile, or 0.75 seconds of play).
  Under the game's 5 s response at 60×, a change from fair to clear takes coverage through 0.50, 0.30,
  0.10 and 0 on four ticks. On the third the query is clear over a mature puff and so is the map,
  while both published keys can still hold the puff. The view and the Sun path draw it and its shade.
  The heap thins as the shared blend advances to a clear key.
  At a map centre a change from fair to overcast draws the new deck from `M` under the old puff from `A` and `B`.
  The column is bounded by the weighted blend of `τ(M, A)` and `τ(M, B)`,
  which is at most the deck's column and the puff's together
  ([part XXII](#check-that-it-can-work)).
- **What a game may rely on.** Its query is exact for the state it gives, with no lag, and a server needs
  nothing else. A volume key at tick `X` has age `C − X`. On regular submissions the older key
  trails the shown tick by at most one key spacing, so its age is at most the presentation delay plus
  that spacing. After missed ticks the actual bracket can be wider. Use the ages of the reported
  keys through recovery. A pre-hitch key ceases to contribute when the shown tick reaches its
  post-hitch endpoint. For a clear-air test spanning time, include the weather times of both volume
  keys and every contributing map row back to its own refresh, within [the map's bound](#the-weather-map).
  Once weather has held steady across that span, those grids all sample the settled weather.
- **When a column is drawn clear.** If every contributing sample is clear at the state used, the drawn
  column is clear. This includes the map texels at their respective row states, the volume voxels and
  apron at both key states, the candidate's local texture footprints at those keys, both active
  representations in a band, and a placed shape's contributing samples.
  A sufficient test over the retained time span covers the union of these filter footprints, following
  each column in the air frame with that tick's wind travel. For bilinear sampling the centres lie within
  one spacing **on each horizontal axis of the sampled grid**. On the far map that is up to 1,600 m on
  each axis. At (240, 240) the centre at (1600, 1600) contributes 0.0225 even though the edge of a
  300 m radius puff there is over 1,600 m away. The map-column recipe can miss a far puff between
  centres. The candidate's heaped amount follows the [local footprint and blend](#form-selected-from-shipped-skies).
- **What the effect reports.** For a world point the effect reports the containing volume part's key
  states and weight, and the state `M` of the map part holding the point's own texel. In a level band
  it reports each level's values and the band weight. The volume keys apply to every voxel its filter
  reads, including the part's apron. The map state identifies the map contribution at a texel centre.
  Between centres in still weather the caller can filter the neighbouring model columns at that same
  state. During a ramp the neighbouring rows can have different ages. The reported `M` then
  identifies the state of the point's own row. Reproducing the blend would also need the neighbouring
  rows' states and the spatial weights. This report is for presentation code and tests. Simulation queries the model at
  the committed state.
- **It belongs to the weather, not to the sky.** The Sun's path integrates it. A scene with Shade and no
  visible sky holds it, and its ground field is the same bytes as with the sky drawn.
- **Its size.** Its reach, voxel sizes, presentation delay and regular key spacing are profile constants, outside the
  [governor controls](#recipes-limits-and-knobs). The first profile starts
  from 50 m voxels to about 12 km and 100 m voxels to about 25 km, over the heaped type's depth: about
  72 MiB for two published keys at one byte per voxel per key, before aprons. WP17 adds one staging key. The first profile keeps its
  aprons to 13% of the voxels, which a footprint 32 columns square or a slab 16 wide meets. A byte holds
  the heaped profile in steps of 1/255. The curve is steepest just
  inside an eroded surface, so there half a step is up to 0.07 of the type's extinction under the deepest
  threshold, 0.85, and 0.03 under one of 0.4. A test that compares eroded densities at voxel centres
  states a tolerance that allows for it, or takes its centres clear of an eroded surface.
  At 12 km a 50 m voxel is 7 pixels of a 2560×1440 frame, and a profile changes over a fade length of 300 m,
  so the filter draws the cluster and the noise draws everything finer.
- **What fills it.** Compute passes in `simulate` evaluate the model's rule at the voxel centres of the
  parts whose turn it is, their aprons included. Whether a pass makes a cell's puffs from the hash or reads a list the model made
  for each live cell, and how it passes over a part no live cell stands in, are the builder's choice. The
  check is each key's voxel centres against the model's heaped profile at that key's key tick, at a
  tolerance the test states.

The map still holds every column to the horizon. It is what a game's query is checked against, it steps a ray
across the air its own texels call empty, and it draws the deck and the column form.

### WP17 cloud form

**Would this cloudscape pass in a shipped high-end game, seen in motion from the valley floor?**
Answer on the unmarked player view at normal speed before opening a crop or a diagnostic channel.
The answer for both branched clusters was no. In the second Metal pan, frame 92 has a fork at the
left and a connected crown at the right. In the fair sunset several bright rims enclose nearly
uniform peach interiors. The 2 m away view has straight-ended banks on Metal and Chrome. Commit
`49fe6e26a` introduced a leader with satellite stacks and the distant vertical profile.
`0247e3442`, 79 seconds later, changed nine lines of counts, radii and placement within those stacks.
`7110ef734` is the unmerged diagnostic baseline. The original T2 spools are in
`tmp/clouds-wp17/revised/` in the clouds worktree. [Views, manifests and timings](../../../.orchestrate/evidence/CLOUDS/WP17/revised/README.md).

#### Diagnosis before the next candidate (WP17.10)

The [completed diagnostic record](../../../.orchestrate/evidence/CLOUDS/WP17/diagnosis/README.md) holds these pairs and their original predictions on `7110ef734`. Use it for replay when checking the new candidate.

Reproduce the three defects on that baseline. Use the saved pan subject, held backlit crown and
away bank at 2 m and 40 m. For each pair freeze the camera, seed/site/generation, weather and
published keys, air-frame travel, solar direction, exposure, sample positions, extents and history
warm-up. Start both arms from the same replay state. Keep the unmarked frames and native crops.
On a separate copy locate the same rays, distances, contributing cells, map texels, levels and
blend weights. Record the actual changed input with each arm. Diagnostic substitutions can run
slowly over the selected rays. They must leave the subject visible in both arms.

| Suspect | Matched intervention and deciding observation |
|---|---|
| Density representation or volume sampling | At the fork, bypass the volume and march the committed model directly at the volume's two recorded source states, applying the same key blend and erosion. Compare unlit opacity with the ordinary volume read on the same rays. If the fork survives, isolate the tagged cell, switch its satellite stacks off and back on with the leader present, and identify which stacks or overlapping cells make the two tips and the cleft. If the source has a connected crown and the volume loses its shoulder, compare the relevant level's point and filtered reads against the source through the cleft. Record the first stage that splits it. |
| Horizontal map filtering | On far-only rays through the face and adjacent sky, compare the production taps with the same eight-interval profile built at each ray sample's horizontal position and source state. Keep the level, sample heights and production far erosion fixed. Does bypassing the horizontal footprint remove the face? |
| Vertical reconstruction | With horizontal taps bypassed, compare the eight-interval reconstruction with the source extinction it represents, sampled directly at the same positions and state. Read both before erosion with the same deck contribution and composition. Locate any source gap filled by reconstruction and compare optical depth along the marked rays. Then pass each arm through the same production far erosion with identical noise and render those rays again. Attribute the visible face to a lost gap only if restoring the gap changes the face as predicted. If the uneroded profiles agree there, a difference between the far and full-model erosion functions cannot establish a vertical loss. |
| Near/far handover | On the rays through the bank, switch just the segment in the actual overlap between normal weights, forced volume-only and forced map-only. Keep the rest of the ray, the map inputs and the two endpoint fields fixed. Repeat the normal and map arms with the horizontal bypass above. Compare optical depth along rays through the bank and adjacent sky, and mark where the blend changes. A face present on the map endpoint can carry through the blend. A face introduced only by mixing two individually clean endpoints implicates the handover. Record both contributors when the crossed controls show an interaction. A bank outside the blend has zero handover contribution there. |
| Backlit relief | Hold the density samples, view transmittance and exposure fixed. Compare production direct light with a resolved march to the same Sun through the same density, holding ambient and multiple scattering fixed. Then switch the diffuse/multiple-scattering fill off and back on with the direct term fixed. On the rim, illuminated shoulder and shaded core record opacity, Sun optical depth and pre-exposure radiance. These pairs distinguish missing self-shadow, fill that erases it, and a source with too little depth variation. If contrast or shape survives in the fresh trace, compare history off/on and pre/post display mapping to locate the actual loss. |

Before changing production form, save the diagnosis under `.orchestrate/evidence/CLOUDS/WP17/diagnosis/`
with its date, diagnostic checkpoint, replay inputs and paired frames. Give **one row per observed defect** naming its first causal stage, any demonstrated
interaction, the decisive on/off pair and the counterfactual that rules out its nearest rival.
For the far bank identify which of the horizontal footprint, vertical profile, erosion and blend
creates the visible face, changes it or carries it through. For each row record the predicted repair on those same rays. A second reader must be able to replay the pair and
recover the attribution. If a pair removes the entire cloud, changes two inputs together or leaves
two explanations standing, refine the control. If still unresolved, return the conflicting views
for replanning before making a candidate.

#### Form selected from shipped skies

**Starting evidence.** Retain WP17.10 at `7110ef734`, including its ordered-air reference. The
connected plume closed the fork, and shared Sun-path visibility restored a recessed core at fixed
exposure. The plume still failed the noon pan on Metal and Chrome. Its source actually occupies
the old face ray at 56.8 km, while the full CPU erosion leaves nearby rays clear that the GPU map
fills. Bypassing the 640 m level still shows the face. The original 1,600 m footprint diagnosis
holds on its recorded checkpoint. The later controls leave the cause of individual new faces open.
This was the starting point for the first local-volume trial. [Builder handoff](../../../.orchestrate/evidence/CLOUDS/WP17-handoff.md) · [Matched diagnosis](../../../.orchestrate/evidence/CLOUDS/WP17/diagnosis/README.md) · [Plume controls and timings](../../../.orchestrate/evidence/CLOUDS/WP17/candidate/README.md).

| Published work | What the authors demonstrated | Decision for the valley |
|---|---|---|
| Horizon Forbidden West and Burning Shores | Schneider's 2022 talk describes the original Nubis renderer rotating fresh samples through 4×4 blocks and reconstructing 1080p from 480×270 fresh rays. Nubis³ uses freeform voxels, distance bounds for empty-space skipping and accelerated light sampling. From the ground those volumes form the distant sky. | Retain 3D density through the silhouette. Use a conservative bound to skip work and spread fresh view rays across submissions. [Forbidden West, slide 40](https://media.gdcvault.com/GDC%2B2022/Speaker%2BSlides/TheReal-timeVolumetricSuperstormsOfHorizonForbiddenWest_Schneider_Andrew.pdf#page=40) · [Guerrilla, Nubis³](https://www.guerrilla-games.com/read/nubis-cubed) |
| Microsoft Flight Simulator | Asobo describes layered weather inputs controlling coverage, scatter and density, with additional shape from a 3D texture. The developers distinguish the spatial resolution of weather data from the detail visible within a formation. | Use weather to place and evolve banks across the horizon. Sample their internal form at the ray position. Asobo's account supplies no verified per-pass 120 Hz budget or reconstruction cadence. [Asobo weather Q&A](https://forums.flightsimulator.com/t/live-dev-q-a-march-2nd-2022/503504) |
| Red Dead Redemption 2 | Bauer's slides 14–18 build cloud shape from placement, a height profile and displaced 3D noise. Slides 49–57 march beyond the near frustum volume, refine steps on cloud entry, reconstruct half-resolution results over four frames, use scene depth at edges and time-slice shadows. The reported PS4 raymarch and reconstruction cost 1.31 and 0.232 ms in the measured scene. | Keep far march and lighting work proportional to occupied volume and projected detail. Carry depth through reconstruction to protect mountain silhouettes. [Rockstar, SIGGRAPH slides 14–18 and 49–57](https://advances.realtimerendering.com/s2019/slides_public_release.pptx?download=1) |
| Recent real-time work | Sucker Punch stores visible depth moments with cloud opacity to obscure distant peaks and casts shadows from light space. Muth's 2026 WebGPU implementation jitters a half-resolution trace and variance-clips reprojected history before compositing premultiplied light and transmittance. | Carry cloud depth and transport through the low-resolution pass. Use the existing shared Sun-path product for lighting. Keep Thrum's exact surface stops where cloud intersects geometry. [Ghost of Yōtei](https://blog.playstation.com/2025/10/23/ghost-of-yotei-tech-deep-dive/) · [Muth, §3.4.9](https://www.cg.tuwien.ac.at/research/publications/2026/muth-2026-clouds/muth-2026-clouds-thesis.pdf) |

Olajos, Doggett and Goswami's 2026 mesh-based neural renderer also removes the cost of marching.
Its thickness estimate spans the first and last surfaces along a ray, which the authors show can
misrepresent separated volumes. The valley needs the clear interval between two banks for both
view and Sun rays. This is why the candidate keeps density at depth. [Paper, §5.1](https://www.diva-portal.org/smash/get/diva2%3A2091314/FULLTEXT01.pdf).

**Why the first local-volume sky still looked arranged.** In the seed-39 fair pan, the close crown
has a lit shoulder and a recessed flank. Halfway through the turn a narrow tower points above the
rest. By the end, small complete silhouettes sit side by side across the ridge. In the held sunset,
even the small cloud immediately below the large central core has horizontal light stripes.
The same features are visible from both backends. Compare the submitted views at
`trial/clouds-wp26@3fab013c8`. [Clips and replay inputs](../../../.orchestrate/evidence/CLOUDS/WP26/README.md)

- **Distribution.** In the trial’s `Field::cell` and `visit_heaped_generations`, fair coverage
  selects generations against independent thresholds at jittered sites on a 4.6 km lattice.
  In this earlier trial, age translated each body through the common base. WP37 replaces that motion. Neighbours have no shared
  region of strong growth or clearing. Increasing the global coverage admits more of the same
  objects all around the viewer.
- **Shape and connection.** The four 17³ profiles in `bake_plumes.py` each taper one rising spine
  above a shorter shoulder. Counting nonzero voxels in their baked horizontal slices gives
  71–79 at layer 8, 8–14 at layer 14, and at most one at layer 15. Turning those volumes around
  preserves that taper. Each footprint is cropped inside its site's radius, itself capped at
  0.65 lattice pitches. Taking the maximum can join occupied neighbours only where their
  supports already meet. Erosion can open a gap or trim a tip, but cannot grow a shared base
  through empty air. This accounts for the family resemblance seen along the ridge.
- **Core light.** The trial's sparse path uses a height-sampled Sun window. At grazing angles
  `cloud_sparse_sun` replaces the first part of that path through local density for views facing
  the Sun. Its weight fades between 10 and 16 km and also fades off axis. The cache-only and
  corrected images isolate a lighting loss on the two central bodies. The pair leaves the
  cause of the surviving lower stripes open. On a striped ray hold opacity, exposure and weather
  fixed and substitute resolved density-to-Sun for the cached depth. If the stripe survives,
  compare unlit opacity, then direct-only and diffuse fill on the same ray. Fix the first term
  carrying the stripe. [Held sunset comparison](../../../.orchestrate/evidence/CLOUDS/WP26/lighting-control/)

**Form and light for the replacement (WP26).** Give the procedural weather two scales the player
can distinguish while turning. Broad clearings separate groups of cumulus. Within a group,
unequal crowns share a lower mass, with occasional detached tufts where growth weakens.
In Guerrilla's island gameplay view (slide 188, lower left), blue sky separates the banks while
several bright crowns rise from the same shaded body. Nubis Evolved combines regional influence
with procedural cloudscapes and shapes density with coverage and a vertical profile. Burning
Shores uses freeform volumes and amortises integrated sunlight through their density. Use the
regional distribution from the former and the 3D form and lighting from the latter in the valley’s
existing local-volume renderer. [Nubis Evolved, regional influence](https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-NubisEvolved-NoVideos.pdf#page=77)
· [Nubis³, light sampling](https://d3d3g8mu99pzk9.cloudfront.net/AndrewSchneider/Nubis%20Cubed.pdf#page=157)
· [Ground-level gameplay views](https://d3d3g8mu99pzk9.cloudfront.net/AndrewSchneider/Nubis%20Cubed.pdf#page=193)

- **Coverage and growth.** Sample a smooth seeded coverage field in air-frame metres spanning
  several sites. Use the fair preset's coverage to set its occupied extent. Regions with high
  coverage support wider banks and several developing crowns, margins grade into low fragments,
  and the dry interiors of clearings carry zero heaped density. Let regional coverage weight
  each site’s growth and horizontal reach at the published weather keys. Use the site seed to
  vary heading, crown spacing and height within that regional envelope. Keep site/generation
  identity and continuous birth, rise and decay. Evaluate these
  controls once per formation and key. This leaves wind, the camera and the sparse index free
  to move without reseeding the weather.
- **A bank at player scale.** Build the reusable profile around a broad, irregular, shallow
  body, with offset overlapping updrafts of different widths and heights. Vary the profiles
  from shallow fragments through broad multi-crown banks to occasional taller heaps. Their lower shoulders
  intersect in density and their rounded tops can separate. Bake that union into the existing
  local profile representation. Let neighbouring supports overlap within the wetter regions.
  Combine independent formations by the existing maximum rule. Some outer lobes can stand
  alone. Billow-scale displacement and finer edge erosion break the outline after the mass
  and open sky read at the gameplay footprint. Size the source neighbourhood and its sparse
  index from the actual widened support at both keys, including filtering at the handover.
  The committed query, near fill, far sampler and Sun path must all find a shoulder across a
  site boundary. [Small cross-section study](../../../.orchestrate/evidence/CLOUDS/WP26-replan/section.md)
- **Sunset.** Use the optical depth from each lit sample toward the Sun through the shared 3D
  density. A short path through a thin shoulder admits warm light. A long path through its
  neighbour shades the core even at the same altitude. Use the existing Sun-path product for the
  large-scale shadow. Resolve the in-bank segment at lobe scale in occupied regions and cache
  its integrated depth across view rays. Refresh occupied light tiles as the Sun or their
  contributing weather changes. Join it to the remaining Sun path at the downstream
  endpoint, counting each segment once. Select the footprint by projected lobe size so a lower,
  distant shoulder that is still visible keeps its gradient. Reuse the weather keys, light
  direction and existing bounded update cadence. Tune sky and multiple-scattering fill with
  direct light held fixed so the underside remains readable and the recess stays shaded.
- **Build order.** Resume the renderer with its column-recipe compatibility repair at
  `build/clouds-wp26@7b8b3ed23`. Use the rejected trial as the fixed comparison. Replay the same
  fair turn at 2 m while shaping the regional openings and unlit silhouettes. Then light that
  field and replay the held sunset at the same exposure. The old crown is the depth to retain,
  the pointed profile and detached row are the distribution to improve, and the lower striped
  body is the test of the sunset repair. Tune the field across the turn before recording the
  six player clips. Save the replacement checkpoint and its clips separately from the rejected trial.

**Rendering the shared field.**

- **Far shape.** For each live formation retain its transform, strength and padded heaped profile texture in
  local coordinates. The seed varies their orientation and proportions. Broad lobes, undercuts and
  recessed shoulders survive at the selected mip wherever they cover several player pixels. Density fades to zero inside the texture border on every exposed side. Sample
  neighbouring formations wherever their support overlaps, including across cell boundaries. A sparse
  index of their conservative bounds at both keys locates ray intervals out to the geometric horizon.
  Build empty-space bounds once per reusable profile, including the erosion-free support and filter
  apron. A step inside its bounding box can then skip empty regions without stepping over a thin lobe.
  A rectangular tile, brick or bounding box can skip empty space. Entering one contributes zero
  optical depth until the ray encounters actual density. Integrate disjoint occupied intervals in
  depth order, combining overlaps by the model's density rule. Filter the local heaped profile to the ray
  footprint, retain resolved gaps and shoulders at distance, and stop on opacity or scene depth.
  This removes the operation that spreads one heaped column's mass across a coarse map square.
  Refining that grid or hiding its faces in haze would still leave the silhouette dependent on it.
- **One field.** In the existing handover blend the near weather volume and the far local volumes
  with complementary weights on extinction. Apply the deck, ground and placed contributions once.
  View, Sun path, overlay and medium coefficients read the same coarse/full density rules. The
  committed CPU query uses the same bank profiles, regional coverage, transforms, erosion
  and cell life at the requested state. To reproduce the far extinction at key `K`, evaluate each contributing formation's
  source profile at the base texel centres of the selected local mip footprint, with its transform and
  strength at `K` and zero padding. Average the base values for each mip texel and interpolate with the
  sampler's spatial and mip weights. Take the greatest contributing profile, then apply the model's
  current edge-density rule and type extinction in m⁻¹ at the ray sample. WP37–38 evaluate the anchored growth and bounded displacement at that key, with the same footprint and mip weights in the independent reconstruction. Call the result `F_K`.
  The view uses full erosion and the Sun path uses coarse erosion, each with its own footprint.
  For `N_K`, apply the same density function to the spatially filtered near profiles at that key.
  With far weight `h` and newer-key weight `w`, expected heaped extinction is
  `(1−w)[(1−h)N_A + hF_A] + w[(1−h)N_B + hF_B]`. Integrate it along the world-space interval
  for optical depth. This gives the amount in a partially transmitting bank as well as zero in
  an empty footprint. WP24's map-profile controls still apply to the column recipe.
**Fair-weather decision (WP26).** WP26.1 retains all six unmarked replacement clips and the builder’s
assessment. The owner accepted both seed-39 fair pans (2 m and 40 m) on Metal and portable Chrome
WebGPU at `trial/clouds-wp26-replacement@628b0d2d3`, form digest
`a0ba7187aa541a143e6a230d30773dba869b2bb30649efa7cdf5affa488dc448`. The 21:41 UTC reply
on 30 November in WP26.2 is the decision the builder uses to close that item and merge the verified
checkpoint. The held sunsets at that same digest supply the starting comparison for WP27.
[Replacement clips and replay](../../../.orchestrate/evidence/CLOUDS/WP26/replacement/README.md) · [Owner feedback](RECORD.json).

#### The forest valley cloudscape

**The 5 December failure.** The owner’s 1028×384 crop shows a recognisable bank with holes punched through its middle, dark rounded islands on the right, a regular fine pattern on the lighter belly and a soft, nearly uniform perimeter. The matching landmark is in the seed-39 fair valley, looking away at yaw −180°, pitch 3°. In the 1920×1080 Metal pan it sits above the middle of the ridge. Correlation after rescaling the crop gives 0.918 against the packed WP29 40 m submission 698. The bank also appears at 2 m and in portable Chrome. The screenshot identifies the subject well but carries neither a submission ID nor elapsed motion. The contemporaneous 40 m window receipt records a fixed eye, zero wind, 1× weather, 67% draw, TAAU and stride four. [Owner’s frame](../../../.orchestrate/evidence/CLOUDS/owner-2026-12-05-clouds.png) · [Running controls, replay and limitations](../../../.orchestrate/evidence/CLOUDS/diagnosis-2026-12-05/README.md)

| Symptom | First cause supported by the replay |
|---|---|
| A bank breaks into floating lumps | Five player rays first enter eroded source material about 8.8–10.0 km out. The bank at site (0,2) uses a 17³ 8-bit profile of joined, warped ellipsoids spanning about 4.95 × 1.51 × 4.58 km. That leaves only 16 intervals, about 309 × 94 × 286 m each, before the near 50/100 m weather resampling or far profile mips. In a dense, unlit projection of this formation alone, turning on its production erosion removes about half the samples above half opacity and recreates the central clefts and isolated tufts. The threshold is applied to an already weakened whole profile. The remaining lobes inherit a common baked silhouette. Increasing the window resolution cannot provide structure missing from that field. |
| Soft edges overlaid by small square marks | The heaped branch has erosion. It thresholds with two frequencies of the 128³ shape texture at explicit mip zero. The separate 64³ detail sample used for deck/placed erosion does not shape the pure heaped return. Erosion removes weak material throughout the body while sharp variations survive at frequencies the view undersamples. The local view uses roughly 42 m occupied steps here, then a 643×362 layer for 1920×1080 output on Metal. At stride four one in sixteen layer texels is fresh, about 12 output pixels between fresh samples on either axis. Sparse reconstruction and a second scene upscale can leave a grid or smear a marginal wisp. Trace uses segment midpoints. A cloud-specific resolve already runs, carries old transport and depth, and reconstructs from neighbouring lattice samples. At tick zero, dense refresh at 67% retains the broad, soft fragments. With full draw resolution and a 960×540 cloud layer, the same holes gain sharper, mottled margins. Enabling scene TAAU at this same extent smooths those margins again. Neither control restores the bank. Both sampling and the underlying field matter. The image alone cannot identify which pass produced each visible square. |
| Flat grey light | There is a true Sun, phase response, cached optical depth, a diffuse solution, ambient hemispheres and aerial composition. The local-volume gameplay profile selects zero extra local Sun samples. At noon its depths come from horizontally coarse 100/300/1200 m Sun windows. Thin lit shoulders and sheltered interiors can therefore share light, while fill and aerial in-scatter further compress their separation. Increasing the local light knob on the held bank redistributes patches of light but barely changes its tonal range. A silver lining belongs in the backlit view. The owner’s away-facing view should show sunward relief even without a lining. Test pre-air, composed linear and displayed light separately. Earlier WP17 backlit controls located contrast loss in fill and aerial in-scatter on a different checkpoint. |
| A recognisable cloud rises and falls | In `Field::visit_heaped_plumes`, the entire rigid profile has bottom altitude `base + (sin²(π age) − 1) × height`. Its strength is multiplied by the same life envelope. The fixed condensation plane clips the moving object. In a fresh zero-wind, fixed-eye dense trace the bank’s contour rises over eight ordinary seconds. At 60×, banks visibly rise, lose material and descend against the stationary ridge. The source probe for (0,2) moves **every** baked feature up 15 m in the first eight weather seconds. Its bottom goes from 1444 m to 1596 m at 180 s and back to 999 m at 480 s. An identical ridge and horizontal wind alone cannot produce that displacement. The authored valley camera bypasses the sinusoidal diagnostic-camera branch. Cache origins and wind translate in XZ. Reprojection subtracts horizontal drift at the estimated cloud depth. It cannot track a vertically translating lobe and may carry an old edge between refreshes. In the packed build, 38 fixed-eye submissions at tick zero span all 32 scene jitter phases. The bank mask’s top and bottom stay on the same display rows and its vertical centroid spans 0.065 pixel. The life displacement exists even with dense fresh rays. A large rapid oscillation at 1× was not reproduced in the eight-second hold. Keep the two timescales separate in verification. |

**Why the old gate passed the wrong thing.** WP26 recorded the owner’s decision on particular pans. WP29 then required preservation of those pans and a cost-qualified release. A crown, a lower shoulder and a clearing can all survive an optimization while an away-facing bank still looks like the crop. Most earlier wind-zero pans span only seconds of a 720–1800 weather-second life. A ridge-edge disocclusion test also says little about a cloud’s own vertical motion. The packed candidate was never qualified. In the clean 2 m development bracket the lean sky cost 9.087 ms of direct cloud GPU work per frame on average before shared increments, with a 17.592 ms whole-frame median against 5.760 and 6.085 ms off. WP29’s timing work remains necessary. The forest showcase needs a different visible sky first. [WP29 handoff and measurements](../../../.orchestrate/evidence/CLOUDS/WP29-handoff.md)

**Technique decision.** Use a weather-driven volumetric layer with persistent regional coverage and local, base-anchored 3D formations. Keep full depth through the ridge and through the near/ground handover. Use a reusable, filterable 3D profile for the broad mass, local crown growth, and separate bands of air-frame displacement and edge erosion for details smaller than a profile cell. The 17³ ellipsoid bakes can serve as coarse support during the first slice. Replace the bytes, scale or layout wherever their silhouette survives the upsampling. A denser uniform sky grid would spend memory and update work on empty kilometres and still need fine erosion. A single projected cloud map with depth moments, as used for parallax and mountain occlusion in *Ghost of Yōtei*, suits a distant sky but cannot supply Thrum’s inside-cloud, ordered fog and headless queries by itself. Retain the sparse local-volume approach for this ground-to-summit scope. The larger flight-scale simulation and resident voxel world of *Burning Shores* would require a separately measured need. [Guerrilla on regional weather in *Horizon Zero Dawn*](https://www.guerrilla-games.com/read/nubis-authoring-real-time-volumetric-cloudscapes-with-the-decima-engine) · [Guerrilla on voxel upsampling, traversal and light in *Burning Shores*](https://www.guerrilla-games.com/read/nubis-cubed) · [Sucker Punch on mountain occlusion](https://blog.playstation.com/2025/10/23/ghost-of-yotei-tech-deep-dive/)

- **Life and placement (WP37).** Keep each site, horizontal wind integral, stable horizontal transform and
  condensation height in world metres. Birth adds density close to the base. Several overlapping updraft
  regions admit density progressively higher at different ages. At maturity a connected lower body feeds
  unequal crowns. During dissipation local density falls and erosion opens margins and shoulders while
  surviving features keep their altitude. Use bounded, smooth density weights through zero at both life ends.
  Evolve the interior of a fixed support, with no rigid translation of its origin or wholesale shrinking on
  decay. The same seed, tick and weather produce the same coarse field for CPU columns, view, shade and
  overlay. Adjacent committed states interpolate continuously. Wind and camera movement do not reset age. Test
  this first on the reported bank in the actual game with ordinary lighting and the light detail needed to
  read the shape. Record a mature tick in the zero-wind lapse when a lower shoulder is visible above the
  ridge. Restart that generation at the recorded tick for the wind replay and follow the shoulder's
  horizontal drift while it is still visible.
- **WP37 closeout.** In the selected tick-zero noon view the left and middle billows overlap above a shaded base on both targets. The lead judged the Metal whole sky plausible at the shipped-game bar. Inspect the two targets for the owner’s reported blocky, dithered or darkly blotched patches, banks reduced to flat strips, and whole-bank bobbing. A local stretch of level underside is compatible with a full, overlapping bank. WP40 owns the blunt right face, the long lower outline and the sunlit lobes that merge there. Use the archived sequences and keyed controls for motion. [Selected player views and takes](../../../.orchestrate/evidence/CLOUDS/WP37/anchored-front/README.md)
- **Shape and sampling (WP37–38).** Regional coverage selects connected banks and clear corridors. Offset
  crowns of different widths overlap across neighbouring sites. Use a graded macro profile with a protected
  dense interior. Displace its billows in 3D, then erode chiefly where optical thickness is falling, with
  fine, locally stretched detail for frays. Limit the displacement to the conservative support used by the CPU
  and GPU. Choose the visible bands from the projected pixel footprint **and** march interval, filter their
  mips through distance, and integrate residual subpixel extinction without turning the horizon to noise.
  Preserve the existing shared near/far weather keys, overlapping supports, clear-column semantics and
  optional cooked shapes. At bake time build a conservative occupancy or distance hierarchy per reusable
  profile, including warp and filter bounds. Trace cheaply through empty intervals, refine entry and thin
  boundaries, and terminate thick interiors early. Compare the rendered result to a dense-current frame of the
  same volume before lowering the sampling rate.
- **Temporal reconstruction (WP38).** Start with a current sample at each cloud-layer texel. Budget sparse
  work where history remains reliable. Integrate scattered radiance and transmission with representative cloud
  depth. Reproject using previous/current camera transforms, the advected material position and submitted
  times. Reject history on changed material, depth discontinuity, cut, resize, reset or disocclusion. Give
  newly uncovered and thin uncertain edges current samples. Bound older interiors by their age and current
  compatible neighbourhood. If jitter is used along a ray, distribute it across submissions only with a tested
  accumulation of those samples. Render motion/reactivity for ordinary TAAU/MetalFX. During motion compare
  dense current, cloud-resolved and final display to locate the first stage that moves an edge.
- **Light (WP41 at noon, WP39 through sunset).** Evaluate view-dependent droplet phase per ray. Resolve local sunward optical depth around an exposed billow and a neighbouring recess, hand off at the sampled endpoint to the shared longer Sun path, and cache/amortise the local light where occupancy warrants it. Use path thickness for approximate multiple scattering and sky fill, with brighter transmitting edges and sheltered cores. WP41 qualifies the noon response before WP38’s moving whole-sky inspection. WP39 carries it through 10° and twilight at ordinary exposure. Apply the lent air once in ordered segments. Keep the ground, shadows, fog and reflections on the same Sun. Separate density, optical depth, pre-air radiance and displayed colour in matched diagnostic views before changing phase, fill or exposure. [Hillaire on cloud light and temporal integration in Frostbite](https://media.contentapi.ea.com/content/dam/eacom/frostbite/files/s2016-pbs-frostbite-sky-clouds-new.pdf)
- **Targets and cost.** Use portable WebGPU filterable textures or equivalent filtered reads with bounded
  resident profile/mip data. Reuse prepared work across rays and dirty keys. Keep the published weather-volume
  and Sun products available to the committed consumers. On Metal compare registry-selected native filtering,
  compact occupied work and tile-local composition with the portable recipe. Promote a specialization only on
  an equal-look measured win. Record active extents, schedule, bytes, upload/update peaks and time of trace,
  resolve, compose, weather, lighting and shared consumers at each visible milestone. WP29 screens the
  integrated release and WP30–31 retain their two-height 120 Hz qualification protocol. Neither a
  reduced-resolution diagnostic nor a slow workstation capture establishes displayed cadence.

The paused trial counted 1.33 million interval queries over sixteen sampled phases, including 410,630
revisits to the same bin. The clean lean window bracket measured 2.047 ms for non-view cloud work alone. WP29 therefore needs a
saving on both sides. Reuse an occupied-span list across successive steps instead of walking the candidate
formations anew. For clear or fully occluded blocks use identity transport, retaining separate current
surface stops only on mixed blocks. Cache near light-column work across adjacent published key pairs where
the quadrature remains valid. Profile the far schedule separately because endpoint reuse increased its
predicted work. Charge list construction, invalidation, shared draws and the complete update cycle. Keep the
cheaper layout only if the moving valley and both GPU cost groups support it. [Measured work and rejected
trials](../../../.orchestrate/evidence/CLOUDS/WP29-handoff.md)

**Visual delivery.** Each of WP37–39 ends with a playable launch and an unmarked T2 realtime take on both
targets. The builder and independent reviewer each give the whole-view verdict first at normal player size,
then use the specific yes/no list in DONE.json and original-pixel crops to name failures. The lead can run the
same checkpoint and send the owner the clips asynchronously. The current cooked valley supplies the ridge, Sun
and weather from the first package. SHOWCASE uses the qualified sky in the forest sightline through the
existing WP27 dependency. Judge against shipped-game quality in words. The owner’s crop and recorded controls
locate regressions.

**Interfaces and decisions.** CLOUDS owns the change to how a seeded generation fills its support. Keep the
C07 frame, unjittered motion and reset rules, C08 single application of optical depth and ordered transport,
and C09 world-position/time, scale, fidelity and validity of queries. Preserve feature-off and shadow-only
composition under C04. The visible erosion can be finer than a query at its declared scale. Represent support
conservatively and keep visible and Sun material consistent at resolved footprints. All proposed work fits
these interfaces. WP27 retains the existing owner decision on the finished sunset.

#### The fair bank’s lower shoulder (WP40)

The anchored-front checkpoint already shows two contributing banks along the same player ray. At the right shoulder their combined optical mass still makes one broad sunlit face. Build the change into the shared, reusable 3D profile. Stagger a forward updraft and a shorter rear updraft in depth, leaving a recess between their lower flanks. Keep a connected interior behind the recess. The forward crown can then occlude part of the rear shoulder while the recess interrupts the visible base and separates the lit faces. Shape the material above the fixed 1,600 m condensation plane. Keep each formation’s origin inside its generating site. Its density can extend across the site edge to form a neighbouring shoulder, provided the full profile stays within the existing conservative search reach. Preserve the keyed growth and retreat, XZ wind and common representation read by the view, Sun path and headless queries. Bake the arrangement into the profile to keep the runtime sampling budget. [Depth and erosion controls](../../../.orchestrate/evidence/CLOUDS/WP37/anchored-front/README.md)

Start with the incoming build in WP37’s prescribed noon view. If it already shows the three cues, qualify that build. Otherwise compare one changed arrangement against it with matched weather, camera, light and reconstruction. Inspect same-key unlit optical mass and player-visible sunlight together at tagged maturity and through decline. Judge the unmarked tick-zero noon view separately on each target. Allow one further structural revision only if the paired views locate a missing overlap or recess. If the cues still fail, retain the incoming playable field, record which cue failed and return the evidence to the planner. The earlier controls already exhausted jitter, opacity, erosion strength and march spacing for this cue.

#### Noon light on the retained banks (WP41)

Build the first lighting candidate on the retained field and erosion. Use the retained reconstruction and ordinary gameplay exposure throughout the trial. On that field the opposite upper-left bank has a bright cap over a broad grey underside. The thin tongue below it still reads as solid. On the owner bearing, the upper-right bank can also lose depth. The beam-only and pre-air controls traced part of the flattening to the forward diffuse term. Dimming the whole bank or extending the existing Sun segment left the underside smooth. [Independent held read](../../../.orchestrate/evidence/CLOUDS/WP38/noon-relief/fresh-held-read.md) · [Light controls](../../../.orchestrate/evidence/CLOUDS/WP38/noon-relief/README.md)

Resolve two paths through the committed material. For incoming light, integrate extinction toward the true Sun across the local shoulder and join the existing Sun optical depth at that segment’s far endpoint. For diffuse light, estimate how much material separates the sample from open sky. A thin exposed fringe can receive sky light and transmit the background through the existing view transmittance. A sheltered recess receives less fill even at the same altitude. Bound the local sampling to occupied heaped material and reuse filtered field data. Keep the seeded clear corridor, partly transmitting shoulder, and view and Sun witnesses as controls. With field, eye and exposure fixed, compare extinction, cloud light before air, and the final display at the exposed shoulder and neighbouring recess to identify where relief is lost.

Judge the first candidate in both fair noon holds in WP41.1–2. If a cue fails, use the matched controls to choose at most one revision.

At the opposite upper-left overhang, follow dense-current view extinction from the attached root through the tongue to its tip. If the tongue stays optically thick almost to the outline, taper density toward the free end in the shared 3D cloud profile so background sky shows through part of the tongue while its root stays attached. The view, Sun path and headless query sample that same profile. Preserve WP40’s recessed shoulder, the seeded clear corridor and the partly transmitting shoulder on their existing witness rays. Where extinction already tapers but the displayed shoulder or recess still looks flat, correct the diagnosed light response within the same revision. [Retained light and extinction through the overhang](../../../.orchestrate/evidence/CLOUDS/WP38/connected-fringe/cut-light/dimmer-and-mass-1x.png)

Judge the revised playable in both holds on both targets. If the held scenes still fail, retain the best local playable and report the first visible giveaway and the stage at which it appears. WP38 owns the full replay matrix and the combined runtime merge. WP39 owns the rest of the day.

#### Low-Sun bank over the forest hollow (WP42)

The first dusk trial combined WP41’s retained renderer at `36828e7ec` with ENVIRONMENT’s `79aba7dc5903` runtime. WP42 qualifies the cloud bank on the frozen forest-day passage using ENVIRONMENT WP3’s repaired near-medium history. Keep the route, exposure, weather progression and ground medium fixed. ENVIRONMENT WP1 judges the whole scene with the qualified bank. WP41’s two noon inspections stay open on the broad shelf still visible there. [WP42 playable and handoff](PLAN.md#wp42-the-cloud-bank-keeps-its-depth-as-dusk-crosses-the-forest-hollow-done) · [WP41 handoff](../../../.orchestrate/evidence/CLOUDS/WP41-handoff.md)

On the initial `36828e7ec` replay, `forest-ground` follows the sky extent and attaches the ground medium. Its upper layer uses the forest deck settings and the default `Puffs` heaped form. With ground attached the renderer uses per-pixel stops and the local Sun path with three light samples. WP41’s tapered plume and heaped daylight response are inactive here. The noon recipe selects `Plumes` through `world-light-local-volumes`, and the daylight response requires sparse tracing and fades with solar elevation. The first forest replay located the parallel contours on the active dusk path. The [WP42 handoff](../../../.orchestrate/evidence/CLOUDS/WP42-handoff.md) records the subsequent bank and lighting changes.

If the bank still flattens, follow an exposed fringe and the neighbouring shaded body through the existing view extinction, cloud light before air, and final display. Where the contours already occur in optical mass, shape the shared profile so the view and Sun see the same irregular, connected volume thinning at its fringe. Where optical mass shows depth, use the local Sun path and thickness-dependent sky fill to preserve it as direct light falls away. Reuse the occupied-field sampling and shared Sun product described above. The forest ground medium continues to receive the same committed weather and light. WP42 delivers this renderer/profile result to ENVIRONMENT for the frozen route. WP39 qualifies the wider range of bearings, weather and solar elevations.

#### Fair-weather renderer repair (WP28 and WP29)

Keep seed 39, the replay cameras and the published field semantics. Apply the written forest-valley inspection to the current sky. The four November pans record an earlier decision. The merged source at `b7da1313a` has review fixes for placed
clouds, their shadows and the column recipe. Its runtime digest starts with `a41ec2ed`, while
the accepted digest starts with `a0ba7187`. Build on the merged source. The two Metal pans
from the failed screen identify its starting appearance. The retained failure is on `build/clouds-wp26@b98fc4cac` and
its refresh-stratum analysis at `5133c511d`. Gameplay qualification remains open. [Accepted pans and exact replay](../../../.orchestrate/evidence/CLOUDS/WP26/replacement/README.md) · [Landed build, pans and timings](../../../.orchestrate/evidence/CLOUDS/WP17/merged-fair/README.md)

**What costs time.** With WorldLight and cloud shadows, the warmed 2 m and 40 m whole-frame
medians were 21.741 and 21.185 ms. The slower off flank at each height took 7.616 and
6.468 ms. Even the longest single cloud interval per submission averaged 11.965 and
11.805 ms over the respective cycles. Trace/resolve and compose each reported about 11 ms.
Their timestamps can overlap. The 241 and 209 submissions with no far Sun-path update still
took 16.788 and 16.384 ms at the median. Separately, the weather map and far Sun path each
averaged over 1 ms including idle submissions. The weather volume averaged about 0.04 ms.
Changing its fill cadence would buy little and risk cloud life at 60×. [Attribution and replay controls](../../../.orchestrate/evidence/CLOUDS/WP17/merged-fair/replan-attribution.md)

**Timing windows.** WP28 and WP29 build and screen under recorded shared load. WP17 and WP27
qualify the player views and fixtures from saved receipts. Shared-load GPU controls use `gpu`.
A control that needs exclusive device capacity can take `gpu.alone` for that run.
Only WP30–31 (fair at one eye height each), WP33–35 (one sunset-candidate workload each)
and WP36 (the eleven-arm wind series) take
the repository quiet window. Each runs the prepared bracket directly. The preceding ordinary
package builds and identifies the executable and form digest, cooks the valley, prepares both timing
modes, verifies the display and rehearses the launch settings. Keep those inputs available by
checkpoint across worktrees. A timing sitting lasts only the warmed arms and the protocol's bounded
repeat. WP30–31 and WP33–35 use the GPU receipts to check the budgets and identify window peaks
that trigger a timing-off bracket.

**Timing-off recording handoff.** For each arm, WP30–31, WP33–35 and WP36 retain the inputs
the prepared Mac witness uses to recover presented times after the sitting. With the scoped
Instruments recorder, keep the arm’s `cadence.trace` bundle for signposts and source events,
its matching recorder-owned `.ktrace` for the OS presented-time table, and its launch and
marked game records for the release, settings, game process, submissions and measured interval.
Identify the kernel recording from the recorder’s or its descendants’ open descriptors while
the recorder is alive. At finalization, verify its device and inode against that observation
and retain the file with the same arm’s evidence. Before releasing the quiet window, confirm
the paired files and game records are present for each required arm and available to the
offline reviewer. WP17.7 (fair), WP27.2 (sunset trial) and WP25.1 (wind) use the retained
inputs for export, interval coverage and cadence scoring.

A missing input, inconclusive GPU
baseline or confirmed GPU miss ends the sitting with the available evidence and a `BLOCKED` handoff.
Diagnosis, code changes, rebuilding, offline trace export, fixture refresh, visual review and
owner decisions run outside the reservation.
If WP17 or WP27 finds a contaminated bracket during export, qualification stays open. The lead can schedule the
protocol's one clean repeat on the same binary if it has not already been used.
If a repair changes a measured workload, the lead schedules the affected brackets on the new
prebuilt checkpoint before qualification.

**Isolate the costs first (WP28).** Resume the saved repair and matched controls on
`build/clouds-wp26@8a6da097c`. The two warmed update means at `73a4eb29d` were 0.699 and
0.723 ms. Compare any further attribution arms under recorded load in the release 2 m window
with the handoff's 67% witness. Hold camera, tick range, both weather keys, light, depth, history warm-up, phase
and extents fixed. Keep production trace and substitute constant compose outputs with the
same coverage, draws, blending, attachment formats, loads and stores. Separately keep
production compose and bypass just the local bank lighting in the trace, holding occupied
steps, density, opacity and early exits fixed. Record actual branch visits (the noon path
can already be cache-only), named GPU intervals and the whole-frame change, with and without
far updates. Collect work counts in a separate replay if instrumentation disturbs timing.
A cheap constant draw points to the compose shader. An expensive one calls for an attachment
load/store or pass-fusion control. A small lighting delta directs trace work toward traversal,
density fetches and the resolve. Split their timestamps or time a matched resolve-only replay
if they share an interval. Keep the intervals and measured residual for the next builder.
Diagnostic arms run only for attribution.

**Weather and shadow updates (WP28).** Share the formation bounds and filtered density used
by the committed field. For the map, bin changed formation supports at both keys, including
the filter apron, deck and overlapping neighbours. Reuse an unchanged column's payload,
advance its validity only after confirming input equivalence, and write entering or dirty strips. Separate the cheap deck and identity
terms from the heaped chord calculation. Where weather evolution dirties a whole region,
reuse per-formation profile/chord data and evaluate the existing union only where supports
overlap. Preserve what each declared consumer reads, including the column recipe. For each
Sun level, project the changed supports along the light direction to find affected columns.
Integrate occupied intervals front to back from the light using conservative empty-space
bounds and footprint-filtered coarse extinction. Carry cumulative depth across empty slices.
Include placed clouds across the full slice. Derive ground shade and far transmittance from
the updated product. Budget tiles across submissions within the existing weather-age, Sun
direction and travel bounds. Invalidate newly exposed windows, moved or removed casters,
changed keys, preset or light and device recovery. A cache entry becomes readable only with
matching inputs or within the product's declared lag. Report dirty versus visited columns,
slices, bytes and cost including the update peaks. Preserve the common published volume keys.

**View rays and lighting (WP29).** At the 1920×1080 output, 1286×724 draw and 643×362 layer,
stride two already traces about 58,200 sky rays per phase before rejection. Changing the
stride alone leaves resolve, compose and update work. Classify tiles against scene depth
and the union of projected cloud supports. Skip clear and fully occluded intervals before
density or lighting. Inside occupied tiles use a distance lower bound or max-density mip
hierarchy built once per local profile, conservative under the formation transform, both
keys, erosion and filtering. Select integration steps by footprint in occupied intervals,
refine at the first silhouette and stop at opacity or the surface. Keep deck, placed bodies
and near/far extinction in the same ordered transport. Start the cost comparison with the WP38 dense-current control and its selected interleave.
The sky refreshes at stride two. [The gameplay-cost structure](#gameplay-cost-structure-wp43-wp44-and-wp29)
records the stride-four trial and what lowers the cost of each ray. Reproject the
scattered light, transmittance and depth with camera and air-frame motion. Reject history
at a cut, resize, depth discontinuity or changed weather and reconstruct from compatible
current samples.

Move the repeated secondary light marches out of the view march into
[the local light cache](#gameplay-cost-structure-wp43-wp44-and-wp29) (WP46). It retains the local forward
optical depth, the depth through the bank that controls diffuse fill, and where the forward segment ends, so
the distant Sun depth is read at that endpoint. Each segment
contributes once. Interpolate these quantities at lobe scale before applying the true Sun's
RGB and view-dependent phase. At noon a cached lookup holds only where the local exposed and sheltered lobes stay distinct. At grazing angles a
thin illuminated shoulder and its sheltered neighbour at the same altitude must remain
distinct as the Sun moves. Include refreshes of the cache in the cloud account. WP27 can
then change direct, higher-order and sky fill independently on the qualified density.
Guerrilla demonstrated both conservative distance skipping and accelerated light sampling
on the freeform volumes in *Burning Shores*. Frostbite's temporal reconstruction is the
precedent for reusing view transport during camera motion. [Guerrilla, Nubis³](https://www.guerrilla-games.com/read/nubis-cubed) · [Hillaire, cloud temporal integration](https://media.contentapi.ea.com/content/dam/eacom/frostbite/files/s2016-pbs-frostbite-sky-clouds-new.pdf#page=36)

**Resolve and compose (WP29).** The current draw covers 931,064 scene pixels and binds colour,
motion and reactive outputs. Give clear tiles an identity contribution at zero blend cost.
Reconstruct one compact transport and front-depth history for sky interiors. Reserve the
per-surface-stop work for tiles where opaque depth actually intersects the cloud interval.
At silhouettes select depth-compatible samples and retain the receiving pixel's transmission.
Carry cloud motion and reactive coverage into ordinary TAAU. A sky gap exposes its original
background, and cloud in front of a ridge blends in depth order. If the constant draw shows
attachment traffic dominates, consume the tile result in a compatible scene pass while its
attachments are live. If shading dominates, use classified draws and a filtered sky lookup.
Use the capability registry for a measured AppleTile specialization and retain the portable
WebGPU path. Charge any added work at the scene consumer, including tile lists and transfers.
Keep all scheduling on the GPU with reusable allocations. [Apple, tile memory and render-pass traffic](https://developer.apple.com/documentation/metal/tailor-your-apps-for-apple-gpus-and-tile-based-deferred-rendering)

Use the two [planning allocations](#gameplay-cost-wp177) to trade work between these passes.
Extend the handoff's bracket runner and summarizer so another builder can recompute the
decision from raw submission intervals, run identity and cycle boundaries. Verify the live
window settings before timing. A diagnostic shader, an occluded arm, missing WorldLight
updates or a mismatched extent makes a bracket unusable. The archived failing measurements
must still give a miss under the same accounting.
Compare production arms after each slice and retain the counts, memory and before/after costs
that explain the saving. WP43, WP44, WP46, WP47, WP54 and WP55 build [the gameplay-cost structure](#gameplay-cost-structure-wp43-wp44-and-wp29), with WP52's billow detail and wispy edge breakup retained.
WP29 then screens the 2 m window against the frame limit under recorded load and records the cloud cost.
On the optimized release, replay the WP37 hold, lapse and live-bank wind segment, the two WP38 noon pans
and the WP39 held low Sun on Metal and portable Chrome. In each target’s 40 m noon pan, check that
the central bank’s recessed lower right shoulder still breaks the long lower outline and separates
the adjacent sunlit lobes at player size. To judge invalid history, replay WP38’s
translating turn past the ridge and cut to the opposite bearing on each target. Retain the last frame
before the cut and the first displayed frames after it in submission order, with the release identity
and effective settings. The ridge should stay single through the turn. The new bearing should appear
on the first frame after the cut, with its own cloud edges and no remnant of the previous bank.
A frame over 8.33 ms on a repeated screen returns to the builder. The decisive 2 m window receipt comes from
WP30 on the prebuilt repair and also counts toward WP17.7. WP31 takes the 40 m receipts.

**Qualification (WP17).** Judge the repaired checkpoint against the written forest-valley inspection in the seed-39
player pans at both heights on Metal and portable Chrome, in real time at 1×. Give the
whole-look verdict before examining crops. Then inspect the fixed gameplay views toward,
across and away from the Sun at both heights. Record the repair's own digest and effective
settings with each replay and timing. Hash the active production sources and selectors,
including any new acceleration or lighting inputs, by WP17.5's common identity rule.
The recorded directions and distance intervals for the old fork, backlit crown, 56.8 km face and
adjacent gaps belong to the replay of the original defects on their archived checkpoints.
For qualification at 2 m and 40 m, use the repaired candidate's seeded CPU field to locate a
resolved far-bank shoulder and a neighbouring opening along the ridge. Record their world rays
and intervals before comparing with production. At matched footprints, erosion, keys and solar
input the shoulder must retain its irregular silhouette and the predicted opening must show clear
sky. A shoulder can occupy an archived gap. Check fresh and warmed transport, an oblique pan across
the spatial index, and a camera translation through the handover for box faces, popping or history
trails. Probe a near heap, the blend, an elevated far heap and its clear neighbour in the shared
view and Sun densities against the model at their source states. For the occupied far and handover
probes, use a resolved shoulder segment with partial transmission (reference optical depth between
0.25 and 2 for the reader being tested). Choose the handover shoulder where the contributing
formation extends across its site boundary and supplies the model's greatest profile in the
neighbouring site. In the band use two distinct key states with an interior key weight and
contributions from both representations. Record the endpoints, sample distances,
footprints, keys and weights. Independently reconstruct the expected optical depth from CPU model
profiles by the rule above. Compare each production reader's integrated extinction before lighting
or opacity saturation. Set the allowance from texture precision and integration before comparing,
on a segment where that allowance is less than one third of the model amount. The measured amount
must pass and twice that amount must fail the same comparison at each occupied probe.
Preserve the ordered-air reference, the connected shoulder and low-Sun relief.
The candidate qualifies only with these controls and
the cost screen below. A failed screen ends the attempt. Save the checkpoint, clips and available
receipts locally for replanning. Only a freshly qualified digest advances to WP17.5 and then to WP27.

#### Gameplay-cost structure (WP43, WP44 and WP29)

**What the 10 December measurements show.** On `build/clouds-f5beb8d3` at `a30d55a6e`, the clean 2 m window
measured 6.31 ms with clouds off and 9.88 ms on at stride two, about 3.5 ms of cloud work. With the trace
removed the frame still rose 0.65 ms. Switching parts of the shader inside one run, so that machine load
cancels, put most of the sky march in density evaluations: distant heaped density about 55% and lighting
about 30%. Each of about 14 samples on a ray walks the formations listed for its 4 km bin, once for each
weather key, and the light taps walk them again. A ray meets about 78 candidates. A per-ray mask of the
candidate lanes saved nothing. Rays that touch land run at full layer resolution in every frame and were
about a quarter of the trace. At stride four the sky march cost less than half as much, and cloud edges
stair-stepped in the 30°/s pan at 40 m. The valley's fine weather-volume levels reach about 10 km, and its
rays first enter cloud 8.8–10 km out, so nearly every visible sample takes the formation walk.
[Measurements, method and takes](../../../.orchestrate/evidence/CLOUDS/WP29-handoff.md)

**What WP43's first build showed.** WP43 at `de1a64a87` added four dense coarse levels of 192 columns a
side, with voxels of 200 × 80, 500 × 125, 1250 × 250 and 3000 × 500 m. Its review failed the look on both
targets against the accepted WP39 build `17b48cdf8`: banks softened into pillows, distant banks faded or
vanished, and shaded bodies speckled at low Sun. The repair found three causes.

- The branch inherited WP29's cuts to the march, the lighting and the detail sample. They are reverted, with
  the Sun path's base thresholds. WP43 changes where heaped density comes from and nothing in how it is lit.
- The `cloud heaped density reader` knob never reached the shaders, so it never selected the formation walk.
  Every coarse-against-walk pair recorded before the fix, of the look or of the cost, compared two coarse
  reads and proves nothing. The knob now applies on every commit.
- With both repaired and the real walk, the sky matches the accepted build. Adding the dense coarse levels
  alone softens it again, on either reader's lighting. A 200 × 80 m voxel at 10–19 km is several times the
  sample's footprint there, which grows about 3 m for each km of distance, and no finer than the 60–125 m
  profile cell of a 2–4 km bank. Averaging lowers a thin bank's peak profile under the erosion thresholds,
  which is how distant banks vanish.

Dense levels cannot meet the voxel rule below. A camera-centred level of N columns a side has a voxel of 2/N
of its reach: 192 columns give about 10 m for each km against the footprint's 3. One dense level at
100 × 50 m reaching 19 km is about 110 MiB with its staging, and a dense set to the horizon is several hundred
MiB, against the 128 MiB a storage binding may hold in portable Chrome.
[Handoff](../../../.orchestrate/evidence/CLOUDS/WP43-handoff.md) ·
[Review](../../../.orchestrate/evidence/CLOUDS/WP43-review.md)

**Distant density comes from sparse coarse levels of the weather volume (WP43).** Beyond the fine levels the
[weather volume](#the-weather-volume) has coarse levels reaching the horizon, and they hold voxels only where
cloud can be.

- **Bricks.** Each coarse level's world-anchored window is divided into bricks. A brick is resident only
  where a formation's conservative support, with the filter's apron, reaches it at a published or pending
  key. The CPU decides residency from the formation index and each baked profile's occupancy, which it
  already holds. A page table for each level maps a brick to its slot in a brick pool, or marks it empty.
  A resident brick keeps an apron of its neighbours' voxels, so a filtered read never leaves it.
- **The read.** A sample reads one page-table entry, unfiltered. An empty entry is clear air and ends the
  read. In a resident brick one filtered read returns both keys; the reader blends the keys and applies
  footprint-selected erosion at the sample, as the fine levels do. The view march, the local light taps
  and the Sun path all read this way at any distance. No reader walks formations for each sample or each
  ray.
- **The voxel.** Where a level is read, its voxel is no coarser than the larger of the baked profile's own
  cell and the sample's footprint, and it is finer in height than across, because a bank's base and crown
  are seen edge-on from the valley. The rule is the starting size and the look decides: where a bank reads
  softer or fainter than the formation walk draws it at the same tick and camera, the voxel there is too
  coarse. The builder chooses the number of levels, their voxels, the brick's size and the pool's size
  against the look, the fill's cost and the bytes.
- **The fill.** The existing fill evaluates the same formations, life and keys into resident bricks only,
  in the air frame, on the schedule of the fine levels, and the one published pair still covers the whole
  volume. A brick that enters, because the window recentred or a formation's support arrived, is filled at
  every held key before its page-table entry is published. A brick no support reaches gives up its slot.
- **Both targets, one set.** Metal and the portable recipe read the same levels at the same voxels. Chrome
  gets no reduced set. Every buffer the portable recipe binds stays inside its 128 MiB binding limit. The
  pool holds the fair and the broken valley skies without running out.
- **When the pool runs out.** Slots go to the nearest bricks first. A brick left without a slot reads the
  next coarser level there, so a sky heavier than the pool was sized for loses relief at distance and never
  shows a hole. The frame's record counts those bricks.
- **What the formation index still does.** It is the fill's source and the source of residency. It gives
  the conservative empty-space bounds where that measures cheaper than the page tables' occupancy. And it
  is the formation-walk diagnostic selection, which draws the accepted path for comparison.
- **The account.** Charge the fill, its peaks, the resident bricks and the bytes on each target to the
  cloud account.

This is the shipped arrangement: a modelling field sampled at constant cost with detail erosion at the
sample, as in *Horizon*'s cloud maps and voxel grids and in Frostbite, held in the page table and brick pool
that sparse voxel grids and virtual textures use. It differs from the dense sky grid rejected in
[the technique decision](#the-forest-valley-cloudscape): no voxel is kept or filled over empty kilometres.
CPU queries keep reading the model. The coarse levels resample it, so a
[WP17.7 probe's](#gameplay-cost-wp177) allowance on a distant shoulder includes that resampling.

Try at most two arrangements of levels, voxels and bricks. If neither holds the fair and broken valley
skies at a voxel that keeps the walk's relief inside the portable limit, keep the better one playable and
return its takes, bytes and cost to the planner.

**Land shares the sky's refresh (WP44).** A land or mixed block with valid history refreshes on the same
rotating phase as the sky and keeps its transport at each surface stop between refreshes. The resolve
assigns stops by the receiving pixel's current depth. A block is traced out of turn only when its history
was rejected: at a cut, resize or reset, on disocclusion or a depth change, and on changed weather. Land
that ends before both the cloud interval and the ground medium takes identity without a march. WP44 also
attributes the cost left with the trace removed, by the same in-run switching, among land rays, resolve,
compose, the weather map, the Sun path, the weather-volume fill and the rise in shared passes, and
reduces the largest.

**Refresh rate.** The sky refreshes at stride two on the half-extent layer, one draw pixel in sixteen each
frame, the rate shipped temporal cloud renderers use. Stride four is not selected for the valley.

**Update ages.** The valley's local-volume profile may hold the weather map for up to 4 s of weather time
and the three Sun-path levels for 1.5, 3 and 6 s. Wind drift still moves every product each frame through
its mapping, so an age bounds only how late cloud evolution reaches the product. Each remains a governor
knob. WP44 judges them in the cloud shadows crossing the valley floor at 1× and 60×.

**What the 12 December measurements show.** With WP43 and WP44 on main at `371bfa948`, the release 2 m
window at 67% and stride two measured 16.9 ms with clouds off and 60.4 ms on, on a GPU shared with the main
checks. The off frame is about 2.7 times its clean 6.31 ms, so the clean on frame is about 20–25 ms against
the 8.33 ms limit. Arms switched inside one run gave trace medians of 57.9 ms in production, 25.6 ms with
no local light taps (the cached Sun path only) and 34.8 ms with the taps taken once for each occupied span.
The local light taps are about 55% of the trace. On top of the per-span arm, a transmission floor of 0.02, a
refinement cap of 6 and steps three times as long below a transmission of 0.5 all measured within noise, so
the remaining 25 ms is neither step count nor early exit. Its split among the lighting arithmetic, the
erosion reads and the march with its empty-space traversal was not measured. The frame needs a trace about
ten times cheaper, which trims do not give.
[Session record, diagnostic patch and bench](../../../.orchestrate/evidence/CLOUDS/WP29-handoff.md) (the
file now holds the 12 December session; the 10 December figures are quoted above)

The taps cost what they do because each is a full density evaluation. In daylight a lit sample evaluates
density up to six times along the Sun's ray and six more on its three sky probes. At low Sun it marches the
bank forward and back, up to 56 steps each way.

**Local light comes from a cache (WP46).** What the local light taps produce depends on the place, the
density field and the path direction, and not on the view ray. The **local light cache** holds it, and a
lit sample reads it.

- **What it holds.** For the daylight source: the local optical depth toward the Sun from the point to
  where the local segment ends, and that segment's length, so the Sun-path read starts where the local part
  stops and each segment still contributes once; and what the three sky probes give, the sky access and the
  neighbouring density the relief compares the sample with. For the low-Sun bank: the occupied depth
  forward and back through the bank, and the forward segment's length. It holds nothing of the Sun's
  colour, the phase, the view, the march's transmission, the sample's own extinction or the ground fog.
  Those are applied at the sample, so the relief still takes the view sample's eroded density against its
  cached surroundings.
- **Where.** In the air frame, in the weather volume's own addressing: beside the fine levels and in the
  resident bricks of the coarse levels, under the same page tables and residency. Residency keeps one
  authority, and a sample finds its light where it found its density. It is not a second light-space
  product: the Sun path already is one, and a finer level of it would shear and refill as the Sun moves and
  need a residency of its own.
- **The voxel.** The cache has its own voxel at each level, which may differ from the density's. The
  starting size is the view sample's footprint where the level is read, about 3 m for each km, because the
  taps resolve a lobe at that footprint. The look decides: where a shoulder and its sheltered neighbour
  merge, or relief flattens, against the tap path at the same tick and camera, the voxel there is too
  coarse. The builder chooses the levels, the voxels, the stored format and the bytes.
- **The read.** A lit sample makes one filtered cache read at each level it blends, at most two, and at
  most one Sun-path read. It evaluates no density for light.
- **The fill.** A compute pass runs the tap code itself at voxel centres, at the voxel's footprint, from
  functions the tap path shares, so the two cannot drift apart. It writes a bounded number of voxels each
  frame. A voxel is refilled when the weather keys it was filled from are replaced, when the path direction
  has moved past a bound, and by age. The age is a governor knob in weather time, like the Sun path's.
  Under a time-lapse the bound on work holds and the cache may lag; the lapse inspection judges that.
- **Entering and missing voxels.** A brick that enters is filled before a sample may read it. Until then,
  and wherever the cache has no voxel, the sample reads the next coarser cache level, and where there is
  none, the Sun path alone. Production never falls back to the taps. The frame's record counts the samples
  that fell back, as **fallback samples**. After the initial fill a fair or broken valley pan counts none.
- **The procedural deck.** The deck's density is procedural and reads no brick, so outside the fine levels
  and the bricks a formation keeps resident a deck sample has no cache voxel, and it takes the Sun path
  alone. That is the design and not a fallback: the Sun path carries the deck's own shade, the deck there
  has no billow relief for the taps to resolve, and lighting it from the cache would make every brick the
  deck reaches resident, in bytes and fill, for no difference found against the taps (13 December, the
  broken pan). The record counts these apart, as **deck samples**: lit samples with no cache light at
  heights the deck may occupy. A sky with no deck counts none. Heaped cloud at those heights lies in a
  resident brick and is lit from the cache like any other, so the record also gives the fine levels and
  resident bricks still waiting for light, which is none once the fill has caught up. The broken sky's
  inspection compares the deck with the tap selection.
- **Both targets, one cache.** Metal and the portable recipe read the same levels at the same voxels, and
  every buffer the portable recipe binds stays inside its 128 MiB binding limit.
- **The tap path stays as a diagnostic.** A `cloud local light` knob selects the taps for a matched
  comparison, as the `cloud heaped density reader` knob selects the formation walk. It applies on every
  commit and a test fails when it does not reach the shaders. Keep it out of the WGSL files the Sun path
  includes.
- **The account.** Charge the fill's mean and peak, the voxels and the bytes on each target to the cloud
  account.

Reusing one set of taps along an occupied span, the 34.8 ms arm, is not selected. The cache removes the
same evaluations and more, and does not tie a sample's light to the ray that happened to cross it.

Try at most two arrangements of levels and voxels. If neither keeps the tap path's relief at noon and at
low Sun inside the portable limit, keep the better one behind the knob with the taps in production, and
return its takes, bytes and cost to the planner.

**The march pays for density only where cloud is (WP47).** WP47 first finishes the attribution the
12 December session left open, on WP46's build: arms switched inside one run for constant lighting, no
erosion reads, level and page reads alone, the empty-space traversal, and the march skipped. It then
reduces the largest source, toward this shape:

- **Clear air.** A span with no cloud is skipped before any density or erosion read, from the page tables'
  occupancy or the formation bounds, whichever measures cheaper. The traversal itself is charged: today
  each interval query walks the formations listed for its bin at both keys.
- **An occupied sample.** One page-table entry and one filtered read at each level it blends, at most two.
  The erosion threshold reads only the octaves its footprint resolves. The detail noise is read only by a
  profile that uses it: `cloud_full_column` samples it before the valley's heaped branch, which ignores it.
- **The look is fixed.** The reads return the density the accepted sky draws. A change that moves a
  bank's margin, opacity or relief is a change of form, and belongs to a planner.

If the attribution puts the largest source outside density, in fixed work for each ray or dispatch, WP47
reduces that instead and records it.

**What the 16 December measurements show.** With WP43–53 integrated on main at `afbaf8ab2`, two repeated
2 m capture-off Metal screens (`1920×1080`, 67% draw, `643×362` cloud layer, `apple-tile`, ordinary TAAU,
`world-light-local-volumes`, fair noon, stride two, `wind = 0`, local light cache, WP47 march and WP52
billow detail in production) under shared `gpu` load missed the 8.33 ms whole-frame median limit:
`22.425 ms` on (`10.236` and `8.557 ms` off flanks; `+12.980 ms` cloud-cost mean) and `35.018 ms` on
(`19.508` and `18.667 ms` off flanks; `+16.240 ms` cloud-cost mean). Scaled to the clean `6.31 ms` off
flank, clouds still add about `8.1–8.5 ms` against the `~2.0 ms` headroom below `8.33 ms`. Switching arms
inside one run (`THRUM_CLOUD_COST_ATTRIBUTION=3`) split the `11.091 ms` `cloud trace` median (`22.234 ms`
frame median) into ray traversal and stepping (`6.348 ms`, 57.2%; page-table DDA `11.091 ms` vs
`FormationBounds` `11.127 ms`), local light cache reads and lighting arithmetic (`2.131 ms`, 19.2%),
weather-volume level and page-table density reads (`1.326 ms`, 12.0%), erosion reads (`0.838 ms`, 7.6%),
and per-ray setup with `fill_light_cache` (`0.448 ms`, 4.0%). Switching the non-march arms
(`THRUM_CLOUD_COST_ATTRIBUTION=1`) left `MarchSkipped` (`12.723 ms` frame median) `~2.06 ms` (`~1.25 ms`
clean) above `NoCloudPasses` (`10.661 ms`), led by full-screen `cloud compose` (`NoCompose` `21.224 ms` vs
`Production` `23.475 ms`) and fixed `fill_light_cache` / `trace_surface` dispatches, while
`cloud weather volume` ran on 317/328 submissions (`0.985–1.427 ms` median, `1.120–1.619 ms` mean) even at
`wind = 0` and fixed eye — compute work that overlaps a `22 ms` frame today and competes directly for GPU
capacity once the frame approaches `8.33 ms`. [Session 5 handoff and receipts](../../../.orchestrate/evidence/CLOUDS/WP29-handoff.md)

**Coarse ray bounds, eroded-threshold occupancy and silhouette-only stepping (WP54).** Three causes keep
the sky march at `11.09 ms` under load (`~7 ms` clean):

- **Traversal and uneroded occupancy.** Every sky ray (`~58,200` rays a phase) runs lighting setup and
  enters a 64-step DDA (`weather_page_interval`) that scans all seven volume levels in `weather_page_level`
  on every cell, has no fine-level occupancy (`±9.6 km`), breaks occupied runs every `1,600 m`, and marks
  a coarse `2×2×2`-voxel block occupied for any nonzero uneroded heaped profile (`≥ 1/255`), marching weak
  aprons that erode to zero density everywhere.
- **Over-stepping and internal 3× subdivision.** Inside occupied spans the march clamps steps to
  `max(42 m, 0.0018 · distance)` (up to `768` steps) and probes ahead, throwing away the probe to take
  three `14 m` sub-steps (`4` full evaluations for one `42 m` interval, up to `72` extra steps) whenever
  `abs(probe − previous_density) · step > 0.045` inside billow interiors, while continuing short steps deep
  into opaque bodies down to `transmission = 0.001` and stalling `8×8` SIMD groups on grazing lanes.
- **Per-sample cache and aerial reads.** Each lit sample software-filters 8–16 `light_cache` nodes (`24–48`
  scattered `u32` loads), hashes visible-refresh requests even when `refresh_visible` is inactive, and
  samples `environment_aerial` on every occupied step rather than across the `0.25`-optical-depth air-part
  bound.

WP54 reduces the march across all three without changing the accepted look:

- **Eroded-threshold occupancy and coarse ray bounds.** Mark fine-level blocks or columns and coarse-brick
  `2×2×2` blocks occupied only where the peak heaped profile across a block's trilinear reach and held keys
  can survive erosion under the active `cloud billow detail` selection (above the coherence-damped erosion
  floor when enabled, and `> 0` when disabled so `PLUME_EDGE_FLOOR` holds when selected), keeping
  conservative coverage wherever a procedural deck, placed shape or Ground condensate may contribute. Keep
  a compact hierarchical or per-tile/directional `[near, far]` cloud-envelope bound inside existing
  weather-volume or layer buffers (adding no storage-buffer or sampled-texture binding beyond portable
  WebGPU's 8-storage-buffer, 16-texture and 128 MiB limits). Clear rays exit before per-ray lighting setup
  and write clear transport; rays that can meet cloud select their bounding level directly without a
  seven-level per-step scan and cross contiguous clear or occupied runs without the `1,600 m` forced return.
- **Coarse search, first-silhouette refinement and interior step growth.** Follow the *Nubis* coarse-to-fine
  march: search occupied spans with a footprint-scaled step that checks uneroded profile before any
  `shape_noise` read, refine to fine step spacing only on entering cloud from clear air (first silhouette
  or gap entry, never discarding a valid interior sample to 3×-subdivide internal density gradients),
  lengthen integration steps progressively with distance and accumulated opacity (`1 − transmittance`)
  inside thick bodies, and stop non-solar-disc rays once residual transmission can no longer visibly alter
  the sky (retaining `1e-8` across the solar disc).
- **Lean occupied-sample reads.** Blend a second local light cache level only inside the narrow
  level-handover band where both weights contribute, skip local-relief cache lookups deep inside opaque
  interiors once local light weight has faded out (using the single Sun-path read directly), gate
  `request_light` hashing on active `refresh_visible`, and evaluate `environment_aerial` only when
  accumulated travel can reach the `0.25` air-part optical-depth bound and when closing a non-empty part.
  Keep Play-phase pipeline closure and every diagnostic knob (`cloud heaped density reader`,
  `cloud local light`, `cloud billow detail`, `cloud cost attribution`) intact.

**Column-batched volume fills, occupied-only light-cache sweeps and tile-classified compose (WP55).**
Outside the ray march, three per-frame costs must also fall so the whole frame fits `8.33 ms` once the
march is cheap:

- **Weather-volume brick and fine fills.** Preserve the `30`-tick presentation delay, `15`-tick regular key
  spacing (`key_interval = 30`), and exact heaped-profile voxel values at every key tick. Today
  `fill_bricks` dispatches 12 workgroups per `9×9×9` brick, repeating horizontal bin lookup and
  `plume_column` transforms nine times per `(x, z)` column, then runs a second `occupy_bricks` pass that
  re-reads 1,728 words per brick from global memory, while `fill_volume` runs full column work in
  zero-formation bins. Restructure `fill_bricks` around a brick's `(x, z)` columns (culling the bin's
  formations against the brick once in workgroup memory, evaluating horizontal `plume_column` bounds once
  per overlapping formation across all nine heights in registers, and reducing the brick's occupancy mask
  in workgroup memory in the same dispatch without a second global-memory re-read pass), fast-path
  zero-formation bins in `fill_volume`, and skip CPU partition uploads when neither key tick nor brick
  window changed.
- **Occupied-only local light cache sweeps.** Keep filling entering bricks before any sample reads them,
  and keep refreshing ready nodes on replaced weather keys, Sun-path direction moves past the bound, and
  `cloud local light age`. Today every 15-tick key rotation (`0.25 s`) sweeps all `73,728` fine-level
  columns (`~6.5 M` nodes, most in clear air outside every held formation) plus resident bricks, consuming
  the 512-job `fill_light_cache` budget on every frame even in still fair weather. Restrict fine-level
  sweep jobs to columns reached by a held formation's support (with trilinear apron) and skip nodes in
  `fill_light_cache` whose neighbourhood holds zero cloud profile, so clear air evaluates zero local light
  taps, sweeps finish with zero `fallback samples`, and `fill_light_cache` dispatches nothing between key,
  Sun or age triggers.
- **Tile-classified `cloud compose` and lean surface carry.** Have `cloud resolve` classify screen tiles
  that carry any non-identity cloud transport or reactive coverage and drive `cloud compose` with an
  indirect instanced tile draw (`draw_indirect` on both Metal and portable WebGPU, compiled up front at
  `Layer::new` with Play-phase pipeline closure, portable binding limits and `Stops::Centre` frame-graph
  snapshots preserved), so clear-sky and opaque-terrain tiles pay zero fragment execution and zero MRT
  blend traffic; skip pure-sky tiles and on-phase lanes cheaply in `trace_surface`.

**Order.** WP43–53 are on main. WP54 cuts the sky and land ray-march cost and WP55 cuts the weather-volume
fill, light-cache sweep, surface-carry and compose cost, each proved by in-run attribution on Metal and an
unchanged look on Metal and portable Chrome, recording the `8.33 ms` frame and `1.00 ms` cloud target as
tripwires. WP29 integrates, screens and replays the result against the `8.33 ms` 2 m window limit, and
prepares the binary for WP30–31.

#### Cumulus edges and interior detail (WP52)

After the WP48–51 review fixes and before WP29 screens the release, revisit the two WP47
Metal takes at `93c996a17`. At 1920×1080, inspect these rectangles in output pixels from the top left.

| Frame | x, y, width, height | What to follow |
|---|---|---|
| `metal/descent/png/000152.png` | 878, 21, 764, 387 | Pale line around the sunset mass, smooth shaded body and the warm light passing through the underside |
| `metal/walk/png/000087.png` | 755, 96, 610, 374 | Upright wisp with soft stripes beside a much thicker billow |

Match camera, weather, tick and Sun from the take records on the integrated build. Follow the
same forms through adjacent frames even when they leave the rectangles. Compare thin and thick
regions with natural cumulus under similar lighting, holding exposure and display transform
within each comparison. Use the photographs to describe the missing cues in words. The
Burning Shores and Red Dead Redemption 2 gameplay views above set the standard for the moving sky.

**Locate the loss before changing the look.** Confirm the active form and light path for each
take. Across a thin edge, a sheltered core and a lit shoulder, follow extinction and transmittance,
then scattered light, then the resolved image. Is structure absent in the source or lost in
sampling, light transport or reconstruction? Vary one contributor at a time on matched rays.
For example, move only the Sun on a frozen bank to distinguish a lit rim from a contour tied to
opacity. Compare fresh samples with accumulated output to locate smoothing. Record which
control changes each symptom and what remains on the current build. If an intervening fix
already restores a cue, isolate that change and retain the result.

Correct the responsible stage. Preserve variation in optical thickness through the fringe and
light and shade across nested billows in the body. Keep the forms attached to the moving bank.
Sharpening the final image or adding grain cannot supply that depth. Keep weather, exposure,
coverage and the valley route fixed across arms.

**Cost.** Prefer reusing existing samples. Account for extra reads per occupied step times
occupied steps and fresh rays, any changes to refresh work and cache bytes, before choosing a
path. Retain WP47.1’s noon comparison against its production record. For the sunset contour,
shaded interior and daylight wisp, use WP52.1’s diagnosis to show which timed frames execute
the correction on the affected cloud samples. Noon can cover shared work. Where it misses a
correction, time the affected stretch of the low-Sun descent or daylight walk separately.

In each view compare clouds on with the correction disabled and enabled on the same warmed
integrated build under matched load. Replay the same camera, weather and Sun ticks in both arms
and retain the clouds-off flanks for cloud cost. Judge each view separately. Keep the
default within WP47’s cost and retain any more expensive gain as a selectable cloud quality
setting. Preserve the default’s other cues, output scale and cadence. WP29 still owns the
frame limit.

#### Gameplay cost (WP17.7)

**The frame is the limit and 1.00 ms is the target.** The deciding GPU limit at each height and extent
is the display's refresh: a warmed whole-frame median of at most 8.33 ms with clouds on, between
clouds-off flanks that fit. The presented-time rule below decides cadence. The cloud cost is the rise of
the on arm's whole-frame mean over the mean of its two off flanks, across complete refresh cycles.
Pass intervals overlap on Apple GPUs (the compose interval contains the trace), so the whole-frame rise
is the cost on record and named pass intervals only attribute it. The design aims the cloud cost at
1.00 ms. That figure came from the 1.13 ms the plume trial's 7.20 ms clouds-off frame left on
30 November; the same view measured 6.31 ms with clouds off on 10 December. It is a tripwire, as
[the project settings](../../../ORCHESTRATE.md#what-is-proved-and-how-hard) require of speed: a record
over 1.00 ms names the group that dominates and the next reduction in the log, and qualification
proceeds when the frame and cadence hold. [Plume-trial brackets](../../../.orchestrate/evidence/CLOUDS/WP17/candidate/window-timings.tsv) · [10 December measurements](../../../.orchestrate/evidence/CLOUDS/WP29-handoff.md)

| GPU work per submitted frame | Planning allocation |
|---|---:|
| Sky and land rays, with their lighting | 0.50 ms |
| All other cloud work: reconstruction, scene compose, weather-map, weather-volume and Sun-path updates, ground and far transmittance, overlay and cloud-induced work in shared passes | 0.50 ms |

The earlier three-way split gave the trace 0.45 ms, reconstruction and compose 0.20 ms and other work
0.35 ms. Removing compose changed the frame by nothing measurable, and the work outside the trace
measured 0.65 ms against the 0.55 ms the two smaller groups shared. The two groups above are the ones
the in-run switch can separate.

For WP17.7, WP30 (2 m) and WP31 (40 m) run the quiet warmed release Apple window at 1920×1080 on the built-in
120 Hz display, 67% scene render scale on each axis, ordinary TAAU, capture off. At 2 m and
40 m separately bracket the candidate with clouds off before and after. Hold camera (away from
the Sun), seed, wind, solar setting, weather progression, output, governor and non-cloud settings
fixed. Match the timed candidate's active recipe, internal extents, refresh cycle and digest to its
player view. Compare each window bracket with the same eye and scene in the merged-fair receipts. Record load, exclude
the first ten completed samples and cover whole weather-key, shadow, WorldLight and view refresh cycles after
warm-up. Save timestamps by submission, counts of fresh rays, steps, tile updates and resource
bytes. Record peak refresh frames alongside steady-state results so work cannot disappear between samples.

Report the cloud cost over complete cycles, so that idle phases and refresh peaks both count. Attribute
it to the two groups from a ray-ablated arm or named GPU intervals, and report each group's mean
against its planning allocation. Work may move between groups. The deciding GPU limit at each height
is 8.33 ms for the warmed whole-frame median with clouds on.

Repeat a contaminated bracket or a marginal crossing of the frame limit once under clean conditions. A
confirmed frame miss stops the trial. When the frame fits, inspect refresh
submissions over 8.33 ms, including WorldLight. Use the named critical-path intervals and the
corresponding scene ticks in both off arms to identify a cloud-caused crossing. For a single
suspect occurrence, repeat its complete cycle in a clean bracket to decide recurrence.

Two warmed occurrences of the same crossing trigger a presented-time measurement at the affected
height. With two frames in flight, an 8.50 ms submission can still present on its intended refresh.
Repeat the off/on/off bracket with the same candidate, settings and refresh workload, including
WorldLight and cloud shadows in the on arm. Use the Mac's capture-off presented-time witness with
GPU timing off in all three arms. Cover the same warmed scene interval in each arm, including at
least two occurrences of the suspect update in the on arm. After the sitting, WP17.7 exports the
fair traces and WP27.2 exports the sunset trial's fresh traces. For each triggered window bracket
and mandatory full-screen bracket, join OS drawable times to the game's submissions and verify
coverage of the marked interval in all three arms. From the joined drawable times, apply
the [existing cadence rule](#holding-the-displays-refresh-while-clouds-drift-wp19-and-wp20).
The candidate may lose at most one more refresh than the worse control, and its longest stall
may exceed the worse control's longest stall by at most one refresh. A bracket that holds passes
the peak check. If it fails, use the scene ticks and presented intervals to attribute excess losses
to the recurring cloud refresh. A confirmed cloud-caused cadence failure at either height ends
the trial. If the off arms cannot establish a clean fitting baseline, the witness is incomplete or
attribution remains unresolved, record the reason and leave qualification open. WP25 owns the
sky-only wind series.

**Full-screen acceptance.** Keep the 1920×1080 window above for a like-for-like comparison
with the failed run. Also run the same fair off/on/off brackets at 2 m and 40 m in actual
full-screen mode on the awake built-in M3 Max display at 120 Hz. Launch each arm with
`THRUM_MAC_FRAME_RATE=120` and record the game's requested rate alongside the panel rate.
Both must read 120 Hz for qualification. Pin the scene render scale
at 67% on each axis of the output. Use the normal full-screen output policy and log its
independent output scale, backing, drawable, scene draw and cloud extents from the running
game. An offscreen capture override or a window at 1920×1080 cannot establish these settings.
Use identical output policy in all three arms. Apply the frame limit at each height, record the
cloud cost and keep the same refresh accounting. Confirm displayed cadence at both
heights with timing off, using the OS presented-time witness and the same off/on/off rule.
Record the absolute lost refreshes and longest stall against the 120 Hz period. An off arm
that cannot sustain the baseline leaves the full-screen result open with the receipts for the
platform lead. WP25's longer wind series follows the sunset work.

### Distant heaped density

The following eight-interval column is the archived plume comparison. The [WP17 candidate](#form-selected-from-shipped-skies) replaces its far heaped contribution with local 3D volumes.

**Carry a small vertical profile of heaped optical depth in each contributing map texel.** Divide
the height between the condensation level and that texel's heaped top into eight intervals. During
the existing chord sweep accumulate the heaped excess over the deck by height. Keep its cumulative
fraction at the seven interior boundaries. The endpoints are zero and one for a cloudy column.
Use a monotone cubic reconstruction of cumulative depth with continuous slope, zero slope
at the outer edges and across empty intervals. The slope in metres gives uneroded extinction and
the value gives optical depth below the sample. Their scale is the existing heaped part of the
column. Thus a resolved gap stays clear, a chord thinner than an interval retains its optical depth,
and an entirely clear texel contributes zero. Narrow gaps within one interval can be lost.

At a world height evaluate the local segment of each contributing texel, then use the existing
horizontal filter and level weights on those densities and partial depths. Their vertical integral
is the filter's blend of the original heaped parts. The volume handover still blends density with
one weight for the column. Preserve deck composition, the placed contribution, existing erosion and
the committed query. The view trace, Sun path (including shade alone), overlay and medium coefficients
all use the common reconstruction. Check an elevated puff over clear air with room for an empty
interval, its neighbour with a clear column, and their blend. Compare uneroded vertical integrals
with the existing model-derived targets and verify that a horizontal ray under that puff stays clear
in the trace and in the coarse density used for sunlight. Removing far extinction would fail the
integral and the ray through the puff.

There is one chord sweep per refreshed map texel and only the neighbouring cumulative values for
the sample's segment are needed per read. Seven 16-bit fractions per texel would add 3.5 MiB before packing
across four 256² levels. Measure actual storage, map fill, trace and Sun-path costs on the portable
and Apple paths as applicable. The builder's loaded 1440p Metal record measured 52.2 ms for the map
and 50.9 ms for the trace in the default arm. Another chord sweep per height interval has no budget
in that record. [Puff first-frame costs](../../../.orchestrate/evidence/CLOUDS/WP17/puffs/first-frame.md).

### The Sun's path: one optical-depth product

This section describes the product's **cloud band**. With ground condensate it continues to the ground in a
[ground band](#condensate-that-meets-the-ground-mist-fog-and-low-cloud), which holds the whole path: its own
stretch of the Sun's ray, plus the cloud band's value where the ray leaves it. A receiver reads one or the
other, never their sum.

One product holds optical depth along the Sun's ray, from the top of the cloud layer down: `tau(column,
height)`, in levels of camera-following windows whose columns are Sun rays. A column is indexed by where its ray
crosses the bottom of the layer. It is filled by marching the **coarse density** along each ray, time-sliced by
tiles of columns, and stored in place. It integrates the same density in every profile and never reads the
detail noise, so its bytes do not depend on whether clouds are drawn. Over a placed cell that density is the
[shape's own](#placed-volumes), read from the lent slab, and over a heaped cell the cluster's, read from
[the weather volume](#the-weather-volume) wherever the view march reads it there.

**The path direction.** The columns follow the environment identity's true Sun, never the apparent surface
light, with one floor: their elevation is `max(Sun elevation, lowest elevation)`, a profile constant (2° in the
first profile), at the Sun's azimuth. The path direction is a continuous function of the Sun, the product is
filled at every Sun elevation, and no reader switches to anything as the Sun sinks. Below the floor the path is
a stated approximation: the optical depth of the 2° path stands for the flatter one, while the Sun's light at a
point, the phase angle and the air's own transmittance still use the true Sun. When the Sun moves, the columns
shear with it; the refresh cadence bounds the lag, and a jump larger than a bound refills the product in that
frame.

It has three readers and one meaning:

- **Ground shade.** A level's last slice is `tau` through the whole layer for a receiver below it. The slices of
  the levels are composed into one 2D field, which is registered with `ATMOSPHERE` as the Sun-path optical depth
  with its path direction ([ruling 1](#what-clouds-asks-of-other-modules)). `ATMOSPHERE` projects each receiver
  along the path direction and applies the factor once on every direct-Sun receiver: terrain, instances, cooked
  meshes, the cooked volume and the sea. `CLOUDS` never darkens a receiver.
- **Self-shadow.** A cloud sample's light is `exp(−tau)` with `tau` in two disjoint parts that add: a short local
  march of a few samples of the full density along the path direction, then the product read at the far end of
  that segment. The local part resolves lobes smaller than a column, and the detail the coarse density
  averages; the product carries everything beyond, to any distance. The sample count is a knob.
- **The sky overlay** below reads it the same way.

**The edge of the field.** The outermost level reaches the horizon of the cloud tops, so every cloud sample the
trace can reach lies inside the product; only a ground receiver can lie outside it. For those the field has a
**far value**, one number a frame: `T_far`, the mean transmittance of the outermost level's ground slice as it
stands that frame, given to `ATMOSPHERE` as `tau_far = −ln T_far`. A receiver's factor is
`mix(T_far, exp(−tau), w)`, where `w` is 1 inside the field, falls smoothly to 0 across a border inside the
field's edge, and is 0 outside. So the factor is continuous across the edge whatever lies on either side of it,
and the far value needs nothing that can become invalid. It is a mean of transmittance, not of optical depth,
because a broken sky far off lets through the light of its gaps; under a clear sky it is exactly 1 and under a
closed deck it is no brighter than the deck's thinnest column. It moves by at most one refreshed tile's share a
frame.

### Sunset lighting (WP27)

The lead’s whole-look read of the held 2 m view at `628b0d2d3` is flat, even mauve. The central
bank lacks glowing rims, warm undersides and separation between exposed and sheltered lobes.
The low bank beneath it reads as a horizontal stripe. These are the defects to replay on the accepted
fair-weather field. [Held Metal sunset](../../../.orchestrate/evidence/CLOUDS/WP26/replacement/metal-sunset/preview-1x.mp4).

**What the shipped scenes show.** In the top-left coastal sunset on slide 188 of *Nubis³*, a luminous
opening cuts between the dark overhead mass and several distant banks. Lit edges, warm underfaces
and cool overlapping silhouettes remain distinct at player size. In *Red Dead Redemption 2*’s
riders scene the cloud above the trees turns from a warm flank into shade within the same body,
while the low sunlight also reaches the land. Use the coastal sunset for drama and depth, the
riders for the direction and colour of light shared with the valley.
[Guerrilla, slide 188](https://d3d3g8mu99pzk9.cloudfront.net/AndrewSchneider/Nubis%20Cubed.pdf#page=193) · [Rockstar, riders at low Sun](https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1174180/ss_d1a8f5a69155c3186c65d1da90491fcfd43663d9.1920x1080.jpg).

**What produces the light.**

- In *Horizon Zero Dawn*, Guerrilla takes direct colour from the Sun, increases the sky
  contribution up the cloud and applies atmospheric extinction over distance. This explains
  how a distant bank can recede without losing its solar colour. The held Thrum view also
  needs directional variation across a single bank at one altitude. [Schneider and Vos, cloud colour](https://www.advances.realtimerendering.com/s2015/The%20Real-time%20Volumetric%20Cloudscapes%20of%20Horizon%20-%20Zero%20Dawn%20-%20ARTR.pdf#page=90).
- In *Burning Shores*, Guerrilla resolves density close to the sample and caches integrated density
  farther toward the Sun. Its backlit cutaway shows an interior scattering term shaped by the
  cloud profile and attenuated along the light path. Thin edges and deep lobes at the same
  altitude receive different light. [Nubis³, slides 126–141](https://d3d3g8mu99pzk9.cloudfront.net/AndrewSchneider/Nubis%20Cubed.pdf#page=129).
- Frostbite’s direct-light comparison isolates how the forward phase concentrates light around
  the Sun. Its scattering-order comparison shows light reaching a wider part of the body when
  successive orders have weaker extinction and less directional scattering. Its ambient model
  distinguishes incident sky and ground colour. [Hillaire, §§5.5–5.8, figures 33 and 40](https://media.contentapi.ea.com/content/dam/eacom/frostbite/files/s2016-pbs-frostbite-sky-clouds-new.pdf#page=35).
- Unreal exposes atmospheric transmittance at the cloud sample, a shadowed ground contribution
  and a bounded multiple-scattering approximation. Epic recommends one extra octave on cost
  grounds. These are separate controls over solar colour, light entering the base, and light
  redistributed inside the cloud. [Epic, volumetric cloud component and material properties](https://dev.epicgames.com/documentation/unreal-engine/volumetric-cloud-component-properties-in-unreal-engine?lang=en-US).

**Selected approach.** Use the shared 3D extinction and the true Sun at the cloud’s altitude.
A short path to the Sun transmits a warm beam through a thin lip, and water-droplet forward
scattering concentrates that light toward a viewer facing the Sun. The disc behind a thick core
is attenuated on the view path. Resolve lobe-scale depth locally and join it once to the cached
distant Sun path. Sample or interpolate the atmosphere’s direct RGB light closely enough to
keep the Earth’s shadow moving from base to crown as the Sun sets.

For low Sun, choose one approximate higher scattering order alongside the direct term. Reuse
the same light depth with reduced extinction, a broader phase and a scattering weight reduced
at least as much as extinction (Frostbite, equation 20).
This lets warm light reach partway into a sunward billow while an occluded crease still shows
where the next billow begins. Together the direct and higher orders supply the low-Sun solar
term. Blend their sum into the daylight beam and diffuse solution with solar elevation. Use one lighting response for procedural and
placed clouds.

At each lighting update, integrate the lent cloud-free environment into separate RGB contributions
from the bright solar horizon (excluding the direct disc), the rest of the sky, and ground return.
At an occupied sample, weight these by how much cloud lies toward each source. Reuse the local
profile and coarse directional depths at cloud scale. A protruding lower shoulder can see the
warm horizon while its sheltered neighbour at the same height receives mainly cool sky fill.
Ground-reflected light lifts the exposed base and weakens as the ground enters shadow. Apply the
scene’s exposure and aerial perspective once. A global colour grade or a fill varying only with
altitude would light both shoulders alike.

**Diagnose the stripe on the held ray.** Match the baseline camera, weather, solar hour and
exposure. Inspect opacity alone on the lower bank and through the opening, then isolate direct
light, the higher order and environment fill on those same pixels. Compare cached with resolved
Sun depth if direct light carries the stripe. If opacity already forms a shelf, inspect the
contributing density and its reconstruction before tuning light. Record which substitution
changes the stripe and predict what the player will see after the correction.
[Earlier matched controls](../../../.orchestrate/evidence/CLOUDS/WP26/replacement/controls/README.md).

#### Sunset inspection (WP27)

1. **Would you stop in the valley to watch this sunset?** The lead watches the unmarked held view
   at player size and 1× on Metal and Chrome in the ordinary valley scene. Record
   yes or no and what first draws the eye. A lead who still sees a flat mauve mass or a horizontal
   stripe returns the candidate even if individual crops look good.
2. Facing the Sun, do thin, irregular lips transmit the bright sky and catch a directional
   silver or golden lining, while the thick body screens the Sun? Follow the rim around the
   shoulder. It breaks in shadow and weakens as the view turns across the light.
3. Across one bank, can the eye follow a warm lit flank into softly luminous interior billows,
   then into a cooler recessed side? Does the underside facing the bright horizon pick up warmth
   while the sheltered underside holds cooler reflected light? Look for creases between lobes
   even where the interior is bright.
4. Below the main bank, do overlapping low shoulders and openings read at different depths above
   the ridge? Does sunlight pass between them? A continuous stripe in fair weather, or repeated
   horizontal lighting bands across separate bodies, fails. Overcast can close the openings and
   must retain structure on its underside.
5. In both normal sunset presets, do clouds belong in the same light as the land? Hold the fair
   showcase view from +3° through 0° to −6°. Do exposed crowns retain light after lower lobes
   enter shade, then fade into legible silhouettes? Compare the matched clouds-off view. Watch
   for a popping rim, smeared gap or abrupt change of lighting during the turn and descent.

**Replay and cost.** Start each attempt with WP26’s seed 39, fair weather, zero wind, 2 m eye,
yaw −90°, pitch 0° and solar hour 17.9. Retain the held take for comparison, then turn across
the Sun. Run `sunset` and `showcase-sunset-sun` at their saved views with fair weather and
repeat the latter with overcast. Keep the fair showcase camera for the twilight sequence. Match
time, weather, exposure policy and camera on Metal and portable Chrome, with WP26’s TAAU,
WorldLight and cloud shadows. Also run the fair pans at 2 m and 40 m on both targets
to judge daylight form. Unequal sunlit crowns should join shaded shoulders, thin irregular margins
should frame clear openings, and the bank and ridge edges should stay distinct throughout the pan.

For each target, trace the trial’s motion verdict to WP29.2’s takes on the release qualified by WP17.
For WP37’s hold, growth and decay, and live-bank drift, compare the active field, weather evolution
and reconstruction paths and their effective settings. For WP38’s translating turn and cut, compare
the active sampling, history rejection and display reconstruction paths and settings. Credit the
qualified take for each behaviour whose paths and settings match. Where either changes or the match
is unproven, judge the affected segment using the existing WP37 or WP38 replay on the trial.
Identify the source checkpoint and digest for credited takes alongside the trial’s own verdicts.

On the sunset candidate, replay WP17.3’s fair 10° views toward, across and away from the Sun
on Metal and portable Chrome, matched as in WP17.2. Use the same placed share and overlap.
Apply the [Low Sun row](#cloudscape-inspection) to the rim and dark core toward the Sun, the lit
and shaded flanks across it, and the lit faces looking away. The overlapping procedural and placed
clouds must agree on light direction. If the stripe repair changes density or its reconstruction,
repeat the affected WP17.7 comparisons on this digest at both heights. Locate the far shoulder
and clear opening from its seeded field, check them in the player view, and compare the affected
view and Sun optical depths at the near heap, far shoulder, handover shoulder and clear neighbour
under [WP17’s qualification rules](#form-selected-from-shipped-skies).

Keep phase evaluation per ray, reuse occupied light tiles for local depth and cache directional
environment colours across rays. The extra order adds arithmetic on the same depth. Charge all
new work, including any tile and environment updates, under the [WP17.7 protocol](#gameplay-cost-wp177).
WP32 prepares the trial and passes its visual inspection on the local trial branch. On that prebuilt
trial, WP33 times the held sunset, WP34 the descent and WP35 fair noon. On Metal use 1920×1080 output,
1286×724 draw at 67% and a 643×362 cloud layer. Chrome keeps its portable 960×540 layer at the
same output. At 2 m and 40 m, bracket each of three workloads with clouds off before and after:
the held view toward the low Sun, the original WP17 fair view, and the fair showcase descent.
For the descent, warm each arm before +3°, then replay the WP32.1 trial’s solar trajectory from +3° through
0° to −6° at the same rate on the same scene ticks in all three arms. Record solar elevation and
lighting refreshes by submission alongside GPU intervals. Charge the updates the descent triggers,
including directional tile and environment work, at their observed frequency over the full descent.
For each workload and height separately, require a clouds-on whole-frame GPU median ≤8.33 ms and record
the cloud cost against the 1.00 ms target. Apply WP17.7’s refresh-peak and cadence rules to that same workload, replaying
the descent for a moving-Sun witness.

At the actual Metal full-screen extent, measure the held sunset and the full descent at both
2 m and 40 m. Apply WP17.7’s full-screen protocol to each of the four cases. Each needs its own
off/on/off GPU bracket passing both limits and a timing-off presented-time bracket passing cadence.
Replay the same solar ticks in all descent arms. For each fair height, carry forward its WP17.7
full-screen receipts if the candidate preserves the qualified fair work and settings. Identify
the two digests and show from the production changes and active passes that the fair path still
executes the same work, including shared updates and composition. Where that equivalence cannot
be shown, repeat both full-screen brackets for the affected fair height on the sunset digest.
WP27.2 checks coverage, both off flanks and both cadence limits on the fresh timing-off brackets
and verifies the qualified WP17.7 receipts for any reused fair height. Only a passing trial advances
to the WP17.5 fixture refresh and the owner's sunset decision.
WP36 records the accepted build and WP25 scores it against that fixture.

**Attempt limit and decision.** Allow one initial candidate and one revision addressing a named
failure. Keep each checkpoint, digest, clips, cost receipts and verdict. Count a changed production
look as an attempt. After the lead’s whole-look yes, a passing inspection and clean cost
qualification, show the owner the matched baseline and candidate sunsets at player size and
record their answer against that candidate. An owner rejection, a confirmed budget miss or a
second failed look ends this trial for replanning. Pending owner feedback holds WP27 open.
Merge the verified sunset checkpoint only after the owner accepts its look.

### Cloud light

WP27’s [sunset lighting](#sunset-lighting-wp27) governs the low-Sun revision. The starting model uses
a sample's scattered radiance, integrated over its step with Frostbite's equation 17:

`L = σ · [ E_sun(point) · (S_beam + S_diffuse) + L_ambient ]`

The Sun's light at a sample is in two parts that between them hold it all, once. The **beam** still travels
nearly as the Sun's rays do. The **diffuse** light has been scattered until it has forgotten them. Both are
closed forms of optical depths the trace already holds, so multiple scattering costs no density read. The term
was chosen because it gives a cloud its brightness with nothing tuned: against photon transport it is typically
a factor of 1.75 out on a box's faces, where the four orders it replaces are 40 times too dark (parts XII to
XVI and XIX of [the proofs](#check-that-it-can-work)). It is the starting point, not a pass mark. A game changes how its
clouds are lit through a type's droplet and its water, which are the phase and the density. A builder whose
clouds fail the inspection list may also adjust the term's constants by eye (the plane's turn, the boundary
depth, the beam's lobe), keeps one term for every consumer, and says in the evidence what changed. No item holds the shader to the equations below, to the model or to photons.

- **Sun.** `E_sun` is the lent Sun light at a world position: the true Sun through the air, with no cloud factor.
  It is evaluated at the layer's base and top on each ray and interpolated by height, so a tall cloud's top
  stays lit after its base has gone into the Earth's shadow, and sunset colour comes from the sky's own
  transmittance.
- **The first order's phase is the droplet's own**: a Henyey–Greenstein lobe plus a Draine lobe (Jendersie and
  d'Eon 2023), `(1 − w)·HG(θ, g_HG) + w·Draine(θ, g_D, α)`. Its four parameters are type data.
  `thrum-cloud-model` gives the published fit from a droplet diameter of 5 to 50 µm, so a type takes its phase
  from the droplet radius its extinction comes from, and a game that wants another look gives its own four
  numbers. This lobe is the silver lining: a rim within a few degrees of the Sun, not a glow 20° wide, and a
  brighter cloud with the Sun behind the viewer.
- **The Sun is a disc, and the phase is averaged over it.** What a sample scatters toward the eye from a Sun of
  angular radius ρ is the mean of that phase over the directions to every point of the lent Sun's disc. This is
  the phase that is rendered, and it is the whole first order's, both lobes. An average of a phase that
  integrates to 1 integrates to 1, so the disc moves light about within a degree or so of the Sun and removes
  none: across 5 to 50 µm the integral is 1.000000 (part G). Its mean cosine is the point Sun's times
  `(1 + cos ρ)/2`, a change in the sixth decimal place. At the Sun's centre it is the phase's energy inside the
  disc over the disc's solid angle, which bounds the forward peak: 1,792 sr⁻¹ for a 20 µm droplet against
  2,743 for a point Sun, and 4,325 against 18,673 at 50 µm, where the lobe is narrower than the Sun. Beyond 2°
  it is the point Sun's phase to within 2%.
- **A table, because the average has no closed form.** Widening the lobe's squared angle, the rule Broadsides
  uses, loses 0.3% to 23% of the first order's energy across the droplet range; the same lobe scaled back to unit
  energy is a lobe of lower `g`, which puts up to 70% too much light 1° to 2° from the Sun (part G). So
  `thrum-cloud-model` evaluates the average in f64, by quadrature over the disc, and gives it as a table over
  the scattering angle, spaced so the degrees nearest the Sun hold most of its entries. Each row of the type
  table has its table, made at preparation from the row's four parameters and the lent Sun's angular radius; a
  type between two rows blends their tables by weight, and a blend of phases that each integrate to 1 does too.
  The renderer reads the model's table and computes none of its own. Its size is the builder's, held to the
  bound WP1 measures: 1,025 entries hold the integral to 1.0001 for a 50 µm droplet, and 257 to 1.002.
- **What the droplet gives the Sun term.** Four numbers, which `thrum-cloud-model` works out from a type's
  phase at preparation and gives with its table: the mean cosine `g`; the **forward share** `f`, the phase's
  second Legendre moment; the broad lobe's weight `w`, which is the Draine lobe's; and that lobe's mean cosine
  `g_B`. For a 24 µm droplet they are 0.882, 0.807, 0.501 and 0.770. A type between two rows blends them by
  weight, as it blends the tables.
- **What a sample knows.** `tau_sun`, the optical depth toward the Sun, as
  [self-shadow](#the-suns-path-one-optical-depth-product) reads it. `tau_col`, the whole depth of that Sun
  column through the layer: the product's last slice at the same column, and never less than `tau_sun`.
  `tau_view`, the optical depth of the condensate a march has itself crossed before the sample, which it
  holds as its transmittance; only the view boundary reads it. `s`, the path direction, a unit vector toward
  the Sun, and `μ₀`, the sine of its elevation. `ω`, the unit vector from the sample toward the eye. `h`, the
  **plane's turn**: half the type's share of cells, so 0 for a layered type and ½ for a heaped one, and 0 for
  ground condensate. The Sun term reads no depth but these three.
- **The beam.**
  `S_beam = P₁(θ)·exp(−b₁·tau_sun) + HG(θ, g·g_B)·max(0, exp(−(1 − f)·tau_sun) − exp(−b₁·tau_sun))`, with
  `b₁ = max(w, 1 − f)`. The droplet's narrow lobe turns light by under a degree, so light that has met only
  that lobe is still the Sun's beam: it thins at the broad lobe's rate alone and scatters toward the eye with
  the droplet's own phase `P₁`. Light the broad lobe has turned once or twice is still forward. It is the
  share between that and `exp(−(1 − f)·tau_sun)`, and it scatters toward the eye through one wider
  Henyey–Greenstein lobe, whose asymmetry is the mean cosine after one broad scattering and the scattering
  toward the eye. Every lobe integrates to one, so the beam scatters exactly the light it holds. What it no
  longer holds, `1 − exp(−(1 − f)·tau_sun)` of the Sun, is the diffuse light's source. Through cloud of optical
  depth 1 to 16 this is within 0.73 to 1.26 of transport from 2° to 90° off the Sun, where the first order
  alone is 0.20 to 1.00 (part XIV).
- **The diffuse light** is the two-stream solution for a layer that scatters without absorbing, with delta
  scaling and the escape function of a thick layer, taken along the sample's Sun column:

  ```
  n   = ((1 − h)·up + h·s) / |(1 − h)·up + h·s|
  μ   = n · s
  x   = (1 − g)·μ·tau_sun        X = (1 − g)·μ·tau_col
  E   = exp(−(1 − f)·tau_sun)    E_col = exp(−(1 − f)·tau_col)
  K   = (3/7)·(1 + 2μ)
  T   = min(1, (K + (1 − K)·E_col) / (1 + ¾·X))
  I₀  = max(0, μ/(2π) · (1 − T·(1 + 1.5·x) + (2K − 1)·(1 − E)))
  I₁  = 3μ/(4π) · (T − E)
  c   = ω · n                    ℓ = (X + 4/3)/π             v = (1 − g)·tau_view
  d   = x if c > 0, else X − x
  q   = B · clamp(1 − v·|c|/d, 0, 1), and 0 where d is 0
  a   = q·exp(−(2/3)·v/ℓ)
  S_diffuse = max(0, (1 − a·ℓ/(2/3 + ℓ))·(I₀ − g·I₁·c) + g·I₀·a·(2/3)/(2/3 + ℓ))
  ```

  `T` is the share of the Sun's flux the column passes and `1 − T` the share it returns, so the column gives
  back exactly what it does not pass: 0.844 at a depth of 64 under a 45° Sun, where photons give 0.845. `I₀` is
  the diffuse light's mean radiance at the sample, falling in a straight line from the lit side to the far
  side, which is why a base is darker and never black. `I₁` is its net flow, and `−g·I₁·c` is why a face seen
  square on is brighter than one seen at a graze.
- **The lit plane.** A column knows how deep it is, not which way its surface faces, and the Sun's flux on a
  surface goes as the cosine between them. The plane is set by the type and is one direction for the whole
  cloud: its normal `n` is turned from straight up toward the Sun by the plane's turn. A layered type's plane
  is level and `μ` is `μ₀`, which is a level layer exactly, so an overcast sky darkens as the Sun sinks. A
  heaped type's plane lies halfway between up and the Sun: a heap presents its top and its Sun-facing side
  together, so at a 15° Sun it takes three times the light of a level top, and its sunlit sides stay bright
  through the day. A type between the two turns its plane by its share of cells, and the weather state ramps
  a type, so the plane never changes across a cloud or in a step. This is how shipped clouds are lit: by the
  optical depth toward the Sun, with no surface found in the volume, so a sample's light falls smoothly from
  the lit side of its Sun column to the far side whatever the cloud's shape. That much is the published
  practice. The halfway turn is not: it is Thrum's own choice among the planes
  [WP3's controls](../../../.orchestrate/evidence/CLOUDS/WP3-plane/README.md) compared on Metal (part XIX), and it is the
  constant a builder tunes by eye ([risk 12](#risks)).
  No depth sets the plane. The first design inferred it at each sample, from the cloud above the sample
  against the cloud between it and the Sun. In a cloud of heaps those two depths say where the gaps are, not
  which way a surface faces: along a base the column overhead is deep and the path to the Sun slips between
  heaps, so the plane turned to face the Sun, and across the face above it the plane turned away.
  [WP3's controls](../../../.orchestrate/evidence/CLOUDS/WP3-plane/README.md) put its bright lip under a dark stripe there, at
  2.2 to 1 in solar diffuse alone, and 1.2 to 1 with the plane held level. On a uniform box the inferred plane is the
  closer of the two (part XIX), and no sky is made of boxes.
- **The view boundary.** A column is unbounded sideways and a cloud is not. Every surface the eye sees is a
  boundary, and at a boundary diffuse light falls and flows outward. Where the view ray entered through the
  lit plane or the far one, the column's own solution already ends there, and `q` is 0: in a level layer seen
  from above or below it is 0 at every sample. Where it entered anywhere else, `q` rises to 1, and the light
  is lowered toward its value at a free boundary, over a depth `ℓ` that the column's own depth sets, with the
  outward flow toward the eye added at a mean cosine of 2/3. Without it the flanks of the three larger boxes
  of part XV were 1.4 to 3.3 times transport under the inferred plane; with it, 0.9 to 1.2. `B` is the **boundary weight**, a function of
  the sample's distance from the camera alone: 0 out to the end of
  [the handover's ramp](#condensate-that-meets-the-ground-mist-fog-and-low-cloud), rising smoothly to 1 at twice
  that distance. Every heaped cloud is beyond twice that distance and takes the whole of it. A profile without
  Ground keeps the same two distances, so a cloud's light does not change when a scene adds mist.
- **One boundary rule, for every consumer.** The trace, the medium coefficients and the sky overlay evaluate
  the term at the boundary weight of the sample's distance from the camera, and that settles three cases
  ([part XVII](#check-that-it-can-work)).
  *Nearer than the ramp's end* no sample has a view boundary, whether the camera stands in the condensate or
  outside it. A boundary at the eye is wrong for a camera in the medium, distance does not say which camera
  this is, and two integrators draw one bank there, so the term reads no view depth: it is a function of the
  sample's place, the Sun and the direction to the eye, and it is the same number whichever integrator asks. A
  bank seen from outside at that range is lit on its flank as a column is, brighter than the boundary would
  make it: by 19% in the review's bank.
  *Beyond the ramp's end* only the trace draws, so the view depth is its own march's. That march holds its far
  share of the condensate from the start of its interval and nothing nearer, so a far bank seen through mist
  near the camera takes a little more boundary than the whole ray would give it: at most 0.15 of
  [the yardstick](#how-the-module-is-proved), under 1% of its radiance, with the camera in mist or behind a
  near bank, and 0.04 with the camera inside a layer that reaches every way.
  *A bank the camera walks up to* brightens on its flank as the weight falls: by that 19% between 1,000 and
  500 m, about 0.5% in 10 m at its steepest, in the one integrator, and by nothing as it crosses the ramp.
- **How far it holds.** In a level layer the reflected share is within 0.017 of transport from a 45° Sun up
  and within 0.05 from 4° to 20° at depths of 2 and more, and low wherever it is more than 0.01 out (part XII). Radiance by direction is
  within 0.62 to 1.18 of transport at 45° and 90° from a depth of 8, and 0.47 to 1.34 at a depth of 2; the
  top of a layer under a 10° Sun, seen at a graze, is 0.56 to 0.58, and face on 1.6 to 2.7. The flux of the radiance
  the term renders is 0.91 to 1.10 of the Sun's (part XIII). Over the faces of uniform boxes 12 to 120 optical
  depths across, at a Sun of 6° to 70°, with a heaped type's plane it is 0.55 to 5.27 of transport and
  typically a factor of 1.75 out: 1.48 at Suns of 45° and 70°, and furthest out on the far side at Suns of
  15° and 6°, which it draws 1.6 to 5.3 times too bright (part XIX). The plane inferred at each sample was
  typically 1.35 out on those boxes; the four orders this replaces are typically 40 times too dark there, and
  octaves at halves 14 (part XV).
  Inside 2° of the Sun through cloud of depth 8 it is 1.5 times too bright, because the narrow lobe's own
  widening is left out.
- **Once a ray.** A ray has one angle `θ` to the Sun's centre, so both phases are one evaluation a ray: a read
  of the table and one closed form, in f32 from `sin²(θ/2)` so the forward peak keeps its digits. No sample
  pays for a phase.
- **Ambient.** Sky light from above and ground light from below, each dimmed by the diffuse transmittance of the
  cloud between: `1 / (1 + ¾(1 − g)·tau)`, the two-stream result for a layer that scatters without absorbing,
  with `tau` above and below the sample taken from the column already read. Bases darken and never go black. The
  two hemisphere irradiances are integrated once per update from the lent **sky radiance**, which never contains
  clouds, so cloud light does not feed itself.
- **Cloudy sunset in the valley.** In the cloud-enabled game, the sunset presets use the visible sky
  selection and the preset's normal weather and placed share. Keep the ordinary sunset camera.
  Check the submitted selection, coverage, Sun elevation and exposure, then follow opacity and
  scattered light into the composite if clouds disappear. The gradient in the archived WP24 sunset records the appearance.
  Its `cloud_shade` field describes the diagnostic stand-in. A separate [overcast runtime
  receipt](../../../.orchestrate/evidence/CLOUDS/WP24-review/mac-overcast-runtime.json) records production
  Sky at coverage 1.0 with that stand-in disabled. Use WP27’s fresh matched Sky and off receipts
  to establish the production selection in each sunset control image. The cloudy sunset must carry the shapes through the
  same atmosphere and exposure used for the land. [Valley receipt](../../../.orchestrate/evidence/CLOUDS/WP24-review/mac-capture.json).
- **Night.** With no Moon in scope, clouds are lit by the night sky alone and read as dark shapes that hide
  stars.
- **Exposure.** The lent scale, once, as the cloud is written to the scene.

### The visible layer

The cloud layer is traced at part of the render extent and reconstructed over frames, in three passes in
`EFFECT-GRAPH`'s `after-opaque` stage. They run there so the trace can skip rays the scene already covers.

1. **Trace.** Each frame, one texel in each block of the layer is marched (a 2×2 block of a half-extent layer in
   the first profile: one ray for every sixteen render pixels). A ray steps across the air that
   [the texels it would have read call empty](#the-weather-map),
   takes steps that lengthen with distance inside cloud, and stops when it is opaque. It yields, at each stop
   below, the segment's transmittance `T`, its scattered radiance `S` already composed with the air in parts,
   and a front distance averaged by transmittance.
2. **Resolve.** Every texel of the layer's history is written each frame: the fresh sample where one was traced,
   otherwise the previous frame's value, reprojected through the cloud's own position and wind drift and clamped
   to the fresh samples around it. The history is a ping-pong pair whose producer runs every frame. On a reset
   the layer is filled from the frame's trace alone and is sharp again within one refresh cycle (four frames in
   the first profile). A stop that ends on a surface follows the stricter rule under **Carried stops** below.
3. **Compose.** At render extent: `colour = colour·T + S`. For a ray whose condensate lies in one part, which
   is every ray through one cloud, that is `colour·T + T_air·S_c + (1 − T)·S_air`, where `S_c` is the cloud's own
   scattered radiance and `(T_air, S_air)` is the lent aerial transport to the front distance. This applies
   aerial perspective to the cloud once and removes the part of the background's own in-scatter the cloud
   hides.

**Not a private upscaler.** The port decision forbids a cloud path from render extent to display extent, and
lists the march's refresh fraction and resolution among its knobs. The layer ends at render extent; the engine's
reconstructor does the rest.

**The interval a ray marches.** A ray marches condensate over one interval: from where its
[far weight](#condensate-that-meets-the-ground-mist-fog-and-low-cloud) leaves zero, or where it enters the
weather's extent if that is further, to the scene's depth or the weather's far edge. In a scene with no ground
condensate, a camera below the lowest base and geometry below it, that interval is the cloud band and every ray
meets cloud before geometry or not at all, so WP3 to WP10 build and judge it there. The trace is written over the
general interval from WP3, so that WP15 changes what it is given and not how it marches.

**Geometry: a stop at every pixel's depth.** A layer texel stands for a block of render pixels, four in the first
profile, that may lie at different depths. Its ray is marched once, to the farthest of them, and as it passes
each pixel's depth it keeps the pair it has reached there, with that distance: one **stop** for each pixel. A
stop is the whole transport along the texel's ray from the start of the interval to that pixel's own surface. It
holds everything in front of the surface and nothing behind it, wherever the condensate lies along the ray, and
nothing is interpolated between stops at different depths. A pixel on a surface composes its own stop, so a ridge
in front of far mist has a clean edge. The nearest and farthest pairs alone cannot do this: a bank just in
front of a middle surface and the same bank just behind it leave the same two pairs, and blending them gives
the middle pixel a transmittance of 0.77 or 0.67 where the truth is 0.30 and 1 (part VII). The ray is the
texel's and not the pixel's, under a pixel's width to the side, as it is for the sky. In a profile without Ground every pixel of a texel is beyond the
condensate or is sky, a texel keeps one stop, and the compose is the depth test it was. Water writes depth and
is geometry here.

**Which profile keeps stops.** Whether a texel keeps a stop for each pixel is the profile's alone. Every texel
does in a profile with Ground and none does in a profile without, whatever the weather state holds. The march, how
often a texel is traced and what a pixel composes never follow the fog amounts, the coverage or the shapes. Each
of those moves by degrees, and a layer that changed its march or its compose with one would change the clouds
overhead in the frame mist first forms. So a Ground scene whose fog amounts are all zero is drawn by the Ground
profile's march, refresh and compose. It is not held to the bytes it drew before WP15, when its layer kept one
stop a texel: a full refresh and a stop for each pixel cannot reproduce them. WP15.16 judges that its clouds
look as they do in a scene without Ground. A profile without Ground is as it was before stops existed: the same
passes, the same bytes and the same storage, which is one stop for each layer texel and none for a pixel
(WP15.15).

**A pixel of sky.** A pixel with no surface composes the transport of a whole ray, which is the stop a texel
keeps for each of its pixels that is sky. Those stops are interpolated between texels at the pixel's centre, as
the layer is in a profile without Ground, so a cloud's edge is as smooth with Ground as without it. Only a stop
that ended in the sky is a tap. A texel with no sky pixel gives none, and the weights of the other taps are
renormalised; the pixel's own texel always gives one. So transport that ended on a surface never reaches a sky
pixel, and a ridge or a nearby occluder against cloud has a clean edge from the sky's side as it has from the
surface's. What a sky pixel composes is that interpolation, and it is not the transport of its own texel's ray:
beside a cloud's edge, sky taps of 0.2 and 0.8 at weights ¾ and ¼ compose 0.35 where the pixel's own texel
traced 0.2. WP15.14 holds the composed pixel to the interpolation of the sky stops alone.

**Reactive coverage of a sky stop.** A stop that ended in the sky keeps the frame contract below. A Ground
profile may trace every texel in every frame, and that alone is no reason to call the cloud changed. Such a stop
writes what a profile without Ground writes in a frame whose history is valid: the cloud's opacity times the
size of the difference between its transmittance and the layer's history. The history is read where the cloud's
own motion carried it from, by the resolve's reprojection through the cloud's front point and wind drift, and
never at the same screen position. Three results follow. A cloud that stands unchanged before a still camera
writes none, however opaque it is. An unchanged cloud that the wind carries across the screen writes none
either: at an edge moved one texel, with a transmittance of 0.2 now, 0.8 at the same screen position a frame
before and 0.2 where the cloud's motion points, the coverage is zero, where the same position's difference of
0.6 would write 0.8 × 0.6 = 0.48 and have the reconstructor drop its history along every drifting edge. A
cloud that did change writes a part and not the whole: one whose transmittance moved from 0.6 to 0.4 writes
0.6 × 0.2 = 0.12. In the first frame after the layer's history is marked invalid, the cloud writes its opacity.

The reconstructor reads one mask, the larger of the cloud's coverage and what the sky behind it wrote. On a cut
the sky writes 1 over itself, and that stays: the mask reads 1 there whatever the cloud wrote. The cloud's own
write is the mask's value only in a frame with no cut, where the sky writes none. A cause that marks the
layer's history invalid and leaves the view's alone gives such a frame after a reset, as a knob that declares
the effect's history does, and WP15.18 reads the cloud's reset write there. Opacity written in every frame
would have the reconstructor drop its history over every cloud in every frame.

**The scene's extent.** A profile without Ground keeps the layer it was prepared with and is sampled at any
render extent. With a stop for each pixel the layer is addressed by render pixel, so it follows the scene's
extent, and its layer scale is fixed at 100%, which its controls say. When the scene grows past what the layer
holds, the replacement is prepared where the frame host prepares its own targets for the new extent
([ruling 10](#what-clouds-asks-of-other-modules)), the switch installs it and marks the layer's history
invalid, and the first frame at the new extent has a stop for every pixel (WP15.17). On the Mac the render
thread calls the contribution twice in a resize: when it collects the inputs the preparation worker will build
from, and at the switch. Neither call makes any of the replacement. In the first the contribution hands over a
job and the worker runs it, so from collecting the inputs to the end of publication the render thread creates
no texture, view, bind group or pipeline, counted by thread as
[the Mac's lifecycle](../APPLE-PRESENTATION/DESIGN.md#the-lifecycle-of-a-generation-build-wp4) counts a
transition.

**Carried stops.** A stop traced in an earlier frame is carried with the surface it ended on, by the scene's
motion for that pixel; a stop that ended in the sky is carried by the cloud's own, as above. A pixel composes a
carried stop only if it was taken on the pixel's own surface: its distance agrees with that surface's distance
in the frame it was traced, within the profile's **stop tolerance**, a share of the distance. Where no carried
stop passes, at a disocclusion, at a mover's edge and after a cut, the texel is traced in that frame; a stop
that ends on a surface is never filled from a neighbour's. In fog that stands still and is even along the ray,
a carried stop is then wrong only by the fog the
camera's own travel has crossed since it was traced, at most one refresh cycle before: 0.27 m at 8 m/s, which is
0.8% of the stop's transmittance in fog of a 130 m visual range and 2% at 50 m (part VII). That figure covers
the camera's travel alone. A bank that drifts or thins across a surface that does not move changes the stop
with no change in the surface's distance, so the distance test passes it; a carried stop is then also out by
what the bank changed in one refresh cycle, which no figure here bounds. WP15's motion inspections judge it,
and tracing every texel every frame is the fallback.

**Frame contract.** Clouds write no depth. Where a cloud holds most of a pixel it writes motion from its front
point, with wind drift, at unjittered positions; elsewhere the sky's motion stays. It writes reactive coverage
by opacity where the cloud changed beyond what motion explains. A cut, a weather seek, a profile change and a
library change mark the layer's history invalid; a knob applies the invalidation it declares.

**Segments, and the air in parts.** The trace's segment is `(T, S)` over its interval, which begins at or beyond
the handover. Nearer than that, condensate is in `ATMOSPHERE`'s view volume, integrated jointly with the air;
the two are ordered along the ray and their weights sum to one (C08). The air inside the trace's interval is
`ATMOSPHERE`'s lent transport, and the trace takes it **in parts**. A part of a ray ends where the air's own
optical depth across it, read from the lent transmittance, reaches the profile's **part bound**, 0.25 in the
first profile. Each part's condensate is composed with the air at that part's own front distance,
`T_air·S_part + (1 − T_part)·S_air`, and the parts are composed in order, so each stretch of condensate meets
the air in front of it once. A part with no condensate costs nothing. In clear air a part is 15 km long, so a
ray through one cloud is one part.

One part for a whole ray is the approximation this replaces. Its error grows with the air's optical depth
between the condensate nearest the camera and the furthest: for a thin bank at 600 m with a thick one at 5 km
behind it, the near one in shadow, it is 2.6 times [the ceiling](#how-the-module-is-proved)
in haze of 8 km and 2.1 times at 20 km. With the part bound at 0.25 the same rays, a deep bank and thin mist to
the horizon are all within a quarter of the ceiling, in haze from 3 to 244 km (part X).

### The sky the world sees

A sky with clouds must light the world as one. Three small products do it, each applied by `ATMOSPHERE`
([rulings 2 to 4](#what-clouds-asks-of-other-modules)):

- **Far aerial.** The lent aerial transport stops at 32 km and clouds reach 200 km. For a point further along a
  ray that ends in the sky, transmittance is the ratio of the transmittance chart at its two ends, and in-scatter
  is the sky's radiance in that direction apportioned by optical depth. Exact at infinity, continuous at 32 km.
- **The sky overlay.** A small cube of cloud `(S, T)` around the camera, traced in parts with the coarse density.
  `ATMOSPHERE` composes it over the sky before it filters its reflection and diffuse products. So water and
  polished surfaces reflect clouds, and ground under an overcast sky is lit grey and dimmer, not by a clear blue
  dome.
- **Haze under cloud.** One number a frame scales the air's solar in-scatter: horizontal illuminance at the
  camera with clouds over the same without. It is Frostbite's equation 22 as a scalar, with no shafts and no
  colour shift. It is what the aerial product takes in a scene without `ATMOSPHERE`'s view volume. With the
  view volume the air is lit sample by sample through the cloud factor, shafts included, and takes no scalar.

### Placed volumes

A placed volume is a cooked density volume that stands for one cell.

A placed cell is a cell of the weather field whose cloud is an authored shape and not a cluster of puffs. The field knows
the shape, so the query, the picture and the shade agree on its outline at any distance and with no camera.

- **Content.** The game cooks its library as one stacked volume product: each shape is a slab of the same
  power-of-two size along one axis, and one texture serves all shapes. A growth track is a second stack whose
  slabs are keys in time. `CONTENT-LOOP` lends both through a lease, unchanged. With each shape the game gives
  its physical extent, base height, downwind axis and **footprint**.
- **The footprint** is the shape's own column: for each vertical column of its voxels, their sum and the lowest
  and highest occupied height. `thrum-cloud-model` derives it from the voxels with one function, the game keeps
  it with its placement data, and the library's footprints are an input of the field like the type table. A
  headless server needs the footprints and never the volumes.
- **Placement by the field.** A share of cells, set by the type table, are placed cells, chosen by hash, each with
  a shape the hash picks: centred in its cell, its base on the shared condensation level, turned to the wind by
  yaw, scaled uniformly. A voxel value of 1 is the type's extinction. At most one placed cell is chosen in each
  block of lattice sites, a profile constant, and its footprint is held inside the block, so no point has two
  placed shapes over it. A share of 0 is a sky of weather alone, and a share of 1 a sky whose every heaped cloud
  is a shape. None of this depends on the camera.
- **Placement by the game: directed shapes.** A profile places shapes by the field's hash or by the game, never
  both, because the weather map names one shape a texel. In a directed profile the placed share is 0 and the
  weather state holds a bounded list (16 in the first profile) of directed shapes. Each has a stable id, a centre
  in the air frame, a library shape or growth track, a yaw, a uniform scale, and two targets from 0 to 1: its
  **envelope** and, on a track, its **growth**. The state moves both toward their targets over the response time,
  as it does every parameter. A shape is added at envelope 0 and dropped when its envelope and its target are
  both 0, so it forms and thins and never switches. Its base sits on the shared condensation level, and it drifts
  with the wind like every cloud; `thrum-cloud-model` turns a world point at the current tick into the air frame.
  A directed shape is a placed cell in everything below: its column is its footprint and adds to the cells and
  deck around it. The state refuses a shape whose footprint would overlap another directed shape's, or one beyond
  the limit, and returns the refusal to the game, counted. With coverage at 0 the sky holds the directed shapes
  alone.
- **The query.** Over a placed cell the field's column is the footprint read at that point, scaled by the cell's
  envelope, and it adds to whatever other cloud is there. That is the bound of
  [what a query promises](#one-weather-field-in-the-air-frame), with the shape's true outline: zero outside
  the silhouette, the shape's own depth inside it.
- **Two forms, one march.** A placed cell is drawn in two forms of the same condensate. The **volume form** reads
  the lent slab; its uneroded column is the footprint, exactly, because a column of voxels sums to its footprint
  texel. The **column form** spreads the footprint's column over the type's vertical profile between the
  footprint's lowest and highest heights, like any weather-layer column. The weather map texel names the slot
  and the volume form's weight, which is 1 near the camera and ramps to 0 across the edge of the placed range;
  the two weights sum to one. Each form is bounded by the footprint at every point, so their blend is at every
  weight, and what is drawn over a point never depends on the camera by more than the bound allows. The same
  function feeds the Sun's path and the overlay, so a placed cloud is lit, shades the ground with its own
  outline and is reflected like any other.
- **A shape's shade is its volume's.** The Sun's path integrates the coarse density of the forms that are
  drawn, with the weights the weather map names: the lent slab wherever the volume form has weight, the column
  form elsewhere. A footprint cannot stand in for the slab there. It holds each column's sum and its lowest and
  highest heights, and not how the density lies between them, so two shapes with one footprint can differ along
  a slanting ray: in the review's pair, a transmittance of 0.02 against 0.57 at a 45° Sun, where a path made
  from their footprint gives 0.24 for both (part H). So Shade needs the volumes wherever a scene declares
  Shapes, with the trace or without it. The map writes the slot and the weight from the camera, the placed
  range and the lease, and never from whether the trace is declared; a scene with Sky off therefore integrates
  the same slab with the same weights, and its ground field is the same bytes.
- **Read at the slab's finest level.** The Sun's path samples the slab along each column's own ray, at the
  level the voxels were cooked at. A slab averaged to the column's width spreads an opaque shape's shade past
  its outline: for a cumulus of 20 m voxels under 80 m columns, the ground factor is 0.01 to 0.05 RMS from the
  volume's own with the finest level and 0.11 to 0.18 with the averaged one at the type's extinction (part H).
  Between columns the product interpolates optical depth, as it does for every cloud.
- **A cell in its column form is shaded through it**, in every profile: past the placed range, beyond the
  capacity below, and while no lease is resident. That shade has the footprint's outline straight down and its
  heights, and is 0.04 to 0.14 RMS from the volume's own on the ground under a slanting Sun (part H). It is a
  stated approximation, used where the cloud itself is drawn that way.
- **Reading a slab.** The march samples no level coarser than the one that holds one texel a slab, and holds its
  coordinate along the stacking axis half a texel of the coarser level it reads inside the slab. Up to that
  level every texel is an average of one slab alone; the next level averages neighbouring shapes, and is never
  read. A cloud too far for that level is past the placed range and drawn in its column form. Growth keys are
  read the same way, and two keys are blended by weight, never filtered along the stack.
- **Life.** The cell's envelope drives both forms' opacity and edge erosion, so the cloud forms and thins with
  its cell. A growth-track instance blends its two keys around its age, or around its growth where the game
  directs it, and its footprint is the same blend of theirs.
- **Capacity.** The number of volume-form instances is a profile limit checked against the capability record.
  Placed cells beyond it, and every placed cell while no lease is resident, are drawn and shaded in their
  column form, nearest first, and the refusal is counted and reported. The query is the same either way.

### Rolling ground mist and passing bodies

Follow a tongue of mist across a dark trunk at walking height. Wind
moves it down the shore. Behind a boat, air comes down through the
centre of the wake and rolls up at its sides. The wake keeps moving
after the boat has left. The air is smooth again a few seconds later.
Withhold the disturbance and compare the same body, water and sky.
The control for cooling retains the path of the Sun.

#### How droplets form

A radiative row can take a surface and a sounding through
`GroundState::set_surface_air`. Step it with `State::step_day`.
Keep the local parcel when the incoming air, surface temperature or
fetch changes. The surface tells us which process is available. Over
water, mix with saturated air at the water temperature. Over ground,
remove sensible heat according to the integral of radiative cooling.
The true solar elevation, cloud cover and wind control this integral.
Both processes can produce [fog](https://geo.libretexts.org/Bookshelves/Meteorology_and_Climate_Science/Practical_Meteorology_%28Stull%29/06%3A_Clouds/6.08%3A_Fog).
A warm lake and a hollow under clear skies exercise different routes
to saturation.

At the pressure used at the base of the storm, mix total water per kg
of dry air and liquid-water temperature. The latter is air temperature
less the heat of evaporating the liquid divided by heat capacity.
Both are linear under mixing. Together they conserve moist enthalpy in
the constant-pressure approximation. Solve for a nonnegative amount of
liquid that leaves the vapour at saturation after latent heating.
Evaporate all liquid if the mixture would still be dry. Use the same
saturation curve as the storm. Start with the shared inverse of
saturated enthalpy described below. Write the balance residual as
`q_total - L - q_sat(T_dry + K L)`. Its negative reciprocal slope is
`dT/dh = 1 - K dq_sat/dh`, where `h` is moist enthalpy divided by heat
capacity. Take the slope from the same two knots as the initial
estimate of liquid. For one reservoir evaluate the pressure law twice
to correct that estimate after the initial dry test. Report the
local temperature, vapour ratio, suspended water and sensible heat flux.
Use that flux for the overturning speed. When heat and water exchange
are disabled the caller can still set the flux.

This is one ventilated parcel per row. Use a constant
[bulk transfer coefficient](https://agupubs.onlinelibrary.wiley.com/doi/full/10.1029/2022JD037219)
of 0.0013 for heat and moisture. Treat the lower quarter of the
layer as the contact depth, include gusts at 0.3 m/s, renew the air
over a fetch at the committed wind speed and entrain some overlying
air. These are closure assumptions. Integrate the linear rates over
the step, including the exponential cooling transient. Quadrature of
the buoyant speed gives cumulative rise. The row retains this supply, including
liquid in excess of its capacity. Write `r` for the suspended water
divided by the capacity, capped at one. Use zero peak and depth when
dry. In stable air, depth and peak both scale with `sqrt(r)`. Mix
this depth towards the full mixing height in proportion to convective
energy. Divide `r` by the resulting fraction to get the peak. Thus
buoyancy can lift and dilute an existing wet layer at constant supply.
`GroundState::envelope` gives the two fractions. Both weather samples
and GPU light paths use them. Terrain pooling, taper and local mixing
modify the spatial distribution. The target is the mean over flat terrain before
those losses or gains. Individual columns vary.
A closed water budget for the lake, carried precipitation, ice fog and
spatially varying surface temperature remain outside this approximation.

#### Heat under broken cloud

A caller can give the ground absorbed sunshine and thermal losses in
W/m² through `GroundRadiation`. Apply them for the elapsed weather
interval after committing the wind. The reference loss is the outward
flux at air temperature under a clear sky. Use the same temperature
for the loss beneath the actual sky. The surface cools towards the
fraction of its full night deficit given by

```text
(calm × sky loss − absorbed sunlight) / clear loss
```

Limit the fraction to one on the cold side. For a negative target
the surface can reach air temperature before the step ends. Solve for
that time in the exponential response, integrate exchange to it, then
finish at air temperature. Extra heat cannot warm this surface above
the incoming air. Overhead cloud can thus delay condensation at dusk
and slow clearing after sunrise. The air and the cold surface retain
the history when sunlight returns. Prescribed fog and the simpler
elevation-driven cooling schedule keep their original inputs.

The hollow uses one horizontal station at the lake datum. Take the
liquid layer from the same headless weather state as the cloud view,
every four seconds of weather. A late join replays the preceding
steady forcing. Changing coverage in play changes the next reading.
Each observation takes two cosine-weighted directions through the
layer with 12 midpoints each. Average longwave loss over the last
32 observations, or the available history if shorter. Compute clear
[sky emissivity](https://gmd.copernicus.org/articles/15/8349/2022/)
from air and dew point using Brutsaert's expression, and approximate
the emission from cloud with the temperature at its base. Use grey
absorption at half the visible optical depth, a closure for liquid
drops about 10 μm in radius. An empty layer contributes no additional
longwave flux.

For sunshine use a separate ray towards the current Sun with 64
midpoints in daylight. Use continuous supports before erosion, the
liquid slab transmission from the cloud light model and a surface
albedo of 0.2 with the [Haurwitz estimate](https://pvlib-python.readthedocs.io/en/latest/_modules/pvlib/clearsky.html)
of clear horizontal irradiance. The control admits all of that
clear-sky solar input with the same albedo. Both skies cast the same
visible shadows. No image, exposure or camera feeds back into the
heat balance. The work is independent of viewport and GPU quality.
It scales with the number of parcels, and with simulated time before
a late join. Keep one frame buffer for the observations.

This isolates one [part of the radiation balance in fog](https://acp.copernicus.org/articles/17/10811/2017/).
It omits terrain masking of the station, fog's own exchange of
radiation, soil layers and a spatially varying surface heat budget.
Direct light can change sharply as a gap crosses the bank. Heat and
liquid water must still be continuous.

#### Resolving the shallow cloud above the bank

Follow the same deposited thermal through the coarse light field,
the heat station and the view. A parcel's smooth outer cells stand
for mixtures of cloudy and clear air. In the view and nearby light
samples redistribute the cell's mean liquid fraction `f` between
filaments and openings. Use the existing two samples of advected
billows. A quintic smooth step from 0.126 to 0.806 approximates the
cumulative distribution of their mixture. Check that fit on the
actual device textures.

For a uniform rank `U` use `saturate((U - b) / w)`. The partial mixing
interval covers 30% of ranks at half fill. This is a closure. With
`t = min(f, 1 - f)` the area under the clipped linear ramp gives

- `s = sqrt(2 w t)` when `t < w/2` and `s = t + w/2` otherwise
- `b = 1 - s` below half fill and `b = s - w` above it.

The expected fraction is then `f`. Individual edges and finite volumes
can depart from it. Blend back to `f` across the first two mip levels
of the smaller billows. Keep the existing response in the deep front.

Even several kilometres away, a shallow layer seen obliquely can
resolve the vertical spacing between successive samples. Adjacent rays
share an error if they always visit the midpoint. Retain the quarter
and three-quarter phases until a pixel spans that projected spacing,
blending to midpoint over the last half. This keeps the same number
of steps, texture reads and history samples. Check against a denser
trace through moving cloud in both wall time and weather time.

#### Wind turning over water

An active surface parcel tracks the difference between the displacement
of air above and below it. The difference tends towards 12% of the wind
times a mixing time. Mix over one row depth at the combined mechanical
and convective speed. The ratio of convective to total kinetic energy
sets vertical coherence. Relax both the offset and that ratio over the
mixing time. These are closure assumptions for a shallow layer.
Reversing the wind therefore bends columns already present. The forcing
does not rotate the entire noise field round a distant world origin.
Selecting prescribed ground amounts hides these controls and leaves
the underlying parcel evolving.

In the lake wind passage, prepare both spectra on one wave basis. At
the committed boundary, water publishes a power transition. Use its
wind vector at the same endpoint for cloud travel and air renewal, and
its response fraction to mix the incoming temperatures and dew points.
The local heat and water reservoirs persist. Only the received sounding
differs in the control. The wind vector is uniform over the lake. The
new air enters at the upwind edges of the surveyed footprint.
Wave interactions and live wind waves currently have separate water
paths. The wind shift observes the open wind field from a stationary
view. The crossing and wading passages exercise interactive water
at steady wind.

#### Moving air across a shoreline

A regional parcel has a prescribed fetch. For a finite footprint, call
`GroundState::resolve_surface_air` on that row with the same `Surface`
the light and visibility queries use. Refresh the wet area on a change
of water level. Retain the moving air on a refresh of the same lattice.
Use `Affinity::Any` for an over-water source whose plume can move over
land. In the wind comparison, the surface covers 106 × 124 m. No
condensate originates in a draw call or a camera motion.

On each of 16 × 16 cells keep two pairs of conserved variables. The
contact layer and its overlying air each carry liquid-water temperature
and total water. These four doubles take 8 KiB. Determine the water
fraction of each cell from 8 × 8 samples at setup. Renew the upper air
slowly over 30 minutes. Replace the regional wind renewal term with
resolved transport. Take the incoming sounding at inflow and allow
free outflow. Ventilate the contact layer from the air above it.
Use the same exchange coefficient as for a parcel, acting only over
the fraction of the surface supplying heat and moisture. Include
mechanical mixing in the ventilation. Keep the integrated overturning
phase and the filtered shear coherent across the area.

Advect along X and Z in turn by the committed wind displacement.
Use a [limited linear reconstruction](https://faculty.washington.edu/rjl/slides/fvmhp/fvmhp10_hires.pdf)
of each conserved variable with monotonized central slopes. For motion
by a cell fraction `f`, the overlap integral is the linear blend of
this average with the upwind average, plus
`0.5 f (1 - f) (slope_upwind - slope_here)`. Neighbours share a single
interface flux. Split exchange around the sweeps. Limit travel per
sweep to half a cell to sample the changing contact area. If the
interval exceeds a complete transit with constant forcing, integrate
the arriving air through the last transit. This bounds the work at 32
sweep pairs. The ordinary fixed tick needs one.

At the same pressure, saturated enthalpy in temperature units is
`T + K q_sat(T)`. Invert this monotone curve once using the existing
mixed-phase pressure function. Look up the saturation mixing ratio at
a spacing of 1/32 K of enthalpy divided by specific heat. This replaces
a root solve in each cell. Test the liquid content and temperature
against the corrected parcel solver. Compare the latter with an
independent bracketed solve across the legal temperature range,
including both sides of saturation. Phase adjustment follows transport. The
wind can bring moist air ashore. An island interrupts the supply.

`surface_air` reports area means and a liquid-weighted response for
a resolved row. `envelope` bounds all cells. For a point use
`envelope_at`. Interpolate the capped supply and the three wake
coefficients weighted by supply. Fade to clear outside the outermost
centres over one cell. The analytic column, visible volume and Sun
rays use this same field. A local disturbance can clear the nearby
air but does not deplete the regional store. This shallow model omits
vertical wind profiles within a cell, lateral wind variation, terrain
diversion of flow, droplet settling and two-way water loss.

The resolved field adds 8 KiB of projected values and 2 KiB
of wet fractions in double precision. Upload four floats per cell
in the existing storage binding. A resolved wet row uses 4,272 bytes
including its header. A regional or dry row uploads 160 bytes and
skips all cell reads. Storage reserves the full record per row.
A resolved wet row takes four extra reads per density sample.
There is no additional GPU pass or separate simulation for a second
view.

#### Light escaping shallow mist

Keep the droplet phase, the diffuse terms and the joint view transport.
For a surface parcel, estimate the chance of a second wide deflection
before light leaves the local layer. For each vertical optical depth
`v` above and below the sample and broad fraction `b`, average
`1 - exp(-b v / μ)` over direction cosine `μ` from zero to one with
two Gauss-Legendre nodes. Give both hemispheres equal weight. Scale
the second phase by this probability. Attenuate the sum of first and
second phases along the solar beam by `exp(-b τ_sun)`. This estimates
escape from a local slab using the eroded density. Horizontal openings
and higher scattering orders remain approximate. Prescribed banks and
clouds aloft retain their own light model.

#### Light returning from water

If the wet surface nodes agree within 1 mm and the eye is above them,
evaluate the solar kernel toward a second eye reflected in that level.
Each near sample shares density, ambient source and solar depth between
the two directions. Re-evaluate the phase and the view of the lit
boundary before accumulating the cell. The two eyes have the same
azimuth from a given point, so they share the twilight limit. Keep the
Sun-path optical depth in both kernels. The auxiliary channel of the
existing medium carries the reflected response. Let the [view volume](../ATMOSPHERE/DESIGN.md)
weight both by the same combined scene and band visibility. Applying
the band here as well would attenuate partial shadows twice. Its plane tag
is valid only for the current active field. Cache the reduction over
wet nodes until the surface changes. An empty field, a dry survey or
several levels turn the tag off.

#### Solid receivers seen through mist

Share the opaque light step with the hull, dock and shore contributions. Supply
the authored material, normal, direct beam and any light transmitted through
foliage. Keep the local light query, sky response, aerial transfer, exposure and
storage in the forward shader. A submerged receiver uses the [same atmospheric
transfer at the water gather](../WATERS/DESIGN.md#optics).

At launch the High and Ultra weather passages request the portable screen-space
contact estimate over 0.6 m, roughly the reach of a seat, rail or bank recess.
Low, Medium and a custom set of water levels leave it off. Use the actual
previous transform and depth to accept a history sample. The loss is limited to
the transmitted indirect component. Sun, lamps, emission and the light scattered
by mist stay intact. The reflected view has its own projection and never borrows
the other eye's contact history. Charge the depth, gather, resolve and forward
reads separately. Compare the same camera in motion with the request off.

#### Displaying the weather passages

Use the [V4 filmic response](../../design/RENDER-SPEC.md) in both arms of the weather
passages, for air, land and water alike. The same choice covers the storm coast, the
open sea, travelling mist, the moonless night and the high pass. Any sky game can choose
this response with `SkyGame::with_sdr_tone_map`. The coast, open water and river walks
share the same launch choice, including nightglow and contact visibility. Preserve
each exposure path. The walks retain their 1.25 EV compensation and weather uses
zero compensation with the incident meter. Exposure zones still see the metered
scene before the display. Direct and reflected light, optical depth, exposure, temporal
input and the scattering field are independent of this choice.

A first trial put the same contrast increase into very dark surfaces as into sunlit ones.
It lost shadow detail on the moonless walk. Keep the low-light grade through two stops
below grey. Compare that walk as well as a lit cabin against bright mist. A change to
the highlight response can restore detail in a bright bank. It cannot remove light that
has scattered between the observer and a hull. Check the latter in linear radiance.

#### How the air moves

Enable `Ground::with_rolling_mist` for turbulent rows. Use the same
wind transport as the deck and the same solar cooling, humidity and
terrain support as ordinary mist. The supplied upward sensible heat
flux sets a [convective velocity scale](https://www.inscc.utah.edu/~krueger/5220/5220lecture4.pdf#page=13).
Its integral and 14% of the path length of the wind, divided by layer
depth, set the number of turnovers. Fold the material through horizontal
and vertical shears. Each component depends on the other two coordinates.
For live surface air split a
[Taylor-Green roll](https://www.iist.ac.in/sites/default/files/2025-06/taylor_green.pdf#page=1)
into two shears in diagonal coordinates. Each depends only on the other
coordinate. Alternate seven shears with weights
`cos(iπ/7) − cos((i+1)π/7)` for `i = 0…6`. The two sets of weights
each sum to one. The symmetric composition preserves area and limits
the drift across the bottom and top of the layer. Check both walls
and the interior against 64 midpoint steps of the coupled flow.
Phase may vary along the third axis. Use the filtered wind shear and convective speed fraction for
the strength. These are short displacements of the moisture field.

The broad moisture field turns over more slowly than the detail. For a
surface parcel, combine three scales with relative amplitudes 1,
`1/sqrt(2)` and 1/2. Their standard deviation together is about 1/4
given independent smooth lattice values. Approximate a percentile `u`
with a smooth step spanning four standard deviations. A local fill
height `u³` has mean 1/4 for uniform `u`, matching the contact depth.
At relative height `v`, the surviving fraction averages `1 - cbrt(v)`.
Use that for the smooth part of the row and its coarse representation.
Smooth the threshold across a contact depth. The fine detail, mixing
rates and diffusivity are modelling choices. The analytic column
remains an upper bound. The regional overview can use a smooth mean
in its larger cells. The local light band, point extinction, visual
range and the view volume resolve individual moving wisps. Choose
`Density::Full` for a sight line through them.

Call `State::stir_air` for each swept cross-section after the weather
step and before publication. In the air frame a co-moving body has
no sweep. A finite line of [vortices](https://www.graphics.stanford.edu/papers/vortex_particle-sig05/)
represents the displaced air. In units of the spreading core radius,
use the curl of half the cross product of axial impulse and offset,
weighted by a quartic in squared distance. This gives a forward core
and a return flow. Near the surface a second stream function turns
air down the centre and up at the sides. Reflect both at the local
tangent plane to cancel normal motion.

Sum these curls **before** following the air backwards. A single
straight step across a turning flow can cross the surface and sample a
parcel twice. Integrate the combined impulse over a normalized interval
in two half steps of fourth-order Runge–Kutta. Evaluate the replacement
rate at all the same points with the same weights. This approximates a
volume-preserving flow on the wet side of the boundary. It assumes
the surface is locally flat and neglects feedback into the wakes.
Overlapping bodies with large impulses can still exceed the accuracy
of this bounded integration. Test the volume change of a small box
through the core, both rolling shoulders and the contact plane.

As an eddy grows from width `w0` to `w`, the original core occupies
`(w0/w)²` of its cross section. For a fast sweep, take the spread from
0.7 body radii to one radius over four radii of relative travel. Accumulate
the negative logarithm of the core fraction with the same compact kernel
and arc length normalization as motion. The roll beside the surface also
draws air through the wake. Count one exchange per core width of downward
travel, weighted by the broader shear profile. For the quartic kernel
`f` the profile `−2 df/d(r²)` has the same line integral, 256/105.

Sum both rates over the backtrace and exponentiate once to obtain the
fraction of original air. Estimate the clear fraction of the incoming air
midway between the two parcel heights. That lets the centre draw from
drier air above and the sides carry damp air up from the water. Only
clear air brings in the outside sounding. Wet air keeps the existing
liquid. The same heating, evaporation and saturation
calculation as the parent parcel determines how much survives mixing.
Approximate [droplet mixing](https://acp.copernicus.org/articles/16/9235/2016/)
at fixed effective radius. The wake redistributes and evaporates
existing liquid within the row's envelope. It cannot seed a dry column.

For a wet row on a weather tick, locate the clearing fraction in
20 bisections. Evaluate the equilibrium at a quarter and three quarters
of that fraction. The endpoints and those two values give a cubic in
the fraction of outside air. Share its coefficients between headless
and device consumers. The 20 sign checks use the same enthalpy
table. Within `1e-8` kg/kg of the threshold a single reservoir checks
saturation directly. This interval covers over ten times the largest
interpolation error in the temperature sweep. The two intermediate
parcels use the same equilibrium solver as their parent. Each active
sample evaluates the cubic with two coefficients.
The weather parcel remains a regional reservoir. The local disturbance
dies as the wake is advected and dissipates.

#### Cost and ownership

The weather state owns air motion in world axes. Use its integral
of horizontal wind for both advection and the velocity of a body
relative to the air. Submit previous and current world positions once
per simulation step. A replay without rendering must produce the same
field. Rendering consumes each published state and shares its result
with the existing optics and light transport. This is a reduced model
of droplet motion and mixing. It supplies no air forces to physics.

A normal view already has 160 × 90 × 40 near cells. A separate dense
velocity field covering even 100 × 100 × 6 metres at 25 cm pitch
would need 3.84 million cells, 30.72 MB for one four-channel half
precision field, and several sweeps per tick. Instead keep samples
of the displaced air spaced by 0.85 body radius along each path.
The CPU bounds the history at 96 samples for the whole field, about
21 KiB at capacity, and allocates it only when disturbed. Keep each
release with its derived kernel. Recompute the kernel when the release
grows and once per transport step as it ages. Repeated probes along
one path then share the square root, logarithm and exponential. A section at 4.7 m/s with a radius
of 0.76 m produces 7.3 samples per second and retains about 38.
Retire the least remaining lifetime first on overflow and count it.

Bound the GPU work by the wet part of the layer and the footprint
of the wake. Each bit in the 24 × 24 grid marks a kernel whose
horizontal support disk reaches that tile. Visit set bits in release
order. Pair the real and reflected heights in one kernel evaluation.
A disturbed frame uploads the same 13,840 byte grid at every quality.
The complete uniform uses 13,904 bytes of the portable 16 KiB limit.
An undisturbed frame writes only the 64 byte header.
Stop the first time a half step starts outside the disturbance. A
point inside both steps needs eight traversals of the local mask.
Even 38 kernels at every near sample would cost over 21 million
evaluations per traversal in one view. Track the cost of the empty,
rolling and disturbed layer separately on Metal and portable WebGPU.
Keep air motion independent of display settings and history resets.

#### Passing through a wake

In `crossing.follow` a stabilised camera rides the launch. In
`crossing.pair` it rides the second launch and looks back as the first
turns across its course. Both the headless sightline and the rendered
camera use the hull pose at the display phase. On each simulation tick
the six stations on each launch sample the incident lake. The craft
supply pressure and foam to one water patch and a swept cabin section
each to the air. The control withholds only the air sweeps. It retains
both hulls, their pressure waves and the same view. The test checks
separation, intersection with the older wake in moving air, capacity
and reset. The hulls do not sample the rendered interaction wake in
this comparison. Check contact against the final surface separately.

#### Long travel

Keep fine detail as the wind moves the material hundreds of kilometres.
For each rolling row, separate whole pairs of cells from the local phase
in X, Z and time. A pair spans one period of the roll. All lattice
frequencies are multiples of a hundredth. Address them with integers
in hundreds and units. Only the local fraction, body displacement and
shear need floating point. Carry two parts of the inverse spatial scale
for the conversion to cells. This adds 48 bytes per row and keeps
a passing body's centre near its physical position by applying
presentation travel in double precision before upload. The Metal
probe repeats the comparison with the headless field after half a
day and another six days of wind.

#### Mist under a moving front

Both sky routes accept `Shade::with_ground`. For a travelling front,
request the scene medium with `SkyGame::with_sky_overlay(Some(aerosol))`.
Publish one state with the same tick as the scene. The sky supplies the
overhead optical depth. A local band integrates the additional path through
the shallow layer, including the shadow of nearby terrain. Receivers use
the same depth on the bed, at the launch and in the view volume. The band
moves by whole cells of two metres, fading to the overhead result in its
outer 16 metres. Its top sits at least a metre above the deepest supported
column. The front uses full local density for this smaller band. Assume the
upper source sits above the local layer. A deep cloud in contact with the
bed needs a single source allocation across the overlap.

Across a near view interval, take evenly spaced samples of local extinction,
direct scattering and sky light. Use the same weights throughout. Low,
Medium and High allow up to 2, 5 and 10 samples respectively and take up to
4, 7 and 11 steps towards the Sun. With five intervals per doubling of
offset distance, the front cells need few samples. Spend the difference in
the long cells toward the back. A full forty-interval column then takes at
most 74, 153 and 252 view samples, down from 79, 154 and 259 on the old
quadratic grid. The upper bounds precede empty-space skipping.
Every path uses the same phase table,
weather and wake. The common air integral applies extinction and in-scatter
once up to each visible surface, including water. Always write the band
and view coefficients, including empty cells after a bank has passed.
When the overhead source is empty, skip the late cloud trace and the draw
that reads it together. Retain the shared shadow and reflection updates.

The `crossing` comparison starts a cabin launch underway after five
minutes of exchange with warm water. `crossing.pair` puts a second launch
on the lake and carries the camera on it. The hull supplies a submerged
waterplane and drag power to the lake. The same pose endpoints drive the
view and sweep the projected front of the launch through the air.

For the powered crossing, approximate the incident direction by the bow
axis. Integrate the projected area from the loaded waterline up to the sheer
at each pair of narrowing offsets. Include the rake of the stem. Above
that contour add the casings, closed windscreen and roof, excluding their
overlap with the bow. Preserve the frontal area and first moments with
one equivalent disk, about 3.141 m² centred 1.60 m ahead of the origin,
1.30 m above the hydrostatic stations. The fixed section is prepared once.
Rotating the arm with each endpoint includes the bow's swing during a
turn. Treating the hull centre as the point of first contact was about a
third of a second late at 4.7 m/s. The air frame still owns relative travel,
entrainment and decay. This head-on section does not model a crosswind
dominating the advance speed or a stopped launch lying side to the wind.

The weather supplies the lake wind. `crossing.control` withholds just
the sweep. Read both the band and the local coefficients in the submitted
Metal frame. Expect a gain and loss of density in the trail, matching
conditions at release and a change in visible pixels as the boat passes.
The camera stands in the shallows looking along the wake.

`crossing.pair.broken` places the hollow's elevated cloud layer over
the two launches. The wind aloft moves the cloud while the same light
surface wind, humidity and lake drive the crossing. The bank's thermal
station remains in the hollow. Do not select the live wave transition
from `drift` here. That path removes the interaction patch the boats need.
The [visual battery](../../CAPTURE.md#visual-battery) pairs this short
visit with the full passage of a rain front on the coast.

#### Pressure and trim on a fixed clock

At each endpoint, publish the vertical water reaction once over a rectangular
waterplane. Centre it on the launch, use the transom arm and working half beam
(2.43 and 0.82 m), and spread each edge by a unit-integral tent. Its standard
deviation is the immersed depth to the keel, 0.378 + 0.46 m at this
[load](../WATERS/DESIGN.md#displacement-from-the-loaded-shell). This approximates
the loss of short pressure waves with depth and preserves the total force.
The interaction solver evolves H = η + P/(ρg) for this load. Its static
depression is already excluded. Neither rendering nor the asking body's query
adds a second correction. The rounded loads used by the general fleet retain
their existing query correction.

The launch's six stations need a repeatable pressure response even when no
frame is drawn. Project the same endpoint loads onto 840 conjugate mode pairs
of the 64 m near window. Integrate the linear change in pressure with the
gravity oscillator at each frequency. Omit the uniform mode, use the same
0.997 decay per 60 Hz tick, and reset the previous pressure at release.
Evaluate the pressure head at the previous pose of both hulls before advancing
either one. Add it to the incident immersion for hydrostatics and wetted drag.
Velocity damping still uses incident water. The GPU owns the visible wave
and query fields. The force projection stores only 40,320 bytes of mode
history, reuses separable station phases each tick and requires no readback.
It omits wavelengths below 3.2 m along each axis and assumes still deep
water. Its periodic domain limits it to this short lake passage. It does
not resolve banks, varying current, planing lift or an attached spray sheet.

#### Seeing through the launch

Keep the wheelhouse open between its posts. The roof, door, seats,
controls and window surrounds share the hull pose in the opaque draw,
ray geometry and sun casters. A transverse ray through an open light
must clear the solid mesh, hit the two panes and reach the far shore.
The solid launch plus the windows stays under 6,000 triangles. The deck
follows the same sheer as the rails. Filter its caulking by the pixel
footprint, broaden polished highlights by the variation of the normal
and attach the damp band to the loaded waterline in body coordinates.
The active sun path owns immersion above or below that band.

Draw windows after the other solids in each participating view. A launch
adds one prepared pipeline per view and one draw of sixteen triangles.
Draw the inner faces before the outer faces of each convex cabin and sort
the boats back to front by their distance from the principal camera. For
a thin pane, summing the repeated reflections at both faces gives opacity
`2F / (1 + F)`, where F is single-interface Fresnel. Scale the corresponding
sky and direct GGX reflection by `2 / (1 + F)`. Blend in scene light with
premultiplied opacity. Apply the same fraction of foreground air so the
already shaded destination keeps exactly one path through the mist.
Retain the destination depth and motion. The pane passes sun without
a tinted shadow and has no finite refraction offset. Overlapping vessels
in a secondary view can have a different depth order. Water resolved later
can replace the glass reflection where the lake shows through the cabin.

### Condensate that meets the ground: mist, fog and low cloud

Fog is cloud at the ground: the same droplets in the same field under the same light. It is not a second system.
The weather field gains sources anchored to the ground, its density and its Sun's path reach down to the ground,
and the picture is made by two integrators that share that one density and one light: `ATMOSPHERE`'s view volume
near the camera and this module's trace beyond it.

- **The surface field.** Ground condensate needs to know where the ground is. A game that declares the Ground
  capability gives the field a **surface field**, as it gives the type table: the height of the ground and, where
  there is water, the water's level, on a grid over the weather's extent in the world's frame. The model reads it
  on the CPU and the GPU reads a texture of it, anchored to the world and written once; the engine never reads
  terrain meshes. From it the model derives
  the **datum**: the surface averaged over a wide window, a profile constant (3 km in the first profile), which
  is the level that cold air pools to. A hollow is ground below the datum and a ridge is ground above it.
- **Ground sources.** A **fog table** is game data like the type table. Each row is one kind of ground
  condensate: its liquid water content and droplet radius, which give its extinction and phase exactly as a
  cloud type's do; its depth and the softness of its top; its **pooling**, from 0, a layer of even depth over the
  surface, to 1, a level top over the datum that fills hollows and leaves ridges clear; whether it is **held**
  to the ground or **drifts** in the air frame; its affinity for land or for water, which fades across a margin at the shore; and how far noise breaks it
  into banks and wisps. The first profile has three rows: valley mist (pooled, held, over land), a fog bank
  (even, drifting, over water and the shore) and steam mist (shallow, wispy, over water alone). The weather state
  holds an **amount** from 0 to 1 for each row, a parameter with a target like any other. Amount raises the
  top and lowers the threshold the row's noise is cut at, together, so mist swells in from the deepest hollows
  and the densest patches and never switches on (part II).
- **What stays with the world and what rides the wind.** A row's density at a point is a product of two kinds of
  factor, and each keeps its own frame. Its **world factors** are functions of the world point and the surface
  field and never move: the point's height over the surface there, in which the row's depth and soft top are
  measured; the datum, for a pooled row; and the affinity for land or water, with its fade across the shore
  margin. Its **air factors** are functions of `world point − travel` and weather time, like every cloud: a
  drifting row's **extent**, the pattern that says where its banks stand, and every row's noise. A **held** row
  has no extent. It stands wherever its world factors put it and only its wisps cross it, as valley mist does
  in a light wind. A **drifting** row is its extent times its world factors, so a bank moves with the wind
  exactly while its foot follows the ground it crosses and its edge stays at the shore: a bank over water comes
  up to the beach, thins across the margin and goes no further inland, at any travel. As one identity, which
  WP13.3 tests: a row under a travel, over a surface field, equals the row with no travel at `point − travel`
  over the same surface field moved by that travel, bit for bit (part VIII). A row that carried its shore with
  it would put fog 100 m inland after 200 m of travel, which is what a row made of the air-frame point alone
  does.
- **Low cloud is the deck.** A layered type's base may lie anywhere down to the ground. Where the ground stands
  above the base, the ground is in cloud. The field's density is a function of a world point and does not know
  where the camera or the ground is, so this adds no source; what it changes is the
  [interval a ray marches](#the-visible-layer).
- **The day.** The weather state holds one more integrated value, the **ground cooling**, from 0 to 1. Each tick
  it moves toward a target that is high when the Sun is down, the sky is clear and the air is calm, and it falls
  after sunrise at a rate that grows with the Sun's elevation. The step takes the Sun's elevation as an input,
  from the environment source's time, so a headless server agrees with the picture. A row marked **radiative**
  takes its amount from the ground cooling and the state's **moisture** parameter through a smooth threshold;
  any other row takes the amount the game sets. So mist forms after dusk, lies deepest at dawn and burns off,
  and a cloudy or windy night has none (part III). The constants are the profile's.
- **Haze.** The weather state holds the **visual range of the clear air**, 3 to 300 km, and the haze's
  **Ångström exponent**, 0 to 2, which says how the aerosol's extinction falls with wavelength: 0 is grey, as
  large, wet particles are, and 1 to 1.5 is dry, fine haze or smoke. Both move toward their targets like any
  parameter, and the exponent's default is 0. Haze is aerosol, not condensate, and `ATMOSPHERE` owns what the air
  does with it ([ruling 8](#what-clouds-asks-of-other-modules)); the model turns the range into the aerosol
  extinction at 550 nm that module takes, and passes the exponent as it is. The visual range is defined at
  550 nm, so the exponent does not change it or any answer of the query. Tying the exponent to the state's
  moisture is the game's choice; the model does not tie them.
  The water passages opt in. `Sounding::aerosol_growth` solves the
  [κ-Köhler equilibrium](https://acp.copernicus.org/articles/7/1961/2007/) for the incoming
  temperature and dew point using the parcel vapour curve. Keeping curvature bounds the wet
  radius at saturation. The passages prescribe one background population across the lake and
  coast, dry radius 100 nm and κ = 0.3. Approximate dry extinction by the sum of mean scattering
  and absorption at [Hyytiälä](https://acp.copernicus.org/articles/11/4445/2011/), 20.1 per
  million metres at 550 nm. Scale by the square of the radius ratio and divide the dry
  exponent 1.5 by that ratio. These are optical approximations for a mixed population.
  Local condensate stays in the volume. In a wind shift, the well-mixed background keeps a
  fraction exp(−speed × step / fetch) of its previous aerosol. Mix extinction at 550 nm and
  weight the exponents by each population's contribution to it, preserving the spectral
  derivative there. The surface exchange supplies the same fetch. Apply the existing rate
  limit to the new targets. `WeatherPublisher::aerosol` reads the committed values for the same
  [sky, light and reflections](../ATMOSPHERE/DESIGN.md#the-view-volume-haze-fog-and-light-near-the-camera) at each endpoint.
- **The query.** A point query also answers, for any world point at any height: the condensate's extinction in
  m⁻¹, the visual range there (3.912 over the extinction of condensate and haze together), and through the
  model's f64 reference the optical depth between any two points, which is the integral of that extinction
  along the segment. A game asks whether one point can see another with no graphics device. The extinction is
  the [coarse density](#one-density-in-m¹) at the point, which the model evaluates in f64 with no texture.
  Cells, the deck and ground sources are functions the model holds whole, so through them the answer is that
  density exactly. A [placed shape](#placed-volumes) is content, and the answer depends on what the model was
  given of it. Given the shape's voxels, as WP1's Sun-path reference takes them, it is the volume form: the
  shape itself. Given its footprint alone, as a headless server usually is, it is the column form. That is
  exact in the column's sum, in its lowest and highest heights and in its outline, so it is zero outside the
  silhouette and above and below the shape, and it is an estimate of how the density lies between those
  heights, with no bound. Two shapes of one footprint, one dense at 15 m and the other empty there, have level
  sight lines of 0.05 and 1 through their voxels, and one answer, 0.17, from their footprint (part IX). So
  every answer says which it is: **exact**, or **from a footprint** when any part of it crossed a placed shape
  the model knows only by its footprint. A game for which sight through a placed cloud matters gives the
  voxels. Column optical depth includes the ground sources and keeps
  [what a query promises](#one-weather-field-in-the-air-frame).
- **One density, one Sun's path.** Ground sources add to the one density, in its full and coarse forms, before
  attenuation. The Sun's path gains a **ground band**: levels of camera-following windows over the surface
  field, each holding optical depth toward the Sun at a few heights above the surface, filled by marching the
  coarse density along the path direction from each node to where the ray leaves the band, plus the cloud band's
  value there. The band's columns are in the air frame and move with the display's travel, as the cloud band's
  do, because most of what they hold rides the wind: banks, and the clouds above. Its heights are measured
  over the surface at the receiver's own place, which is the world's. So what a held row adds to a node is
  carried downwind until the node is next written, by at most the travel inside the band's age bound: 20 m
  in a 40 m/s wind in the first profile, a quarter of a column. A point's `tau` is then one read: the ground
  band below its top, the cloud band above. A band of
  80 m columns and 9 heights holds a bank's Sun path to 0.01 RMS in transmittance where a level-layer rule is
  off by 0.04 to 0.31 and casts no shadow beside the bank (part V). While it marches, the fill also records
  where the surface field itself blocks the Sun, as a **surface visibility** kept apart from `tau`. Only medium
  samples beyond the reach of the scene's shadow cascades read it, so a ridge's shadow lies across far mist at
  dawn; no surface ever reads it, because surfaces have the scene's own shadows.
- **Near the camera: the view volume.** Fog near the camera meets the ground, water, props and the camera
  itself, and overlaps the air, which C08 requires to be integrated jointly. `ATMOSPHERE`'s view volume does
  that ([rulings 6 and 7](#what-clouds-asks-of-other-modules)). Each frame this module writes, for every cell
  of that volume, at the jittered point the volume names, three **medium coefficients**: the extinction `σ`;
  the solar kernel `σ · (S_beam + S_diffuse)`, which is [cloud light](#cloud-light)'s Sun term without the
  Sun; and the ambient source, cloud light's ambient term. The kernel comes from the one shader function the
  trace calls, with the inputs the trace gives a sample at that point: `tau_sun` and `tau_col`
  through one shader function for the depths at a world point, which reads the Sun's path (the ground band,
  which holds the whole path, below its top and the cloud band above); the plane's turn, which is 0 for
  ground condensate; the path direction; and the direction from the point to the camera. The boundary weight is 0 wherever the near
  weight is above 0, so the pass gives no view depth and needs none. Each is multiplied by the **near
  weight**. `ATMOSPHERE` multiplies the kernel by its Sun light at the point and by the scene's shadow there,
  adds the air's own coefficients and integrates once. This module never integrates the near field, and
  `ATMOSPHERE` never evaluates a density, a phase or a self-shadow.
- **Beyond it: the trace.** The trace marches every condensate, ground sources included, weighted by the **far
  weight**, lit by cloud light through the same two functions at the boundary weight of each sample's distance,
  so inside the ramp it evaluates the same source as the view volume, with the surface visibility on its Sun
  term, stopping at the scene's depth with
  [a stop at every pixel's depth](#the-visible-layer) and taking the air in parts. A far bank is then drawn at
  the layer's grain, a texel for every four pixels, where the view volume's cells are sixteen pixels across.
- **The handover.** The near weight is 1 from the camera to the start of a ramp and falls to 0 at its end; the
  far weight is one minus it. The ramp is a profile value, 300 to 500 m from the camera in the first profile.
  Two integrators that each take a share of one extinction compose as ordered segments to the exact
  transmittance, and to the in-scatter within 0.002 for a ramp twice that long in part I's uniform medium.
  The in-scatter's error depends on what stands in the ramp: a bank that fills a 300 to 500 m ramp is 0.011
  in 0.65 (`ATMOSPHERE`'s design review). That holds because both integrators take one source there: with a
  view boundary in the trace alone, a bank brightened by up to 19% as it crossed the ramp
  ([the review of 17 November](../../../.orchestrate/evidence/CLOUDS/design-review.md), finding MF1), which the boundary weight
  removes. With it the review's bank is the same radiance at 200, 325 and 400 m, to rounding, and over every
  case of part XVII the two integrators are within 0.17 of the yardstick of one integrator over the whole
  ray: a bank with soft edges in the ramp, a long bank across it, and the camera inside condensate. Beyond the
  ramp the boundary comes in over a distance as long as the ramp's end, in the one integrator, so nothing
  steps. WP15.13 judges one bank drawn by the view volume and by both integrators, side by side, and WP15.4 the walk
  through the ramp. The distance is short
  for three reasons: fog thick enough to hide the land is all inside it; every heaped cloud base is beyond it,
  so no cumulus is ever drawn at the volume's cell size; and a low deck overhead is featureless at that range.
  The two weights divide every condensate, and not only what lies on the ground. Cloud nearer the camera than
  the ramp's end, as around a camera inside a layer, is drawn whole with mist on as with it off; WP15.16
  judges that from inside upper cloud, where a march that dropped the cloud's first 300 m once mist was on
  would open a hole.
- **The world's light.** The [sky overlay](#the-sky-the-world-sees) traces every condensate from the camera, so
  inside fog the land's ambient light is flat and reflections show fog. The Sun on a surface in fog is dimmed by
  the ground band through `ATMOSPHERE`'s one factor.
- **Without Sky.** A scene with Ground and no Sky has fog to the end of the ramp and none beyond, which is what a
  top-down game sees. It says so.

### Capabilities, shadow-only and headless

A scene's cloud profile names the capabilities it uses. One it leaves out declares no pass, resource or pipeline
and costs nothing; changing the set rebuilds the effect and starts a new epoch.

| Capability | What it adds | Needs |
|---|---|---|
| **Weather** | The state, its step and the point query, in `thrum-cloud-model`. No graphics device, nothing allocated | Always present |
| **Shade** | The weather map, the weather volume, the shape noise and the Sun's path, with the ground field `ATMOSPHERE` applies | Weather |
| **Sky** | The visible layer: the trace, the layer's history, the detail noise, the compose and the far-aerial use | Shade |
| **World light** | The sky overlay and the haze scale | Sky |
| **Shapes** | The library: its footprints, which the field's query reads (its voxels too, where a game gives them to the model), and its leased volumes, which the Sun's path reads for a shape's shade and the trace, with Sky, for its picture. By the field's hash or by the game | Shade |
| **Ground** | Condensate that meets the ground: the surface field and the fog table, which the field's query reads; the ground sources in the weather map; the Sun path's ground band; the medium coefficients `ATMOSPHERE`'s view volume integrates. With Sky, the trace carries the same condensate beyond the handover and the overlay includes it; without Sky it ends at the handover | Shade, and a scene that declares `ATMOSPHERE`'s view volume |

- **Headless** is Weather alone: a server answers point queries, and needs a library's footprints and never its
  leased volumes. With ground sources it needs the surface field and the fog table, and answers extinction,
  visual range and the optical depth between two points, each marked exact or from a footprint as
  [the query](#condensate-that-meets-the-ground-mist-fog-and-low-cloud) defines. A server that wants exact
  sight through placed shapes gives the model their voxels as plain data; it still needs no graphics device.
- **Shadow-only** is Weather and Shade, with Shapes if the sky has them. Leaving Sky out releases what only
  the picture uses: the trace, the layer and its history, the detail noise, the compose and the overlay. The
  library is not among them, because [a shape's shade is its volume's](#placed-volumes); a shadow-only scene
  with shapes holds their lease, and one without shapes holds no volume. The Sun's path integrates the coarse
  density whatever else is declared, so with the same library resident and the same camera its ground field is
  the same bytes with or without Sky and World light, under a sky whose full density the detail noise does
  erode and under placed clouds in either form.
- **A sky with no library** leaves Shapes out. No footprint, lease or slot exists, and the map's presentation
  values are not written.

### Recipes, limits and knobs

- **One weather profile on every recipe.** Lattice, period, levels and the field's meaning are the profile's,
  never a quality setting (C04). Chrome and the Mac hold the same weather.
- **Limits are inputs.** Volume and storage formats, 3D extents, sampled textures per stage and placed capacity
  are read from the capability record and refused at preparation when exceeded. Levels are array layers or
  packed regions, the weather volume's too, so the trace stays inside sixteen sampled textures with the lent
  environment group.
- **Recipes.** Both recipes run the portable kernels first. An Apple-tile variant (f16 arithmetic, compute in
  place of a fragment pass or the reverse) is promoted only by a paired measured win with no visible difference
  in the same views.
- **Knobs.** Each is a named runtime value in `EFFECT-GRAPH`'s list with a declared invalidation: the trace's
  refresh fraction, the layer's scale, step length and sample cap, local light samples, the Sun's path cadence
  per level, weather map cadence, overlay cadence, placed range, the ground band's cadence and the medium coefficients' cadence. The handover
  distance is a profile value and not a knob, because it decides which integrator draws a thing. The
  weather volume's [presentation delay and key spacing](#the-weather-volume) are fixed by its profile.
  The governor preserves both. The weather map's cadence knob, like the Sun path's, is a percentage, from
  50 to 200, of the product's age bound in the profile: it scales the map's bound in weather seconds and
  nothing of the volume. A changed cadence rewrites nothing: each part keeps the tick it was written at and
  falls due by the new bound from the next tick. Extent knobs select a sub-rectangle of a
  fixed allocation, so no knob creates a resource or pipeline. None changes the weather field, the columns the
  weather map holds, the profiles the weather volume holds or what a query returns; the placed range changes only the map's presentation values, the
  slot and the volume form's weight, and through them which form of a placed cell is drawn and shaded.

<a id="numerical-acceptance-for-ground-condensate"></a>
<a id="numerical-acceptance-for-cloud-light"></a>

### How the module is proved

The owner's bar of 17 November 2026 ([the request](#the-request), and
[the project settings](../../../ORCHESTRATE.md#what-is-proved-and-how-hard)) decides what an item may ask.

- **The look decides.** Each cue is judged in the running game against its work package's inspection list, with the [cloudscape inspection](#cloudscape-inspection) governing WP17 and subsequent cloudscape reviews, at the
  bar of the skies and mists of Red Dead Redemption 2 and Horizon Forbidden West. Cloud light, the ground band,
  the medium coefficients, the stops, the handover and the far air are all judged this way: by what a sky, a
  bank, a ridge line and a walk through the handover look like.
- **Speed is a tripwire.** The paired cost records and their wires are in [the cost account](#cost-account). A
  record passes on its check; a reviewer reads the records once, in WP12.
- **Held refresh has one judge.** Whether the player sees a new frame at every refresh while clouds drift is
  decided once, for the weather sky under the fair preset, in WP20, by
  [the wind series](#holding-the-displays-refresh-while-clouds-drift-wp19-and-wp20) and the times the OS
  reports each frame reached the display. WP25 scores WP36’s series on the fair workload requalified on the WP27 release candidate,
  because WP20's series ran before the weather volume existed. WP12.6 records the finished sky's presented cadence and investigates
  each refresh it misses, and decides nothing. A `realtime` inspection judges where each frame puts the
  clouds, by that frame's display time. A refresh its capture skipped fails no inspected item.
- **Cloud life and motion (WP17.4 and WP17.8).** WP17 supplies two modes in the Mac T2 game
  capture for `clouds-life` (8×) and `clouds-life-fast` (60×). Identify each subject by seed,
  lattice site and generation, camera, controls and the committed-tick and weather-time window.
  Keep the invocation and the projection that locates it in the image with the sequence.
  - In realtime, accept the same scenario with the image tap off. Keep ordinary pacing and settings.
    In both runs record submissions with ticks, weather times and skipped opportunities, with image
    omissions in the capture run. Match the transition by subject and time, since submission IDs
    belong to one run. A capture-specific gap requires the capture-off run to submit through the
    missing transition at comparable load.
  - For fixed replay, drive the running game on its explicit clock, as the V1 motion capture does
    with `Offscreen::step_at` at the world's next tick boundary. Start from the same scenario state,
    apply controls on the same ticks and submit the lead-in until cloud and reconstruction history
    are warm. Keep that history through the requested end tick. Drain each submission before advancing
    simulated time. Record every tick in the selected window with its T2 image, submission ID and
    weather time. The requested tick window determines completion, including transitions beyond the
    general fixed loop's 480 opportunities. Limit image storage to the selected window.
  - WP17.4 may use this sequence to complete a visible life. WP17.8 uses it for a transition
    missed only with capture on. If ordinary submissions also skip it or the cause is unresolved,
    WP17.8 needs a realtime take that resolves the transition.
- **References are diagnostics.** `thrum-cloud-model`'s f64 marches, the retained Python references and the
  proof scripts stay in the repository. A builder whose picture looks wrong compares against them to find the
  cause. No item holds a GPU product or the Sun term to one within a bound, no work package measures a bound first
  and then asserts it, and a miss against a reference neither fails an item nor ends `BLOCKED`.
- **What a game reads is tested.** The weather field is the game's: it is deterministic, and its CPU query is
  what a server reads. So the GPU's weather map and ground condensate are tested against the query, at a
  tolerance the test states: cloud and mist agree with the model at the sampled locations and states (WP2, WP4.1,
  WP6.2, WP6.9, WP7.6, WP14.2), and [the weather volume](#the-weather-volume)'s voxels hold the model's
  heaped profile at their centres, each key at its key tick, a part's apron at the same key ticks, and
  its reader shows one shown tick (WP24.1).
  WP24.6 holds the seven places where a column, one state, one part or the uneroded density alone misleads a reader:
  an overhang in its volume form, its column form and their blend; a puff over a shallow deck; a heap that
  every map centre misses; a preset ramp with the two keys at different ticks, held to the blend of the
  model's densities at the two keys and to [the column of two states](#the-weather-volume); a directed
  shape under a clear sky, drawn once on both sides of the volume's edge; the eroded density at voxel
  centres in a part-strength cell, where two cells overlap and in a fade; and a point beside the face
  between two parts through a ramp, where WP17 now guards publication of a complete key. WP24.7 holds what is drawn between two centres of a map level wider than a puff:
  the filter's blend beside a heap, where the query at the point is clear, and nothing where every centre
  the filter reads is clear. On the CPU, WP23.3 holds the deck's erosion under the puff form and WP23.4 a
  cluster inside its cell's radius and depth. Presence is not enough. A GPU that draws twice the query's extinction puts mist at
  every probe the query does, and a player loses sight of a thing at half the range the game works with. So
  the test of each GPU path that WP2's map test does not reach also compares the amount, at a point inside the
  condensate: through ground condensate, the optical depth along a sight line, summed from the GPU's coarse
  extinction, against the query's optical depth between the same two points (WP14.2); over a directed shape,
  the map's column optical depth against the query's (WP6.9); and for the column the GPU draws, through a placed
  cloud's two forms and their blend and through eroded cells and the deck, the amount at the WP6.2 and WP7.6 probe columns against
  the query there. For the puff form the [public guarantee](#the-weather-volume) follows the product that
  supplies each contribution.
  Each test states its allowance for the map's filtering and shows that twice the amount fails. These compare
  two answers to one question a game asks. Neither is a reference for light, and no photon is counted.
- **Contracts are tested.** The frame contract's motion, reactive coverage and history (WP3.4, WP15.7, and
  WP15.18 for a sky stop under Ground); the stop each pixel composes, in named cases (WP15.1, WP15.14); air and
  condensate composed once (WP3.6, WP14.3); one optical depth for every receiver, with the same bytes with
  visible clouds off (WP3.8, WP6.12, WP8.9); a capability left out costing nothing, in bytes drawn and in
  storage held (WP15.15 for Ground); a resize with and without a contribution that must grow (WP15.17); state
  through pauses, hitches
  and a replaced device; and no retained image moved.
- **A wrong substitute still fails.** Where a test names a plausible wrong version, such as a shore mask that
  drifts or a cloud band's value counted twice, it runs that version through the same assertion and shows it
  fail.
- **Work packages already Done stand as built.** WP1, WP2 and WP13 were proved against f64 references and the
  yardstick below, and their tests stay in `./dev check` as regression guards. A builder who changes a model on
  purpose updates its test's expected values in the same landing.

**The yardstick the proofs quote.** Where [Check that it can work](#check-that-it-can-work) and the sections
above say "the ceiling", they mean `0.05 × expected + 0.005 × F` at a probe, with `F` 1 for a transmittance and
otherwise the largest expected value among the case's probes. The planner used it to compare mechanisms, and
WP13's tests assert it. It decides nothing in a work package that is not yet Done.

### Holding the display's refresh while clouds drift (WP19 and WP20)

K4 asks that drift and time-lapse be smooth at the display's refresh. That is two claims with two proofs. WP7
held them as one item and failed four reviews on it ([the diagnosis](LOG.md#wp7-diagnosis)).

- **Where a frame puts the clouds** is this module's mechanism,
  [travel at the display's time](#time-drift-at-the-displays-time-evolution-on-the-tick). It is right when the
  travel between two submitted frames is the wind's travel over the display time between them. A frame's
  display time is its tick less one plus its display phase, and both are on its capture record. Two
  consecutive frames that were both on time are one refresh apart in display time, and in a steady wind their
  steps are equal. A frame that reached an expired platform target consumes the time it was observed at
  ([the timing contract](../../design/CONTRACTS.md#c02-time-and-committed-state--f1-coordinator-w1-world)),
  so the step into it is longer and the step out of it shorter while the platform's targets stay one refresh
  apart. In [WP7's wind-turn capture](../../../.orchestrate/evidence/CLOUDS/WP7/fix/noonwall-wind-turn/runtime.json),
  submissions 519 to 521 have targets 8.333 ms apart and display times 10.181 ms and 6.486 ms apart, and the
  unequal steps there are right. WP7.4 judges this in `realtime`
  captures, and so does every later `realtime` inspection of this module. A capture is an observer and runs
  beside other work.
- **Whether the player sees a new frame at every refresh** is the whole frame's delivery: the clouds' GPU
  work, the frame host's slots, the Mac window's pacing, the compositor and the machine. WP20 judges it for the
  weather sky, in the game as a player runs it, by the times the OS reports each frame reached the display.
  WP12.6 puts the finished sky's presented cadence on record, with the governor, and investigates each refresh
  it misses. That is a record, and it decides nothing.

**Two instruments.** They answer different questions, and only the first sees the display.

- **The presented-time witness** is `PLATFORM-RUNTIME-MAC`'s
  ([its design](../PLATFORM-RUNTIME-MAC/DESIGN.md#window-output-panel-cadence-and-trace-tooling)): the time
  the OS reports each of the game's drawables was presented, from an Instruments recording of the launched
  game, joined by drawable to the game's own records. In a run's measured interval a refresh is **shown** when
  a new frame is presented in it and **lost** when none is, so a presented interval of two refresh periods is
  one lost refresh. That is what the player sees, and the witness alone counts lost refreshes. The game's own
  times cannot stand in for it. On this Mac two frames whose targets were 8.333 ms apart, and whose present
  calls were 8.239 ms apart, were presented 16.667 ms apart
  ([drawables 365 to 366](../../../.orchestrate/evidence/render/mac-m2-20261113/README.md)): by its present
  calls the game missed nothing, and the player saw one frame twice. This module uses the witness as that
  module qualified it. Where its command is extended to read the series' runs, how it takes a presented time
  stays as it is: the game process's `ca-client-presented-handler` rows, the validated conversion, the join by
  drawable ordinal, and unmatched samples kept apart from presented frames.
- **The account** is the window's own, and it is a diagnosis. It says where the game let a refresh go, and
  never that the player saw a frame. A **refresh opportunity** is one display target the display link gives the
  window, and the targets make a grid of refresh intervals. An opportunity is **served** when the present call
  of exactly one new frame is made in its interval, and the frame is the next in display time after the one
  before it. Otherwise the account says where it went: the display link gave no callback; the request reached
  the render owner after its target; no frame slot was free, which is the GPU not having retired an earlier
  frame; the drawable came too late; or encoding and submission ran past the interval. Each frame also carries
  its display target beside the time of its present call. A run whose every present call comes just after its
  own target is a refresh behind and still hands the display one new frame for each refresh: that is the
  window's latency, and nothing went unserved.

**A lost refresh has a place.** The witness's rows and the account's are joined by drawable, so each refresh
the witness counts lost has one of six places: one of the account's five, where the opportunity went unserved,
or **after the present call**, where the account served the opportunity and the frame still reached the
display a refresh or more late, as it does when its GPU work finishes past the refresh.

**What the window keeps.** A window runs until the player closes it, and at 120 Hz an hour is 432,000
opportunities, so the account's memory does not grow with the run. For the whole run it keeps counts: the
opportunities, those served, and those unserved at each place. It keeps a row for each opportunity (its
target, the time of the present call, the place) only inside a **measured interval** that a launch asks for
by its start and its length, and the length bounds the rows: the series asks for 20 seconds after the first
second, which is 2,400 rows. A game launched without one, as a player launches it, keeps no row however long it runs.
When it closes, the window writes the counts and the rows. It marks the measured interval for the recording,
and takes no GPU timestamp for any of this. GPU pass timing names the pass that was slow, and it costs cadence
(334 of 492 opportunities with it, 492 of 492 without), so it is taken in a second run, labelled a
diagnostic, that is never evidence that a refresh was shown or lost.

**What the witness needs** is its own, and is not the account's rows. It joins the game's submission and
request records to the recording by drawable, and it covers a measured interval only with a joined presented
frame at or before the start marker and another at or after the end marker. `PLATFORM-RUNTIME-MAC`'s retained
capture-off trace qualifies with its 841 joined drawables and fails coverage when given only the 488
submissions whose targets fall inside the markers. So a launch the witness records writes those records from
the frame before the start marker through the frame after the end marker. They are bounded by the interval
the launch asked for, as the rows are, and the account's rows still stop at the interval's ends.

**One count.** WP7 added to the window the longest run of consecutive targets, from a status sampled before
encoding. It is removed. It overstated: a frame that entered submission 42.57 ms after its target stayed in
the run. It understated: a still-air run presented 5,400 frames in 5,414 callbacks and reported 0.125 s,
because 752 requests found their target expired and were left out. The governor's count of display ticks
without a present stays as `APPLE-PRESENTATION` built it. The account adds a record at exit and changes no
timing policy, frame sample or report line that the governor's proof, the profiler, `scripts/host_overload.py`
or another module's check reads.

**The wind series.** Eleven runs of the release V1 game in its 1920×1080 window on the built-in 120 Hz display:
a clouds-absent run, then each of five cloud runs followed by another clouds-absent run. The five are still
air, 10 m/s and 40 m/s at 1×, 40 m/s at 60×, and 40 m/s at 1× with a 90° change of direction ten world seconds
in. Every run uses the launch settings WP7's reviews matched (the cooked valley, the Apple recipe, TAAU, the
fair preset, noon, a held camera, the world running) with no frame limit, frame-rate cap, capture, profiler or
GPU timing. Every run is recorded by the witness, which is its one observer and the same on each, and is
measured for 20 seconds after its first second. Each records the load, the thermal state, occlusion, its
account and its presented times. A series is one whole. No run is taken again by itself or chosen from
several: on one binary WP7's display receipts served between 46% and 99.7% of their opportunities, and in
both ordered series on record the early runs served theirs and the late ones did not, whatever their wind.

**A cloud run holds** by one rule with two parts. Each part is taken from the witness's presented times over
the run's 20 seconds and set against the two clouds-absent runs beside it.

- **How many.** It loses at most one refresh more than the worse of the two.
- **How long at once.** A **stall** is a run of consecutive lost refreshes, and its length is their number:
  one presented interval of n + 1 refresh periods is a stall of n. A run's longest stall is 0 when it lost
  nothing. A stall of a cloud run **stands out** when it is more than one refresh longer than the longest
  stall in either of the two. No stall of a cloud run that holds stands out.

The count cannot see a hitch, and the stall is what the player sees as one. Three 20-second runs at 120 Hz
that each lose 30 refreshes are equal by count. If the clouds-absent runs lose theirs one at a time, their
longest interval between new frames is 16.67 ms. If the cloud run loses its 30 together at the wind's turn,
the picture stands still for 258.33 ms: a stall of 30 beside stalls of 1, and the run does not hold.

That is the sky's requirement. A cloud run that does not meet both parts is the only result of a series that
rejects the sky. The record gives, for every run, the refreshes it lost, its longest stall and when in the
measured interval that stall began.

**What a clouds-absent run loses** is the game's without clouds: the window's, the frame's or the machine's.
It fails no check and stops nothing in this module. It qualifies what the series establishes, and the record
gives each cloud run's result beside what its two neighbours lost and their longest stalls. "No more than the game without clouds,
which lost 0 and 1" is a held refresh. "No more than the game without clouds, which lost 40 and 55" says only
that the clouds added nothing to a game that was already losing refreshes. Each refresh a clouds-absent run
lost is listed with its place and written to `PLATFORM-RUNTIME-MAC`'s log as a tripwire, for that module or
the performance phase ([brief](../VISION.md), decision 3).

**Not a measurement.** A series with a run missing, a run occluded, or a run whose presented times do not
cover its measured interval is a fault of the setup. It says nothing about the sky or the game and is
recorded as that; the setup is fixed and the whole series is taken again.

**Where it is taken.** Both work packages take the series on the unlocked, awake built-in display, which
[the project settings](../../../ORCHESTRATE.md#targets) call attended setup. The display is woken for each run
and not held awake between them. WP19 takes the series beside other work, under the `gpu` lock, as a record:
it fails on a series that is not a measurement or on a lost refresh with no place, and no count or stall
decides it.
WP20 took its deciding series with no other agent working. Its completed review stands.
WP36 is the named sitting for the accepted renderer under [the project timing rule](../../../ORCHESTRATE.md#targets).
A GPU lock cannot exclude concurrent builds. Under `gpu.alone`, the 40 m/s run and the turn left 267 and 349 of
2,412 opportunities unserved. The reviewer reads the recorded series. A failed wind verdict
ends WP25 with the series, the places of the losses and each stall that stands out. Repairs
run beside other builders.

**The rule is fixed before the sitting.** WP19 builds the command that applies it, and proves it there on
scripted presented times with known answers (WP19.4), the three runs above among them, so the one attended
sitting is not spent finding that the command counted wrongly.

**Whose loss it is.** The clouds-absent runs beside a cloud run are the same game on the same binary with one
thing changed. So attribution asks one question of the whole frame: what does the cloud run lose that its
neighbours do not? The rule's two parts give two answers. Every lost refresh of a cloud run is under one of
them: a refresh in a stall that stands out belongs to that stall, and every other is counted at its place.

- **A stall that stands out is the clouds'**, whatever the counts. Thirty refreshes lost together at the turn
  are not the window's because the neighbours lost thirty, one at a time, at the same place. The stall is
  listed by itself: its length, when in the measured interval it began, what the wind was doing then, and
  the places of its refreshes. It is never given to the game or the window.
- **More than its neighbours, at any place, is the clouds'**, whatever the cloud passes take by themselves.
  A frame with 7 ms of GPU work on its critical path makes an 8.33 ms refresh. With a 2 ms cloud pass added
  it takes 9 ms and does not. The cloud passes are well inside the refresh interval and the loss is still the
  clouds', because the same frame made the refresh without them. Cloud passes that fit the interval by
  themselves clear nothing.
- **No more than its neighbours is the game's own**, once the refreshes of stalls that stand out are counted
  apart. The loss is there without clouds. `PLATFORM-RUNTIME-MAC`
  owns the Mac's present and cadence path: the builder writes the loss as a proposal in that module's log, with
  the record's rows, changes nothing in how the window paces, and goes on with this module's work.
- **An excess gets a cause when it is seen again.** An excess is either of the first two: a stall that stands
  out, or more lost at a place. Beside other work, one run can lose refreshes to another builder's burst. So an
  excess is the clouds' to fix once a diagnostic run or a second series shows it again. A stall is shown again
  when the same cloud run of a second series has a stall that stands out beginning within a second of the same
  time in its measured interval, or when a diagnostic run finds cloud work taking frames past their refresh at
  that time. The time is what tells a stall the turn causes, which comes back at the turn, from a burst, which
  does not. A diagnostic run times the passes, which changes cadence, so it may not show the loss again, or may
  show it without telling its cause apart. The record then says **not reproduced** or **not distinguished**,
  with what was run. Nothing is repaired or proposed for such an excess, it ends no work package `BLOCKED`,
  and WP20's series decides whether the sky holds. That keeps the uncertainty and clears nothing: a stall that
  stands out in WP20's series stops the sky holding whether or not its cause was ever told apart.

The clouds' remedies move when work is done: a product's refresh spread over more frames, a burst bounded, a
pass left out when its inputs did not change. The cost records give one place to look first: the largest
Sun-path refill in one frame is 5 to 17 ms at 2560×1440 under load, more than a refresh interval by itself. A
remedy that lowers a sample count, an extent or a refresh fraction is [risk 1](#risks)'s and brings the stills
and sequences it changes back for inspection.

**The procedural sky is held again (WP25).** WP25 scores WP36’s recording of the accepted WP27 renderer whose fair workload passed WP27.2. WP20's series ran on `bea780010a58`, before
[the weather volume](#the-weather-volume). Its result stands for the sky that ran. The volume adds work on
every tick: the volume's fill, and a read of the volume at each density sample inside its reach. WP24.5's
and WP17.5's records put that cost beside the old one, and they are tripwires. Neither sees the display, and
a `realtime` inspection judges where frames put the clouds and not whether each refresh got one.
WP27 prepares the accepted release binary, cooked content and Instruments witness and verifies
display access under ordinary load. The existing `hold --scene wind` entry builds and cooks
in its setup. Provide a capture-only entry to the same eleven-arm protocol with those prepared
inputs. WP36 takes one series with no other agent working and applies the timing-off recording
handoff to all eleven arms in order. In WP25 review, match the series to
the accepted binary and refreshed form digest, export the traces with the existing presented-time
witness and verify coverage of every marked 20-second interval. Recompute the five comparisons
from the joined OS times, pairing each wind arm with its two immediate off neighbours. WP19.4's
scripted cases exercise the scoring rule independently of the recording. A failed
series is retained for diagnosis and repair under ordinary load. The volume gives the first places to look. A fill that passes over the parts no live cell stands in is smaller
and draws the same. Increasing the presentation delay and its half-delay key spacing reduces regular fill
work and increases lag. That change brings WP17.4's lives and WP17.8's motion sequences back. A shorter reach or a coarser voxel is [risk 1](#risks)'s kind of remedy and brings WP17's
stills and sequences back for inspection.

The series is under the fair preset. The broken and overcast skies cost more
([WP7.8's record](#cost-account)), and no item holds them to the refresh. WP7.8 and WP12.5 record what each
costs beside the game without clouds, with each tripped wire investigated. WP12.3 shows the governor lowering
the clouds' knobs when the scene is loaded past the refresh. WP12.6 lists and investigates each refresh the
finished sky misses on the valley's route. What remains over the refresh there is the performance phase's
(decision 3).

### Check that it can work

From `cloud_field_proof.py`, a CPU sketch with first-profile constants:

- **K1 and K7.** As coverage rises from 0 to 1, cloudy columns rise from none through 10% and 65% to a closed
  deck, with no step.
- **K4.** A column's optical depth changes by at most 0.4 a second out of 41, with no jump at a birth, a death or
  a generation boundary. Under a 40 m/s wind for ten minutes the field equals the still field shifted by the
  travel, bit for bit. Births in a 48 km square are a Poisson process (variance over mean 1.02), and the
  spectrum of births has no peak at the generation period (0.43 of its mean). An earlier draft that jittered
  births over half a period showed a peak of 4; the full-period jitter is the fix.
- **K3.** Ground shade from a product of 80 m columns is within 0.02 to 0.05 RMS in transmittance of a 5 m
  brute-force march at 60° and 20° Sun, and 0.09 at 6°.
- **K2.** The product alone is 0.06 to 0.08 RMS off for a sample inside cloud, because a lit skin 20 m deep is
  thinner than a column; this is the band Broadsides found its coarse cache could not carry. With three local
  samples over 120 m it is 0.02. At 6° it is 0.05 to 0.08, which WP5 judges by eye.
- **Cost.** A sky ray needs 17, 42 and 34 texture reads for fair, broken and overcast skies, against Broadsides'
  142 density evaluations. That is 3 to 7 million reads a frame for a 640×360 trace before local light samples.
- **K5.** Broadsides' hybrid stills and the growth track's blind review show the content reads; that one density
  function serves both on the GPU is first proved in WP6.
- **K6.** Unrun. The layer's reconstruction and its look under TAAU are first seen in WP3 and WP9.

From `revision_proof.py`, run for the revision of 14 November against
[the first design review](../../../.orchestrate/evidence/CLOUDS/design-review-1.md)'s counterexamples:

- **The Sun's path as the Sun sinks.** Beside a broken cloud bank, with the Sun going from 8° to 1°, the factor
  under open sky, in a gap and where the ray enters the bank changes by an amount that halves when the Sun's
  step halves. The rule this replaces jumped by 1.0 at 2° under open sky and in the gap, at any step.
- **The edge of the field.** A receiver leaving the field at a 60° Sun changes by an amount that halves with
  its step; the replaced rule jumped by 0.999. The far value there is a mean transmittance of 0.50, where the
  mean optical depth would have given 0.0006. Under a closed deck the factor and the far value stay below the
  thinnest column's transmittance from a 20° Sun to below the horizon.
- **Placed shapes.** For an L-shaped tower with an overhang and a hollow, the volume form's uneroded column
  equals the query to 10⁻¹⁴ at 1,500 points; the eroded volume form, the column form and their blends never
  exceed it and are zero wherever it is zero. A dome of the same mean column, the replaced rule, is exceeded at
  26% of points, by up to six times the mean. A read one mip coarser exceeds the point query at an edge, which
  is the GPU's measured bound and not the model's.
- **The coarse density.** Along 150 m edge paths, detail erosion takes the optical depth from 3.75 to between
  3.13 and 3.41; the coarse density gives 3.27 with no noise read. Over an 80 m column its transmittance is
  within 0.001 RMS of the mean of the full density's paths, against 0.014 with erosion left out.
- **Slabs.** Twelve slabs alternately empty and full, read at levels 0 to 7 with the stated hold, return their
  own value exactly; without the hold the error is half the range, and level 8 mixes every pair.

From `first_principles_proof.py`, run for the judgement of 14 November:

- **The first order's phase.** For a 20 µm droplet the phase integrates to 1 over the sphere with a mean cosine
  of 0.88, against the reference lobe's 0.86, so the energy is the same and its direction is not. Against the
  droplet, the reference lobe is 3.9 times too bright at 5° from the Sun and 3.4 times at 10°, 46 times too dim
  at half a degree, and 2.0 to 3.4 times too dim from 140° to 180°. Within 2° of the Sun those figures used
  the widened lobe the second review refuted; part G below gives them again.
- **Drift.** At 60× in a 40 m/s wind a cloud 1,500 m off moves 37 pixels a tick at 1440 rows. Taken at the tick
  it is shown as 0 then 37; at the display's time, as 18 then 18. At 1× the same wind gives 0 then 0.6 against
  0.3 then 0.3. That holds only if the frame's time passes the committed tick with its consumed target. Taken by
  alpha, WP2's capture split each tick's 40 m as 3.2 m then 36.8 m. Recomputed from that capture's rows with
  the display phase, the six frames step 19.0 to 20.8 m against 20 m due, and the spread is the record's
  ([the reading](../../../.orchestrate/evidence/EFFECT-GRAPH/WP4-plan/README.md)).
- **Drift past the committed tick.** From [`display_travel.py`](../../../.orchestrate/evidence/CLOUDS/WP2-plan/display_travel.py),
  run on 16 November after the review of the display-phase revision, in rational arithmetic with the step of
  `state.rs`. Its four parts are cited in [time](#time-drift-at-the-displays-time-evolution-on-the-tick): the
  review's ramp, where one tick's travel carried forward steps 6 m and predicted ticks step nothing; 33,355
  pairs of frames at one display time from two committed ticks, exactly equal, where one tick's travel carried
  forward is up to 77 m out; steady wind, exact at every phase to the bound; and the correction when a target
  changes, inside the limit above in every case tried. It is the model's arithmetic and not a run of a frame.
- **Directed shapes and capabilities.** Unrun. Both are the placed cell and the profile already reproduced, with
  their inputs from the game; WP1 and WP8 prove them first.

From `second_revision_proof.py`, run after [the second review](../../../.orchestrate/evidence/CLOUDS/design-review.md), on its
counterexamples and wider cases:

- **G, the phase over the Sun's disc.** At droplet diameters of 5, 10, 20, 40 and 50 µm the disc-averaged phase
  integrates to 1.000000 over the sphere, where the widened lobe gives 0.9966, 0.9811, 0.9266, 0.8109 and
  0.7677. Its mean cosine equals the closed form to six places (0.879306 at 20 µm, against 0.879310 for a point
  Sun). At the Sun's centre the quadrature equals the closed form: 99, 1,792 and 4,325 sr⁻¹ at 5, 20 and 50 µm.
  The disc changes the point Sun's phase by 12% at half a degree, 2% at 2° and 0.2% at 5° for a 20 µm droplet.
  Against it the reference lobe is 60 times too dim at half a degree, 3.8 times too bright at 5° and 3.4 times
  at 10°. A table of 1,025 entries read with linear interpolation integrates to 1.0001 and is within 0.2% at
  its midpoints; 257 entries give 1.002 and 3%; 65 give 1.04 and are too few.
- **H, a placed shape's shade.** The review's two shapes of one footprint give Sun paths of 3.9598 and 0.5657
  through their volumes at 45°, and one path of 1.4142 from their footprint. For a cumulus of 20 m voxels with
  a dense core, a shelf and a hollow, at a 45° and a 20° Sun, thin and at the type's extinction, with hard and
  with softened edges, a product of 80 m columns filled from the volume at its finest level is 0.002 to 0.05
  RMS in transmittance from the volume's own on the ground and 0.004 to 0.08 inside the cloud, which is the
  band the product holds for procedural cloud. Filled from the volume averaged to 80 m it is 0.03 to 0.18 and
  0.02 to 0.17, and from the column form 0.04 to 0.14 and 0.06 to 0.16. The largest single differences, 0.4 at
  a hard opaque edge, are an edge placed within one column's width. Two things qualify these figures. The
  script's product takes four density reads for each slice it stores, not one. And its reference is the mean
  transmittance of seven rays spread over one column's width, not the single ray through the point. So they
  show a product built with four reads a slice against the shade averaged over a column, and say nothing of a
  product built with one read a slice or of the error at a point.

From `whole_atmosphere_proof.py`, run for the revision of 14 November for mist, fog and low cloud:

- **I, the handover.** Two integrators that each take a share of one extinction, shares summing to one, compose
  as ordered segments to the exact transmittance at any share. Their in-scatter is exact under uniform light.
  With a shadow edge or a tenfold fall of light inside a ramp 1 km long, at visual ranges of 400 m to 40 km, it
  is within 0.002 of a radiance near 1; with a 200 m ramp, within 0.0001.
- **II, pooling.** On relief of about 200 m with a datum averaged over 3 km, the mist top stands over 19% of the
  ground at amount 0, 47% at 0.4 and 89% at 1; ridges 40 m above the datum stay clear until 0.8. That is depth,
  where mist may stand, and not density: part XI below composes it with the cut of the noise. Depth changes by 0.14 m for an
  amount step of 0.001 and by half that for half the step. The top's steepest slope is 12% where the ground's
  is 71%.
- **III, the day.** With one integrated value, a moist clear calm night gives no mist at 18 h, 0.39 at 20 h, full
  from 22 h to sunrise at 6 h and none by 8 h; an overcast night and a 9 m/s wind give none; dry air gives 0.05.
  The amount changes by at most 0.022 a minute.
- **IV, the view volume.** A grid of 160×90 tiles has cells 1 m across at 100 m and 5 m at 500 m. With 96
  slices and three quarters of them inside a handover at 500 m, a cell is 2 m deep at 20 m, 10 m at 100 m and
  50 m at 500 m. The cells that hold condensate are finer than any mist top or bank edge this design draws near
  the camera.
- **V, the ground band.** Through a bank 60 m deep with a 150 m visual range, a band of 80 m columns and 9
  heights is 0.006, 0.007 and 0.011 RMS in transmittance from the true Sun path at 30°, 10° and 4°. A rule that
  treats the fog over a point as a level layer is 0.04, 0.15 and 0.31, and gives the bank no shadow on the
  ground beside it.
- **VI, haze.** `ATMOSPHERE`'s fixed aerosol is a visual range of 244 km. A range of 20 km needs 42 times that
  aerosol and 3 km needs 294 times.
- **Unrun:** the view volume's look and stability, which `ATMOSPHERE` WP7 and WP8 see first; carried stops at a
  geometry edge under reconstruction, first seen in WP15.

From `ground_revision_proof.py`, run on 14 November after
[the review of the ground revision](../../../.orchestrate/evidence/CLOUDS/design-review.md), on its counterexamples:

- **VII, stops.** In one texel with surfaces at 600, 700 and 900 m, a bank at 650 to 690 m and the same bank at
  810 to 850 m leave the same pairs at 600 and 900 m. A stop at 700 m gives 0.301 and 1.000, the truth; the two
  end pairs blended give 0.767 as pairs and 0.670 as optical depth, for both banks. In a uniform slab a stop at
  the middle is the closed form. A carried stop is 0.15% to 2.1% out after four frames of a camera moving at
  1.5 to 8 m/s through fog of 130 to 50 m visual range.
- **VIII, frames.** A drifting water row over a shore and uneven ground, through 1.3 km of travel: its density
  equals its density with no travel at the point minus the travel over the surface field moved by the travel,
  bit for bit at every probe; it is zero inland of the margin and below the surface throughout, and full over
  the water. A shore mask that drifts with the row gives the row's whole extinction 100 m inland.
- **IX, the query.** The review's two shapes of one footprint: with voxels, extinctions of 0.03 and 0 at 15 m
  and level sight lines of 0.0498 and 1; from the footprint, one column form for both, 0.0176 and 0.172, whose
  whole column is the footprint's 0.5 and which is zero above the shape.
- **X, ceilings.** Measured with [the yardstick](#how-the-module-is-proved): the
  ground band with a node's allowance, the handover with a bank across a 300 to 500 m ramp, and the far air in
  one part and in parts bounded at 0.5 and 0.25, over hazes of 3, 8, 20, 60 and 244 km, two sources and four
  rays. One part is at worst 2.6 times the ceiling, a bound of 0.5 is 0.93 of it and a bound of 0.25 a quarter.
- **XI, amount zero.** With the row's noise cut at a threshold that the amount lowers from 1, mist has depth
  under its top over 19% of the ground at amount 0 and density nowhere; at 0.1 it has density over 0.4% of the
  ground and at 0.4 over 16%. So zero amount is absent mist, as WP13.1 and WP16.1 require.
- **Unrun:** the stop tolerance, and how many texels a pan through far mist traces out of turn; WP15 records
  both.

From `multiple_scattering_proof.py`, run on 17 November after
[WP3's handoff](../../../.orchestrate/evidence/CLOUDS/WP3-handoff.md). Its oracle is photon transport: exponential free paths,
no absorption, the 24 µm droplet's phase sampled exactly, a point Sun, every photon followed until it leaves.
The model in it is [cloud light](#cloud-light)'s Sun term, written apart from any engine code.

- **XII, a level layer's flux.** Over Sun elevations of 4° to 90° and optical depths of 1 to 128, 100,000
  photons a case, the column's returned share `1 − T` is within 0.017 of the photons' at 45° and above, 0.043
  at 20°, 0.050 at 4°, and 0.041 at 10° from a depth of 2 (0.073 at a depth of 1). It is low wherever it is
  out. With Eddington's own escape function in place of the thick layer's it is up to 0.11 low at 4° and 10°.
  At WP3's six cases the four fixed orders return 0.04 to 0.22 and octaves at halves 0.12 to 0.58, where
  photons return 0.53 to 0.92; from a depth of 16 to 64 neither changes by 0.04, where the photons' share
  rises by 0.14 to 0.30.
- **XIII, a level layer's radiance.** Averaged round the azimuth in five bands of exit direction, at Suns of
  10°, 45° and 90° and depths of 2, 8 and 32: the figures in [cloud light](#cloud-light). The flux of the
  radiance the term renders, which the closed form does not constrain, is 0.91 to 1.10 of the Sun's, and 0.97
  to 1.05 at a depth of 32.
- **XIV, light through thin cloud.** Under an overhead Sun at depths of 1 to 16, transmitted radiance in seven
  rings from the Sun: the term is 0.73 to 1.26 of the photons' beyond 2° and 1.06 to 1.51 inside it. Without
  the middle lobe it is 0.45 to 1.01 beyond 2°, and with the beam as the first order alone 0.20 to 1.00.
- **XV, a cloud of finite size.** Uniform boxes of 12, 48 and 100 optical depths a side and one of 120 by 120
  by 24, at Suns of 70°, 45°, 15° and 6°: the mean radiance of the Sun-facing side, a flank, the far side and
  the base toward a camera 15° below level, and the base from straight below. Over the 64 faces the term is
  0.62 to 2.35 of the photons' and typically a factor of 1.35 out. Without the view boundary it is 0.69 to
  3.25 and 1.65; with the lit plane held level, 0.09 to 3.51 and 2.31, the Sun-facing side at a 6° Sun being
  a tenth to a quarter of transport. The four fixed orders are at most 0.23 and typically 40 times too dark; octaves at
  halves at most 0.68 and typically 14. The largest excess left is the far side at a 6° Sun and the base under
  a 70° Sun, both dim faces, at about twice transport.
- **XVI, probes.** The term's value at sixteen stated inputs, and the level layer's identities: the lit plane
  is level and its cosine is the sine of the Sun's elevation, to nine places. The probes are of the plane
  inferred at each sample, as parts XV and XVII drew it; part XIX holds the plane the design now has, and
  part XVII's cases are level layers, where the two planes are one.
- **Unrun:** a droplet other than 24 µm; the disc-averaged phase in place of the point Sun's; ground
  condensate, whose depths WP14 takes from the ground band. The term in a cloud whose density is not uniform
  was unrun here and WP3's stills saw it: part XIX.

From `handover_light_proof.py`, run on 18 November against finding MF1 of
[the review of 17 November](../../../.orchestrate/evidence/CLOUDS/design-review.md), on its bank and wider cases. Each case is
one view ray drawn by the two integrators, each lighting its share with the term at the boundary weight,
against one integrator over the whole ray with the view depth counted from the camera. Errors are shares of
the yardstick, which is 5.5% of the reference radiance.

- **XVII, one Sun term across the handover.** The review's bank, 50 m along the sight line at a 50 m visual
  range with the camera outside it: the same radiance with its front at 200, 325 and 400 m, to rounding, where
  the reviewed revision was 19%, 19% and 14% out, 2.6 to 3.5 times the yardstick. With its edges tapered:
  0.17 at worst, in the ramp, which is the composition of part I and not the light. With the camera inside a
  layer that reaches every way, at visual ranges of 50 m to 5 km, a 45° and a 10° Sun and three directions:
  0.04. With the camera in mist that ends before the ramp, or behind a near bank, and the bank beyond the
  ramp: 0.15. A bank 850 m long across the ramp and the rise of the weight: 0.02. Counting the trace's view
  depth over the whole extinction it reads, in place of its share, changes none of these by 0.02. As the
  camera comes up to the review's bank its flank brightens by 19% between 1,000 and 500 m, by 0.53% in the
  steepest 10 m, and by nothing inside 450 m. Transmittance is exact throughout.
- **Unrun:** the ground band's and the map's own errors in the three depths, which are the same read for both
  integrators; the two grains, a cell sixteen pixels across against a texel of four. WP15.13's stills see both.

From `cloud_shape_proof.py`, run on 18 November after WP3 stopped on repeated domes and shelves
(`git show 6c696409396a:docs/evidence/CLOUDS/M3-handoff.md`). It makes the fair sky's cells and their density
as `build/clouds` computes them at that commit, and draws the same cells from the side in three forms
([the picture](../../../.orchestrate/evidence/CLOUDS/design-proof/cloud-shape-proof.png)). An outline is the top of a cloud's
silhouette across its width, both scaled to 1.

- **XVIII, what gives a heaped cloud its form.** Sixteen mature cells, each alone. With nothing eroded, the
  built column's outline is `(1 − x²)^0.7` for every cell, whatever its size, depth or age: one outline, which
  three looks at other pitches, depths and tapers could not change. Its 200 m noise moves that outline 0.036
  of the cloud's height from a single smooth hump, and two clouds' outlines lie 0.074 apart. The same domes
  under a billow field with a 900 m coarsest lobe: 0.062 and 0.138, and the picture is the same domes, lumpier.
  Turrets under the dome with the same billow field: 0.090 and 0.243, with 2.8 separate tops a cloud for 1.9,
  and the picture is clusters of heaps, no two alike. In a strip of sky where cells overlap, the built form
  shows the shelf, a shallow cell's dome standing out under a deep one's; with turrets the same two cells are
  low heaps beside a taller one. The drawn
  column is 0.46 to 0.51 of the query's in all three, so the bound a query promises is no looser than it was.
- **The clearing, in what a game reads.** One mature cell at its own centre, its envelope moved across the
  value where the turret under it reaches the least share. With the clearing factor on coverage and thickness
  alike, a step of ±0.02 in the envelope moves coverage 0.0098, and each halving of the step quarters that, to
  0.00015 at ±0.0025; thickness goes the same way, 11 m to 0.18 m. With coverage whole wherever thickness
  stands, the rule the review found, coverage moves 0.29 to 0.28 at every step: a switch.
  [The review's probe](../../../.orchestrate/evidence/CLOUDS/design-review/turret-query-probe.py), run against the corrected
  model, finds no jump.
- **The far level holds the query's column.** Over a 96 km square of the fair sky, the query every 100 m is
  cloudy at 0.1275 of points with a mean thickness of 99.22 m; at the 3,600 centres of 1,600 m texels, 0.1308
  and 99.23 m. Cloud lies somewhere in 0.33 of those texels, and 0.60 of them have a clear centre. The
  review's two texels are stored as the query answers at their centres: clear, and 154.75 m thick.
- **Unrun:** the engine's light on the new form, which part XIX takes up; the detail noise; a view from the
  ground; motion; the far level's clouds as drawn. WP3.1 and WP3.2 judge those in the engine. The view from the
  ground then showed what this part did not: shelves, folds and repeats on the turrets
  ([risk 2](#risks)), which WP17.1 and WP17.2 judge.

From [WP3's controls](../../../.orchestrate/evidence/CLOUDS/WP3-plane/README.md) on Metal and `lit_plane_proof.py`, both of 18
November, after WP3 stopped a second time, on a bright underside under a dark stripe toward the noon Sun
(`git show f38c7d77ad24:docs/evidence/CLOUDS/M3-handoff.md`).

- **XIX, the lit plane.** *On turrets, in the engine.* The toward-Sun still drawn one light term at a time:
  the lip over the face above it is 1.8 to 1 as built, 1.1 in the beam, 0.9 in the ambient light and 2.2 in
  solar diffuse; 2.2 still with the view boundary off, 1.7 with the flow term off, and 1.2 with the plane
  held level. Drawn as colour, the two depths the plane was inferred from are a deep column overhead and a
  short path to the Sun along the base, and the reverse across the face, so the inferred plane faced the Sun
  below and turned from it above. With one plane for the cloud the whole light is 1.1 to 1, level, halfway
  or facing the Sun. At a 15° Sun the level plane leaves every cloud flat and grey,
  and the halfway and facing planes keep bright sunlit sides over darker bases.
  *On part XV's boxes, against its photons.* Over the 64 faces the inferred plane is typically a factor of
  1.35 out, a level one 2.29, one facing the Sun 2.02 and one halfway 1.75. At Suns of 70° and 45° the three
  held planes are 1.48 to 1.52. At 15° and 6° the level plane's Sun-facing side is 0.09 to 0.49 of
  transport, and the halfway plane's is 0.64 to 1.54 with a far side at 1.6 to 5.3. A box is the inferred
  plane's best case. Halfway is the heaped type's plane because it is the nearest of the held planes on the
  boxes and loses nothing on the turrets.
- **Unrun:** a still from the built rule; a layered type; the far side of a turreted cloud at a low Sun,
  which WP5.3 judges; cost, which falls by the vertical reads the inferred plane took and WP3.9 records.

From `form.rs`, [the form control](../../../.orchestrate/evidence/CLOUDS/design-proof/form-control/README.md) of
28 November, after WP17 stopped on three more looks at turrets
([its handoff](../../../.orchestrate/evidence/CLOUDS/WP17-handoff.md),
[its cell isolation](../../../.orchestrate/evidence/CLOUDS/WP17/cell-isolation/README.md)). Part XVIII drew cells from
the side and passed a form that failed from the ground, so this one looks from where the player stands: one
fixed sky of six heaped cells, marched on the CPU from 2 m over the ground under a 60° Sun, toward, across
and away from it, in four forms that share the noise, the erosion's strength, the light and the camera. It
is a toy. It shows outline and relief, and nothing of the engine's light, map or cost.

- **XX, the form of one cloud from the ground.** *Turrets*, by `field.rs`'s rule at `d17d0963f`: with
  nothing eroded every cloud is a dome or a lens on a level base, with a terrace where a cap meets the dome
  and a thin skirt at the rim. Eroded, one cloud is a lens over a lens and another a cap on a stalk. Those are
  the kinds of flaw WP17's Metal and Chrome stills show, so the toy's camera tells the forms apart. *Puffs*,
  46 to 136 spheres a cell from 88 to 1,100 m in radius, as a signed distance with a 300 m fade length: heaps
  of different heights on one ragged level base, crowns in billows, a tower on one cloud, no two outlines
  alike, and no lens, cap, skirt or terrace. Where a far cell stands behind a near one its lit crown shows
  under the near cell's shaded base, as a second cloud. *The same clusters as two heights a column*, the
  lowest and the highest sphere surface, with and without a correction for the surface's slope: the outline
  is the puffs' to within a few pixels, and every overhang is filled to the sphere below it, which draws as a
  vertical curtain with streaks down it and turns the tower into a cylinder. So the form needs the third
  dimension, and the weather map's column cannot carry it. *Rise*: the puff sky with every cluster risen a
  quarter, a half, three quarters and all of the way through its base reads at each stage as a smaller cloud
  of the same kind: tufts, low heaps, a tower beginning.
- **XXI, three columns a sample misses**, from the review of 28 November, worked again by hand for this
  revision. *A grazed puff.* A sphere of 200 m radius with a 300 m fade at 0.04 m⁻¹, crossed by a column
  198.6 m from its axis: the chord is 48 m, from 501 to 549 m, the depth inside the surface is at most 1.45 m,
  and the optical depth is 0.04 / 300 × ⅔ × 1.45 × 48 = 0.006. Samples at 500 and 550 m read zero. *An
  overhang in column form.* A 300 m puff centred 900 m over the base, the column through its centre: the
  profile is a triangle that peaks at 1, its integral is 300 m and the optical depth 12. The fair type's
  vertical profile, with fades of 0.25 and 0.47, has a mean of 0.64, so coverage times that profile over
  1,200 m is 768 m and 30.72. Scaled by the optical depth it is 12, at a quarter of the puff's density from
  the base to the top. *A heap between map centres.* Texels of 320 m have centres 226 m from the point
  midway between four of them, so a heap of 150 m radius there is clear at all four and holds the centre of
  a 100 m voxel.
- **XXII, three cases two states or two readers get wrong**, from the review of 28 November's fixes,
  worked by hand. *A weight counted from a write.* Key interval 30, a reset at tick 0, parts first due at
  ticks 5 and 25. At tick 20 a weight of ticks since the newer key over the interval is 15 / 30 for the
  first part, half the change from tick 0 to tick 5, and the second part still shows tick 0. With the
  shown tick, `S = max(20 − 30, 0) = 0`, at or before both keys of both parts, and both show tick 0. At
  tick 35 `S` is 5: the first part, just written, holds keys at 5 and 35 and shows tick 5, and the second
  holds 0 and 25 and shows a fifth of the way from one to the other. *A ramp inside one key interval.* The
  game's response is 5 s of weather, so at 60× a tick moves coverage by 0.2: fair to clear is 0.50, 0.30,
  0.10, 0. At 0.10 a cell's share is zero unless its threshold is under 0.07, so the query and the map
  are clear over most mature puffs, and a part whose last turn came before the ramp holds the puff in
  both keys. *A shape counted twice.* Coverage zero and one directed shape with a footprint of optical
  depth 1: the field's column is 1 and the procedural column is clear. A heaped part of the field's column
  less the deck's is 1, and past the volume the column form's 1 and the shape's own 1 make 2.
- **XXIII, which rule makes each flaw of the form's first stills**, 28 November, after WP23 stopped
  ([its handoff](../../../.orchestrate/evidence/CLOUDS/WP23-handoff.md),
  [the record, stills and tool](../../../.orchestrate/evidence/CLOUDS/WP23-unblock/README.md)). Part XX drew
  a fixed layout of six cells, all whole, 8 to 15 km off. The build drew the valley's fair weather, where
  cells stand overhead and at every age, and failed on four cues. They are drawn again here by the
  builder's march through the builder's model at `aa8d61a8d`, with one rule switched at a time.
  *Nothing eroded:* every failing cue is in the spheres. *The union rounded over 80 m, and part XX's
  erosion in place of the builder's:* each alone leaves every cue where it was. *Every cluster standing
  whole:* the lenses in the middle distance become heaps, and a cell that coverage has part-selected, made
  to stand as high as a selected one, changes nothing, so the lenses are young and dying cells and not
  coverage. *A thermal's first sphere held to 600 m:* the shelf, the fold and the squared break are gone
  and the lenses are tufts. The causes: a thermal's first sphere was up to 1,270 m in radius with its
  centre 0.3 radii over the base, a dome up to 2.5 km wide with a plate under it; and the life envelope
  leaves half the cells under half risen, where a cluster shows the caps of its topmost spheres, each a
  lens five times as wide as it is high.
  *The revision*, five changes and nothing else: a first sphere of at most 600 m and at most 0.55 of its
  thermal's reach (it was 0.8), and at least 120 m; a lean of up to 0.7 of a radius a level (0.3); 8 to 12
  thermals a cell (5 to 8); and part XX's erosion, its threshold 0.85 of the profile's range with 28% of
  it from the shape volume read 4.3 times finer, and its density a 0.6 power of the depth past the
  threshold. On the same weather: heaps of different heights with billowed crowns and ragged bases, tufts
  and small heaps in the middle distance, and no shelf, fold, squared break, lens, curtain or cylinder.
  Three cells followed alone through twelve ages from 0.06 to 0.94 begin as tufts, rise into a heap and
  return to tufts, with no cap at any age. Each strip's six ages of decay are its six ages of growth in
  reverse, pixel for pixel, because the diagnostic's density has no term for the end of a life: the
  strips show that the cap is gone, and nothing of how a dying cloud frays, which is part XXIV's and
  WP23.2's to show. A second weather, 2,700 s
  and 17 km away, reads the same, where the build's form has slabs and domes overhead. Taken out of the
  revision alone, the 600 m bound brings back a dome, a slab and a lens; the share of the reach, soft
  lenses where a shallow cell is part risen; the erosion, smooth balls; the lean, upright stacks that
  repeat as pawns; the added thermals, no flaw. *Tried and worse:* a fade of half a puff's own radius
  (solid smooth balls), and a 120 m fade at the base (level plates under every large cloud). *What it
  costs:* 94 to 321 puffs a live cell, median 187, where the build's rule has 28 to 214, median 88, and
  the revision with the build's thermal count 56 to 220, median 120.
  *Not shown:* the planner read these alone. In the second weather two near clouds seen from almost below
  are soft rounded masses, and a thermal that stands clear of its cluster reads as a small tower, three or
  four to a frame. WP23.2's builder and its reviewer judge both.
- **XXIV, one number for the query, the drawn cloud and its shade**, 28 November, from the review of part
  XXIII's revision ([what changed for each finding, the stills and the
  tool](../../../.orchestrate/evidence/CLOUDS/design-revision-2026-11-28-3/README.md)). Three cases worked
  by hand, in units of the type's extinction with the firm edge a 0.6 power, and one drawn. *Two puffs
  that overlap.* Radius 300 m, centres 360 m apart, well over the base. The midpoint is 180 m from each
  centre, so 120 m inside each, and 240 m from the circle where the spheres meet, which is the nearest
  exposed surface of their union. At a 300 m fade the two depths give profiles of 0.4 and 0.8, and a
  threshold of 0.6 clears the join by the first and leaves cloud by the second. The interior depth is the
  first, which the model at `aa8d61a8d` computes and part XXIII's stills were drawn from. *Strength and
  erosion.* A half-strength cell's core and a full-strength cell's rim at a profile of 0.315. Eroding
  each cell's profile and then scaling by the strength: both are 0.5 uneroded, and at a threshold of 0.4
  the first is 0.5 and the second nothing, so a voxel that held one number, the uneroded density or the
  depth, would lose one of them. Scaling the profile by the strength first: the heaped profiles are 0.5
  and 0.315, the uneroded densities 0.66 and 0.5, and at that threshold 0.34 and nothing, each a function
  of its one number. *Blend and curve.* A layer with a full core at one key and clear air at the other,
  halfway: the blend of the two densities is 0.5, and the curve of the blended profile is 0.66. *Drawn:*
  part XXIII's revision again by its tool, with the strength scaling the profile before the erosion. With
  a strength that is whole from 0.15 of the rise, the three views differ from the same strength scaling
  the density after the erosion in at most 0.01% of pixels, and part XXIII's record found that sky the
  same to the eye as its revision, from which 0.6 to 2.2% of its pixels differ. With the strength the envelope itself, 2.5 to 5.6% of pixels differ from the revision's: grown
  clouds are the same, and a young or a dying cloud is smaller and broken into frayed tufts where the
  revision drew a pale rounded mass. One cell through twelve ages frays into tufts toward both ends of
  its life with no cap at any age. *Not shown:* the planner read these alone, and no still here is from
  a volume or a blend of two keys.
- **XXV, a face between two parts of the volume**, 28 November, from the review of part XXIV's revision
  ([what changed, and the calculation](../../../.orchestrate/evidence/CLOUDS/design-revision-2026-11-28-4/README.md)).
  Calculated, in units of a core's density with the firm edge a 0.6 power. Two voxels side by side in a
  full core, one each side of a face. The model holds both full through tick 31 and clear from tick 45.
  `K` is 30, the left part's turns fall at ticks 1, 31 and 61 and the right's at 30 and 60. *A filter
  across the face.* A point in the left part with 0.51 of the filter on its own voxel, each key filtered
  across the face and blended by the left part's weight: 1 through tick 59, 0.679 at tick 60 (0.383 under
  a threshold of 0.4), and 1 at tick 61. The dip is the right part's write, of a key the shown tick
  reaches 30 ticks later. Over 340 ticks that reader is up to 0.32 from its own part's line. *From the
  part's apron.* The same point reads 1 through tick 61 and then the left part's line, 0.967 at tick 62
  and clear at tick 91. A point as far inside the right part reads the right part's line, one tick ahead.
  The step at the face is never more than 0.033, which is what the two voxel centres differ by under
  either reader. *How large a step can be.* Two parts' lines through a change that is over in four ticks,
  as fair to clear is at 60×, differ by up to 0.42 of a core where the parts' turns fall one tick apart,
  0.83 at five ticks and 0.50 at fifteen. *WP24.6's seventh case at its limits:* a weight of a half, 0.4
  of the filter on the neighbour's voxel, and profiles of 0.25 and 0.35 at the two centres. The rule
  gives 0.476, a reader that takes the neighbour's voxel from the neighbour's keys 0.398, and one that
  stops its filter at the face 0.435. Over four such pairs the first is 0.05 or more from the rule and
  the second 0.02 or more, against the 0.002 that half a byte's step moves the density there. *Not
  shown:* nothing here is drawn, and no GPU ran.
- **Unrun:** the engine's light and its noise on the form; the weather volume's filter at 50 and 100 m
  voxels, where the toy's grid is 25 m; the column form past the volume and the band between them; a dying
  cloud, in motion; the blend of two keys 30 seconds of weather apart, where a fast cloud's two surfaces
  stand further apart than its fade; a preset change at 60× with the near heaps a second behind, and the
  parts of the volume thinning on different ticks through it; cost, and the refresh under it.
  Those were open when the WP23 model was selected. The [WP17 controls](../../../.orchestrate/evidence/CLOUDS/WP17/continuation/README.md)
  have since isolated the far-column and part-face failures.

## The system as it runs

| State | Owner |
|---|---|
| The weather field, its state and step, the density function, the f64 references | `thrum-cloud-model` (this module), no GPU dependency |
| The weather map, the weather volume, noise, the Sun's path in both bands, the layer and its history, the overlay, placed-volume sampling, the medium coefficients it writes for the view volume | `thrum-clouds` (this module), an effect on `EFFECT-GRAPH`'s seam |
| The view volume: its grid, its history, the joint integration of air, haze and condensate near the camera, and the lent aerial operation that reads it | `ATMOSPHERE` |
| The air's haze: how much aerosol, as a visual range, and what kind, as an Ångström exponent | The weather state; `ATMOSPHERE` owns what the air does with them |
| The surface field (ground heights and water levels) and the fog table | The game, like the type table |
| The committed weather state, with any directed shapes | The game's world; it travels in the tick page |
| Presets, the type table, looks, the library and its placement data, controls | The game (`examples/v1-game` behind its cloud selection; `examples/water` behind its own); never in engine crates or their tests |
| Sky, Sun, aerial, reflection and diffuse products; applying the cloud factor, the overlay and the haze scale | `ATMOSPHERE` |
| Stages, state commit, cadence, the knob list | `EFFECT-GRAPH` |
| Motion and reactive targets, history acceptance, reconstruction, the governor | `APPLE-PRESENTATION` |
| The residency of volume products | `CONTENT-LOOP` |
| The shell, typed controls, parameter files | `CREATOR` |

**A frame, in order.** `upload` takes the page's weather state and forms the travel at the display's time, from the frame's display phase.
`simulate`, on a new tick only: the due part of the weather map and of the weather volume; the
due tiles of the Sun's path in both bands and the ground field; the due part of the overlay. Each frame the
effect writes the medium coefficients at the view volume's sample points, and `ATMOSPHERE` integrates the view
volume. `ATMOSPHERE` filters its
reflection and diffuse products with the overlay. Sun passes and forward draw, with the cloud factor on every
direct-Sun term. Sky and stars draw. `after-opaque`: the sea, if the scene has one; then trace, resolve and
compose. Reconstruction, tone and present follow. On submission the effect commits its tick, anchors, refresh
phase and the history side.

**The example.** `examples/v1-game` gains a cloud selection, off by default. With it on, the game keeps a weather
state in its world, adds the cloud contribution after any sea, and shows cloud controls. With it off the game,
its world, its page and every frame are what they were. The selection replaces the diagnostic shade provider.
With Ground it also gives the field the valley's heights as a surface field and a fog table, declares
`ATMOSPHERE`'s view volume, and replaces that module's labelled test medium.

**Creator journey.** A scene adds the cloud contribution with a profile that names its capabilities, a type table
and, if it has shapes, their footprints; it steps a weather state in its world, and puts it in its page. A scene
that composes its sky adds directed shapes to that state. A scene with mist adds Ground, a surface field made
from its own terrain and water, and a fog table, and declares the view volume. Changing coverage, type, wind or time scale needs no rebuild. Changing the
profile or the library rebuilds the effect and resets its histories.

## What CLOUDS asks of other modules

Settled in [the module list](../ARCHITECTURE.md#seam-rulings-for-clouds). Rulings 1 to 5 and 10 are each built by this
module's builder in the owning module's files, with that module's items unchanged and its tests kept passing,
and each is absent from a scene with no cloud provider: the same shader text, passes, storage and bytes as
today. Rulings 6 to 8 are `ATMOSPHERE`'s own work, in its WP7 and WP8, and this module uses them as built.

1. **A provider may write the Sun-path optical depth on the GPU** (`ATMOSPHERE`, WP2). Today's field is CPU bytes
   with a rigid drift, read along the true Sun, with a factor of exactly 1 below a lowest elevation and outside
   the region. A provider may instead register a texture its own `simulate` pass writes, with, each frame, its
   mapping, the path direction its columns follow, a border width and one `tau_far`. Such a field is read
   along its path direction at every Sun elevation, and a receiver's factor is `mix(exp(−tau_far), exp(−tau),
   w)` with the border weight `w` above, so it is continuous in the Sun's elevation and across the region's
   edge. The CPU-fed form states none of these and behaves exactly as now.
2. **Aerial transport to a far sky point** (`ATMOSPHERE`, WP3): the lent operation beyond 32 km, as above.
3. **A sky overlay in the reflection and diffuse products** (`ATMOSPHERE`, WP8). If the incident-light meter has a
   Sun term without the cloud factor, it gains it at its metering point.
4. **A haze scale on solar in-scatter** (`ATMOSPHERE`, WP8). A scene that declares `ATMOSPHERE`'s view volume
   takes no haze scale.
5. **A cloud selection in two games** (`SHOWCASE`'s `examples/v1-game` from WP2; `WATERS`'s `examples/water` in WP11),
   off by default, leaving each game unchanged when off.

6. **The view volume takes a provider's medium coefficients** (`ATMOSPHERE` WP8): extinction, a solar kernel and
   an ambient source at the sample points it gives, weighted by the provider's near weight, summed with the
   air's before integration.
7. **The Sun-path optical depth has a ground band** (`ATMOSPHERE` WP8), which holds the whole path to the Sun
   and is read at the receiver's own position in place of the cloud band's value, never added to it.
8. **The air's haze is an input** (`ATMOSPHERE` WP7): the aerosol's amount and its kind, an Ångström exponent,
   which the weather state supplies.

9. **The display phase** (`EFFECT-GRAPH` WP4): where a frame's consumed target lies between the last two committed
   ticks or past the newest, bounded at 50 ms, with the frame's observation, lead, lead status and tick's due
   time on the capture record. This module reads it in WP2 and builds none of it.

10. **A contribution may hold storage sized by the scene's extent** (the module list's ruling 9; built by this
    module's builder in WP15, in `thrum-render`'s contribution seam and the frame host's extent preparation).
    A contribution says whether an extent needs more than it holds, and one that does supplies a job that
    prepares the replacement where the frame host prepares its own targets: on the Mac that is the preparation
    worker, and the render thread creates no texture, view, bind group or pipeline from the call that collects
    the worker's inputs to the end of the switch. The ruling adds to a resize and
    changes none. When no contribution needs more, a resize is prepared, refused and published as it was
    before the ruling, for one contribution and for a list of them, whether or not a member declares secondary
    view slots and whether or not such a member has bindings of its own to replace. One input had two outcomes
    before the ruling and keeps both. On the worker's route, a member that declares a slot and returns no job
    from its secondary resize hook, at an extent that changes its slot's extent, is resized when a list holds
    it, because the list supplies the job for its members, and is refused with an error when it is attached
    directly. WP15.17 lists the cases.

Everything else is used as built: effect stages, histories and cadence; the sea's depth write, which the trace
treats as geometry; the temporal contribution; leases of volumes; typed controls; and `PLATFORM-RUNTIME-MAC`'s
presented-time witness, which WP19, WP20, WP25 and WP12.6 read on the built-in display
([holding the display's refresh](#holding-the-displays-refresh-while-clouds-drift-wp19-and-wp20)).

## Cost account

Estimates, unmeasured, at a 2560×1440 render extent and 120 frames a second. Broadsides' figures are measured
there, not here.

| Work | Rate | Size | Estimate | Broadsides |
|---|---|---|---|---|
| Weather step | Tick, CPU | One record and at most 16 directed shapes | Microseconds | |
| Phases | Frame, once a ray; the tables at preparation | One table read and one closed form; a table for each row of the type table, about 4 KiB each at 1,025 entries, with the Sun term's four numbers | None in the march | |
| Weather map | Half a second of weather, in parts: 2 Hz at 1× | 4 levels × 256², two textures, or three where the deck's own column needs one. A heaped texel integrates its column between the heights the puffs enter and leave it | Under 0.1 ms a frame at 1× under turrets; WP24.5 records it under puffs | 2 ms an update |
| Weather volume | Spread each shared key's fill across half the presentation delay | Two levels of 512² columns, 96 and 48 voxels deep, 37.7 M voxels plus aprons. Compared with WP24's two keys and 30-tick fill, staging one further byte per voxel costs about 36 MiB before aprons and the 15-tick fill doubles regular write throughput. Entering strips also need all valid key states. Each live voxel evaluates the same puff field. | Record actual allocations, regular fills and the largest fill on recovery. WP17.5 records first-frame cost and WP25 owns cadence. |
| Noise | Preparation | 128³ and 32³ | None in a frame | |
| Sun's path | At 1×, near level over 8 frames, mid 32, far 128 | 3 × 256² columns (80 m, 320 m and 1.6 km wide, the last reaching the horizon), 48, 32 and 16 slices of the coarse density, which reads the map, the weather volume and the shape noise, and a placed cell's slab where its volume form has weight: 6.3 M stored slices to fill, about 0.5 M a frame. A stored slice is one or more density reads: part H's accuracy figures took four | 0.1–0.2 ms | 2.2 ms shadow |
| Ground field and far value | With the Sun's path; the far value each frame | 1024², and a mean over the outermost level's ground slice | Under 0.05 ms | |
| Time-lapse | The map's and the Sun path's ages are held in weather time; the weather volume's fill is the same at every time scale | At 60×, the whole map (262 k texels) and up to the Sun path's whole fill each frame | Unestimated beyond those counts; WP2 records 1×, 8× and 60× | |
| Trace | Frame | 640×360 rays, three quarters sky: 3–7 M reads, up to 16 M with three local light samples; the Sun term adds one read of the Sun column's last slice and four exponentials a lit sample, and no density read | The largest term; WP3 measures it | 268 ms; 33 M density evaluations |
| Resolve | Frame | 1280×720 texels | 0.1–0.2 ms | 0.9 ms |
| Compose | Frame | Sky pixels at render extent; a pass that loads scene colour | 0.2–0.4 ms and a tile pass break | |
| Sky overlay | An eighth a frame | 6 × 48² rays, coarse density | Under 0.05 ms | 15 ms capture |
| Ground sources | With the map; the surface texture once | In the map, each ground row's air factors: its extent and the cut of its noise. Apart from it, one world-anchored texture of the surface field and the datum | Within the map's line, and one more read a sample for the surface | |
| Ground band of the Sun's path | With the Sun's path | 3 levels × 256² columns × 8 to 12 heights, with one visibility bit a node | As the cloud band, about a quarter of its samples | |
| Medium coefficients | Frame | One sample for each view-volume cell inside the handover (about 0.7 M of 0.9 to 1.4 M cells): the map, the shape noise, the Sun's path | Unmeasured; Frostbite's write and lighting of a like grid took 2.5 ms on a PlayStation 4. WP14 records it | |
| Far condensate in the trace | Frame | The same rays, longer where mist lies between the handover and the land; a stop for each pixel of a texel, kept as the ray passes its depth; one lent aerial read for each part of a ray that holds condensate, one for a ray through a cloud and up to tens through thin mist in thick haze; and the texels traced out of turn where no carried stop passes | Unmeasured; WP15 records it beside WP9's, with the rays traced out of turn | |
| Memory | | Weather 4 MiB, the WP24 weather volume about 72 and up to 9 more for its aprons (WP17 staging and distant profile above are additional), noise 2, Sun's path 13, ground 2, layer history and trace 25, footprints about 1, library 27 MiB as R8 or 14 as BC4, growth track the same again; the library is held by every scene that declares Shapes, shadow-only included. With Ground: the surface field and datum about 2 MiB, the ground band about 4, the medium coefficients about 8 at 160×90×72, and four stops a texel in the layer and its history where there was one, about 52 | About 128 MiB plus the library, and about 66 more with Ground | 62 MiB plus history |

**First-frame records and timing tripwires** ([brief](../VISION.md), decision 3). `scripts/cloud_cost.py`, created in
WP2, takes a paired record of one scene at one view, capture off: the scene with clouds and with them absent,
giving the whole frame, each cloud pass's GPU time by name, the bytes of each resource and the load on the
machine. A record trips a wire when the whole frame with clouds is over the display's refresh interval, when a
pass is about 25% or more over its last comparable record, or when a cost grows faster than the work that was
added. A tripped wire is investigated in the work package that tripped it, and the record says what was measured
to find the cause and what was fixed or left as a follow-up in the log. Stutter in the clouds' own motion, a
step that does not match its frame's display time, is judged in the `realtime` inspections.

First-frame timings are tripwires. WP17.7 qualifies the fair form against the
[clean 67% gameplay GPU screen](#wp17-cloud-form). WP20 and WP25 judge presented cadence by lost
refreshes and the longest stall against the same game without clouds on the built-in display.
`cloud_cost.py check` measures the scene again and fails only on a missing measurement or a missing
investigation. It holds the committed record and its own fresh measurement to one list: for the scene named,
a run with clouds absent and a run with clouds visible, at one view; and from the visible run, the cloud
passes by name, the work the scene's item names (rays and samples where there is a trace) and the bytes of
each resource. A record or a measurement with no clouds-visible run fails whatever its timings, and so does
a record whose tripped wire has no investigation beside it. The fresh measurement is what ties a record to
the code being checked; the record's commit is written down and decides nothing, because a record pinned to
a commit goes stale at every merge. `cloud_cost.py refuse` shows the list has teeth: it puts the committed
record, with every clouds-visible run replaced by its clouds-absent run, through the same validation and
passes only when that is turned away. WP3.9 runs it, and every later scene goes through the validation it
proved. Presented cadence on the built-in panel, by the OS-reported presented times, is attended setup: it
is judged for the weather sky in WP20's wind series, and in WP25's for the fair workload requalified on the WP27 release candidate, and recorded for the
finished sky in WP12.6.

**A record names what it measured.** A record's validation reads the entries themselves: in each
clouds-visible run, a GPU time above zero under each cloud pass's name and a byte count above zero under
each resource's name, in the committed record and in the fresh measurement alike. The words of a pass in a
note prove nothing. From WP24 the weather volume's pass and its resource are on those lists, so a record
taken before the volume existed is turned away whatever a note in it says (WP24.5, WP17.5). The shade
scene's record is three clouds-visible runs, one at each of 1×, 8× and 60×, and each gives the largest fill
of the weather volume in one frame as a time above zero. A record with a speed missing or repeated, or
with no largest fill, is turned away too (WP24.5).

WP17.5 takes the first-frame record of WP17.7's qualified renderer with the shared weather keys
and staging allocation. The gameplay build and each sky arm emit the same SHA-256 digest from the
common production inputs. Hash the active formation and density source, baked profiles, map fill
and its form inputs, local-volume and occupancy construction, lighting and temporal reconstruction
code, and their production profile defaults. Thus a change to crown placement, lighting code or
the default sampling schedule changes the digest even at identical resource sizes.

For WP17.7 replay the valley pans with the WP26 camera path and timing, seed, weather,
wind, Sun, target-specific scale and active effects (TAAU, WorldLight and cloud shadows).
At each timed Metal extent, match the cloud recipe and effective sampling policy to the
repaired player view there. Record the refresh pattern for stable interiors, uncovered edges
and invalid history, and the local light sample count. The qualified valley sky refreshes at
stride two.

WP17.5 pairs saved and fresh fixture receipts by effective selection, refresh stride and local
light sample count, recorded separately from the digest. Its sky arms use (stride, samples) of (1,3),
(2,3), (4,3), (1,1) and (1,0). Only those benchmark overrides vary between sky arms. Compare the
resource names and byte counts within each pair. Compare every sky arm's digest and
`far_form: local-volumes` to the qualified renderer. Keep the timings and investigations with
the receipts and retain WP3.9 as the pre-volume negative control.

## Risks

1. **The trace costs too much.** Early sign: WP3's record. The wrong fix is dropping the local light samples or
   the detail noise below what the look needs without saying so. The designed ones: a sparser refresh (one texel
   in sixteen), a coarser far step, fewer local samples with a finer near level. WP3 tries the ones its record
   points at and records what each did to the cost and to the look. Building goes on either way; what remains
   over the refresh interval is written up as a follow-up for the performance phase. The weather sky under the
   fair preset is the exception from WP19 on: there a refresh lost to the clouds is fixed, first by moving when
   work is done, and a remedy from this list brings the stills and sequences it changes back for inspection.
2. **Procedural cumulus fails when one cloud is looked at alone.** It has twice. WP3's first form was one
   dome a cell: domes, lenses and shelves, through three looks. Turrets and the billow field replaced it
   (part XVIII) and gave a sky that reads as scattered cumulus at a glance, with separate clouds, varied
   sizes, solid interiors and parallax. A cloud seen alone kept four flaws: stacked level shelves under the
   large clouds toward the Sun; a lip or level band under an isolated one; a hooked fold or squared break in
   a lower edge across the Sun; and caps, wedges and cones that repeat in the middle distance. The lead
   parked the cue on 18 November 2026 after five rounds of looks, and WP17 took it up on 27 November. Three
   more looks, on the Mac and in Chrome, left a smooth dome over a folded rim, a notch between two hanging
   flaps and pointed tops on level skirts. Puffs replace turrets ([part XX](#check-that-it-can-work)).
   The puff form's first build (WP23) failed its stills from the model on a shelf and a fold across the
   Sun, lenses and a squared break away from it, and a cap on a dying cell. Those are the size of its
   puffs and not the form ([part XXIII](#check-that-it-can-work)), and
   [a puff is now bounded](#one-weather-field-in-the-air-frame).

   What those rounds established, in [WP3's erosion notes](../../../.orchestrate/evidence/CLOUDS/WP3-erosion/README.md),
   [WP17's evidence](../../../.orchestrate/evidence/CLOUDS/WP17/README.md) and
   [its cell isolation](../../../.orchestrate/evidence/CLOUDS/WP17/cell-isolation/README.md):

   - The outline flaws are in the density and not in the light. They are in the trace's opacity before
     light is composed, and the CPU point march draws them with no weather map, no mip and no light. Turning
     the lit plane, and taking the local light samples away, changed brightness and fine stripes and no
     outline. One cue is not placed: the lit rim inside the isolated cloud's cap. The isolation march had no
     light, and the builder left the rim to a lighting or depth diagnostic. If WP17's stills show it on
     puffs it is a question for the light first, and no reason to change the form.
   - One cloud alone keeps its smooth cap and its level base with every other cell removed, with nothing
     eroded, and with the first octave of the billows coarsened from eight lobes to six and to four. So the
     cap is the column's own form and no noise setting removes it.
   - Part of a shelf is another cloud. On the rays of one shelf the near cell has no extinction at all and a
     cell two sites farther off is opaque. Clouds in line toward the horizon are a real sky; they read as one
     cloud's shelf when both are flat-topped and evenly pale.
   - Tried on turrets, each leaving a flaw: erosion from 0.10 to 0.61; a wider and a narrower pitch; deeper,
     and then evenly drawn, depths; a doubled noise wavelength; a stronger taper; lower water with a longer
     base fade; a higher clearing threshold; independently varied widths; lifted and joined shoulders; varied
     crown curvature; billows stretched upward; a softer heaped edge.
   - On puffs (part XXIII): a sphere several fade lengths across is a dome, a plate or a lens whatever
     erodes it, and rounding the union, changing the erosion and standing every cluster whole each left it
     so. Tried on puffs and worse: a fade of a puff's own, a shorter fade at the base, a rounded union.

   The causes, as the design now takes them: a height a column cannot overhang, so every side is a slope
   down to a level base; a profile stretched to each column's height erodes a rim by nothing; and two clouds
   in line need a shaded base over a lit crown to read as two. The puff form answers the first two in the
   density. The third is the light's and the inspection list's: WP17.1 asks for it by name.

   WP23 judged the model's stills before WP24 built the volume. For the gameplay renderer the
   [WP17 form decision](#wp17-cloud-form) owns the diagnosis, candidate and stopping rule.

   **Never:** a height a column in place of the cluster, or one dome a cell; a form only the trace has, since
   the query, the map, the weather volume, the Sun's path and the trace read one density, which WP24 holds;
   a column the query does not give, such as a share standing in for heaps a far level cannot resolve or a
   field smoothed for it; a puff that moves sideways or changes size in its cell's life; a puff larger
   than twice the fade length, or a thermal that is one dome on the base; an erosion or a scale that is
   one cell's own once the heaped profile is formed, such as a threshold that reads a cell's age or a
   strength applied after the erosion, since a voxel holds one number: fraying is tuned through the
   strength.

   **The volume through a fast change.** In the 12-tick trial, frame 208 showed a face cut two
   committed ticks after frame 207. The two parts held 34/46 (both clear) and 25/44 (fair/clear).
   WP17 adopts [one published pair](#the-weather-volume). WP17.6 judges the visible transition and
   WP17.8 judges motion between keys. [Marked face and key receipts](../../../.orchestrate/evidence/CLOUDS/WP17/continuation/README.md).

   **Who judges it.** WP17.1 and WP17.2 isolate the procedural fair sky with the placed share at
   zero. WP17.3 and the sunset inspection judge the presets as played. WP24 established the shared
   density implementation. The [cloudscape inspection](#cloudscape-inspection) judges its appearance.

3. **The reconstructed layer ghosts or crawls.** Early sign: WP3's pan. Fallback: refresh every texel every
   frame at a lower layer scale, which removes the layer's history from the picture.
4. **Low-Sun relief is lost in the summed product**, or its coarse density shades an eroded edge visibly
   differently from the cloud that is drawn. Early sign: WP3's and WP5's low-Sun stills. Fallback: more local samples at low Sun, or a finer near level. The same
   holds for a placed shape, whose shade edge the product places within one column's width (part H): WP6's
   record and its stills of a shape's shade are the early sign.
5. **`ATMOSPHERE`'s products resist the overlay**, because their storage is relative to the Sun. Early sign:
   WP8's first test. The ruling states behaviour, not storage; if the producers cannot compose it, the proposal
   goes to that module's log.
6. **Chrome refuses a format, count or binding the Mac accepts.** Early sign: WP2 runs under WebGPU's default
   limits on the Mac, and WP4 is the first real Chrome run.
7. **The droplet's forward peak aliases or flickers** in the part-extent trace, as a ring or a crawling aureole
   around the Sun through thin cloud. Early sign: WP5's stills and pan toward the Sun. The fix is in the phase's
   evaluation (its precision, its table's spacing, or the angle taken at the texel's centre), never a return to
   the wide lobe or to a rule that loses energy; a game that wants a softer look gives its own four numbers.
8. **The handover shows**, as a ring a few hundred metres out where mist is softer on one side than the other, or
   where a low deck overhead is drawn at the volume's cell size. Early sign: WP15's walk and pan. The fixes, in
   order: a longer ramp; a nearer handover; a finer grid inside it. Never a second density for the near field.
   A bank that is brighter or dimmer from one integrator than the other, in WP15.13's stills, is a different
   fault: the two are not taking one source. The fix is to find the input that differs (a depth, the weight,
   the direction to the eye), never a gain on one side.
9. **Mist reads as a flat grey slab**, without the glow, the soft top and the wisps of the shipped bar. Early
   sign: WP14's first stills. The look is in the fog table, the noise and the phase, and is tuned against WP14's
   list with a fresh opinion; three failed looks on one cue go to the log and end `BLOCKED`.
10. **Carried stops ghost or cost too much.** A ghost follows a mover across far mist, or a fast pan traces so
   many texels out of turn that the frame is late. Early sign: WP15's sequences and its record of rays traced
   out of turn. The fixes, in order: a tighter stop tolerance for a ghost; for cost, a coarser layer where
   stops end on surfaces. Never a stop filled from a neighbour or blended between two depths.
11. **Far mist in thick haze takes its air wrongly**, as a bank too bright or too blue against the land behind
   it. Early sign: WP15.4's stills in thick haze. The fix is a smaller part bound, never one part for the
   ray.
12. **The type's plane lights a cloud too evenly, or the view boundary shows.** A plane held for the whole
   cloud cannot darken a far side as a plane turned away from the Sun did: on part XIX's boxes the far side
   at a Sun of 15° and lower is 1.6 to 5.3 times transport, and at noon the Sun side and the far side are
   nearer each other than photons leave them. Early sign: WP3's noon stills, as a cloud that reads flat, and
   WP5's at a low Sun, as a far side nearly as bright as the lit one. The boundary term turns on where a view
   ray enters between the lit plane and the far one, and would show as a seam along a cloud's shoulder. The
   fixes, in order: the plane's turn, by eye, for the type; the boundary depth; the type's water, which
   deepens the Sun column. The builder makes them and records what changed. If a low-Sun far side still fails
   WP5's list, draw each light term alone first, as [WP3's controls](../../../.orchestrate/evidence/CLOUDS/WP3-plane/README.md)
   did, and log which one holds it. Never a second light, a return to fixed orders, or a plane read from a
   sample's depths: that plane drew WP3's bright lip under a dark stripe on turrets, and is the likely cause
   of the level dark band on its domes before them.
13. **The V1 game changes under the selection.** `SHOWCASE` edits the same game. WP2.1's test that the game
   is unchanged with the selection off stays in `./dev check`, and the scheduled main-branch check
   `exact-images` verifies every registered image after each merge.
14. **A high Sun flattens the broad lobes of a placed cloud.** WP10 found it on Metal and in Chrome alike: at
   noon the lower right face of the congestus core, from 40 m, and the left lobe and bridge of the mediocris
   twin turrets, from 2 m, read as one even grey. WP10's finished gallery then showed the same on two more
   shapes at noon, from both heights: the upper left lobe of congestus-forked reads as one even grey, and
   the head and middle lobe of fair-head-tail merge into one face. All twelve shapes show their depth at a
   10° Sun, these four included. The lead parked the cue on 26 November 2026, after three looks: at the bar
   of shipped games a high Sun that flattens a broad lobe is plausible. The lead decided the same day that
   the four shapes are one cause, the Sun's diffuse light into a broad lobe under a high Sun, and not four
   defects. So the weakness is a known limitation, and this module finishes with it: WP10 closes on the light
   it retained, and WP12 closes the finished sky on that light, with the weakness listed in the maturity ledger
   (WP12.9). The relief is taken up afterwards by [the noon-relief follow-up](#the-noon-relief-follow-up),
   which is no work package of this module. Nothing waits for it, the module's close included.

   The limitation is known by its cue, not by a list of shapes. The cue: at noon a broad lobe of a library
   shape reads as one even tone, or merges with the lobe beside it, and the same shape seen from the same
   height at a 10° Sun tells that lobe apart by its shading. The 10° view is the test, because it shows that
   the voxels hold the relief and only the high Sun's light loses it. In WP10 a noon lobe that shows the cue
   fails no inspected item, on any of the twelve shapes: the reviewer says which shape and lobe, and judges
   the rest of the item's list. WP10's evidence names every shape and lobe that shows it, the four above
   among them. WP10 holds all twelve shapes to their shading at a 10° Sun, so in the work packages after it
   (WP14 to WP16, WP11, WP17 and WP12) a broad lobe of a library shape that reads flat at noon fails no
   inspected item either. Nothing else is excused: a broad lobe that reads flat at a 10° Sun fails on any
   shape, in WP10 by the fifth line of WP10.1's list; and at noon every shape is still held to the other
   four lines of that list, so one that is no longer recognisable as itself, is lit apart from its
   neighbours, or shows a box, seam, voxel step or filtering band fails. The follow-up holds every shape to
   its shading at both Suns once the light has changed, and holds the shapes whose noon light it changes to
   those four lines again.

   What WP10 found, in [its handoff](../../../.orchestrate/evidence/CLOUDS/WP10-handoff.md) and
   [its lighting controls](../../../.orchestrate/evidence/CLOUDS/WP10/lighting-controls/README.md), with the
   light it retained, on `build/clouds` at `f2bdb692ab3d`:

   - The fault is in the Sun's diffuse light. WP10 began with curved arcs on a ridge at noon. Captures of each
     light term alone put them in the solar diffuse term, and the forward lobes and the sky's ambient light
     have no matching mark. A finer Sun march (a least step of 42 m for 66 m) and a blue-noise offset turned
     on each submission both kept the arcs, and the control with no local samples removed them.
   - The retained light gives the diffuse light the broader Sun-path column under a high Sun, which reduces
     the arcs and by itself leaves the lower lobes flat. A filtered, symmetric density probe restores part of
     the relief, and the flank away from a low Sun.
   - Ruled out: a one-sided density probe, which drew brighter relief and a chain of pale marks across the
     core; and a stronger response to local depth
     ([its patch](../../../.orchestrate/evidence/CLOUDS/WP10/lighting-controls/daylight.patch)), which
     brightened the folds of the crowns and left the lower lobes flat in three views.
   - Not tried against this cue, by WP10's record: the constants [risk 12](#risks) gives for a cloud that
     reads flat, which are the plane's turn, the boundary depth and the type's water.
   - Not shown by any control, and the planner's reading only: the Sun term reads three depths and no facing
     ([the lit plane](#cloud-light)). Under a high Sun every Sun column through a broad lobe is deep, so the
     diffuse light is nearly even across the lobe's faces, and the ambient light reads only the column above
     and below a sample. None of these says how open a point is to the lit cloud and the sky around it, which
     is what tells a crease from a crown.
   - Not shown by any control: that congestus-forked and fair-head-tail lose their relief to the same term.
     The controls above were drawn on WP10's ridge view at noon, before the finished gallery showed these
     two shapes. The lead's decision rests on the pattern, which is relief at a 10° Sun and none at noon on
     a broad lobe ([the forked lobe](../../../.orchestrate/evidence/CLOUDS/WP10/qualification-forked.md),
     [the head and tail](../../../.orchestrate/evidence/CLOUDS/WP10/qualification-head-tail.md)), and the
     follow-up's control is drawn on each shape.

15. **A shaft of sunlight below broken cloud is lost where it meets the mist.** WP14 found it on Metal and in
   Chrome alike. Under the broken preset a warm diagonal stands in the air below an opening and is followed
   down to the mist's upper edge, and there it spreads into a level glow, a broad strip or a pool
   ([Metal](../../../.orchestrate/evidence/CLOUDS/WP14/shaft-target-pairs/metal-focused-close-20-crop.png),
   [Chrome](../../../.orchestrate/evidence/CLOUDS/WP14/shaft-target-pairs/chrome-focused-close-20-crop.png)).
   More than 40 matched experiments on the two targets did not change that
   ([WP14's handoff](../../../.orchestrate/evidence/CLOUDS/WP14-handoff.md)). The lead parked the cue on
   26 November 2026, as risk 14's was: it is a known limitation, WP14 closes on the light it has, no scene is
   authored to show a shaft, and the mist's light is not reopened in WP14.
   [WP22](#the-broken-cloud-shaft-follow-up-wp22) takes the cue up as the module's last work package, after
   WP12, so no work package waits for it: WP14 to WP12 are built and closed with the limitation, and WP12.9
   lists it in the maturity ledger beside risk 14's.

   The limitation is known by its cue: under broken cloud, sunlight through an opening lights the mist it
   reaches as a pool, a broad strip or a level glow, and the beam seen in the air above is not followed below the
   mist's top. In WP14, WP15, WP16, WP11, WP17 and WP12 that fails no inspected item, on the Mac or in
   Chrome, and no builder of those work packages tries a look or a scene for it. Nothing else of K10 is
   excused: mist glows toward a low Sun and is grey away from it; a prop's shadow weakens with the mist over
   it; shafts stand in the mist below a ridge line (WP14.6); the shadows of ridges and clouds lie across far
   mist, and mist in shade is dimmer than sunlit mist beside it (WP15.6); and shafts stand in haze under
   broken cloud (WP16.3), where the air above the mist already shows them.

   The limitation excuses the missing shaft and no frame. Under the broken preset a blocky edge, a tile, a
   step or banding in the mist that sunlight reaches fails as it would anywhere in mist, and so does shaded
   ground in mist that is black. WP14.6 and WP14.9 judge that in six selected stock views, taken under the
   broken preset as it ships, on Metal and in Chrome: the four matched takes of
   [its record](../../../.orchestrate/evidence/CLOUDS/WP14/shaft-target-pairs/README.md) and the close and
   near-top views at a 16° Sun. The record's other frames are not judged. Some are also stock, such as the
   western and near-cross framings and the weather scouts, which change only the camera and the clear air's
   visual range; the rest are trials with a placed cloud, a placed bank or a changed shader. The six selected
   views are enough, and nothing more is captured for them unless one of those lines fails, which is then a
   defect of WP14 to fix and show.

   What WP14 found, in [its handoff](../../../.orchestrate/evidence/CLOUDS/WP14-handoff.md),
   [its matched frames and controls](../../../.orchestrate/evidence/CLOUDS/WP14/shaft-target-pairs/README.md),
   [its source isolation](../../../.orchestrate/evidence/CLOUDS/WP14/shaft-follow-up/README.md) and
   [its Sun-path atlas](../../../.orchestrate/evidence/CLOUDS/WP14/shaft-target-pairs/world-atlas/README.md),
   on `build/clouds` at `bf2635c8e`. Each trial's scratch patch is beside its frames, and none was promoted:

   - The light belongs to the opening and to the mist. The clear preset removes the diagonal and the striped
     light from the same view. With Ground declared clear the diagonal stays over the ridge, a lit patch
     shows on the land, and the bright bands in the mist are gone.
   - The best frames are the close views at a 16° evening Sun, with mist at half amount and a clear-air
     visual range of 20 km. Sun elevations of 10°, 24° and 40°, visual ranges of 6 and 12 km, the weather
     advected at 60×, and mist at full amount gave moving or broad patches and no shaft.
   - Ruled out as the only cause, each by a control: the mist's depth and water (seven trials, 95 to 134 m
     for 36 m, at 0.33 to 0.62 of the water, raised the pool); a local bank at the landing (six variants
     made a brighter pool, and narrow banks showed blocky edges); the opening's width (seventeen takes with
     two placed clouds staggered along the Sun's direction, at four offsets, from lower cameras and with a
     bank, darkened the surround and left the beam spreading at the mist); the ground band's spacing (20 m
     for 80 m across and 4 m for 12 m up moved the shaft and its landing by under one 8-bit level); the
     diffuse solar term (with the beam alone the landing lost under 3 levels and stayed a broad strip); the
     upper cloud's own radiance in front (removing it sharpened the edge in the air and changed little below
     the ridge); and gaps in the Sun's path (the atlas shows several openings whose Sun rays cross
     consecutive occupied heights of mist).
   - Where the light is: along the view rays of the two best views the lit mist lies 1.6 to 4 km from the
     camera, at distances that differ row by row, and the highest row meets no mist. Eight takes moved
     toward the far peak and gave pools and shallow strips.
   - The lead's reading, shown by no control: the spread persists with the beam alone, so the likely cause
     is how light is carried in the mist, and not sampling or placement.
   - The planner's reading, shown by no control: every lit region measured lies beyond the view volume, in
     the trace, in a layer 36 m deep seen from outside at a low angle. An opening's beam is hundreds of
     metres across at the ground, so in a layer that hides the land behind it the eye sees the layer's lit
     top, which is a strip. The records name no take from inside thin mist with the beam within the view
     volume's reach, seen across the Sun against shaded ground, which is where a shaft in mist is seen in
     the world and where the scene's shadows and the view volume's cells draw it.
   - Not tried, by WP14's record: which integrator draws the lit region in each view; how sharp the
     opening's edge is in the cloud band's optical depth where the ground band takes it; and how much of
     the shaded mist's brightness is ambient light, which sets the contrast a beam can have.

## The broken-cloud shaft follow-up (WP22)

WP22 is the work [risk 15](#risks) parks. It is the last work package, after WP12, so it holds up no other.
The finished sky closes at WP12 with the limitation listed (WP12.9), and the builder who passes WP22 takes
it out of the ledger (WP22.7). It changes light that WP14 to WP12 closed on, so it answers for what the
change does to the mist they accepted (WP22.2 to WP22.5), and to the sky of every preset whose cloud it
changes (WP22.8).

**The bar.** Low sunlight through broken cloud into valley mist as in Red Dead Redemption 2: a beam below an
opening that keeps its direction and both its edges from the air into the mist, brighter than the shaded mist
beside it. It is judged by WP22.1's list in the valley and under the broken preset as they ship. A scene, a
cloud, a bank or an opening authored for the frame does not pass it. WP14's retained frames say where the
beam was lost and set no bar.

**The two controls.** Each takes one thing away from the view and keeps the rest, and WP22.1 judges the view
beside each by what that one thing accounts for. The clear preset takes the cloud: the beam below the
opening goes, in the air and in the mist, and light that needs no cloud stays, such as a shaft below a ridge
line and the mist's glow toward the Sun. Ground declared clear takes the condensate and nothing else: the
part of the beam that the mist drew goes or is fainter, and the beam in the air's haze stays along the same
line of sight, lit through the same opening, with the lit ground below it. WP16.3 asks for that shaft in
haze, and [WP14's control](../../../.orchestrate/evidence/CLOUDS/WP14/shaft-target-pairs/chrome-focused-near-top-mist-clear-20-crop.png)
shows it. So neither control has to be empty of light. The controls are judged on the portable recipe, on
the Mac and in Chrome (WP22.1, WP22.2). The Apple recipe resolves the same light with MetalFX, so WP22.4
takes no control there and judges the shaft itself and its motion.

**Motion.** K6 holds over the shaft under both reconstructions. A shaft follows its opening: for as long as
it shows, it stays below the opening along the Sun's direction as the field drifts, and leaves nothing where
it stood. It need not last as long as its opening does. K4's weather and K8's hollows end shafts in ordinary
ways: the opening closes; a widening gap joins its neighbour, the mist between the two lit regions
brightens, and the beam loses its edge though the opening has grown; or the beam moves out of a mist-filled
hollow. A shaft that fades or ends for a cause the frames show fails nothing. What fails is the
reconstruction's: a flicker, a crawl, a pop, a beam that lags its opening, or a ghost where it stood. WP22.4
follows the shaft under MetalFX, and WP22.2 under TAAU in Chrome, in one view that holds a shaft and its
opening together, at 1× and at 60×, by the same four lines. The walks and pans borrowed from WP14 and WP15
show dawn fog and a far bank and do not stand in for that.

**The investigation.** It starts from the cause, as WP17's does: a control that shows why the beam stops
reading at the mist, before any look. Risk 15 lists what WP14's controls ruled out, which is not tried
again, and three readings no control has shown, which come first: where the beam is drawn (the view volume
or the trace) and from where it is seen; the opening's edge in the Sun's path; and the ambient light in
shaded mist. If the cause is the view, the fix is the views WP22.1 lets the builder choose, and the light
does not change.

**The remedy** keeps [one density, one Sun's path](#condensate-that-meets-the-ground-mist-fog-and-low-cloud)
and one Sun term for the view volume, the trace and the sky overlay, with no gain on one integrator and no
term that only shafts read (WP22.5). The valley's fog table, the broken preset and the type table are game
data and may change, and then WP22.3 judges the mist they change.

**The skies it may change.** A preset's cloud is its coverage, its type and what the type table gives at
that type, and the table's rows are shared: as it ships, overcast at type 0 takes the first row alone, fair
at type 1 the last alone, and broken at type 0.42 takes 16% of the first row and 84% of the second. So a row
tuned for broken's shaft can keep the broken sky and take the overcast ceiling away. Every preset whose
cloud WP22 changes is therefore still the sky WP7.1 passed and WP12 closed on, by WP7.1's words for it, to
the horizon, from 2 m and from 40 m, at noon and at a 15° Sun (WP22.8): broken has connected lumpy banks
with irregular gaps and bright gap edges; overcast is a continuous low ceiling with soft relief and the Sun
hidden; fair has scattered cumulus; clear has no cloud. A change only broken resolves to, its own coverage
and type or the second row, has only the broken sky to show again, so prefer it where it serves. The bank is
the unit of WP7.1's judgement: a connected bank of rounded crowns over a common, nearly level condensation
base is a lumpy bank, and its underside need not be lumpy. A nearly solid deck with one opening gives a beam
and is overcast, so it does not pass as broken.

**Where it stops.** A cause that asks for a mechanism this design lacks,
such as a Sun path resolved more finely near the camera or light carried sideways in the mist, ends
`BLOCKED` with `needs_context` and the cause, for a planner. Three failed looks go to the log and end
`BLOCKED`. Either way nothing else waits. The starting arms of WP22.6's cost record are taken before
anything changes.

## The noon-relief follow-up

This is the relief work [risk 14](#risks) parks. It is no work package of this module: it is in neither the
done-when file nor the plan file, so it holds up no work package and not the module's close, whether or not it
has been scheduled, has started or has ended `BLOCKED`. The lead schedules it apart from this module's work
packages (the lead's decision of 26 November 2026). A planner then writes it as a work package in the module
the lead names, with one item for each line of [what it must show](#what-the-follow-up-must-show), and until
then no builder builds it. Until it passes, the weakness stays in the maturity ledger (WP12.9), and the
builder who passes it takes the weakness out.

**The bar.** Hero clouds under a high Sun as in Horizon Forbidden West: a broad cloud whose lobes are told
apart by soft shaded creases and darker sheltered faces under bright crowns, still bright and soft as a whole,
and in one light with the clouds around it. The relief is judged by those cues and nothing else.
[WP10's retained noon stills](../../../.orchestrate/evidence/CLOUDS/WP10/lighting-controls/qualified-noon.png)
and its crops of [the forked lobe](../../../.orchestrate/evidence/CLOUDS/WP10/parked-forked-noon-comparison.png)
and of [the head and tail](../../../.orchestrate/evidence/CLOUDS/WP10/parked-head-tail-noon-comparison.png)
say where to look and set no bar. The faces they show as one even grey fail the first two cues of line 1 as
they stand, so the retained light cannot pass as a remedy, and a view that already meets the cues passes
without gaining contrast.

**The investigation.** It starts from the cause, as WP17 does: a control on the light terms drawn alone that
brings out the creases of each of line 1's shapes at noon, before any look. [Risk 12](#risks)'s constants come
first.
The remedy keeps one Sun term for every consumer and one density, keeps a placed cloud and the procedural
clouds beside it in one light, and leaves the accepted voxels as they are. Shipped hero clouds add terms
tuned by depth inside the cloud and by height ([Research and selection](#research-and-selection)). A field of
that depth, cooked beside a shape's density or derived from it, is a product this design lacks: a cause that
asks for it, or for any other mechanism this design lacks, ends `BLOCKED` with `needs_context` and the cause,
for a planner. Three failed looks on one cue go to the log and end `BLOCKED`. The starting arms of line 4's
cost record are taken before the light changes.

### What the follow-up must show

It starts after WP12 is Done, so it answers for what its light does to the finished sky. Every line is judged
with the changed light.

1. **Every shape that lost its relief stands in relief at noon, and is still itself.** The shapes are the
   congestus core, the mediocris twin turrets, congestus-forked and fair-head-tail, and any other shape
   WP10's evidence names for [risk 14](#risks)'s cue. Each is captured at noon from 2 m and from 40 m on the
   Mac, alone in WP10's gallery view of it so that no other cloud's relief can pass for its own, in `fixed`
   stills. Those stills are judged by two lists, and a shape passes the line only by passing both.

   - **Relief.** On the faces that read flat (the core's lower right face, the twin turrets' left lobe and
     bridge, the forked shape's upper left lobe, the head-tail's head and middle lobe, and each lobe WP10's
     evidence names) as on the rest of the cloud: neighbouring lobes are told apart by a soft shaded crease;
     a sheltered face is darker than the crown above it; no arc, band, chain of pale marks or drawn outline
     shows; and the cloud is still bright, with soft edges. Judged whole and in native-size crops of those
     faces.
   - **The gallery's first four lines.** The changed light is new on these shapes, so each passes lines 1 to
     4 of WP10.1's list again at noon, judged as WP10.1 judges them, on its family's contact sheet and in
     native-size crops of its lit side, base and edge: it is recognisable as itself from both heights, with
     its whole outline and its thin parts, beside its noon view in
     [WP10's complete gallery](../../../.orchestrate/evidence/CLOUDS/WP10/parked-metal/); its light and shade
     agree with the other shapes of its family; its base is on the shared level; and no box, seam, voxel step
     or filtering band shows. Relief buys none of these: a light that parts the head-tail's head from its
     middle lobe and washes its thin tail into the sky fails the first.

   The relief list stands for WP10.1's fifth line on these shapes, so with line 2 all twelve shapes answer
   for the whole gallery list at noon.
2. **The accepted looks hold.** From 2 m and from 40 m, every other shape at noon and all twelve at a 10°
   Sun pass all five lines of WP10.1's list, with no lobe excused; for line 5, each shape's shaded faces are
   found in [WP10's complete gallery](../../../.orchestrate/evidence/CLOUDS/WP10/parked-metal/), which holds
   all 48 views (twelve shapes, two Suns, two heights), and judged as they look now, so a remedy cannot
   flatten a face the gallery shows shaded. A placed cloud among procedural
   ones passes WP6.4's list at noon and at a 10° Sun. Under the fair preset the sky passes WP5.2's list at
   noon and WP5.3's at a 10° and a 4° Sun, and at sunset a library cloud and the procedural clouds beside it
   are in one light. At noon with the placed share at 0, no procedural cloud shows a flaw WP17.1 names.
   Judged from `fixed` stills, and in native-size crops where a library cloud meets a procedural one.
3. **Chrome agrees.** In Chrome at noon line 1's shapes pass both of its lists from 2 m and from 40 m, and one
   shape of each family passes all five lines of WP10.1's list at noon and at a 10° Sun, with no lobe
   excused. Native-size crops are compared with the Mac's for a difference in outline, base or light.
4. **The cost is on record where the work runs.** WP10.5's record is taken at a 10° Sun, whose vertical
   component, 0.17, is below the 0.20 where the retained light's broader column begins, so it times none of
   the high-Sun work. The follow-up records the cost tool's `relief` scene: WP10.5's view at 2560×1440, with
   all twelve shapes and the track resident and in view, on both of the Mac's recipes, at the noon Sun of
   line 1's stills and at the 10° Sun. Each of the four arms is taken with the same tool on the same machine
   at the commit the follow-up started from and again at its end, and the record states each arm's Sun
   elevation and the bytes of each resource. Each end arm is held to [the wires](#cost-account) with the
   starting arm of the same recipe and Sun as its last comparable record, and each wire it trips has its
   investigation beside it. No figure decides the line. Each Sun answers for the work that runs at it: the
   remedy runs in the noon arms, and light work the follow-up changed that runs at the 10° Sun runs in the
   10° arms. A path that runs at only one of the two Suns is measured at that Sun, and nothing asks it to run
   at the other. The reviewer's question is therefore three: do the noon arms run at the Sun elevation of
   line 1's stills with the remedy running in them; does the light work changed at a 10° Sun run in the 10°
   arms; and is each end arm compared with the starting arm of the same recipe, Sun and view, that view being
   WP10.5's?
5. **The finished sky holds under MetalFX.** On the Apple recipe with MetalFX resolved, the four presets pass
   WP7.1's list at noon and at a 15° Sun; the dawn valley, the far mist and the climb through the deck pass
   WP14.5's, WP15.4's and WP15.5's lists; and the whole scene, from a 15° Sun through sunset to dusk, still
   passes WP12.7. Judged from those items' stills and sequences, whole and in the native-size crops they
   name.
6. **The changed light is stable in motion under MetalFX.** A lobe that shows its crease in a held frame can
   still shimmer when the camera moves, so the stills of lines 1 and 5 do not answer for motion. On the Apple
   recipe with MetalFX resolved, the sky passes WP9.5's list again from WP9.5's `realtime` sequences. Beside
   them, at the noon Sun of line 1's stills, where the remedy runs, a fast pan and a 40 m walk are taken so
   that each of line 1's shapes is in view in one pan and one walk, several to a take where the view holds
   them. In each, by WP9.5's cues, no cloud shimmers, no cloud edge crawls and no ghost trails a cloud
   against sky or terrain, and the creases and sheltered faces of line 1 hold still on those shapes, with no
   flicker or crawl in their shading. Judged in consecutive
   frames at 1x, whole and in native-size crops of the faces line 1 names and of each shape's edge.

## Proof and builder handoff

Add V1 game Chrome cases in the shared `scripts/check_v1_browser.mjs` while preserving existing cases. For the
water scene, WP11.5 uses `scripts/check_water_browser.mjs`.

- **Targets.** `mac-metal` on both recipes and `chrome-webgpu`. `ios-sim` is not a target. Chrome checks need a
  browser launch outside the Codex sandbox, granted per run; if one is refused, leave the item open and say so.
  Never substitute a Mac result.
- **Capture.** Inspected items use T2 engine capture and name their mode.
- **GPU.** Every GPU check holds the `gpu` lock. Scratch goes in `tmp/clouds-<work-package>/`, selected evidence in
  `.orchestrate/evidence/CLOUDS/`.
- **Exact baselines.** The module adds crates and a selection that is off by default, and moves no retained
  image. The scheduled main-branch check `exact-images` verifies that after each merge, and no work package
  runs the verifier as an item ([rules](../ARCHITECTURE.md#exact-baselines)).
- **Broadsides.** Read it at the commits [What Broadsides offers](#what-broadsides-offers) names; never change
  it, and never build against it. A file may be copied or translated where it does what this design states, on
  the owner's words of 14 November. List each copied or translated file with its source commit and path in
  [the tracked provenance record](../../provenance/CLOUDS.md), and review it against this module's items. Material
  that came into Broadsides from elsewhere keeps its own licence, recorded with it, and nothing GPL or
  share-alike is copied. The cloud library is read from Git LFS without changing the Broadsides checkout, and its
  licence record is copied beside it.
- **Game content stays in the game.** Presets, type tables, looks, volumes and the library never enter
  `thrum-cloud-model`, `thrum-clouds` or their tests; tests make their own inputs.
- **Dependencies.** New crates and any third-party dependency are registered in `.config/architecture.toml`.
- **Two heaped forms, from WP23 to WP24 only.** WP23 adds the puff form to `thrum-cloud-model` beside the
  turret rule, and a profile names one. The GPU builds turrets alone until WP24, so every game keeps turrets
  and `./dev check` stays as it was. WP24 moves the GPU and the games to puffs and deletes the turret rule,
  its constants, its tests and the choice. Nothing else may read the choice. WP23.3's test compares the
  two forms while both exist; WP24 takes that comparison out and keeps the test's gap and its bank.
- **Checks by name.** WP23.1's check runs the tests whose names contain `puff`, WP23.3's those with
  `broken_deck`, WP23.4's those with `cluster_extent` in both the model's unit tests (puff extents) and
  its integration tests (public query), WP24.1's those with `weather_volume`, WP24.6's
  those with `heaped_column` and WP24.7's those with `between_centres`; none counts tests. WP24.5's and WP17.5's checks
  look in a record's `pass_gpu_ns` and `resources` for names that contain `weather volume`, in each
  clouds-visible run, and read the runs `check` measured from the last line it prints. WP24.5's also reads
  each shade run's `weather_speed`, which the tool already writes, and its
  `maximum_weather_volume_fill_ns`, which stands beside `maximum_sun_refill_ns`. WP36 writes
  the wind recordings under `.orchestrate/evidence/CLOUDS/WP36/wind/`. Link the scored series from WP25’s evidence.
- **Maturity.** The ledger's `E1.clouds` row is kept current from WP2, with implementation, correctness, visuals
  and device apart. At WP12.9 link WP17’s fair verdict and WP27’s owner-approved sunset, each with its renderer and cost record.
- **The bar.** [How the module is proved](#how-the-module-is-proved) governs every work package not yet Done.
  A builder tunes the look against the inspection list, with a fresh opinion, and records what it changed. A
  numerical reference helps locate the cause of a defect. For WP17 form use the [candidate limit](#wp17-cloud-form).
  For WP27 use the [sunset attempt limit](#sunset-inspection-wp27). For other cues, log three failed looks on one cue and end `BLOCKED`. The [cloudscape inspection](#cloudscape-inspection)
  governs the whole sky, including views that contain a known local weakness. A broad
  lobe of a library shape that reads flat at noon, where the shape's 10° view tells it apart
  ([risk 14](#risks)), fails no inspected item of this module's work packages, and is judged by
  [the noon-relief follow-up](#the-noon-relief-follow-up) after them. At a 10° Sun nothing excuses it, on
  any shape. A shaft of sunlight below broken cloud that spreads where it meets the mist
  ([risk 15](#risks)) fails no inspected item of WP14 to WP12, and is judged by
  [WP22](#the-broken-cloud-shaft-follow-up-wp22). That excuses the missing shaft only: every other line of
  an item holds in a frame under the broken preset.

## Open questions

| Question | Settled by |
|---|---|
| What does the trace cost at 2560×1440 against the refresh interval, and at which refresh fraction and local sample count? | WP3 records; WP12 records again at the showcase's extent on both recipes |
| What do the weather map and the Sun's path cost at 8× and at 60×, where their ages are held in weather time? | WP2 records |
| What tolerance does the GPU weather map meet against the CPU field on Metal and in Chrome? | WP2 measured and asserts it; WP4 holds Chrome to the same test |
| How many sampled textures does the lent environment group use in the trace? | WP3 counts against the record |
| Does the summed Sun-path product carry low-Sun relief with three local samples? | WP5 |
| Does the Sun term give clouds their brightness and relief with nothing tuned, and if not, which constant moves? | WP3's stills, then WP5's at a low Sun; the builder records any constant it changed |
| Does a far side at a low Sun stay dark enough under a plane held for the whole cloud? | WP5's stills at a 10° and a 4° Sun |
| Do connected crowns grow from the condensation base and dissipate locally, with stable surviving features? | WP23's life strip from the model, then WP17.4's time-lapse |
| Do puffs hold up from the ground in the engine's own density and noise, as part XX's toy has them? | WP23's stills, before any GPU work ([risk 2](#risks)) |
| Does a cluster read from 50 m and 100 m voxels keep its heaps, and does the edge of the weather volume show? | WP17.1's crops and WP17.3's horizon |
| Do the parts of the weather volume, or the faces between them, show through a preset change at 60×? | WP17.6's sequence with the [published pair](#the-weather-volume) |
| What does filling the weather volume cost a tick, and does the sky still hold the display's refresh with it? | WP24.5 records the pass and its largest fill in one frame at 1×, 8× and 60×; WP25's wind series decides |
| Does heaped cloud keep a single edge as its density evolves between published keys at 60×? | WP17.8's motion sequences |
| What brings out the creases of a broad lobe under a high Sun, when a finer Sun march, a broader diffuse column and density probes do not? | [The noon-relief follow-up](#the-noon-relief-follow-up), after WP12, finds the cause by a control before any look |
| Why does a beam below broken cloud stop reading as a shaft where it meets the mist, when the mist's depth, a local bank, the opening's width, the ground band's spacing and the diffuse solar term do not explain it? | [WP22](#the-broken-cloud-shaft-follow-up-wp22) finds the cause by a control before any look ([risk 15](#risks)) |
| Does a far cloud read as cumulus on the map level that samples heaps it cannot resolve, and does its crossing into that level show? | WP3.2's crops for turrets; WP17.3's for puffs |
| Does the droplet's forward peak hold steady in the part-extent trace? | WP5 |
| How many entries does the phase table need to hold its integral and its values near the Sun? | WP1 measures first, beside part G's 1,025 |
| Does the incident-light meter already see cloud shade? | WP8 reads the code and measures |
| Can the scene's residency take the library as a second source folder? | WP6; if not, the proposal goes to `CONTENT-LOOP`'s log |
| Is an Apple-tile kernel variant a measured win? | WP12 |
| Where does the game lose a refresh while clouds drift: the display link, a late request, a full frame slot, the drawable, encoding and submission, or after the present call? | WP19's first wind series |
| Which cloud work takes a frame past its refresh at 1920×1080 on the Apple recipe, through a wind turn and at 60×, that the same frame makes without clouds? | WP19's diagnostic runs, where they show the loss again |
| Does the presented-time witness cover a 20-second measured interval in each of eleven recordings? | WP19's first wind series; `PLATFORM-RUNTIME-MAC` qualified it over about four seconds |
| How wide a datum window pools mist as the valley's relief wants? | WP13 sets the profile's value on the valley's heights; WP14 judges it |
| What do the ground band and the medium coefficients cost, on the Mac and in Chrome? | WP14 records |
| Does a far bank sit in the land's haze at visual ranges of 8 and 60 km? | WP15.4's stills |
| What stop tolerance keeps a surface's own stop through a walk and rejects its neighbour's, and how many texels does a pan trace out of turn? | WP15 sets the profile's value and records the count |
| Does the handover show at 300 to 500 m, and at what ramp? | WP15 |
| Is one bank as bright from the view volume and from both integrators? | WP15.13's stills |
| Can `examples/water` give a surface field from its water map without a change to `WATERS`? | WP11; if not, the proposal goes to `WATERS`' log |

## Ground-condensate integration handoff

`ATMOSPHERE` owns the view volume, its history and the lent aerial operation; this work package writes the medium
coefficients and the ground band it reads and replaces the labelled test medium in `examples/v1-game`. A defect
in the volume itself goes to `ATMOSPHERE`'s log. WP13 built the model's solar kernel from the four fixed
orders; WP14.13 removes them, and the kernel the view volume takes is the trace's own shader function.

WP14 closes without a shaft inside the mist below broken cloud: [risk 15](#risks) records it, and WP14.6 and
WP14.9 judge everything else, in the six views kept under the broken preset too: no black shaded ground and
no blocky edge, tile, step or banding in the lit mist. The frames and controls WP14 kept are the record;
capture no more for the shaft, try no look for it, and list the limitation in the `E1.clouds` row's visuals.

## Weather map and Sun-path regressions (WP18)

The native and default-limit portable wrappers share a 256-square weather-map and Sun-path campaign. Use
the smallest valid map and Sun-path grids that still cover all levels, populated and clear columns,
fractional or wrapped coordinates, cadence, rollback or rebuild, and replacement-device cases. Keep a real
GPU witness of the submitted weather and Sun-path outputs against the CPU queries on both profiles. Use
the CPU for comparisons and state transitions that need no GPU. Retain each row-age, cell identity,
optical-depth and limiting-profile assertion on the compact cases.

Run the two cases side by side on the shared GPU during the focused timing run. Select them in the workspace
test build with the default Nextest profile and worker count used for the workspace check's first attempt.
Keep the usual test groups and timeout settings. Under normal builder load, both cases must pass on that first run in
at most 9 seconds each, leaving at least 1 second before the existing 10-second timeout. Measure each case
alone for comparison with the isolated baseline in the log.

## A cost tripwire that trips is answered by the builder, not by the script (WP48)

Added 13 December 2026 from the [code review of 12 December](../ARCHITECTURE.md#track-12-the-code-review-of-12-december), finding SC3-1. `scripts/cloud_cost.py` has tripwires: a whole frame
or a shade pass over the refresh interval, a pass at least 25% over its reference, time that grows faster
than the work it counts, and the mist-day and deck tripwires. When one trips, the script builds the investigation
itself, with a disposition from a table of sentences in the script, and `check` passes when the record's
investigation equals what the script would build again. A tripwire that trips therefore holds nothing up and nobody
has to look.

From WP48 the script writes the measurement and leaves the flag open. `check` fails, naming each open flag,
until the builder has written its disposition in a file kept beside the record: what was found, and the work
package or plan item that follows it up. A disposition for a flag that did not trip is refused as stale, and
the record says which file each came from. No command line changes.

A timing still fails nothing by its size: the 1.00 ms cloud cost and the 8.33 ms frame stay targets recorded
as tripwires, as the plan's assumptions say. A record taken before WP48 keeps the text it has, marked as
written by the script. `WATERS` WP41 makes the same change to `scripts/water_cost.py`; the two scripts share
no code today and WP48 does not merge them.

## A changed placed map ages the Sun's path and never refills it (WP49)

Added 13 December 2026 from the [code review of 12 December](../ARCHITECTURE.md#track-12-the-code-review-of-12-december),
finding CL3-1, which stands on main: `crates/thrum-clouds/src/sun_path.rs` has not changed since the review.

**The fault.** The placed map holds, for each placed cloud, the weight of its volume form, which falls with
distance from the camera across the placed range ([placed volumes](#placed-volumes)), and its slot, which
follows the order of distance. Both change on any frame the camera moves, so the map is written again. When
that happens on a frame at a repeated tick, the Sun's path refills all three levels: every row of every
window, the most the product can cost. A game that ticks at 60 Hz and draws at 120 has a repeated tick every
other frame, so walking with placed clouds on pays the full refill on half its frames. A frame that advances
the tick takes the same change with no refill. The refill came in on 24 November for a paused world, where
the strips never turn and a changed form would otherwise keep its old shade for good.

**The rule.** A changed placed map makes rows stale. It never refills a level.

- **While the world runs**, the rotating strip refreshes stale rows within the level's maximum age, as it does
  for cloud that has evolved. That is the lag the Sun's path already states. The weight moves by a few
  thousandths over a level's age at walking speed, and both forms are bounded by the same footprint.
- **At a repeated tick**, live or paused, a frame may write a strip while any row is older than the last change
  to the placed map, and no more rows of a level than one tick's strip. Once every row is newer than the
  change it writes none. A paused world therefore reaches the current forms in the frames one turn of the
  strips takes and then costs nothing, and a running world's repeated-tick frames are bounded by what its
  advancing frames already pay.
- **What still refills a level in its frame:** a reset, a lease change, a Sun jump over the bound and a moved
  window, as today. A capture frame keeps today's behaviour, because it cannot advance state and has to show
  the current forms, so no exact baseline moves.

How stale rows are tracked and which rows a strip takes are the builder's. The shade a receiver reads is
unchanged in meaning: [the Sun's path](#the-suns-path-one-optical-depth-product) integrates the forms that
are drawn, with the map's weights, and its refresh cadence bounds the lag.

**Proof.** The schedule is CPU logic and is tested with no device (WP49.1). The one GPU test is the paused
fixture of 24 November, changed to wait for the strips: a device alone shows the submitted field reaching the
fresh one (WP49.2). No inspection: placed clouds are off in the valley unless a cloud store is named, and
nothing about the product's contents changes once the strips have turned.

## A global change is judged across the refresh cycle (WP50 and WP51)

Added 13 December 2026 from the same review, finding CL1-1, which stands on main: WP46 and WP47 changed
`layer.rs` around the triggers and not the triggers.

**The fault.** At refresh stride `s` the sky traces one texel in `s²` each frame and the resolve carries the
rest, so a retained sample is up to `s² − 1` submissions old. A change to the whole sky at once (coverage or
cloud type moving to a new target, or the Sun moving) makes old samples disagree with fresh ones, which shows
as a lattice. Two triggers answer that today by tracing every texel, and in the sparse sky by dropping the
history as well:

- Coverage or type differing by one bit from the last frame. The weather moves toward its target on every
  tick for the whole response, 5 s in the proving ground, so one weather command costs four times the trace
  at stride two, and sixteen at stride four, for seconds. Its cost was never recorded.
- The Sun differing from the last frame by a fixed amount. A lattice builds over a cycle of `s²` frames and
  not over one, so the same threshold is too late at stride four and its meaning changes with the frame rate.

Today `weather_history_current` estimates age by multiplying the last weather interval by `s² − 1`.
At 60 ticks and 120 submissions a second, stride two alternates between estimates of zero and three ticks.
The last three intervals actually span one or two ticks.

**The rule.** Compare this frame with the oldest submission the refresh cycle still holds, up to `s² − 1`
submissions back. WP50 uses the actual submitted weather times, coverage and type. WP51 adds Sun direction.
A repeated tick occupies a phase just like an advancing tick. Count only committed submissions since reset.

The response is graded, the cheapest first:

1. **Within the tolerance**, nothing: the selected stride, and history carried.
2. **Over it, while the change is continuous**, history is corrected or bounded and never dropped: a retained
   sample is held to the range of the fresh samples around it, as the resolve already does for a sample that
   fails its coherence test, and may be rescaled first for a change that is the same factor everywhere, as it
   already is for a change of storage scale. The trace stays at the selected stride.
3. **A full trace with history dropped** is for a discontinuity: a reset, a cut, a capture frame, a jump in
   weather or in the time of day, and the cases the visible layer already names (stops at every pixel, an
   extent smaller than the stride). The stride returns within one refresh cycle.

The tolerances are the builder's, set by eye in the scenes the inspections name and stated in the evidence.
The WP50 weather ramp stays sparse throughout. In WP39’s rapid descent, require at least one complete
stride-two cycle of four consecutive submissions where the old low-Sun trigger would force a full trace
and the measured cycle change exceeds the new tolerance on each submission. The running layer must trace
only the rotating sky phase and use corrected or bounded history for the rest throughout that cycle.
For either WP51 take, use a full trace during continuous Sun motion only where a matched replay with
corrected or bounded sparse history shows a visible failure of WP51.2 that the full trace removes.
Record the first and last submission, elevation range and extra rays over that replay for each such interval.

Shipped temporal cloud renderers run weather changes and a moving Sun at one texel in sixteen a frame
on this arrangement ([Guerrilla on *Horizon Zero Dawn*](https://www.guerrilla-games.com/read/nubis-authoring-real-time-volumetric-cloudscapes-with-the-decima-engine),
[Hillaire on Frostbite](https://media.contentapi.ea.com/content/dam/eacom/frostbite/files/s2016-pbs-frostbite-sky-clouds-new.pdf)).

**Two work packages.** WP50 puts the decision on the cycle and carries it for weather, the case a player
causes. WP51 moves the Sun onto the same decision and carries it through the low-Sun descent, whose trigger
WP39 added to protect that look. Each has its own scenes to judge, and the second changes only what the Sun
needs.

**Proof.** The decision is CPU logic, tested with no device (WP50.1, WP51.1). The look is judged on Metal at
stride two against a stride-one frame of the same tick (WP50.2, WP51.2), and the cost is counted in rays
traced a frame, which a shared GPU cannot blur, with frame time beside it as a tripwire (WP50.3). Chrome has
no item: the decision and the resolve are the same code on both targets, and WP32's valley inspections
judge the integrated sky there.

<a id="the-heaped-knob-and-anchored-bank-checks-on-small-targets-wp53"></a>

## Plume shader compilation in the cloud device checks (WP53)

In `main`'s hourly `gpu-tests` runs from `86c5bf423` through `9903a54e5`
(`.git/orchestrate/main-checks/gpu-tests/logs/20261214-*.stdout`), the two cases in `CLOUDS` that hit
`.config/nextest.toml`'s 60 s guard on both their parallel pass and their serial retry under concurrent
builder CPU contention (`55.5–120.8` runnable threads on 14 cores), leaving the run `UNJUDGED`
(`exit 75`), plus one near-limit sibling that reached `52.26 s` and `56.78 s` on the first pass, all share
one cause: CPU-contended `naga` WGSL-to-MSL translation and uncached `MetalCompilerService` pipeline
compilation under `HeapedForm::Plumes` (`const WEATHER_SHARED_KEYS: bool = true`):

- Under `Stops::SparseSky`, `Layer::active_extent()` already dispatches `render_extent.div_ceil(2)`
  (`[32, 32]` = `1,024` rays in `shade::tests::heaped_knobs_reach_the_submitted_recording` and `[33, 33]` =
  `1,089` rays in `between_centres_gpu::anchored_bank_reaches_the_submitted_view_and_sun_on_the_same_key`),
  and once `MetalCompilerService` has cached the compiled pipelines (`203401`), `anchored_bank` finishes all
  setup, three submitted frames and readbacks in `0.580 s` at `42.1` runnable threads. Its `HeapedForm::Puffs`
  sibling `heaped_column_reaches_the_submitted_trace_and_sun_when_map_taps_are_clear` runs `submitted_depths`
  twice at the same extent, step and `12³` volume in `1.29–5.58 s` with zero timeouts.
- With `WEATHER_SHARED_KEYS = true`, `Layer::new` (`crates/thrum-clouds/src/layer/prepare.rs`)
  unconditionally includes `light_cache.wgsl` and all three trace entry points and compiles four
  `TRACE_SHADER` compute pipelines (`trace`, `trace_sky`, `trace_surface`, `fill_light_cache`) for
  `Stops::SparseSky`—even when `!light_cache.enabled` (`volume.coarse.is_empty()`, as in `anchored_bank`)
  can never dispatch `fill_light_cache` or read the cache, and when `refresh_stride == 1` dispatches neither
  `trace_sky` nor `trace_surface`. Leaving `Stops` (`SPARSE_STOPS`), `LIGHT_CACHE_ENABLED` and coarse-level
  presence as runtime uniform/buffer checks keeps dead `ground_plume_path`, cache-reader and sparse-brick
  traversal call trees live in every `Layer` and `SunPath` compile, and `SunPath::new`
  (`crates/thrum-clouds/src/sun_path.rs`) compiles its density-free `ground` and `far` entry points from the
  same volume-density shader module as `path`.
- `heaped_knobs_reach_the_submitted_recording` (`crates/thrum-clouds/src/shade/tests.rs`) prepares two full
  `FrameHost` and `Shade` instances (`for value in [0, 1]`) at `256` weather and Sun sizes, and
  `Observed::rebuild` unconditionally compiles and dispatches an unused fifth `TRACE_SHADER` compute pipeline
  (`diagnostic::Probe::new`) on each host (`10` `TRACE_SHADER` and `6` `SunPath` pipeline builds in one test).
- `placed_shade_gpu::local_volume_traversal_keeps_placed_cloud_and_shadow_in_clear_weather`
  (`crates/thrum-clouds/tests/placed_shade_gpu.rs`, `Stops::Centre`, `HeapedForm::Plumes`, `coarse: []`)
  compiles one `TRACE_SHADER` entry point plus `SunPath`, yet still translates unused `trace_sky`,
  `trace_surface` and `light_cache.wgsl` entry points and dead cache/coarse branches and compiles `SunPath`'s
  `ground` and `far` from the volume-density module, reaching `52.26 s` (`194253`) and `56.78 s` (`203401`).

WP53 removes that dead shader and pipeline compilation while preserving rendered cloud output and gameplay
pipeline closure:

1. **Live-only `Layer` and `SunPath` pipeline compilation.** When `!light_cache.enabled` (fixed for the
   `Layer`'s lifetime when `volume.coarse` is empty or exceeds the storage binding limit), `Layer::new` skips
   compiling `fill_light_cache` and folds disabled local-light-cache code out of `trace_shader`. When
   `Stops::SparseSky` is prepared at `refresh_stride == 1`, `Layer::new` leaves `trace_sparse` `None` for
   that layer's lifetime and omits `trace_sky` and `trace_surface` from `trace_shader`: `Layer::encode`
   (`self.trace`) and `resolve_sparse_sky` already execute sparse sky tracing at `stride > 1` whenever
   `trace_sparse` is `None`, so raising `"cloud refresh exponent"` (`QualityInvalidation::EffectHistory`)
   never compiles shaders or pipelines during Play ([the brief](../VISION.md), Decision 8 and G4;
   [CONTRACTS](../../design/CONTRACTS.md#c06-gpu-execution-and-lifetime--v1), C04 and C06). Gameplay
   (`Stops::SparseSky` prepared at `refresh_stride > 1`) still compiles `trace_sparse` up front at
   `Layer::new`. `Layer`'s trace shader and `SunPath` fold compile-time `Stops` (`SPARSE_STOPS`) and
   coarse-level presence so dead `ground_plume_path`, unused entry points and dead coarse-brick traversal are
   omitted from compilation, and `SunPath` compiles its density-free `ground` and `far` passes from a small
   module separate from the `WEATHER_SHARED_KEYS` volume-density module.
2. **Single-host knob fixture without unused diagnostic probes.** `Observed` compiles and encodes
   `diagnostic::Probe` only when stage observation is requested (the ignored stage-snapshot diagnostics),
   never for `heaped_knobs_reach_the_submitted_recording`. `heaped_knobs_reach_the_submitted_recording`
   prepares one `FrameHost` and `Shade` on small weather, Sun and volume extents and exercises both
   `quality::LOCAL_LIGHT` selections (`0` and `1`) alongside `quality::READER` across consecutive submitted
   recordings on that host without rebuilding pipelines.
3. **Proof without invented sub-60 s gates.** All four cases (`heaped_knobs_reach_the_submitted_recording`,
   `anchored_bank_reaches_the_submitted_view_and_sun_on_the_same_key`,
   `heaped_column_reaches_the_submitted_trace_and_sun_when_map_taps_are_clear` and
   `local_volume_traversal_keeps_placed_cloud_and_shadow_in_clear_weather`) remain Metal device cases in their
   existing binaries with all assertions at the same or tighter tolerances, `.config/nextest.toml`'s 60 s
   `gpu-tests` guard and zero retries unchanged, and `thrum-clouds`'s device-requiring test count no higher
   (WP53.1). Following [the project timing rule](../../../ORCHESTRATE.md#what-is-proved-and-how-hard), WP53.2
   invents no sub-60 s wall-time threshold on the shared machine: it records before-and-after created-pipeline
   counts and preparation-versus-execution phase timings on the three `HeapedForm::Plumes` `Shade` cases,
   samples ambient runnable-thread load on the shared 14-processor Mac alongside a
   `./dev gpu-tests -p thrum-clouds` run in the WP53 evidence note, and verifies that every selected case
   passes on its first attempt inside the 60 s guard with no timeout, retry or `UNJUDGED` verdict.

## Two trials before more cloud work (WP56)

Added 22 December 2026 from the [22 December review](../NORTH-STAR.md#where-the-additions-come-from), bet E. The fair-weather march costs 7 to 11 ms on a working Mac, and the storm front's about 1 ms.
WP54 and WP55 would make the present march cheaper. The review asks first whether it should be replaced: its shapes are
generated while drawing, and the library's accepted volumes already look better in stills.

- **Shape.** Put two accepted volumes through the present renderer with `far_cloud_mip`. The renderer, the camera and the light
  stay the same, so only the shape differs. Not plainly better ends the idea.
- **Cost.** Strip the march to its reads. If that isn't three times as fast, the reads are the cost, and no simpler program
  helps.
- **What the release does meanwhile.** River Bend draws this renderer at lean settings. `BENCHMARKS` WP10 times it with clouds on and
  off. If clouds keep it below 60 frames a second, either WP54 and WP55 or what this trial recommends takes a kept place in
  [the north star](../NORTH-STAR.md). The trial builds no replacement.

### Whole-scene timing replaces the separate records

On 22 December 2026 the owner dropped seven work packages that only recorded cloud timing: WP25, WP30, WP31 and WP33 to WP36. WP17 and
WP27 time the whole scene, with clouds on and off taking turns. Where an earlier section of this page asks one of the seven for a
bracket, a window or full-screen trace, or a wind series, read it as history. Full-screen 120 Hz with clouds is WP12's.

## What to compare across water, air and light

Moved here from the plan on 22 December 2026.

The first
[pressure comparison](../../../.orchestrate/evidence/CLOUDS/crossing-light/research/README.md)
reduced the median gap between the stripe and the water at the transom
from 77 to 7 cm at the same speed. Calibrating [displacement](../../../.orchestrate/evidence/CLOUDS/crossing-light/hydro/README.md)
against the immersed triangles then put that gap near 10 cm with at
least 68 cm over the stern keel in the measured turn.

The sky and the lake now follow the incoming air's [particle growth](../../../.orchestrate/evidence/CLOUDS/crossing-light/humidity/README.md).
Check the [wind shift](../../../.orchestrate/evidence/CLOUDS/crossing-light/renewal/README.md)
against its damp control and keep `crossing.pair.solar` for direct glare.

Review the [display response](../../../.orchestrate/evidence/CLOUDS/crossing-light/filmic/README.md),
[near mist](../../../.orchestrate/evidence/CLOUDS/crossing-light/intervals/README.md)
and [receiver light](../../../.orchestrate/evidence/CLOUDS/crossing-light/contact/README.md)
separately. Check the moving shore and a dry hull against the same sky. Keep
the coast in the Chrome run because it exercises a different lighting variant.

1. Reproduce `crossing.pair` and its air control on Metal and Chrome.
   Follow seconds 5–8 from the bow through the turn. Keep a second
   run with `.solar`. Measure [play](../../CAPTURE.md#weather-in-play)
   from the fixed `crossing.across` view with capture off. Separate
   submission, completion and GPU passes. Keep the [water cost
   tripwire](../WATERS/PLAN.md#current-delivery-and-remaining-work).
2. At the same tick compare the six incident-wave stations, hull pose
   and visible water beside the transom. Separate self pressure, the
   travelling wake and trim before changing the coupling. Keep replay
   independent of render cadence. Check foam, reflection and refraction
   at contact from both boats.
3. Follow the [returning light](#light-returning-from-water)
   from sky through mist to water. Check the reflected path near the
   Sun, then linear radiance, metering and display highlights separately.
   Preserve dusk, cloud shade and the moonless walk. Repeat at play speed
   in `hollow.at47000.walk` and on the coast in `squall.at1270.walk`.

Keep the [ground checks](#rolling-ground-mist-and-passing-bodies).
Compare damp and dry inflow at 15, 32 and 55 m, cloud shadow and full
heating at the hollow, and rolling mist after days of wind. Watch the
[low deck](#resolving-the-shallow-cloud-above-the-bank) for
repeated spacing. Keep the fixed-clock films separate from play cadence.

Use the [paired player](../../CAPTURE.md#weather-passages) for all eight
passages and the lighting controls on one revision. Follow the [motion
and cause checks](#what-counts-as-a-pass) with the surveys.
Check shower onset, the receding anvil, the two winds above the pass,
the moisture edge, the ridge lens and the structure of the marine deck.
Follow twilight light through foreground air, star gaps and water reflections.
